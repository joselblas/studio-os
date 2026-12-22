use crate::models::RunUpdate;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::Emitter;

/// A provider can execute a task prompt and return a result.
/// Tonight: SimulationProvider is fully working and clearly labelled.
/// OpenAiCompatProvider is implemented and used only when an API key is configured.
pub trait AgentProvider: Send + Sync {
    fn kind(&self) -> &'static str;
    fn complete(&self, prompt: &str) -> Result<ProviderResponse, String>;
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ProviderResponse {
    pub text: String,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub measured: bool,
}

/// Honest simulation: produces plausible structured output, never claims to be a real model.
pub struct SimulationProvider;

impl AgentProvider for SimulationProvider {
    fn kind(&self) -> &'static str {
        "simulation"
    }
    fn complete(&self, prompt: &str) -> Result<ProviderResponse, String> {
        // Deterministic-ish pseudo output based on prompt length, clearly framed as simulated.
        let seed: u64 = prompt.chars().map(|c| c as u64).sum();
        let steps = [
            "Reviewed the brief and gathered context.",
            "Explored 3 approaches, picked the strongest.",
            "Drafted the working result.",
            "Self-checked against the task definition.",
        ];
        let step = steps[(seed % steps.len() as u64) as usize];
        Ok(ProviderResponse {
            text: format!(
                "[SIMULATED OUTPUT — no real model was called] {step}\n\nThis run used the built-in simulation provider. Configure a real provider in Settings to execute agent work with a live model."
            ),
            // A dry run calls no model, so it has no usage. It records none.
            tokens_in: None,
            tokens_out: None,
            measured: false,
        })
    }
}

/// OpenAI-compatible chat completions adapter. Used only when an API key is set in Settings.
pub struct OpenAiCompatProvider {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl AgentProvider for OpenAiCompatProvider {
    fn kind(&self) -> &'static str {
        "live"
    }
    fn complete(&self, prompt: &str) -> Result<ProviderResponse, String> {
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let body = serde_json::json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": "You are an agent in a creative production studio. Do the task precisely."},
                {"role": "user", "content": prompt}
            ]
        });
        let resp: serde_json::Value = ureq::agent()
            .post(&url)
            .set("Authorization", &format!("Bearer {}", self.api_key))
            .set("Content-Type", "application/json")
            .send_json(body)
            .map_err(|e| format!("provider request failed: {e}"))?
            .into_json()
            .map_err(|e| format!("provider returned invalid JSON: {e}"))?;

        let text = resp
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let tokens_in = resp.pointer("/usage/prompt_tokens").and_then(|v| v.as_i64());
        let tokens_out = resp.pointer("/usage/completion_tokens").and_then(|v| v.as_i64());
        Ok(ProviderResponse {
            text,
            tokens_in,
            tokens_out,
            measured: tokens_in.is_some() || tokens_out.is_some(),
        })
    }
}

/// Builds the provider from current settings. Falls back to simulation when no key is configured.
pub fn provider_from_settings(get: &dyn Fn(&str) -> Option<String>) -> Arc<dyn AgentProvider> {
    let mode = get("provider_mode").unwrap_or_else(|| "simulation".into());
    let key = get("openai_api_key").unwrap_or_default();
    if mode == "live" && !key.trim().is_empty() {
        return Arc::new(OpenAiCompatProvider {
            base_url: get("openai_base_url")
                .unwrap_or_else(|| "https://api.openai.com/v1".into()),
            api_key: key,
            model: get("openai_model").unwrap_or_else(|| "gpt-4o-mini".into()),
        });
    }
    Arc::new(SimulationProvider)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn simulation_output_is_clearly_labelled() {
        let p = SimulationProvider;
        let r = p.complete("Write something").unwrap();
        assert!(r.text.contains("SIMULATED OUTPUT"));
        assert!(r.text.contains("no real model was called"));
        assert!(!r.measured);
        assert!(r.tokens_in.is_none(), "a dry run must not invent token counts");
        assert!(r.tokens_out.is_none());
    }

    fn run_db() -> rusqlite::Connection {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE agents (id TEXT PRIMARY KEY, status TEXT);
             CREATE TABLE agent_runs (id TEXT PRIMARY KEY, agent_id TEXT, status TEXT, mode TEXT, output TEXT, tokens_in INTEGER, tokens_out INTEGER, cost_estimate REAL, cost_measured INTEGER DEFAULT 0, finished_at TEXT, progress TEXT);
             INSERT INTO agents VALUES ('a1','working');
             INSERT INTO agent_runs (id, agent_id, status, mode, cost_estimate) VALUES ('r1','a1','running','live', 0.5);",
        )
        .unwrap();
        c
    }

    #[test]
    fn terminal_state_is_written_without_the_window_and_never_stores_cost() {
        let c = run_db();
        persist_terminal(&c, "r1", "done", "completed in 2 s", Some("out"), Some(10), None);
        let (st, cost, tin, tout): (String, Option<f64>, Option<i64>, Option<i64>) =
            c.query_row("SELECT status, cost_estimate, tokens_in, tokens_out FROM agent_runs WHERE id='r1'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap();
        assert_eq!(st, "done");
        assert!(cost.is_none(), "no flat-rate cost may be stored");
        assert_eq!((tin, tout), (Some(10), None));
        let agent: String = c.query_row("SELECT status FROM agents WHERE id='a1'", [], |r| r.get(0)).unwrap();
        assert_eq!(agent, "idle");
        // A second terminal write must not overwrite the first.
        persist_terminal(&c, "r1", "failed", "late", None, None, None);
        let st: String = c.query_row("SELECT status FROM agent_runs WHERE id='r1'", [], |r| r.get(0)).unwrap();
        assert_eq!(st, "done");
    }

    #[test]
    fn startup_recovery_ends_orphaned_runs_and_frees_agents() {
        let c = run_db();
        recover_interrupted(&c);
        let (st, p): (String, String) = c.query_row("SELECT status, progress FROM agent_runs WHERE id='r1'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(st, "failed");
        assert!(p.starts_with("interrupted"));
        let agent: String = c.query_row("SELECT status FROM agents WHERE id='a1'", [], |r| r.get(0)).unwrap();
        assert_eq!(agent, "idle");
    }

    #[test]
    fn provider_falls_back_to_simulation_without_key() {
        let mut settings = HashMap::new();
        settings.insert("provider_mode".to_string(), "live".to_string());
        settings.insert("openai_api_key".to_string(), "".to_string());
        let p = provider_from_settings(&|k| settings.get(k).cloned());
        assert_eq!(p.kind(), "simulation");
    }

    #[test]
    fn provider_uses_live_when_key_configured() {
        let mut settings = HashMap::new();
        settings.insert("provider_mode".to_string(), "live".to_string());
        settings.insert("openai_api_key".to_string(), "sk-test".to_string());
        settings.insert("openai_model".to_string(), "gpt-4o-mini".to_string());
        let p = provider_from_settings(&|k| settings.get(k).cloned());
        assert_eq!(p.kind(), "live");
    }
}

/// Writes the terminal state of a run from Rust, so it does not depend on the window staying open.
/// `measured` is true only when the provider returned a usage block. No cost is ever computed:
/// a flat per-token rate would be an estimate presented as a number, so cost stays NULL.
pub fn persist_terminal(
    conn: &rusqlite::Connection,
    run_id: &str,
    status: &str,
    progress: &str,
    output: Option<&str>,
    tin: Option<i64>,
    tout: Option<i64>,
) {
    let _ = conn.execute(
        "UPDATE agent_runs SET status = ?1, output = COALESCE(?2, output), tokens_in = ?3, tokens_out = ?4, cost_estimate = NULL, cost_measured = 0, finished_at = ?5, progress = ?6 WHERE id = ?7 AND status = 'running'",
        rusqlite::params![status, output, tin, tout, crate::db::now(), progress, run_id],
    );
    let _ = conn.execute(
        "UPDATE agents SET status = 'idle' WHERE id = (SELECT agent_id FROM agent_runs WHERE id = ?1)",
        rusqlite::params![run_id],
    );
}

/// Startup recovery: a run still `running` belongs to a process that no longer exists.
pub fn recover_interrupted(conn: &rusqlite::Connection) {
    let _ = conn.execute(
        "UPDATE agent_runs SET status = 'failed', progress = 'interrupted: the app closed before this run finished', finished_at = ?1 WHERE status = 'running'",
        rusqlite::params![crate::db::now()],
    );
    let _ = conn.execute(
        "UPDATE agents SET status = 'idle' WHERE status = 'working' AND id NOT IN (SELECT agent_id FROM agent_runs WHERE status = 'running')",
        [],
    );
}

/// Runs an agent task in the background, emitting progress events to the frontend.
/// Autonomy level gates the outcome:
///  - level 0/1: run ends in `awaiting_approval` (a suggestion the director must approve)
///  - level 2/3: run completes directly as `done`
/// The terminal state is written here, before the event is emitted.
pub fn spawn_agent_run(
    app: tauri::AppHandle,
    run_id: String,
    agent_id: String,
    task_id: Option<String>,
    prompt: String,
    autonomy_level: i32,
    provider: Arc<dyn AgentProvider>,
) {
    use tauri::Manager;
    std::thread::spawn(move || {
        let emit = |status: &str, progress: &str, output: Option<String>, tin: Option<i64>, tout: Option<i64>| {
            let _ = app.emit(
                "agent://run-update",
                RunUpdate {
                    run_id: run_id.clone(),
                    agent_id: agent_id.clone(),
                    task_id: task_id.clone(),
                    status: status.into(),
                    progress: progress.into(),
                    output,
                    tokens_in: tin,
                    tokens_out: tout,
                    cost_estimate: None,
                    mode: provider.kind().into(),
                },
            );
        };

        // No canned progress: the only honest message while a provider call blocks is the wait itself.
        let started = std::time::Instant::now();
        emit("running", "Waiting for the provider...", None, None, None);

        let result = provider.complete(&prompt);
        let secs = started.elapsed().as_secs();
        let (status, progress, output, tin, tout) = match result {
            Ok(r) => {
                let status = if autonomy_level >= 2 { "done" } else { "awaiting_approval" };
                let progress = if status == "done" { format!("completed in {secs} s") } else { format!("waiting for director approval ({secs} s)") };
                (status, progress, Some(r.text), if r.measured { r.tokens_in } else { None }, if r.measured { r.tokens_out } else { None })
            }
            Err(e) => ("failed", e, None, None, None),
        };
        if let Ok(conn) = app.state::<crate::db::Db>().0.lock() {
            persist_terminal(&conn, &run_id, status, &progress, output.as_deref(), tin, tout);
        }
        emit(status, &progress, output, tin, tout);
    });
}
