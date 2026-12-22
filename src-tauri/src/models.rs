use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub department: String,
    pub status: String, // planning | active | review | done | paused
    pub client_id: Option<String>,
    pub description: String,
    pub priority: String, // low | medium | high
    pub color: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub is_sample: bool,
    /// 'none' unless a read-only workspace adapter is linked (e.g. 'cuentacolores').
    #[serde(default)]
    pub adapter_kind: String,
    #[serde(default)]
    pub workspace_path: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub status: String, // backlog | assigned | running | review | done
    pub assigned_agent: Option<String>,
    pub priority: String,
    pub due: Option<String>,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub is_sample: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Client {
    pub id: String,
    pub name: String,
    pub company: String,
    pub email: String,
    pub status: String, // active | prospect | archived
    pub notes: String,
    pub created_at: String,
    pub is_sample: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Idea {
    pub id: String,
    pub title: String,
    pub body: String,
    pub tags: String,
    pub status: String, // spark | exploring | parked
    pub created_at: String,
    pub is_sample: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub role: String,
    pub department: String,
    pub status: String, // idle | working | blocked | offline
    pub autonomy_level: i32, // 0..3
    pub provider: String,
    pub model: String,
    pub color: String,
    pub created_at: String,
    #[serde(default)]
    pub lead_of: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AgentRun {
    pub id: String,
    pub agent_id: String,
    pub task_id: Option<String>,
    pub project_id: Option<String>,
    pub status: String, // running | awaiting_approval | approved | rejected | done | failed
    pub mode: String,   // simulated (dry run, no model called) | live
    pub started_at: String,
    pub finished_at: Option<String>,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub cost_estimate: Option<f64>,
    pub cost_measured: bool,
    pub output: String,
    pub progress: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    pub date: String, // YYYY-MM-DD
    pub kind: String, // deadline | call | publish | milestone
    pub notes: String,
    pub is_sample: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Bootstrap {
    pub projects: Vec<Project>,
    pub tasks: Vec<Task>,
    pub clients: Vec<Client>,
    pub ideas: Vec<Idea>,
    pub agents: Vec<Agent>,
    pub runs: Vec<AgentRun>,
    pub calendar: Vec<CalendarEvent>,
    pub settings: std::collections::HashMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RunUpdate {
    pub run_id: String,
    pub agent_id: String,
    pub task_id: Option<String>,
    pub status: String,
    pub progress: String,
    pub output: Option<String>,
    pub tokens_in: Option<i64>,
    pub tokens_out: Option<i64>,
    pub cost_estimate: Option<f64>,
    pub mode: String,
}