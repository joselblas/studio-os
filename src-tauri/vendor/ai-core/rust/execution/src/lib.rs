//! AI Core OS — Execution Runtime (Rust implementation)
//!
//! Single canonical implementation of execution orchestration.
//! TypeScript and Python bindings call into this crate.

use ai_core_contracts::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use thiserror::Error;

// ─── Types ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoreExecutionEventType {
    Status,
    Text,
    Tool,
    Init,
    Usage,
    Result,
    Error,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreToolInfo {
    pub name: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreInitInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(rename = "sessionId", alias = "session_id", skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(rename = "providerId", alias = "provider_id", skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreResultInfo {
    pub text: String,
    #[serde(rename = "isError", alias = "is_error", skip_serializing_if = "Option::is_none")]
    pub is_error: Option<bool>,
    #[serde(rename = "sessionId", alias = "session_id", skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreErrorInfo {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recoverable: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreExecutionEvent {
    #[serde(rename = "type")]
    pub event_type: CoreExecutionEventType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<CoreToolInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub init: Option<CoreInitInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<CoreUsageMetrics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<CoreResultInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CoreErrorInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<HashMap<String, serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreUsageMetric<T> {
    pub value: Option<T>,
    pub kind: CostKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreUsageMetrics {
    #[serde(rename = "inputTokens", default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<CoreUsageMetric<u64>>,
    #[serde(rename = "outputTokens", default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<CoreUsageMetric<u64>>,
    #[serde(rename = "costUsd", default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<CoreUsageMetric<f64>>,
    #[serde(rename = "durationMs", default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<CoreUsageMetric<u64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoreExecutionStatus {
    Queued,
    Running,
    Succeeded,
    Partial,
    Incomplete,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreExecutionRequest {
    #[serde(rename = "runId")]
    pub run_id: String,
    #[serde(rename = "providerId")]
    pub provider_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub prompt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(rename = "inputPaths", skip_serializing_if = "Option::is_none")]
    pub input_paths: Option<Vec<String>>,
    #[serde(rename = "timeoutMs", skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(rename = "maxBudgetUsd", skip_serializing_if = "Option::is_none")]
    pub max_budget_usd: Option<f64>,
    #[serde(rename = "resumeSessionId", skip_serializing_if = "Option::is_none")]
    pub resume_session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<HashMap<String, serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreExecutionResult {
    #[serde(rename = "runId")]
    pub run_id: String,
    pub status: CoreExecutionStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<CoreUsageMetrics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CoreErrorInfo>,
    #[serde(rename = "sessionId", skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(rename = "startedAt")]
    pub started_at: String,
    #[serde(rename = "endedAt", skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
}

#[derive(Debug, Error)]
pub enum ExecutionError {
    #[error("Provider not found: {0}")]
    ProviderNotFound(String),
    #[error("Provider cannot run: {0}")]
    ProviderCannotRun(String),
    #[error("Execution already running: {0}")]
    AlreadyRunning(String),
    #[error("Execution not found: {0}")]
    NotFound(String),
    #[error("Execution error: {0}")]
    ExecutionFailed(String),
}

// ─── Provider Adapter Trait ────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderDetectResult {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanRunResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Provider adapter — implemented by hosts for each execution backend.
/// Simplified synchronous interface for the Rust core.
pub trait CoreProviderAdapter: Send + Sync {
    fn id(&self) -> &str;
    fn label(&self) -> &str;

    fn detect(&self) -> Result<ProviderDetectResult, ExecutionError>;

    fn can_run(&self, request: &CoreExecutionRequest) -> CanRunResult;

    /// Start execution synchronously. Returns the final result.
    /// Hosts implement this to invoke their specific execution backend.
    fn start(&self, request: &CoreExecutionRequest) -> Result<CoreExecutionResult, ExecutionError>;

    /// Ask the backend to stop a running request. Must not block.
    fn cancel(&self, _run_id: &str) {}
}

// ─── Core Execution Runtime ────────────────────────────────────────────────

#[derive(Clone)]
struct RunningExecution {
    request: CoreExecutionRequest,
    status: CoreExecutionStatus,
    result: Option<CoreExecutionResult>,
}

pub struct CoreExecutionRuntime {
    adapters: RwLock<HashMap<String, Arc<dyn CoreProviderAdapter>>>,
    running: RwLock<HashMap<String, RunningExecution>>,
    completed: RwLock<HashMap<String, CoreExecutionResult>>,
    listeners: RwLock<Vec<Arc<dyn Fn(&str, &CoreExecutionEvent, Option<&CoreExecutionResult>) + Send + Sync>>>,
}

impl CoreExecutionRuntime {
    pub fn new() -> Self {
        Self {
            adapters: RwLock::new(HashMap::new()),
            running: RwLock::new(HashMap::new()),
            completed: RwLock::new(HashMap::new()),
            listeners: RwLock::new(Vec::new()),
        }
    }

    pub fn register_provider(&self, adapter: Arc<dyn CoreProviderAdapter>) {
        self.adapters
            .write()
            .unwrap()
            .insert(adapter.id().to_string(), adapter);
    }

    pub fn list_providers(&self) -> Vec<String> {
        self.adapters.read().unwrap().keys().cloned().collect()
    }

    pub fn get_provider(&self, id: &str) -> Option<Arc<dyn CoreProviderAdapter>> {
        self.adapters.read().unwrap().get(id).cloned()
    }

    /// Execute a request synchronously. Returns the result.
    pub fn execute(&self, request: CoreExecutionRequest) -> Result<CoreExecutionResult, ExecutionError> {
        let adapter = self
            .adapters
            .read()
            .unwrap()
            .get(&request.provider_id)
            .cloned()
            .ok_or_else(|| ExecutionError::ProviderNotFound(request.provider_id.clone()))?;

        let can_run = adapter.can_run(&request);
        if !can_run.ok {
            return Err(ExecutionError::ProviderCannotRun(
                can_run.reason.unwrap_or_else(|| "unknown".to_string()),
            ));
        }

        // Check for duplicate
        {
            let running = self.running.read().unwrap();
            if running.contains_key(&request.run_id) {
                return Err(ExecutionError::AlreadyRunning(request.run_id.clone()));
            }
        }

        let run_id = request.run_id.clone();
        let started_at = chrono::Utc::now().to_rfc3339();

        // Register as running
        {
            let mut running = self.running.write().unwrap();
            running.insert(
                run_id.clone(),
                RunningExecution {
                    request: request.clone(),
                    status: CoreExecutionStatus::Running,
                    result: None,
                },
            );
        }

        // Emit start event
        self.emit(
            &run_id,
            CoreExecutionEvent {
                event_type: CoreExecutionEventType::Status,
                text: Some("Starting execution...".to_string()),
                tool: None,
                init: None,
                usage: None,
                result: None,
                error: None,
                metadata: None,
            },
            None,
        );

        // Execute via adapter
        let outcome = adapter.start(&request);

        // A cancel() during start() already recorded the final result. Keep it.
        let was_cancelled = !self.running.read().unwrap().contains_key(&run_id);
        if was_cancelled {
            if let Some(done) = self.completed.read().unwrap().get(&run_id).cloned() {
                return Ok(done);
            }
        }

        let result = match outcome {
            Ok(mut result) => {
                result.started_at = started_at;
                result.ended_at = Some(chrono::Utc::now().to_rfc3339());
                result
            }
            Err(e) => CoreExecutionResult {
                run_id: run_id.clone(),
                status: CoreExecutionStatus::Failed,
                output: None,
                usage: None,
                error: Some(CoreErrorInfo {
                    message: e.to_string(),
                    recoverable: Some(true),
                }),
                session_id: None,
                started_at: started_at.clone(),
                ended_at: Some(chrono::Utc::now().to_rfc3339()),
            },
        };

        // Update state
        {
            let mut running = self.running.write().unwrap();
            if let Some(exec) = running.get_mut(&run_id) {
                exec.status = result.status;
                exec.result = Some(result.clone());
            }
            running.remove(&run_id);
        }
        self.completed.write().unwrap().insert(run_id.clone(), result.clone());

        // Terminal event. Providers publish their own result/error events while they
        // run (with host metadata), so the lifecycle closes with a status event that
        // carries the final result, same as the TypeScript runtime.
        self.emit(
            &run_id,
            CoreExecutionEvent {
                event_type: CoreExecutionEventType::Status,
                text: Some(format!("Finished ({})", status_label(result.status))),
                tool: None,
                init: None,
                usage: None,
                result: None,
                error: result.error.clone(),
                metadata: None,
            },
            Some(&result),
        );

        Ok(result)
    }

    pub fn cancel(&self, run_id: &str) -> bool {
        let adapter = {
            let running = self.running.read().unwrap();
            running
                .get(run_id)
                .and_then(|r| self.adapters.read().unwrap().get(&r.request.provider_id).cloned())
        };
        if let Some(adapter) = adapter {
            adapter.cancel(run_id);
        }
        let mut running = self.running.write().unwrap();
        if let Some(exec) = running.get_mut(run_id) {
            exec.status = CoreExecutionStatus::Cancelled;
            let result = CoreExecutionResult {
                run_id: run_id.to_string(),
                status: CoreExecutionStatus::Cancelled,
                output: None,
                usage: None,
                error: None,
                session_id: None,
                started_at: chrono::Utc::now().to_rfc3339(),
                ended_at: Some(chrono::Utc::now().to_rfc3339()),
            };
            exec.result = Some(result.clone());
            self.completed.write().unwrap().insert(run_id.to_string(), result.clone());
            running.remove(run_id);
            drop(running);
            self.emit(
                run_id,
                CoreExecutionEvent {
                    event_type: CoreExecutionEventType::Cancelled,
                    text: None,
                    tool: None,
                    init: None,
                    usage: None,
                    result: None,
                    error: None,
                    metadata: None,
                },
                Some(&result),
            );
            true
        } else {
            false
        }
    }

    pub fn get_status(&self, run_id: &str) -> Option<CoreExecutionStatus> {
        self.running
            .read()
            .unwrap()
            .get(run_id)
            .map(|r| r.status)
            .or_else(|| self.completed.read().unwrap().get(run_id).map(|r| r.status))
    }

    pub fn get_result(&self, run_id: &str) -> Option<CoreExecutionResult> {
        self.running
            .read()
            .unwrap()
            .get(run_id)
            .and_then(|r| r.result.clone())
            .or_else(|| self.completed.read().unwrap().get(run_id).cloned())
    }

    pub fn get_running_ids(&self) -> Vec<String> {
        self.running.read().unwrap().keys().cloned().collect()
    }

    pub fn on_event(
        &self,
        callback: Arc<dyn Fn(&str, &CoreExecutionEvent, Option<&CoreExecutionResult>) + Send + Sync>,
    ) {
        self.listeners.write().unwrap().push(callback);
    }

    /// Publish an event produced while a provider runs (text, tool, usage...).
    pub fn emit_event(&self, run_id: &str, event: CoreExecutionEvent) {
        self.emit(run_id, event, None);
    }

    fn emit(&self, run_id: &str, event: CoreExecutionEvent, result: Option<&CoreExecutionResult>) {
        let listeners = self.listeners.read().unwrap().clone();
        for callback in listeners.iter() {
            callback(run_id, &event, result);
        }
    }

    pub fn shutdown(&self) {
        let ids = self.get_running_ids();
        for id in ids {
            self.cancel(&id);
        }
    }
}

impl Default for CoreExecutionRuntime {
    fn default() -> Self {
        Self::new()
    }
}

fn status_label(status: CoreExecutionStatus) -> &'static str {
    match status {
        CoreExecutionStatus::Queued => "queued",
        CoreExecutionStatus::Running => "running",
        CoreExecutionStatus::Succeeded => "succeeded",
        CoreExecutionStatus::Partial => "partial",
        CoreExecutionStatus::Incomplete => "incomplete",
        CoreExecutionStatus::Failed => "failed",
        CoreExecutionStatus::Cancelled => "cancelled",
    }
}

// ─── Event Mapping ─────────────────────────────────────────────────────────

pub fn map_core_event_to_timeline_type(event: &CoreExecutionEvent) -> TimelineEventType {
    match event.event_type {
        CoreExecutionEventType::Status => TimelineEventType::StatusChanged,
        CoreExecutionEventType::Text => TimelineEventType::AgentMessage,
        CoreExecutionEventType::Tool => TimelineEventType::ToolCalled,
        CoreExecutionEventType::Init => TimelineEventType::TaskStarted,
        CoreExecutionEventType::Usage => TimelineEventType::StatusChanged,
        CoreExecutionEventType::Result => {
            if event.result.as_ref().and_then(|r| r.is_error).unwrap_or(false) {
                TimelineEventType::TaskFailed
            } else {
                TimelineEventType::TaskCompleted
            }
        }
        CoreExecutionEventType::Error => TimelineEventType::Error,
        CoreExecutionEventType::Cancelled => TimelineEventType::TaskInterrupted,
    }
}

pub fn core_usage_to_execution_metadata(
    usage: Option<&CoreUsageMetrics>,
    provider_id: &str,
    model: Option<&str>,
    is_mock: bool,
) -> Option<ExecutionMetadata> {
    let usage = usage?;
    Some(ExecutionMetadata {
        mode: Some(if is_mock { ExecutionMode::Simulated } else { ExecutionMode::Live }),
        provider_id: Some(provider_id.to_string()),
        model: model.map(|s| s.to_string()),
        tokens_in: usage.input_tokens.as_ref().and_then(|m| m.value),
        tokens_out: usage.output_tokens.as_ref().and_then(|m| m.value),
        cost_usd: usage.cost_usd.as_ref().and_then(|m| m.value),
        cost_kind: usage.cost_usd.as_ref().map(|m| m.kind),
        duration_ms: usage.duration_ms.as_ref().and_then(|m| m.value),
        turns: None,
    })
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    struct MockAdapter;

    impl CoreProviderAdapter for MockAdapter {
        fn id(&self) -> &str { "mock" }
        fn label(&self) -> &str { "Mock Provider" }

        fn detect(&self) -> Result<ProviderDetectResult, ExecutionError> {
            Ok(ProviderDetectResult {
                available: true,
                path: Some("/mock".to_string()),
                version: Some("1.0.0".to_string()),
            })
        }

        fn can_run(&self, _request: &CoreExecutionRequest) -> CanRunResult {
            CanRunResult { ok: true, reason: None }
        }

        fn start(&self, request: &CoreExecutionRequest) -> Result<CoreExecutionResult, ExecutionError> {
            Ok(CoreExecutionResult {
                run_id: request.run_id.clone(),
                status: CoreExecutionStatus::Succeeded,
                output: Some("Mock output".to_string()),
                usage: None,
                error: None,
                session_id: Some("mock-session".to_string()),
                started_at: String::new(),
                ended_at: None,
            })
        }
    }

    fn make_request() -> CoreExecutionRequest {
        CoreExecutionRequest {
            run_id: "run-1".to_string(),
            provider_id: "mock".to_string(),
            model: Some("test-model".to_string()),
            prompt: "Test prompt".to_string(),
            cwd: None,
            input_paths: None,
            timeout_ms: None,
            max_budget_usd: None,
            resume_session_id: None,
            context: None,
        }
    }

    #[test]
    fn test_execute_success() {
        let runtime = CoreExecutionRuntime::new();
        runtime.register_provider(Arc::new(MockAdapter));

        let result = runtime.execute(make_request()).unwrap();
        assert_eq!(result.status, CoreExecutionStatus::Succeeded);
        assert_eq!(result.output, Some("Mock output".to_string()));
    }

    #[test]
    fn test_provider_not_found() {
        let runtime = CoreExecutionRuntime::new();
        let result = runtime.execute(make_request());
        assert!(matches!(result, Err(ExecutionError::ProviderNotFound(_))));
    }

    #[test]
    fn test_get_result_after_execute() {
        let runtime = CoreExecutionRuntime::new();
        runtime.register_provider(Arc::new(MockAdapter));

        runtime.execute(make_request()).unwrap();
        let result = runtime.get_result("run-1");
        assert!(result.is_some());
        assert_eq!(result.unwrap().status, CoreExecutionStatus::Succeeded);
    }

    #[test]
    fn test_event_mapping() {
        let event = CoreExecutionEvent {
            event_type: CoreExecutionEventType::Text,
            text: Some("Hello".to_string()),
            tool: None,
            init: None,
            usage: None,
            result: None,
            error: None,
            metadata: None,
        };
        assert_eq!(map_core_event_to_timeline_type(&event), TimelineEventType::AgentMessage);
    }

    #[test]
    fn test_result_event_mapping() {
        let event = CoreExecutionEvent {
            event_type: CoreExecutionEventType::Result,
            text: None,
            tool: None,
            init: None,
            usage: None,
            result: Some(CoreResultInfo {
                text: "Done".to_string(),
                is_error: Some(false),
                session_id: None,
            }),
            error: None,
            metadata: None,
        };
        assert_eq!(map_core_event_to_timeline_type(&event), TimelineEventType::TaskCompleted);
    }

    #[test]
    fn test_error_event_mapping() {
        let event = CoreExecutionEvent {
            event_type: CoreExecutionEventType::Error,
            text: None,
            tool: None,
            init: None,
            usage: None,
            result: None,
            error: Some(CoreErrorInfo {
                message: "Failed".to_string(),
                recoverable: Some(true),
            }),
            metadata: None,
        };
        assert_eq!(map_core_event_to_timeline_type(&event), TimelineEventType::Error);
    }

    struct BlockingAdapter {
        release: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
        cancelled: std::sync::atomic::AtomicBool,
    }

    impl CoreProviderAdapter for BlockingAdapter {
        fn id(&self) -> &str { "mock" }
        fn label(&self) -> &str { "Blocking" }
        fn detect(&self) -> Result<ProviderDetectResult, ExecutionError> {
            Ok(ProviderDetectResult { available: true, path: None, version: None })
        }
        fn can_run(&self, _r: &CoreExecutionRequest) -> CanRunResult {
            CanRunResult { ok: true, reason: None }
        }
        fn start(&self, request: &CoreExecutionRequest) -> Result<CoreExecutionResult, ExecutionError> {
            let _ = self.release.lock().unwrap().recv();
            Ok(CoreExecutionResult {
                run_id: request.run_id.clone(),
                status: CoreExecutionStatus::Succeeded,
                output: Some("late".to_string()),
                usage: None,
                error: None,
                session_id: None,
                started_at: String::new(),
                ended_at: None,
            })
        }
        fn cancel(&self, _run_id: &str) {
            self.cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[test]
    fn test_cancel_during_start_keeps_cancelled_result() {
        let (tx, rx) = std::sync::mpsc::channel();
        let adapter = Arc::new(BlockingAdapter {
            release: std::sync::Mutex::new(rx),
            cancelled: std::sync::atomic::AtomicBool::new(false),
        });
        let runtime = Arc::new(CoreExecutionRuntime::new());
        runtime.register_provider(adapter.clone());

        let worker = {
            let runtime = runtime.clone();
            std::thread::spawn(move || runtime.execute(make_request()).unwrap())
        };
        while runtime.get_running_ids().is_empty() {
            std::thread::yield_now();
        }
        assert!(runtime.cancel("run-1"));
        assert!(adapter.cancelled.load(std::sync::atomic::Ordering::SeqCst));
        tx.send(()).unwrap();

        let result = worker.join().unwrap();
        assert_eq!(result.status, CoreExecutionStatus::Cancelled);
        assert_eq!(runtime.get_status("run-1"), Some(CoreExecutionStatus::Cancelled));
    }

    #[test]
    fn test_partial_usage_roundtrip() {
        let json = r#"{"type":"usage","usage":{"inputTokens":{"value":10,"kind":"reported"}}}"#;
        let event: CoreExecutionEvent = serde_json::from_str(json).unwrap();
        let back = serde_json::to_value(&event).unwrap();
        assert!(back["usage"].get("outputTokens").is_none());
        assert_eq!(back["usage"]["inputTokens"]["value"], 10);
    }

    #[test]
    fn test_event_accepts_camel_and_snake_session_id() {
        let camel: CoreResultInfo = serde_json::from_str(r#"{"text":"x","isError":true,"sessionId":"s"}"#).unwrap();
        let snake: CoreResultInfo = serde_json::from_str(r#"{"text":"x","is_error":true,"session_id":"s"}"#).unwrap();
        assert_eq!(camel.session_id, snake.session_id);
        assert_eq!(camel.is_error, Some(true));
    }
}
