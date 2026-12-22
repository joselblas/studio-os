import { invoke } from "@tauri-apps/api/core";
import type { Bootstrap, ChatMessage, ChatModels, ChatRoute, ChatThread, ProjectIntel } from "./types";
import type { AgentSession } from "./workspace-contract";

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),

  createProject: (p: {
    name: string;
    department: string;
    client_id?: string | null;
    description?: string;
    priority?: string;
  }) => invoke("create_project", p),

  updateProject: (p: {
    id: string;
    name?: string;
    department?: string;
    status?: string;
    client_id?: string | null;
    description?: string;
    priority?: string;
  }) => invoke("update_project", p),

  deleteProject: (id: string) => invoke("delete_project", { id }),

  createTask: (t: {
    project_id: string;
    title: string;
    description?: string;
    priority?: string;
    assigned_agent?: string | null;
  }) => invoke("create_task", t),

  updateTask: (t: {
    id: string;
    title?: string;
    description?: string;
    status?: string;
    priority?: string;
    assigned_agent?: string | null;
  }) => invoke("update_task", t),

  deleteTask: (id: string) => invoke("delete_task", { id }),

  createClient: (c: { name: string; company?: string; email?: string; notes?: string }) =>
    invoke("create_client", c),

  updateClient: (c: {
    id: string;
    name?: string;
    company?: string;
    email?: string;
    status?: string;
    notes?: string;
  }) => invoke("update_client", c),

  deleteClient: (id: string) => invoke("delete_client", { id }),

  createIdea: (i: { title: string; body?: string; tags?: string }) => invoke("create_idea", i),

  updateIdea: (i: { id: string; status?: string; title?: string; body?: string }) =>
    invoke("update_idea", i),

  deleteIdea: (id: string) => invoke("delete_idea", { id }),

  createCalendarEvent: (e: { title: string; date: string; kind?: string; notes?: string }) =>
    invoke("create_calendar_event", e),

  deleteCalendarEvent: (id: string) => invoke("delete_calendar_event", { id }),

  updateSetting: (key: string, value: string) => invoke("update_setting", { key, value }),

  runAgentTask: (agent_id: string, task_id?: string | null, project_id?: string | null) =>
    invoke<string>("run_agent_task", { agent_id, task_id: task_id ?? null, project_id: project_id ?? null }),

  finishRun: (run_id: string, status: string, output?: string | null, tokens_in?: number | null, tokens_out?: number | null, cost_estimate?: number | null, measured?: boolean) =>
    invoke("finish_run", { run_id, status, output: output ?? null, tokens_in: tokens_in ?? null, tokens_out: tokens_out ?? null, cost_estimate: cost_estimate ?? null, measured: measured ?? false }),

  approveRun: (run_id: string, approve: boolean) => invoke("approve_run", { run_id, approve }),

  setAgentStatus: (agent_id: string, status: string) => invoke("set_agent_status", { agent_id, status }),

  clearSampleData: () => invoke("clear_sample_data"),

  getWorkspaceSessions: () => invoke<AgentSession[]>("get_workspace_sessions"),

  setAgentAutonomy: (agent_id: string, level: number) => invoke("set_agent_autonomy", { agent_id, level }),

  // Settings
  appInfo: () => invoke<any>("app_info"),
  usageSummary: () => invoke<any>("usage_summary"),
  workspaceInfo: () => invoke<any>("workspace_info"),

  // AI Model TestSuite
  labOverview: (runId?: string) => invoke<any>("lab_overview", { runId: runId ?? null }),
  labDiscover: () => invoke<any>("lab_discover"),
  labCheckModel: (model: string) => invoke<any>("lab_check_model", { model }),
  labCheckRayito: () => invoke<any>("lab_check_rayito"),
  labRun: (models: string[], scenarios: string[], reps: number) =>
    invoke<string[]>("lab_run", { models, scenarios, reps }),
  labCancel: (runId: string) => invoke("lab_cancel", { runId }),
  scanProject: (projectId: string) => invoke<any>("scan_project", { projectId }),
  getProjectIntel: (projectId: string) => invoke<ProjectIntel>("get_project_intel", { projectId }),
  chatThread: (department: string, projectId: string | null) =>
    invoke<ChatThread>("chat_thread", { department, projectId }),
  chatRoutePreview: (department: string, projectId: string | null, text: string, modelOverride: string | null) =>
    invoke<ChatRoute>("chat_route_preview", { department, projectId, text, modelOverride }),
  chatModels: () => invoke<ChatModels>("chat_models"),
  aiControl: () => invoke<any>("ai_control"),
  chatSend: (department: string, projectId: string | null, text: string, modelOverride: string | null) =>
    invoke<{ thread_id: string; user: ChatMessage; assistant: ChatMessage }>("chat_send", { department, projectId, text, modelOverride }),
  chatMakeTask: (messageId: string, title: string) => invoke<string>("chat_make_task", { messageId, title }),

  labReview: (runId: string, verdict: string, comment: string, overrideScore: number | null) =>
    invoke("lab_review", { runId, verdict, comment, overrideScore }),
};
