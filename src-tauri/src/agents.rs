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
        let tokens_in = 400 + (seed % 900) as i64;
        let tokens_out = 250 + (seed % 700) as i64;
        Ok(ProviderResponse {
            text: format!(
                "[SIMULATED OUTPUT — no real model was called] {step}\n\nThis run used the built-in simulation provider. Configure a real provider in Settings to execute agent work with a live model."
            ),
            tokens_in: Some(tokens_in),
            tokens_out: Some(tokens_out),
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
        assert!(r.tokens_in.is_some());
        assert!(r.tokens_out.is_some());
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

/// Runs an agent task in the background, emitting progress events to the frontend.
/// Autonomy level gates the outcome:
///  - level 0/1: run ends in `awaiting_approval` (a suggestion the director must approve)
///  - level 2/3: run completes directly as `done`
pub fn spawn_agent_run(
    app: tauri::AppHandle,
    run_id: String,
    agent_id: String,
    task_id: Option<String>,
    prompt: String,
    autonomy_level: i32,
    provider: Arc<dyn AgentProvider>,
) {
    std::thread::spawn(move || {
        let emit = |status: &str, progress: &str, output: Option<String>, tin: Option<i64>, tout: Option<i64>, cost: Option<f64>| {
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
                    cost_estimate: cost,
                    mode: provider.kind().into(),
                },
            );
        };

        emit("running", "Agent picked up the task…", None, None, None, None);
        std::thread::sleep(std::time::Duration::from_millis(900));
        emit("running", "Reading project context…", None, None, None, None);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        emit("running", "Working…", None, None, None, None);
        std::thread::sleep(std::time::Duration::from_millis(1600));

        match provider.complete(&prompt) {
            Ok(result) => {
                let cost = match (result.tokens_in, result.tokens_out) {
                    (Some(i), Some(o)) => Some((i + o) as f64 * 0.00001),
                    _ => None,
                };
                let final_status = if autonomy_level >= 2 { "done" } else { "awaiting_approval" };
                emit(
                    final_status,
                    if final_status == "done" { "completed" } else { "waiting for director approval" },
                    Some(result.text),
                    result.tokens_in,
                    result.tokens_out,
                    cost,
                );
            }
            Err(e) => {
                emit("failed", &e, None, None, None, None);
            }
        }
    });
}