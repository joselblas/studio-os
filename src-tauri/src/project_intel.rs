//! Project intelligence: registers real projects, runs read-only adapter scans and stores
//! snapshots and context items. Nothing here modifies a project on disk.

use crate::adapters;
use crate::db::Db;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::State;
use uuid::Uuid;

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}
fn uid() -> String {
    Uuid::new_v4().to_string()
}

pub fn log_activity(conn: &Connection, project_id: Option<&str>, entity_type: &str, entity_id: &str, action: &str, actor: &str, detail: Value) {
    let _ = conn.execute(
        "INSERT INTO activity (id, project_id, entity_type, entity_id, action, actor, detail, at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![uid(), project_id, entity_type, entity_id, action, actor, detail.to_string(), now()],
    );
}

/// Registers the canonical Cuentacolores repository as a Game Lab project if it exists on this
/// machine and is not registered yet. Idempotent. Never touches the repository.
pub fn ensure_cuentacolores(conn: &Connection) -> Option<String> {
    if let Ok(id) = conn.query_row("SELECT id FROM projects WHERE adapter_kind = 'cuentacolores' AND archived_at IS NULL", [], |r| r.get::<_, String>(0)) {
        return Some(id);
    }
    let root = adapters::canonical_root(&adapters::default_cuentacolores_root()?).ok()?;
    if !root.join("package.json").exists() || !root.join("tasks/QUEUE.md").exists() {
        return None;
    }
    let description = adapters::read_capped(&root, "CLAUDE.md")
        .and_then(|t| t.lines().find(|l| l.starts_with("Juego bilingüe")).map(|l| l.to_string()))
        .unwrap_or_default();
    let id = uid();
    let t = now();
    conn.execute(
        "INSERT INTO projects (id, name, department, status, client_id, description, priority, color, created_at, updated_at, is_sample, project_type, workspace_path, adapter_kind, adapter_config, goal)
         VALUES (?1, 'Cuentacolores', 'game', 'active', NULL, ?2, 'high', '#7a62ad', ?3, ?3, 0, 'game', ?4, 'cuentacolores', '{\"read_only\":true}', '')",
        params![id, description, t, root.to_string_lossy()],
    )
    .ok()?;
    log_activity(conn, Some(&id), "project", &id, "created", "system", json!({"adapter": "cuentacolores", "path": root.to_string_lossy(), "read_only": true}));
    Some(id)
}

struct ProjectRef {
    root: PathBuf,
    adapter: String,
}

fn project_ref(conn: &Connection, project_id: &str) -> Result<ProjectRef, String> {
    let (path, adapter): (Option<String>, String) = conn
        .query_row("SELECT workspace_path, adapter_kind FROM projects WHERE id = ?1", params![project_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| format!("project not found: {e}"))?;
    match path {
        Some(p) if adapter != "none" => Ok(ProjectRef { root: PathBuf::from(p), adapter }),
        _ => Err("this project has no workspace adapter, so there is nothing to scan".into()),
    }
}

/// Scans (read-only) and stores the snapshot. The database lock is not held during the scan.
pub fn scan_project_inner(db: &Db, project_id: &str) -> Result<Value, String> {
    let pr = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        project_ref(&conn, project_id)?
    };
    if pr.adapter == "folder" {
        return crate::knowledge::import_project(db, project_id);
    }
    let result = match pr.adapter.as_str() {
        "cuentacolores" => adapters::scan_cuentacolores(&pr.root),
        other => Err(format!("no adapter implemented for '{other}'")),
    };
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let t = now();
    match result {
        Ok(out) => {
            let git_head = out.snapshot["git"]["head"].as_str().map(String::from);
            let dirty = out.snapshot["git"]["dirty_count"].as_i64();
            conn.execute(
                "INSERT INTO project_snapshots (id, project_id, adapter_kind, scanned_at, ok, error, git_head, git_dirty, snapshot) VALUES (?1,?2,?3,?4,1,NULL,?5,?6,?7)",
                params![uid(), project_id, pr.adapter, t, git_head, dirty, out.snapshot.to_string()],
            )
            .map_err(|e| e.to_string())?;
            // Keep the most recent 20 snapshots per project.
            let _ = conn.execute(
                "DELETE FROM project_snapshots WHERE project_id = ?1 AND id NOT IN (SELECT id FROM project_snapshots WHERE project_id = ?1 ORDER BY scanned_at DESC LIMIT 20)",
                params![project_id],
            );
            let mut seen = vec![];
            for (path, kind, title, content) in &out.docs {
                seen.push(path.clone());
                let capped: String = content.chars().take(60_000).collect();
                let hash = adapters::content_hash(&capped);
                let existing: Option<String> = conn
                    .query_row("SELECT content_hash FROM context_items WHERE project_id = ?1 AND source_path = ?2", params![project_id, path], |r| r.get(0))
                    .ok();
                match existing {
                    Some(h) if h == hash => {
                        let _ = conn.execute("UPDATE context_items SET stale = 0 WHERE project_id = ?1 AND source_path = ?2", params![project_id, path]);
                    }
                    Some(_) => {
                        let _ = conn.execute(
                            "UPDATE context_items SET content = ?3, content_hash = ?4, size_bytes = ?5, stale = 0, updated_at = ?6 WHERE project_id = ?1 AND source_path = ?2",
                            params![project_id, path, capped, hash, content.len() as i64, t],
                        );
                    }
                    None => {
                        let _ = conn.execute(
                            "INSERT INTO context_items (id, project_id, kind, title, source_kind, source_path, content, content_hash, size_bytes, stale, discovered_at, updated_at)
                             VALUES (?1,?2,?3,?4,'adapter',?5,?6,?7,?8,0,?9,?9)",
                            params![uid(), project_id, kind, title, path, capped, hash, content.len() as i64, t],
                        );
                    }
                }
            }
            // Sources that vanished from the project become stale, they are never deleted.
            let mut stmt = conn.prepare("SELECT source_path FROM context_items WHERE project_id = ?1 AND source_kind = 'adapter'").map_err(|e| e.to_string())?;
            let all: Vec<String> = stmt.query_map(params![project_id], |r| r.get(0)).map_err(|e| e.to_string())?.flatten().collect();
            drop(stmt);
            for p in all.into_iter().filter(|p| !seen.contains(p)) {
                let _ = conn.execute("UPDATE context_items SET stale = 1 WHERE project_id = ?1 AND source_path = ?2", params![project_id, p]);
            }
            let _ = conn.execute("UPDATE projects SET last_scan_at = ?2 WHERE id = ?1", params![project_id, t]);
            log_activity(&conn, Some(project_id), "project", project_id, "scanned", &format!("adapter:{}", pr.adapter), json!({"docs": out.docs.len(), "queue": out.snapshot["queue"]["total"], "git_head": out.snapshot["git"]["head"]}));
            Ok(out.snapshot)
        }
        Err(e) => {
            let _ = conn.execute(
                "INSERT INTO project_snapshots (id, project_id, adapter_kind, scanned_at, ok, error, snapshot) VALUES (?1,?2,?3,?4,0,?5,'{}')",
                params![uid(), project_id, pr.adapter, t, e],
            );
            log_activity(&conn, Some(project_id), "project", project_id, "scan_failed", &format!("adapter:{}", pr.adapter), json!({"error": e}));
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn scan_project(app: tauri::AppHandle, project_id: String) -> Result<Value, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || scan_project_inner(&app.state::<Db>(), &project_id))
        .await
        .map_err(|e| e.to_string())?
}

pub fn latest_snapshot(conn: &Connection, project_id: &str) -> Option<(String, Value)> {
    conn.query_row(
        "SELECT scanned_at, snapshot FROM project_snapshots WHERE project_id = ?1 AND ok = 1 ORDER BY scanned_at DESC LIMIT 1",
        params![project_id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )
    .ok()
    .map(|(t, s)| (t, serde_json::from_str(&s).unwrap_or(Value::Null)))
}

#[tauri::command]
pub fn get_project_intel(db: State<Db>, project_id: String) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let project = conn
        .query_row(
            "SELECT name, department, status, description, workspace_path, adapter_kind, last_scan_at FROM projects WHERE id = ?1",
            params![project_id],
            |r| {
                Ok(json!({"name": r.get::<_, String>(0)?, "department": r.get::<_, String>(1)?, "status": r.get::<_, String>(2)?, "description": r.get::<_, String>(3)?,
                    "workspace_path": r.get::<_, Option<String>>(4)?, "adapter_kind": r.get::<_, String>(5)?, "last_scan_at": r.get::<_, Option<String>>(6)?}))
            },
        )
        .map_err(|e| e.to_string())?;
    let snapshot = latest_snapshot(&conn, &project_id);
    let mut stmt = conn
        .prepare("SELECT kind, title, source_path, size_bytes, stale, updated_at FROM context_items WHERE project_id = ?1 ORDER BY kind, title")
        .map_err(|e| e.to_string())?;
    let context: Vec<Value> = stmt
        .query_map(params![project_id], |r| {
            Ok(json!({"kind": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "source_path": r.get::<_, Option<String>>(2)?, "bytes": r.get::<_, Option<i64>>(3)?, "stale": r.get::<_, i64>(4)? == 1, "updated_at": r.get::<_, String>(5)?}))
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();
    drop(stmt);
    let mut stmt = conn
        .prepare("SELECT entity_type, action, actor, detail, at FROM activity WHERE project_id = ?1 ORDER BY at DESC, rowid DESC LIMIT 30")
        .map_err(|e| e.to_string())?;
    let activity: Vec<Value> = stmt
        .query_map(params![project_id], |r| {
            Ok(json!({"entity": r.get::<_, String>(0)?, "action": r.get::<_, String>(1)?, "actor": r.get::<_, String>(2)?, "detail": r.get::<_, String>(3)?, "at": r.get::<_, String>(4)?}))
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();
    Ok(json!({"project": project, "scanned_at": snapshot.as_ref().map(|s| s.0.clone()), "snapshot": snapshot.map(|s| s.1), "context": context, "activity": activity}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(tag: &str) -> (std::path::PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!("sos_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init(&dir);
        (dir, conn)
    }

    #[test]
    fn migrations_apply_once_and_back_up_first() {
        let (dir, conn) = temp_db("mig");
        let v: i64 = conn.query_row("SELECT MAX(version) FROM schema_migrations", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 5);
        crate::db::run_migrations(&conn, &dir.join("studio-os.db")).unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 5);
        assert!(dir.join("studio-os.db.bak-before-0001").exists());
        // new tables exist
        conn.execute("INSERT INTO chat_threads (id, department, project_id, created_at, updated_at) VALUES ('t','game',NULL,'x','x')", []).unwrap();
        assert!(conn.execute("INSERT INTO chat_threads (id, department, project_id, created_at, updated_at) VALUES ('t2','game',NULL,'x','x')", []).is_err(), "one thread per scope");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn leads_are_named_and_seeded_agents_keep_their_ids() {
        let (dir, conn) = temp_db("leads");
        let lead = |room: &str| -> String { conn.query_row("SELECT name FROM agents WHERE lead_of = ?1", [room], |r| r.get(0)).unwrap() };
        assert_eq!(
            ["studio", "game", "video", "app", "design", "clients", "media", "ai"].map(lead),
            ["Nora", "Pixel", "Dante", "Ada", "Vera", "Leo", "Coco", "Atlas"]
        );
        let total: i64 = conn.query_row("SELECT COUNT(*) FROM agents", [], |r| r.get(0)).unwrap();
        assert_eq!(total, 9 + 5, "nine seeded agents kept, five leads added");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chat_messages_refuse_unlabelled_usage() {
        let (dir, conn) = temp_db("usage");
        conn.execute("INSERT INTO chat_threads (id, department, created_at, updated_at) VALUES ('t','game','x','x')", []).unwrap();
        let bad = conn.execute("INSERT INTO chat_messages (id, thread_id, role, tokens_in, usage_source, created_at) VALUES ('m','t','assistant',10,'unavailable','x')", []);
        assert!(bad.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_stores_snapshot_and_context_without_touching_the_repo() {
        let (dir, conn) = temp_db("scan");
        let repo = dir.join("repo");
        std::fs::create_dir_all(repo.join("tasks")).unwrap();
        std::fs::create_dir_all(repo.join("docs")).unwrap();
        std::fs::write(repo.join("package.json"), r#"{"name":"mi-ciudad","scripts":{"check":"node tools/check.js"},"dependencies":{"pixi.js":"^8.23.0"}}"#).unwrap();
        std::fs::write(repo.join("tasks/QUEUE.md"), "| id | estado | quién | qué | depende |\n|---|---|---|---|---|\n| T1 | doing | Claude | Algo | |\n").unwrap();
        std::fs::write(repo.join("CLAUDE.md"), "# x\n\nJuego bilingüe de prueba\n").unwrap();
        let id = uid();
        conn.execute(
            "INSERT INTO projects (id, name, department, status, description, priority, created_at, updated_at, is_sample, workspace_path, adapter_kind) VALUES (?1,'T','game','active','','high','x','x',0,?2,'cuentacolores')",
            params![id, repo.to_string_lossy()],
        )
        .unwrap();
        let before: Vec<_> = std::fs::read_dir(&repo).unwrap().flatten().map(|e| e.file_name()).collect();
        let db = Db(std::sync::Mutex::new(conn));
        let snap = scan_project_inner(&db, &id).unwrap();
        assert_eq!(snap["queue"]["doing"], 1);
        assert_eq!(snap["package"]["pixi"], "^8.23.0");
        let c = db.0.lock().unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM context_items WHERE project_id = ?1", params![id], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        let after: Vec<_> = std::fs::read_dir(&repo).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(before.len(), after.len(), "scan must not create files in the project");
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
