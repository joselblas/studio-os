use crate::agents::{provider_from_settings, spawn_agent_run};
use crate::db::{self, Db};
use crate::models::*;
use crate::workspace;
use crate::workspace_contract::AgentSession;
use rusqlite::params;
use std::collections::HashMap;
use tauri::State;
use uuid::Uuid;

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn uid() -> String {
    Uuid::new_v4().to_string()
}

#[tauri::command]
pub fn bootstrap(db: State<Db>) -> Result<Bootstrap, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    // Demo rows stay in the file (nothing is deleted) but are hidden unless the user opts in.
    let flt = if crate::db::get_setting(&conn, "show_sample_data").as_deref() == Some("1") { "" } else { "WHERE is_sample = 0 " };

    let mut projects = vec![];
    {
        let arch = if flt.is_empty() { "WHERE archived_at IS NULL " } else { "AND archived_at IS NULL " };
        let mut stmt = conn
            .prepare(&format!("SELECT id, name, department, status, client_id, description, priority, color, created_at, updated_at, is_sample, adapter_kind, workspace_path FROM projects {flt}{arch}ORDER BY created_at"))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Project {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    department: r.get(2)?,
                    status: r.get(3)?,
                    client_id: r.get(4)?,
                    description: r.get(5)?,
                    priority: r.get(6)?,
                    color: r.get(7)?,
                    created_at: r.get(8)?,
                    updated_at: r.get(9)?,
                    is_sample: r.get::<_, i64>(10)? == 1,
                    adapter_kind: r.get(11)?,
                    workspace_path: r.get(12)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            projects.push(row.map_err(|e| e.to_string())?);
        }
    }

    let mut tasks = vec![];
    {
        let mut stmt = conn
            .prepare(&format!("SELECT id, project_id, title, description, status, assigned_agent, priority, due, created_at, completed_at, is_sample FROM tasks {flt}ORDER BY created_at"))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Task {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    title: r.get(2)?,
                    description: r.get(3)?,
                    status: r.get(4)?,
                    assigned_agent: r.get(5)?,
                    priority: r.get(6)?,
                    due: r.get(7)?,
                    created_at: r.get(8)?,
                    completed_at: r.get(9)?,
                    is_sample: r.get::<_, i64>(10)? == 1,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            tasks.push(row.map_err(|e| e.to_string())?);
        }
    }

    let mut clients = vec![];
    {
        let mut stmt = conn
            .prepare(&format!("SELECT id, name, company, email, status, notes, created_at, is_sample FROM clients {flt}ORDER BY created_at"))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Client {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    company: r.get(2)?,
                    email: r.get(3)?,
                    status: r.get(4)?,
                    notes: r.get(5)?,
                    created_at: r.get(6)?,
                    is_sample: r.get::<_, i64>(7)? == 1,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            clients.push(row.map_err(|e| e.to_string())?);
        }
    }

    let mut ideas = vec![];
    {
        let mut stmt = conn
            .prepare(&format!("SELECT id, title, body, tags, status, created_at, is_sample FROM ideas {flt}ORDER BY created_at"))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Idea {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    body: r.get(2)?,
                    tags: r.get(3)?,
                    status: r.get(4)?,
                    created_at: r.get(5)?,
                    is_sample: r.get::<_, i64>(6)? == 1,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            ideas.push(row.map_err(|e| e.to_string())?);
        }
    }

    let mut agents = vec![];
    {
        let mut stmt = conn
            .prepare("SELECT id, name, role, department, status, autonomy_level, provider, model, color, created_at, lead_of, avatar FROM agents ORDER BY name")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Agent {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    role: r.get(2)?,
                    department: r.get(3)?,
                    status: r.get(4)?,
                    autonomy_level: r.get(5)?,
                    provider: r.get(6)?,
                    model: r.get(7)?,
                    color: r.get(8)?,
                    created_at: r.get(9)?,
                    lead_of: r.get(10)?,
                    avatar: r.get(11)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            agents.push(row.map_err(|e| e.to_string())?);
        }
    }

    let mut runs = vec![];
    {
        let mut stmt = conn
            .prepare(&format!("SELECT id, agent_id, task_id, project_id, status, mode, started_at, finished_at, tokens_in, tokens_out, cost_estimate, cost_measured, output, progress FROM agent_runs {flt}ORDER BY started_at DESC LIMIT 200"))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(AgentRun {
                    id: r.get(0)?,
                    agent_id: r.get(1)?,
                    task_id: r.get(2)?,
                    project_id: r.get(3)?,
                    status: r.get(4)?,
                    mode: r.get(5)?,
                    started_at: r.get(6)?,
                    finished_at: r.get(7)?,
                    tokens_in: r.get(8)?,
                    tokens_out: r.get(9)?,
                    cost_estimate: r.get(10)?,
                    cost_measured: r.get::<_, i64>(11)? == 1,
                    output: r.get(12)?,
                    progress: r.get(13)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            runs.push(row.map_err(|e| e.to_string())?);
        }
    }

    let mut calendar = vec![];
    {
        let mut stmt = conn
            .prepare(&format!("SELECT id, title, date, kind, notes, is_sample FROM calendar_events {flt}ORDER BY date"))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(CalendarEvent {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    date: r.get(2)?,
                    kind: r.get(3)?,
                    notes: r.get(4)?,
                    is_sample: r.get::<_, i64>(5)? == 1,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            calendar.push(row.map_err(|e| e.to_string())?);
        }
    }

    let mut settings = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT key, value FROM settings")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (k, v) = row.map_err(|e| e.to_string())?;
            settings.insert(k, v);
        }
    }
    // The key never reaches the webview: drop it and expose only whether one is set.
    settings.remove("openai_api_key");
    settings.insert(
        "openai_api_key_set".into(),
        if crate::secrets::get_for_provider("openai_api_key").is_some() { "1" } else { "0" }.into(),
    );

    Ok(Bootstrap {
        projects,
        tasks,
        clients,
        ideas,
        agents,
        runs,
        calendar,
        settings,
    })
}

// ---------- Projects ----------

#[tauri::command]
pub fn create_project(
    db: State<Db>,
    name: String,
    department: String,
    client_id: Option<String>,
    description: String,
    priority: String,
) -> Result<Project, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let id = uid();
    let t = now();
    conn.execute(
        "INSERT INTO projects (id, name, department, status, client_id, description, priority, created_at, updated_at, is_sample)
         VALUES (?1, ?2, ?3, 'planning', ?4, ?5, ?6, ?7, ?7, 0)",
        params![id, name, department, client_id, description, priority, t],
    )
    .map_err(|e| e.to_string())?;
    Ok(Project {
        id,
        name,
        department,
        status: "planning".into(),
        client_id,
        description,
        priority,
        color: None,
        created_at: t.clone(),
        updated_at: t,
        is_sample: false,
        adapter_kind: "none".into(),
        workspace_path: None,
    })
}

#[tauri::command]
pub fn update_project(
    db: State<Db>,
    id: String,
    name: Option<String>,
    department: Option<String>,
    status: Option<String>,
    client_id: Option<String>,
    description: Option<String>,
    priority: Option<String>,
) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut sets = vec!["updated_at = ?1".to_string()];
    let mut values: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(now())];
    let mut idx = 2;
    if let Some(v) = name {
        sets.push(format!("name = ?{idx}"));
        values.push(Box::new(v));
        idx += 1;
    }
    if let Some(v) = department {
        sets.push(format!("department = ?{idx}"));
        values.push(Box::new(v));
        idx += 1;
    }
    if let Some(v) = status {
        if !TASK_STATUSES.contains(&v.as_str()) {
            return Err(format!("unknown task status: {v}"));
        }
        sets.push(format!("status = ?{idx}"));
        values.push(Box::new(v));
        idx += 1;
    }
    if let Some(v) = client_id {
        sets.push(format!("client_id = ?{idx}"));
        values.push(Box::new(v));
        idx += 1;
    }
    if let Some(v) = description {
        sets.push(format!("description = ?{idx}"));
        values.push(Box::new(v));
        idx += 1;
    }
    if let Some(v) = priority {
        sets.push(format!("priority = ?{idx}"));
        values.push(Box::new(v));
        idx += 1;
    }
    let sql = format!("UPDATE projects SET {} WHERE id = ?{}", sets.join(", "), idx);
    let mut all: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(id)];
    all.extend(values);
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = all.iter().map(|b| b.as_ref()).collect();
    conn.execute(&sql, rusqlite::params_from_iter(params_ref)).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_project(db: State<Db>, id: String) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    remove_or_archive_project(&conn, &id)
}

pub const TASK_STATUSES: [&str; 5] = ["backlog", "assigned", "running", "review", "done"];

/// A project with history (runs, chat, scans, activity) is archived, not deleted, so records that
/// point at it stay valid and nothing is lost. An empty project is removed with its tasks.
pub fn remove_or_archive_project(conn: &rusqlite::Connection, id: &str) -> Result<(), String> {
    let count = |sql: &str| -> i64 { conn.query_row(sql, params![id], |r| r.get(0)).unwrap_or(0) };
    let history = count("SELECT COUNT(*) FROM agent_runs WHERE project_id = ?1")
        + count("SELECT COUNT(*) FROM chat_threads WHERE project_id = ?1")
        + count("SELECT COUNT(*) FROM project_snapshots WHERE project_id = ?1")
        + count("SELECT COUNT(*) FROM activity WHERE project_id = ?1");
    if history > 0 {
        conn.execute("UPDATE projects SET archived_at = ?2 WHERE id = ?1", params![id, now()]).map_err(|e| e.to_string())?;
    } else {
        conn.execute("DELETE FROM tasks WHERE project_id = ?1", params![id]).map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM projects WHERE id = ?1", params![id]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---------- Tasks ----------

#[tauri::command]
pub fn create_task(
    db: State<Db>,
    project_id: String,
    title: String,
    description: String,
    priority: String,
    assigned_agent: Option<String>,
) -> Result<Task, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let id = uid();
    let t = now();
    let status = if assigned_agent.is_some() { "assigned" } else { "backlog" };
    conn.execute(
        "INSERT INTO tasks (id, project_id, title, description, status, assigned_agent, priority, created_at, is_sample)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)",
        params![id, project_id, title, description, status, assigned_agent, priority, t],
    )
    .map_err(|e| e.to_string())?;
    Ok(Task {
        id,
        project_id,
        title,
        description,
        status: status.into(),
        assigned_agent,
        priority,
        due: None,
        created_at: t,
        completed_at: None,
        is_sample: false,
    })
}

#[tauri::command]
pub fn update_task(
    db: State<Db>,
    id: String,
    title: Option<String>,
    description: Option<String>,
    status: Option<String>,
    priority: Option<String>,
    assigned_agent: Option<String>,
) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut sets = vec![];
    let mut values: Vec<Box<dyn rusqlite::types::ToSql>> = vec![];
    let mut idx = 1;
    if let Some(v) = title {
        sets.push(format!("title = ?{idx}"));
        values.push(Box::new(v));
        idx += 1;
    }
    if let Some(v) = description {
        sets.push(format!("description = ?{idx}"));
        values.push(Box::new(v));
        idx += 1;
    }
    if let Some(v) = status {
        sets.push(format!("status = ?{idx}"));
        let is_done = v == "done";
        values.push(Box::new(v));
        idx += 1;
        if is_done {
            sets.push(format!("completed_at = ?{idx}"));
            values.push(Box::new(now()));
            idx += 1;
        }
    }
    if let Some(v) = priority {
        sets.push(format!("priority = ?{idx}"));
        values.push(Box::new(v));
        idx += 1;
    }
    if let Some(v) = assigned_agent {
        sets.push(format!("assigned_agent = ?{idx}"));
        values.push(Box::new(v));
        idx += 1;
    }
    if sets.is_empty() {
        return Ok(());
    }
    let sql = format!("UPDATE tasks SET {} WHERE id = ?{}", sets.join(", "), idx);
    let mut all: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(id)];
    all.extend(values);
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = all.iter().map(|b| b.as_ref()).collect();
    conn.execute(&sql, rusqlite::params_from_iter(params_ref)).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_task(db: State<Db>, id: String) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM tasks WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Clients ----------

#[tauri::command]
pub fn create_client(
    db: State<Db>,
    name: String,
    company: String,
    email: String,
    notes: String,
) -> Result<Client, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let id = uid();
    let t = now();
    conn.execute(
        "INSERT INTO clients (id, name, company, email, status, notes, created_at, is_sample)
         VALUES (?1, ?2, ?3, ?4, 'active', ?5, ?6, 0)",
        params![id, name, company, email, notes, t],
    )
    .map_err(|e| e.to_string())?;
    Ok(Client {
        id,
        name,
        company,
        email,
        status: "active".into(),
        notes,
        created_at: t,
        is_sample: false,
    })
}

#[tauri::command]
pub fn update_client(
    db: State<Db>,
    id: String,
    name: Option<String>,
    company: Option<String>,
    email: Option<String>,
    status: Option<String>,
    notes: Option<String>,
) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut sets = vec![];
    let mut values: Vec<Box<dyn rusqlite::types::ToSql>> = vec![];
    let mut idx = 1;
    for (col, v) in [
        ("name", name),
        ("company", company),
        ("email", email),
        ("status", status),
        ("notes", notes),
    ] {
        if let Some(v) = v {
            sets.push(format!("{col} = ?{idx}"));
            values.push(Box::new(v));
            idx += 1;
        }
    }
    if sets.is_empty() {
        return Ok(());
    }
    let sql = format!("UPDATE clients SET {} WHERE id = ?{}", sets.join(", "), idx);
    let mut all: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(id)];
    all.extend(values);
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = all.iter().map(|b| b.as_ref()).collect();
    conn.execute(&sql, rusqlite::params_from_iter(params_ref)).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_client(db: State<Db>, id: String) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM clients WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Ideas ----------

#[tauri::command]
pub fn create_idea(db: State<Db>, title: String, body: String, tags: String) -> Result<Idea, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let id = uid();
    let t = now();
    conn.execute(
        "INSERT INTO ideas (id, title, body, tags, status, created_at, is_sample) VALUES (?1, ?2, ?3, ?4, 'spark', ?5, 0)",
        params![id, title, body, tags, t],
    )
    .map_err(|e| e.to_string())?;
    Ok(Idea {
        id,
        title,
        body,
        tags,
        status: "spark".into(),
        created_at: t,
        is_sample: false,
    })
}

#[tauri::command]
pub fn update_idea(db: State<Db>, id: String, status: Option<String>, title: Option<String>, body: Option<String>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut sets = vec![];
    let mut values: Vec<Box<dyn rusqlite::types::ToSql>> = vec![];
    let mut idx = 1;
    for (col, v) in [("status", status), ("title", title), ("body", body)] {
        if let Some(v) = v {
            sets.push(format!("{col} = ?{idx}"));
            values.push(Box::new(v));
            idx += 1;
        }
    }
    if sets.is_empty() {
        return Ok(());
    }
    let sql = format!("UPDATE ideas SET {} WHERE id = ?{}", sets.join(", "), idx);
    let mut all: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(id)];
    all.extend(values);
    let params_ref: Vec<&dyn rusqlite::types::ToSql> = all.iter().map(|b| b.as_ref()).collect();
    conn.execute(&sql, rusqlite::params_from_iter(params_ref)).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn delete_idea(db: State<Db>, id: String) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM ideas WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Calendar ----------

#[tauri::command]
pub fn create_calendar_event(
    db: State<Db>,
    title: String,
    date: String,
    kind: String,
    notes: String,
) -> Result<CalendarEvent, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let id = uid();
    conn.execute(
        "INSERT INTO calendar_events (id, title, date, kind, notes, is_sample) VALUES (?1, ?2, ?3, ?4, ?5, 0)",
        params![id, title, date, kind, notes],
    )
    .map_err(|e| e.to_string())?;
    Ok(CalendarEvent {
        id,
        title,
        date,
        kind,
        notes,
        is_sample: false,
    })
}

#[tauri::command]
pub fn delete_calendar_event(db: State<Db>, id: String) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM calendar_events WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Settings ----------

#[tauri::command]
pub fn update_setting(db: State<Db>, key: String, value: String) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    db::set_setting(&conn, &key, &value);
    Ok(())
}

// ---------- Agents ----------

#[tauri::command]
pub fn run_agent_task(
    app: tauri::AppHandle,
    db: State<Db>,
    agent_id: String,
    task_id: Option<String>,
    project_id: Option<String>,
) -> Result<String, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;

    let agent = conn
        .query_row(
            "SELECT name, role, autonomy_level FROM agents WHERE id = ?1",
            params![agent_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i32>(2)?)),
        )
        .map_err(|e| e.to_string())?;

    let task_title = match &task_id {
        Some(tid) => conn
            .query_row("SELECT title FROM tasks WHERE id = ?1", params![tid], |r| r.get::<_, String>(0))
            .ok(),
        None => None,
    };

    let prompt = match &task_title {
        Some(title) => format!(
            "You are {}, the {} of this studio. Task: {}. Produce a useful working result.",
            agent.0, agent.1, title
        ),
        None => format!(
            "You are {}, the {} of this studio. Produce a short status update on current studio work.",
            agent.0, agent.1
        ),
    };

    let provider = provider_from_settings(&|key: &str| {
        if key == "openai_api_key" {
            crate::secrets::get_for_provider(key)
        } else {
            db::get_setting(&conn, key)
        }
    });
    // Store what actually runs: 'live' for a real provider, legacy 'simulated' for the dry run.
    let mode = if provider.kind() == "live" { "live" } else { "simulated" };
    let run_id = uid();
    conn.execute(
        "INSERT INTO agent_runs (id, agent_id, task_id, project_id, status, mode, started_at, progress)
         VALUES (?1, ?2, ?3, ?4, 'running', ?5, ?6, 'starting')",
        params![run_id, agent_id, task_id, project_id, mode, now()],
    )
    .map_err(|e| e.to_string())?;

    conn.execute("UPDATE agents SET status = 'working' WHERE id = ?1", params![agent_id])
        .map_err(|e| e.to_string())?;

    let autonomy = agent.2;
    drop(conn);

    spawn_agent_run(app, run_id.clone(), agent_id, task_id, prompt, autonomy, provider);
    Ok(run_id)
}

#[tauri::command]
pub fn approve_run(db: State<Db>, run_id: String, approve: bool) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let status = if approve { "approved" } else { "rejected" };
    conn.execute(
        "UPDATE agent_runs SET status = ?1, finished_at = ?2 WHERE id = ?3",
        params![status, now(), run_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn set_agent_autonomy(db: State<Db>, agent_id: String, level: i64) -> Result<(), String> {
    if !(0..=3).contains(&level) {
        return Err("autonomy level must be 0 to 3".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("UPDATE agents SET autonomy_level = ?1 WHERE id = ?2", params![level, agent_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn set_agent_status(db: State<Db>, agent_id: String, status: String) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("UPDATE agents SET status = ?1 WHERE id = ?2", params![status, agent_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Sample data ----------

#[tauri::command]
pub fn clear_sample_data(db: State<Db>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    crate::db::clear_sample_rows(&conn).map_err(|e| e.to_string())
}

// ---------- Agent Workspace ----------

/// Returns all agent runs as Agent Workspace sessions, conforming to the
/// versioned contract (contract/v1/agent-workspace.schema.json).
///
/// Each session contains real data from the agent_runs, tasks, and agents
/// tables — no simulated or fabricated activity.
#[tauri::command]
pub fn get_workspace_sessions(db: State<Db>) -> Result<Vec<AgentSession>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;

    // Fetch all agents
    let mut agents: HashMap<String, Agent> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, name, role, department, status, autonomy_level, provider, model, color, created_at FROM agents")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Agent {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    role: r.get(2)?,
                    department: r.get(3)?,
                    status: r.get(4)?,
                    autonomy_level: r.get(5)?,
                    provider: r.get(6)?,
                    model: r.get(7)?,
                    color: r.get(8)?,
                    created_at: r.get(9)?,
                    lead_of: None,
                    avatar: None,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let agent = row.map_err(|e| e.to_string())?;
            agents.insert(agent.id.clone(), agent);
        }
    }

    // Fetch all tasks
    let mut tasks: HashMap<String, Task> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, project_id, title, description, status, assigned_agent, priority, due, created_at, completed_at, is_sample FROM tasks")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Task {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    title: r.get(2)?,
                    description: r.get(3)?,
                    status: r.get(4)?,
                    assigned_agent: r.get(5)?,
                    priority: r.get(6)?,
                    due: r.get(7)?,
                    created_at: r.get(8)?,
                    completed_at: r.get(9)?,
                    is_sample: r.get::<_, i64>(10)? == 1,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let task = row.map_err(|e| e.to_string())?;
            tasks.insert(task.id.clone(), task);
        }
    }

    // Fetch all agent runs and convert to sessions
    let mut sessions = Vec::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, agent_id, task_id, project_id, status, mode, started_at, finished_at, tokens_in, tokens_out, cost_estimate, cost_measured, output, progress FROM agent_runs ORDER BY started_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(AgentRun {
                    id: r.get(0)?,
                    agent_id: r.get(1)?,
                    task_id: r.get(2)?,
                    project_id: r.get(3)?,
                    status: r.get(4)?,
                    mode: r.get(5)?,
                    started_at: r.get(6)?,
                    finished_at: r.get(7)?,
                    tokens_in: r.get(8)?,
                    tokens_out: r.get(9)?,
                    cost_estimate: r.get(10)?,
                    cost_measured: r.get::<_, i64>(11)? == 1,
                    output: r.get(12)?,
                    progress: r.get(13)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let run = row.map_err(|e| e.to_string())?;

            // Skip runs without an associated task (orphaned runs)
            let task_id = match &run.task_id {
                Some(tid) => tid.clone(),
                None => continue,
            };
            let task = match tasks.get(&task_id) {
                Some(t) => t.clone(),
                None => continue,
            };
            let agent = match agents.get(&run.agent_id) {
                Some(a) => a.clone(),
                None => continue,
            };

            sessions.push(workspace::run_to_session(&run, &task, &agent));
        }
    }

    Ok(sessions)
}

#[cfg(test)]
mod project_tests {
    use super::*;

    #[test]
    fn project_with_history_is_archived_and_empty_one_is_deleted() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE projects (id TEXT PRIMARY KEY, archived_at TEXT);
             CREATE TABLE tasks (id TEXT PRIMARY KEY, project_id TEXT);
             CREATE TABLE agent_runs (id TEXT PRIMARY KEY, project_id TEXT);
             CREATE TABLE chat_threads (id TEXT PRIMARY KEY, project_id TEXT);
             CREATE TABLE project_snapshots (id TEXT PRIMARY KEY, project_id TEXT);
             CREATE TABLE activity (id TEXT PRIMARY KEY, project_id TEXT);
             INSERT INTO projects (id) VALUES ('hist'), ('empty');
             INSERT INTO tasks VALUES ('t1','empty');
             INSERT INTO agent_runs VALUES ('r1','hist');",
        )
        .unwrap();
        remove_or_archive_project(&c, "hist").unwrap();
        remove_or_archive_project(&c, "empty").unwrap();
        let arch: Option<String> = c.query_row("SELECT archived_at FROM projects WHERE id='hist'", [], |r| r.get(0)).unwrap();
        assert!(arch.is_some());
        let left: i64 = c.query_row("SELECT COUNT(*) FROM projects WHERE id='empty'", [], |r| r.get(0)).unwrap();
        let tasks: i64 = c.query_row("SELECT COUNT(*) FROM tasks WHERE project_id='empty'", [], |r| r.get(0)).unwrap();
        assert_eq!((left, tasks), (0, 0));
    }

    #[test]
    fn task_statuses_are_a_closed_set() {
        assert!(TASK_STATUSES.contains(&"review"));
        assert!(!TASK_STATUSES.contains(&"banana"));
    }
}
