//! AI Core OS — Workspace Runtime (Rust implementation)
//!
//! Session aggregation, timeline projection, artifact registry.

use ai_core_contracts::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("Session not found: {0}")]
    SessionNotFound(String),
    #[error("Source error: {0}")]
    SourceError(String),
}

/// Session source — hosts implement this to provide sessions.
pub trait CoreSessionSource: Send + Sync {
    fn id(&self) -> &str;
    fn label(&self) -> &str;
    fn list_sessions(&self) -> Result<Vec<AgentSession>, WorkspaceError>;
    fn get_session(&self, session_id: &str) -> Result<Option<AgentSession>, WorkspaceError>;
}

/// Artifact source — hosts implement this to provide artifacts.
pub trait CoreArtifactSource: Send + Sync {
    fn list_artifacts(&self, session_id: &str) -> Result<Vec<Artifact>, WorkspaceError>;
    fn resolve_content(
        &self,
        artifact: &Artifact,
    ) -> Result<Option<ArtifactContent>, WorkspaceError>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactContent {
    pub kind: String, // "text" | "binary"
    pub data: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

/// Browser runtime — hosts implement this.
pub trait CoreBrowserRuntime: Send + Sync {
    fn get_sessions_by_activity(&self, activity_id: &str) -> Vec<BrowserState>;
    fn get_all_sessions(&self) -> HashMap<String, BrowserState>;
}

/// Persistence backend — hosts implement this.
pub trait CoreWorkspacePersistence: Send + Sync {
    fn save_layout(&self, project_id: &str, layout: &WorkspaceLayout) -> Result<(), WorkspaceError>;
    fn load_layout(&self, project_id: &str) -> Result<Option<WorkspaceLayout>, WorkspaceError>;
    fn save_snapshot(&self, project_id: &str, session: &AgentSession) -> Result<(), WorkspaceError>;
    fn load_snapshot(&self, project_id: &str, session_id: &str) -> Result<Option<AgentSession>, WorkspaceError>;
    fn list_snapshots(&self, project_id: &str) -> Result<Vec<String>, WorkspaceError>;
}

pub struct CoreWorkspaceRuntime {
    sources: RwLock<HashMap<String, Arc<dyn CoreSessionSource>>>,
    artifact_sources: RwLock<Vec<Arc<dyn CoreArtifactSource>>>,
    browser_runtime: RwLock<Option<Arc<dyn CoreBrowserRuntime>>>,
    persistences: RwLock<HashMap<String, Arc<dyn CoreWorkspacePersistence>>>,
}

impl CoreWorkspaceRuntime {
    pub fn new() -> Self {
        Self {
            sources: RwLock::new(HashMap::new()),
            artifact_sources: RwLock::new(Vec::new()),
            browser_runtime: RwLock::new(None),
            persistences: RwLock::new(HashMap::new()),
        }
    }

    pub fn register_source(&self, source: Arc<dyn CoreSessionSource>) {
        self.sources
            .write()
            .unwrap()
            .insert(source.id().to_string(), source);
    }

    pub fn register_artifact_source(&self, source: Arc<dyn CoreArtifactSource>) {
        self.artifact_sources.write().unwrap().push(source);
    }

    pub fn set_browser_runtime(&self, runtime: Arc<dyn CoreBrowserRuntime>) {
        *self.browser_runtime.write().unwrap() = Some(runtime);
    }

    pub fn register_persistence(&self, project_id: &str, persistence: Arc<dyn CoreWorkspacePersistence>) {
        self.persistences
            .write()
            .unwrap()
            .insert(project_id.to_string(), persistence);
    }

    fn get_persistence(&self, project_id: &str) -> Option<Arc<dyn CoreWorkspacePersistence>> {
        self.persistences.read().unwrap().get(project_id).cloned()
    }

    // Host callbacks may block on the host's event loop. Never hold a lock while
    // calling into a source, otherwise a registration on the host thread can deadlock.
    fn snapshot_sources(&self) -> Vec<Arc<dyn CoreSessionSource>> {
        self.sources.read().unwrap().values().cloned().collect()
    }

    fn snapshot_artifact_sources(&self) -> Vec<Arc<dyn CoreArtifactSource>> {
        self.artifact_sources.read().unwrap().clone()
    }

    pub fn get_sessions(&self) -> Result<Vec<AgentSession>, WorkspaceError> {
        let mut all = Vec::new();
        for source in self.snapshot_sources() {
            match source.list_sessions() {
                Ok(sessions) => all.extend(sessions),
                Err(e) => eprintln!("Source {} failed: {}", source.id(), e),
            }
        }
        // Sort by created_at descending
        all.sort_by(|a, b| b.task.created_at.cmp(&a.task.created_at));
        Ok(all)
    }

    pub fn get_session(&self, session_id: &str) -> Result<Option<AgentSession>, WorkspaceError> {
        for source in self.snapshot_sources() {
            if let Some(session) = source.get_session(session_id)? {
                return Ok(Some(session));
            }
        }
        Ok(None)
    }

    pub fn get_sessions_by_status(&self, status: TaskStatus) -> Result<Vec<AgentSession>, WorkspaceError> {
        let all = self.get_sessions()?;
        Ok(all.into_iter().filter(|s| s.status == status).collect())
    }

    pub fn get_sessions_by_agent(&self, agent_id: &str) -> Result<Vec<AgentSession>, WorkspaceError> {
        let all = self.get_sessions()?;
        Ok(all.into_iter().filter(|s| s.agent.id == agent_id).collect())
    }

    pub fn get_artifacts(&self, session_id: &str) -> Result<Vec<Artifact>, WorkspaceError> {
        let mut all = Vec::new();
        for source in self.snapshot_artifact_sources() {
            match source.list_artifacts(session_id) {
                Ok(artifacts) => all.extend(artifacts),
                Err(e) => eprintln!("Artifact source failed: {}", e),
            }
        }
        Ok(all)
    }

    pub fn get_artifact_by_id(&self, artifact_id: &str) -> Result<Option<Artifact>, WorkspaceError> {
        // Search across all sessions
        for source in self.snapshot_sources() {
            if let Ok(sessions) = source.list_sessions() {
                for session in sessions {
                    let artifacts = self.get_artifacts(&session.id)?;
                    if let Some(found) = artifacts.into_iter().find(|a| a.id == artifact_id) {
                        return Ok(Some(found));
                    }
                }
            }
        }
        Ok(None)
    }

    pub fn resolve_artifact_content(
        &self,
        artifact: &Artifact,
    ) -> Result<Option<ArtifactContent>, WorkspaceError> {
        for source in self.snapshot_artifact_sources() {
            if let Some(content) = source.resolve_content(artifact)? {
                return Ok(Some(content));
            }
        }
        Ok(None)
    }

    pub fn get_browser_sessions_for_activity(&self, activity_id: &str) -> Vec<BrowserState> {
        let runtime = self.browser_runtime.read().unwrap().clone();
        if let Some(runtime) = runtime {
            runtime.get_sessions_by_activity(activity_id)
        } else {
            vec![]
        }
    }

    pub fn get_all_browser_sessions(&self) -> HashMap<String, BrowserState> {
        let runtime = self.browser_runtime.read().unwrap().clone();
        if let Some(runtime) = runtime {
            runtime.get_all_sessions()
        } else {
            HashMap::new()
        }
    }

    // Persistence
    pub fn save_layout(&self, project_id: &str, layout: &WorkspaceLayout) -> Result<(), WorkspaceError> {
        if let Some(p) = self.get_persistence(project_id) {
            p.save_layout(project_id, layout)?;
        }
        Ok(())
    }

    pub fn load_layout(&self, project_id: &str) -> Result<Option<WorkspaceLayout>, WorkspaceError> {
        if let Some(p) = self.get_persistence(project_id) {
            p.load_layout(project_id)
        } else {
            Ok(None)
        }
    }

    pub fn save_snapshot(&self, project_id: &str, session: &AgentSession) -> Result<(), WorkspaceError> {
        if let Some(p) = self.get_persistence(project_id) {
            p.save_snapshot(project_id, session)?;
        }
        Ok(())
    }

    pub fn load_snapshot(&self, project_id: &str, session_id: &str) -> Result<Option<AgentSession>, WorkspaceError> {
        if let Some(p) = self.get_persistence(project_id) {
            p.load_snapshot(project_id, session_id)
        } else {
            Ok(None)
        }
    }

    pub fn list_snapshots(&self, project_id: &str) -> Result<Vec<String>, WorkspaceError> {
        if let Some(p) = self.get_persistence(project_id) {
            p.list_snapshots(project_id)
        } else {
            Ok(vec![])
        }
    }
}

impl Default for CoreWorkspaceRuntime {
    fn default() -> Self {
        Self::new()
    }
}

// ─── Timeline Projection ───────────────────────────────────────────────────

pub fn stable_event_id(session_id: &str, event_type: &str, index: usize) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    session_id.hash(&mut hasher);
    event_type.hash(&mut hasher);
    index.hash(&mut hasher);
    format!("{}:{:016x}", session_id, hasher.finish())
}

pub fn project_timeline(
    session_id: &str,
    events: &[HashMap<String, serde_json::Value>],
    agent_id: Option<&str>,
) -> Vec<TimelineEvent> {
    events
        .iter()
        .enumerate()
        .map(|(index, event)| {
            let event_type_str = event
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("status_changed");
            let timestamp = event
                .get("timestamp")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let summary = event.get("summary").and_then(|v| v.as_str()).map(|s| s.to_string());
            let severity_str = event.get("severity").and_then(|v| v.as_str()).unwrap_or("info");

            TimelineEvent {
                id: stable_event_id(session_id, event_type_str, index + 1),
                event_type: parse_event_type(event_type_str),
                timestamp: timestamp.to_string(),
                summary,
                details: Some(event.clone()),
                agent_id: agent_id.map(|s| s.to_string()),
                task_id: Some(session_id.to_string()),
                severity: Some(parse_severity(severity_str)),
            }
        })
        .collect()
}

fn parse_event_type(s: &str) -> TimelineEventType {
    match s {
        "task_started" => TimelineEventType::TaskStarted,
        "task_completed" => TimelineEventType::TaskCompleted,
        "task_failed" => TimelineEventType::TaskFailed,
        "task_interrupted" => TimelineEventType::TaskInterrupted,
        "status_changed" => TimelineEventType::StatusChanged,
        "tool_called" => TimelineEventType::ToolCalled,
        "tool_result" => TimelineEventType::ToolResult,
        "artifact_created" => TimelineEventType::ArtifactCreated,
        "artifact_updated" => TimelineEventType::ArtifactUpdated,
        "browser_opened" => TimelineEventType::BrowserOpened,
        "browser_navigated" => TimelineEventType::BrowserNavigated,
        "browser_closed" => TimelineEventType::BrowserClosed,
        "page_extracted" => TimelineEventType::PageExtracted,
        "document_opened" => TimelineEventType::DocumentOpened,
        "document_generated" => TimelineEventType::DocumentGenerated,
        "approval_requested" => TimelineEventType::ApprovalRequested,
        "approval_granted" => TimelineEventType::ApprovalGranted,
        "approval_denied" => TimelineEventType::ApprovalDenied,
        "user_message" => TimelineEventType::UserMessage,
        "agent_message" => TimelineEventType::AgentMessage,
        "error" => TimelineEventType::Error,
        "recovery_attempt" => TimelineEventType::RecoveryAttempt,
        "milestone" => TimelineEventType::Milestone,
        _ => TimelineEventType::StatusChanged,
    }
}

fn parse_severity(s: &str) -> Severity {
    match s {
        "warning" => Severity::Warning,
        "error" => Severity::Error,
        _ => Severity::Info,
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stable_event_id() {
        let id1 = stable_event_id("session-1", "task_started", 1);
        let id2 = stable_event_id("session-1", "task_started", 1);
        let id3 = stable_event_id("session-1", "task_started", 2);
        assert_eq!(id1, id2);
        assert_ne!(id1, id3);
    }

    #[test]
    fn test_parse_event_type() {
        assert_eq!(parse_event_type("task_started"), TimelineEventType::TaskStarted);
        assert_eq!(parse_event_type("unknown"), TimelineEventType::StatusChanged);
    }

    #[test]
    fn test_workspace_runtime_new() {
        let runtime = CoreWorkspaceRuntime::new();
        assert!(runtime.get_sessions().is_ok());
    }
}
