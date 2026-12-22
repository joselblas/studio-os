//! Backend for the Settings tabs: build info, usage and workspace data. Everything is read from
//! the real app state and database; nothing is placeholder.

use crate::db::Db;
use serde_json::{json, Value};
use tauri::State;

fn data_dir() -> std::path::PathBuf {
    crate::lab::app_dir_default()
}

#[tauri::command]
pub fn app_info() -> Value {
    let sha = env!("STUDIO_OS_GIT_SHA");
    json!({
        "name": "Studio OS",
        "version": env!("CARGO_PKG_VERSION"),
        "tauri": tauri::VERSION,
        "commit": if sha.is_empty() { Value::Null } else { json!(sha) },
        "build_date": env!("STUDIO_OS_BUILD_DATE"),
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "data_dir": data_dir().to_string_lossy(),
    })
}

/// Usage and consumption with a source for every figure.
#[tauri::command]
pub fn usage_summary(db: State<Db>) -> Result<Value, String> {
    let c = db.0.lock().map_err(|e| e.to_string())?;
    let agent = c
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN mode='live' THEN tokens_in END),0), COALESCE(SUM(CASE WHEN mode='live' THEN tokens_out END),0), COALESCE(SUM(CASE WHEN mode='live' THEN cost_estimate END),0.0),
                    COALESCE(SUM(CASE WHEN cost_measured=1 THEN 1 ELSE 0 END),0), COALESCE(SUM(CASE WHEN mode='simulated' THEN 1 ELSE 0 END),0)
             FROM agent_runs WHERE is_sample = 0",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, f64>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?)),
        )
        .map_err(|e| e.to_string())?;
    let lab = c
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(wall_ms),0), SUM(json_extract(metrics,'$.tokens_in.value')), SUM(json_extract(metrics,'$.tokens_out.value')), SUM(json_extract(metrics,'$.cost.value'))
             FROM lab_runs WHERE status IN ('completed','failed','timeout')",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<f64>>(2)?, r.get::<_, Option<f64>>(3)?, r.get::<_, Option<f64>>(4)?)),
        )
        .map_err(|e| e.to_string())?;
    let by_provider: Vec<Value> = c
        .prepare("SELECT substr(model_ref,1,instr(model_ref,'/')-1), COUNT(*), COALESCE(SUM(wall_ms),0), SUM(json_extract(metrics,'$.tokens_in.value')), SUM(json_extract(metrics,'$.tokens_out.value')), SUM(json_extract(metrics,'$.cost.value')) FROM lab_runs WHERE status IN ('completed','failed','timeout') GROUP BY 1 ORDER BY 2 DESC")
        .map_err(|e| e.to_string())?
        .query_map([], |r| Ok(json!({"provider": r.get::<_, String>(0)?, "runs": r.get::<_, i64>(1)?, "runtime_ms": r.get::<_, i64>(2)?, "tokens_in": r.get::<_, Option<f64>>(3)?, "tokens_out": r.get::<_, Option<f64>>(4)?, "cost": r.get::<_, Option<f64>>(5)?})))
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();
    Ok(json!({
        "agent_runs": {
            "runs": agent.0, "simulated_runs": agent.5, "tokens_in": agent.1, "tokens_out": agent.2,
            "cost": agent.3,
            "cost_source": if agent.0 == agent.5 { "unavailable (dry runs only, no model called)" } else if agent.3 == 0.0 { "unavailable (no run reported a cost)" } else if agent.4 > 0 { "provider-reported where measured; older runs used a flat estimate" } else { "estimate from a flat rate (older runs), not measured" },
            "token_source": if agent.0 == 0 { "unavailable" } else if agent.5 == agent.0 { "unavailable (dry runs call no model)" } else { "provider-reported for live runs; dry runs excluded" },
        },
        "lab_runs": {
            "runs": lab.0, "runtime_ms": lab.1, "runtime_source": "measured",
            "tokens_in": lab.2, "tokens_out": lab.3, "token_source": if lab.0 == 0 { "unavailable" } else { "provider-reported where the provider returns usage, otherwise missing" },
            "cost": lab.4, "cost_source": if lab.4.is_some() { "provider-reported" } else { "unavailable" },
        },
        "by_provider": by_provider,
    }))
}

/// Where data lives, how much of it there is, and how much hidden demo content remains.
#[tauri::command]
pub fn workspace_info(db: State<Db>) -> Result<Value, String> {
    let c = db.0.lock().map_err(|e| e.to_string())?;
    let n = |sql: &str| -> i64 { c.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
    let dir = data_dir();
    let db_path = dir.join("studio-os.db");
    let size = std::fs::metadata(&db_path).map(|m| m.len()).ok();
    Ok(json!({
        "data_dir": dir.to_string_lossy(),
        "db_path": db_path.to_string_lossy(),
        "db_bytes": size,
        "counts": {
            "projects": n("SELECT COUNT(*) FROM projects WHERE is_sample=0"),
            "tasks": n("SELECT COUNT(*) FROM tasks WHERE is_sample=0"),
            "clients": n("SELECT COUNT(*) FROM clients WHERE is_sample=0"),
            "ideas": n("SELECT COUNT(*) FROM ideas WHERE is_sample=0"),
            "agent_runs": n("SELECT COUNT(*) FROM agent_runs WHERE is_sample=0"),
            "benchmark_runs": n("SELECT COUNT(*) FROM lab_runs"),
        },
        "sample_rows": n("SELECT (SELECT COUNT(*) FROM projects WHERE is_sample=1)+(SELECT COUNT(*) FROM tasks WHERE is_sample=1)+(SELECT COUNT(*) FROM clients WHERE is_sample=1)+(SELECT COUNT(*) FROM ideas WHERE is_sample=1)+(SELECT COUNT(*) FROM calendar_events WHERE is_sample=1)+(SELECT COUNT(*) FROM agent_runs WHERE is_sample=1)"),
        "show_sample_data": crate::db::get_setting(&c, "show_sample_data").as_deref() == Some("1"),
    }))
}
