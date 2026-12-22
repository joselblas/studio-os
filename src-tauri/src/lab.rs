//! AI Model TestSuite: model inventory, provider diagnostics, benchmark execution via the
//! OpenCode CLI, telemetry, scoring and persistence. Lives inside Studio OS (same SQLite DB,
//! same project table, same event bus). Every metric carries a source label:
//! measured | provider-reported | estimated | unavailable.

use crate::lab_scenarios::{self as scn, Check, TraceFacts};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PROJECT_NAME: &str = "AI Model TestSuite";
pub const DEFAULT_RAYITO_URL: &str = "http://192.168.1.150:11434";
pub const SESSION_REMOTE_CAP: usize = 60;
const HARNESS: &str = "opencode-run-standalone/json";

/// The nine remote free candidates by the display names the user saw, mapped to the
/// OpenCode model ids found by `opencode models`. The mapping is by name similarity (inferred).
pub const CANDIDATES: &[(&str, &str)] = &[
    ("DeepSeek V4.1 Flash 1214 Free", "opencode/deepseek-v4.1-flash-free"),
    ("Muse Ember 1.1 Free", "opencode/muse-ember-1.1-free"),
    ("SubQ Savant 1.4 Free", "opencode/subq-savant-1.4-free"),
    ("Flint 1.1 Free", "opencode/flint-v1.1-free"),
    ("Hy4 Flash Free", "opencode/hy4-flash-free"),
    ("Nemotron 3.5 Super VL Free", "opencode/nemotron-3.5-super-vl-free"),
    ("MiMo V2.6 Flash Free", "opencode/mimo-v2.6-flash-free"),
    ("Nemotron 3.5 Lightning Free", "opencode/nemotron-3.5-lightning-free"),
    ("Big Pickle", "opencode/big-pickle"),
];

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}
fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}

// ---------------------------------------------------------------------------------------
// Shared state (queue, cancellation)
// ---------------------------------------------------------------------------------------

#[derive(Default)]
pub struct RunCtl {
    pub cancel: AtomicBool,
    pub pid: AtomicU32,
}

#[derive(Default)]
pub struct LabState {
    pub queue: Mutex<VecDeque<String>>,
    pub worker_active: Mutex<bool>,
    pub ctl: Mutex<HashMap<String, Arc<RunCtl>>>,
    pub remote_runs_this_session: AtomicUsize,
}

pub type Db = Mutex<Connection>;
pub type Emit = dyn Fn(Value) + Send + Sync;

// ---------------------------------------------------------------------------------------
// Schema and project
// ---------------------------------------------------------------------------------------

pub fn migrate(conn: &Connection) {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS lab_models (
            id TEXT PRIMARY KEY,
            display_name TEXT NOT NULL,
            provider TEXT NOT NULL,
            model_id TEXT NOT NULL,
            locality TEXT NOT NULL,
            availability TEXT NOT NULL DEFAULT 'unknown',
            availability_detail TEXT NOT NULL DEFAULT '',
            context_window INTEGER,
            capabilities TEXT NOT NULL DEFAULT '{}',
            pricing TEXT NOT NULL DEFAULT '{}',
            privacy TEXT NOT NULL DEFAULT 'Unavailable: not verified',
            limitations TEXT NOT NULL DEFAULT '',
            free INTEGER NOT NULL DEFAULT 0,
            candidate INTEGER NOT NULL DEFAULT 0,
            blocked_reason TEXT,
            checked_at TEXT,
            last_success TEXT,
            diagnostics TEXT NOT NULL DEFAULT '{}'
        );
        CREATE TABLE IF NOT EXISTS lab_runs (
            id TEXT PRIMARY KEY,
            batch_id TEXT NOT NULL DEFAULT '',
            model_ref TEXT NOT NULL,
            scenario TEXT NOT NULL,
            rep INTEGER NOT NULL DEFAULT 1,
            status TEXT NOT NULL DEFAULT 'queued',
            queued_at TEXT NOT NULL,
            started_at TEXT,
            finished_at TEXT,
            wall_ms INTEGER,
            retries INTEGER NOT NULL DEFAULT 0,
            score REAL,
            score_detail TEXT NOT NULL DEFAULT '{}',
            checks TEXT NOT NULL DEFAULT '[]',
            metrics TEXT NOT NULL DEFAULT '{}',
            trace TEXT NOT NULL DEFAULT '[]',
            final_text TEXT NOT NULL DEFAULT '',
            artifacts TEXT NOT NULL DEFAULT '{}',
            config TEXT NOT NULL DEFAULT '{}',
            error TEXT
        );
        CREATE TABLE IF NOT EXISTS lab_reviews (
            id TEXT PRIMARY KEY,
            run_id TEXT NOT NULL,
            verdict TEXT NOT NULL,
            comment TEXT NOT NULL DEFAULT '',
            override_score REAL,
            created_at TEXT NOT NULL
        );",
    )
    .expect("lab migration failed");
    // Benchmark rounds: existing rows are Round 1 (historical baseline). Error ignored when the column exists.
    let _ = conn.execute("ALTER TABLE lab_runs ADD COLUMN round INTEGER NOT NULL DEFAULT 1", []);
}

pub fn current_round(conn: &Connection) -> i64 {
    setting(conn, "lab_round").and_then(|v| v.parse().ok()).filter(|r| *r >= 1).unwrap_or(1)
}

/// Creates the persistent Studio OS project record (idempotent).
pub fn ensure_project(conn: &Connection) -> Option<String> {
    if let Ok(id) = conn.query_row("SELECT id FROM projects WHERE name = ?1", params![PROJECT_NAME], |r| r.get::<_, String>(0)) {
        return Some(id);
    }
    let id = uid();
    let t = now();
    conn.execute(
        "INSERT INTO projects (id, name, department, status, client_id, description, priority, color, created_at, updated_at, is_sample)
         VALUES (?1, ?2, 'ai', 'active', NULL, ?3, 'high', '#22d3ee', ?4, ?4, 0)",
        params![id, PROJECT_NAME, "Systematically evaluate AI models and providers (local and remote) for suitability across Studio OS production tasks. Department: AI / Research & Development.", t],
    )
    .ok()?;
    Some(id)
}

fn setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0)).ok()
}

pub fn rayito_url(conn: &Connection) -> String {
    setting(conn, "lab_rayito_url").filter(|s| !s.trim().is_empty()).unwrap_or_else(|| DEFAULT_RAYITO_URL.to_string()).trim_end_matches('/').to_string()
}

// ---------------------------------------------------------------------------------------
// Ollama (Rayito) API
// ---------------------------------------------------------------------------------------

fn http(timeout_s: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(4)).timeout(Duration::from_secs(timeout_s)).build()
}

pub fn ollama_version(base: &str) -> Result<String, String> {
    let v: Value = http(5).get(&format!("{base}/api/version")).call().map_err(|e| format!("{e}"))?.into_json().map_err(|e| e.to_string())?;
    Ok(v["version"].as_str().unwrap_or("?").to_string())
}

pub fn ollama_tags(base: &str) -> Result<Vec<Value>, String> {
    let v: Value = http(8).get(&format!("{base}/api/tags")).call().map_err(|e| format!("{e}"))?.into_json().map_err(|e| e.to_string())?;
    Ok(v["models"].as_array().cloned().unwrap_or_default())
}

pub fn ollama_ps(base: &str) -> Vec<Value> {
    http(5)
        .get(&format!("{base}/api/ps"))
        .call()
        .ok()
        .and_then(|r| r.into_json::<Value>().ok())
        .and_then(|v| v["models"].as_array().cloned())
        .unwrap_or_default()
}

/// Streaming chat call: measures time to first chunk (TTFT, measured) and reads the provider timings.
pub fn ollama_infer(base: &str, model: &str) -> Result<Value, String> {
    let body = json!({"model": model, "stream": true, "messages": [{"role":"user","content":"Reply with exactly the word: OK"}], "options": {"num_predict": 24}});
    let t0 = Instant::now();
    let resp = http(240).post(&format!("{base}/api/chat")).send_json(body).map_err(|e| format!("{e}"))?;
    let mut rd = BufReader::new(resp.into_reader());
    let mut line = String::new();
    let mut ttft: Option<u128> = None;
    let mut text = String::new();
    let mut last = Value::Null;
    loop {
        line.clear();
        if rd.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            break;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if ttft.is_none() {
                ttft = Some(t0.elapsed().as_millis());
            }
            if let Some(c) = v["message"]["content"].as_str() {
                text.push_str(c);
            }
            if v["done"].as_bool() == Some(true) {
                last = v;
            }
        }
    }
    let ns = |k: &str| last[k].as_i64().map(|x| x / 1_000_000);
    Ok(json!({
        "latency_ms": t0.elapsed().as_millis() as i64,
        "ttft_ms": ttft.map(|x| x as i64),
        "text": text.chars().take(200).collect::<String>(),
        "load_ms": ns("load_duration"),
        "prompt_tokens": last["prompt_eval_count"],
        "output_tokens": last["eval_count"],
        "eval_ms": ns("eval_duration"),
        "tokens_per_s": match (last["eval_count"].as_f64(), last["eval_duration"].as_f64()) { (Some(c), Some(d)) if d > 0.0 => Some(c / (d / 1e9)), _ => None },
    }))
}

/// Structured tool-call probe through the same route OpenCode uses (/v1/chat/completions).
pub fn ollama_tool_probe(base: &str, model: &str) -> Result<Value, String> {
    let body = json!({
        "model": model, "stream": false, "max_tokens": 200,
        "messages": [{"role":"user","content":"What is the weather in Paris? Use the tool."}],
        "tools": [{"type":"function","function":{"name":"get_weather","description":"Get weather for a city","parameters":{"type":"object","properties":{"city":{"type":"string"}},"required":["city"]}}}]
    });
    let v: Value = http(240).post(&format!("{base}/v1/chat/completions")).send_json(body).map_err(|e| format!("{e}"))?.into_json().map_err(|e| e.to_string())?;
    let calls = v.pointer("/choices/0/message/tool_calls").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let structured = calls.iter().any(|c| {
        c.pointer("/function/name").and_then(|x| x.as_str()) == Some("get_weather")
            && c.pointer("/function/arguments").and_then(|x| x.as_str()).map_or(false, |a| a.to_lowercase().contains("paris"))
    });
    Ok(json!({"structured_tool_call": structured, "text_reply": v.pointer("/choices/0/message/content").and_then(|x| x.as_str()).unwrap_or("").chars().take(160).collect::<String>()}))
}

// ---------------------------------------------------------------------------------------
// Inventory / discovery
// ---------------------------------------------------------------------------------------

fn upsert_model(conn: &Connection, m: &Value) {
    let id = m["id"].as_str().unwrap_or("");
    let exists: bool = conn.query_row("SELECT COUNT(*) FROM lab_models WHERE id=?1", params![id], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0;
    if !exists {
        let _ = conn.execute(
            "INSERT INTO lab_models (id, display_name, provider, model_id, locality, free, candidate, limitations, privacy) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![id, m["display_name"].as_str().unwrap_or(id), m["provider"].as_str().unwrap_or(""), m["model_id"].as_str().unwrap_or(""), m["locality"].as_str().unwrap_or("remote"),
                m["free"].as_bool().unwrap_or(false) as i64, m["candidate"].as_bool().unwrap_or(false) as i64, m["limitations"].as_str().unwrap_or(""), m["privacy"].as_str().unwrap_or("Unavailable: not verified")],
        );
    }
}

pub fn is_free_remote(model_id: &str) -> bool {
    model_id.ends_with("-free") || model_id == "big-pickle"
}

/// Lists `provider/model` ids from the OpenCode CLI (the configured provider interface).
pub fn opencode_models() -> Result<Vec<String>, String> {
    let out = Command::new("opencode").arg("models").output().map_err(|e| format!("cannot run opencode: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(|l| l.trim().to_string()).filter(|l| l.contains('/')).collect())
}

pub fn discover(conn: &Db) -> Value {
    let (base, _) = {
        let c = conn.lock().unwrap();
        (rayito_url(&c), ())
    };
    let mut report = json!({"rayito": {}, "opencode": {}});
    // Rayito / Ollama
    match ollama_version(&base) {
        Ok(ver) => {
            let tags = ollama_tags(&base);
            let c = conn.lock().unwrap();
            match tags {
                Ok(tags) => {
                    let names: Vec<String> = tags.iter().filter_map(|t| t["name"].as_str().map(String::from)).collect();
                    for t in &tags {
                        let name = t["name"].as_str().unwrap_or("");
                        let id = format!("rayito/{name}");
                        upsert_model(&c, &json!({"id": id, "display_name": name, "provider": "rayito", "model_id": name, "locality": "local", "free": true,
                            "limitations": "Runs on Rayito (M2 Pro, 16 GB unified memory). Only one model resident at a time in practice.", "privacy": "Local: prompts stay on the home network (Rayito)."}));
                        let caps = json!({"ollama_capabilities": {"value": t["capabilities"], "source": "provider-reported (/api/tags)", "date": now()},
                            "parameter_size": t["details"]["parameter_size"], "quantization": t["details"]["quantization_level"], "family": t["details"]["family"], "disk_bytes": t["size"]});
                        let ctx = t["details"]["context_length"].as_i64();
                        let _ = c.execute("UPDATE lab_models SET availability='available', availability_detail=?2, context_window=?3, capabilities=json_patch(capabilities, ?4), checked_at=?5, pricing=?6 WHERE id=?1",
                            params![id, format!("installed on Rayito, Ollama {ver}"), ctx, caps.to_string(), now(), json!({"free": true, "source": "local inference, no per-token fee", "date": now()}).to_string()]);
                    }
                    let _ = c.execute("UPDATE lab_models SET availability='not_installed', availability_detail='no longer listed by Rayito' WHERE provider='rayito' AND id NOT IN (SELECT 'rayito/'||value FROM json_each(?1))", params![json!(names).to_string()]);
                    report["rayito"] = json!({"reachable": true, "version": ver, "models": names});
                }
                Err(e) => report["rayito"] = json!({"reachable": true, "version": ver, "error": format!("tags failed: {e}")}),
            }
        }
        Err(e) => {
            let c = conn.lock().unwrap();
            let _ = c.execute("UPDATE lab_models SET availability='provider_unreachable', availability_detail=?1, checked_at=?2 WHERE provider='rayito'", params![format!("Rayito unreachable at {base}: {e}"), now()]);
            report["rayito"] = json!({"reachable": false, "error": e});
        }
    }
    // OpenCode (remote free models)
    match opencode_models() {
        Ok(list) => {
            let c = conn.lock().unwrap();
            let mut found = vec![];
            for (disp, id) in CANDIDATES {
                let ok = list.contains(&id.to_string());
                let mid = id.split('/').nth(1).unwrap_or("");
                upsert_model(&c, &json!({"id": id, "display_name": disp, "provider": "opencode", "model_id": mid, "locality": "remote", "free": is_free_remote(mid), "candidate": true,
                    "limitations": "Free tier on OpenCode Zen. Prompts are sent to a remote provider: synthetic fixtures only. Display-name to id mapping inferred by name similarity.", "privacy": "Unavailable: provider privacy policy not verified. Treat prompts as visible to the provider."}));
                let _ = c.execute("UPDATE lab_models SET availability=?2, availability_detail=?3, checked_at=?4, pricing=?5 WHERE id=?1", params![id,
                    if ok { "listed" } else { "not_listed" },
                    if ok { "listed by `opencode models` (listing only; run a check to verify inference)" } else { "not returned by `opencode models`" },
                    now(), json!({"free": is_free_remote(mid), "source": "inferred from model id suffix '-free' / candidate list; confirmed only if provider reports cost 0 on a run", "date": now()}).to_string()]);
                if ok { found.push(id.to_string()); }
            }
            // Extra discovered models of the opencode provider (not in the requested list)
            for m in list.iter().filter(|m| m.starts_with("opencode/")) {
                if !CANDIDATES.iter().any(|(_, id)| id == m) {
                    let mid = m.split('/').nth(1).unwrap_or("");
                    upsert_model(&c, &json!({"id": m, "display_name": mid, "provider": "opencode", "model_id": mid, "locality": "remote", "free": is_free_remote(mid), "candidate": false,
                        "limitations": "Discovered, not in the requested candidate list.", "privacy": "Unavailable: not verified."}));
                    let _ = c.execute("UPDATE lab_models SET availability='listed', availability_detail='listed by `opencode models`', checked_at=?2 WHERE id=?1", params![m, now()]);
                }
            }
            report["opencode"] = json!({"available": true, "listed": list.len(), "candidates_found": found});
        }
        Err(e) => report["opencode"] = json!({"available": false, "error": e}),
    }
    report
}

// ---------------------------------------------------------------------------------------
// Provider diagnostics (separate states)
// ---------------------------------------------------------------------------------------

fn state(status: &str, detail: impl Into<String>) -> Value {
    json!({"status": status, "detail": detail.into()})
}

pub fn diagnose(conn: &Db, model_ref: &str) -> Value {
    let (provider, model_id, base) = {
        let c = conn.lock().unwrap();
        let r = c.query_row("SELECT provider, model_id FROM lab_models WHERE id=?1", params![model_ref], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
        match r {
            Ok((p, m)) => (p, m, rayito_url(&c)),
            Err(_) => return json!({"error": "unknown model; run discovery first"}),
        }
    };
    let mut d = json!({"model": model_ref, "checked_at": now(), "troubleshooting": []});
    let mut tips: Vec<String> = vec![];
    if provider == "rayito" {
        match ollama_version(&base) {
            Err(e) => {
                d["reachable"] = state("fail", format!("{base}: {e}"));
                tips.push("Check Rayito is awake and on the same network, and that Ollama listens on 0.0.0.0 (OLLAMA_HOST).".into());
                tips.push(format!("From Maxi run: curl {base}/api/version"));
            }
            Ok(ver) => {
                d["reachable"] = state("ok", format!("Ollama {ver} at {base}"));
                d["authentication"] = state("not_required", "Ollama exposes no authentication on the LAN");
                let tags = ollama_tags(&base).unwrap_or_default();
                let listed = tags.iter().any(|t| t["name"].as_str() == Some(&model_id));
                d["model_available"] = if listed { state("ok", "installed (listed by /api/tags)") } else { state("fail", "not installed on Rayito. Studio OS never downloads models automatically.") };
                if listed {
                    match ollama_infer(&base, &model_id) {
                        Ok(inf) => {
                            d["inference"] = json!({"status": "ok", "detail": format!("{} ms total, TTFT {} ms", inf["latency_ms"], inf["ttft_ms"]), "data": inf});
                            if let Ok(tp) = ollama_tool_probe(&base, &model_id) {
                                d["tool_calling"] = if tp["structured_tool_call"].as_bool() == Some(true) { json!({"status":"ok","detail":"returned a structured tool call via /v1/chat/completions (the route OpenCode uses)","data":tp}) } else { json!({"status":"fail","detail":"no structured tool call returned; the model answered in text. Agent tool use will not work through this route.","data":tp}) };
                            }
                            let ps = ollama_ps(&base);
                            if let Some(m) = ps.iter().find(|m| m["name"].as_str() == Some(&model_id)) {
                                d["resident"] = json!({"size_bytes": m["size"], "size_vram_bytes": m["size_vram"], "context_length": m["context_length"], "source": "provider-reported (/api/ps)"});
                            }
                        }
                        Err(e) => {
                            d["inference"] = state("fail", e.clone());
                            if e.contains("timed out") || e.contains("timeout") { tips.push("Model may still be loading into memory (16 GB unified). Retry in a minute.".into()); }
                        }
                    }
                }
            }
        }
    } else {
        match opencode_models() {
            Err(e) => {
                d["reachable"] = state("fail", e);
                tips.push("Is the OpenCode CLI installed and on PATH? Run `opencode models` in a terminal.".into());
            }
            Ok(list) => {
                d["reachable"] = state("ok", "OpenCode CLI responds");
                d["authentication"] = state("not_required", "free models: no credential is read or sent by Studio OS");
                let listed = list.contains(&model_ref.to_string());
                d["model_available"] = if listed { state("ok", "listed by `opencode models`") } else { state("fail", "not listed by the provider interface") };
                if listed && is_free_remote(&model_id) {
                    let probe = run_probe(model_ref, &base);
                    d["inference"] = probe["inference"].clone();
                    d["tool_calling"] = probe["tool_calling"].clone();
                    d["probe_metrics"] = probe["metrics"].clone();
                    if probe["inference"]["status"] == "fail" {
                        let e = probe["inference"]["detail"].as_str().unwrap_or("").to_lowercase();
                        if e.contains("429") || e.contains("rate") || e.contains("quota") || e.contains("limit") { tips.push("Free-tier rate limit or quota reached. Wait and retry; Studio OS will not switch to a paid model.".into()); }
                        else if e.contains("unavailable") || e.contains("no-route") { tips.push("Provider reports the model unavailable right now.".into()); }
                        else { tips.push("See the error detail; the provider may be busy.".into()); }
                    }
                } else if listed {
                    d["inference"] = state("blocked", "not recognised as a free model; paid usage is never enabled automatically");
                }
            }
        }
    }
    // Agent execution status comes from benchmark evidence only
    {
        let c = conn.lock().unwrap();
        let agent = c.query_row("SELECT status, score FROM lab_runs WHERE model_ref=?1 AND scenario='D' AND status IN ('completed','failed','timeout') ORDER BY started_at DESC LIMIT 1", params![model_ref], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<f64>>(1)?))).ok();
        d["agent_execution"] = match agent {
            Some((_, Some(s))) if s >= 70.0 => state("ok", format!("latest Test D score {s:.0}")),
            Some((_, s)) => state("fail", format!("latest Test D score {}", s.map_or("n/a".into(), |s| format!("{s:.0}")))),
            None => state("untested", "no Test D run yet"),
        };
        let ok = d["inference"]["status"] == "ok";
        let _ = c.execute("UPDATE lab_models SET diagnostics=?2, checked_at=?3, availability=?4, availability_detail=?5, last_success=CASE WHEN ?6 THEN ?3 ELSE last_success END WHERE id=?1",
            params![model_ref, d.to_string(), now(),
                if ok { "available" } else if d["reachable"]["status"] == "fail" { "provider_unreachable" } else if d["model_available"]["status"] == "fail" { "not_available" } else { "check_failed" },
                if ok { "inference verified".to_string() } else { d["inference"]["detail"].as_str().or(d["model_available"]["detail"].as_str()).or(d["reachable"]["detail"].as_str()).unwrap_or("").to_string() }, ok]);
        if let Some(tc) = d.get("tool_calling") {
            let cap = json!({"structured_tool_calling": {"value": tc["status"] == "ok", "source": "measured (diagnostic probe)", "date": now()}});
            let _ = c.execute("UPDATE lab_models SET capabilities=json_patch(capabilities, ?2) WHERE id=?1", params![model_ref, cap.to_string()]);
        }
    }
    d["troubleshooting"] = json!(tips);
    d
}

/// Minimal inference + real tool execution probe through OpenCode.
fn run_probe(model_ref: &str, rayito_base: &str) -> Value {
    let dir = std::env::temp_dir().join(format!("lab_probe_{}", uid()));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("probe.txt"), "probe-7431\n");
    let ctl = Arc::new(RunCtl::default());
    let t = exec_opencode(model_ref, rayito_base, "Run the shell command `cat probe.txt` and then reply with the file content only.", &dir, 150, ctl, &|_, _| {});
    let _ = std::fs::remove_dir_all(&dir);
    let inf = match &t.error {
        Some(e) => json!({"status": "fail", "detail": e}),
        None if t.final_text.trim().is_empty() && t.calls.is_empty() => json!({"status": "fail", "detail": "empty response"}),
        None => json!({"status": "ok", "detail": format!("{} ms, replied {} chars", t.wall_ms, t.final_text.len())}),
    };
    let executed = t.calls.iter().any(|c| c.status == "completed" && c.output.contains("probe-7431"));
    let tool = if executed { json!({"status": "ok", "detail": "structured tool call executed and its real output was returned"}) } else if t.error.is_some() { json!({"status": "untested", "detail": "inference failed"}) } else { json!({"status": "fail", "detail": "no executed tool call observed", "text_tool_calls": t.text_tool_calls}) };
    json!({"inference": inf, "tool_calling": tool, "metrics": {"wall_ms": t.wall_ms, "tokens_in": t.tokens_in, "tokens_out": t.tokens_out}})
}

// ---------------------------------------------------------------------------------------
// OpenCode execution + trace parsing
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Call {
    pub tool: String,
    pub input: Value,
    pub output: String,
    pub status: String,
    pub duration_ms: Option<i64>,
    pub placeholder: bool,
}

#[derive(Default, Debug)]
pub struct Trace {
    pub calls: Vec<Call>,
    pub final_text: String,
    pub model_calls: i64,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub cost: Option<f64>,
    pub wall_ms: i64,
    pub first_event_ms: Option<i64>,
    pub error: Option<String>,
    pub timed_out: bool,
    pub cancelled: bool,
    pub text_tool_calls: i64,
    pub raw_events: i64,
    pub max_call_in: i64,
    pub events: Vec<Value>,
}

pub fn looks_like_placeholder(v: &Value) -> bool {
    fn s_bad(s: &str) -> bool {
        let l = s.to_lowercase();
        l.contains("path/to") || l.contains("<your") || l.contains("your_") || l.contains("example.com") || l.trim() == "..." || (l.starts_with('<') && l.ends_with('>')) || l.contains("placeholder")
    }
    match v {
        Value::String(s) => s_bad(s),
        Value::Array(a) => a.iter().any(looks_like_placeholder),
        Value::Object(o) => o.values().any(looks_like_placeholder),
        _ => false,
    }
}

/// A model that prints `{"name": ..., "arguments": {...}}` as plain text did not call a tool.
pub fn count_text_tool_calls(text: &str) -> i64 {
    let mut n = 0;
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        if let Some(v) = scn::extract_json_object(&rest[i..]) {
            if v.get("name").is_some() && (v.get("arguments").is_some() || v.get("parameters").is_some()) {
                n += 1;
            }
            let consumed = serde_json::to_string(&v).map(|s| s.len()).unwrap_or(1).max(1);
            rest = &rest[(i + consumed.min(rest.len() - i)).max(i + 1)..];
        } else {
            rest = &rest[i + 1..];
        }
    }
    n
}

/// Folds one OpenCode JSON event into the trace. Returns a short live-status string.
pub fn apply_event(t: &mut Trace, ev: &Value, started: Instant) -> Option<String> {
    t.raw_events += 1;
    if t.first_event_ms.is_none() && matches!(ev["type"].as_str(), Some("text") | Some("tool_use")) {
        t.first_event_ms = Some(started.elapsed().as_millis() as i64);
    }
    match ev["type"].as_str() {
        Some("tool_use") => {
            let p = &ev["part"];
            let st = &p["state"];
            let input = st["input"].clone();
            let dur = match (st["time"]["start"].as_i64(), st["time"]["end"].as_i64()) {
                (Some(a), Some(b)) => Some(b - a),
                _ => None,
            };
            let out = st["output"].as_str().map(String::from).or_else(|| st["error"].as_str().map(String::from)).unwrap_or_default();
            let c = Call { tool: p["tool"].as_str().unwrap_or("?").into(), placeholder: looks_like_placeholder(&input), input, output: out.chars().take(4000).collect(), status: st["status"].as_str().unwrap_or("unknown").into(), duration_ms: dur };
            let s = format!("tool {} {}", c.tool, c.status);
            t.calls.push(c);
            Some(s)
        }
        Some("text") => {
            let txt = ev["part"]["text"].as_str().unwrap_or("");
            if !txt.is_empty() {
                t.final_text = txt.to_string();
            }
            Some("model replying".into())
        }
        Some("step_finish") => {
            t.model_calls += 1;
            let tok = &ev["part"]["tokens"];
            let call_in = tok["input"].as_i64().unwrap_or(0) + tok["cache"]["read"].as_i64().unwrap_or(0);
            t.max_call_in = t.max_call_in.max(call_in);
            if let Some(i) = tok["input"].as_i64() {
                t.tokens_in = Some(t.tokens_in.unwrap_or(0) + i + tok["cache"]["read"].as_i64().unwrap_or(0));
            }
            if let Some(o) = tok["output"].as_i64() {
                t.tokens_out = Some(t.tokens_out.unwrap_or(0) + o);
            }
            if let Some(c) = ev["part"]["cost"].as_f64() {
                t.cost = Some(t.cost.unwrap_or(0.0) + c);
            }
            Some(format!("model call {} finished", t.model_calls))
        }
        Some("step_start") => Some("model thinking".into()),
        Some("error") => {
            let msg = ev["error"]["message"].as_str().or_else(|| ev["error"]["data"]["message"].as_str()).unwrap_or("provider error").to_string();
            t.error = Some(format!("{}: {}", ev["error"]["type"].as_str().unwrap_or("error"), msg));
            Some("error".into())
        }
        _ => None,
    }
}

/// Provider config handed to OpenCode for Rayito. Context limit declared so the trace records it.
fn opencode_config(model_ref: &str, rayito_base: &str) -> String {
    opencode_config_with(model_ref, rayito_base, None)
}

/// `perm` replaces the permission block (the chat uses it to deny edit, bash and web access).
fn opencode_config_with(model_ref: &str, rayito_base: &str, perm: Option<Value>) -> String {
    let mut cfg = json!({"permission": {"external_directory": "deny"}, "autoupdate": false});
    if let Some(p) = perm {
        cfg["permission"] = p;
    }
    if let Some(m) = model_ref.strip_prefix("rayito/") {
        cfg["provider"] = json!({"rayito": {"npm": "@ai-sdk/openai-compatible", "name": "Rayito (Ollama)", "options": {"baseURL": format!("{rayito_base}/v1")},
            "models": {m: {"name": m, "tool_call": true, "limit": {"context": 32768, "output": 4096}}}}});
    }
    cfg.to_string()
}

pub fn exec_opencode(model_ref: &str, rayito_base: &str, prompt: &str, dir: &Path, timeout_s: u64, ctl: Arc<RunCtl>, on_event: &dyn Fn(&Trace, &str)) -> Trace {
    exec_opencode_with(model_ref, rayito_base, prompt, dir, timeout_s, ctl, on_event, None)
}

#[allow(clippy::too_many_arguments)]
pub fn exec_opencode_with(model_ref: &str, rayito_base: &str, prompt: &str, dir: &Path, timeout_s: u64, ctl: Arc<RunCtl>, on_event: &dyn Fn(&Trace, &str), perm: Option<Value>) -> Trace {
    let mut t = Trace::default();
    let started = Instant::now();
    let child = Command::new("opencode")
        .args(["run", "--standalone", "-m", model_ref, "--format", "json", "--auto", "--archived", "--title", "studio-os-lab"])
        .arg(prompt)
        .current_dir(dir)
        .env("OPENCODE_CONFIG_CONTENT", opencode_config_with(model_ref, rayito_base, perm))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            t.error = Some(format!("cannot start opencode: {e}"));
            return t;
        }
    };
    ctl.pid.store(child.id(), Ordering::SeqCst);
    let stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let stderr_buf = Arc::new(Mutex::new(String::new()));
    let sb = stderr_buf.clone();
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        *sb.lock().unwrap() = s;
    });
    // watchdog: timeout or cancel
    let done = Arc::new(AtomicBool::new(false));
    let (d2, c2, pid) = (done.clone(), ctl.clone(), child.id());
    let tflag = Arc::new(AtomicBool::new(false));
    let tf2 = tflag.clone();
    let wd = std::thread::spawn(move || {
        let s = Instant::now();
        while !d2.load(Ordering::SeqCst) {
            if c2.cancel.load(Ordering::SeqCst) || s.elapsed().as_secs() >= timeout_s {
                if !c2.cancel.load(Ordering::SeqCst) {
                    tf2.store(true, Ordering::SeqCst);
                }
                let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    });
    for line in BufReader::new(stdout).lines().flatten() {
        if let Ok(ev) = serde_json::from_str::<Value>(&line) {
            let status = apply_event(&mut t, &ev, started);
            t.events.push(json!({"t_ms": started.elapsed().as_millis() as i64, "type": ev["type"]}));
            if let Some(s) = status {
                on_event(&t, &s);
            }
        }
    }
    let exit = child.wait().ok();
    done.store(true, Ordering::SeqCst);
    let _ = wd.join();
    let _ = err_thread.join();
    t.wall_ms = started.elapsed().as_millis() as i64;
    t.timed_out = tflag.load(Ordering::SeqCst);
    t.cancelled = ctl.cancel.load(Ordering::SeqCst);
    t.text_tool_calls = count_text_tool_calls(&t.final_text);
    if t.timed_out {
        t.error = Some(format!("timeout after {timeout_s}s"));
    } else if t.cancelled {
        t.error = Some("cancelled by user".into());
    } else if t.error.is_none() && t.raw_events == 0 {
        let se = stderr_buf.lock().unwrap().trim().chars().take(400).collect::<String>();
        t.error = Some(format!("no events from opencode (exit {:?}). {se}", exit.and_then(|e| e.code())));
    }
    t
}

// ---------------------------------------------------------------------------------------
// Scoring
// ---------------------------------------------------------------------------------------

pub const WEIGHTS: &[(&str, f64)] = &[("correctness", 30.0), ("tool_usage", 20.0), ("acceptance", 20.0), ("reliability", 15.0), ("efficiency", 10.0), ("adherence", 5.0)];

fn frac(checks: &[Check], cat: &str) -> Option<(f64, String)> {
    let c: Vec<&Check> = checks.iter().filter(|c| c.category == cat).collect();
    if c.is_empty() {
        return None;
    }
    let p = c.iter().filter(|c| c.pass).count();
    Some((p as f64 / c.len() as f64, format!("{p}/{} checks passed: {}", c.len(), c.iter().map(|c| format!("{}={}", c.id, if c.pass { "pass" } else { "FAIL" })).collect::<Vec<_>>().join(", "))))
}

pub fn score(requires_tools: bool, timeout_s: u64, checks: &[Check], t: &Trace, retries: i64) -> Value {
    let mut items = serde_json::Map::new();
    let mut put = |k: &str, v: Option<(f64, String)>| {
        let w = WEIGHTS.iter().find(|(n, _)| *n == k).unwrap().1;
        items.insert(k.into(), match v {
            Some((s, e)) => json!({"score": s, "weight": w, "applicable": true, "evidence": e}),
            None => json!({"score": null, "weight": w, "applicable": false, "evidence": "not applicable or not measurable for this scenario"}),
        });
    };
    let correctness = frac(checks, "correctness");
    let corr_val = correctness.as_ref().map(|c| c.0).unwrap_or(0.0);
    put("correctness", correctness);
    // tool usage
    let completed = t.calls.iter().filter(|c| c.status == "completed").count() as f64;
    let bad = t.calls.iter().filter(|c| c.placeholder).count() as f64 + t.text_tool_calls as f64;
    let tool = if requires_tools {
        Some(if completed == 0.0 { (0.0, format!("0 executed tool calls; {} tool call(s) emitted only as text or with placeholder arguments", bad as i64)) } else { (completed / (completed + bad), format!("{} executed, {} invalid (text-only or placeholder)", completed as i64, bad as i64)) })
    } else {
        None
    };
    put("tool_usage", tool);
    put("acceptance", frac(checks, "acceptance"));
    // reliability
    let failed_tools = t.calls.iter().filter(|c| c.status != "completed").count() as f64;
    let rel = if t.error.is_some() { 0.0 } else { (1.0 - 0.1 * retries as f64 - 0.1 * failed_tools.min(3.0)).max(0.0) };
    put("reliability", Some((rel, format!("error: {}; retries: {retries}; failed tool executions: {}", t.error.clone().unwrap_or_else(|| "none".into()), failed_tools as i64))));
    // efficiency: credited only if something correct was produced
    let eff = if corr_val > 0.0 { Some(((1.0 - t.wall_ms as f64 / (timeout_s as f64 * 1000.0)).clamp(0.0, 1.0), format!("{} ms of {} s budget (speed credit only because correct output exists)", t.wall_ms, timeout_s))) } else { Some((0.0, "no correct output, so speed earns nothing".into())) };
    put("efficiency", eff);
    put("adherence", frac(checks, "adherence"));
    let (mut num, mut den) = (0.0, 0.0);
    for (_, v) in items.iter() {
        if v["applicable"] == true {
            num += v["score"].as_f64().unwrap() * v["weight"].as_f64().unwrap();
            den += v["weight"].as_f64().unwrap();
        }
    }
    json!({"final": if den > 0.0 { num / den * 100.0 } else { 0.0 }, "criteria": items, "note": "weights renormalised over applicable criteria; no length or verbosity credit"})
}

// ---------------------------------------------------------------------------------------
// Run lifecycle
// ---------------------------------------------------------------------------------------

pub fn enqueue(conn: &Db, state: &LabState, models: &[String], scenarios: &[String], reps: i64) -> Result<Vec<String>, String> {
    let c = conn.lock().unwrap();
    let batch = uid();
    let round = current_round(&c);
    let mut ids = vec![];
    let remote_new = models.iter().filter(|m| !m.starts_with("rayito/")).count() * scenarios.len() * reps as usize;
    if state.remote_runs_this_session.load(Ordering::SeqCst) + remote_new > SESSION_REMOTE_CAP {
        return Err(format!("session limit: at most {SESSION_REMOTE_CAP} remote runs per app session (already used {})", state.remote_runs_this_session.load(Ordering::SeqCst)));
    }
    for m in models {
        let (free, locality, blocked): (i64, String, Option<String>) = c
            .query_row("SELECT free, locality, blocked_reason FROM lab_models WHERE id=?1", params![m], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(|_| format!("unknown model {m}; run discovery"))?;
        if locality == "remote" && free == 0 {
            return Err(format!("{m} is not recognised as free; paid models are never run without explicit permission"));
        }
        if let Some(b) = blocked {
            return Err(format!("{m} is blocked: {b}"));
        }
        for s in scenarios {
            if scn::get(s).is_none() {
                return Err(format!("unknown scenario {s}"));
            }
            for rep in 1..=reps {
                let id = uid();
                c.execute("INSERT INTO lab_runs (id, batch_id, model_ref, scenario, rep, status, queued_at, round) VALUES (?1,?2,?3,?4,?5,'queued',?6,?7)", params![id, batch, m, s, rep, now(), round]).map_err(|e| e.to_string())?;
                ids.push(id);
            }
        }
    }
    drop(c);
    let mut q = state.queue.lock().unwrap();
    for id in &ids {
        q.push_back(id.clone());
    }
    Ok(ids)
}

/// Drains the queue sequentially on the calling thread (one provider call at a time, by design).
pub fn drain_queue(conn: &Db, state: &LabState, app_dir: &Path, emit: &Emit) {
    {
        let mut w = state.worker_active.lock().unwrap();
        if *w {
            return;
        }
        *w = true;
    }
    loop {
        let next = state.queue.lock().unwrap().pop_front();
        let Some(id) = next else { break };
        let ctl = Arc::new(RunCtl::default());
        state.ctl.lock().unwrap().insert(id.clone(), ctl.clone());
        let cancelled_before: bool = conn.lock().unwrap().query_row("SELECT status FROM lab_runs WHERE id=?1", params![id], |r| r.get::<_, String>(0)).map(|s| s == "cancelled").unwrap_or(true);
        if !cancelled_before {
            execute_run(conn, state, &id, app_dir, ctl, emit);
        }
        state.ctl.lock().unwrap().remove(&id);
    }
    *state.worker_active.lock().unwrap() = false;
}

pub fn cancel(conn: &Db, state: &LabState, run_id: &str) {
    if let Some(ctl) = state.ctl.lock().unwrap().get(run_id) {
        ctl.cancel.store(true, Ordering::SeqCst);
        let pid = ctl.pid.load(Ordering::SeqCst);
        if pid != 0 {
            let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
        }
    }
    state.queue.lock().unwrap().retain(|i| i != run_id);
    let c = conn.lock().unwrap();
    let _ = c.execute("UPDATE lab_runs SET status='cancelled', finished_at=?2 WHERE id=?1 AND status='queued'", params![run_id, now()]);
}

fn is_retryable(err: &str) -> bool {
    let l = err.to_lowercase();
    l.contains("429") || l.contains("rate limit") || l.contains("rate-limit") || l.contains("busy") || l.contains("overloaded") || l.contains("temporarily")
}

fn set_status(conn: &Db, id: &str, status: &str, error: Option<&str>) {
    let c = conn.lock().unwrap();
    let _ = c.execute("UPDATE lab_runs SET status=?2, error=?3, finished_at=?4 WHERE id=?1", params![id, status, error, now()]);
}

pub fn execute_run(conn: &Db, state: &LabState, run_id: &str, app_dir: &Path, ctl: Arc<RunCtl>, emit: &Emit) {
    let (model_ref, scen_id, base) = {
        let c = conn.lock().unwrap();
        let r = c.query_row("SELECT model_ref, scenario FROM lab_runs WHERE id=?1", params![run_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
        let Ok((m, s)) = r else { return };
        (m, s, rayito_url(&c))
    };
    let upd = |v: Value| {
        let mut v = v;
        v["run_id"] = json!(run_id);
        v["model"] = json!(model_ref);
        v["scenario"] = json!(scen_id);
        emit(v);
    };
    let s = scn::get(&scen_id).unwrap();
    let is_local = model_ref.starts_with("rayito/");
    // Pre-flight: never invoke an unavailable provider; record the honest reason.
    if is_local {
        if let Err(e) = ollama_version(&base) {
            set_status(conn, run_id, "provider_unavailable", Some(&format!("Rayito unreachable at {base}: {e}")));
            upd(json!({"status": "provider_unavailable"}));
            return;
        }
        let model_id = model_ref.trim_start_matches("rayito/");
        if !ollama_tags(&base).map(|t| t.iter().any(|m| m["name"].as_str() == Some(model_id))).unwrap_or(false) {
            set_status(conn, run_id, "model_unavailable", Some("model not installed on Rayito (Studio OS does not download models)"));
            upd(json!({"status": "model_unavailable"}));
            return;
        }
    } else {
        if state.remote_runs_this_session.fetch_add(1, Ordering::SeqCst) >= SESSION_REMOTE_CAP {
            set_status(conn, run_id, "limit_reached", Some("session limit of remote runs reached"));
            return;
        }
    }
    {
        let c = conn.lock().unwrap();
        let _ = c.execute("UPDATE lab_runs SET status='running', started_at=?2 WHERE id=?1", params![run_id, now()]);
    }
    upd(json!({"status": "running", "progress": "preparing fixture"}));

    let mut retries = 0;
    let (trace, dir, files_orig) = loop {
        let dir = app_dir.join("lab-fixtures").join(format!("{run_id}-{retries}"));
        let _ = std::fs::remove_dir_all(&dir);
        let files = (s.fixture)();
        std::fs::create_dir_all(&dir).ok();
        scn::write_fixture(&dir, &files).ok();
        let t0 = Instant::now();
        let tr = exec_opencode(&model_ref, &base, s.prompt, &dir, s.timeout_s, ctl.clone(), &|t, st| {
            upd(json!({"status": "running", "progress": st, "elapsed_ms": t0.elapsed().as_millis() as i64, "tool_calls": t.calls.len(), "tokens_in": t.tokens_in, "tokens_out": t.tokens_out, "model_calls": t.model_calls, "error": t.error}));
        });
        if let Some(e) = &tr.error {
            if is_retryable(e) && retries < 1 && !tr.cancelled {
                retries += 1;
                upd(json!({"status": "running", "progress": format!("provider busy, retrying in 20 s ({e})")}));
                std::thread::sleep(Duration::from_secs(20));
                let _ = std::fs::remove_dir_all(&dir);
                continue;
            }
        }
        break (tr, dir, files);
    };

    // Independent verification
    let facts = TraceFacts { final_text: trace.final_text.clone(), calls: trace.calls.iter().map(|c| (c.tool.clone(), c.input.clone(), c.output.clone(), c.status.clone())).collect() };
    let checks = (s.verify)(&dir, &facts);
    let sc = score(s.requires_tools, s.timeout_s, &checks, &trace, retries);
    let changed = scn::changed_files(&dir, &files_orig);
    let artifacts: serde_json::Map<String, Value> = changed.into_iter().take(12).map(|(k, v)| (k, json!(v.chars().take(6000).collect::<String>()))).collect();
    let _ = std::fs::remove_dir_all(&dir);

    // Metrics, each with its measurement source
    let secs = trace.wall_ms as f64 / 1000.0;
    let mut metrics = json!({
        "wall_ms": {"value": trace.wall_ms, "source": "measured"},
        "first_event_ms": {"value": trace.first_event_ms, "source": if trace.first_event_ms.is_some() {"measured (time to first text/tool event, not first token)"} else {"unavailable"}},
        "ttft_ms": {"value": null, "source": "unavailable (OpenCode does not expose time to first token)"},
        "tokens_in": {"value": trace.tokens_in, "source": if trace.tokens_in.is_some() {"provider-reported (via OpenCode step events; includes cached reads)"} else {"unavailable"}},
        "tokens_out": {"value": trace.tokens_out, "source": if trace.tokens_out.is_some() {"provider-reported (via OpenCode step events)"} else {"unavailable"}},
        "tokens_per_s": {"value": match trace.tokens_out { Some(o) if secs > 0.0 => json!(o as f64 / secs), _ => Value::Null }, "source": "estimated (output tokens / total wall time, includes tool time and queueing inside the provider)"},
        "model_calls": {"value": trace.model_calls, "source": "measured"},
        "max_call_input_tokens": {"value": trace.max_call_in, "source": "provider-reported (largest single model call input)"},
        "tool_calls": {"value": trace.calls.len(), "source": "measured"},
        "tool_ms": {"value": trace.calls.iter().filter_map(|c| c.duration_ms).sum::<i64>(), "source": "measured (OpenCode tool timestamps)"},
        "cost": {"value": trace.cost, "source": if is_local {"unavailable (local inference; electricity not measured)"} else if trace.cost.is_some() {"provider-reported"} else {"unavailable"}},
        "invalid_tool_calls": {"value": trace.calls.iter().filter(|c| c.placeholder).count() as i64 + trace.text_tool_calls, "source": "measured (placeholder arguments + tool calls emitted only as text)"},
        "failed_tool_executions": {"value": trace.calls.iter().filter(|c| c.status != "completed").count(), "source": "measured"},
        "retries": {"value": retries, "source": "measured"},
        "text_tool_calls": {"value": trace.text_tool_calls, "source": "measured"},
        "human_interventions": {"value": 0, "source": "measured (benchmark runs unattended)"},
    });
    if is_local {
        let ps = ollama_ps(&base);
        let mid = model_ref.trim_start_matches("rayito/");
        if let Some(m) = ps.iter().find(|m| m["name"].as_str() == Some(mid)) {
            metrics["memory_bytes"] = json!({"value": m["size"], "source": "provider-reported (Ollama /api/ps, right after the run)"});
            metrics["vram_bytes"] = json!({"value": m["size_vram"], "source": "provider-reported (Ollama /api/ps)"});
            metrics["context_length"] = json!({"value": m["context_length"], "source": "provider-reported (Ollama /api/ps): context actually allocated"});
            if let Some(cl) = m["context_length"].as_i64() {
                if trace.max_call_in * 10 >= cl * 9 {
                    metrics["context_warning"] = json!({"value": format!("largest call used {} of {} context tokens: Ollama may have silently truncated the prompt, so this run may understate the model", trace.max_call_in, cl), "source": "measured"});
                }
            }
        } else {
            metrics["memory_bytes"] = json!({"value": null, "source": "unavailable (model not resident after run)"});
        }
        metrics["cpu_gpu_util"] = json!({"value": null, "source": "unavailable (Rayito CPU/GPU utilisation is not exposed remotely)"});
    }
    if !is_local {
        metrics["quota"] = json!({"value": null, "source": "unavailable (free tier does not report remaining quota)"});
    }

    let status = if trace.cancelled { "cancelled" } else if trace.timed_out { "timeout" } else if trace.error.is_some() { "failed" } else { "completed" };
    let trace_json: Vec<Value> = trace.calls.iter().map(|c| json!({"tool": c.tool, "input": c.input, "output": c.output, "status": c.status, "duration_ms": c.duration_ms, "placeholder_args": c.placeholder})).collect();
    let config = json!({"harness": HARNESS, "model": model_ref, "provider": if is_local {"rayito (Ollama via OpenAI-compatible route)"} else {"opencode zen (free)"},
        "fixture_hash": scn::fixture_hash(&s), "timeout_s": s.timeout_s, "requires_tools": s.requires_tools, "declared_context_limit": if is_local {json!(32768)} else {Value::Null},
        "context_note": if is_local {"declared to OpenCode as 32768; the context Ollama actually allocated is in metrics.context_length"} else {"remote context limit set by provider, not controllable"}, "rayito_url": if is_local {json!(base)} else {Value::Null}});
    {
        let c = conn.lock().unwrap();
        let _ = c.execute("UPDATE lab_runs SET status=?2, finished_at=?3, wall_ms=?4, retries=?5, score=?6, score_detail=?7, checks=?8, metrics=?9, trace=?10, final_text=?11, artifacts=?12, config=?13, error=?14 WHERE id=?1",
            params![run_id, status, now(), trace.wall_ms, retries, sc["final"].as_f64(), sc.to_string(), json!(checks).to_string(), metrics.to_string(), json!(trace_json).to_string(), trace.final_text, Value::Object(artifacts).to_string(), config.to_string(), trace.error]);
        if status == "completed" {
            let _ = c.execute("UPDATE lab_models SET last_success=?2 WHERE id=?1", params![model_ref, now()]);
        }
        if !is_local && trace.cost.unwrap_or(0.0) > 0.0 {
            let _ = c.execute("UPDATE lab_models SET blocked_reason='provider reported a non-zero cost on a run; blocked until reviewed (never run paid models automatically)' WHERE id=?1", params![model_ref]);
        }
    }
    upd(json!({"status": status, "score": sc["final"], "error": trace.error}));
}

// ---------------------------------------------------------------------------------------
// Queries for the UI
// ---------------------------------------------------------------------------------------

fn j(s: String) -> Value {
    serde_json::from_str(&s).unwrap_or(Value::Null)
}

pub fn list_models(c: &Connection) -> Vec<Value> {
    let mut st = c.prepare("SELECT id, display_name, provider, model_id, locality, availability, availability_detail, context_window, capabilities, pricing, privacy, limitations, free, candidate, blocked_reason, checked_at, last_success, diagnostics FROM lab_models ORDER BY locality DESC, candidate DESC, display_name").unwrap();
    st.query_map([], |r| {
        Ok(json!({"id": r.get::<_, String>(0)?, "display_name": r.get::<_, String>(1)?, "provider": r.get::<_, String>(2)?, "model_id": r.get::<_, String>(3)?, "locality": r.get::<_, String>(4)?,
            "availability": r.get::<_, String>(5)?, "availability_detail": r.get::<_, String>(6)?, "context_window": r.get::<_, Option<i64>>(7)?, "capabilities": j(r.get(8)?), "pricing": j(r.get(9)?),
            "privacy": r.get::<_, String>(10)?, "limitations": r.get::<_, String>(11)?, "free": r.get::<_, i64>(12)? == 1, "candidate": r.get::<_, i64>(13)? == 1, "blocked_reason": r.get::<_, Option<String>>(14)?,
            "checked_at": r.get::<_, Option<String>>(15)?, "last_success": r.get::<_, Option<String>>(16)?, "diagnostics": j(r.get(17)?)}))
    }).unwrap().flatten().collect()
}

fn review_for(c: &Connection, run_id: &str) -> Value {
    c.query_row("SELECT verdict, comment, override_score, created_at FROM lab_reviews WHERE run_id=?1 ORDER BY created_at DESC LIMIT 1", params![run_id], |r| Ok(json!({"verdict": r.get::<_, String>(0)?, "comment": r.get::<_, String>(1)?, "override_score": r.get::<_, Option<f64>>(2)?, "created_at": r.get::<_, String>(3)?}))).unwrap_or(Value::Null)
}

pub fn list_runs(c: &Connection, full: Option<&str>) -> Vec<Value> {
    let mut st = c.prepare("SELECT id, batch_id, model_ref, scenario, rep, status, queued_at, started_at, finished_at, wall_ms, retries, score, score_detail, checks, metrics, trace, final_text, artifacts, config, error, round FROM lab_runs ORDER BY queued_at DESC, rowid DESC LIMIT 400").unwrap();
    let rows: Vec<Value> = st.query_map([], |r| {
        let id: String = r.get(0)?;
        let is_full = full == Some(id.as_str());
        Ok(json!({"id": id, "batch_id": r.get::<_, String>(1)?, "model_ref": r.get::<_, String>(2)?, "scenario": r.get::<_, String>(3)?, "rep": r.get::<_, i64>(4)?, "status": r.get::<_, String>(5)?, "queued_at": r.get::<_, String>(6)?,
            "started_at": r.get::<_, Option<String>>(7)?, "finished_at": r.get::<_, Option<String>>(8)?, "wall_ms": r.get::<_, Option<i64>>(9)?, "retries": r.get::<_, i64>(10)?, "score": r.get::<_, Option<f64>>(11)?,
            "score_detail": j(r.get(12)?), "checks": j(r.get(13)?), "metrics": j(r.get(14)?),
            "trace": if is_full { j(r.get(15)?) } else { Value::Null }, "final_text": if is_full { Value::String(r.get(16)?) } else { Value::Null },
            "artifacts": if is_full { j(r.get(17)?) } else { Value::Null }, "config": j(r.get(18)?), "error": r.get::<_, Option<String>>(19)?, "round": r.get::<_, i64>(20)?}))
    }).unwrap().flatten().collect();
    rows.into_iter().map(|mut v| { v["review"] = review_for(c, v["id"].as_str().unwrap()); v }).collect()
}

pub fn review(c: &Connection, run_id: &str, verdict: &str, comment: &str, override_score: Option<f64>) -> Result<(), String> {
    if override_score.is_some() && comment.trim().is_empty() {
        return Err("a score override needs an explanation in the comment".into());
    }
    c.execute("INSERT INTO lab_reviews (id, run_id, verdict, comment, override_score, created_at) VALUES (?1,?2,?3,?4,?5,?6)", params![uid(), run_id, verdict, comment, override_score, now()]).map_err(|e| e.to_string())?;
    Ok(())
}

/// Per model x scenario aggregation plus category winners, with honest evidence labels.
pub fn leaderboard(c: &Connection) -> Value {
    let runs = list_runs(c, None);
    let counted = |r: &&Value| matches!(r["status"].as_str(), Some("completed") | Some("failed") | Some("timeout")) && provider_blocked(r).is_none();
    let mut agg: HashMap<(String, String), Vec<&Value>> = HashMap::new();
    for r in runs.iter().filter(counted) {
        agg.entry((r["model_ref"].as_str().unwrap().into(), r["scenario"].as_str().unwrap().into())).or_default().push(r);
    }
    let final_score = |r: &Value| -> f64 {
        if let Some(o) = r["review"]["override_score"].as_f64() { return o; }
        r["score"].as_f64().unwrap_or(0.0)
    };
    let mut cells = vec![];
    for ((m, s), rs) in &agg {
        let n = rs.len() as f64;
        let scores: Vec<f64> = rs.iter().map(|r| final_score(r)).collect();
        let mean = scores.iter().sum::<f64>() / n;
        let min = scores.iter().cloned().fold(f64::MAX, f64::min);
        let max = scores.iter().cloned().fold(f64::MIN, f64::max);
        let avg = |k: &str| -> Option<f64> { let v: Vec<f64> = rs.iter().filter_map(|r| r["metrics"][k]["value"].as_f64()).collect(); if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / v.len() as f64) } };
        cells.push(json!({"model": m, "scenario": s, "runs": rs.len(), "mean_score": mean, "min_score": min, "max_score": max,
            "completed_rate": rs.iter().filter(|r| r["status"] == "completed").count() as f64 / n,
            "full_marks": rs.iter().filter(|r| final_score(r) >= 99.9).count(),
            "mean_wall_ms": avg("wall_ms"), "mean_tokens_out": avg("tokens_out"), "mean_tokens_per_s": avg("tokens_per_s"), "mean_tool_calls": avg("tool_calls")}));
    }
    cells.sort_by(|a, b| (a["scenario"].as_str(), b["mean_score"].as_f64().unwrap().partial_cmp(&a["mean_score"].as_f64().unwrap()).unwrap()).cmp(&(b["scenario"].as_str(), std::cmp::Ordering::Equal)));
    let cats = [("repository_understanding", "A"), ("debugging", "B"), ("reasoning", "C"), ("autonomous_tool_use", "D")];
    let mut categories = vec![];
    for (cat, s) in cats {
        let mut cs: Vec<&Value> = cells.iter().filter(|x| x["scenario"] == s).collect();
        cs.sort_by(|a, b| b["mean_score"].as_f64().unwrap().partial_cmp(&a["mean_score"].as_f64().unwrap()).unwrap());
        let models = cs.len();
        let min_runs = cs.iter().map(|x| x["runs"].as_i64().unwrap()).min().unwrap_or(0);
        let verdict = if models < 2 { "insufficient evidence: fewer than 2 models measured" } else if min_runs < 3 { "indicative only: fewer than 3 runs per model, no winner declared" } else { "enough repeated runs to rank" };
        categories.push(json!({"category": cat, "scenario": s, "ranking": cs, "models_measured": models, "min_runs_per_model": min_runs, "evidence": verdict,
            "leader": if models >= 1 { cs[0]["model"].clone() } else { Value::Null }, "leader_is_declared_winner": models >= 2 && min_runs >= 3}));
    }
    // fastest / most reliable among cells with full marks only
    let best_by = |f: &dyn Fn(&&Value) -> Option<f64>, asc: bool, filter: &dyn Fn(&&Value) -> bool| -> Value {
        let mut v: Vec<(&Value, f64)> = cells.iter().filter(filter).filter_map(|x| f(&x).map(|y| (x, y))).collect();
        v.sort_by(|a, b| if asc { a.1.partial_cmp(&b.1).unwrap() } else { b.1.partial_cmp(&a.1).unwrap() });
        v.first().map(|(x, y)| json!({"model": x["model"], "scenario": x["scenario"], "value": y, "runs": x["runs"]})).unwrap_or(Value::Null)
    };
    let good = |x: &&Value| x["mean_score"].as_f64().unwrap_or(0.0) >= 70.0;
    let highlights = json!({
        "fastest_among_scoring_70_plus": best_by(&|x| x["mean_wall_ms"].as_f64(), true, &good),
        "most_reliable": best_by(&|x| x["completed_rate"].as_f64(), false, &|_| true),
        "best_tool_use": categories[3]["ranking"].get(0).cloned().unwrap_or(Value::Null),
        "best_local": cells.iter().filter(|x| x["model"].as_str().unwrap().starts_with("rayito/")).max_by(|a, b| a["mean_score"].as_f64().unwrap().partial_cmp(&b["mean_score"].as_f64().unwrap()).unwrap()).cloned().unwrap_or(Value::Null),
        "best_remote_free": cells.iter().filter(|x| !x["model"].as_str().unwrap().starts_with("rayito/")).max_by(|a, b| a["mean_score"].as_f64().unwrap().partial_cmp(&b["mean_score"].as_f64().unwrap()).unwrap()).cloned().unwrap_or(Value::Null),
    });
    json!({"cells": cells, "categories": categories, "highlights": highlights, "note": "No overall winner is declared: rankings are per scenario and flagged by how many repeated runs back them."})
}

/// A run that never reached the model because the provider refused it (quota, rate limit, outage)
/// says nothing about the model, so it is reported as blocked and kept out of every ranking.
pub fn provider_blocked(r: &Value) -> Option<String> {
    let e = r["error"].as_str()?;
    let l = e.to_lowercase();
    if l.contains("free-limit") || l.contains("free usage limit") || l.contains("rate limit") || l.contains("quota") || l.contains("provider_unreachable") || l.contains("connection refused") {
        Some(e.chars().take(160).collect())
    } else {
        None
    }
}

/// Model Intelligence: everything below is computed from persisted lab_runs, nothing is hardcoded.
pub fn intelligence(c: &Connection) -> Value {
    let runs = list_runs(c, None);
    let counted: Vec<&Value> = runs.iter().filter(|r| matches!(r["status"].as_str(), Some("completed") | Some("failed") | Some("timeout")) && provider_blocked(r).is_none()).collect();
    let blocked: Vec<Value> = runs.iter().filter(|r| matches!(r["status"].as_str(), Some("failed") | Some("timeout"))).filter_map(|r| provider_blocked(r).map(|why| json!({"model": r["model_ref"], "scenario": r["scenario"], "round": r["round"], "at": r["queued_at"], "reason": why}))).collect();
    let score_of = |r: &Value| r["review"]["override_score"].as_f64().or(r["score"].as_f64()).unwrap_or(0.0);
    let mval = |r: &Value, k: &str| r["metrics"][k]["value"].as_f64();
    let src = |rs: &[&Value], k: &str| -> String {
        let mut set: Vec<String> = rs.iter().filter_map(|r| r["metrics"][k]["source"].as_str().map(|s| s.split(' ').next().unwrap_or("").trim_end_matches(',').to_string())).collect();
        set.sort(); set.dedup();
        if set.is_empty() { "unavailable".into() } else { set.join("+") }
    };
    let evidence = |n: usize| if n >= 5 { "fair" } else if n >= 3 { "indicative" } else { "insufficient" };
    let mean = |v: &[f64]| if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / v.len() as f64) };
    // stats for a set of runs
    let stats = |rs: &[&Value]| -> Value {
        let n = rs.len();
        let scores: Vec<f64> = rs.iter().map(|r| score_of(r)).collect();
        let walls: Vec<f64> = rs.iter().filter_map(|r| r["wall_ms"].as_f64()).collect();
        let completed = rs.iter().filter(|r| r["status"] == "completed").count();
        let (mut ok, mut bad) = (0.0, 0.0);
        for r in rs {
            let calls = mval(r, "tool_calls").unwrap_or(0.0);
            let failed = mval(r, "failed_tool_executions").unwrap_or(0.0) + mval(r, "invalid_tool_calls").unwrap_or(0.0);
            ok += (calls - failed).max(0.0);
            bad += failed.min(calls.max(failed));
        }
        let cost: Vec<f64> = rs.iter().filter_map(|r| mval(r, "cost")).collect();
        json!({"runs": n, "evidence": evidence(n), "mean_score": mean(&scores), "mean_wall_ms": mean(&walls),
            "completion_rate": if n > 0 { Some(completed as f64 / n as f64) } else { None },
            "tool_reliability": if ok + bad > 0.0 { json!(ok / (ok + bad)) } else { Value::Null },
            "tool_calls": ok + bad, "cost_total": if cost.is_empty() { Value::Null } else { json!(cost.iter().sum::<f64>()) },
            "cost_source": src(rs, "cost"), "wall_source": "measured"})
    };
    let mut models: Vec<String> = counted.iter().map(|r| r["model_ref"].as_str().unwrap().to_string()).collect();
    models.sort(); models.dedup();
    let scenario_ids: Vec<String> = scn::all().iter().map(|s| s.id.to_string()).collect();
    let mut per_model = vec![];
    for m in &models {
        let rs: Vec<&Value> = counted.iter().copied().filter(|r| r["model_ref"] == m.as_str()).collect();
        let mut st = stats(&rs);
        st["model"] = json!(m);
        st["locality"] = json!(if m.starts_with("rayito/") { "local" } else { "remote" });
        st["scenarios"] = json!(scenario_ids.iter().filter(|s| rs.iter().any(|r| r["scenario"] == s.as_str())).collect::<Vec<_>>());
        per_model.push(st);
    }
    // per task recommendation, from all persisted runs of the task
    let mut tasks = vec![];
    for s in scn::all() {
        let mut ranked: Vec<Value> = vec![];
        for m in &models {
            let rs: Vec<&Value> = counted.iter().copied().filter(|r| r["model_ref"] == m.as_str() && r["scenario"] == s.id).collect();
            if rs.is_empty() { continue; }
            let mut st = stats(&rs);
            st["model"] = json!(m);
            st["locality"] = json!(if m.starts_with("rayito/") { "local" } else { "remote" });
            ranked.push(st);
        }
        ranked.sort_by(|a, b| {
            let (sa, sb) = (a["mean_score"].as_f64().unwrap_or(0.0), b["mean_score"].as_f64().unwrap_or(0.0));
            sb.partial_cmp(&sa).unwrap().then(a["mean_wall_ms"].as_f64().unwrap_or(f64::MAX).partial_cmp(&b["mean_wall_ms"].as_f64().unwrap_or(f64::MAX)).unwrap())
        });
        let min_runs = ranked.iter().map(|x| x["runs"].as_u64().unwrap_or(0)).min().unwrap_or(0) as usize;
        let (status, note) = if ranked.is_empty() { ("no_data", "No completed runs for this task yet.".to_string()) }
            else if ranked.len() < 2 { ("insufficient", "Only one model measured; nothing to compare.".to_string()) }
            else if min_runs < 3 { ("provisional", format!("Fewer than 3 runs for at least one model (min {min_runs}); treat as a lead, not a verdict.")) }
            else { ("supported", format!("Every ranked model has at least 3 runs (min {min_runs}).")) };
        let top = ranked.first().cloned();
        let gap = if ranked.len() >= 2 { Some(ranked[0]["mean_score"].as_f64().unwrap_or(0.0) - ranked[1]["mean_score"].as_f64().unwrap_or(0.0)) } else { None };
        let recommended = match (&top, status) { (Some(t), "provisional") | (Some(t), "supported") if t["mean_score"].as_f64().unwrap_or(0.0) >= 50.0 => t["model"].clone(), _ => Value::Null };
        tasks.push(json!({"scenario": s.id, "name": s.name, "category": s.category, "status": status, "note": note, "recommended": recommended, "lead_gap": gap, "ranking": ranked}));
    }
    // Round comparison per model x scenario
    let mut rounds: Vec<i64> = counted.iter().filter_map(|r| r["round"].as_i64()).collect();
    rounds.sort(); rounds.dedup();
    let mut compare = vec![];
    for m in &models {
        for s in &scenario_ids {
            let by_round: Vec<Value> = rounds.iter().filter_map(|rd| {
                let rs: Vec<&Value> = counted.iter().copied().filter(|r| r["model_ref"] == m.as_str() && r["scenario"] == s.as_str() && r["round"].as_i64() == Some(*rd)).collect();
                if rs.is_empty() { None } else { let mut st = stats(&rs); st["round"] = json!(rd); Some(st) }
            }).collect();
            if !by_round.is_empty() { compare.push(json!({"model": m, "scenario": s, "rounds": by_round})); }
        }
    }
    json!({"current_round": current_round(c), "rounds": rounds, "blocked": blocked, "models": per_model, "tasks": tasks, "round_comparison": compare,
        "method": "Computed from persisted runs. Mean of final scores (human override wins). Tool reliability = executed tool calls without failure or placeholder arguments. Evidence: <3 runs insufficient, 3-4 indicative, 5+ fair. No universal winner is declared."})
}

pub fn usage(c: &Connection) -> Value {
    let rows: Vec<Value> = c.prepare("SELECT substr(m.id,1,instr(m.id,'/')-1) AS provider, m.id, substr(r.queued_at,1,10) AS day, COUNT(*), SUM(json_extract(r.metrics,'$.tokens_in.value')), SUM(json_extract(r.metrics,'$.tokens_out.value')), SUM(json_extract(r.metrics,'$.cost.value')) FROM lab_runs r JOIN lab_models m ON m.id=r.model_ref WHERE r.status IN ('completed','failed','timeout') GROUP BY m.id, day ORDER BY day DESC")
        .unwrap().query_map([], |r| Ok(json!({"provider": r.get::<_, String>(0)?, "model": r.get::<_, String>(1)?, "day": r.get::<_, String>(2)?, "runs": r.get::<_, i64>(3)?, "tokens_in": r.get::<_, Option<i64>>(4)?, "tokens_out": r.get::<_, Option<i64>>(5)?, "cost": r.get::<_, Option<f64>>(6)?}))).unwrap().flatten().collect();
    json!({"by_model_day": rows, "session_remote_cap": SESSION_REMOTE_CAP, "daily_limit": "unavailable: the free tier does not report a daily quota", "paid_overages": "never enabled by Studio OS"})
}

pub fn overview(c: &Connection, state: &LabState, detail: Option<&str>) -> Value {
    let models = list_models(c);
    let runs = list_runs(c, detail);
    let count = |s: &str| runs.iter().filter(|r| r["status"] == s).count();
    json!({
        "project_id": c.query_row("SELECT id FROM projects WHERE name=?1", params![PROJECT_NAME], |r| r.get::<_, String>(0)).ok(),
        "rayito_url": rayito_url(c),
        "models": models,
        "runs": runs,
        "leaderboard": leaderboard(c),
        "intelligence": intelligence(c),
        "usage": usage(c),
        "counts": {"models": models.len(), "available": models.iter().filter(|m| m["availability"] == "available").count(), "listed": models.iter().filter(|m| m["availability"] == "listed").count(),
            "running": count("running"), "queued": count("queued"), "completed": count("completed"), "failed": count("failed") + count("timeout"), "session_remote_runs": state.remote_runs_this_session.load(Ordering::SeqCst)},
        "scenarios": scn::all().iter().map(|s| json!({"id": s.id, "name": s.name, "category": s.category, "requires_tools": s.requires_tools, "timeout_s": s.timeout_s, "fixture_hash": scn::fixture_hash(s)})).collect::<Vec<_>>(),
        "weights": WEIGHTS.iter().map(|(k, w)| json!({"criterion": k, "weight": w})).collect::<Vec<_>>(),
    })
}

pub fn app_dir_default() -> PathBuf {
    // Same override as the database location, so a copy-based test never touches live files.
    if let Some(dir) = std::env::var_os("STUDIO_OS_DATA_DIR") {
        return PathBuf::from(dir);
    }
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Library/Application Support/studio-os")
}

// ---------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    fn mem() -> Db {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE projects (id TEXT PRIMARY KEY, name TEXT, department TEXT, status TEXT, client_id TEXT, description TEXT, priority TEXT, color TEXT, created_at TEXT, updated_at TEXT, is_sample INTEGER); CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        migrate(&c);
        Mutex::new(c)
    }

    /// Tiny mock HTTP server (mock only: never counted as real provider connectivity).
    fn mock_server(routes: Vec<(&'static str, String)>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let mut s = s;
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let body = routes.iter().find(|(p, _)| req.contains(&format!(" {p} "))).map(|(_, b)| b.clone());
                let resp = match body {
                    Some(b) => format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", b.len(), b),
                    None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
                };
                let _ = s.write_all(resp.as_bytes());
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn project_is_created_once_and_persists() {
        let db = mem();
        let c = db.lock().unwrap();
        let a = ensure_project(&c).unwrap();
        let b = ensure_project(&c).unwrap();
        assert_eq!(a, b);
        let dept: String = c.query_row("SELECT department FROM projects WHERE id=?1", params![a], |r| r.get(0)).unwrap();
        assert_eq!(dept, "ai");
    }

    #[test]
    fn mocked_ollama_discovery_registers_models_and_unreachable_is_honest() {
        let db = mem();
        let url = mock_server(vec![
            ("/api/version", r#"{"version":"0.0.0-mock"}"#.into()),
            ("/api/tags", r#"{"models":[{"name":"mock:1b","size":1,"details":{"parameter_size":"1B","quantization_level":"Q4","family":"mock","context_length":4096},"capabilities":["completion","tools"]}]}"#.into()),
        ]);
        db.lock().unwrap().execute("INSERT INTO settings VALUES ('lab_rayito_url', ?1)", params![url]).unwrap();
        let rep = discover(&db);
        assert_eq!(rep["rayito"]["reachable"], true);
        let m = list_models(&db.lock().unwrap());
        let mock = m.iter().find(|m| m["id"] == "rayito/mock:1b").expect("model registered");
        assert_eq!(mock["availability"], "available");
        assert_eq!(mock["locality"], "local");
        assert_eq!(mock["context_window"], 4096);
        // disconnect: point at a closed port
        db.lock().unwrap().execute("UPDATE settings SET value='http://127.0.0.1:9' WHERE key='lab_rayito_url'", []).unwrap();
        let rep = discover(&db);
        assert_eq!(rep["rayito"]["reachable"], false);
        let m = list_models(&db.lock().unwrap());
        assert_eq!(m.iter().find(|m| m["id"] == "rayito/mock:1b").unwrap()["availability"], "provider_unreachable");
    }

    #[test]
    fn run_against_unreachable_local_provider_is_recorded_not_faked() {
        let db = mem();
        db.lock().unwrap().execute("INSERT INTO settings VALUES ('lab_rayito_url', 'http://127.0.0.1:9')", []).unwrap();
        upsert_model(&db.lock().unwrap(), &json!({"id": "rayito/x:1", "display_name": "x", "provider": "rayito", "model_id": "x:1", "locality": "local", "free": true}));
        let st = LabState::default();
        let ids = enqueue(&db, &st, &["rayito/x:1".into()], &["A".into()], 1).unwrap();
        let dir = std::env::temp_dir().join("lab_test_app");
        drain_queue(&db, &st, &dir, &|_| {});
        let r = list_runs(&db.lock().unwrap(), None);
        assert_eq!(r[0]["id"], ids[0].as_str());
        assert_eq!(r[0]["status"], "provider_unavailable");
        assert!(r[0]["score"].is_null());
    }

    #[test]
    fn paid_and_unknown_models_are_refused() {
        let db = mem();
        upsert_model(&db.lock().unwrap(), &json!({"id": "opencode/gpt-paid", "display_name": "paid", "provider": "opencode", "model_id": "gpt-paid", "locality": "remote", "free": false}));
        let st = LabState::default();
        assert!(enqueue(&db, &st, &["opencode/gpt-paid".into()], &["A".into()], 1).unwrap_err().contains("paid"));
        assert!(enqueue(&db, &st, &["nope/none".into()], &["A".into()], 1).is_err());
        assert!(is_free_remote("big-pickle") && is_free_remote("x-free") && !is_free_remote("gpt-5"));
    }

    #[test]
    fn queue_is_sequential_and_cancellable() {
        let db = mem();
        upsert_model(&db.lock().unwrap(), &json!({"id": "rayito/x:1", "display_name": "x", "provider": "rayito", "model_id": "x:1", "locality": "local", "free": true}));
        db.lock().unwrap().execute("INSERT INTO settings VALUES ('lab_rayito_url', 'http://127.0.0.1:9')", []).unwrap();
        let st = LabState::default();
        let ids = enqueue(&db, &st, &["rayito/x:1".into()], &["A".into(), "D".into()], 2).unwrap();
        assert_eq!(ids.len(), 4);
        assert_eq!(st.queue.lock().unwrap().len(), 4);
        cancel(&db, &st, &ids[1]);
        assert_eq!(st.queue.lock().unwrap().len(), 3);
        let order = Arc::new(Mutex::new(vec![]));
        let o2 = order.clone();
        drain_queue(&db, &st, &std::env::temp_dir().join("lab_test_app"), &move |v| o2.lock().unwrap().push(v["run_id"].as_str().unwrap().to_string()));
        let runs = list_runs(&db.lock().unwrap(), None);
        assert_eq!(runs.iter().filter(|r| r["status"] == "cancelled").count(), 1);
        assert_eq!(runs.iter().filter(|r| r["status"] == "provider_unavailable").count(), 3);
        assert!(!*st.worker_active.lock().unwrap());
    }

    #[test]
    fn session_cap_blocks_remote_runs() {
        let db = mem();
        upsert_model(&db.lock().unwrap(), &json!({"id": "opencode/a-free", "display_name": "a", "provider": "opencode", "model_id": "a-free", "locality": "remote", "free": true}));
        let st = LabState::default();
        assert!(enqueue(&db, &st, &["opencode/a-free".into()], &["A".into(), "B".into(), "C".into(), "D".into()], 20).unwrap_err().contains("session limit"));
    }

    #[test]
    fn opencode_events_become_a_verified_trace() {
        let mut t = Trace::default();
        let s = Instant::now();
        let evs = [
            r#"{"type":"step_start","part":{}}"#,
            r#"{"type":"tool_use","part":{"tool":"shell","state":{"status":"completed","input":{"command":"cat a.txt"},"output":"hello\n","time":{"start":1000,"end":1250}}}}"#,
            r#"{"type":"tool_use","part":{"tool":"read","state":{"status":"error","input":{"filePath":"path/to/file"},"error":"not found","time":{"start":1,"end":2}}}}"#,
            r#"{"type":"step_finish","part":{"cost":0,"tokens":{"input":100,"output":10,"cache":{"read":50}}}}"#,
            r#"{"type":"text","part":{"text":"hello"}}"#,
            r#"{"type":"step_finish","part":{"cost":0.5,"tokens":{"input":20,"output":5,"cache":{"read":0}}}}"#,
        ];
        for e in evs {
            apply_event(&mut t, &serde_json::from_str(e).unwrap(), s);
        }
        assert_eq!(t.calls.len(), 2);
        assert_eq!(t.calls[0].output, "hello\n");
        assert_eq!(t.calls[0].duration_ms, Some(250));
        assert!(t.calls[1].placeholder, "placeholder args must be flagged");
        assert_eq!(t.calls[1].status, "error");
        assert_eq!((t.tokens_in, t.tokens_out, t.model_calls), (Some(170), Some(15), 2));
        assert_eq!(t.cost, Some(0.5));
        assert_eq!(t.final_text, "hello");
        let mut e = Trace::default();
        apply_event(&mut e, &serde_json::from_str(r#"{"type":"error","error":{"type":"provider.no-route","message":"Model unavailable"}}"#).unwrap(), s);
        assert!(e.error.unwrap().contains("Model unavailable"));
    }

    #[test]
    fn text_only_tool_calls_are_detected() {
        assert_eq!(count_text_tool_calls(r#"{"name": "shell", "arguments": {"command": "cat a.txt"}}"#), 1);
        assert_eq!(count_text_tool_calls("The answer is 42"), 0);
        assert_eq!(count_text_tool_calls(r#"{"recommendation":"B"}"#), 0);
    }

    fn fake_checks(pass: bool) -> Vec<Check> {
        ["correctness", "acceptance", "adherence"].iter().map(|c| Check { id: c.to_string(), label: "x".into(), category: c.to_string(), pass, evidence: String::new() }).collect()
    }

    #[test]
    fn scoring_is_evidence_based_and_rewards_nothing_for_fast_failure() {
        let mut ok = Trace::default();
        ok.calls.push(Call { tool: "shell".into(), status: "completed".into(), ..Default::default() });
        ok.wall_ms = 30_000;
        let good = score(true, 300, &fake_checks(true), &ok, 0);
        assert!(good["final"].as_f64().unwrap() > 95.0);
        // Emitting tool JSON as text and failing: 0 tool credit, 0 efficiency credit.
        let mut bad = Trace::default();
        bad.wall_ms = 1_000;
        bad.text_tool_calls = 1;
        let r = score(true, 300, &fake_checks(false), &bad, 0);
        assert_eq!(r["criteria"]["tool_usage"]["score"], 0.0);
        assert_eq!(r["criteria"]["efficiency"]["score"], 0.0);
        assert!(r["final"].as_f64().unwrap() < 20.0);
        // Not applicable criteria are excluded, not faked.
        let n = score(false, 300, &fake_checks(true), &ok, 0);
        assert_eq!(n["criteria"]["tool_usage"]["applicable"], false);
        // Errors destroy reliability.
        let mut e = Trace::default();
        e.error = Some("boom".into());
        assert_eq!(score(true, 300, &fake_checks(true), &e, 0)["criteria"]["reliability"]["score"], 0.0);
    }

    #[test]
    fn reviews_override_and_leaderboard_declares_no_premature_winner() {
        let db = mem();
        let c = db.lock().unwrap();
        for (m, sc) in [("rayito/a:1", 80.0), ("opencode/b-free", 60.0)] {
            upsert_model(&c, &json!({"id": m, "display_name": m, "provider": m.split('/').next().unwrap(), "model_id": "x", "locality": "local", "free": true}));
            c.execute("INSERT INTO lab_runs (id, model_ref, scenario, status, queued_at, score, metrics) VALUES (?1,?2,'A','completed',?3,?4,'{\"wall_ms\":{\"value\":1000}}')", params![uid(), m, now(), sc]).unwrap();
        }
        let lb = leaderboard(&c);
        let cat = lb["categories"].as_array().unwrap().iter().find(|c| c["scenario"] == "A").unwrap();
        assert_eq!(cat["leader_is_declared_winner"], false, "one run per model is not enough");
        assert!(cat["evidence"].as_str().unwrap().contains("fewer than 3"));
        // override requires a reason
        let rid: String = c.query_row("SELECT id FROM lab_runs WHERE model_ref='opencode/b-free'", [], |r| r.get(0)).unwrap();
        assert!(review(&c, &rid, "reject", "", Some(10.0)).is_err());
        review(&c, &rid, "reject", "invented files", Some(10.0)).unwrap();
        let lb = leaderboard(&c);
        let cell = lb["cells"].as_array().unwrap().iter().find(|x| x["model"] == "opencode/b-free").unwrap();
        assert_eq!(cell["mean_score"], 10.0);
    }

    // ---------- REAL provider tests: opt in with `-- --ignored --nocapture` ----------

    #[test]
    #[ignore]
    fn real_rayito_connectivity_and_inference() {
        let base = std::env::var("RAYITO_URL").unwrap_or(DEFAULT_RAYITO_URL.into());
        let ver = ollama_version(&base).expect("Rayito unreachable");
        let tags = ollama_tags(&base).unwrap();
        println!("REAL Ollama {ver}, models: {:?}", tags.iter().map(|t| t["name"].clone()).collect::<Vec<_>>());
        let inf = ollama_infer(&base, "qwen2.5-coder:7b").expect("inference failed");
        println!("REAL inference: {inf}");
        assert!(inf["text"].as_str().unwrap().len() > 0);
    }

    #[test]
    #[ignore]
    fn real_remote_inference_via_opencode() {
        let list = opencode_models().unwrap();
        assert!(list.iter().any(|m| m == "opencode/big-pickle"));
        let r = run_probe("opencode/big-pickle", DEFAULT_RAYITO_URL);
        println!("REAL remote probe: {r}");
        assert_eq!(r["inference"]["status"], "ok");
        assert_eq!(r["tool_calling"]["status"], "ok");
    }

    /// Repeat the benchmark headlessly: LAB_MODELS=a,b LAB_SCENARIOS=A,D LAB_REPS=1
    /// Writes into the real Studio OS database (set STUDIO_OS_DIR to use another folder).
    #[test]
    #[ignore]
    fn real_benchmark_run() {
        let dir = std::env::var_os("STUDIO_OS_DIR").map(PathBuf::from).unwrap_or_else(app_dir_default);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = Connection::open(dir.join("studio-os.db")).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;").unwrap();
        migrate(&conn);
        if let Ok(r) = std::env::var("LAB_ROUND") {
            crate::db::set_setting(&conn, "lab_round", &r);
        }
        let db: Db = Mutex::new(conn);
        let rep = discover(&db);
        println!("discovery: {rep}");
        let models: Vec<String> = std::env::var("LAB_MODELS").unwrap_or("rayito/qwen2.5-coder:7b,opencode/big-pickle".into()).split(',').map(String::from).collect();
        let scenarios: Vec<String> = std::env::var("LAB_SCENARIOS").unwrap_or("A,D".into()).split(',').map(String::from).collect();
        let reps: i64 = std::env::var("LAB_REPS").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
        let st = LabState::default();
        enqueue(&db, &st, &models, &scenarios, reps).unwrap();
        drain_queue(&db, &st, &dir, &|v| println!("{}", v));
        for r in list_runs(&db.lock().unwrap(), None).iter().take(models.len() * scenarios.len() * reps as usize) {
            println!("RESULT {} {} status={} score={}", r["model_ref"], r["scenario"], r["status"], r["score"]);
        }
    }

    fn put_run(c: &Connection, model: &str, scen: &str, round: i64, score: f64, wall: i64, status: &str, calls: f64, failed: f64) {
        c.execute("INSERT INTO lab_runs (id, model_ref, scenario, status, queued_at, wall_ms, score, round, metrics) VALUES (?1,?2,?3,?4,'2026-12-18 10:00:00',?5,?6,?7,?8)",
            params![uid(), model, scen, status, wall, score, round,
                json!({"tool_calls": {"value": calls, "source": "measured"}, "failed_tool_executions": {"value": failed, "source": "measured"}, "invalid_tool_calls": {"value": 0.0, "source": "measured"}}).to_string()]).unwrap();
    }

    #[test]
    fn intelligence_is_computed_from_records_and_declares_no_premature_winner() {
        let c = Connection::open_in_memory().unwrap();
        migrate(&c);
        // nothing persisted: no data, no recommendation
        let empty = intelligence(&c);
        assert!(empty["tasks"].as_array().unwrap().iter().all(|t| t["status"] == "no_data" && t["recommended"].is_null()));
        // one run each: provisional only, tool reliability and rounds come from the rows
        put_run(&c, "rayito/a", "D", 1, 20.0, 2000, "completed", 0.0, 0.0);
        put_run(&c, "opencode/b", "D", 1, 99.0, 20000, "completed", 6.0, 0.0);
        put_run(&c, "opencode/b", "D", 2, 90.0, 30000, "completed", 10.0, 2.0);
        put_run(&c, "opencode/b", "A", 2, 80.0, 10000, "failed", 4.0, 0.0);
        let i = intelligence(&c);
        let d = i["tasks"].as_array().unwrap().iter().find(|t| t["scenario"] == "D").unwrap();
        assert_eq!(d["status"], "provisional", "fewer than 3 runs per model must not be 'supported'");
        assert_eq!(d["recommended"], "opencode/b");
        let a = i["tasks"].as_array().unwrap().iter().find(|t| t["scenario"] == "A").unwrap();
        assert_eq!(a["status"], "insufficient", "a single model has nothing to be compared with");
        assert!(a["recommended"].is_null());
        let b = i["models"].as_array().unwrap().iter().find(|m| m["model"] == "opencode/b").unwrap();
        assert_eq!(b["runs"], 3);
        assert_eq!(b["locality"], "remote");
        // tool reliability: 6 ok + (10-2) ok + 4 ok = 18 executed fine, 2 failed => 0.9
        assert!((b["tool_reliability"].as_f64().unwrap() - 0.9).abs() < 1e-9);
        assert_eq!(i["rounds"], json!([1, 2]));
        let cmp = i["round_comparison"].as_array().unwrap().iter().find(|x| x["model"] == "opencode/b" && x["scenario"] == "D").unwrap();
        assert_eq!(cmp["rounds"].as_array().unwrap().len(), 2);
        // no cost metric was recorded: reported as unavailable, not zero
        assert!(b["cost_total"].is_null());
    }

    #[test]
    fn rounds_are_stamped_on_new_runs_and_old_rows_default_to_round_one() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        migrate(&c);
        assert_eq!(current_round(&c), 1);
        crate::db::set_setting(&c, "lab_round", "2");
        assert_eq!(current_round(&c), 2);
        c.execute("INSERT INTO lab_runs (id, model_ref, scenario, queued_at) VALUES ('old','m','A','t')", []).unwrap();
        let r: i64 = c.query_row("SELECT round FROM lab_runs WHERE id='old'", [], |r| r.get(0)).unwrap();
        assert_eq!(r, 1);
    }

    #[test]
    fn provider_quota_blocks_are_not_counted_against_the_model() {
        let c = Connection::open_in_memory().unwrap();
        migrate(&c);
        put_run(&c, "opencode/b", "A", 1, 99.0, 20000, "completed", 6.0, 0.0);
        put_run(&c, "opencode/b", "A", 2, 5.0, 1000, "failed", 0.0, 0.0);
        c.execute("UPDATE lab_runs SET error='provider.free-limit: Free usage limit reached' WHERE round=2", []).unwrap();
        let i = intelligence(&c);
        let b = i["models"].as_array().unwrap().iter().find(|m| m["model"] == "opencode/b").unwrap();
        assert_eq!(b["runs"], 1, "the quota-blocked run must not count");
        assert_eq!(b["mean_score"].as_f64().unwrap(), 99.0);
        assert_eq!(i["blocked"].as_array().unwrap().len(), 1);
        assert!(i["blocked"][0]["reason"].as_str().unwrap().contains("free-limit"));
    }
}
