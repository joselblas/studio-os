//! Agent Workspace Contract — Rust types
//! Generated from contract/v1/agent-workspace.schema.json
//! Version: 1.0.0
//!
//! Framework-independent. These types can be consumed by:
//! - Studio OS Tauri backend (current)
//! - Criterio future Rust migration (planned)
//! - Any Rust application needing the Agent Workspace contract
//!
//! Serialization: JSON via serde. Deserialization validates against the schema.

use serde::{Deserialize, Serialize};

pub const CONTRACT_VERSION: &str = "1.0.0";

// ─── Agent Identity ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentIdentity {
    pub id: String,
    pub name: String,
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
}

// ─── Task ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Backlog,
    Assigned,
    Running,
    WaitingInput,
    AwaitingApproval,
    Review,
    Done,
    Failed,
    Interrupted,
    Resumable,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub status: TaskStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    Medium,
    High,
}

// ─── Timeline Events ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TimelineEventType {
    TaskStarted,
    TaskCompleted,
    TaskFailed,
    TaskInterrupted,
    StatusChanged,
    ToolCalled,
    ToolResult,
    ArtifactCreated,
    ArtifactUpdated,
    BrowserOpened,
    BrowserNavigated,
    BrowserClosed,
    PageExtracted,
    DocumentOpened,
    DocumentGenerated,
    ApprovalRequested,
    ApprovalGranted,
    ApprovalDenied,
    UserMessage,
    AgentMessage,
    Error,
    RecoveryAttempt,
    Milestone,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimelineEvent {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: TimelineEventType,
    pub timestamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
}

// ─── Artifacts ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ArtifactKind {
    Markdown,
    Text,
    Html,
    Pdf,
    Image,
    Code,
    Diff,
    Json,
    Csv,
    Table,
    Chart,
    Binary,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactSourceType {
    AgentOutput,
    File,
    BrowserCapture,
    UserUpload,
    Generated,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ArtifactSource {
    #[serde(rename = "type")]
    pub source_type: ArtifactSourceType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ContentRefType {
    Inline,
    FilePath,
    BlobUrl,
    DataUrl,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ContentRef {
    #[serde(rename = "type")]
    pub ref_type: ContentRefType,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Artifact {
    pub id: String,
    pub kind: ArtifactKind,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub created_at: String,
    pub created_by: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<ArtifactSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_ref: Option<ContentRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<i64>,
}

// ─── Browser ───────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum BrowserIsolation {
    Ephemeral,
    #[serde(rename = "user-authorized")]
    UserAuthorized,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BrowserState {
    pub session_id: String,
    pub url: String,
    pub title: String,
    pub loading: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_go_back: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_go_forward: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isolation: Option<BrowserIsolation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum NavigationAction {
    Navigate,
    Back,
    Forward,
    Reload,
    Open,
    Close,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NavigationEvent {
    pub session_id: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub timestamp: String,
    pub action: NavigationAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExtractedPage {
    pub url: String,
    pub title: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structured: Option<ExtractedStructure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extracted_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExtractedStructure {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headings: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links: Option<Vec<ExtractedLink>>,
    #[serde(rename = "metaDescription", skip_serializing_if = "Option::is_none")]
    pub meta_description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExtractedLink {
    pub text: String,
    pub href: String,
}

// ─── Approvals ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalStatus {
    Pending,
    Granted,
    Denied,
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ApprovalRequest {
    pub id: String,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub status: ApprovalStatus,
    pub requested_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub responded_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk_level: Option<RiskLevel>,
}

// ─── Agent Session ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionSummary {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub what_remains: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_decisions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools_used: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_outcome: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecoveryState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_resume: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_safe_state: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentSession {
    pub id: String,
    pub agent: AgentIdentity,
    pub task: Task,
    pub status: TaskStatus,
    pub started_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
    pub timeline: Vec<TimelineEvent>,
    pub artifacts: Vec<Artifact>,
    pub browser_sessions: Vec<BrowserState>,
    pub approval_requests: Vec<ApprovalRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<SessionSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery: Option<RecoveryState>,
}

// ─── Workspace Layout & Snapshot ───────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceTab {
    Output,
    Browser,
    Timeline,
    Artifacts,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceLayout {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar_open: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar_width: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<WorkspaceTab>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_artifact_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_browser_session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_screen: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkspaceSnapshot {
    pub version: String,
    pub session: AgentSession,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<WorkspaceLayout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captured_at: Option<String>,
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_contract_version() {
        assert_eq!(CONTRACT_VERSION, "1.0.0");
    }

    #[test]
    fn test_agent_identity_serialization() {
        let agent = AgentIdentity {
            id: "agent-1".to_string(),
            name: "Scout".to_string(),
            role: "Research".to_string(),
            color: Some("#3b82f6".to_string()),
            avatar: None,
        };
        let json = serde_json::to_string(&agent).unwrap();
        assert!(json.contains("\"id\":\"agent-1\""));
        assert!(json.contains("\"name\":\"Scout\""));
        assert!(!json.contains("avatar")); // None fields are skipped
    }

    #[test]
    fn test_task_status_serialization() {
        let status = TaskStatus::AwaitingApproval;
        let json = serde_json::to_string(&status).unwrap();
        assert_eq!(json, "\"awaiting_approval\"");
    }

    #[test]
    fn test_artifact_kind_serialization() {
        let kind = ArtifactKind::Markdown;
        let json = serde_json::to_string(&kind).unwrap();
        assert_eq!(json, "\"markdown\"");
    }

    #[test]
    fn test_browser_isolation_serialization() {
        let iso = BrowserIsolation::UserAuthorized;
        let json = serde_json::to_string(&iso).unwrap();
        assert_eq!(json, "\"user-authorized\"");
    }

    #[test]
    fn test_timeline_event_deserialization() {
        let json = r#"{
            "id": "evt-1",
            "type": "task_started",
            "timestamp": "2024-01-15T10:00:00Z",
            "summary": "Task started",
            "severity": "info"
        }"#;
        let event: TimelineEvent = serde_json::from_str(json).unwrap();
        assert_eq!(event.id, "evt-1");
        assert_eq!(event.event_type, TimelineEventType::TaskStarted);
        assert_eq!(event.severity, Some(Severity::Info));
    }

    #[test]
    fn test_full_session_roundtrip() {
        let session = AgentSession {
            id: "session-1".to_string(),
            agent: AgentIdentity {
                id: "agent-1".to_string(),
                name: "Scout".to_string(),
                role: "Research".to_string(),
                color: None,
                avatar: None,
            },
            task: Task {
                id: "task-1".to_string(),
                title: "Research competitors".to_string(),
                description: None,
                status: TaskStatus::Running,
                summary: None,
                agent_id: Some("agent-1".to_string()),
                project_id: None,
                priority: Some(Priority::High),
                created_at: "2024-01-15T10:00:00Z".to_string(),
                updated_at: None,
                completed_at: None,
            },
            status: TaskStatus::Running,
            started_at: "2024-01-15T10:00:00Z".to_string(),
            ended_at: None,
            timeline: vec![],
            artifacts: vec![],
            browser_sessions: vec![],
            approval_requests: vec![],
            summary: None,
            recovery: None,
        };
        let json = serde_json::to_string(&session).unwrap();
        let restored: AgentSession = serde_json::from_str(&json).unwrap();
        assert_eq!(session, restored);
    }
}
