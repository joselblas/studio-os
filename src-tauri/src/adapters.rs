//! Read-only project adapters.
//!
//! Studio OS coordinates a project without absorbing it. Nothing here writes to a project,
//! runs its tools, or takes a git lock. Every path read is confined under the project root and
//! checked against a denylist (secrets, tokens, node_modules, .git internals).

use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const CUENTACOLORES_DEFAULT: &str = "Estudio/proyectos/cocina-demo";
/// The older, inactive project. Never registered, never scanned.
const FORBIDDEN_ROOT_FRAGMENT: &str = "Sites/cuentacolores";
const MAX_FILE_BYTES: u64 = 400_000;

pub fn default_cuentacolores_root() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(CUENTACOLORES_DEFAULT))
}

/// Canonicalizes the root and rejects anything that is not a plain directory or is the forbidden project.
pub fn canonical_root(root: &Path) -> Result<PathBuf, String> {
    let c = root.canonicalize().map_err(|e| format!("cannot open {}: {e}", root.display()))?;
    if !c.is_dir() {
        return Err(format!("{} is not a directory", c.display()));
    }
    if c.to_string_lossy().contains(FORBIDDEN_ROOT_FRAGMENT) {
        return Err("this path is the older inactive Cuentacolores project and is never scanned".into());
    }
    Ok(c)
}

fn denied(rel: &str) -> bool {
    let l = rel.to_lowercase();
    l.starts_with(".env")
        || l.contains("/.env")
        || l.contains("token")
        || l.contains("secret")
        || l.ends_with(".key")
        || l.ends_with(".pem")
        || l.contains("node_modules")
        || l.starts_with(".git/")
        || l == ".git"
}

/// Resolves `rel` under `root`, rejecting symlink escapes and denylisted names.
pub fn confine(root: &Path, rel: &str) -> Option<PathBuf> {
    if denied(rel) {
        return None;
    }
    let p = root.join(rel).canonicalize().ok()?;
    if p.starts_with(root) { Some(p) } else { None }
}

pub fn read_capped(root: &Path, rel: &str) -> Option<String> {
    let p = confine(root, rel)?;
    let meta = std::fs::metadata(&p).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    std::fs::read_to_string(&p).ok()
}

pub fn content_hash(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn mtime(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?.modified().ok()?;
    let dt: chrono::DateTime<chrono::Local> = m.into();
    Some(dt.format("%Y-%m-%d %H:%M").to_string())
}

// ---------------------------------------------------------------------------------------
// Git (fixed read-only subcommands, no optional locks)
// ---------------------------------------------------------------------------------------

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("--no-optional-locks")
        .args(["-C"])
        .arg(root)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

pub fn git_state(root: &Path) -> Value {
    let Some(head) = git(root, &["rev-parse", "--short", "HEAD"]) else {
        return json!({"available": false, "reason": "not a git repository or git is unavailable"});
    };
    let branch = git(root, &["branch", "--show-current"]).unwrap_or_default();
    let status = git(root, &["status", "--porcelain"]).unwrap_or_default();
    let dirty: Vec<&str> = status.lines().collect();
    let commits: Vec<Value> = git(root, &["log", "-n", "10", "--format=%h|%ad|%s", "--date=short"])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '|');
            Some(json!({"hash": p.next()?, "date": p.next()?, "subject": p.next()?}))
        })
        .collect();
    json!({
        "available": true,
        "head": head,
        "branch": branch,
        "dirty_count": dirty.len(),
        "dirty_sample": dirty.iter().take(12).collect::<Vec<_>>(),
        "recent_commits": commits,
    })
}

// ---------------------------------------------------------------------------------------
// tasks/QUEUE.md parser (tolerant: unknown rows become warnings, never errors)
// ---------------------------------------------------------------------------------------

fn clean_md(s: &str) -> String {
    s.replace("**", "").replace('`', "").trim().to_string()
}

fn truncate(s: &str, n: usize) -> String {
    let mut t: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        t.push('…');
    }
    t
}

fn mentions_any(text: &str, needles: &[&str]) -> bool {
    let l = text.to_lowercase();
    needles.iter().any(|n| l.contains(n))
}

pub fn parse_queue(md: &str) -> (Vec<Value>, Vec<String>) {
    let mut items = vec![];
    let mut warnings = vec![];
    let mut section = String::new();
    let mut cols = 5usize;
    for (i, line) in md.lines().enumerate() {
        if let Some(h) = line.strip_prefix("## ") {
            section = clean_md(h);
            continue;
        }
        let t = line.trim();
        if !t.starts_with('|') {
            continue;
        }
        let cells: Vec<String> = t.trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
        if cells.first().map(|c| c.eq_ignore_ascii_case("id")).unwrap_or(false) {
            cols = cells.len();
            continue;
        }
        if cells.iter().all(|c| c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')) {
            continue;
        }
        let id = cells.first().cloned().unwrap_or_default();
        let is_id = id.len() >= 2 && id.starts_with('T') && id[1..].chars().all(|c| c.is_ascii_digit());
        if !is_id || cells.len() < 3 {
            warnings.push(format!("QUEUE.md line {}: not a task row", i + 1));
            continue;
        }
        let state = cells[1].to_lowercase();
        if !["todo", "doing", "done", "blocked"].contains(&state.as_str()) {
            warnings.push(format!("QUEUE.md line {}: unknown state '{}' for {}", i + 1, cells[1], id));
            continue;
        }
        // 5 columns: id | estado | quien | que | depende ; 4 columns: id | estado | que | depende
        let (owner, what, depends) = if cols >= 5 && cells.len() >= 5 {
            (cells[2].clone(), cells[3].clone(), cells[4].clone())
        } else if cells.len() >= 4 {
            (String::new(), cells[2].clone(), cells[3].clone())
        } else {
            (String::new(), cells[2].clone(), String::new())
        };
        let text = clean_md(&what);
        items.push(json!({
            "id": id,
            "state": state,
            // What the project's own queue claims. Studio OS did not verify it.
            "claim": match state.as_str() { "done" => "implemented", "doing" => "in_progress", "blocked" => "blocked", _ => "proposed" },
            "owner": clean_md(&owner),
            "title": truncate(&text, 280),
            "full": truncate(&text, 1200),
            "depends": clean_md(&depends),
            "section": section,
            "test_mentioned": mentions_any(&text, &["check.js", "playwright", "verificad", "probad", "sin errores", "tests"]),
            "approval_mentioned": mentions_any(&text, &["aprobad", "approved"]),
        }));
    }
    (items, warnings)
}

// ---------------------------------------------------------------------------------------
// Cuentacolores scan
// ---------------------------------------------------------------------------------------

const DOCS: &[(&str, &str)] = &[
    ("CLAUDE.md", "instruction"),
    ("GEMINI.md", "instruction"),
    ("README.md", "doc"),
    ("docs/VISION.md", "doc"),
    ("docs/GDD.md", "doc"),
    ("docs/WORLD.md", "doc"),
    ("docs/ANIMATION.md", "doc"),
    ("docs/STYLE.md", "doc"),
    ("docs/ORCHESTRA.md", "doc"),
    ("docs/EPISODES.md", "doc"),
    ("docs/HANDLER.md", "doc"),
];

fn list_dir(root: &Path, rel: &str) -> Vec<PathBuf> {
    let Some(d) = confine(root, rel) else { return vec![] };
    std::fs::read_dir(d).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

pub struct ScanOutput {
    pub snapshot: Value,
    /// (source_path, kind, title, content) snapshots to store as context items.
    pub docs: Vec<(String, String, String, String)>,
}

pub fn scan_cuentacolores(root_in: &Path) -> Result<ScanOutput, String> {
    let root = canonical_root(root_in)?;
    if !root.join("package.json").exists() || !root.join("tasks/QUEUE.md").exists() {
        return Err("this folder does not look like the Cuentacolores repository (no package.json or tasks/QUEUE.md)".into());
    }
    let mut warnings: Vec<String> = vec![];

    // Instructions and documentation (snapshots go to context_items, excerpts to the snapshot).
    let mut docs = vec![];
    let mut doc_index = vec![];
    for (rel, kind) in DOCS {
        if let Some(text) = read_capped(&root, rel) {
            doc_index.push(json!({"path": rel, "kind": kind, "bytes": text.len(), "hash": content_hash(&text), "modified": confine(&root, rel).and_then(|p| mtime(&p))}));
            docs.push((root.join(rel).to_string_lossy().to_string(), kind.to_string(), rel.to_string(), text));
        }
    }

    // Package and architecture facts.
    let pkg: Value = read_capped(&root, "package.json").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let deps = pkg["dependencies"].as_object().cloned().unwrap_or_default();
    let dev_deps = pkg["devDependencies"].as_object().cloned().unwrap_or_default();
    let scripts = pkg["scripts"].as_object().cloned().unwrap_or_default();
    let validation: Vec<Value> = scripts
        .iter()
        .map(|(k, v)| json!({"id": k, "command": v, "read_only": "unknown", "source": "package.json"}))
        .collect();

    let js_modules: Vec<String> = list_dir(&root, "js").iter().filter(|p| p.extension().map(|e| e == "js").unwrap_or(false)).map(|p| file_name(p)).collect();
    let mut stages: Vec<String> = list_dir(&root, "data")
        .iter()
        .map(|p| file_name(p))
        .filter(|n| n.starts_with("stage-") && n.ends_with(".json"))
        .map(|n| n.trim_start_matches("stage-").trim_end_matches(".json").to_string())
        .collect();
    stages.sort();
    let characters: Value = read_capped(&root, "data/characters.json").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let cast_count = characters["cast"].as_array().map(|a| a.len()).or_else(|| characters["cast"].as_object().map(|o| o.len()));
    let catalog_count = characters["catalog"].as_array().map(|a| a.len()).or_else(|| characters["catalog"].as_object().map(|o| o.len()));
    let zones: Value = read_capped(&root, "data/zones.json").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let zone_count = zones["zones"].as_array().map(|a| a.len()).or_else(|| zones["zones"].as_object().map(|o| o.len()));

    // Work queue.
    let (queue, qwarn) = match read_capped(&root, "tasks/QUEUE.md") {
        Some(md) => parse_queue(&md),
        None => {
            warnings.push("tasks/QUEUE.md could not be read (missing or too large)".into());
            (vec![], vec![])
        }
    };
    warnings.extend(qwarn.into_iter().take(8));
    let count = |s: &str| queue.iter().filter(|q| q["state"] == s).count();

    // Visual production: asset inventory and pipeline missions.
    let manifest: Value = read_capped(&root, "assets/manifest.json").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let manifest_entries = manifest.as_array().map(|a| a.len());
    let mut asset_dirs = vec![];
    for d in ["assets/v2", "assets/bg", "assets/layers", "assets/fg", "assets/props", "assets/sprites", "assets/characters"] {
        if let Some(p) = confine(&root, d) {
            let n = std::fs::read_dir(&p).map(|r| r.flatten().count()).unwrap_or(0);
            asset_dirs.push(json!({"dir": d, "entries": n}));
        }
    }
    let mut missions = vec![];
    for p in list_dir(&root, "art/briefs") {
        let n = file_name(&p);
        if n.ends_with(".json") && !n.ends_with(".state.json") {
            let name = n.trim_end_matches(".json").to_string();
            let brief: Value = std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
            let state: Value = read_capped(&root, &format!("art/briefs/{name}.state.json")).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
            let len = |k: &str| state[k].as_array().map(|a| a.len());
            missions.push(json!({
                "name": name,
                "pieces": brief["pieces"].as_array().map(|a| a.len()),
                "has_state": !state.is_null(),
                "submitted": len("submitted"), "approved": len("approved"), "rejected": len("rejected"),
                "source": format!("art/briefs/{name}.json"),
            }));
        }
    }
    let mut episodes = vec![];
    for p in list_dir(&root, "episodes") {
        if p.is_dir() {
            episodes.push(json!({"name": file_name(&p), "has_state_file": p.join("ESTADO.md").exists(), "has_brief": p.join("brief.md").exists()}));
        }
    }

    // Tools (names only; never executed by Studio OS).
    let mut tools: Vec<String> = list_dir(&root, "tools").iter().filter(|p| p.is_file()).map(|p| file_name(p)).filter(|n| !denied(n)).collect();
    tools.sort();

    // Reports: recent docs by modification time.
    let mut reports: Vec<(String, String)> = list_dir(&root, "docs").iter().filter(|p| p.extension().map(|e| e == "md").unwrap_or(false)).filter_map(|p| Some((mtime(p)?, file_name(p)))).collect();
    reports.sort_by(|a, b| b.0.cmp(&a.0));

    let git = git_state(&root);
    let dirty_assets = git["dirty_count"].as_u64().unwrap_or(0);

    let snapshot = json!({
        "adapter": "cuentacolores",
        "root": root.to_string_lossy(),
        "read_only": true,
        "package": {"name": pkg["name"], "version": pkg["version"], "pixi": deps.get("pixi.js"), "three": deps.get("three"), "vite": dev_deps.get("vite").or(deps.get("vite")), "scripts": scripts.keys().collect::<Vec<_>>()},
        "architecture": {
            "stack": "PixiJS v8 + Vite (Capacitor planned, not started)",
            "js_modules": js_modules,
            "stages": stages,
            "zones_in_world_data": zone_count,
            "cast": cast_count, "catalog_entries": catalog_count,
            "note": "Facts read from package.json, js/, data/. Descriptions of DOM versus PixiJS boundaries come from the project's own docs (see instructions), not from code analysis.",
        },
        "instructions": doc_index,
        "git": git,
        "queue": {
            "total": queue.len(), "todo": count("todo"), "doing": count("doing"), "done": count("done"), "blocked": count("blocked"),
            "items": queue,
            "note": "States are what the project's own QUEUE.md claims. Studio OS has not verified them by running tests.",
        },
        "visual": {"manifest_entries": manifest_entries, "asset_dirs": asset_dirs, "pipeline_missions": missions, "pipeline_tool": "tools/pipeline.mjs (existing, not recreated)"},
        "episodes": episodes,
        "validation": validation,
        "tools": tools,
        "reports": reports.iter().take(8).map(|(m, n)| json!({"path": format!("docs/{n}"), "modified": m})).collect::<Vec<_>>(),
        "warnings": warnings,
        "working_tree_note": if dirty_assets > 0 { "The repository has uncommitted changes (normal while another agent works in it)." } else { "" },
    });
    Ok(ScanOutput { snapshot, docs })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_parser_handles_both_table_shapes_and_bad_rows() {
        let md = "## Ahora\n| id | estado | quién | qué | depende |\n|---|---|---|---|---|\n| T2 | done | Claude | **Hecho** con `node tools/check.js` | T1 |\n| T3 | todo | Jose | Pendiente | |\n\n## Datos\n| id | estado | qué | depende |\n|---|---|---|---|\n| T4 | doing | Algo | T2 |\n| T5 | wat | Raro | |\n| notatask | done | x | |\n";
        let (items, warns) = parse_queue(md);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["claim"], "implemented");
        assert_eq!(items[0]["test_mentioned"], true);
        assert_eq!(items[1]["claim"], "proposed");
        assert_eq!(items[2]["owner"], "");
        assert_eq!(items[2]["title"], "Algo");
        assert_eq!(warns.len(), 2);
    }

    #[test]
    fn confinement_rejects_escapes_and_secrets() {
        let dir = std::env::temp_dir().join(format!("adapter_test_{}", std::process::id()));
        let outside = std::env::temp_dir().join(format!("adapter_outside_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(dir.join("ok.md"), "hi").unwrap();
        std::fs::write(dir.join(".env"), "SECRET=1").unwrap();
        std::fs::write(outside.join("x.md"), "no").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.join("x.md"), dir.join("link.md")).unwrap();
        let root = canonical_root(&dir).unwrap();
        assert!(read_capped(&root, "ok.md").is_some());
        assert!(read_capped(&root, ".env").is_none());
        assert!(read_capped(&root, "../x.md").is_none());
        #[cfg(unix)]
        assert!(read_capped(&root, "link.md").is_none());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn forbidden_project_is_refused() {
        let base = std::env::temp_dir().join(format!("adapter_forbidden_{}", std::process::id()));
        let p = base.join("Sites/cuentacolores");
        std::fs::create_dir_all(&p).unwrap();
        assert!(canonical_root(&p).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
