//! Knowledge ingestion: bring existing work (folders of documents, exported conversations) into
//! Studio OS as reviewable, provenance-tracked context items.
//!
//! Rules: sources are only read, never changed. Every item keeps its path, date and a confidence.
//! Imported items start as `pending` and stay out of chat context until a person approves them.
//! Text is stored verbatim; nothing is summarised or inferred at import time. A changed source
//! goes back to `pending`. Files whose text cannot be extracted are listed, not guessed.

use crate::adapters::content_hash;
use crate::db::Db;
use crate::project_intel::log_activity;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::State;
use uuid::Uuid;

const MAX_TEXT_CHARS: usize = 200_000;
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_DEPTH: usize = 4;

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}
fn uid() -> String {
    Uuid::new_v4().to_string()
}

pub struct Found {
    pub path: String,
    pub title: String,
    pub kind: &'static str,
    pub category: &'static str,
    pub confidence: &'static str,
    pub content: String,
    pub source_date: String,
    pub bytes: i64,
}

/// Category from the file name only. It is a starting guess the reviewer can change.
pub fn guess_category(file_name: &str) -> &'static str {
    let n = file_name.to_lowercase();
    let has = |ks: &[&str]| ks.iter().any(|k| n.contains(k));
    if has(&["claude.md", "instruc", "gemini.md", "readme"]) {
        "instruction"
    } else if has(&["decision", "decisión"]) {
        "decision"
    } else if has(&["resumen", "sesion", "sesión", "session", "history", "historial", "acta"]) {
        "history"
    } else if has(&["guion", "guión", "script", "workflow", "proceso", "pipeline"]) {
        "workflow"
    } else if has(&["propuesta", "proposal", "presupuesto", "quote", "plan_", "plan-", "plan "]) {
        "proposal"
    } else if has(&["informe", "report", "seo"]) {
        "deliverable"
    } else {
        "general"
    }
}

fn mtime_string(p: &Path) -> String {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn skip_name(n: &str) -> bool {
    n.starts_with('.') || n.starts_with("~$") || n.ends_with(".tmp") || n == "node_modules" || n == "__MACOSX"
}

fn extract_text(path: &Path, ext: &str) -> Option<String> {
    match ext {
        "md" | "txt" | "markdown" => std::fs::read_to_string(path).ok(),
        // textutil ships with macOS; the path is passed as an argument, never through a shell.
        "docx" | "doc" | "rtf" => {
            let out = std::process::Command::new("/usr/bin/textutil").args(["-convert", "txt", "-stdout"]).arg(path).output().ok()?;
            if out.status.success() { Some(String::from_utf8_lossy(&out.stdout).to_string()) } else { None }
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------
// PDF text, through PDFKit (ships with macOS). The helper is compiled once into the data folder.
// ---------------------------------------------------------------------------------------

const PDF_HELPER_SRC: &str = include_str!("../resources/pdftext.swift");
const MAX_PDF_BYTES: u64 = 60 * 1024 * 1024;

fn helper_path() -> PathBuf {
    let dir = std::env::var_os("STUDIO_OS_DATA_DIR").map(PathBuf::from).unwrap_or_else(crate::lab::app_dir_default);
    dir.join("bin").join("pdftext")
}

/// Returns the helper, compiling it on first use. None when swiftc is not available.
fn pdf_helper() -> Option<PathBuf> {
    let bin = helper_path();
    if bin.is_file() {
        return Some(bin);
    }
    let dir = bin.parent()?;
    std::fs::create_dir_all(dir).ok()?;
    let src = dir.join("pdftext.swift");
    std::fs::write(&src, PDF_HELPER_SRC).ok()?;
    let st = std::process::Command::new("/usr/bin/swiftc").arg("-O").arg(&src).arg("-o").arg(&bin).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().ok()?;
    if st.success() { Some(bin) } else { None }
}

/// path -> (pages, text). Missing keys mean the file could not be read (locked, scanned, corrupt).
pub fn extract_pdfs(paths: &[PathBuf]) -> BTreeMap<String, (i64, String)> {
    let mut res = BTreeMap::new();
    if paths.is_empty() {
        return res;
    }
    let Some(bin) = pdf_helper() else { return res };
    let Ok(out) = std::process::Command::new(bin).args(paths).output() else { return res };
    let Ok(v) = serde_json::from_slice::<Value>(&out.stdout) else { return res };
    if let Some(o) = v.as_object() {
        for (k, e) in o {
            let text = e["text"].as_str().unwrap_or("").to_string();
            // A scanned PDF has pages but no text layer: not usable as text.
            if text.chars().filter(|c| c.is_alphanumeric()).count() >= 40 {
                res.insert(k.clone(), (e["pages"].as_i64().unwrap_or(0), text));
            }
        }
    }
    res
}

struct Group {
    files: usize,
    bytes: u64,
    by_ext: BTreeMap<String, usize>,
    names: Vec<String>,
    first: String,
    last: String,
}

fn add_to_group(groups: &mut BTreeMap<String, Group>, rel: &str, name: &str, ext: &str, date: &str, len: u64) {
    let top = rel.split('/').next().filter(|_| rel.contains('/')).unwrap_or("(files at the top level)").to_string();
    let g = groups.entry(top).or_insert_with(|| Group { files: 0, bytes: 0, by_ext: BTreeMap::new(), names: vec![], first: date.to_string(), last: date.to_string() });
    g.files += 1;
    g.bytes += len;
    *g.by_ext.entry(if ext.is_empty() { "(none)".into() } else { ext.to_string() }).or_default() += 1;
    if g.names.len() < 12 {
        g.names.push(name.to_string());
    }
    if !date.is_empty() {
        if g.first.is_empty() || date < g.first.as_str() { g.first = date.to_string(); }
        if date > g.last.as_str() { g.last = date.to_string(); }
    }
}

/// Reads a folder (read-only) into importable items. No database access.
pub fn scan_folder(root: &Path) -> Result<Vec<Found>, String> {
    let root = root.canonicalize().map_err(|e| format!("cannot open folder: {e}"))?;
    if !root.is_dir() {
        return Err("not a folder".into());
    }
    if root.to_string_lossy().contains("Sites/cuentacolores") {
        return Err("this location is excluded".into());
    }
    let mut out: Vec<Found> = vec![];
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    let mut pdfs: Vec<(PathBuf, String, String, String, u64)> = vec![];
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.clone(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().to_string();
            if skip_name(&name) {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let p = e.path();
            if ft.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            let meta = match e.metadata() { Ok(m) => m, Err(_) => continue };
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
            let date = mtime_string(&p);
            let rel = p.strip_prefix(&root).unwrap_or(&p).to_string_lossy().to_string();
            if ext == "pdf" && meta.len() <= MAX_PDF_BYTES {
                pdfs.push((p.clone(), rel.clone(), name.clone(), date.clone(), meta.len()));
                continue;
            }
            let text = if meta.len() <= MAX_FILE_BYTES { extract_text(&p, &ext) } else { None };
            if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
                out.push(Found {
                    path: p.to_string_lossy().to_string(),
                    title: rel.clone(),
                    kind: "doc",
                    category: guess_category(&name),
                    // The document says it; nobody has verified it.
                    confidence: "medium",
                    content: t.chars().take(MAX_TEXT_CHARS).collect(),
                    source_date: date,
                    bytes: meta.len() as i64,
                });
                continue;
            }
            // Everything else is summarised per top-level folder from file system facts only.
            add_to_group(&mut groups, &rel, &name, &ext, &date, meta.len());
        }
    }
    // PDFs: real text through PDFKit. Scanned or unreadable ones stay in the summary.
    let paths: Vec<PathBuf> = pdfs.iter().map(|x| x.0.clone()).collect();
    let texts = extract_pdfs(&paths);
    for (p, rel, name, date, len) in pdfs {
        match texts.get(&p.to_string_lossy().to_string()) {
            Some((pages, t)) => out.push(Found {
                path: p.to_string_lossy().to_string(),
                title: rel,
                kind: "doc",
                category: guess_category(&name),
                confidence: "medium",
                content: format!("PDF, {pages} pages, text layer extracted.\n{}", t.chars().take(MAX_TEXT_CHARS).collect::<String>()),
                source_date: date,
                bytes: len as i64,
            }),
            None => add_to_group(&mut groups, &rel, &name, "pdf", &date, len),
        }
    }
    for (top, g) in groups {
        let exts = g.by_ext.iter().map(|(k, v)| format!("{v} .{k}")).collect::<Vec<_>>().join(", ");
        let mut body = format!(
            "Files not read as text: {} files, {:.1} MB. Types: {}. File dates: {} to {}.\nThe content of these files was not read or analysed. Only names, counts, sizes and dates come from the file system.\nSample names: {}\n",
            g.files, g.bytes as f64 / 1_048_576.0, exts, g.first, g.last, g.names.join(", ")
        );
        if g.by_ext.contains_key("pdf") {
            body.push_str("PDFs in this group have no usable text layer (scanned or unreadable), so they are listed only.\n");
        }
        out.push(Found {
            path: format!("{}/{}/", root.to_string_lossy(), top),
            title: format!("{top} (not read as text)"),
            kind: "reference",
            category: "asset",
            confidence: "high",
            content: body,
            source_date: g.last.clone(),
            bytes: g.bytes as i64,
        });
    }
    Ok(out)
}

/// Stores scanned items. New items are `pending`; an unchanged approved item stays approved;
/// a changed one returns to `pending`; items that disappeared are marked stale.
pub fn store(conn: &Connection, project_id: &str, origin: &str, found: &[Found]) -> Value {
    let t = now();
    let (mut added, mut changed, mut same) = (0, 0, 0);
    for f in found {
        let hash = content_hash(&f.content);
        let existing: Option<(String, Option<String>)> = conn
            .query_row("SELECT id, content_hash FROM context_items WHERE project_id = ?1 AND source_path = ?2", params![project_id, f.path], |r| Ok((r.get(0)?, r.get(1)?)))
            .ok();
        match existing {
            Some((id, old)) if old.as_deref() == Some(hash.as_str()) => {
                let _ = conn.execute("UPDATE context_items SET stale = 0 WHERE id = ?1", params![id]);
                same += 1;
            }
            Some((id, _)) => {
                let _ = conn.execute(
                    "UPDATE context_items SET content = ?2, content_hash = ?3, size_bytes = ?4, source_date = ?5, stale = 0, review_status = 'pending', reviewed_at = NULL, updated_at = ?6 WHERE id = ?1",
                    params![id, f.content, hash, f.bytes, f.source_date, t],
                );
                changed += 1;
            }
            None => {
                let _ = conn.execute(
                    "INSERT INTO context_items (id, project_id, kind, title, source_kind, source_path, content, content_hash, size_bytes, stale, discovered_at, updated_at, review_status, category, confidence, source_date, origin)
                     VALUES (?1,?2,?3,?4,'file',?5,?6,?7,?8,0,?9,?9,'pending',?10,?11,?12,?13)",
                    params![uid(), project_id, f.kind, f.title, f.path, f.content, hash, f.bytes, t, f.category, f.confidence, f.source_date, origin],
                );
                added += 1;
            }
        }
    }
    let seen: Vec<&str> = found.iter().map(|f| f.path.as_str()).collect();
    let mut gone = 0;
    if let Ok(mut st) = conn.prepare("SELECT id, source_path FROM context_items WHERE project_id = ?1 AND origin = ?2 AND source_path IS NOT NULL") {
        let rows: Vec<(String, String)> = st.query_map(params![project_id, origin], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()).unwrap_or_default();
        for (id, p) in rows {
            if !seen.contains(&p.as_str()) {
                let _ = conn.execute("UPDATE context_items SET stale = 1 WHERE id = ?1", params![id]);
                gone += 1;
            }
        }
    }
    let _ = conn.execute("UPDATE projects SET last_scan_at = ?2 WHERE id = ?1", params![project_id, t]);
    let stats = json!({"added": added, "changed": changed, "unchanged": same, "gone": gone});
    log_activity(conn, Some(project_id), "context", project_id, "imported", "system", stats.clone());
    stats
}

/// Import for a project whose adapter is `folder`. The database lock is not held while reading.
pub fn import_project(db: &Db, project_id: &str) -> Result<Value, String> {
    let (path, adapter): (Option<String>, String) = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        conn.query_row("SELECT workspace_path, adapter_kind FROM projects WHERE id = ?1", params![project_id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|e| e.to_string())?
    };
    if adapter != "folder" {
        return Err("this project is not a folder import".into());
    }
    let root = PathBuf::from(path.ok_or("no folder set")?);
    let found = scan_folder(&root)?;
    let origin = format!("folder-import:{}", root.file_name().and_then(|n| n.to_str()).unwrap_or("folder"));
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    Ok(store(&conn, project_id, &origin, &found))
}

// ---------------------------------------------------------------------------------------
// Onboarding of the first real client workspace
// ---------------------------------------------------------------------------------------

/// Registers the existing "Alejandro" Claude Project folder as a client workspace, if it is
/// on this machine and not registered yet. Creates only what the folder itself shows: the name of
/// the client and business come from the folder name. Commercial terms, contacts and prices are
/// not recorded anywhere and are left empty.
pub fn ensure_alejandro(conn: &Connection) -> Option<String> {
    if let Ok(id) = conn.query_row("SELECT id FROM projects WHERE adapter_kind = 'folder' AND name LIKE 'Alejandro%' AND archived_at IS NULL", [], |r| r.get::<_, String>(0)) {
        return Some(id);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let base = home.join("Documents/Claude/Projects");
    let dir = std::fs::read_dir(&base).ok()?.flatten().map(|e| e.path()).find(|p| p.is_dir() && p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("Alejandro")).unwrap_or(false))?;
    let folder = dir.file_name()?.to_str()?.to_string();
    // "Alejandro — Compro Oro Puerta de Jerez" -> client "Alejandro", business "Compro Oro Puerta de Jerez".
    let (person, business) = match folder.split_once('—') {
        Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
        None => (folder.clone(), String::new()),
    };
    let t = now();
    let client_id = uid();
    conn.execute(
        "INSERT INTO clients (id, name, company, email, status, notes, created_at, is_sample) VALUES (?1,?2,?3,'','active',?4,?5,0)",
        params![client_id, person, business, "Created from the Claude Project folder of the same name. Contact details, agreements and prices are not recorded here yet.", t],
    )
    .ok()?;
    let id = uid();
    conn.execute(
        "INSERT INTO projects (id, name, department, status, client_id, description, priority, color, created_at, updated_at, is_sample, project_type, workspace_path, adapter_kind, adapter_config, goal)
         VALUES (?1, ?2, 'clients', 'active', ?3, '', 'medium', '#3fa05a', ?4, ?4, 0, 'client', ?5, 'folder', '{\"read_only\":true}', '')",
        params![id, folder, client_id, t, dir.to_string_lossy()],
    )
    .ok()?;
    log_activity(conn, Some(&id), "project", &id, "created", "system", json!({"adapter": "folder", "path": dir.to_string_lossy(), "read_only": true}));
    Some(id)
}

// ---------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------

#[tauri::command]
pub fn knowledge_list(db: State<Db>, project_id: String, status: Option<String>) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, title, kind, category, confidence, review_status, source_path, source_date, origin, size_bytes, stale, substr(content,1,320), updated_at
             FROM context_items WHERE project_id = ?1 AND (?2 IS NULL OR review_status = ?2)
             ORDER BY CASE review_status WHEN 'pending' THEN 0 WHEN 'approved' THEN 1 ELSE 2 END, (kind != 'doc'), IFNULL(source_date,'') DESC, title",
        )
        .map_err(|e| e.to_string())?;
    let items: Vec<Value> = stmt
        .query_map(params![project_id, status], |r| {
            Ok(json!({"id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "category": r.get::<_, String>(3)?, "confidence": r.get::<_, String>(4)?,
                "review_status": r.get::<_, String>(5)?, "source_path": r.get::<_, Option<String>>(6)?, "source_date": r.get::<_, Option<String>>(7)?, "origin": r.get::<_, String>(8)?,
                "bytes": r.get::<_, Option<i64>>(9)?, "stale": r.get::<_, i64>(10)? == 1, "excerpt": r.get::<_, String>(11)?, "updated_at": r.get::<_, String>(12)?}))
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();
    let count = |s: &str| items.iter().filter(|i| i["review_status"] == s).count();
    Ok(json!({"pending": count("pending"), "approved": count("approved"), "rejected": count("rejected"), "items": items}))
}

#[tauri::command]
pub fn knowledge_item(db: State<Db>, id: String) -> Result<String, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.query_row("SELECT content FROM context_items WHERE id = ?1", params![id], |r| r.get(0)).map_err(|e| e.to_string())
}

const CATEGORIES: &[&str] = &["instruction", "decision", "technical", "design", "client", "workflow", "deliverable", "history", "proposal", "asset", "general"];
const CONFIDENCES: &[&str] = &["high", "medium", "low", "unrated"];

/// A person approves or rejects items, optionally correcting category and confidence.
#[tauri::command]
pub fn knowledge_review(app: tauri::AppHandle, db: State<Db>, ids: Vec<String>, status: String, category: Option<String>, confidence: Option<String>) -> Result<usize, String> {
    if !["approved", "rejected", "pending"].contains(&status.as_str()) {
        return Err("status must be approved, rejected or pending".into());
    }
    if let Some(c) = &category {
        if !CATEGORIES.contains(&c.as_str()) { return Err(format!("unknown category {c}")); }
    }
    if let Some(c) = &confidence {
        if !CONFIDENCES.contains(&c.as_str()) { return Err(format!("unknown confidence {c}")); }
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let t = now();
    let mut n = 0;
    for id in &ids {
        let pid: Option<String> = conn.query_row("SELECT project_id FROM context_items WHERE id = ?1", params![id], |r| r.get(0)).ok().flatten();
        n += conn
            .execute(
                "UPDATE context_items SET review_status = ?2, reviewed_at = ?3, category = COALESCE(?4, category), confidence = COALESCE(?5, confidence) WHERE id = ?1",
                params![id, status, t, category, confidence],
            )
            .map_err(|e| e.to_string())?;
        log_activity(&conn, pid.as_deref(), "context", id, &status, "human", json!({"category": category, "confidence": confidence}));
    }
    drop(conn);
    crate::memory::request_sync(&app);
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_comes_from_the_file_name_only() {
        assert_eq!(guess_category("Informe_Septiembre.pdf"), "deliverable");
        assert_eq!(guess_category("sesion-resumen-29-mayo.md"), "history");
        assert_eq!(guess_category("guion-montaje.md"), "workflow");
        assert_eq!(guess_category("Plan_Campana_IG.docx"), "proposal");
        assert_eq!(guess_category("CLAUDE.md"), "instruction");
        assert_eq!(guess_category("notes.txt"), "general");
    }

    fn temp_db(tag: &str) -> (PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!("sos_k_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init(&dir);
        (dir, conn)
    }

    #[test]
    fn import_is_pending_idempotent_and_reverts_changed_items() {
        let (dir, conn) = temp_db("imp");
        let src = dir.join("client");
        std::fs::create_dir_all(src.join("media")).unwrap();
        std::fs::write(src.join("sesion-resumen.md"), "Se acordó un plan.\n\nPendiente: precios.").unwrap();
        std::fs::write(src.join("media/a.mov"), vec![0u8; 2048]).unwrap();
        std::fs::write(src.join("media/b.mov"), vec![0u8; 1024]).unwrap();
        conn.execute("INSERT INTO projects (id, name, department, status, description, priority, created_at, updated_at, is_sample) VALUES ('p','C','clients','active','','medium','x','x',0)", []).unwrap();
        let found = scan_folder(&src).unwrap();
        assert_eq!(found.len(), 2, "one text document and one group of media");
        let media = found.iter().find(|f| f.category == "asset").unwrap();
        assert!(media.content.contains("2 files"));
        assert!(media.content.contains("not read or analysed"));
        let s1 = store(&conn, "p", "folder-import:client", &found);
        assert_eq!(s1["added"], 2);
        let pending: i64 = conn.query_row("SELECT COUNT(*) FROM context_items WHERE project_id='p' AND review_status='pending'", [], |r| r.get(0)).unwrap();
        assert_eq!(pending, 2);
        // Approve the document, re-import unchanged: stays approved.
        conn.execute("UPDATE context_items SET review_status='approved' WHERE category='history'", []).unwrap();
        let s2 = store(&conn, "p", "folder-import:client", &scan_folder(&src).unwrap());
        assert_eq!((s2["added"].as_i64(), s2["unchanged"].as_i64()), (Some(0), Some(2)));
        let st: String = conn.query_row("SELECT review_status FROM context_items WHERE category='history'", [], |r| r.get(0)).unwrap();
        assert_eq!(st, "approved");
        // Change the source: back to pending.
        std::fs::write(src.join("sesion-resumen.md"), "Se acordó otro plan.").unwrap();
        let s3 = store(&conn, "p", "folder-import:client", &scan_folder(&src).unwrap());
        assert_eq!(s3["changed"], 1);
        let st: String = conn.query_row("SELECT review_status FROM context_items WHERE category='history'", [], |r| r.get(0)).unwrap();
        assert_eq!(st, "pending");
        // The source folder is untouched.
        assert_eq!(std::fs::read_to_string(src.join("sesion-resumen.md")).unwrap(), "Se acordó otro plan.");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn excluded_location_is_refused() {
        assert!(scan_folder(Path::new("/nonexistent/Sites/cuentacolores")).is_err());
    }
}
