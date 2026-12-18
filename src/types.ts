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