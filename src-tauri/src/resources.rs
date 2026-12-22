//! Resources overview for the studio: machines, providers and models, tools, running work and
//! workload. Everything is read from the database or from a check made now. Nothing is simulated.

use crate::db::Db;
use crate::lab;
use serde_json::{json, Value};
use tauri::Manager;

fn host_of(url: &str) -> String {
    url.trim_start_matches("http://").trim_start_matches("https://").split(['/', ':']).next().unwrap_or("").to_string()
}

fn local_addresses() -> Vec<String> {
    let mut v = vec!["127.0.0.1".to_string(), "localhost".to_string()];
    if let Ok(o) = std::process::Command::new("/sbin/ifconfig").output() {
        for l in String::from_utf8_lossy(&o.stdout).lines() {
            if let Some(rest) = l.trim().strip_prefix("inet ") {
                if let Some(ip) = rest.split_whitespace().next() {
                    v.push(ip.to_string());
                }
            }
        }
    }
    if let Ok(o) = std::process::Command::new("/bin/hostname").output() {
        v.push(String::from_utf8_lossy(&o.stdout).trim().to_string());
    }
    v
}

/// The studio's own Hub address from the studio config. Only the address is read, never the token.
fn hub_url() -> Option<String> {
    let home = std::env::var_os("HOME")?;
    let text = std::fs::read_to_string(std::path::Path::new(&home).join("Estudio/local.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    v["hub"].as_str().map(|s| s.trim_end_matches('/').to_string())
}

#[tauri::command]
pub async fn resources_overview(app: tauri::AppHandle) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let rayito = { let st = app.state::<Db>(); let c = st.0.lock().map_err(|e| e.to_string())?; lab::rayito_url(&c) };
        // Reachability checks run outside the database lock.
        let ollama = lab::ollama_version(&rayito);
        let ollama_models = lab::ollama_tags(&rayito).map(|t| t.len()).ok();
        let me = local_addresses();
        let rayito_here = me.iter().any(|a| *a == host_of(&rayito));
        let hub = hub_url();
        // .local names resolve slowly through Bonjour; curl with a longer limit, as the studio's own worker does.
        let hub_ok = hub.as_ref().map(|u| {
            std::process::Command::new("/usr/bin/curl").args(["-s", "-m", "10", &format!("{u}/api/health")]).output().map(|o| String::from_utf8_lossy(&o.stdout).contains("\"ok\"")).unwrap_or(false)
        });

        let st = app.state::<Db>();
        let conn = st.0.lock().map_err(|e| e.to_string())?;
        let q = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
        let machines = json!([
            {"name": "Rayito", "role": "Local inference (Ollama)", "address": rayito, "this_machine": rayito_here,
             "status": if ollama.is_ok() { "reachable" } else { "unreachable" },
             "detail": match (&ollama, ollama_models) { (Ok(v), Some(n)) => format!("Ollama {v}, {n} models installed"), (Ok(v), None) => format!("Ollama {v}"), (Err(e), _) => e.clone() }},
            {"name": "Maxi", "role": "Hub and asset production queue", "address": hub.clone().unwrap_or_else(|| "not configured".into()), "this_machine": hub.as_ref().map(|h| me.iter().any(|a| *a == host_of(h))).unwrap_or(false),
             "status": match hub_ok { Some(true) => "reachable", Some(false) => "unreachable", None => "not configured" },
             "detail": "Health check only. Job queues are read by Pixel through the project's own tool, which holds the credentials."},
        ]);
        let mut st2 = conn.prepare("SELECT provider, locality, COUNT(*), SUM(CASE WHEN availability IN ('available','listed') AND blocked_reason IS NULL THEN 1 ELSE 0 END), SUM(free), SUM(CASE WHEN last_success IS NOT NULL THEN 1 ELSE 0 END) FROM lab_models GROUP BY provider, locality ORDER BY provider").map_err(|e| e.to_string())?;
        let providers: Vec<Value> = st2.query_map([], |r| Ok(json!({"provider": r.get::<_, String>(0)?, "locality": r.get::<_, String>(1)?, "models": r.get::<_, i64>(2)?, "available": r.get::<_, i64>(3)?, "free": r.get::<_, i64>(4)?, "seen_working": r.get::<_, i64>(5)?}))).map_err(|e| e.to_string())?.flatten().collect();
        let mut st3 = conn.prepare("SELECT id, kind, name, level, evidence FROM capabilities ORDER BY kind, name").map_err(|e| e.to_string())?;
        let tools: Vec<Value> = st3.query_map([], |r| Ok(json!({"id": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "level": r.get::<_, String>(3)?, "evidence": r.get::<_, String>(4)?}))).map_err(|e| e.to_string())?.flatten().filter(|t| t["kind"] != "skill").collect();
        let mut st4 = conn.prepare("SELECT e.id, e.title, e.agent_name, e.department, e.state, e.started_at, e.model_ref FROM executions e WHERE e.state IN ('received','running') ORDER BY e.created_at").map_err(|e| e.to_string())?;
        let running: Vec<Value> = st4.query_map([], |r| Ok(json!({"kind": "execution", "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "agent": r.get::<_, Option<String>>(2)?, "department": r.get::<_, String>(3)?, "state": r.get::<_, String>(4)?, "since": r.get::<_, Option<String>>(5)?, "model": r.get::<_, Option<String>>(6)?}))).map_err(|e| e.to_string())?.flatten().collect();
        let workload = json!({
            "executions_running": q("SELECT COUNT(*) FROM executions WHERE state IN ('received','running')"),
            "executions_awaiting_review": q("SELECT COUNT(*) FROM executions WHERE state = 'review_requested'"),
            "executions_total": q("SELECT COUNT(*) FROM executions"),
            "chat_answers_pending": q("SELECT COUNT(*) FROM chat_messages WHERE status = 'pending'"),
            "benchmark_runs_running": q("SELECT COUNT(*) FROM lab_runs WHERE status IN ('running','queued')"),
            "agent_runs_awaiting_approval": q("SELECT COUNT(*) FROM agent_runs WHERE status = 'awaiting_approval'"),
            "knowledge_pending_review": q("SELECT COUNT(*) FROM context_items WHERE review_status = 'pending'"),
        });
        Ok(json!({"machines": machines, "providers": providers, "tools": tools, "running": running, "workload": workload, "checked_at": crate::db::now()}))
    })
    .await
    .map_err(|e| e.to_string())?
}
