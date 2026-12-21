/**
 * Agent Workspace Contract — TypeScript types
 * Generated from contract/v1/agent-workspace.schema.json
 * Version: 1.0.0
 *
 * Framework-independent. No React, Electron, Tauri, or Node imports.
 * These types can be consumed by any frontend backend.
 */

// ─── Agent Identity ────────────────────────────────────────────────────────

export interface AgentIdentity {
  id: string;
  name: string;
  role: string;
  color?: string;
  avatar?: string;
}

// ─── Task ──────────────────────────────────────────────────────────────────

export type TaskStatus =
  | "backlog"
  | "assigned"
  | "running"
  | "waiting_input"
  | "awaiting_approval"
  | "review"
  | "done"
  | "failed"
  | "interrupted"
  | "resumable";

export interface Task {
  id: string;
  title: string;
  description?: string;
  status: TaskStatus;
  summary?: string;
  agent_id?: string;
  project_id?: string;
  priority?: "low" | "medium" | "high";
  created_at: string;
  updated_at?: string;
  completed_at?: string;
}

// ─── Timeline Events ───────────────────────────────────────────────────────

export type TimelineEventType =
  | "task_started"
  | "task_completed"
  | "task_failed"
  | "task_interrupted"
  | "status_changed"
  | "tool_called"
  | "tool_result"
  | "artifact_created"
  | "artifact_updated"
  | "browser_opened"
  | "browser_navigated"
  | "browser_closed"
  | "page_extracted"
  | "document_opened"
  | "document_generated"
  | "approval_requested"
  | "approval_granted"
  | "approval_denied"
  | "user_message"
  | "agent_message"
  | "error"
  | "recovery_attempt"
  | "milestone";

export interface TimelineEvent {
  id: string;
  type: TimelineEventType;
  timestamp: string;
  summary?: string;
  details?: Record<string, unknown>;
  agent_id?: string;
  task_id?: string;
  severity?: "info" | "warning" | "error";
}

// ─── Artifacts ─────────────────────────────────────────────────────────────

export type ArtifactKind =
  | "markdown"
  | "text"
  | "html"
  | "pdf"
  | "image"
  | "code"
  | "diff"
  | "json"
  | "csv"
  | "table"
  | "chart"
  | "binary"
  | "other";

export interface Artifact {
  id: string;
  kind: ArtifactKind;
  title: string;
  description?: string;
  created_at: string;
  created_by: string;
  task_id?: string;
  source?: {
    type: "agent_output" | "file" | "browser_capture" | "user_upload" | "generated";
    path?: string;
    url?: string;
    run_id?: string;
  };
  content_ref?: {
    type: "inline" | "file_path" | "blob_url" | "data_url";
    value: string;
  };
  mime_type?: string;
  size_bytes?: number;
}

// ─── Browser ───────────────────────────────────────────────────────────────

export type BrowserIsolation = "ephemeral" | "user-authorized" | "none";

export interface BrowserState {
  session_id: string;
  url: string;
  title: string;
  loading: boolean;
  can_go_back?: boolean;
  can_go_forward?: boolean;
  error?: string;
  isolation?: BrowserIsolation;
  agent_id?: string;
  task_id?: string;
}

export interface NavigationEvent {
  session_id: string;
  url: string;
  title?: string;
  timestamp: string;
  action: "navigate" | "back" | "forward" | "reload" | "open" | "close";
}

export interface ExtractedPage {
  url: string;
  title: string;
  text: string;
  structured?: {
    headings?: string[];
    links?: { text: string; href: string }[];
    metaDescription?: string;
  };
  truncated?: boolean;
  extracted_at?: string;
}

// ─── Approvals ─────────────────────────────────────────────────────────────

export type ApprovalStatus = "pending" | "granted" | "denied" | "expired";

export interface ApprovalRequest {
  id: string;
  action: string;
  description?: string;
  status: ApprovalStatus;
  requested_at: string;
  responded_at?: string;
  agent_id?: string;
  task_id?: string;
  context?: Record<string, unknown>;
  risk_level?: "low" | "medium" | "high" | "critical";
}

// ─── Agent Session ─────────────────────────────────────────────────────────

export interface AgentSession {
  id: string;
  agent: AgentIdentity;
  task: Task;
  status: TaskStatus;
  started_at: string;
  ended_at?: string;
  timeline: TimelineEvent[];
  artifacts: Artifact[];
  browser_sessions: BrowserState[];
  approval_requests: ApprovalRequest[];
  summary?: {
    current_status?: string;
    what_remains?: string;
    key_decisions?: string[];
    tools_used?: string[];
    final_outcome?: string;
  };
  recovery?: {
    can_resume?: boolean;
    checkpoint?: string;
    last_safe_state?: Record<string, unknown>;
  };
}

// ─── Workspace Layout & Snapshot ───────────────────────────────────────────

export interface WorkspaceLayout {
  sidebar_open?: boolean;
  sidebar_width?: number;
  active_tab?: "output" | "browser" | "timeline" | "artifacts";
  selected_artifact_id?: string;
  selected_browser_session_id?: string;
  full_screen?: boolean;
}

export interface WorkspaceSnapshot {
  version: string;
  session: AgentSession;
  layout?: WorkspaceLayout;
  captured_at?: string;
}

// ─── Contract Version ──────────────────────────────────────────────────────

export const CONTRACT_VERSION = "1.0.0";
