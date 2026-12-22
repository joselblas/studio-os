//! Workspace adapter: converts Studio OS domain models (AgentRun, Task, Agent)
//! into the Agent Workspace contract (AgentSession).
//!
//! This adapter lives in the runtime layer — it knows about SQLite, Tauri,
//! and Studio OS's internal models. The contract types remain pure.

use crate::models::{Agent, AgentRun, Task as ModelTask};
use crate::workspace_contract::*;
use uuid::Uuid;

/// Map Studio OS's AgentRun status to the contract's TaskStatus.
fn map_run_status(status: &str) -> TaskStatus {
    match status {
        "running" => TaskStatus::Running,
        "awaiting_approval" => TaskStatus::AwaitingApproval,
        "approved" => TaskStatus::Review,
        "rejected" => TaskStatus::Interrupted,
        "done" => TaskStatus::Done,
        "failed" => TaskStatus::Failed,
        _ => TaskStatus::Running,
    }
}

/// Map Studio OS's Task status to the contract's TaskStatus.
fn map_task_status(status: &str) -> TaskStatus {
    match status {
        "backlog" => TaskStatus::Backlog,
        "assigned" => TaskStatus::Assigned,
        "running" => TaskStatus::Running,
        "review" => TaskStatus::Review,
        "done" => TaskStatus::Done,
        _ => TaskStatus::Backlog,
    }
}

/// Map Studio OS priority to contract priority.
fn map_priority(priority: &str) -> Priority {
    match priority {
        "low" => Priority::Low,
        "high" => Priority::High,
        _ => Priority::Medium,
    }
}

/// Build timeline events from an AgentRun's progress and output.
/// Studio OS currently stores progress as a single string; we synthesize
/// a minimal timeline from real data without inventing events.
fn build_timeline(run: &AgentRun, task: &ModelTask) -> Vec<TimelineEvent> {
    let mut events = Vec::new();

    // Task started event (from run.started_at — real data)
    events.push(TimelineEvent {
        id: Uuid::new_v4().to_string(),
        event_type: TimelineEventType::TaskStarted,
        timestamp: run.started_at.clone(),
        summary: Some(format!("Agent started task: {}", task.title)),
        details: None,
        agent_id: Some(run.agent_id.clone()),
        task_id: Some(task.id.clone()),
        severity: Some(Severity::Info),
    });

    // Progress event if there's real progress text
    if !run.progress.is_empty() {
        events.push(TimelineEvent {
            id: Uuid::new_v4().to_string(),
            event_type: TimelineEventType::StatusChanged,
            timestamp: run.started_at.clone(),
            summary: Some(run.progress.clone()),
            details: None,
            agent_id: Some(run.agent_id.clone()),
            task_id: Some(task.id.clone()),
            severity: Some(Severity::Info),
        });
    }

    // Completion/failure event
    if let Some(finished_at) = &run.finished_at {
        let event_type = match run.status.as_str() {
            "done" | "approved" => TimelineEventType::TaskCompleted,
            "failed" => TimelineEventType::TaskFailed,
            "rejected" => TimelineEventType::TaskInterrupted,
            _ => TimelineEventType::StatusChanged,
        };
        events.push(TimelineEvent {
            id: Uuid::new_v4().to_string(),
            event_type,
            timestamp: finished_at.clone(),
            summary: Some(format!("Task {}", run.status)),
            details: None,
            agent_id: Some(run.agent_id.clone()),
            task_id: Some(task.id.clone()),
            severity: Some(if run.status == "failed" {
                Severity::Error
            } else {
                Severity::Info
            }),
        });
    }

    events
}

/// Build artifacts from an AgentRun's output.
/// The output is treated as a markdown/text artifact with provenance.
fn build_artifacts(run: &AgentRun, task: &ModelTask) -> Vec<Artifact> {
    if run.output.is_empty() {
        return vec![];
    }

    vec![Artifact {
        id: format!("artifact-{}", run.id),
        kind: ArtifactKind::Markdown,
        title: format!("Output: {}", task.title),
        description: Some(format!("Agent run output (mode: {})", run.mode)),
        created_at: run
            .finished_at
            .clone()
            .unwrap_or_else(|| run.started_at.clone()),
        created_by: run.agent_id.clone(),
        task_id: Some(task.id.clone()),
        source: Some(ArtifactSource {
            source_type: Some(ArtifactSourceType::AgentOutput),
            path: None,
            url: None,
            run_id: Some(run.id.clone()),
        }),
        content_ref: Some(ContentRef {
            ref_type: ContentRefType::Inline,
            value: run.output.clone(),
        }),
        mime_type: Some("text/markdown".to_string()),
        size_bytes: Some(run.output.len() as u64),
    }]
}

/// Build a session summary from real run data.
fn build_summary(run: &AgentRun, _task: &ModelTask) -> SessionSummary {
    let current_status = match run.status.as_str() {
        "running" => Some("Agent is currently working on this task".to_string()),
        "awaiting_approval" => Some("Waiting for user approval".to_string()),
        "done" | "approved" => Some("Task completed".to_string()),
        "failed" => Some("Task failed — see output for details".to_string()),
        _ => Some(format!("Status: {}", run.status)),
    };

    let what_remains = match run.status.as_str() {
        "running" => Some("Task is in progress".to_string()),
        "awaiting_approval" => Some("User response needed".to_string()),
        "done" | "approved" => Some("Nothing — task is complete".to_string()),
        "failed" => Some("Task needs attention or retry".to_string()),
        _ => None,
    };

    let final_outcome = if !run.output.is_empty() && (run.status == "done" || run.status == "approved") {
        Some("Task completed successfully. Output available in artifacts.".to_string())
    } else {
        None
    };

    SessionSummary {
        current_status,
        what_remains,
        key_decisions: None, // Studio OS doesn't track decisions yet
        tools_used: None,    // Studio OS doesn't track tools yet
        final_outcome,
    }
}

/// Convert a Studio OS AgentRun + Task + Agent into a contract AgentSession.
pub fn run_to_session(run: &AgentRun, task: &ModelTask, agent: &Agent) -> AgentSession {
    let status = map_run_status(&run.status);

    AgentSession {
        id: run.id.clone(),
        agent: AgentIdentity {
            id: agent.id.clone(),
            name: agent.name.clone(),
            role: agent.role.clone(),
            color: Some(agent.color.clone()),
            avatar: None,
        },
        task: Task {
            id: task.id.clone(),
            title: task.title.clone(),
            description: Some(task.description.clone()),
            status: map_task_status(&task.status),
            summary: None,
            agent_id: task.assigned_agent.clone(),
            project_id: Some(task.project_id.clone()),
            priority: Some(map_priority(&task.priority)),
            created_at: task.created_at.clone(),
            updated_at: None,
            completed_at: task.completed_at.clone(),
        },
        status,
        started_at: run.started_at.clone(),
        ended_at: run.finished_at.clone(),
        timeline: build_timeline(run, task),
        artifacts: build_artifacts(run, task),
        browser_sessions: vec![], // Studio OS doesn't have browser sessions yet
        approval_requests: vec![], // Studio OS doesn't have approval requests yet
        summary: Some(build_summary(run, task)),
        execution: None, // Studio OS doesn't track execution metadata yet
        recovery: Some(RecoveryState {
            can_resume: run.status == "failed" || run.status == "rejected",
            checkpoint: None,
            inspect_only: Some(true),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_agent() -> Agent {
        Agent {
            id: "agent-1".to_string(),
            name: "Scout".to_string(),
            role: "Research".to_string(),
            department: "design".to_string(),
            status: "idle".to_string(),
            autonomy_level: 1,
            provider: "simulation".to_string(),
            model: "studio-sim-v1".to_string(),
            color: "#8b5cf6".to_string(),
            created_at: "2024-01-01T00:00:00".to_string(),
            lead_of: None,
            avatar: None,
        }
    }

    fn sample_task() -> ModelTask {
        ModelTask {
            id: "task-1".to_string(),
            project_id: "proj-1".to_string(),
            title: "Research competitors".to_string(),
            description: "Analyze competitor products".to_string(),
            status: "running".to_string(),
            assigned_agent: Some("agent-1".to_string()),
            priority: "high".to_string(),
            due: None,
            created_at: "2024-01-15T10:00:00".to_string(),
            completed_at: None,
            is_sample: false,
        }
    }

    fn sample_run() -> AgentRun {
        AgentRun {
            id: "run-1".to_string(),
            agent_id: "agent-1".to_string(),
            task_id: Some("task-1".to_string()),
            project_id: Some("proj-1".to_string()),
            status: "running".to_string(),
            mode: "simulated".to_string(),
            started_at: "2024-01-15T10:00:00".to_string(),
            finished_at: None,
            tokens_in: Some(400),
            tokens_out: Some(250),
            cost_estimate: Some(0.001),
            cost_measured: false,
            output: "# Research Results\n\nFound 3 competitors...".to_string(),
            progress: "Gathering context".to_string(),
        }
    }

    #[test]
    fn test_run_to_session() {
        let session = run_to_session(&sample_run(), &sample_task(), &sample_agent());
        assert_eq!(session.id, "run-1");
        assert_eq!(session.agent.name, "Scout");
        assert_eq!(session.task.title, "Research competitors");
        assert_eq!(session.status, TaskStatus::Running);
        assert!(!session.timeline.is_empty());
        assert!(!session.artifacts.is_empty());
        assert!(session.summary.is_some());
    }

    #[test]
    fn test_completed_run_has_artifact() {
        let mut run = sample_run();
        run.status = "done".to_string();
        run.finished_at = Some("2024-01-15T11:00:00".to_string());
        let session = run_to_session(&run, &sample_task(), &sample_agent());
        assert_eq!(session.status, TaskStatus::Done);
        assert_eq!(session.artifacts.len(), 1);
        assert_eq!(session.artifacts[0].kind, ArtifactKind::Markdown);
    }

    #[test]
    fn test_failed_run_has_error_severity() {
        let mut run = sample_run();
        run.status = "failed".to_string();
        run.finished_at = Some("2024-01-15T11:00:00".to_string());
        let session = run_to_session(&run, &sample_task(), &sample_agent());
        let error_event = session
            .timeline
            .iter()
            .find(|e| e.event_type == TimelineEventType::TaskFailed);
        assert!(error_event.is_some());
        assert_eq!(error_event.unwrap().severity, Some(Severity::Error));
    }
}
