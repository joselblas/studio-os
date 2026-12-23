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
  }) => invoke("create_project", { name: p.name, department: p.department, clientId: p.client_id ?? null, description: p.description ?? "", priority: p.priority ?? "medium" }),

  updateProject: (p: {
    id: string;
    name?: string;
    department?: string;
    status?: string;
    client_id?: string | null;
    description?: string;
    priority?: string;
  }) => invoke("update_project", { ...p, clientId: p.client_id }),

  deleteProject: (id: string) => invoke("delete_project", { id }),

  createTask: (t: {
    project_id: string;
    title: string;
    description?: string;
    priority?: string;
    assigned_agent?: string | null;
  }) => invoke("create_task", { projectId: t.project_id, title: t.title, description: t.description ?? "", priority: t.priority ?? "medium", assignedAgent: t.assigned_agent ?? null }),

  updateTask: (t: {
    id: string;
    title?: string;
    description?: string;
    status?: string;
    priority?: string;
    assigned_agent?: string | null;
    due?: string;
  }) => invoke("update_task", { ...t, assignedAgent: t.assigned_agent }),

  deleteTask: (id: string) => invoke("delete_task", { id }),

  createClient: (c: { name: string; company?: string; email?: string; notes?: string }) =>
    invoke("create_client", { company: "", email: "", notes: "", ...c }),

  updateClient: (c: {
    id: string;
    name?: string;
    company?: string;
    email?: string;
    status?: string;
    notes?: string;
  }) => invoke("update_client", c),

  deleteClient: (id: string) => invoke("delete_client", { id }),

  createIdea: (i: { title: string; body?: string; tags?: string }) => invoke("create_idea", { body: "", tags: "", ...i }),

  updateIdea: (i: { id: string; status?: string; title?: string; body?: string }) =>
    invoke("update_idea", i),

  deleteIdea: (id: string) => invoke("delete_idea", { id }),

  createCalendarEvent: (e: { title: string; date: string; kind?: string; notes?: string }) =>
    invoke("create_calendar_event", { kind: "milestone", notes: "", ...e }),

  deleteCalendarEvent: (id: string) => invoke("delete_calendar_event", { id }),

  updateSetting: (key: string, value: string) => invoke("update_setting", { key, value }),

  runAgentTask: (agent_id: string, task_id?: string | null, project_id?: string | null) =>
    invoke<string>("run_agent_task", { agentId: agent_id, taskId: task_id ?? null, projectId: project_id ?? null }),


  setSecret: (name: string, value: string) => invoke("set_secret", { name, value }),
  deleteSecret: (name: string) => invoke("delete_secret", { name }),
  approveRun: (run_id: string, approve: boolean) => invoke("approve_run", { runId: run_id, approve }),

  setAgentStatus: (agent_id: string, status: string) => invoke("set_agent_status", { agentId: agent_id, status }),

  clearSampleData: () => invoke("clear_sample_data"),

  getWorkspaceSessions: () => invoke<AgentSession[]>("get_workspace_sessions"),

  setAgentAutonomy: (agent_id: string, level: number) => invoke("set_agent_autonomy", { agentId: agent_id, level }),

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
  knowledgeList: (project_id: string, status?: string | null) => invoke<any>("knowledge_list", { projectId: project_id, status: status ?? null }),
  knowledgeItem: (id: string) => invoke<string>("knowledge_item", { id }),
  knowledgeReview: (ids: string[], status: string, category?: string | null, confidence?: string | null) =>
    invoke<number>("knowledge_review", { ids, status, category: category ?? null, confidence: confidence ?? null }),
  knowledgeImportExport: (projectId: string, filePath: string) => invoke<any>("knowledge_import_export", { projectId, filePath }),
  resourcesOverview: () => invoke<any>("resources_overview"),
  execPlaybooks: (department: string, projectId: string | null) => invoke<any[]>("exec_playbooks", { department, projectId }),
  execStart: (playbookId: string, projectId: string | null, request: string, modelOverride?: string) => invoke<any>("exec_start", { playbookId, projectId, request, modelOverride: modelOverride ?? null }),
  officeState: () => invoke<any>("office_state"),
  campaignList: (projectId?: string | null) => invoke<any[]>("campaign_list", { projectId: projectId ?? null }),
  campaignFloor: () => invoke<{ agent_id: string; mode: string; label: string; campaign_id: string; phase: string }[]>("campaign_floor"),
  campaignGet: (id: string) => invoke<any>("campaign_get", { id }),
  campaignStart: (projectId: string, brief: string, mediaRoots: string[]) => invoke<{ id: string; inventory_started: boolean; problem: string | null }>("campaign_start", { projectId, brief, mediaRoots }),
  campaignPieceMedia: (pieceId: string, path?: string | null) => invoke<any>("campaign_piece_media", { pieceId, path: path ?? null }),
  mediaFolders: (projectId: string) => invoke<any[]>("media_folders", { projectId }),
  mediaFolderAdd: (projectId: string, path: string) => invoke<any>("media_folder_add", { projectId, path }),
  mediaFolderRemove: (projectId: string, path: string) => invoke<void>("media_folder_remove", { projectId, path }),
  campaignSetConfig: (id: string, patch: Record<string, unknown>) => invoke<void>("campaign_set_config", { id, patch }),
  campaignSetState: (id: string, state: string) => invoke<void>("campaign_set_state", { id, state }),
  campaignRunPhase: (id: string, phase: string, modelOverride?: string | null) => invoke<any>("campaign_run_phase", { id, phase, modelOverride: modelOverride ?? null }),
  campaignAttachExports: (id: string, folder: string) => invoke<any>("campaign_attach_exports", { id, folder }),
  campaignReviewPhase: (id: string, phase: string, decision: string, note?: string | null) => invoke<any>("campaign_review_phase", { id, phase, decision, note: note ?? null }),
  campaignPieceUpdate: (pieceId: string, patch: Record<string, unknown>) => invoke<void>("campaign_piece_update", { pieceId, patch }),
  campaignClaimSet: (pieceId: string, claimId: string, status: string, note?: string | null) => invoke<void>("campaign_claim_set", { pieceId, claimId, status, note: note ?? null }),
  campaignPublication: (pieceId: string, platform: string, action: string, data?: unknown) => invoke<any>("campaign_publication", { pieceId, platform, action, data: data ?? null }),
  campaignGuide: (pieceId: string, platform: string) => invoke<string[]>("campaign_guide", { pieceId, platform }),
  campaignRevise: (id: string, text: string) => invoke<any>("campaign_revise", { id, text }),
  campaignImage: (path: string) => invoke<string>("campaign_image", { path }),
  memoryStatus: () => invoke<any>("memory_status"),
  memorySync: () => invoke<void>("memory_sync"),
  memorySearch: (query: string, projectId?: string | null, agent?: string | null) => invoke<any>("memory_search", { query, projectId: projectId ?? null, agent: agent ?? null }),
  officeRediscover: () => invoke<void>("office_rediscover"),
  officeSetMode: (mode: string) => invoke<void>("office_set_mode", { mode }),
  officeAllowExecutor: (id: string, allow: boolean) => invoke<void>("office_allow_executor", { id, allow }),
  execList: (department: string | null, projectId: string | null) => invoke<any[]>("exec_list", { department, projectId, limit: 30 }),
  execReview: (id: string, decision: "approved" | "rejected", note: string | null) => invoke<any>("exec_review", { id, decision, note }),
  execCancel: (id: string) => invoke<boolean>("exec_cancel", { id }),
  execRetry: (id: string, model?: string | null) => invoke<any>("exec_retry", { id, model: model ?? null }),
  execRevise: (id: string, note: string) => invoke<any>("exec_revise", { id, note }),
  conductorUndo: (messageId: string, index: number) => invoke<void>("conductor_undo", { messageId, index }),
  conductorStart: (messageId: string, index: number, model?: string | null) => invoke<any>("conductor_start", { messageId, index, model: model ?? null }),
  execScreenshot: (path: string) => invoke<string>("exec_screenshot", { path }),
  capabilitiesList: () => invoke<any>("capabilities_list"),
  capabilityTest: (id: string) => invoke<any>("capability_test", { id }),
  aiControl: () => invoke<any>("ai_control"),
  chatSend: (department: string, projectId: string | null, text: string, modelOverride: string | null) =>
    invoke<{ thread_id: string; user: ChatMessage; assistant: ChatMessage }>("chat_send", { department, projectId, text, modelOverride }),
  chatMakeTask: (messageId: string, title: string) => invoke<string>("chat_make_task", { messageId, title }),

  labReview: (runId: string, verdict: string, comment: string, overrideScore: number | null) =>
    invoke("lab_review", { runId, verdict, comment, overrideScore }),
};
