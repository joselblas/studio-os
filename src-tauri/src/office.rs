//! The autonomous office: background discovery, executors and readiness.
//!
//! Discovery runs once at start and then on a slow health loop. Each step reports to the office
//! (event `office://activity`, which the stage turns into character animation) and records evidence
//! in the existing `capabilities` table. Nothing here pretends: a step that fails shows as failed.
//!
//! Levels for an executor: installed (binary found), authenticated (login verified), available
//! (allowed for work by a person and usable), tested (a real answer was received), working (used in
//! a kept execution). Billed or external executors are never used until a person allows them.

use crate::db::{self, Db};
use crate::exec::{self, Choice, Profile};
use crate::lab;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};

#[derive(Default)]
pub struct OfficeState(pub Mutex<Value>);

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

// ---------------------------------------------------------------------------------------
// Executors
// ---------------------------------------------------------------------------------------

pub struct ExecDef {
    pub id: &'static str,
    pub bin: &'static str,
    pub label: &'static str,
    pub model_ref: &'static str,
    pub billing: &'static str,
}

pub const EXECUTORS: &[ExecDef] = &[
    ExecDef { id: "exec:claude-code", bin: "claude", label: "Claude Code", model_ref: "claude-code/default", billing: "Uses your Claude subscription or API account." },
    ExecDef { id: "exec:codex", bin: "codex", label: "Codex CLI", model_ref: "codex/default", billing: "Uses your ChatGPT or OpenAI account." },
    ExecDef { id: "exec:vibe", bin: "vibe", label: "Mistral Vibe", model_ref: "vibe/default", billing: "Uses your Mistral account." },
];

fn exec_def_by_ref(model: &str) -> Option<&'static ExecDef> {
    EXECUTORS.iter().find(|e| model.starts_with(&format!("{}/", e.model_ref.split('/').next().unwrap_or(""))))
}

pub fn allowed(conn: &Connection, id: &str) -> bool {
    db::get_setting(conn, &format!("executor_allowed:{id}")).as_deref() == Some("1")
}

pub fn mode(conn: &Connection) -> String {
    db::get_setting(conn, "office_mode").filter(|m| ["turbo", "economy", "quality"].contains(&m.as_str())).unwrap_or_else(|| "turbo".into())
}

/// Runs one prompt through a CLI executor in an empty scratch directory with tools off.
/// Returns the trace the rest of the app already understands. Tokens only when the CLI reports them.
pub fn run_cli(app: &tauri::AppHandle, model: &str, prompt: &str, secs: u64) -> lab::Trace {
    let started = std::time::Instant::now();
    let mut tr = lab::Trace::default();
    let fail = |mut tr: lab::Trace, e: String| {
        tr.error = Some(e);
        tr
    };
    let Some(def) = exec_def_by_ref(model) else { return fail(tr, format!("{model} is not a known executor")) };
    let Some(bin) = exec::tool_path(def.bin) else { return fail(tr, format!("{} was not found", def.bin)) };
    {
        let db = app.state::<Db>();
        let ok = db.0.lock().map(|c| allowed(&c, def.id)).unwrap_or(false);
        if !ok {
            return fail(tr, format!("{} has not been allowed for work. Allow it in the office readiness panel first.", def.label));
        }
    }
    let dir = std::env::temp_dir().join(format!("studio_os_cli_{}", uuid::Uuid::new_v4().to_string()));
    let _ = std::fs::create_dir_all(&dir);
    let out_file = dir.join("last.txt");
    let out_dir = dir.join("export");
    let o = out_file.to_string_lossy().to_string();
    let od = out_dir.to_string_lossy().to_string();
    let args: Vec<String> = match def.bin {
        "claude" => vec!["-p".into(), prompt.into(), "--output-format".into(), "json".into(), "--tools".into(), "".into(), "--no-session-persistence".into(), "--disable-slash-commands".into()],
        "codex" => vec!["exec".into(), "-s".into(), "read-only".into(), "--skip-git-repo-check".into(), "--ephemeral".into(), "-o".into(), o.clone(), prompt.into()],
        _ => vec!["-p".into(), prompt.into(), "--max-turns".into(), "2".into(), "--approval-policy".into(), "ask".into(), "--output-dir".into(), od.clone(), "--workdir".into(), dir.to_string_lossy().to_string()],
    };
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let res = exec::run_cmd(&dir, &bin, &refs, secs);
    tr.wall_ms = started.elapsed().as_millis() as i64;
    match res {
        Err(e) => tr.error = Some(e),
        Ok(out) if out.timed_out => {
            tr.timed_out = true;
            tr.error = Some(format!("{} did not finish within {secs} s", def.label));
        }
        Ok(out) => match def.bin {
            "claude" => match serde_json::from_str::<Value>(out.stdout.trim()) {
                Ok(v) if v["is_error"].as_bool() != Some(true) => {
                    tr.final_text = v["result"].as_str().unwrap_or("").to_string();
                    tr.tokens_in = v["usage"]["input_tokens"].as_i64().map(|a| a + v["usage"]["cache_read_input_tokens"].as_i64().unwrap_or(0) + v["usage"]["cache_creation_input_tokens"].as_i64().unwrap_or(0));
                    tr.tokens_out = v["usage"]["output_tokens"].as_i64();
                    tr.model_calls = 1;
                }
                Ok(v) => tr.error = Some(format!("Claude Code reported an error: {}", v["result"].as_str().unwrap_or("unknown").chars().take(200).collect::<String>())),
                Err(_) => tr.error = Some(format!("Claude Code gave no JSON answer (exit {:?}): {}", out.code, exec::redact(out.stderr.trim()).chars().take(200).collect::<String>())),
            },
            "codex" => {
                tr.final_text = std::fs::read_to_string(&out_file).unwrap_or_default();
                tr.model_calls = 1;
                if tr.final_text.trim().is_empty() {
                    tr.error = Some(format!("Codex gave no answer (exit {:?}): {}", out.code, exec::redact(out.stderr.trim()).chars().take(200).collect::<String>()));
                }
            }
            _ => {
                tr.final_text = out.stdout.trim().to_string();
                tr.model_calls = 1;
                if let Ok(t) = std::fs::read_to_string(out_dir.join("export.json")) {
                    if let Ok(v) = serde_json::from_str::<Value>(&t) {
                        let u = &v["token_usage"];
                        tr.tokens_in = u["prompt_tokens"].as_i64().or(u["input_tokens"].as_i64());
                        tr.tokens_out = u["completion_tokens"].as_i64().or(u["output_tokens"].as_i64());
                    }
                }
                if tr.final_text.is_empty() {
                    tr.error = Some(format!("Mistral Vibe gave no answer (exit {:?}): {}", out.code, exec::redact(out.stderr.trim()).chars().take(200).collect::<String>()));
                }
            }
        },
    }
    let _ = std::fs::remove_dir_all(&dir);
    tr.final_text = exec::redact(&tr.final_text);
    tr
}

// ---------------------------------------------------------------------------------------
// Capability rows owned by the office
// ---------------------------------------------------------------------------------------

struct Row<'a> {
    id: &'a str,
    kind: &'a str,
    name: &'a str,
    source: &'a str,
    dept: Option<&'a str>,
    desc: &'a str,
    path: Option<String>,
    level: &'a str,
    evidence: String,
}

fn put(app: &tauri::AppHandle, r: Row) {
    let db = app.state::<Db>();
    let Ok(conn) = db.0.lock() else { return };
    // Keep the reason of the last failed test visible; a later discovery must not hide it.
    let mut r = r;
    if let Some(n) = db::get_setting(&conn, &format!("executor_test_note:{}", r.id)) {
        if !n.is_empty() {
            r.evidence = format!("{} Last test: {n}", r.evidence);
        }
    }
    let _ = conn.execute(
        "INSERT INTO capabilities (id, kind, name, source, department, description, path, level, evidence, checked_at, requires_approval)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'[\"spending\",\"external_communication\"]')
         ON CONFLICT(id) DO UPDATE SET name=?3, department=?5, description=?6, path=?7, level=?8, evidence=?9, checked_at=?10",
        params![r.id, r.kind, r.name, r.source, r.dept, r.desc, r.path, r.level, r.evidence, now()],
    );
}

fn test_state(app: &tauri::AppHandle, id: &str) -> (Option<String>, Option<String>) {
    let db = app.state::<Db>();
    let Ok(conn) = db.0.lock() else { return (None, None) };
    conn.query_row("SELECT test_result, tested_at FROM capabilities WHERE id = ?1", params![id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or((None, None))
}

fn record_test(app: &tauri::AppHandle, id: &str, ok: bool, note: &str) {
    let db = app.state::<Db>();
    let Ok(conn) = db.0.lock() else { return };
    let _ = conn.execute(
        "UPDATE capabilities SET test_result = ?2, tested_at = ?3, level = CASE WHEN ?2 = 'ok' THEN 'tested' ELSE level END, evidence = ?4 WHERE id = ?1",
        params![id, if ok { "ok" } else { "failed" }, now(), note],
    );
}

fn used_in_work(app: &tauri::AppHandle, model_prefix: &str) -> bool {
    let db = app.state::<Db>();
    let Ok(conn) = db.0.lock() else { return false };
    conn.query_row("SELECT COUNT(*) FROM executions WHERE model_ref LIKE ?1 AND state = 'approved'", params![format!("{model_prefix}%")], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0
}

// ---------------------------------------------------------------------------------------
// Snapshot and events
// ---------------------------------------------------------------------------------------

fn publish(app: &tauri::AppHandle, snap: &Value) {
    if let Ok(mut g) = app.state::<OfficeState>().0.lock() {
        *g = snap.clone();
    }
    let _ = app.emit("office://state", snap);
}

fn activity(app: &tauri::AppHandle, agent: &str, state: &str, label: &str, ok: Option<bool>) {
    let _ = app.emit("office://activity", json!({"agent": agent, "state": state, "label": label, "ok": ok}));
}

struct Run {
    app: tauri::AppHandle,
    steps: Vec<Value>,
    started: String,
}

impl Run {
    fn snap(&self, phase: &str, message: &str, limits: Vec<Value>, actions: Vec<Value>) -> Value {
        json!({"phase": phase, "message": message, "started_at": self.started, "updated_at": now(), "steps": self.steps, "limitations": limits, "actions": actions})
    }
    /// Starts a step: the owner agent walks to the work and the panel shows the line.
    fn begin(&mut self, id: &str, agent: &str, label: &str) {
        self.steps.retain(|s| s["id"] != id);
        self.steps.push(json!({"id": id, "agent": agent, "label": label, "state": "running", "detail": ""}));
        activity(&self.app, agent, "inspecting", label, None);
        publish(&self.app, &self.snap("discovering", "The office is waking up and checking what it has.", vec![], vec![]));
    }
    /// state: ok, limited (works partly or needs attention), failed (checked and not working), skipped.
    fn end(&mut self, id: &str, state: &str, detail: &str) {
        let mut agent = String::from("nora");
        if let Some(s) = self.steps.iter_mut().find(|s| s["id"] == id) {
            agent = s["agent"].as_str().unwrap_or("nora").to_string();
            s["state"] = json!(state);
            s["detail"] = json!(detail);
        }
        activity(&self.app, &agent, if state == "failed" { "failed" } else { "thinking" }, detail, Some(state == "ok"));
        publish(&self.app, &self.snap("discovering", "The office is waking up and checking what it has.", vec![], vec![]));
    }
}

// ---------------------------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------------------------

fn curl(url: &str, secs: u64) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/curl").args(["-s", "-m", &secs.to_string(), url]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

fn http_code(url: &str, secs: u64) -> Option<u16> {
    let out = std::process::Command::new("/usr/bin/curl").args(["-s", "-m", &secs.to_string(), "-o", "/dev/null", "-w", "%{http_code}", url]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok().filter(|c| *c != 0)
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// Custom OpenAI-compatible providers declared in the user's OpenCode config. Names and addresses
/// only: the key is never read by Studio OS, OpenCode keeps it and uses it when asked to run.
fn opencode_custom_providers() -> Vec<(String, String, String, Vec<String>)> {
    let p = home().join(".config/opencode/opencode.json");
    let Ok(t) = std::fs::read_to_string(p) else { return vec![] };
    let Ok(v) = serde_json::from_str::<Value>(&t) else { return vec![] };
    let mut out = vec![];
    if let Some(map) = v["provider"].as_object() {
        for (id, prov) in map {
            let Some(base) = prov["options"]["baseURL"].as_str() else { continue };
            let models: Vec<String> = prov["models"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
            out.push((id.clone(), prov["name"].as_str().unwrap_or(id).to_string(), base.trim_end_matches('/').to_string(), models));
        }
    }
    out
}

fn tailscale_peers() -> Vec<Value> {
    let bin = ["/usr/local/bin/tailscale", "/opt/homebrew/bin/tailscale", "/Applications/Tailscale.app/Contents/MacOS/Tailscale"].iter().map(PathBuf::from).find(|p| p.exists());
    let Some(bin) = bin else { return vec![] };
    let Ok(out) = exec::run_cmd(Path::new("/"), &bin, &["status", "--json"], 8) else { return vec![] };
    let Ok(v) = serde_json::from_str::<Value>(&out.stdout) else { return vec![] };
    v["Peer"].as_object().map(|m| m.values().cloned().collect()).unwrap_or_default()
}

fn host_of(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).split(['/', ':']).next().unwrap_or("").to_string()
}

pub fn discover(app: &tauri::AppHandle, force_tests: bool) {
    let mut run = Run { app: app.clone(), steps: vec![], started: now() };
    let mut limits: Vec<Value> = vec![];
    let mut actions: Vec<Value> = vec![];
    activity(app, "nora", "waking", "Nora is waking up the studio", None);
    publish(app, &run.snap("discovering", "The office is waking up.", vec![], vec![]));

    // 1. This machine, Ollama and OpenCode: the essentials, checked first.
    run.begin("machine", "nora", "Checking this Mac");
    let host = std::process::Command::new("/usr/sbin/scutil").args(["--get", "ComputerName"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let chip = std::process::Command::new("/usr/sbin/sysctl").args(["-n", "machdep.cpu.brand_string"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    run.end("machine", "ok", &format!("{host}, {chip}"));

    run.begin("ollama", "atlas", "Asking Rayito for its local models");
    let rayito = { let db = app.state::<Db>(); let c = db.0.lock().unwrap(); lab::rayito_url(&c) };
    let ollama = lab::ollama_version(&rayito).and_then(|v| lab::ollama_tags(&rayito).map(|t| (v, t.len())));
    match &ollama {
        Ok((v, n)) => {
            let (tr, _) = test_state(app, "provider:ollama");
            let tested = { let db = app.state::<Db>(); let c = db.0.lock().unwrap(); c.query_row("SELECT COUNT(*) FROM lab_models WHERE id LIKE 'rayito/%' AND last_success IS NOT NULL", [], |r| r.get::<_, i64>(0)).unwrap_or(0) };
            put(app, Row { id: "provider:ollama", kind: "provider", name: "Ollama (Rayito, local models)", source: "ollama", dept: Some("ai"), desc: "Local model server. Models and benchmark scores live in the AI Lab.", path: None, level: if tested > 0 || tr.as_deref() == Some("ok") { "tested" } else { "available" }, evidence: format!("Ollama {v} at {rayito}, {n} models installed. {tested} of them answered in the AI Lab.") });
            run.end("ollama", "ok", &format!("Ollama {v} answers at {rayito} with {n} models"));
        }
        Err(e) => {
            put(app, Row { id: "provider:ollama", kind: "provider", name: "Ollama (Rayito, local models)", source: "ollama", dept: Some("ai"), desc: "Local model server.", path: None, level: "missing", evidence: format!("Not answering at {rayito}: {e}") });
            run.end("ollama", "failed", &format!("Ollama does not answer at {rayito}"));
            limits.push(json!({"id": "ollama", "text": "Local models are unavailable: Ollama does not answer on Rayito."}));
        }
    }

    run.begin("opencode", "atlas", "Checking OpenCode and its free models");
    let oc = exec::tool_path("opencode");
    let oc_ok = oc.as_ref().and_then(|p| exec::run_cmd(Path::new("/"), p, &["--version"], 10).ok()).filter(|o| o.code == Some(0)).map(|o| o.stdout.trim().to_string());
    match (&oc, &oc_ok) {
        (Some(p), Some(v)) => {
            let n = { let db = app.state::<Db>(); let c = db.0.lock().unwrap(); c.query_row("SELECT COUNT(*) FROM lab_models WHERE id LIKE 'opencode/%' AND last_success IS NOT NULL", [], |r| r.get::<_, i64>(0)).unwrap_or(0) };
            let level = if used_in_work(app, "opencode/") { "working" } else if n > 0 { "tested" } else { "available" };
            put(app, Row { id: "tool:opencode:opencode", kind: "tool", name: "OpenCode CLI", source: "opencode", dept: Some("ai"), desc: "Runs models for room chat, playbooks and AI Lab benchmarks.", path: Some(p.to_string_lossy().to_string()), level, evidence: format!("OpenCode {v}. {n} free remote models have answered in the AI Lab.") });
            run.end("opencode", "ok", &format!("OpenCode {v}, {n} models with a recorded answer"));
        }
        _ => {
            put(app, Row { id: "tool:opencode:opencode", kind: "tool", name: "OpenCode CLI", source: "opencode", dept: Some("ai"), desc: "Runs models for room chat, playbooks and AI Lab benchmarks.", path: oc.map(|p| p.to_string_lossy().to_string()), level: "missing", evidence: "OpenCode did not answer --version.".into() });
            run.end("opencode", "failed", "OpenCode was not found or did not answer");
            limits.push(json!({"id": "opencode", "text": "OpenCode is missing: free remote models cannot be used."}));
        }
    }

    // 2. Other machines.
    run.begin("maxi", "atlas", "Calling Maxi");
    let hub_url = std::fs::read_to_string(home().join("Estudio/local.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["hub"].as_str().map(String::from)).unwrap_or_else(|| "http://maxi.local:8800".into());
    let hub = curl(&format!("{}/api/health", hub_url.trim_end_matches('/')), 8).filter(|s| s.contains("ok"));
    run.end("maxi", if hub.is_some() { "ok" } else { "failed" }, &if hub.is_some() { format!("Maxi answers at {hub_url}") } else { format!("Maxi did not answer at {hub_url}") });
    run.begin("hub", "pixel", "Pixel checks the Cuentacolores Hub");
    let hub_repo = home().join("Estudio/hub/server.py").exists() || home().join("Estudio/proyectos/cocina-demo/tools/gen-images.mjs").exists();
    put(app, Row { id: "tool:hub:production-hub", kind: "tool", name: "Production Hub (asset pipeline)", source: "hub", dept: Some("game"), desc: "Existing image Hub and asset pipeline used by Cuentacolores. Not recreated by Studio OS.", path: None, level: if hub.is_some() { "available" } else if hub_repo { "installed" } else { "missing" }, evidence: if hub.is_some() { format!("The Hub answers at {hub_url} (health check, no token). Pixel reads it through the project's own tool.") } else { format!("Hub tooling found but nothing answers at {hub_url}.") } });
    run.end("hub", if hub.is_some() { "ok" } else { "failed" }, if hub.is_some() { "The Hub is up" } else { "The Hub is not answering" });
    if hub.is_none() {
        limits.push(json!({"id": "maxi", "text": "Maxi or the Hub is not answering. Image production is unavailable until it is back."}));
    }

    // 3. Executors (Claude Code, Codex, Mistral Vibe).
    for def in EXECUTORS {
        let sid = def.id.replace("exec:", "");
        run.begin(&sid, "atlas", &format!("Looking for {}", def.label));
        let path = exec::tool_path(def.bin);
        let ver = path.as_ref().and_then(|p| exec::run_cmd(Path::new("/"), p, &["--version"], 10).ok()).filter(|o| o.code == Some(0)).map(|o| o.stdout.lines().next().unwrap_or("").trim().to_string());
        let Some(ver) = ver else {
            put(app, Row { id: def.id, kind: "executor", name: def.label, source: "agent-runtime", dept: None, desc: "Agent command line used as an executor for real work.", path: path.map(|p| p.to_string_lossy().to_string()), level: "missing", evidence: "Not found on the search path (including the Homebrew and ~/.local/bin folders a GUI launch lacks).".into() });
            run.end(&sid, "failed", &format!("{} was not found", def.label));
            continue;
        };
        // Authentication: only what can be verified without a billed call.
        let auth: Option<bool> = match def.bin {
            "claude" => exec::run_cmd(Path::new("/"), path.as_ref().unwrap(), &["auth", "status"], 10).ok().and_then(|o| serde_json::from_str::<Value>(&o.stdout).ok()).and_then(|v| v["loggedIn"].as_bool()),
            "codex" => exec::run_cmd(Path::new("/"), path.as_ref().unwrap(), &["login", "status"], 10).ok().map(|o| format!("{}{}", o.stdout, o.stderr).to_lowercase().contains("logged in")),
            _ => None,
        };
        let is_allowed = { let db = app.state::<Db>(); let c = db.0.lock().unwrap(); allowed(&c, def.id) };
        let (tres, _) = test_state(app, def.id);
        let level = if used_in_work(app, def.model_ref.split('/').next().unwrap_or("")) { "working" }
            else if tres.as_deref() == Some("ok") && is_allowed { "tested" }
            else if is_allowed && auth != Some(false) { "available" }
            else if auth == Some(true) { "authenticated" }
            else { "installed" };
        let auth_text = match auth { Some(true) => "login verified", Some(false) => "not logged in", None => "login can only be verified by a test run" };
        put(app, Row { id: def.id, kind: "executor", name: def.label, source: "agent-runtime", dept: None, desc: "Agent command line used as an executor for real work, with tools off and no repository access.", path: path.map(|p| p.to_string_lossy().to_string()), level, evidence: format!("{ver}; {auth_text}; {}. {}", if is_allowed { "allowed for work" } else { "not allowed for work yet" }, def.billing) });
        if auth == Some(false) {
            run.end(&sid, "limited", &format!("{} is installed but not logged in", def.label));
            limits.push(json!({"id": sid, "text": format!("{} is installed but not logged in. Run its login in a terminal when you want to use it.", def.label)}));
        } else if !is_allowed {
            run.end(&sid, "limited", &format!("{} is {}; waiting for your permission to use it", def.label, auth_text));
            actions.push(json!({"id": format!("allow:{}", def.id), "executor": def.id, "label": format!("Allow {} for work", def.label), "detail": format!("{}: {}. {}", def.label, auth_text, def.billing)}));
        } else {
            run.end(&sid, "ok", &format!("{} is allowed ({}){}", def.label, auth_text, if tres.as_deref() == Some("ok") { ", tested" } else { ", not tested yet" }));
        }
    }

    // 4. Remote model infrastructure over Tailscale, from the user's own OpenCode configuration.
    run.begin("remote", "atlas", "Looking for remote model servers on Tailscale");
    let peers = tailscale_peers();
    let customs = opencode_custom_providers();
    if customs.is_empty() {
        run.end("remote", "skipped", "No custom remote model provider is configured in OpenCode");
    }
    for (pid, pname, base, models) in customs.iter() {
        let host = host_of(base);
        let peer = peers.iter().find(|p| p["DNSName"].as_str().map(|d| d.trim_end_matches('.') == host).unwrap_or(false) || p["HostName"].as_str() == Some(host.as_str()));
        let online = peer.and_then(|p| p["Online"].as_bool());
        if let Some(p) = peer {
            let hn = p["HostName"].as_str().unwrap_or(&host).to_string();
            put(app, Row { id: &format!("machine:{hn}"), kind: "machine", name: &hn, source: "tailscale", dept: Some("ai"), desc: &format!("Remote model server on Tailscale ({}).", p["OS"].as_str().unwrap_or("unknown OS")),
                path: None, level: if online == Some(true) { "available" } else { "missing" }, evidence: format!("Tailscale peer {} is {}. It serves {pname} for OpenCode.", p["TailscaleIPs"][0].as_str().unwrap_or(&host), if online == Some(true) { "online" } else { "offline" }) });
        }
        let cap = format!("provider:{pid}");
        let model = models.first().cloned().unwrap_or_default();
        let code = http_code(&format!("{base}/models"), 8);
        let reachable = matches!(code, Some(200) | Some(401) | Some(403));
        let (tres, ttime) = test_state(app, &cap);
        let fresh = ttime.as_deref().and_then(|t| chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M:%S").ok()).map(|t| (chrono::Local::now().naive_local() - t).num_hours() < 6).unwrap_or(false);
        let net = match (peer.is_some(), online) { (true, Some(true)) => "peer online on Tailscale", (true, _) => "peer listed on Tailscale but offline", _ => "not a Tailscale peer (public or LAN address)" };
        if !reachable {
            put(app, Row { id: &cap, kind: "provider", name: &format!("{pname} ({model})"), source: "opencode-provider", dept: Some("ai"), desc: "Remote OpenAI-compatible model server declared in OpenCode.", path: None, level: "missing", evidence: format!("{base}/models did not answer ({net}).") });
            run.end("remote", "failed", &format!("{pname} does not answer ({net})"));
            limits.push(json!({"id": cap, "text": format!("{pname} is unreachable: {net}. It will be retried in the background.")}));
            continue;
        }
        if tres.as_deref() == Some("ok") && fresh && !force_tests {
            run.end("remote", "ok", &format!("{pname} answered a test less than 6 hours ago"));
            continue;
        }
        run.begin("remote", "atlas", &format!("Atlas sends a test question to {pname}"));
        let rayito2 = rayito.clone();
        let dir = std::env::temp_dir().join(format!("studio_os_probe_{}", uuid::Uuid::new_v4().to_string()));
        let _ = std::fs::create_dir_all(&dir);
        let perm = json!({"edit": "deny", "bash": "deny", "webfetch": "deny", "external_directory": "deny"});
        let tr = lab::exec_opencode_with(&format!("{pid}/{model}"), &rayito2, "Reply with the single word OK.", &dir, 120, Arc::new(lab::RunCtl::default()), &|_, _| {}, Some(perm));
        let _ = std::fs::remove_dir_all(&dir);
        let ok = tr.error.is_none() && !tr.final_text.trim().is_empty();
        let note = if ok { format!("{model} answered a test question in {:.1} s ({net}, HTTP {}).", tr.wall_ms as f64 / 1000.0, code.unwrap_or(0)) } else { format!("{model} reachable ({net}, HTTP {}) but the test question failed: {}", code.unwrap_or(0), tr.error.clone().unwrap_or_else(|| "empty answer".into()).chars().take(160).collect::<String>()) };
        put(app, Row { id: &cap, kind: "provider", name: &format!("{pname} ({model})"), source: "opencode-provider", dept: Some("ai"), desc: "Remote OpenAI-compatible model server declared in OpenCode. The key stays in OpenCode.", path: None, level: if ok { "tested" } else { "installed" }, evidence: note.clone() });
        record_test(app, &cap, ok, &note);
        run.end("remote", if ok { "ok" } else { "limited" }, &note);
        if !ok { limits.push(json!({"id": cap, "text": note})); }
    }

    // 5. Tools and skills: Playwright, Criterio. Existing discovery, run once here.
    run.begin("tools", "vera", "Vera checks Criterio, and Ada the browser tools");
    let found = crate::capabilities::discover_public();
    {
        let db = app.state::<Db>();
        let conn = db.0.lock().unwrap();
        // The office owns executors and Ollama now: retire the old "not wired" rows.
        let _ = conn.execute("DELETE FROM capabilities WHERE id IN ('tool:claude:claude','tool:codex:codex','tool:vibe:vibe','tool:ollama:ollama')", []);
        crate::capabilities::refresh_found(&conn, found);
    }
    let (skills, pw) = {
        let db = app.state::<Db>();
        let c = db.0.lock().unwrap();
        let s: i64 = c.query_row("SELECT COUNT(*) FROM capabilities WHERE kind='skill' AND level != 'missing'", [], |r| r.get(0)).unwrap_or(0);
        let p: String = c.query_row("SELECT level FROM capabilities WHERE id='tool:playwright:playwright'", [], |r| r.get(0)).unwrap_or_else(|_| "missing".into());
        (s, p)
    };
    run.end("tools", if pw != "missing" && skills > 0 { "ok" } else { "limited" }, &format!("{skills} Criterio skills, Playwright is {pw}"));
    if pw == "missing" { limits.push(json!({"id": "playwright", "text": "Playwright is missing: websites cannot be inspected."})); }

    // 6. Verdict. Action required only when nothing can safely run.
    let usable = ollama.is_ok() || oc_ok.is_some();
    let (phase, msg) = if !usable {
        ("action_required", "No model can run. Start Ollama on Rayito or install OpenCode, then check again.".to_string())
    } else {
        let ok_n = run.steps.iter().filter(|s| s["state"] == "ok").count();
        ("ready", format!("The studio is ready. {ok_n} of {} resources checked and working{}.", run.steps.len(), if limits.is_empty() && actions.is_empty() { String::new() } else { ", with a few limits below".into() }))
    };
    activity(app, "nora", if phase == "ready" { "ready" } else { "asking" }, &msg, Some(phase == "ready"));
    {
        let db = app.state::<Db>();
        let conn = db.0.lock().unwrap();
        db::set_setting(&conn, "office_last_discovery", &now());
    }
    publish(app, &run.snap(phase, &msg, limits, actions));
    let _ = app.emit("studio://data-changed", ());
}

/// Cheap health loop: reachability only, no inference, no heavy checks. Re-runs the full discovery
/// at a slow interval so tools installed later are found without a restart.
pub fn spawn_background(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        discover(&app, false);
        let mut n = 0u32;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(300));
            n += 1;
            if n % 6 == 0 {
                discover(&app, false);
            } else {
                // Light check: only the machines and the remote server, to keep the table honest.
                let rayito = { let db = app.state::<Db>(); let c = db.0.lock().unwrap(); lab::rayito_url(&c) };
                let up = lab::ollama_version(&rayito).is_ok();
                if !up {
                    let db = app.state::<Db>();
                    let r = db.0.lock().map(|c| { let _ = c.execute("UPDATE capabilities SET level = 'missing', evidence = 'Ollama stopped answering', checked_at = ?1 WHERE id = 'provider:ollama'", params![now()]); });
                    drop(r);
                }
            }
        }
    });
}

// ---------------------------------------------------------------------------------------
// Routing by executor
// ---------------------------------------------------------------------------------------

/// Executor candidates in policy order (strongest first). The order is a policy, not a measurement:
/// no executor has a benchmark yet, and the explanation says so.
pub fn work_only_options(conn: &Connection) -> Vec<Value> {
    candidates(conn).into_iter().map(|(m, label, billed)| json!({"model": m, "label": label, "billed": billed})).collect()
}

fn candidates(conn: &Connection) -> Vec<(String, String, bool)> {
    let mut v = vec![];
    for def in EXECUTORS {
        let lvl: Option<String> = conn.query_row("SELECT level FROM capabilities WHERE id = ?1", params![def.id], |r| r.get(0)).ok();
        if allowed(conn, def.id) && matches!(lvl.as_deref(), Some("available") | Some("tested") | Some("working")) {
            v.push((def.model_ref.to_string(), def.label.to_string(), true));
        }
    }
    if let Ok(mut st) = conn.prepare("SELECT id, name FROM capabilities WHERE id LIKE 'provider:%' AND source = 'opencode-provider' AND level IN ('tested','working')") {
        let rows: Vec<(String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()).unwrap_or_default();
        for (id, name) in rows {
            // "Name (model)" -> provider/model
            let pid = id.trim_start_matches("provider:");
            if let Some(model) = name.rsplit_once('(').map(|(_, m)| m.trim_end_matches(')').to_string()) {
                v.push((format!("{pid}/{model}"), name.clone(), false));
            }
        }
    }
    v
}

/// Accounts a person has said yes to and that answered their check, in policy order.
pub fn allowed_accounts(conn: &Connection) -> Vec<String> {
    candidates(conn).into_iter().filter(|c| c.2).map(|c| c.0).collect()
}

/// Auto routing across executors. Returns None to let the benchmark-based router decide.
pub fn executor_choice(conn: &Connection, p: &Profile) -> Option<Choice> {
    let m = mode(conn);
    let hard = p.complexity == "high" || (m == "quality" && p.complexity == "medium");
    if !hard {
        return None;
    }
    pick(conn, p, false)
}

/// The benchmark router found no local model that reaches the bar and would ask for approval to go
/// remote. If a person has already allowed an executor (never in Economy, never for client material),
/// use it instead of asking again.
pub fn escalate_to_allowed_executor(conn: &Connection, p: &Profile, needed: &str) -> Option<Choice> {
    if p.sensitive || mode(conn) == "economy" {
        return None;
    }
    let mut ch = pick(conn, p, true)?;
    ch.reason = format!("{} No local model reaches the bar for this task ({needed}).", ch.reason);
    Some(ch)
}

fn pick(conn: &Connection, p: &Profile, billed_only: bool) -> Option<Choice> {
    let m = mode(conn);
    let mut c = candidates(conn);
    if billed_only {
        c.retain(|x| x.2);
    }
    if m == "economy" {
        c.retain(|x| !x.2);
    }
    if m == "economy" {
        c.sort_by_key(|x| x.2); // free ones first
    }
    let (model, label, billed) = c.into_iter().next()?;
    let why = format!(
        "Auto ({m}): a {} task. {label} is {} and was chosen by policy order, not by benchmark: it has none in the AI Lab yet.",
        p.complexity,
        if billed { "allowed by you and billed to your own account" } else { "a free remote model checked with a real test question" }
    );
    if p.sensitive {
        // Client material would leave this machine: the person decides for this run.
        let local = crate::chat::model_candidates(conn).into_iter().find(|c| c.locality == "local");
        return Some(Choice {
            model: None,
            approval: Some(json!({"model": model, "locality": "remote", "benchmark": null, "free": !billed,
                "local_model": local.as_ref().map(|l| l.model_ref.clone()), "local_benchmark": local.and_then(|l| l.mean_score),
                "why": format!("This is client material. {label} is remote{}: it would read what we know about this project.", if billed { " and uses your account" } else { " and free" })})),
            warnings: vec![],
            considered: vec![],
            reason: "A stronger executor is available and needs your approval for client material.".into(),
        });
    }
    Some(Choice { model: Some(model), approval: None, warnings: vec![], considered: vec![], reason: why })
}

// ---------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------

#[tauri::command]
pub fn office_state(app: tauri::AppHandle) -> Value {
    let snap = app.state::<OfficeState>().0.lock().map(|g| g.clone()).unwrap_or(Value::Null);
    let db = app.state::<Db>();
    let (m, allowed_ids) = match db.0.lock() {
        Ok(c) => (mode(&c), EXECUTORS.iter().filter(|e| allowed(&c, e.id)).map(|e| e.id).collect::<Vec<_>>()),
        Err(_) => ("turbo".into(), vec![]),
    };
    json!({"snapshot": snap, "mode": m, "allowed": allowed_ids})
}

#[tauri::command]
pub fn office_rediscover(app: tauri::AppHandle) {
    std::thread::spawn(move || discover(&app, true));
}

#[tauri::command]
pub fn office_set_mode(db: tauri::State<Db>, mode: String) -> Result<(), String> {
    if !["turbo", "economy", "quality"].contains(&mode.as_str()) {
        return Err("unknown mode".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::set_setting(&conn, "office_mode", &mode);
    Ok(())
}

/// A person allows (or revokes) a billed executor. Allowing triggers one real test question.
#[tauri::command]
pub fn office_allow_executor(app: tauri::AppHandle, id: String, allow: bool) -> Result<(), String> {
    let def = EXECUTORS.iter().find(|e| e.id == id).ok_or("unknown executor")?;
    {
        let db = app.state::<Db>();
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        db::set_setting(&conn, &format!("executor_allowed:{}", def.id), if allow { "1" } else { "0" });
        crate::project_intel::log_activity(&conn, None, "executor", def.id, if allow { "allowed" } else { "revoked" }, "user", json!({"label": def.label}));
    }
    std::thread::spawn(move || {
        if allow {
            activity(&app, "atlas", "inspecting", &format!("Atlas tests {} with one question", def.label), None);
            let tr = run_cli(&app, def.model_ref, "Reply with the single word OK.", 150);
            let ok = tr.error.is_none() && !tr.final_text.trim().is_empty();
            let note = if ok { format!("Answered a test question in {:.1} s{}.", tr.wall_ms as f64 / 1000.0, tr.tokens_out.map(|t| format!(", {t} tokens out")).unwrap_or_default()) } else { format!("Test question failed: {}", tr.error.unwrap_or_default().chars().take(200).collect::<String>()) };
            record_test(&app, def.id, ok, &note);
            if let Ok(conn) = app.state::<Db>().0.lock() {
                db::set_setting(&conn, &format!("executor_test_note:{}", def.id), if ok { "" } else { &note });
            }
            activity(&app, "atlas", if ok { "thinking" } else { "failed" }, &note, Some(ok));
        }
        discover(&app, false);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let dir = std::env::temp_dir().join(format!("sos_office_{}_{}", std::process::id(), uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::db::init(&dir)
    }
    fn cap(c: &Connection, id: &str, source: &str, name: &str, level: &str) {
        c.execute("INSERT OR REPLACE INTO capabilities (id, kind, name, source, description, level, evidence, checked_at, requires_approval) VALUES (?1,'executor',?3,?2,'',?4,'t','t','[]')", params![id, source, name, level]).unwrap();
    }
    fn hard(sensitive: bool) -> Profile {
        Profile { complexity: "high", context_chars: 1000, sensitive }
    }

    #[test]
    fn a_billed_executor_is_never_used_until_a_person_allows_it() {
        let c = conn();
        cap(&c, "exec:claude-code", "agent-runtime", "Claude Code", "authenticated");
        assert!(executor_choice(&c, &hard(false)).is_none(), "authenticated but not allowed");
        db::set_setting(&c, "executor_allowed:exec:claude-code", "1");
        assert!(executor_choice(&c, &hard(false)).is_none(), "allowed but still only authenticated, not available");
        cap(&c, "exec:claude-code", "agent-runtime", "Claude Code", "available");
        let ch = executor_choice(&c, &hard(false)).unwrap();
        assert_eq!(ch.model.as_deref(), Some("claude-code/default"));
        assert!(ch.reason.contains("not by benchmark"));
    }

    #[test]
    fn client_material_needs_a_yes_before_it_goes_to_an_executor() {
        let c = conn();
        db::set_setting(&c, "executor_allowed:exec:codex", "1");
        cap(&c, "exec:codex", "agent-runtime", "Codex CLI", "tested");
        let ch = executor_choice(&c, &hard(true)).unwrap();
        assert!(ch.model.is_none());
        assert_eq!(ch.approval.unwrap()["model"], "codex/default");
    }

    #[test]
    fn economy_skips_billed_executors_and_easy_work_is_left_to_the_benchmark_router() {
        let c = conn();
        db::set_setting(&c, "executor_allowed:exec:claude-code", "1");
        cap(&c, "exec:claude-code", "agent-runtime", "Claude Code", "tested");
        db::set_setting(&c, "office_mode", "economy");
        assert!(executor_choice(&c, &hard(false)).is_none());
        db::set_setting(&c, "office_mode", "turbo");
        assert!(executor_choice(&c, &Profile { complexity: "low", context_chars: 10, sensitive: false }).is_none());
    }

    #[test]
    fn a_tested_remote_provider_is_a_candidate_without_any_permission() {
        let c = conn();
        c.execute("INSERT INTO capabilities (id, kind, name, source, description, level, evidence, checked_at, requires_approval) VALUES ('provider:lemonade','provider','Lemonade Qwen (Qwen4-35B-A3B-Loom)','opencode-provider','','tested','t','t','[]')", []).unwrap();
        let ch = executor_choice(&c, &hard(false)).unwrap();
        assert_eq!(ch.model.as_deref(), Some("lemonade/Qwen4-35B-A3B-Loom"));
        // an untested one is not
        c.execute("UPDATE capabilities SET level = 'installed' WHERE id = 'provider:lemonade'", []).unwrap();
        assert!(executor_choice(&c, &hard(false)).is_none());
    }

    #[test]
    fn only_allowed_and_checked_executors_are_offered_for_work() {
        let c = conn();
        cap(&c, "exec:codex", "agent-runtime", "Codex CLI", "tested");
        assert!(work_only_options(&c).is_empty(), "not allowed yet");
        db::set_setting(&c, "executor_allowed:exec:codex", "1");
        let o = work_only_options(&c);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0]["model"], "codex/default");
        assert_eq!(o[0]["billed"], true);
    }

    #[test]
    fn a_person_allowed_executor_replaces_a_remote_approval_ask_but_never_for_clients_or_economy() {
        let c = conn();
        db::set_setting(&c, "executor_allowed:exec:claude-code", "1");
        cap(&c, "exec:claude-code", "agent-runtime", "Claude Code", "tested");
        let p = Profile { complexity: "medium", context_chars: 1000, sensitive: false };
        let ch = escalate_to_allowed_executor(&c, &p, "x").unwrap();
        assert_eq!(ch.model.as_deref(), Some("claude-code/default"));
        assert!(escalate_to_allowed_executor(&c, &Profile { sensitive: true, ..p }, "x").is_none());
        db::set_setting(&c, "office_mode", "economy");
        assert!(escalate_to_allowed_executor(&c, &p, "x").is_none());
    }

    #[test]
    fn executor_refs_map_to_their_definitions() {
        assert_eq!(exec_def_by_ref("claude-code/default").unwrap().bin, "claude");
        assert_eq!(exec_def_by_ref("vibe/default").unwrap().bin, "vibe");
        assert!(exec_def_by_ref("opencode/x").is_none());
    }

    #[test]
    fn host_is_taken_from_the_provider_address() {
        assert_eq!(host_of("http://lemonade-share.gaur-aeolian.ts.net/v1"), "lemonade-share.gaur-aeolian.ts.net");
        assert_eq!(host_of("http://10.0.0.5:8000/v1"), "10.0.0.5");
    }
}
