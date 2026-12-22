export interface Project {
  id: string;
  name: string;
  department: string;
  status: string;
  client_id: string | null;
  description: string;
  priority: string;
  color: string | null;
  created_at: string;
  updated_at: string;
  is_sample: boolean;
  adapter_kind: string;
  workspace_path: string | null;
}

export interface Task {
  id: string;
  project_id: string;
  title: string;
  description: string;
  status: string;
  assigned_agent: string | null;
  priority: string;
  due: string | null;
  created_at: string;
  completed_at: string | null;
  is_sample: boolean;
}

export interface Client {
  id: string;
  name: string;
  company: string;
  email: string;
  status: string;
  notes: string;
  created_at: string;
  is_sample: boolean;
}

export interface Idea {
  id: string;
  title: string;
  body: string;
  tags: string;
  status: string;
  created_at: string;
  is_sample: boolean;
}

export interface Agent {
  id: string;
  name: string;
  role: string;
  department: string;
  status: string;
  autonomy_level: number;
  provider: string;
  model: string;
  color: string;
  created_at: string;
  lead_of?: string | null;
  avatar?: string | null;
}

export interface AgentRun {
  id: string;
  agent_id: string;
  task_id: string | null;
  project_id: string | null;
  status: string;
  mode: string;
  started_at: string;
  finished_at: string | null;
  tokens_in: number | null;
  tokens_out: number | null;
  cost_estimate: number | null;
  cost_measured: boolean;
  output: string;
  progress: string;
}

export interface CalendarEvent {
  id: string;
  title: string;
  date: string;
  kind: string;
  notes: string;
  is_sample: boolean;
}

export interface Bootstrap {
  projects: Project[];
  tasks: Task[];
  clients: Client[];
  ideas: Idea[];
  agents: Agent[];
  runs: AgentRun[];
  calendar: CalendarEvent[];
  settings: Record<string, string>;
}

export interface RunUpdate {
  run_id: string;
  agent_id: string;
  task_id: string | null;
  status: string;
  progress: string;
  output: string | null;
  tokens_in: number | null;
  tokens_out: number | null;
  cost_estimate: number | null;
  mode: string;
}
// ---------- Department chat and project intelligence ----------

export interface ChatRoute {
  intent: "question" | "proposal" | "task";
  current_department: string;
  owner_department: string;
  handoff: boolean;
  matched_keywords: string[];
  project_id: string | null;
  agent: { id: string; name: string; role: string; department: string; kind: string } | null;
  coordinator?: { name: string; role: string } | null;
  specialists?: { name: string; role: string }[];
  skills: unknown[];
  tools: { name: string; kind: string; source: string; executable_from_chat: boolean }[];
  context_used: { kind: string; title: string; source: string; chars: number }[];
  context_chars: number;
  models_considered: { model: string; locality: string; free: boolean; mean_score: number | null; scored_runs: number }[];
  model?: { ref: string | null; attempts: { model: string; error: string; wall_ms: number }[]; skipped: { model: string; reason: string }[] };
  executable: boolean;
  notes: string[];
}

export interface ChatMessage {
  id: string;
  thread_id: string;
  role: "user" | "assistant" | "system";
  content: string;
  route: ChatRoute | null;
  status: "pending" | "done" | "failed";
  model_ref: string | null;
  tokens_in: number | null;
  tokens_out: number | null;
  cost: number | null;
  usage_source: "measured" | "unavailable";
  wall_ms: number | null;
  error: string | null;
  created_at: string;
}

export interface ChatThread {
  thread_id: string;
  messages: ChatMessage[];
}

export interface ChatModels {
  eligible: { model: string; locality: string; free: boolean; mean_score: number | null; scored_runs: number }[];
  work_only?: { model: string; label: string; billed: boolean }[];
  allow_paid: boolean;
}

export interface QueueItem {
  id: string;
  state: "todo" | "doing" | "done" | "blocked";
  claim: "implemented" | "in_progress" | "proposed" | "blocked";
  owner: string;
  title: string;
  full: string;
  depends: string;
  section: string;
  test_mentioned: boolean;
  approval_mentioned: boolean;
}

export interface ProjectSnapshot {
  adapter: string;
  root: string;
  package: { name?: string; version?: string; pixi?: string; three?: string; vite?: string; scripts: string[] };
  architecture: { stack: string; js_modules: string[]; stages: string[]; zones_in_world_data: number | null; cast: number | null; catalog_entries: number | null; note: string };
  instructions: { path: string; kind: string; bytes: number; hash: string }[];
  git: {
    available: boolean;
    reason?: string;
    head?: string;
    branch?: string;
    dirty_count?: number;
    dirty_sample?: string[];
    recent_commits?: { hash: string; date: string; subject: string }[];
  };
  queue: { total: number; todo: number; doing: number; done: number; blocked: number; items: QueueItem[]; note: string };
  visual: {
    manifest_entries: number | null;
    asset_dirs: { dir: string; entries: number }[];
    pipeline_missions: { name: string; pieces: number | null; has_state: boolean; submitted: number | null; approved: number | null; rejected: number | null; source: string }[];
    pipeline_tool: string;
  };
  episodes: { name: string; has_state_file: boolean; has_brief: boolean }[];
  validation: { id: string; command: string; read_only: string; source: string }[];
  tools: string[];
  reports: { path: string; modified: string }[];
  warnings: string[];
  working_tree_note: string;
}

export interface ProjectIntel {
  project: { name: string; department: string; status: string; description: string; workspace_path: string | null; adapter_kind: string; last_scan_at: string | null };
  scanned_at: string | null;
  snapshot: ProjectSnapshot | null;
  context: { kind: string; title: string; source_path: string | null; bytes: number | null; stale: boolean; updated_at: string }[];
  activity: { entity: string; action: string; actor: string; detail: string; at: string }[];
}
