//! Capability discovery with truthful levels.
//!
//! installed: the file or binary exists. available: a check ran just now and succeeded.
//! tested: a functional test succeeded and was recorded. working: it was used in real work and
//! the result was kept. Nothing is promoted without evidence, and nothing here executes work for
//! an agent: skills are instruction text a model can be given; tools are listed, not wired in.

use crate::db::Db;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Actions that always need an explicit human yes, whatever the capability.
pub const APPROVAL_CLASSES: &[&str] = &["external_communication", "publishing", "commit_or_push", "destructive_change", "spending"];

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Splits `---` frontmatter into (name, description). Tolerant: quoted values, missing fields.
pub fn parse_frontmatter(text: &str) -> (Option<String>, Option<String>) {
    let mut lines = text.lines();
    if lines.next().map(|l| l.trim()) != Some("---") {
        return (None, None);
    }
    let (mut name, mut desc) = (None, None);
    for l in lines {
        if l.trim() == "---" {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            let v = v.trim().trim_matches('"').trim_matches('\'').to_string();
            match k.trim() {
                "name" => name = Some(v),
                "description" => desc = Some(v),
                _ => {}
            }
        }
    }
    (name, desc)
}

/// The instructions of a skill without its frontmatter, capped.
pub fn skill_body(path: &Path, cap: usize) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let body = match text.strip_prefix("---") {
        Some(rest) => rest.split_once("\n---").map(|(_, b)| b.to_string()).unwrap_or(text.clone()),
        None => text,
    };
    Some(body.trim().chars().take(cap).collect())
}

struct Found {
    id: String,
    kind: &'static str,
    name: String,
    source: &'static str,
    department: Option<&'static str>,
    description: String,
    path: Option<String>,
    level: &'static str,
    evidence: String,
    approvals: Vec<&'static str>,
}

fn run_quick(cmd: &str, args: &[&str], secs: u64) -> Option<String> {
    let mut child = Command::new(cmd).args(args).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(st) if st.success() => {
                let mut s = String::new();
                use std::io::Read;
                child.stdout.take()?.read_to_string(&mut s).ok()?;
                return Some(s.trim().to_string());
            }
            Some(_) => return None,
            None if start.elapsed() > Duration::from_secs(secs) => {
                let _ = child.kill();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(40)),
        }
    }
}

pub struct Detected(Vec<Found>);
pub fn discover_public() -> Detected {
    Detected(discover())
}
pub fn refresh_found(conn: &Connection, d: Detected) {
    refresh_with(conn, d.0);
}

fn discover() -> Vec<Found> {
    let mut out = vec![];
    let Some(home) = home() else { return out };

    // Criterio design and research skills: instruction files, read from the Criterio repository.
    let skills_dir = home.join("UX-AI/ux-ai/skills");
    if let Ok(rd) = std::fs::read_dir(&skills_dir) {
        let mut dirs: Vec<_> = rd.flatten().filter(|e| e.path().join("SKILL.md").is_file()).collect();
        dirs.sort_by_key(|e| e.file_name());
        for e in dirs {
            let p = e.path().join("SKILL.md");
            let Ok(text) = std::fs::read_to_string(&p) else { continue };
            let (name, desc) = parse_frontmatter(&text);
            let name = name.unwrap_or_else(|| e.file_name().to_string_lossy().to_string());
            out.push(Found {
                id: format!("skill:criterio:{name}"),
                kind: "skill",
                name,
                source: "criterio",
                department: Some("design"),
                description: desc.unwrap_or_default(),
                path: Some(p.to_string_lossy().to_string()),
                level: "available",
                evidence: "SKILL.md present and readable. It is guidance for a model, not a program Studio OS runs.".into(),
                approvals: vec![],
            });
        }
    }

    // Criterio Studio desktop app.
    let app = home.join("UX-AI/ux-ai/studio/dist/mac-arm64/Criterio Studio.app");
    out.push(Found {
        id: "app:criterio:criterio-studio".into(),
        kind: "app",
        name: "Criterio Studio".into(),
        source: "criterio",
        department: Some("design"),
        description: "Desktop environment for the Criterio design capabilities.".into(),
        path: app.exists().then(|| app.to_string_lossy().to_string()),
        level: if app.exists() { "installed" } else { "missing" },
        evidence: if app.exists() { "App bundle found. Studio OS has no way to drive it yet.".into() } else { "App bundle not found.".into() },
        approvals: vec![],
    });

    // Browser automation (Playwright).
    let pw = ["/opt/homebrew/bin/playwright", "/usr/local/bin/playwright"].iter().map(PathBuf::from).find(|p| p.exists());
    let (pw_level, pw_ev) = match &pw {
        Some(p) => match run_quick(&p.to_string_lossy(), &["--version"], 10) {
            Some(v) => ("available", format!("{v}. No agent calls it yet; the on-demand test checks that a headless browser launches.")),
            None => ("installed", "Binary found but --version did not succeed.".into()),
        },
        None => ("missing", "playwright binary not found in /opt/homebrew/bin or /usr/local/bin.".into()),
    };
    out.push(Found {
        id: "tool:playwright:playwright".into(),
        kind: "tool",
        name: "Playwright browser automation".into(),
        source: "playwright",
        department: None,
        description: "Headless browser control for page checks, screenshots and scripted flows.".into(),
        path: pw.map(|p| p.to_string_lossy().to_string()),
        level: pw_level,
        evidence: pw_ev,
        approvals: vec!["external_communication", "publishing", "destructive_change"],
    });

    // OpenCode CLI (model execution used by chat and the AI Lab).
    let oc = home.join(".opencode/bin/opencode");
    out.push(Found {
        id: "tool:opencode:opencode".into(),
        kind: "tool",
        name: "OpenCode CLI".into(),
        source: "opencode",
        department: Some("ai"),
        description: "Runs models for room chat and AI Lab benchmarks.".into(),
        path: oc.exists().then(|| oc.to_string_lossy().to_string()),
        level: if !oc.exists() { "missing" } else if run_quick(&oc.to_string_lossy(), &["--version"], 10).is_some() { "available" } else { "installed" },
        evidence: if oc.exists() { "Binary found.".into() } else { "Binary not found.".into() },
        approvals: vec!["spending"],
    });

    // Other agent runtimes: found and versioned, but not wired to run work. Saying so is the point.
    for (bin, label, extra) in [
        ("claude", "Claude CLI", "Subscription or API billed by Anthropic. Not wired into Studio OS: a run would be an external, billed provider and needs your policy decision."),
        ("codex", "Codex CLI", "Billed by OpenAI. Not wired into Studio OS."),
        ("vibe", "Mistral Vibe CLI", "Billed by Mistral. Not wired into Studio OS."),
    ] {
        let p = ["/.local/bin/", "/opt/homebrew/bin/", "/usr/local/bin/"].iter().map(|d| if d.starts_with('/') && d.starts_with("/.") { home.join(&d[1..]).join(bin) } else { PathBuf::from(d).join(bin) }).find(|p| p.exists());
        let ver = p.as_ref().and_then(|p| run_quick(&p.to_string_lossy(), &["--version"], 10));
        out.push(Found {
            id: format!("tool:{bin}:{bin}"), kind: "tool", name: label.into(), source: "agent-runtime", department: None,
            description: "Agent command line found on this machine.".into(),
            path: p.map(|p| p.to_string_lossy().to_string()),
            level: if ver.is_some() { "available" } else { "missing" },
            evidence: match &ver { Some(v) => format!("{v}. {extra}"), None => "Not found or did not answer --version.".into() },
            approvals: vec!["spending", "external_communication"],
        });
    }
    let ollama = run_quick("/usr/bin/curl", &["-s", "-m", "3", "http://127.0.0.1:11434/api/version"], 5);
    out.push(Found {
        id: "tool:ollama:ollama".into(), kind: "provider", name: "Ollama (local models)".into(), source: "ollama", department: Some("ai"),
        description: "Local model server. Models and benchmark scores live in the AI Lab.".into(), path: None,
        level: if ollama.is_some() { "available" } else { "missing" },
        evidence: ollama.map(|v| format!("answering on 127.0.0.1:11434: {v}")).unwrap_or_else(|| "Not answering on 127.0.0.1:11434.".into()),
        approvals: vec![],
    });
    // Production Hub (asset pipeline of Cuentacolores). Presence only: Studio OS never reads its token.
    let hub = home.join("Estudio/hub/server.py");
    let hub_running = run_quick("/usr/bin/curl", &["-s", "-m", "4", "http://maxi.local:8800/api/health"], 6).map(|s| s.contains("\"ok\"")).unwrap_or(false);
    out.push(Found {
        id: "tool:hub:production-hub".into(),
        kind: "tool",
        name: "Production Hub (asset pipeline)".into(),
        source: "hub",
        department: Some("game"),
        description: "Existing image Hub and asset pipeline used by Cuentacolores. Not recreated by Studio OS.".into(),
        path: hub.exists().then(|| hub.to_string_lossy().to_string()),
        level: if !hub.exists() { "missing" } else if hub_running { "available" } else { "installed" },
        evidence: if !hub.exists() { "server.py not found.".into() } else if hub_running { "The Hub answers on maxi.local:8800 (health check, no token). Pixel reads it through the project's own tool.".into() } else { "server.py found; the Hub did not answer on maxi.local:8800.".into() },
        approvals: vec!["publishing", "commit_or_push"],
    });
    out
}

/// Re-reads the machine and updates the table, keeping test records. `working` is derived from usage.
pub fn refresh(conn: &Connection) {
    refresh_with(conn, discover());
}

/// Detection can run subprocesses, so callers on the app path run `discover()` before taking the lock.
fn refresh_with(conn: &Connection, found: Vec<Found>) {
    let t = now();
    let mut seen = vec![];
    for f in &found {
        seen.push(f.id.clone());
        let _ = conn.execute(
            "INSERT INTO capabilities (id, kind, name, source, department, description, path, level, evidence, checked_at, requires_approval)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(id) DO UPDATE SET name=?3, department=?5, description=?6, path=?7, level=?8, evidence=?9, checked_at=?10, requires_approval=?11",
            params![f.id, f.kind, f.name, f.source, f.department, f.description, f.path, f.level, f.evidence, t, json!(f.approvals).to_string()],
        );
    }
    // Anything no longer found is marked missing, never silently deleted.
    if let Ok(mut st) = conn.prepare("SELECT id FROM capabilities") {
        let ids: Vec<String> = st.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()).unwrap_or_default();
        for id in ids.into_iter().filter(|i| !seen.contains(i)) {
            let _ = conn.execute("UPDATE capabilities SET level = 'missing', evidence = 'no longer found on this machine', checked_at = ?2 WHERE id = ?1", params![id, t]);
        }
    }
    promote(conn);
}

/// Levels that come from records, not from the machine: tested (a recorded test) and working (real use).
fn promote(conn: &Connection) {
    // A recorded successful functional test promotes available -> tested.
    let _ = conn.execute("UPDATE capabilities SET level = 'tested' WHERE level = 'available' AND test_result = 'ok'", []);
    // Skills and models used in an answer that was kept are `working`.
    if let Ok(mut st) = conn.prepare("SELECT route FROM chat_messages WHERE role = 'assistant' AND status = 'done'") {
        let routes: Vec<String> = st.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()).unwrap_or_default();
        for r in routes {
            if let Ok(v) = serde_json::from_str::<Value>(&r) {
                for s in v["skills"].as_array().cloned().unwrap_or_default() {
                    if let Some(name) = s["name"].as_str() {
                        let _ = conn.execute(
                            "UPDATE capabilities SET level = 'working', evidence = 'used in a chat answer that was kept' WHERE kind = 'skill' AND name = ?1 AND level != 'missing'",
                            params![name],
                        );
                    }
                }
                if let Some(m) = v["model"]["ref"].as_str() {
                    if m.starts_with("opencode/") || m.starts_with("rayito/") {
                        let _ = conn.execute("UPDATE capabilities SET level = 'working', evidence = 'produced a chat answer that was kept' WHERE id = 'tool:opencode:opencode' AND level != 'missing'", []);
                    }
                }
            }
        }
    }
}

/// Picks at most one skill whose description clearly matches the request. Needs real word overlap.
pub fn select_skill(conn: &Connection, owner: &str, text: &str) -> Option<Value> {
    if owner != "design" {
        return None;
    }
    let q = crate::chat::tokens(text);
    let mut st = conn.prepare("SELECT name, source, description, path, level FROM capabilities WHERE kind = 'skill' AND level IN ('available','tested','working')").ok()?;
    let rows: Vec<(String, String, String, String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, Option<String>>(3)?.unwrap_or_default(), r.get(4)?))).ok()?.flatten().collect();
    let best = rows
        .into_iter()
        .map(|(n, s, d, p, l)| (crate::chat::overlap(&q, &format!("{} {}", n.replace('-', " "), d)), n, s, d, p, l))
        .filter(|(score, ..)| *score >= 3)
        .max_by_key(|(score, ..)| *score)?;
    Some(json!({"name": best.1, "source": best.2, "description": best.3, "path": best.4, "level": best.5, "match_score": best.0}))
}

#[tauri::command]
pub async fn capabilities_list(app: tauri::AppHandle) -> Result<Value, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        // Detection runs outside the lock; only the table update holds it.
        let found = discover();
        let db = app.state::<Db>();
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        refresh_with(&conn, found);
        list(&conn)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn list(conn: &Connection) -> Result<Value, String> {
    let mut st = conn
        .prepare("SELECT id, kind, name, source, department, description, path, level, evidence, checked_at, tested_at, test_result, requires_approval FROM capabilities ORDER BY CASE kind WHEN 'tool' THEN 0 WHEN 'app' THEN 1 WHEN 'provider' THEN 2 ELSE 3 END, source, name")
        .map_err(|e| e.to_string())?;
    let rows: Vec<Value> = st
        .query_map([], |r| {
            Ok(json!({"id": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "source": r.get::<_, String>(3)?, "department": r.get::<_, Option<String>>(4)?,
                "description": r.get::<_, String>(5)?, "path": r.get::<_, Option<String>>(6)?, "level": r.get::<_, String>(7)?, "evidence": r.get::<_, String>(8)?,
                "checked_at": r.get::<_, Option<String>>(9)?, "tested_at": r.get::<_, Option<String>>(10)?, "test_result": r.get::<_, Option<String>>(11)?,
                "requires_approval": serde_json::from_str::<Value>(&r.get::<_, String>(12)?).unwrap_or(json!([]))}))
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();
    Ok(json!({"capabilities": rows, "approval_classes": APPROVAL_CLASSES}))
}

/// A real functional test, run only when the user asks. Only Playwright has one today.
#[tauri::command]
pub async fn capability_test(app: tauri::AppHandle, id: String) -> Result<Value, String> {
    use tauri::Manager;
    if id != "tool:playwright:playwright" {
        return Err("no functional test exists for this capability".into());
    }
    let path: Option<String> = {
        let db = app.state::<Db>();
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        conn.query_row("SELECT path FROM capabilities WHERE id = ?1", params![id], |r| r.get(0)).map_err(|e| e.to_string())?
    };
    let bin = path.ok_or("playwright is not installed")?;
    let id2 = id.clone();
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // Launches headless Chromium on a blank page and writes one screenshot into a temp folder.
        let dir = std::env::temp_dir().join(format!("studio-os-cap-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let shot = dir.join("probe.png");
        let started = Instant::now();
        let ok = run_quick(&bin, &["screenshot", "--browser", "chromium", "about:blank", &shot.to_string_lossy()], 60).is_some() && shot.exists();
        let ms = started.elapsed().as_millis();
        let _ = std::fs::remove_dir_all(&dir);
        let db = app2.state::<Db>();
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        let (res, ev) = if ok { ("ok", format!("headless Chromium launched and produced a screenshot in {ms} ms")) } else { ("failed", format!("headless screenshot did not succeed after {ms} ms")) };
        conn.execute("UPDATE capabilities SET test_result = ?2, tested_at = ?3, evidence = ?4 WHERE id = ?1", params![id2, res, now(), ev]).map_err(|e| e.to_string())?;
        promote(&conn);
        Ok(json!({"id": id2, "result": res, "evidence": ev}))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_is_parsed_tolerantly() {
        let (n, d) = parse_frontmatter("---\nname: critique\ndescription: \"Use when a designer wants feedback\"\n---\n# Body");
        assert_eq!(n.as_deref(), Some("critique"));
        assert_eq!(d.as_deref(), Some("Use when a designer wants feedback"));
        assert_eq!(parse_frontmatter("# no frontmatter"), (None, None));
    }

    #[test]
    fn skill_body_drops_frontmatter_and_is_capped() {
        let dir = std::env::temp_dir().join(format!("sos_cap_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("SKILL.md");
        std::fs::write(&p, "---\nname: x\ndescription: y\n---\n# Rules\nDo the thing carefully.").unwrap();
        let b = skill_body(&p, 12).unwrap();
        assert_eq!(b, "# Rules\nDo t");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skill_selection_needs_real_overlap_and_the_design_room() {
        let dir = std::env::temp_dir().join(format!("sos_cap2_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = crate::db::init(&dir);
        c.execute("INSERT INTO capabilities (id, kind, name, source, description, level) VALUES ('skill:criterio:critique','skill','critique','criterio','Use when a designer wants feedback on a design: critique this screen, review this flow, is this good','available')", []).unwrap();
        assert!(select_skill(&c, "design", "please critique this screen and review this flow for feedback").is_some());
        assert!(select_skill(&c, "design", "hola qué tal").is_none());
        assert!(select_skill(&c, "game", "please critique this screen and review this flow for feedback").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_stays_missing_and_levels_are_not_promoted_without_evidence() {
        let dir = std::env::temp_dir().join(format!("sos_cap3_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let c = crate::db::init(&dir);
        c.execute("INSERT INTO capabilities (id, kind, name, source, level) VALUES ('tool:x:ghost','tool','ghost','x','available')", []).unwrap();
        refresh(&c);
        let lvl: String = c.query_row("SELECT level FROM capabilities WHERE id='tool:x:ghost'", [], |r| r.get(0)).unwrap();
        assert_eq!(lvl, "missing");
        // No test record, no chat use: playwright must not be 'tested' or 'working'.
        let l: Option<String> = c.query_row("SELECT level FROM capabilities WHERE id='tool:playwright:playwright'", [], |r| r.get(0)).ok();
        if let Some(l) = l { assert!(l == "available" || l == "installed" || l == "missing"); }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
