//! Specialist executions: delegated work with a recorded lifecycle.
//!
//! Lifecycle stages (each recorded with a time and a detail): request, context, specialist,
//! provider, tools, execution, deliverable, validation, review. A run ends in `review_requested`
//! and only a person moves it to approved or rejected. Nothing here writes to a project repository,
//! sends anything outside the machine, or spends money; the model call goes through the model
//! the router picked (or the one a person approved).
//!
//! Honesty: the deliverable states which parts came from tools (verbatim evidence) and which from
//! a model. A run where only a model produced text is labelled as such.

use crate::chat::{self, Candidate};
use crate::db::{self, Db};
use crate::lab;
use crate::project_intel::log_activity;
use crate::quality;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, State};
use uuid::Uuid;

fn uid() -> String {
    Uuid::new_v4().to_string()
}
fn now() -> String {
    db::now()
}

// ---------------------------------------------------------------------------------------
// Tools: find and run local programs without a shell
// ---------------------------------------------------------------------------------------

const TOOL_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"];

pub fn tool_path(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = TOOL_DIRS.iter().map(PathBuf::from).collect();
    if let Some(h) = &home {
        dirs.push(h.join(".opencode/bin"));
        dirs.push(h.join(".local/bin"));
    }
    dirs.into_iter().map(|d| d.join(name)).find(|p| p.is_file())
}

/// Makes tools installed by the user visible to a GUI launch, whose PATH is minimal.
pub fn extend_path() {
    let mut parts: Vec<String> = vec![];
    if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
        parts.push(h.join(".opencode/bin").to_string_lossy().to_string());
        parts.push(h.join(".local/bin").to_string_lossy().to_string());
    }
    parts.push("/opt/homebrew/bin".into());
    parts.push("/usr/local/bin".into());
    let cur = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{}", parts.join(":"), cur));
}

pub struct CmdOut {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub ms: u128,
}

thread_local! {
    /// The run this thread is doing, so a person's Stop reaches whatever program is open.
    static CURRENT: std::cell::RefCell<Option<Arc<lab::RunCtl>>> = const { std::cell::RefCell::new(None) };
}

fn controls() -> &'static std::sync::Mutex<std::collections::HashMap<String, Arc<lab::RunCtl>>> {
    static C: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Arc<lab::RunCtl>>>> = std::sync::OnceLock::new();
    C.get_or_init(Default::default)
}

fn current_ctl() -> Arc<lab::RunCtl> {
    CURRENT.with(|c| c.borrow().clone()).unwrap_or_default()
}

fn stopped() -> bool {
    current_ctl().cancel.load(std::sync::atomic::Ordering::SeqCst)
}

const STOPPED: &str = "Stopped by you.";
/// Work that uses a model runs two at a time: more would only make a 16 GB Mac swap.
const MAX_PARALLEL: usize = 2;

struct Slot;
impl Slot {
    fn count() -> &'static std::sync::Mutex<usize> {
        static N: std::sync::Mutex<usize> = std::sync::Mutex::new(0);
        &N
    }
    fn try_take() -> Option<Slot> {
        let mut n = Slot::count().lock().ok()?;
        (*n < MAX_PARALLEL).then(|| {
            *n += 1;
            Slot
        })
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        if let Ok(mut n) = Slot::count().lock() {
            *n -= 1;
        }
    }
}

pub fn run_cmd(cwd: &Path, bin: &Path, args: &[&str], secs: u64) -> Result<CmdOut, String> {
    let start = Instant::now();
    let mut child = Command::new(bin).args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("cannot start {}: {e}", bin.display()))?;
    let (mut so, mut se) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let t1 = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = std::io::Read::read_to_end(&mut so, &mut s);
        s
    });
    let t2 = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = std::io::Read::read_to_end(&mut se, &mut s);
        s
    });
    let mut timed_out = false;
    let code = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(st) => break st.code(),
            None if stopped() => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None if start.elapsed() > Duration::from_secs(secs) => {
                let _ = child.kill();
                let _ = child.wait();
                timed_out = true;
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    Ok(CmdOut { code, stdout: String::from_utf8_lossy(&t1.join().unwrap_or_default()).to_string(), stderr: String::from_utf8_lossy(&t2.join().unwrap_or_default()).to_string(), timed_out, ms: start.elapsed().as_millis() })
}

/// Tools of the studio read their own credentials. Whatever they print, anything that looks like a
/// secret (a long hex or base64 token) is masked before it is stored or shown.
pub fn redact(text: &str) -> String {
    text.split_inclusive(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .map(|w| {
            let core: String = w.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
            let mixed = core.chars().any(|c| c.is_ascii_digit()) && core.chars().any(|c| c.is_ascii_alphabetic());
            // Asset and file ids such as cc_part_hair_fringe_03 are lowercase words joined by underscores: not secrets.
            let identifier = core.contains('_') && core.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            let known_prefix = ["sk-", "sk_", "ghp_", "gho_", "hf_", "xox", "AKIA"].iter().any(|p| core.starts_with(p));
            let tokenish = (core.len() >= 24 && mixed && !identifier) || (known_prefix && core.len() >= 16);
            if tokenish { w.replace(&core, "[redacted]") } else { w.to_string() }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// Model routing for a task
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Profile {
    /// low, medium or high. Decides the minimum benchmark score and how much latency matters.
    pub complexity: &'static str,
    pub context_chars: usize,
    /// Client material stays on this machine unless a person approves a remote model for the run.
    pub sensitive: bool,
}

fn min_score(complexity: &str) -> f64 {
    match complexity {
        "high" => 80.0,
        "medium" => 60.0,
        _ => 30.0,
    }
}

/// Rank used inside a locality group: benchmark quality, minus a latency penalty that is lighter
/// for harder tasks (quality matters more there).
fn rank(c: &Candidate, latency_s: Option<f64>, complexity: &str) -> f64 {
    let per_10s = match complexity { "high" => 0.5, "medium" => 1.0, _ => 2.0 };
    c.mean_score.unwrap_or(0.0) - latency_s.unwrap_or(30.0) / 10.0 * per_10s
}

pub struct Choice {
    pub model: Option<String>,
    /// A better model exists but needs a person's yes (remote, so it would receive the context).
    pub approval: Option<Value>,
    pub warnings: Vec<String>,
    pub considered: Vec<Value>,
    pub reason: String,
}

pub fn choose_model(conn: &Connection, p: &Profile, forced: Option<&str>) -> Choice {
    let ch = choose_model_base(conn, p, forced);
    if forced.is_none() && ch.model.is_none() && ch.approval.is_some() {
        if let Some(better) = crate::office::escalate_to_allowed_executor(conn, p, "the local benchmark is below the task's bar") {
            return Choice { considered: ch.considered, ..better };
        }
    }
    ch
}

fn choose_model_base(conn: &Connection, p: &Profile, forced: Option<&str>) -> Choice {
    let cands = chat::model_candidates(conn);
    let lat = |m: &str| -> Option<f64> {
        conn.query_row("SELECT AVG(wall_ms) FROM lab_runs WHERE model_ref = ?1 AND status = 'completed'", params![m], |r| r.get::<_, Option<f64>>(0)).ok().flatten().map(|ms| ms / 1000.0)
    };
    let ctx_ok = |m: &str| -> bool {
        let win: Option<i64> = conn.query_row("SELECT context_window FROM lab_models WHERE id = ?1", params![m], |r| r.get(0)).ok().flatten();
        match win { Some(w) => (p.context_chars as i64 / 3) < w * 8 / 10, None => true }
    };
    let considered: Vec<Value> = cands.iter().map(|c| json!({"model": c.model_ref, "locality": c.locality, "free": c.free, "benchmark": c.mean_score, "latency_s": lat(&c.model_ref).map(|v| (v * 10.0).round() / 10.0), "context_ok": ctx_ok(&c.model_ref)})).collect();
    if let Some(f) = forced {
        let known = cands.iter().find(|c| c.model_ref == f);
        let mut w = vec![];
        if known.is_none() {
            w.push("This model has no benchmark evidence in the AI Lab, or is blocked by policy; it was chosen by a person.".to_string());
        }
        return Choice { model: Some(f.to_string()), approval: None, warnings: w, considered, reason: format!("{f} was chosen by a person for this run.") };
    }
    let need = min_score(p.complexity);
    // Client work that a model on this Mac can do well enough stays here, without a question.
    let private = p.sensitive && cands.iter().any(|c| c.locality == "local" && ctx_ok(&c.model_ref) && c.mean_score.unwrap_or(0.0) >= need);
    if !private {
        if let Some(mut ch) = crate::office::executor_choice(conn, p) {
            ch.considered = considered;
            return ch;
        }
    }
    let mut local: Vec<&Candidate> = cands.iter().filter(|c| c.locality == "local" && ctx_ok(&c.model_ref)).collect();
    let mut remote: Vec<&Candidate> = cands.iter().filter(|c| c.locality != "local" && c.free && ctx_ok(&c.model_ref)).collect();
    local.sort_by(|a, b| rank(b, lat(&b.model_ref), p.complexity).partial_cmp(&rank(a, lat(&a.model_ref), p.complexity)).unwrap());
    remote.sort_by(|a, b| rank(b, lat(&b.model_ref), p.complexity).partial_cmp(&rank(a, lat(&a.model_ref), p.complexity)).unwrap());
    let best_local = local.first().copied();
    let best_remote = remote.first().copied();
    let auto_remote = db::get_setting(conn, "chat_auto_remote").as_deref() == Some("1") && !p.sensitive;
    let local_ok = best_local.map(|c| c.mean_score.unwrap_or(0.0) >= need).unwrap_or(false);
    let mut warnings = vec![];
    if let Some(l) = best_local.filter(|_| local_ok) {
        return Choice { model: Some(l.model_ref.clone()), approval: None, warnings, considered, reason: format!("Best local model for {} complexity: benchmark {:.0}, needed {:.0}.", p.complexity, l.mean_score.unwrap_or(0.0), need) };
    }
    if let Some(r) = best_remote.filter(|r| r.mean_score.unwrap_or(0.0) >= need) {
        if auto_remote {
            return Choice { model: Some(r.model_ref.clone()), approval: None, warnings, considered, reason: format!("No local model reaches the benchmark needed for {} complexity ({:.0}); the remote free model {} does ({:.0}) and remote use is allowed by policy.", p.complexity, need, r.model_ref, r.mean_score.unwrap_or(0.0)) };
        }
        let lscore = best_local.map(|c| format!("{:.0}", c.mean_score.unwrap_or(0.0))).unwrap_or_else(|| "none available".into());
        let approval = json!({
            "model": r.model_ref, "locality": r.locality, "benchmark": r.mean_score, "free": true,
            "local_model": best_local.map(|c| c.model_ref.clone()), "local_benchmark": best_local.and_then(|c| c.mean_score),
            "why": format!("The best model on this Mac scored {lscore} of 100 and this kind of work needs {need:.0}. {} is free, scored {:.0} and is remote: it would read what we know about this project.", r.model_ref, r.mean_score.unwrap_or(0.0)),
        });
        return Choice { model: None, approval: Some(approval), warnings, considered, reason: "A stronger remote model is needed and needs your approval.".into() };
    }
    if let Some(l) = best_local {
        warnings.push(format!("No available model reaches the benchmark for {} complexity ({:.0}). Running the best local one ({:.0}); check the result carefully.", p.complexity, need, l.mean_score.unwrap_or(0.0)));
        return Choice { model: Some(l.model_ref.clone()), approval: None, warnings, considered, reason: "Best available local model, below the usual bar.".into() };
    }
    Choice { model: None, approval: None, warnings: vec!["No eligible model. Run discovery and a benchmark in the AI Lab.".into()], considered, reason: "No eligible model.".into() }
}

// ---------------------------------------------------------------------------------------
// Playbooks
// ---------------------------------------------------------------------------------------

struct Playbook {
    id: &'static str,
    department: &'static str,
    title: &'static str,
    summary: &'static str,
    /// Adapter the project must have, if any.
    adapter: Option<&'static str>,
    needs_input: bool,
    /// Only a model writes the deliverable (as opposed to tool evidence being primary).
    sections: &'static [&'static str],
    complexity: &'static str,
}

const fn general(id: &'static str, department: &'static str) -> Playbook {
    Playbook { id, department, title: "Studio work", summary: "Open request handled by a specialist of the room.", adapter: None, needs_input: true, sections: &[], complexity: "medium" }
}

impl Playbook {
    /// Started from a sentence, never offered in a list.
    fn open_request(&self) -> bool {
        self.id.starts_with("work.") || self.id == "code.change"
    }
}

const PLAYBOOKS: &[Playbook] = &[
    Playbook { id: "game.hub_status", department: "game", title: "Hub and repository status check", summary: "Reads the existing Hub queue, workers and pending reviews through the project's own tool, and the repository state. Writes nothing to the repository.", adapter: Some("cuentacolores"), needs_input: false, sections: &["Summary", "Hub and queue", "Repository state", "What needs a human decision", "Not checked"], complexity: "medium" },
    Playbook { id: "clients.report_analysis", department: "clients", title: "Analyse the client's reports", summary: "Analyses the approved reports and documents of this client (for example the SEO reports). Every number must come from them.", adapter: Some("folder"), needs_input: false, sections: &["Summary|Resumen", "Findings|Hallazgos", "Evidence|Evidencia", "Risks and open questions|Riesgos|Preguntas abiertas", "Suggested next steps|Siguientes pasos|Próximos pasos|Proximos pasos"], complexity: "high" },
    Playbook { id: "clients.proposal_draft", department: "clients", title: "Draft a proposal or commercial document", summary: "Drafts from approved client knowledge. Prices, dates and commitments that the knowledge does not contain stay as [TODO]. Never sent.", adapter: Some("folder"), needs_input: true, sections: &["Summary|Resumen", "Draft|Borrador", "Open items|Pendientes|Puntos abiertos", "Sources used|Fuentes"], complexity: "high" },
    Playbook { id: "clients.followups", department: "clients", title: "Prepare tasks and follow-ups", summary: "Lists follow-ups and tasks implied by approved client knowledge, with source and date. Nothing is sent or scheduled.", adapter: Some("folder"), needs_input: false, sections: &["Summary|Resumen", "Follow-ups|Seguimiento|Tareas", "Waiting on the client|Pendiente del cliente|A la espera", "Sources used|Fuentes"], complexity: "medium" },
    Playbook { id: "design.skill_review", department: "design", title: "Review with a Criterio skill", summary: "Runs one Criterio skill (critique, accessibility, design system and others) as a method on the material you paste or a URL. Output must follow the skill's own output format.", adapter: None, needs_input: true, sections: &[], complexity: "high" },
    Playbook { id: "video.creative_plan", department: "video", title: "Campaign creative plan", summary: "Proposes the pieces of a video campaign from the brief, the technical inventory and approved client knowledge. Runs from a campaign. Nothing is edited or published.", adapter: None, needs_input: false, sections: &["Summary", "Pieces", "Facts to verify", "Open questions"], complexity: "medium" },
    Playbook { id: "video.copy", department: "media", title: "Campaign social copy", summary: "Writes the captions and a proposed calendar for the approved pieces. Every figure is marked for verification. Runs from a campaign. Nothing is published.", adapter: None, needs_input: false, sections: &["Captions", "Calendar", "Facts to verify"], complexity: "medium" },
    // Any other work a person asks for in plain words. Started by the conductor, not from a list.
    general("work.studio", "studio"),
    general("work.game", "game"),
    general("work.video", "video"),
    general("work.app", "app"),
    general("work.design", "design"),
    general("work.clients", "clients"),
    general("work.media", "media"),
    general("work.ai", "ai"),
    Playbook { id: "code.change", department: "app", title: "Code change", summary: "Changes a copy of the project's repository and brings back the diff. The original is never touched.", adapter: None, needs_input: true, sections: &[], complexity: "high" },
    Playbook { id: "web.inspect", department: "design", title: "Inspect a website", summary: "Opens a URL in a headless browser, saves screenshots, and collects page facts (status, title, headings, images without alt text, links). No form is submitted.", adapter: None, needs_input: true, sections: &[], complexity: "low" },
];

pub fn playbook_titles() -> Vec<&'static str> {
    PLAYBOOKS.iter().filter(|p| p.complexity != "low" && !p.open_request()).map(|p| p.title).collect()
}

fn playbook(id: &str) -> Option<&'static Playbook> {
    PLAYBOOKS.iter().find(|p| p.id == id)
}

fn find_url(text: &str) -> Option<String> {
    text.split_whitespace().map(|w| w.trim_matches(|c: char| "()<>\"',;".contains(c))).find(|w| w.starts_with("http://") || w.starts_with("https://")).map(String::from)
}

pub(crate) fn project_info(conn: &Connection, id: &str) -> Option<(String, String, Option<String>)> {
    conn.query_row("SELECT name, adapter_kind, workspace_path FROM projects WHERE id = ?1", params![id], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get(2)?))).ok()
}

#[tauri::command]
pub fn exec_playbooks(db: State<Db>, department: String, project_id: Option<String>) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let proj = project_id.as_deref().and_then(|p| project_info(&conn, p));
    let mut out = vec![];
    for p in PLAYBOOKS.iter().filter(|p| !p.open_request()).filter(|p| p.department == department || (p.id == "web.inspect" && ["design", "clients", "media"].contains(&department.as_str()))) {
        let mut blockers: Vec<String> = vec![];
        if let Some(a) = p.adapter {
            match &proj {
                None => blockers.push("Select a project in this room first.".into()),
                Some((_, kind, _)) if kind != a => blockers.push(format!("This playbook needs a project with the {a} adapter.")),
                _ => {}
            }
        }
        if p.id.starts_with("clients.") {
            if let Some(pid) = project_id.as_deref() {
                let n: i64 = conn.query_row("SELECT COUNT(*) FROM context_items WHERE project_id = ?1 AND review_status = 'approved' AND kind = 'doc' AND content != ''", params![pid], |r| r.get(0)).unwrap_or(0);
                if n == 0 {
                    blockers.push("No approved documents yet. Approve items in the Project tab first.".into());
                }
            }
        }
        if p.id.starts_with("video.") {
            blockers.push("Start this from a campaign (Video Production > Campaigns).".into());
        }
        if p.id == "game.hub_status" && tool_path("node").is_none() {
            blockers.push("node was not found on this machine.".into());
        }
        if p.id == "web.inspect" && tool_path("playwright").is_none() {
            blockers.push("Playwright was not found on this machine.".into());
        }
        if p.id == "design.skill_review" {
            let n: i64 = conn.query_row("SELECT COUNT(*) FROM capabilities WHERE kind = 'skill' AND source = 'criterio' AND level != 'missing'", [], |r| r.get(0)).unwrap_or(0);
            if n == 0 {
                blockers.push("No Criterio skills were found. Open the Capabilities tab to refresh.".into());
            }
        }
        out.push(json!({"id": p.id, "title": p.title, "summary": p.summary, "needs_input": p.needs_input, "blockers": blockers, "department": p.department}));
    }
    Ok(json!(out))
}

// ---------------------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------------------

fn emit_update(app: &tauri::AppHandle, id: &str) {
    let row = app.state::<Db>().0.lock().ok().and_then(|c| {
        c.query_row("SELECT department, agent_id, state, project_id, title, steps FROM executions WHERE id = ?1", [id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?))
        }).ok()
    });
    if let Some((d, a, s, p, t, steps)) = row {
        let last = serde_json::from_str::<Vec<Value>>(&steps).ok().and_then(|v| v.last().cloned()).unwrap_or(Value::Null);
        let _ = app.emit("exec://update", json!({"id": id, "department": d, "agent_id": a, "state": s, "project_id": p, "title": t, "stage": last["stage"], "stage_status": last["status"], "detail": last["detail"]}));
    }
}

/// A native notice when work ends and the person is looking at something else.
fn tell(app: &tauri::AppHandle, id: &str, failed: bool) {
    let away = app.get_webview_window("main").map(|w| !w.is_focused().unwrap_or(true)).unwrap_or(false);
    if !away {
        return;
    }
    let row = app.state::<Db>().0.lock().ok().and_then(|c| {
        if db::get_setting(&c, "notify_done").as_deref() == Some("0") {
            return None;
        }
        c.query_row("SELECT IFNULL(agent_name,'Studio'), title FROM executions WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).ok()
    });
    if let Some((who, title)) = row {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title(if failed { format!("{who} could not finish") } else { format!("{who} has it ready") }).body(title).show();
    }
}

pub(crate) fn step(app: &tauri::AppHandle, id: &str, stage: &str, status: &str, detail: &str) {
    if let Ok(conn) = app.state::<Db>().0.lock() {
        let cur: String = conn.query_row("SELECT steps FROM executions WHERE id = ?1", [id], |r| r.get(0)).unwrap_or_else(|_| "[]".into());
        let mut v: Vec<Value> = serde_json::from_str(&cur).unwrap_or_default();
        v.push(json!({"stage": stage, "status": status, "detail": detail, "at": now()}));
        let _ = conn.execute("UPDATE executions SET steps = ?2 WHERE id = ?1", params![id, Value::Array(v).to_string()]);
    }
    emit_update(app, id);
}

fn set(app: &tauri::AppHandle, id: &str, sql: &str, p: &[&dyn rusqlite::ToSql]) {
    if let Ok(conn) = app.state::<Db>().0.lock() {
        let mut all: Vec<&dyn rusqlite::ToSql> = vec![&id];
        all.extend_from_slice(p);
        let _ = conn.execute(sql, all.as_slice());
    }
}

fn fail(app: &tauri::AppHandle, id: &str, stage: &str, why: &str) {
    let by_person = stopped();
    let why = if by_person { STOPPED } else { why };
    step(app, id, stage, "failed", why);
    set(app, id, "UPDATE executions SET state='failed', error=?2, finished_at=?3 WHERE id=?1", &[&why, &now()]);
    if let Ok(conn) = app.state::<Db>().0.lock() {
        log_activity(&conn, project_of(&conn, id).as_deref(), "execution", id, "failed", "system", json!({"stage": stage, "why": why}));
    }
    emit_update(app, id);
    if !by_person {
        tell(app, id, true);
    }
    let _ = app.emit("studio://data-changed", ());
}

fn project_of(conn: &Connection, id: &str) -> Option<String> {
    conn.query_row("SELECT project_id FROM executions WHERE id = ?1", [id], |r| r.get(0)).ok().flatten()
}

/// What to start. Only the playbook is required; the rest refines an open request.
#[derive(Default, Clone)]
pub struct Order {
    pub playbook: String,
    pub project_id: Option<String>,
    pub request: String,
    /// A model a person picked or approved for this run.
    pub model: Option<String>,
    /// The specialist who does it. Default: the room's lead.
    pub agent_id: Option<String>,
    pub title: Option<String>,
    pub complexity: Option<String>,
    /// The execution whose deliverable this one changes.
    pub revises: Option<String>,
    /// The execution this one repeats (a retry, or a fixed playbook run again with a note).
    pub follows: Option<String>,
}

#[tauri::command]
pub fn exec_start(app: tauri::AppHandle, db: State<Db>, playbook_id: String, project_id: Option<String>, request: String, model_override: Option<String>) -> Result<Value, String> {
    let _ = &db;
    start(&app, Order { playbook: playbook_id, project_id, request, model: model_override, ..Order::default() })
}

pub fn start(app: &tauri::AppHandle, o: Order) -> Result<Value, String> {
    let db = app.state::<Db>();
    let pb = playbook(&o.playbook).ok_or("unknown playbook")?;
    let request = o.request.trim().to_string();
    if pb.needs_input && request.is_empty() {
        return Err("this playbook needs a request".into());
    }
    let id = uid();
    let title = o.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| pb.title.to_string());
    let choice;
    {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        if let Some(a) = pb.adapter {
            let (_, kind, _) = o.project_id.as_deref().and_then(|p| project_info(&conn, p)).ok_or("this playbook needs a project")?;
            if kind != a {
                return Err(format!("this playbook needs a project with the {a} adapter"));
            }
        }
        let picked = o.agent_id.as_deref().and_then(|a| conn.query_row("SELECT id, name FROM agents WHERE id = ?1 AND enabled = 1", params![a], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).ok());
        let lead: Option<(String, String)> = picked.or_else(|| conn.query_row("SELECT id, name FROM agents WHERE lead_of = ?1", params![pb.department], |r| Ok((r.get(0)?, r.get(1)?))).ok());
        let agent_id = lead.as_ref().map(|l| l.0.clone());
        let agent_name = lead.map(|l| l.1).unwrap_or_else(|| "Studio".into());
        let client_project = o.project_id.as_deref().map(|p| is_client_project(&conn, p)).unwrap_or(false);
        let sensitive = pb.department == "clients" || (pb.open_request() && client_project);
        let complexity = match o.complexity.as_deref() { Some("low") => "low", Some("medium") => "medium", Some("high") => "high", _ => pb.complexity };
        let needs_model = !matches!(pb.id, "web.inspect");
        choice = if pb.id == "code.change" {
            Some(crate::delegate::code_model(&conn, sensitive, o.model.as_deref())?)
        } else if needs_model {
            Some(choose_model(&conn, &Profile { complexity, context_chars: 12_000, sensitive }, o.model.as_deref()))
        } else {
            None
        };
        if let Some(c) = &choice {
            if let Some(a) = &c.approval {
                // Nothing is created, nothing is sent. The person decides.
                return Ok(json!({"needs_model_approval": a, "considered": c.considered}));
            }
            if c.model.is_none() {
                return Err(c.warnings.first().cloned().unwrap_or_else(|| "no eligible model".into()));
            }
        }
        let plan = json!({
            "agent": agent_name, "playbook": pb.id,
            "provider": choice.as_ref().and_then(|c| c.model.as_deref()).map(|m| m.split('/').next().unwrap_or("")),
            "model": choice.as_ref().and_then(|c| c.model.clone()),
            "model_reason": choice.as_ref().map(|c| c.reason.clone()),
            "warnings": choice.as_ref().map(|c| c.warnings.clone()).unwrap_or_default(),
            "considered": choice.as_ref().map(|c| c.considered.clone()).unwrap_or_default(),
            "complexity": complexity,
            "approved_model": o.model,
            "revises": o.revises,
            "follows": o.follows,
        });
        conn.execute(
            "INSERT INTO executions (id, project_id, department, agent_id, agent_name, playbook, title, request, state, plan, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'received',?9,?10)",
            params![id, o.project_id, pb.department, agent_id, agent_name, pb.id, title, request, plan.to_string(), now()],
        )
        .map_err(|e| e.to_string())?;
        log_activity(&conn, o.project_id.as_deref(), "execution", &id, "requested", "human", json!({"playbook": pb.id, "agent": agent_name}));
    }
    step(app, &id, "request", "done", &format!("{} requested: {}", pb.title, if request.is_empty() { "(no extra input)" } else { &request }));
    let ctl = Arc::new(lab::RunCtl::default());
    if let Ok(mut c) = controls().lock() {
        c.insert(id.clone(), ctl.clone());
    }
    let (a2, id2, project2) = (app.clone(), id.clone(), o.project_id.clone());
    let model = choice.and_then(|c| c.model);
    std::thread::spawn(move || {
        CURRENT.with(|c| *c.borrow_mut() = Some(ctl));
        run(a2, id2.clone(), pb, project2, request, model);
        if let Ok(mut c) = controls().lock() {
            c.remove(&id2);
        }
    });
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    Ok(get(&conn, &id).unwrap_or(json!({"id": id})))
}

/// Client material: work on it stays on this machine unless a person says yes for that run.
pub fn is_client_project(conn: &Connection, project_id: &str) -> bool {
    conn.query_row("SELECT department = 'clients' OR client_id IS NOT NULL FROM projects WHERE id = ?1", params![project_id], |r| r.get(0)).unwrap_or(false)
}

/// Stops a run. The program it had open is closed and whatever it had written stays recorded.
#[tauri::command]
pub fn exec_cancel(id: String) -> bool {
    match controls().lock().ok().and_then(|c| c.get(&id).cloned()) {
        Some(ctl) => {
            ctl.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        }
        None => false,
    }
}

pub fn running_ids() -> Vec<String> {
    controls().lock().map(|c| c.keys().cloned().collect()).unwrap_or_default()
}

fn order_of(conn: &Connection, id: &str) -> Result<(Order, String), String> {
    let e = get(conn, id).ok_or("this work no longer exists")?;
    let text = |k: &str| e[k].as_str().map(String::from);
    let state = text("state").unwrap_or_default();
    Ok((Order {
        playbook: text("playbook").unwrap_or_default(), project_id: text("project_id"), request: text("request").unwrap_or_default(),
        model: e["plan"]["approved_model"].as_str().map(String::from), agent_id: text("agent_id"), title: text("title"),
        complexity: e["plan"]["complexity"].as_str().map(String::from), revises: e["plan"]["revises"].as_str().map(String::from), follows: None,
    }, state))
}

/// The same order again: after a failure, a stop or a restart of the app.
#[tauri::command]
pub fn exec_retry(app: tauri::AppHandle, id: String, model: Option<String>) -> Result<Value, String> {
    let (mut o, state) = { let db = app.state::<Db>(); let c = db.0.lock().map_err(|e| e.to_string())?; order_of(&c, &id)? };
    if state != "failed" {
        return Err(format!("this work is {state}, there is nothing to retry"));
    }
    o.follows = Some(id);
    if model.is_some() {
        o.model = model;
    }
    start(&app, o)
}

/// "Shorter, and in Spanish": a new version from the previous one. The earlier version is kept.
#[tauri::command]
pub fn exec_revise(app: tauri::AppHandle, id: String, note: String) -> Result<Value, String> {
    let note = note.trim().to_string();
    if note.is_empty() {
        return Err("say what to change".into());
    }
    let (mut o, state) = { let db = app.state::<Db>(); let c = db.0.lock().map_err(|e| e.to_string())?; order_of(&c, &id)? };
    if !["review_requested", "approved", "rejected"].contains(&state.as_str()) {
        return Err(format!("this work is {state}, there is no finished version to change"));
    }
    if !playbook(&o.playbook).map(|p| p.id.starts_with("work.")).unwrap_or(false) {
        // Fixed playbooks and code changes run again with the note added to their request.
        o.request = format!("{}\n\nChange requested: {note}", o.request);
        o.follows = Some(id.clone());
    } else {
        o.request = note.clone();
        o.revises = Some(id.clone());
    }
    let out = start(&app, o)?;
    if state == "review_requested" && out.get("needs_model_approval").is_none() {
        let db = app.state::<Db>();
        let _ = exec_review(app.clone(), db, id, "rejected".into(), Some(format!("Replaced by a new version: {note}")));
    }
    Ok(out)
}

/// Chat can start real work: a clear work verb in a room whose lead has a playbook that fits the
/// resolved project. Returns (playbook id, project id, request text). Nothing else is guessed.
pub fn work_intent(conn: &Connection, route: &Value, text: &str) -> Option<(&'static str, Option<String>, String)> {
    let t = text.to_lowercase();
    const VERBS: &[&str] = &["continue working", "keep working", "work on", "let's work", "lets work", "start working", "get to work", "status check", "check the hub", "check the queue", "analyse", "analyze", "inspect", "sigue trabajando", "seguir trabajando", "seguimos con", "continua con", "continúa con", "continuemos con", "continuar con", "sigue con", "seguir con", "trabaja en", "trabajemos", "analiza", "inspecciona", "revisa el estado", "estado del hub"];
    if !VERBS.iter().any(|v| t.contains(v)) {
        return None;
    }
    let owner = route["owner_department"].as_str()?;
    let pid = route["project_id"].as_str().map(String::from);
    let adapter = pid.as_deref().and_then(|p| project_info(conn, p)).map(|p| p.1).unwrap_or_default();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    let pb = match owner {
        "game" if adapter == "cuentacolores" => "game.hub_status",
        "clients" if adapter == "folder" && has(&["report", "informe", "seo", "analy", "analiz"]) => "clients.report_analysis",
        _ if find_url(text).is_some() && has(&["inspect", "inspecciona", "analy", "analiz"]) => "web.inspect",
        _ => return None,
    };
    Some((pb, pid, text.to_string()))
}

/// Starts a playbook from chat. Same path as everything else, so the same checks and review apply.
pub fn start_from_chat(app: &tauri::AppHandle, playbook_id: &str, project_id: Option<String>, request: String, model: Option<String>) -> Result<Value, String> {
    start(app, Order { playbook: playbook_id.to_string(), project_id, request, model, ..Order::default() })
}

/// The room has open work (the operations team does not: it works at the reception).
pub fn has_open_work(room: &str) -> bool {
    PLAYBOOKS.iter().any(|p| p.department == room && p.id.starts_with("work."))
}

pub fn playbook_department(id: &str) -> Option<&'static str> {
    playbook(id).map(|p| p.department)
}

pub fn playbook_title(id: &str) -> &'static str {
    playbook(id).map(|p| p.title).unwrap_or("work")
}

pub(crate) fn get(conn: &Connection, id: &str) -> Option<Value> {
    conn.query_row("SELECT id, project_id, department, agent_id, agent_name, playbook, title, request, state, steps, plan, deliverable, evidence, validation, review_status, review_note, reviewed_at, model_ref, tokens_in, tokens_out, cost, usage_source, wall_ms, error, created_at, started_at, finished_at FROM executions WHERE id = ?1", params![id], row_json).ok()
}

fn row_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let j = |i: usize| -> Value { serde_json::from_str(&r.get::<_, String>(i).unwrap_or_default()).unwrap_or(Value::Null) };
    Ok(json!({
        "id": r.get::<_, String>(0)?, "project_id": r.get::<_, Option<String>>(1)?, "department": r.get::<_, String>(2)?, "agent_id": r.get::<_, Option<String>>(3)?, "agent_name": r.get::<_, Option<String>>(4)?,
        "playbook": r.get::<_, String>(5)?, "title": r.get::<_, String>(6)?, "request": r.get::<_, String>(7)?, "state": r.get::<_, String>(8)?,
        "steps": j(9), "plan": j(10), "deliverable": r.get::<_, String>(11)?, "evidence": j(12), "validation": j(13),
        "review_status": r.get::<_, String>(14)?, "review_note": r.get::<_, Option<String>>(15)?, "reviewed_at": r.get::<_, Option<String>>(16)?,
        "model_ref": r.get::<_, Option<String>>(17)?, "tokens_in": r.get::<_, Option<i64>>(18)?, "tokens_out": r.get::<_, Option<i64>>(19)?, "cost": r.get::<_, Option<f64>>(20)?,
        "usage_source": r.get::<_, String>(21)?, "wall_ms": r.get::<_, Option<i64>>(22)?, "error": r.get::<_, Option<String>>(23)?,
        "created_at": r.get::<_, String>(24)?, "started_at": r.get::<_, Option<String>>(25)?, "finished_at": r.get::<_, Option<String>>(26)?,
    }))
}

#[tauri::command]
pub fn exec_list(db: State<Db>, department: Option<String>, project_id: Option<String>, limit: Option<i64>) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut sql = "SELECT id, project_id, department, agent_id, agent_name, playbook, title, request, state, steps, plan, deliverable, evidence, validation, review_status, review_note, reviewed_at, model_ref, tokens_in, tokens_out, cost, usage_source, wall_ms, error, created_at, started_at, finished_at FROM executions WHERE 1=1".to_string();
    let mut args: Vec<String> = vec![];
    if let Some(d) = department {
        sql.push_str(" AND department = ?");
        args.push(d);
    }
    if let Some(p) = project_id {
        sql.push_str(" AND project_id = ?");
        args.push(p);
    }
    sql.push_str(&format!(" ORDER BY created_at DESC LIMIT {}", limit.unwrap_or(30).clamp(1, 200)));
    let mut st = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows: Vec<Value> = st.query_map(rusqlite::params_from_iter(args.iter()), row_json).map_err(|e| e.to_string())?.flatten().collect();
    Ok(json!(rows))
}

/// A person approves or rejects the deliverable. Approval records the decision; it does not send,
/// publish, commit or integrate anything.
#[tauri::command]
pub fn exec_review(app: tauri::AppHandle, db: State<Db>, id: String, decision: String, note: Option<String>) -> Result<Value, String> {
    if decision != "approved" && decision != "rejected" {
        return Err("decision must be approved or rejected".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let st: String = conn.query_row("SELECT state FROM executions WHERE id = ?1", params![id], |r| r.get(0)).map_err(|e| e.to_string())?;
    if st != "review_requested" {
        return Err(format!("this execution is {st}, not waiting for review"));
    }
    conn.execute("UPDATE executions SET state = ?2, review_status = ?2, review_note = ?3, reviewed_at = ?4 WHERE id = ?1", params![id, decision, note, now()]).map_err(|e| e.to_string())?;
    let steps: String = conn.query_row("SELECT steps FROM executions WHERE id = ?1", [&id], |r| r.get(0)).unwrap_or_else(|_| "[]".into());
    let mut v: Vec<Value> = serde_json::from_str(&steps).unwrap_or_default();
    v.push(json!({"stage": "review", "status": decision, "detail": note.clone().unwrap_or_default(), "at": now()}));
    let _ = conn.execute("UPDATE executions SET steps = ?2 WHERE id = ?1", params![id, Value::Array(v).to_string()]);
    log_activity(&conn, project_of(&conn, &id).as_deref(), "execution", &id, &decision, "human", json!({"note": note}));
    let out = get(&conn, &id).unwrap_or(Value::Null);
    drop(conn);
    emit_update(&app, &id);
    let _ = app.emit("studio://data-changed", ());
    Ok(out)
}

/// Executions left running by a closed window are marked failed so nothing hangs.
pub fn recover(conn: &Connection) {
    let _ = conn.execute("UPDATE executions SET state='failed', error='The app closed while this was running. Nothing was lost; start it again.' WHERE state IN ('received','running')", []);
}

// ---------------------------------------------------------------------------------------
// Runner
// ---------------------------------------------------------------------------------------

pub(crate) struct Ctx {
    pub conn_project: Option<(String, String, Option<String>)>,
    pub pack: String,
    pub persona: String,
}

pub(crate) fn deliverables_dir() -> PathBuf {
    let base = std::env::var_os("STUDIO_OS_DATA_DIR").map(PathBuf::from).unwrap_or_else(lab::app_dir_default);
    base.join("deliverables")
}

fn run(app: tauri::AppHandle, id: String, pb: &'static Playbook, project_id: Option<String>, request: String, model: Option<String>) {
    let started = Instant::now();
    // Wait for a free place without blocking anything else; Stop works while waiting too.
    let _slot = if model.is_some() {
        let mut slot = Slot::try_take();
        if slot.is_none() {
            step(&app, &id, "queue", "running", "waiting for a free place");
        }
        while slot.is_none() && !stopped() {
            std::thread::sleep(Duration::from_millis(300));
            slot = Slot::try_take();
        }
        slot
    } else {
        None
    };
    if stopped() {
        return fail(&app, &id, "queue", STOPPED);
    }
    set(&app, &id, "UPDATE executions SET state='running', started_at=?2 WHERE id=?1", &[&now()]);
    emit_update(&app, &id);
    // Context
    let ctx = {
        let state = app.state::<Db>();
        let Ok(conn) = state.0.lock() else { return };
        let pack = chat::build_pack(&conn, pb.department, project_id.as_deref(), &request);
        let persona: String = conn
            .query_row("SELECT a.name || ', ' || a.role FROM executions e JOIN agents a ON a.id = e.agent_id WHERE e.id = ?1", params![id], |r| r.get(0))
            .or_else(|_| conn.query_row("SELECT name || ', ' || role FROM agents WHERE lead_of = ?1", params![pb.department], |r| r.get(0)))
            .unwrap_or_else(|_| "a studio specialist".into());
        step_sync(&conn, &id, "context", "done", &format!("{} context items assembled ({} characters). Only approved knowledge is included.", pack.used.len(), pack.text.len()));
        Ctx { conn_project: project_id.as_deref().and_then(|p| project_info(&conn, p)), pack: pack.text, persona }
    };
    emit_update(&app, &id);
    let mut ctx = ctx;
    {
        let lead = crate::memory::lead_agent(&app, pb.department);
        let pname = ctx.conn_project.as_ref().map(|p| p.1.clone()).unwrap_or_default();
        match crate::memory::block(&app, &lead, project_id.as_deref(), &format!("{pname} {} {request}", pb.title)) {
            Some((block, used)) => {
                step(&app, &id, "memory", "done", &format!("memory search: {} passage(s) from approved knowledge ({})", used.len(), used.iter().filter_map(|u| u["title"].as_str()).take(4).collect::<Vec<_>>().join("; ")));
                ctx.pack = format!("{block}\n{}", ctx.pack);
            }
            None => step(&app, &id, "memory", "skipped", "memory search found nothing relevant in approved knowledge"),
        }
    }
    step(&app, &id, "specialist", "done", &format!("{} does this work.", ctx.persona));
    match &model {
        Some(m) => step(&app, &id, "provider", "done", &format!("model {m}")),
        None => step(&app, &id, "provider", "skipped", "no model: this playbook only uses tools"),
    }
    let result = match pb.id {
        _ if stopped() => Err(("execution".into(), STOPPED.into())),
        "code.change" => crate::delegate::code_change(&app, &id, &ctx, &request),
        p if p.starts_with("work.") => crate::delegate::general(&app, &id, &ctx, &request, model.as_deref()),
        "game.hub_status" => game_hub_status(&app, &id, &ctx, model.as_deref()),
        "web.inspect" => web_inspect(&app, &id, &request),
        "design.skill_review" => design_skill_review(&app, &id, &ctx, &request, model.as_deref()),
        "video.creative_plan" | "video.copy" => video_work(&app, &id, pb, &ctx, project_id.as_deref(), &request, model.as_deref()),
        "clients.report_analysis" | "clients.proposal_draft" | "clients.followups" => clients_work(&app, &id, pb, &ctx, project_id.as_deref(), &request, model.as_deref()),
        _ => Err(("execution".into(), "no runner for this playbook".into())),
    };
    match result {
        Ok(_) if stopped() => fail(&app, &id, "execution", STOPPED),
        Err((stage, why)) => fail(&app, &id, &stage, &why),
        Ok(out) => finish_ok(&app, &id, pb, out, started.elapsed().as_millis() as i64),
    }
}

fn step_sync(conn: &Connection, id: &str, stage: &str, status: &str, detail: &str) {
    let cur: String = conn.query_row("SELECT steps FROM executions WHERE id = ?1", [id], |r| r.get(0)).unwrap_or_else(|_| "[]".into());
    let mut v: Vec<Value> = serde_json::from_str(&cur).unwrap_or_default();
    v.push(json!({"stage": stage, "status": status, "detail": detail, "at": now()}));
    let _ = conn.execute("UPDATE executions SET steps = ?2 WHERE id = ?1", params![id, Value::Array(v).to_string()]);
}

pub(crate) struct Output {
    pub deliverable: String,
    pub evidence: Vec<Value>,
    /// Text the deliverable is allowed to draw numbers and facts from.
    pub source: String,
    pub required: Vec<String>,
    pub usage: (Option<i64>, Option<i64>, Option<f64>),
    pub model: Option<String>,
    pub extra_validation: Vec<Value>,
}

pub(crate) type Res = Result<Output, (String, String)>;

fn finish_ok(app: &tauri::AppHandle, id: &str, pb: &Playbook, mut out: Output, wall_ms: i64) {
    step(app, id, "deliverable", "done", &format!("{} characters produced", out.deliverable.len()));
    // Validation: style, truncation, structure, and numbers that the sources do not contain.
    let (cleaned, style) = quality::clean(&out.deliverable);
    out.deliverable = cleaned;
    let req: Vec<&str> = out.required.iter().map(|s| s.as_str()).collect();
    let mut report = quality::report(&out.deliverable, &req, &out.source);
    report["style_fixed"] = json!(style);
    report["checks"] = json!(out.extra_validation);
    let tool_failed = out.extra_validation.iter().any(|c| c["ok"] == false);
    report["ok"] = json!(report["ok"] == true && !tool_failed);
    let ok = report["ok"] == true;
    if report["boundary_flags"].as_array().map(|a| !a.is_empty()).unwrap_or(false) {
        step(app, id, "validation", "warning", "the text advises an action that needs your approval (commit, push, send or deploy); Studio OS will not do it");
    }
    let unsupported = report["unsupported_count"].as_i64().unwrap_or(0);
    step(app, id, "validation", if ok && unsupported == 0 { "passed" } else { "warnings" }, &format!("{} unsupported numbers, truncated: {}, missing sections: {}", unsupported, report["truncated"], report["missing_sections"]));
    let file = deliverables_dir().join(format!("{id}.md"));
    let _ = std::fs::create_dir_all(deliverables_dir());
    let _ = std::fs::write(&file, &out.deliverable);
    let measured = out.usage.0.is_some() || out.usage.1.is_some() || out.usage.2.is_some();
    if let Ok(conn) = app.state::<Db>().0.lock() {
        let _ = conn.execute(
            "UPDATE executions SET state='review_requested', review_status='requested', deliverable=?2, evidence=?3, validation=?4, model_ref=?5, tokens_in=?6, tokens_out=?7, cost=?8, usage_source=?9, wall_ms=?10, finished_at=?11 WHERE id=?1",
            params![id, out.deliverable, Value::Array(out.evidence).to_string(), report.to_string(), out.model, out.usage.0, out.usage.1, out.usage.2, if measured { "measured" } else { "unavailable" }, wall_ms, now()],
        );
        step_sync(&conn, id, "review", "requested", "Waiting for a human decision. Nothing has been sent, published, committed or integrated.");
        log_activity(&conn, project_of(&conn, id).as_deref(), "execution", id, "delivered", "system", json!({"playbook": pb.id, "validation_ok": ok}));
    }
    emit_update(app, id);
    tell(app, id, false);
    let _ = app.emit("studio://data-changed", ());
}

/// One model call with progress, falling back only to models the router already considered fit.
pub(crate) fn call_model(app: &tauri::AppHandle, id: &str, model: &str, prompt: &str, secs: u64) -> Result<lab::Trace, (String, String)> {
    let rayito = app.state::<Db>().0.lock().map(|c| lab::rayito_url(&c)).unwrap_or_default();
    if model.starts_with("rayito/") && lab::ollama_version(&rayito).is_err() {
        return Err(("execution".into(), format!("Rayito (Ollama) is not reachable at {rayito}")));
    }
    step(app, id, "execution", "running", &format!("asking {model}"));
    if model.starts_with("claude-code/") || model.starts_with("codex/") || model.starts_with("vibe/") {
        let tr = crate::office::run_cli(app, model, prompt, secs.max(120));
        if let Some(e) = &tr.error { return Err(("execution".into(), format!("{model} failed: {e}"))); }
        step(app, id, "execution", "done", &format!("{model} answered in {:.0} s", tr.wall_ms as f64 / 1000.0));
        return Ok(tr);
    }
    let dir = std::env::temp_dir().join(format!("studio_os_exec_{}", uid()));
    let _ = std::fs::create_dir_all(&dir);
    let perm = json!({"edit": "deny", "bash": "deny", "webfetch": "deny", "external_directory": "deny"});
    let tr = lab::exec_opencode_with(model, &rayito, prompt, &dir, secs, current_ctl(), &|_, _| {}, Some(perm));
    let _ = std::fs::remove_dir_all(&dir);
    if let Some(e) = &tr.error {
        return Err(("execution".into(), format!("{model} failed: {e}")));
    }
    if tr.final_text.trim().is_empty() {
        return Err(("execution".into(), format!("{model} returned an empty answer")));
    }
    step(app, id, "execution", "done", &format!("{model} answered in {:.0} s", tr.wall_ms as f64 / 1000.0));
    Ok(tr)
}

pub(crate) const HOUSE_RULES: &str = "RULES\n- Reply in the language of the request.\n- Use only the material given. If something is not in it, write that it is unknown or mark it [TODO]. Never invent numbers, dates, prices, names or results.\n- Keep statuses distinct (Implemented, Tested, Approved, Proposed, In progress, Unknown). A claim in a document is not a verified result.\n- No emoji, no em dashes.\n- Use exactly the section headings requested, as markdown headings.\n- You cannot send, publish, commit or run anything. Write only what a person will review.\n";

// ---- Game Lab: Cuentacolores Hub and repository status ---------------------------------

fn game_hub_status(app: &tauri::AppHandle, id: &str, ctx: &Ctx, model: Option<&str>) -> Res {
    let (name, _, path) = ctx.conn_project.clone().ok_or(("tools".to_string(), "project not found".to_string()))?;
    let repo = PathBuf::from(path.ok_or(("tools".to_string(), "the project has no repository path".to_string()))?);
    if !repo.join("tools/gen-images.mjs").is_file() {
        return Err(("tools".into(), "tools/gen-images.mjs was not found in the repository".into()));
    }
    let node = tool_path("node").ok_or(("tools".to_string(), "node was not found".to_string()))?;
    let git = tool_path("git").ok_or(("tools".to_string(), "git was not found".to_string()))?;
    step(app, id, "tools", "done", "node tools/gen-images.mjs status and workers (read-only calls to the Hub through the project's own tool), git status (read-only)");
    let mut evidence = vec![];
    let mut checks = vec![];
    let mut source = String::new();
    for (label, bin, args, secs) in [
        ("Hub job counts (gen-images status)", &node, vec!["tools/gen-images.mjs", "status", "--queue", "--reviews"], 90u64),
        ("Hub workers and pending reviews (gen-images workers)", &node, vec!["tools/gen-images.mjs", "workers"], 90),
        ("Repository state (git status --porcelain)", &git, vec!["status", "--porcelain"], 30),
    ] {
        step(app, id, "execution", "running", label);
        let before = repo_fingerprint(&git, &repo);
        match run_cmd(&repo, bin, &args, secs) {
            Ok(o) => {
                let text = redact(&format!("{}{}", o.stdout, if o.stderr.trim().is_empty() { String::new() } else { format!("\n[stderr]\n{}", o.stderr) }));
                let ok = o.code == Some(0) && !o.timed_out;
                checks.push(json!({"name": label, "ok": ok, "detail": if o.timed_out { "timed out".to_string() } else { format!("exit {:?} in {} ms", o.code, o.ms) }}));
                evidence.push(json!({"label": label, "kind": "tool_output", "command": format!("{} {}", bin.file_name().and_then(|n| n.to_str()).unwrap_or(""), args.join(" ")), "text": text.chars().take(8000).collect::<String>()}));
                source.push_str(&text);
                source.push('\n');
            }
            Err(e) => {
                checks.push(json!({"name": label, "ok": false, "detail": e}));
            }
        }
        // The read-only boundary is checked, not assumed.
        let after = repo_fingerprint(&git, &repo);
        if before != after {
            checks.push(json!({"name": "Repository unchanged by this step", "ok": false, "detail": "the repository state differs after running a tool"}));
        }
    }
    if !checks.iter().any(|c| c["ok"] == true) {
        return Err(("tools".into(), "none of the tools produced output; the Hub may be unreachable".into()));
    }
    checks.push(json!({"name": "Repository boundary", "ok": !checks.iter().any(|c| c["name"] == "Repository unchanged by this step"), "detail": "git status was identical before and after every tool call"}));
    let m = model.ok_or(("provider".to_string(), "no model".to_string()))?;
    let ev_text: String = evidence.iter().map(|e| format!("### {}\n{}\n", e["label"].as_str().unwrap_or(""), e["text"].as_str().unwrap_or(""))).collect();
    let get = |i: usize| evidence.get(i).and_then(|e| e["text"].as_str()).unwrap_or("").to_string();
    let facts = hub_facts(&get(0), &get(1), &get(2));
    let prompt = format!(
        "You are {persona}. Below are MEASURED FACTS and the TOOL OUTPUT for the project {name}. Write a short commentary (at most 200 words) of what needs a human decision: which review items wait, whether a worker is paused, and what looks unusual. Use only the facts and tool output.\n{rules}\nDo not recommend committing, pushing, unpausing or approving anything yourself: those are the owner's decisions. Visual selection and integration approval are human decisions.\nBegin with the heading \"What needs a human decision\".\n\nMEASURED FACTS\n{facts}\n\nPROJECT CONTEXT (approved knowledge)\n{pack}\n\nTOOL OUTPUT\n{ev}\n",
        persona = ctx.persona, name = name, rules = HOUSE_RULES, facts = facts, pack = ctx.pack.chars().take(6500).collect::<String>(), ev = ev_text.chars().take(9000).collect::<String>()
    );
    let tr = call_model(app, id, m, &prompt, 600)?;
    let deliverable = format!(
        "## Measured facts (read from the tools by Studio OS, no model)\n\n{facts}\n## Commentary (written by {m}, not verified)\n\n{}\n\n## Not done by this run\n\nMissing-asset detection and visual review manifests were not produced: the project's check tool writes into the repository, which Studio OS does not do. Visual selection and integration approval stay with you.\n\n## Evidence (verbatim tool output)\n\n{}",
        tr.final_text.trim(), evidence.iter().map(|e| format!("**{}**\n\n```\n{}\n```\n", e["label"].as_str().unwrap_or(""), e["text"].as_str().unwrap_or(""))).collect::<String>()
    );
    Ok(Output { deliverable, evidence, source, required: vec![], usage: (tr.tokens_in, tr.tokens_out, tr.cost), model: Some(m.into()), extra_validation: checks })
}

/// Numbers and states read straight from the tool output. No model is involved.
pub fn hub_facts(status: &str, workers: &str, git: &str) -> String {
    let mut out = String::new();
    // job counts per status: "{ done: 1000 }" and the review split.
    if let Some(l) = status.lines().find(|l| l.trim_start().starts_with("{ done") || l.trim_start().starts_with("{ queued") || l.trim_start().starts_with("{ running")) {
        out.push_str(&format!("- Hub jobs by status: {}\n", l.trim()));
    }
    if let Some(l) = status.lines().find(|l| l.contains("\"pending\"") || l.contains("\"approved\"")) {
        out.push_str(&format!("- Review decisions: {}\n", l.replace(['\'', '"'], "").trim()));
    }
    if let (Some(a), Some(b)) = (workers.find('['), workers.find("\n]")) {
        if b > a {
            if let Ok(v) = serde_json::from_str::<Value>(&workers[a..b + 2]) {
                for w in v.as_array().cloned().unwrap_or_default() {
                    out.push_str(&format!(
                        "- Worker {}: {} ({}), {}, {} capabilities, load {}\n",
                        w["name"].as_str().unwrap_or("?"),
                        if w["online"] == true { "online" } else { "offline" },
                        w["state"].as_str().unwrap_or("?"),
                        if w["paused"].as_i64() == Some(1) { "PAUSED" } else { "not paused" },
                        w["caps_now"].as_array().map(|a| a.len()).unwrap_or(0),
                        w["last_metrics"]["load1"]
                    ));
                }
            }
        }
    }
    if let Some(l) = workers.lines().find(|l| l.starts_with("Ejecutando ahora")) {
        out.push_str(&format!("- {}\n", l.trim()));
    }
    if let Some(l) = workers.lines().find(|l| l.starts_with("Pendientes de revisar")) {
        out.push_str(&format!("- {}\n", l.trim_end_matches(':').trim()));
    }
    let changed: Vec<&str> = git.lines().filter(|l| !l.trim().is_empty()).collect();
    out.push_str(&format!("- Repository: {} changed or untracked paths (read only, not touched by Studio OS): {}\n", changed.len(), changed.iter().map(|l| l.trim()).collect::<Vec<_>>().join(", ")));
    out
}

pub(crate) fn repo_fingerprint(git: &Path, repo: &Path) -> String {
    run_cmd(repo, git, &["status", "--porcelain"], 20).map(|o| o.stdout).unwrap_or_default()
}

// ---- Client Services: analysis of approved knowledge -----------------------------------

fn clients_work(app: &tauri::AppHandle, id: &str, pb: &Playbook, ctx: &Ctx, project_id: Option<&str>, request: &str, model: Option<&str>) -> Res {
    let pid = project_id.ok_or(("context".to_string(), "no project".to_string()))?;
    let (docs, total): (Vec<(String, String, String)>, i64) = {
        let state = app.state::<Db>();
        let conn = state.0.lock().map_err(|e| ("context".to_string(), e.to_string()))?;
        let q = chat::tokens(&format!("{} {}", request, pb.title));
        let mut st = conn.prepare("SELECT title, IFNULL(source_date,''), content FROM context_items WHERE project_id = ?1 AND review_status = 'approved' AND kind = 'doc' AND content != ''").map_err(|e| ("context".to_string(), e.to_string()))?;
        let mut rows: Vec<(usize, (String, String, String))> = st.query_map(params![pid], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).map_err(|e| ("context".to_string(), e.to_string()))?.flatten()
            .map(|d| (chat::overlap(&q, &format!("{} {}", d.0, d.2.chars().take(600).collect::<String>())) + if pb.id == "clients.report_analysis" && (d.0.to_lowercase().contains("informe") || d.0.to_lowercase().contains("report")) { 2 } else { 0 }, d)).collect();
        rows.sort_by(|a, b| b.0.cmp(&a.0).then(b.1 .1.cmp(&a.1 .1)));
        let total = rows.len() as i64;
        (rows.into_iter().map(|r| r.1).collect(), total)
    };
    if docs.is_empty() {
        return Err(("context".into(), "No approved documents. Approve items in the Project tab first; nothing unreviewed is used.".into()));
    }
    // Budget: whole documents, most relevant first.
    let mut used: Vec<(String, String, String)> = vec![];
    let mut budget = 20_000usize;
    for d in docs {
        let take = d.2.chars().count().min(budget.min(9000));
        if take < 400 {
            break;
        }
        budget -= take;
        used.push((d.0, d.1, d.2.chars().take(take).collect()));
        if used.len() >= 6 {
            break;
        }
    }
    step(app, id, "context", "done", &format!("{} of {} approved documents selected: {}", used.len(), total, used.iter().map(|d| d.0.as_str()).collect::<Vec<_>>().join("; ")));
    let material: String = used.iter().map(|d| format!("=== DOCUMENT: {} (file date {}) ===\n{}\n", d.0, d.1, d.2)).collect();
    let task = match pb.id {
        "clients.report_analysis" => "Analyse the client's reports. State what the reports say, what changed between periods when both are present, what is weak or missing, and what the client should do next. Every figure you quote must appear in the documents. Name the document and its date for each finding.",
        "clients.proposal_draft" => "Draft the proposal or commercial document requested. Use only facts in the documents. Prices, fees, deadlines, and commitments that the documents do not state must be written as [TODO] for a person to fill. Do not address or send it to anyone.",
        _ => "List the follow-ups and tasks the documents imply: promised work, pending decisions, dates mentioned, and open questions to put to the client. Each item names its source document and date. Do not schedule or send anything.",
    };
    let m = model.ok_or(("provider".to_string(), "no model".to_string()))?;
    let prompt = format!(
        "You are {persona}, working for the client project in Studio OS.\n{rules}\nTASK: {task}\nREQUEST FROM THE STUDIO OWNER: {req}\nHeadings to use, in this order, as markdown headings (## ...). Where two forms are given, use the one in the language of your answer: {heads}.\n\n{material}",
        persona = ctx.persona, rules = HOUSE_RULES, task = task, req = if request.is_empty() { "(none beyond the task)" } else { request }, heads = pb.sections.iter().map(|s| s.replace('|', " / ")).collect::<Vec<_>>().join(", "), material = material
    );
    let tr = call_model(app, id, m, &prompt, 900)?;
    let evidence: Vec<Value> = used.iter().map(|d| json!({"label": d.0, "kind": "source", "text": format!("file date {}; {} characters given to the model", d.1, d.2.chars().count())})).collect();
    let mut deliverable = tr.final_text.trim().to_string();
    deliverable.push_str("\n\n## Sources given to the model\n");
    for d in &used {
        deliverable.push_str(&format!("- {} (file date {})\n", d.0, d.1));
    }
    deliverable.push_str("\nDraft for human review. Nothing has been sent to the client or anyone else.\n");
    Ok(Output { deliverable, evidence, source: material, required: pb.sections.iter().map(|s| s.to_string()).collect(), usage: (tr.tokens_in, tr.tokens_out, tr.cost), model: Some(m.into()), extra_validation: vec![json!({"name": "Only approved documents used", "ok": true, "detail": format!("{} approved documents", used.len())})] })
}

/// Creative plan and copy for a campaign: the campaign brief, the technical inventory and approved
/// knowledge go in; a draft for approval comes out. The inventory is passed with its limits stated.
fn video_work(app: &tauri::AppHandle, id: &str, pb: &Playbook, ctx: &Ctx, project_id: Option<&str>, request: &str, model: Option<&str>) -> Res {
    let (inp, docs): (crate::campaign::PlanInputs, Vec<(String, String)>) = {
        let state = app.state::<Db>();
        let conn = state.0.lock().map_err(|e| ("context".to_string(), e.to_string()))?;
        let inp = crate::campaign::plan_inputs(&conn, request).ok_or(("context".to_string(), "this work must be started from a campaign".to_string()))?;
        let mut docs: Vec<(String, String)> = vec![];
        if let Some(pid) = project_id {
            let q = chat::tokens(&format!("{} {}", inp.brief, pb.title));
            let mut st = conn.prepare("SELECT title, content FROM context_items WHERE project_id = ?1 AND review_status = 'approved' AND kind = 'doc' AND content != ''").map_err(|e| ("context".to_string(), e.to_string()))?;
            let mut rows: Vec<(usize, (String, String))> = st.query_map(params![pid], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(|e| ("context".to_string(), e.to_string()))?.flatten().map(|d| (chat::overlap(&q, &format!("{} {}", d.0, d.1.chars().take(600).collect::<String>())), d)).collect();
            rows.sort_by(|a, b| b.0.cmp(&a.0));
            docs = rows.into_iter().take(4).map(|r| (r.1 .0, r.1 .1.chars().take(4500).collect())).collect();
        }
        (inp, docs)
    };
    step(app, id, "context", "done", &format!("campaign brief, {} approved documents, inventory {}", docs.len(), if inp.inventory.is_empty() { "not available" } else { "summary (technical only)" }));
    let material: String = docs.iter().map(|d| format!("=== DOCUMENT: {} ===\n{}\n", d.0, d.1)).collect();
    let pieces_txt: String = inp.pieces.iter().map(|p| format!("Piece {}: {} - {}\n", p.0, p.1, p.2.chars().take(500).collect::<String>())).collect();
    let task = if pb.id == "video.creative_plan" {
        format!("Propose {} short vertical pieces for this campaign. Under '## Pieces' write each as a heading '### Piece N: short title' followed by: concept in two or three sentences, the kind of source clips it needs (by folder or topic, only from what the inventory lists), approximate length, and the on-screen text idea. Never claim a clip contains something: the inventory is technical only and nobody has watched or transcribed the clips. Mark every figure, year, price, name or commercial claim you are tempted to use as something to verify, under '## Facts to verify'. Do not invent facts about the business.", inp.target)
    } else {
        "For each approved piece write, under '### Piece N' (same numbers): '- Instagram: ...', '- Facebook: ...', '- Hook: ...', '- CTA: ...', '- Hashtags: ...', '- Date: YYYY-MM-DD', '- Time: HH:MM'. Use only facts present in the brief, the pieces and the approved documents; anything else is [TODO]. Dates and times are proposals for a person to confirm. Under '## Calendar' list them in order. Under '## Facts to verify' list every figure, year, amount and commercial claim you used.".to_string()
    };
    let m = model.ok_or(("provider".to_string(), "no model".to_string()))?;
    let prompt = format!(
        "You are {persona}, working on a video campaign in Studio OS.\n{rules}\nTASK: {task}\nCAMPAIGN: {title}\nBRIEF: {brief}\n{brand}{pieces}INVENTORY:\n{inv}\nAPPROVED CLIENT KNOWLEDGE:\n{mat}\nHeadings to use, in this order, as markdown headings (## ...): {heads}.",
        persona = ctx.persona, rules = HOUSE_RULES, task = task, title = inp.title, brief = inp.brief,
        brand = if inp.brand.is_empty() { String::new() } else { format!("BRAND VALUES (configurable file):\n{}\n", inp.brand) },
        pieces = if pieces_txt.is_empty() { String::new() } else { format!("APPROVED PIECES:\n{pieces_txt}") },
        inv = if inp.inventory.is_empty() { "(no inventory yet)".into() } else { inp.inventory.clone() }, mat = if material.is_empty() { "(none approved)".into() } else { material.chars().take(14000).collect::<String>() },
        heads = pb.sections.join(" / ")
    );
    let tr = call_model(app, id, m, &prompt, 1100)?;
    let mut deliverable = tr.final_text.trim().to_string();
    deliverable.push_str("\n\nDraft for human review. Nothing was edited, sent or published. Clips were not watched or transcribed by this step.\n");
    let evidence = vec![json!({"label": "campaign brief", "kind": "source", "text": inp.brief.chars().take(300).collect::<String>()})];
    Ok(Output { deliverable, evidence, source: format!("{}\n{}\n{}\n{}\n{}", inp.brief, inp.inventory, material, pieces_txt, inp.brand), required: pb.sections.iter().map(|s| s.to_string()).collect(), usage: (tr.tokens_in, tr.tokens_out, tr.cost), model: Some(m.into()), extra_validation: vec![] })
}

// ---- Design: Criterio skills as structured capabilities ---------------------------------

/// The parts of a Criterio SKILL.md that Studio OS uses, parsed rather than pasted whole.
pub struct SkillSpec {
    pub name: String,
    pub purpose: String,
    pub steps: String,
    pub rules: String,
    pub output_template: String,
    /// Labels that the skill's output block names, used to check the deliverable.
    pub output_labels: Vec<String>,
}

pub fn parse_skill(text: &str) -> SkillSpec {
    let (name, _) = crate::capabilities::parse_frontmatter(text);
    let mut sections: Vec<(String, String)> = vec![];
    let mut cur: Option<(String, String)> = None;
    let mut in_code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
        }
        if !in_code && line.starts_with("## ") {
            if let Some(c) = cur.take() {
                sections.push(c);
            }
            cur = Some((line[3..].trim().to_lowercase(), String::new()));
        } else if let Some((_, body)) = cur.as_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    if let Some(c) = cur {
        sections.push(c);
    }
    let get = |k: &str| sections.iter().find(|s| s.0.starts_with(k)).map(|s| s.1.trim().to_string()).unwrap_or_default();
    let output = get("output");
    let template: String = {
        let mut inb = false;
        let mut t = String::new();
        for l in output.lines() {
            if l.trim_start().starts_with("```") {
                inb = !inb;
                continue;
            }
            if inb {
                t.push_str(l);
                t.push('\n');
            }
        }
        if t.is_empty() { output.clone() } else { t }
    };
    let labels = template
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with(['-', '|', '<', '*']))
        .map(|l| if l.contains('<') { l.split(':').next().unwrap_or("").trim().to_string() } else { l.trim_end_matches(':').to_string() })
        .filter(|l| !l.is_empty() && l.chars().count() <= 40 && !l.contains('<'))
        .collect();
    SkillSpec { name: name.unwrap_or_default(), purpose: get("purpose"), steps: get("steps"), rules: get("rules"), output_template: template, output_labels: labels }
}

fn design_skill_review(app: &tauri::AppHandle, id: &str, ctx: &Ctx, request: &str, model: Option<&str>) -> Res {
    // The skill is chosen by name in the request ("critique", "a11y-rules"...) or by matching.
    let (skill, path): (String, String) = {
        let state = app.state::<Db>();
        let conn = state.0.lock().map_err(|e| ("tools".to_string(), e.to_string()))?;
        let mut st = conn.prepare("SELECT name, path FROM capabilities WHERE kind='skill' AND source='criterio' AND level != 'missing'").map_err(|e| ("tools".to_string(), e.to_string()))?;
        let all: Vec<(String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default()))).map_err(|e| ("tools".to_string(), e.to_string()))?.flatten().collect();
        let lower = request.to_lowercase();
        let named = all.iter().filter(|(n, _)| lower.split(|c: char| !(c.is_alphanumeric() || c == '-')).any(|w| w == n)).max_by_key(|(n, _)| n.len()).cloned();
        match named.or_else(|| crate::capabilities::select_skill(&conn, "design", request).and_then(|s| Some((s["name"].as_str()?.to_string(), s["path"].as_str()?.to_string())))) {
            Some(s) => s,
            None => return Err(("tools".into(), "No Criterio skill matched. Name the skill in your request, for example \"critique\" or \"a11y-rules\".".into())),
        }
    };
    let text = std::fs::read_to_string(&path).map_err(|e| ("tools".to_string(), format!("cannot read the skill: {e}")))?;
    let spec = parse_skill(&text);
    step(app, id, "tools", "done", &format!("Criterio skill {skill} parsed: {} output labels, {} characters of steps and rules", spec.output_labels.len(), spec.steps.len() + spec.rules.len()));
    let mut material = request.to_string();
    let mut evidence = vec![json!({"label": format!("Criterio skill: {skill}"), "kind": "source", "text": path})];
    let mut checks = vec![];
    if let Some(url) = find_url(request) {
        step(app, id, "execution", "running", &format!("inspecting {url} with the browser"));
        match inspect_url(app, id, &url) {
            Ok((facts, ev, html_excerpt)) => {
                material.push_str(&format!("\n\nPAGE FACTS (measured by Studio OS)\n{facts}\n\nPAGE HTML (excerpt)\n{html_excerpt}"));
                evidence.extend(ev);
                checks.push(json!({"name": "Page inspected", "ok": true, "detail": url}));
            }
            Err((_, why)) => {
                checks.push(json!({"name": "Page inspected", "ok": false, "detail": why.clone()}));
                material.push_str(&format!("\n\n(The page could not be inspected: {why}. Say so in Not looked at.)"));
            }
        }
    }
    let m = model.ok_or(("provider".to_string(), "no model".to_string()))?;
    let prompt = format!(
        "You are {persona}. Apply the Criterio skill \"{skill}\" to the MATERIAL below. You can read only what is given as text: you cannot see images or run anything, so list that under what you did not look at.\n{rules}\nSKILL PURPOSE\n{purpose}\n\nSKILL STEPS\n{steps}\n\nSKILL RULES\n{srules}\n\nSKILL OUTPUT FORMAT (follow it; keep the label words)\n{template}\n\nPROJECT CONTEXT\n{pack}\n\nMATERIAL\n{material}\n",
        persona = ctx.persona, skill = skill, rules = HOUSE_RULES, purpose = spec.purpose.chars().take(1500).collect::<String>(), steps = spec.steps.chars().take(3500).collect::<String>(), srules = spec.rules.chars().take(3500).collect::<String>(),
        template = spec.output_template.chars().take(2000).collect::<String>(), pack = ctx.pack.chars().take(5500).collect::<String>(), material = material.chars().take(14000).collect::<String>()
    );
    let tr = call_model(app, id, m, &prompt, 900)?;
    let body = tr.final_text.trim().to_string();
    // The skill's own output labels are the structure check. They can be translated, so a miss warns.
    let low = body.to_lowercase();
    let missing: Vec<&String> = spec.output_labels.iter().filter(|l| !low.contains(&l.to_lowercase())).collect();
    checks.push(json!({"name": "Follows the skill's output format", "ok": missing.len() <= spec.output_labels.len() / 2, "detail": if missing.is_empty() { "all output labels present".to_string() } else { format!("labels not found (may be translated): {}", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) }}));
    Ok(Output { deliverable: format!("{body}\n\n---\nMethod: Criterio skill \"{skill}\" (guidance applied by {m}). Text-only review: no screenshot was shown to the model.\n"), evidence, source: material, required: vec![], usage: (tr.tokens_in, tr.tokens_out, tr.cost), model: Some(m.into()), extra_validation: checks })
}

// ---- Browser: Playwright inspection ------------------------------------------------------

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut intag = false;
    for c in s.chars() {
        match c {
            '<' => intag = true,
            '>' => { intag = false; out.push(' ') }
            _ if !intag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn between<'a>(html: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let l = html.to_lowercase();
    let s = l.find(open)? + open.len();
    let e = l[s..].find(close)? + s;
    html.get(s..e)
}

/// Page facts measured from the HTML. Deterministic; no model involved.
pub fn page_facts(html: &str) -> Value {
    let l = html.to_lowercase();
    let imgs = l.matches("<img").count();
    let no_alt = l.split("<img").skip(1).filter(|t| { let tag = t.split('>').next().unwrap_or(""); !tag.contains("alt=") || tag.contains("alt=\"\"") }).count();
    let heading = |h: &str| -> Vec<String> {
        let (o, c) = (format!("<{h}"), format!("</{h}>"));
        l.match_indices(&o).filter_map(|(i, _)| { let rest = &html[i..]; let gt = rest.find('>')?; let end = rest.to_lowercase().find(&c)?; Some(strip_tags(&rest[gt + 1..end])) }).take(12).collect()
    };
    let meta_desc = l.find("name=\"description\"").and_then(|i| { let tag = &html[l[..i].rfind('<')?..]; let tag = tag.split('>').next()?; let k = tag.to_lowercase().find("content=\"")? + 9; Some(tag[k..].split('"').next()?.to_string()) });
    json!({
        "title": between(html, "<title", "</title>").map(|t| strip_tags(&format!("<{t}"))).map(|t| t.trim_start_matches(|c| c == '>' || c == ' ').to_string()),
        "meta_description": meta_desc,
        "html_lang": l.find("<html").and_then(|i| { let tag = l[i..].split('>').next()?; let k = tag.find("lang=\"")? + 6; Some(tag[k..].split('"').next()?.to_string()) }),
        "h1": heading("h1"), "h2": heading("h2"),
        "images": imgs, "images_without_alt": no_alt,
        "links": l.matches("<a ").count(), "forms": l.matches("<form").count(),
        "has_viewport_meta": l.contains("name=\"viewport\""), "has_canonical": l.contains("rel=\"canonical\""),
        "words_in_markup_text": strip_tags(&between(html, "<body", "</body>").unwrap_or("")).split_whitespace().count(),
    })
}

fn inspect_url(app: &tauri::AppHandle, id: &str, url: &str) -> Result<(String, Vec<Value>, String), (String, String)> {
    let dir = deliverables_dir().join(id);
    let r = inspect_core(&dir, url)?;
    step(app, id, "tools", "done", &format!("{} screenshots and page facts collected", r.1.iter().filter(|e| e["kind"] == "screenshot").count()));
    Ok(r)
}

pub fn inspect_core(dir: &Path, url: &str) -> Result<(String, Vec<Value>, String), (String, String)> {
    let pw = tool_path("playwright").ok_or(("tools".to_string(), "Playwright was not found".to_string()))?;
    let curl = tool_path("curl").ok_or(("tools".to_string(), "curl was not found".to_string()))?;
    std::fs::create_dir_all(dir).map_err(|e| ("tools".to_string(), e.to_string()))?;
    let cwd = std::env::temp_dir();
    let mut evidence = vec![];
    let mut shots = vec![];
    for (name, vp) in [("desktop", "1280,800"), ("mobile", "390,844")] {
        let file = dir.join(format!("{name}.png"));
        let vp_arg = format!("--viewport-size={vp}");
        let o = run_cmd(&cwd, &pw, &["screenshot", "--browser", "chromium", "--full-page", &vp_arg, "--timeout", "30000", url, &file.to_string_lossy()], 90).map_err(|e| ("tools".to_string(), e))?;
        if file.is_file() {
            evidence.push(json!({"label": format!("Screenshot ({name} {vp})"), "kind": "screenshot", "path": file.to_string_lossy()}));
            shots.push(name);
        } else {
            return Err(("tools".into(), format!("screenshot failed: {}", redact(o.stderr.trim()).chars().take(300).collect::<String>())));
        }
    }
    let o = run_cmd(&cwd, &curl, &["-sL", "-m", "25", "-A", "StudioOS-inspector", "-o", "-", "-w", "\n__STATUS__%{http_code} %{url_effective}", url], 40).map_err(|e| ("tools".to_string(), e))?;
    let (html, status) = o.stdout.rsplit_once("\n__STATUS__").map(|(h, s)| (h.to_string(), s.trim().to_string())).unwrap_or((o.stdout.clone(), "unknown".into()));
    let facts = page_facts(&html);
    let text = format!("HTTP status and final URL: {status}\nScreenshots saved: {}\n{}", shots.join(", "), serde_json::to_string_pretty(&facts).unwrap_or_default());
    evidence.push(json!({"label": "Page facts", "kind": "tool_output", "text": text.clone()}));
    Ok((text, evidence, html.chars().take(6000).collect()))
}

fn web_inspect(app: &tauri::AppHandle, id: &str, request: &str) -> Res {
    let url = find_url(request).ok_or(("tools".to_string(), "Include a full URL (https://...) in the request.".to_string()))?;
    step(app, id, "tools", "done", "Playwright (headless Chromium, read-only: no form is submitted, nothing is clicked)");
    let (facts, evidence, _) = inspect_url(app, id, &url)?;
    let mut notes = vec![];
    let f: Value = serde_json::from_str(facts.split_once('\n').and_then(|x| x.1.split_once('\n')).map(|x| x.1).unwrap_or("{}")).unwrap_or(Value::Null);
    if f["title"].is_null() || f["title"].as_str() == Some("") { notes.push("No page title.".to_string()); }
    if f["meta_description"].is_null() { notes.push("No meta description.".to_string()); }
    if f["h1"].as_array().map(|a| a.len()).unwrap_or(0) != 1 { notes.push(format!("{} h1 headings (one is expected).", f["h1"].as_array().map(|a| a.len()).unwrap_or(0))); }
    if f["images_without_alt"].as_i64().unwrap_or(0) > 0 { notes.push(format!("{} of {} images have no alt text.", f["images_without_alt"], f["images"])); }
    if f["has_viewport_meta"] == false { notes.push("No viewport meta tag.".into()); }
    let deliverable = format!("## Website inspection\n\nURL: {url}\n\n{facts}\n\n## Observations (rule-based, no model)\n\n{}\n\nScreenshots are stored with this execution and are linked in the evidence list.\n", if notes.is_empty() { "No basic issues found by these checks.".to_string() } else { notes.iter().map(|n| format!("- {n}")).collect::<Vec<_>>().join("\n") });
    Ok(Output { deliverable, evidence, source: facts, required: vec![], usage: (None, None, None), model: None, extra_validation: vec![json!({"name": "Screenshots captured", "ok": true, "detail": "desktop and mobile"})] })
}

pub(crate) fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[tauri::command]
pub fn exec_screenshot(path: String) -> Result<String, String> {
    // Only files inside the deliverables folder can be read, and only as base64 PNG for display.
    let p = PathBuf::from(&path).canonicalize().map_err(|e| e.to_string())?;
    let base = deliverables_dir().canonicalize().map_err(|e| e.to_string())?;
    if !p.starts_with(&base) || p.extension().and_then(|e| e.to_str()) != Some("png") {
        return Err("not a Studio OS screenshot".into());
    }
    let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
    Ok(b64(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn_with_models() -> (std::path::PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!("sos_exec_{}_{}", std::process::id(), uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = crate::db::init(&dir);
        let ins = |id: &str, loc: &str, free: i64, score: f64, ms: i64| {
            c.execute("INSERT INTO lab_models (id, display_name, provider, model_id, locality, free, availability, last_success) VALUES (?1,?1,'p','m',?2,?3,'available','2026-01-01')", params![id, loc, free]).unwrap();
            c.execute("INSERT INTO lab_runs (id, model_ref, scenario, status, queued_at, wall_ms, score) VALUES (?1,?2,'s','completed','t',?3,?4)", params![uid(), id, ms, score]).unwrap();
        };
        ins("rayito/weak", "local", 1, 35.0, 120_000);
        ins("opencode/strong", "remote", 1, 99.0, 9_000);
        (dir, c)
    }

    #[test]
    fn weak_local_model_is_not_chosen_for_hard_work_and_remote_needs_approval() {
        let (_d, c) = conn_with_models();
        let hard = choose_model(&c, &Profile { complexity: "high", context_chars: 10_000, sensitive: true }, None);
        assert!(hard.model.is_none(), "must not silently use the remote model");
        let a = hard.approval.expect("approval is offered");
        assert_eq!(a["model"], "opencode/strong");
        assert!(a["why"].as_str().unwrap().contains("remote"));
        // Easy work is fine on the local model.
        let easy = choose_model(&c, &Profile { complexity: "low", context_chars: 1_000, sensitive: false }, None);
        assert_eq!(easy.model.as_deref(), Some("rayito/weak"));
        // A person's choice is honoured.
        let forced = choose_model(&c, &Profile { complexity: "high", context_chars: 1_000, sensitive: true }, Some("opencode/strong"));
        assert_eq!(forced.model.as_deref(), Some("opencode/strong"));
    }

    #[test]
    fn remote_is_automatic_only_with_policy_and_never_for_sensitive_work() {
        let (_d, c) = conn_with_models();
        c.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('chat_auto_remote','1')", []).ok();
        let open = choose_model(&c, &Profile { complexity: "high", context_chars: 1_000, sensitive: false }, None);
        assert_eq!(open.model.as_deref(), Some("opencode/strong"));
        let client = choose_model(&c, &Profile { complexity: "high", context_chars: 1_000, sensitive: true }, None);
        assert!(client.model.is_none() && client.approval.is_some());
    }

    #[test]
    fn chat_starts_work_only_for_a_clear_request_in_the_right_room() {
        let dir = std::env::temp_dir().join(format!("sos_wi_{}_{}", std::process::id(), uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = crate::db::init(&dir);
        c.execute("INSERT INTO projects (id, name, department, status, description, priority, created_at, updated_at, is_sample, project_type, adapter_kind, adapter_config, goal) VALUES ('p1','Cuentacolores','game','active','','medium','t','t',0,'game','cuentacolores','{}','')", []).unwrap();
        let route = json!({"owner_department": "game", "project_id": "p1"});
        assert_eq!(work_intent(&c, &route, "Pixel, let's continue working on Cuentacolores").map(|x| x.0), Some("game.hub_status"));
        assert_eq!(work_intent(&c, &route, "Pixel, continua con cuentacolores").map(|x| x.0), Some("game.hub_status"));
        assert!(work_intent(&c, &route, "What is pending in visual production?").is_none());
        let other = json!({"owner_department": "media", "project_id": "p1"});
        assert!(work_intent(&c, &other, "let's continue working on this").is_none());
    }

    #[test]
    fn secrets_are_redacted_from_tool_output() {
        let r = redact("token b9c4adfb9814b170eeaae176 and word, plus normal-text and 1234");
        assert!(!r.contains("b9c4adfb9814b170eeaae176"));
        assert!(r.contains("normal-text") && r.contains("1234"));
        // asset ids are kept, prefixed keys are not
        let r = redact("cc_part_hair_fringe_wavy_mohawk2 approved; key sk-abcdefghijklmnop1234");
        assert!(r.contains("cc_part_hair_fringe_wavy_mohawk2"));
        assert!(!r.contains("sk-abcdefghijklmnop1234"));
    }

    #[test]
    fn criterio_skill_is_parsed_into_structure() {
        let t = "---\nname: critique\ndescription: x\n---\n# Critique\n\n## Purpose\nHelp.\n\n## Steps\n1. Look.\n\n## Rules\n- Label.\n\n## Output\n```\nCritique: <what> · Level: <level>\nWhat works\n- <element>\nFindings\n| # | Severity |\nBiggest lever: <one sentence>\n```\n\n## Don'ts\n- no\n";
        let s = parse_skill(t);
        assert_eq!(s.name, "critique");
        assert!(s.purpose.contains("Help") && s.steps.contains("Look") && s.rules.contains("Label"));
        assert_eq!(s.output_labels, vec!["Critique", "What works", "Findings", "Biggest lever"]);
    }

    #[test]
    fn real_criterio_skills_parse_when_present() {
        let Some(home) = std::env::var_os("HOME") else { return };
        let dir = Path::new(&home).join("UX-AI/ux-ai/skills");
        let Ok(rd) = std::fs::read_dir(&dir) else { return };
        let (mut n, mut with_output) = (0, 0);
        for e in rd.flatten() {
            let p = e.path().join("SKILL.md");
            if let Ok(t) = std::fs::read_to_string(&p) {
                let s = parse_skill(&t);
                assert!(!s.name.is_empty(), "{} has no name", p.display());
                n += 1;
                if !s.output_labels.is_empty() { with_output += 1; }
            }
        }
        eprintln!("parsed {n} skills, {with_output} with output labels");
        assert!(n == 0 || with_output > n / 3);
    }

    #[test]
    fn page_facts_are_measured_from_html() {
        let html = "<html lang=\"es\"><head><title>Hola</title><meta name=\"description\" content=\"Desc\"><meta name=\"viewport\" content=\"w\"></head><body><h1>Uno</h1><img src=a><img src=b alt=\"x\"><a href=/>x</a></body></html>";
        let f = page_facts(html);
        assert_eq!(f["images"], 2);
        assert_eq!(f["images_without_alt"], 1);
        assert_eq!(f["meta_description"], "Desc");
        assert_eq!(f["html_lang"], "es");
        assert_eq!(f["h1"][0], "Uno");
        assert_eq!(f["has_viewport_meta"], true);
    }

    #[test]
    fn hub_facts_come_from_the_tool_output() {
        let status = "{ done: 1000 }\n{ '\"pending\"': 18, '\"approved\"': 407, '\"rejected\"': 575 }\nx#1 approved\n";
        let workers = "Endpoint /api/workers: [\n  {\"name\":\"rayito\",\"online\":true,\"state\":\"idle\",\"paused\":1,\"caps_now\":[\"a\",\"b\"],\"last_metrics\":{\"load1\":2.5}}\n]\nEndpoint /api/nodes: 404\nEjecutando ahora (0):\nPendientes de revisar en cocina-demo (18):\n  a | b\n";
        let f = hub_facts(status, workers, " M a.js\n?? _to_delete/\n");
        assert!(f.contains("done: 1000") && f.contains("pending\": 18") || f.contains("pending: 18"));
        assert!(f.contains("Worker rayito: online (idle), PAUSED, 2 capabilities"));
        assert!(f.contains("Pendientes de revisar en cocina-demo (18)"));
        assert!(f.contains("2 changed or untracked paths"));
    }

    #[test]
    #[ignore = "needs network and Playwright"]
    fn website_inspection_end_to_end() {
        let dir = std::env::temp_dir().join(format!("sos_inspect_{}", uid()));
        let (facts, ev, html) = inspect_core(&dir, "https://example.com").unwrap();
        assert!(facts.contains("HTTP status and final URL: 200"));
        assert!(facts.contains("Example Domain"));
        assert_eq!(ev.iter().filter(|e| e["kind"] == "screenshot").count(), 2);
        assert!(ev.iter().all(|e| e["path"].is_null() || Path::new(e["path"].as_str().unwrap()).is_file()));
        assert!(html.contains("<title"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_cmd_times_out_and_captures() {
        let o = run_cmd(Path::new("/tmp"), Path::new("/bin/echo"), &["hi"], 5).unwrap();
        assert_eq!(o.stdout.trim(), "hi");
        let o = run_cmd(Path::new("/tmp"), Path::new("/bin/sleep"), &["5"], 1).unwrap();
        assert!(o.timed_out);
    }
}
