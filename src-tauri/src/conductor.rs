//! The conductor: a sentence in the chat becomes things done.
//!
//! `ai-core-routing` (shared by every app of the family) turns the message into actions. This
//! module carries them out on Studio OS data and reports back in the same conversation:
//! - things about the studio itself (tasks, projects, clients, agenda, ideas, memory) are done at
//!   once, because each one can be undone from the message that did it;
//! - work for a specialist starts in the background as a recorded execution;
//! - whatever is only a question goes on to the normal chat answer.
//! Nothing here deletes, sends, publishes or spends. Those still need a click.

use crate::chat;
use crate::db::{self, Db};
use crate::exec::{self, Order};
use crate::office;
use crate::project_intel::log_activity;
use ai_core_routing::{self as routing, Action, Catalog, Lang, Named};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use tauri::{Emitter, Manager, State};
use uuid::Uuid;

fn uid() -> String {
    Uuid::new_v4().to_string()
}

/// Where tasks go when the message names no project.
pub const INBOX: &str = "studio-inbox";

fn catalog(conn: &Connection, thread: Option<&str>) -> Catalog {
    let projects = conn
        .prepare("SELECT p.id, p.name, IFNULL(p.workspace_path,''), IFNULL(c.name,''), IFNULL(c.company,'') FROM projects p LEFT JOIN clients c ON c.id = p.client_id WHERE p.is_sample = 0 AND p.archived_at IS NULL AND p.id != ?1")
        .and_then(|mut s| s.query_map(params![INBOX], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))).map(|r| r.flatten().collect::<Vec<_>>()))
        .unwrap_or_default()
        .into_iter()
        .map(|(id, name, path, client, company)| Named { id, name, repo: !path.is_empty() && crate::delegate::is_repo(&path), aliases: [client, company].into_iter().filter(|a| a.chars().count() >= 5).collect() })
        .collect();
    let people = conn.prepare("SELECT id, name FROM agents WHERE enabled = 1").and_then(|mut s| s.query_map([], |r| Ok(Named { id: r.get(0)?, name: r.get(1)?, ..Named::default() })).map(|r| r.flatten().collect())).unwrap_or_default();
    Catalog { projects, people, has_deliverable: thread.map(|t| on_the_table(conn, t).is_some()).unwrap_or(false) }
}

/// The finished piece the conversation is about: the last message brought it and nobody decided yet.
fn on_the_table(conn: &Connection, thread: &str) -> Option<String> {
    let route: String = conn.query_row("SELECT route FROM chat_messages WHERE thread_id = ?1 AND role = 'assistant' ORDER BY created_at DESC, rowid DESC LIMIT 1", params![thread], |r| r.get(0)).ok()?;
    let route: Value = serde_json::from_str(&route).ok()?;
    let mut id = route["jobs"].as_array()?.iter().rev().find_map(|j| j["execution_id"].as_str())?.to_string();
    // Follow it to its newest version: it may have been changed or retried from its card.
    while let Ok(next) = conn.query_row("SELECT id FROM executions WHERE json_extract(plan,'$.revises') = ?1 OR json_extract(plan,'$.follows') = ?1 ORDER BY created_at DESC, rowid DESC LIMIT 1", params![id], |r| r.get::<_, String>(0)) {
        id = next;
    }
    let state: String = conn.query_row("SELECT state FROM executions WHERE id = ?1", params![id], |r| r.get(0)).ok()?;
    ["review_requested", "approved"].contains(&state.as_str()).then_some(id)
}

/// What the message asks for. None: it is a question, answer it as chat.
pub fn plan(conn: &Connection, thread: &str, text: &str) -> Option<Vec<Action>> {
    let actions = routing::understand(text, chrono::Local::now().date_naive(), &catalog(conn, Some(thread)));
    actions.iter().any(|a| !matches!(a, Action::Ask { .. })).then_some(actions)
}

fn say<'a>(l: Lang, es: &'a str, en: &'a str) -> &'a str {
    if l == Lang::Es { es } else { en }
}

/// A title for the work: the request itself, tidy.
fn title_of(request: &str) -> String {
    let t = short(request.trim_start_matches(['¿', '¡']), 70);
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn short(s: &str, n: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= n { one } else { format!("{}...", one.chars().take(n - 3).collect::<String>().trim_end()) }
}

/// "2026-12-24" as people say it.
fn day(l: Lang, date: &str) -> String {
    let Ok(d) = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d") else { return date.into() };
    let today = chrono::Local::now().date_naive();
    match (d - today).num_days() {
        0 => return say(l, "hoy", "today").into(),
        1 => return say(l, "mañana", "tomorrow").into(),
        _ => {}
    }
    use chrono::Datelike;
    let es = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];
    let mes = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
    if l == Lang::Es {
        format!("el {} {} de {}", es[d.weekday().num_days_from_monday() as usize], d.day(), mes[d.month0() as usize])
    } else {
        d.format("%A %-d %B").to_string()
    }
}

/// One line of the reply: what was done, and how to take it back.
fn done(kind: &str, label: String, id: Option<&str>, undo: Value) -> Value {
    json!({"kind": kind, "label": label, "id": id, "undo": undo})
}

fn ensure_inbox(conn: &Connection) -> Result<(), String> {
    conn.execute(
        "INSERT OR IGNORE INTO projects (id, name, department, status, description, priority, created_at, updated_at, is_sample) VALUES (?1,'Inbox','studio','active','Tasks that belong to no project yet.','medium',?2,?2,0)",
        params![INBOX, db::now()],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Actions on the studio's own data. Returns the line for the reply.
fn apply(conn: &Connection, l: Lang, a: &Action, current_project: Option<&str>, whole: &str) -> Result<Value, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let now = db::now();
    let pname = |id: &str| -> String { conn.query_row("SELECT name FROM projects WHERE id = ?1", params![id], |r| r.get(0)).unwrap_or_default() };
    match a {
        Action::CreateTask { title, project_id, due } => {
            let pid = project_id.as_deref().or(current_project).unwrap_or(INBOX);
            if pid == INBOX {
                ensure_inbox(conn)?;
            }
            let id = uid();
            let due = due.map(|d| d.to_string());
            conn.execute("INSERT INTO tasks (id, project_id, title, description, status, priority, due, created_at, is_sample, source) VALUES (?1,?2,?3,'','backlog','medium',?4,?5,0,'chat')", params![id, pid, title, due, now]).map_err(e)?;
            log_activity(conn, Some(pid), "task", &id, "created", "human", json!({"from": "chat"}));
            let wh = if pid == INBOX { String::new() } else { format!(" · {}", pname(pid)) };
            let d = due.map(|d| format!(" · {}", day(l, &d))).unwrap_or_default();
            Ok(done("task", format!("{}: {title}{wh}{d}", say(l, "Tarea creada", "Task added")), Some(&id), json!({"do": "delete_task", "id": id})))
        }
        Action::CompleteTask { query } => {
            let q = chat::tokens(query);
            let rows: Vec<(String, String, String, String)> = conn.prepare("SELECT id, title, status, project_id FROM tasks WHERE status != 'done' AND is_sample = 0").and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|r| r.flatten().collect())).map_err(e)?;
            let mut hits: Vec<(usize, &(String, String, String, String))> = rows.iter().map(|r| (chat::overlap(&q, &r.1), r)).filter(|h| h.0 > 0).collect();
            hits.sort_by(|a, b| b.0.cmp(&a.0));
            match hits.as_slice() {
                [] => Err(format!("{} \"{query}\".", say(l, "No encuentro ninguna tarea abierta que se parezca a", "I found no open task like"))),
                [a, b, ..] if a.0 == b.0 => Err(format!("{} {}.", say(l, "Hay más de una tarea que encaja. ¿Cuál de estas?", "More than one task fits. Which one?"), hits.iter().take_while(|h| h.0 == a.0).take(4).map(|h| format!("\"{}\"", h.1 .1)).collect::<Vec<_>>().join(", "))),
                [(_, t), ..] => {
                    conn.execute("UPDATE tasks SET status = 'done', completed_at = ?2 WHERE id = ?1", params![t.0, now]).map_err(e)?;
                    log_activity(conn, Some(&t.3), "task", &t.0, "status_changed", "human", json!({"to": "done", "from": t.2}));
                    Ok(done("task", format!("{}: {}", say(l, "Hecha", "Done"), t.1), Some(&t.0), json!({"do": "task_status", "id": t.0, "status": t.2})))
                }
            }
        }
        Action::CreateProject { name, path } => {
            if let Ok(id) = conn.query_row("SELECT id FROM projects WHERE lower(name) = lower(?1) AND archived_at IS NULL AND is_sample = 0", params![name], |r| r.get::<_, String>(0)) {
                return Ok(done("project", format!("{}: {name}", say(l, "Ese proyecto ya existe", "That project already exists")), Some(&id), Value::Null));
            }
            let path = path.as_ref().map(|p| expand(p));
            if let Some(p) = &path {
                if !std::path::Path::new(p).is_dir() {
                    return Err(format!("{} {p}. {}", say(l, "No existe la carpeta", "There is no folder at"), say(l, "No he creado el proyecto.", "I did not create the project.")));
                }
            }
            let (room, _, _) = chat::owner_department(whole, "studio");
            let room = room_named(whole).unwrap_or(if room == "studio" { "design".into() } else { room });
            // A client named in the message owns the project.
            let low = routing::fold(whole);
            let client: Option<(String, String)> = conn.prepare("SELECT id, name FROM clients WHERE is_sample = 0").and_then(|mut s| s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map(|r| r.flatten().collect::<Vec<_>>())).unwrap_or_default().into_iter().find(|c| c.1.chars().count() >= 4 && low.contains(&routing::fold(&c.1)));
            let id = uid();
            conn.execute("INSERT INTO projects (id, name, department, status, client_id, description, priority, created_at, updated_at, is_sample, workspace_path, adapter_kind) VALUES (?1,?2,?3,'active',?4,'','medium',?5,?5,0,?6,?7)", params![id, name, room, client.as_ref().map(|c| &c.0), now, path, if path.is_some() { "folder" } else { "none" }]).map_err(e)?;
            log_activity(conn, Some(&id), "project", &id, "created", "human", json!({"from": "chat"}));
            let mut label = format!("{}: {name} · {}", say(l, "Proyecto creado", "Project created"), chat::dept(&room).map(|d| d.name).unwrap_or(&room));
            if let Some(c) = client { label.push_str(&format!(" · {}", c.1)); }
            if let Some(p) = &path { label.push_str(&format!(" · {p}")); }
            Ok(done("project", label, Some(&id), json!({"do": "remove_project", "id": id})))
        }
        Action::CreateClient { name, company, email } => {
            let id = uid();
            conn.execute("INSERT INTO clients (id, name, company, email, status, notes, created_at, is_sample) VALUES (?1,?2,?3,?4,'active','',?5,0)", params![id, name, company.clone().unwrap_or_default(), email.clone().unwrap_or_default(), now]).map_err(e)?;
            log_activity(conn, None, "client", &id, "created", "human", json!({"from": "chat"}));
            let extra: Vec<String> = [company.clone(), email.clone()].into_iter().flatten().collect();
            Ok(done("client", format!("{}: {name}{}", say(l, "Cliente añadido", "Client added"), if extra.is_empty() { String::new() } else { format!(" · {}", extra.join(" · ")) }), Some(&id), json!({"do": "delete_client", "id": id})))
        }
        Action::CreateEvent { title, date, time, event } => {
            let id = uid();
            conn.execute("INSERT INTO calendar_events (id, title, date, kind, notes, is_sample) VALUES (?1,?2,?3,?4,?5,0)", params![id, title, date.to_string(), event, time.clone().unwrap_or_default()]).map_err(e)?;
            Ok(done("event", format!("{}: {title} · {}{}", say(l, "En la agenda", "In the agenda"), day(l, &date.to_string()), time.as_ref().map(|t| format!(" {} {t}", say(l, "a las", "at"))).unwrap_or_default()), Some(&id), json!({"do": "delete_event", "id": id})))
        }
        Action::CreateIdea { title } => {
            let id = uid();
            conn.execute("INSERT INTO ideas (id, title, body, tags, status, created_at, is_sample) VALUES (?1,?2,'','','spark',?3,0)", params![id, title, now]).map_err(e)?;
            Ok(done("idea", format!("{}: {title}", say(l, "Idea guardada", "Idea saved")), Some(&id), json!({"do": "delete_idea", "id": id})))
        }
        Action::Remember { text, project_id } => {
            let id = uid();
            let pid = project_id.as_deref().or(current_project);
            conn.execute("INSERT INTO decisions (id, project_id, title, decision, rationale, status, decided_by, decided_at) VALUES (?1,?2,?3,?4,'told in chat','accepted','human',?5)", params![id, pid, short(text, 80), text, now]).map_err(e)?;
            log_activity(conn, pid, "decision", &id, "created", "human", json!({"from": "chat"}));
            let wh = pid.map(|p| format!(" · {}", pname(p))).unwrap_or_default();
            Ok(done("memory", format!("{}: {}{wh}", say(l, "Lo tendré en cuenta", "Noted for everyone"), short(text, 120)), Some(&id), json!({"do": "forget", "id": id})))
        }
        Action::SetMode { mode } => {
            let was = office::mode(conn);
            db::set_setting(conn, "office_mode", mode.as_str());
            let name = match (l, mode.as_str()) { (Lang::Es, "economy") => "económico: solo recursos locales y gratis", (Lang::Es, "quality") => "calidad: primero el ejecutor más fuerte que hayas permitido", (Lang::Es, _) => "turbo: local para lo fácil, ejecutores permitidos para lo difícil", (_, "economy") => "economy: local and free only", (_, "quality") => "quality: the strongest executor you allowed goes first", _ => "turbo: local for easy work, allowed executors for hard work" };
            Ok(done("mode", format!("{} {name}", say(l, "Modo", "Mode")), None, json!({"do": "mode", "mode": was})))
        }
        _ => Err("not a studio action".into()),
    }
}

fn expand(p: &str) -> String {
    match (p.strip_prefix("~/"), std::env::var("HOME")) {
        (Some(rest), Ok(h)) => format!("{h}/{rest}"),
        _ => p.to_string(),
    }
}

/// The room said by its name wins over keywords: "... en App Factory".
fn room_named(text: &str) -> Option<String> {
    let t = routing::fold(text);
    [("game lab", "game"), ("video production", "video"), ("app factory", "app"), ("design & research", "design"), ("client services", "clients"), ("media & social", "media"), ("ai lab", "ai")].iter().find(|(n, _)| t.contains(n)).map(|(_, id)| id.to_string())
}

/// The day at a glance, from the database. No model, no guesses.
pub fn status(conn: &Connection, l: Lang) -> String {
    let today = chrono::Local::now().date_naive();
    let until = (today + chrono::Duration::days(3)).to_string();
    let rows = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> Vec<(String, String, String)> {
        conn.prepare(sql).and_then(|mut s| s.query_map(p, |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get::<_, Option<String>>(2)?.unwrap_or_default()))).map(|r| r.flatten().collect())).unwrap_or_default()
    };
    let mut out = String::new();
    let mut section = |title: &str, items: Vec<String>| {
        if !items.is_empty() {
            out.push_str(&format!("**{title}**\n{}\n\n", items.iter().map(|i| format!("- {i}")).collect::<Vec<_>>().join("\n")));
        }
    };
    section(say(l, "Te esperan", "Waiting for you"), rows("SELECT title, agent_name, '' FROM executions WHERE state = 'review_requested' ORDER BY created_at DESC LIMIT 6", &[]).into_iter().map(|r| format!("{} ({})", r.0, r.1)).collect());
    section(say(l, "En marcha", "Being worked on"), rows("SELECT title, agent_name, '' FROM executions WHERE state IN ('received','running') ORDER BY created_at LIMIT 6", &[]).into_iter().map(|r| format!("{} ({})", r.0, r.1)).collect());
    section(say(l, "Agenda", "Agenda"), rows("SELECT title, date, notes FROM calendar_events WHERE is_sample = 0 AND date >= ?1 AND date <= ?2 ORDER BY date, notes LIMIT 8", &[&today.to_string(), &until]).into_iter().map(|r| format!("{}{}: {}", day(l, &r.1), if r.2.len() == 5 && r.2.contains(':') { format!(" {}", r.2) } else { String::new() }, r.0)).collect());
    let open: i64 = conn.query_row("SELECT COUNT(*) FROM tasks WHERE status != 'done' AND is_sample = 0", [], |r| r.get(0)).unwrap_or(0);
    let tasks = rows("SELECT t.title, t.due, p.name FROM tasks t JOIN projects p ON p.id = t.project_id WHERE t.status != 'done' AND t.is_sample = 0 AND p.archived_at IS NULL ORDER BY (t.due IS NULL), t.due, CASE t.priority WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END, t.created_at LIMIT 6", &[]);
    let title = if open > 6 { format!("{} (6 {} {open})", say(l, "Tareas", "Tasks"), say(l, "de", "of")) } else { say(l, "Tareas", "Tasks").to_string() };
    section(&title, tasks.into_iter().map(|r| {
        let due = if r.1.is_empty() { String::new() } else if r.1 < today.to_string() { format!(" · {} {}", say(l, "vencía", "was due"), day(l, &r.1)) } else { format!(" · {}", day(l, &r.1)) };
        format!("{} · {}{due}", r.0, r.2)
    }).collect());
    if out.is_empty() {
        out = say(l, "No hay nada pendiente: ni tareas, ni agenda en los próximos días, ni trabajo esperando tu visto bueno.", "Nothing is pending: no tasks, nothing in the agenda for the next days, and no work waiting for you.").to_string();
    }
    out.trim_end().to_string()
}

struct Started {
    job: Value,
    line: String,
    failed: bool,
}

/// Starts one piece of work and says who has it.
fn delegate(app: &tauri::AppHandle, l: Lang, o: Order, who: &str) -> Started {
    let playbook = o.playbook.clone();
    let what = o.title.clone().unwrap_or_else(|| exec::playbook_title(&o.playbook).to_string());
    let order = json!({"playbook": o.playbook, "project_id": o.project_id, "request": o.request, "agent_id": o.agent_id, "title": o.title, "complexity": o.complexity, "revises": o.revises});
    match exec::start(app, o) {
        Ok(v) if v.get("needs_model_approval").is_some() => {
            let n = &v["needs_model_approval"];
            Started { job: json!({"title": what, "agent": who, "order": order, "needs": n}), failed: false, line: format!("{who}: {}", say(l, "puedo hacerlo, pero primero elige con qué modelo.", "I can do it, but first choose which model to use.")) }
        }
        Ok(v) => Started { job: json!({"title": what, "agent": who, "execution_id": v["id"]}), failed: false, line: format!("{who} {}", say(l, "se pone con ello. Puedes seguir pidiendo cosas.", "is on it. You can keep asking for things.")) },
        Err(e) => {
            let allow = playbook == "code.change" && e.contains("not allowed");
            let no_model = e.contains("eligible model");
            let line = if allow { say(l, "Para cambiar código necesito tu permiso para usar Claude Code. Gasta de tu cuenta de Claude y trabaja en una copia, nunca en tu repositorio.", "To change code I need your permission to use Claude Code. It uses your Claude account and works on a copy, never on your repository.").to_string() }
                else if no_model { say(l, "Ahora mismo no hay ningún modelo que pueda hacerlo. Enciende Ollama en Rayito o permite uno de tus ejecutores.", "No model can do it right now. Start Ollama on Rayito or allow one of your executors.").to_string() }
                else { format!("{} {e}", say(l, "No he podido empezar:", "I could not start:")) };
            Started { job: json!({"title": what, "agent": who, "order": order, "allow": allow || no_model, "error": e}), failed: !allow && !no_model, line }
        }
    }
}

/// Carries out the plan and writes both sides of the conversation.
pub fn perform(app: &tauri::AppHandle, thread_id: &str, department: &str, project_id: Option<&str>, text: &str, actions: Vec<Action>, work_model: Option<String>) -> Result<Value, String> {
    let l = routing::language(text);
    let db = app.state::<Db>();
    let user_id = uid();
    let mut lines: Vec<String> = vec![];
    let mut items: Vec<Value> = vec![];
    let mut orders: Vec<(Order, String)> = vec![];
    let mut revise: Option<(String, String)> = None;
    let mut decide: Option<(String, &'static str)> = None;
    let mut stop = false;
    let mut remembered = false;
    let mut route;
    {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        conn.execute("INSERT INTO chat_messages (id, thread_id, role, content, created_at) VALUES (?1,?2,'user',?3,?4)", params![user_id, thread_id, text, db::now()]).map_err(|e| e.to_string())?;
        route = chat::build_route(&conn, department, project_id, text, None);
        let several = actions.len() > 1;
        let cat = catalog(&conn, None);
        for a in &actions {
            match a {
                Action::Status => lines.push(status(&conn, l)),
                Action::Stop => stop = true,
                Action::Undo => match undo_last(&conn, thread_id) {
                    Ok(0) | Err(_) => lines.push(say(l, "No hay nada reciente que deshacer.", "There is nothing recent to undo.").into()),
                    Ok(_) => lines.push(say(l, "Deshecho.", "Undone.").into()),
                },
                Action::Approve | Action::Reject => {
                    if let Some(id) = on_the_table(&conn, thread_id) {
                        decide = Some((id, if *a == Action::Approve { "approved" } else { "rejected" }));
                    }
                }
                Action::Revise { note } => revise = on_the_table(&conn, thread_id).map(|id| (id, note.clone())),
                Action::Delegate { request, project_id: named, code, complexity } => {
                    let r = if several { chat::build_route(&conn, department, project_id, request, None) } else { route.clone() };
                    let pid = named.clone().or(project_id.map(String::from)).or(r["project_id"].as_str().map(String::from));
                    // A fixed playbook with real tools beats an open request.
                    if let Some((pb, p, req)) = exec::work_intent(&conn, &r, request).filter(|_| !code) {
                        let room = exec::playbook_department(pb).unwrap_or("studio");
                        let who = conn.query_row("SELECT name FROM agents WHERE lead_of = ?1", params![room], |r| r.get::<_, String>(0)).unwrap_or_else(|_| "Nora".into());
                        orders.push((Order { playbook: pb.into(), project_id: p, request: req, model: work_model.clone(), ..Order::default() }, who));
                        continue;
                    }
                    let room = if *code { "app".to_string() } else { room_for(&conn, department, &r, pid.as_deref()) };
                    // Someone called by name does it. Otherwise the room decides.
                    let called = routing::person_in(request, &cat).or(routing::person_in(text, &cat)).map(|p| json!({"id": p.id, "name": p.name}));
                    let room = called.as_ref().and_then(|p| conn.query_row("SELECT IFNULL(lead_of, department) FROM agents WHERE id = ?1", params![p["id"].as_str()], |r| r.get::<_, String>(0)).ok()).filter(|d| !*code && exec::has_open_work(d)).unwrap_or(room);
                    let agent = match called {
                        Some(p) => p,
                        None => busy_aware(&conn, &room, chat::pick_agent(&conn, &room, request).0, &orders),
                    };
                    let who = agent["name"].as_str().unwrap_or("Nora").to_string();
                    orders.push((Order {
                        playbook: if *code { "code.change".into() } else { format!("work.{room}") },
                        project_id: pid, request: request.clone(), model: work_model.clone(), agent_id: agent["id"].as_str().map(String::from),
                        title: Some(title_of(request)), complexity: Some(complexity.as_str().into()), ..Order::default()
                    }, who));
                }
                Action::Ask { .. } => {}
                other => match apply(&conn, l, other, project_id, text) {
                    Ok(v) => {
                        remembered |= matches!(other, Action::Remember { .. });
                        items.push(v);
                    }
                    Err(e) => lines.push(e),
                },
            }
        }
    }
    let mut jobs: Vec<Value> = vec![];
    let mut failed = false;
    let mut said: Vec<String> = vec![];
    for (o, who) in orders {
        let s = delegate(app, l, o, &who);
        failed |= s.failed;
        if !said.contains(&s.line) {
            said.push(s.line);
        }
        jobs.push(s.job);
    }
    if let Some((id, note)) = revise {
        let who = { let c = db.0.lock().map_err(|e| e.to_string())?; exec::get(&c, &id).and_then(|e| e["agent_name"].as_str().map(String::from)).unwrap_or_else(|| "Nora".into()) };
        match exec::exec_revise(app.clone(), id.clone(), note) {
            Ok(v) if v.get("needs_model_approval").is_some() => {
                jobs.push(json!({"title": short(text, 70), "agent": who, "needs": v["needs_model_approval"], "revise": {"id": id, "note": text}}));
                said.push(format!("{who}: {}", say(l, "elige con qué modelo hago la nueva versión.", "choose which model writes the new version.")));
            }
            Ok(v) => {
                jobs.push(json!({"title": short(text, 70), "agent": who, "execution_id": v["id"]}));
                said.push(format!("{who} {}", say(l, "prepara otra versión. La anterior se guarda.", "is making a new version. The earlier one is kept.")));
            }
            Err(e) => { failed = true; said.push(e); }
        }
    }
    if let Some((id, d)) = decide {
        match exec::exec_review(app.clone(), app.state::<Db>(), id, d.into(), None) {
            Ok(_) => said.push(if d == "approved" { say(l, "Guardado como bueno. No se ha enviado ni publicado nada.", "Kept as final. Nothing was sent or published.").into() } else { say(l, "Descartado.", "Discarded.").into() }),
            Err(_) => said.push(say(l, "Eso ya estaba decidido.", "That was already decided.").into()),
        }
    }
    if stop {
        let n = exec::running_ids().into_iter().filter(|id| exec::exec_cancel(id.clone())).count();
        said.push(match n { 0 => say(l, "No había nada en marcha.", "Nothing was running.").into(), 1 => say(l, "Parado.", "Stopped.").into(), n => format!("{} {n}.", say(l, "Parados los", "Stopped all")) });
    }
    if remembered {
        crate::memory::request_sync(app);
    }
    lines.extend(said);
    if lines.is_empty() && !items.is_empty() {
        lines.push(say(l, "Hecho.", "Done.").into());
    }
    if lines.is_empty() {
        lines.push(say(l, "No he sabido qué hacer con eso. Dímelo de otra forma.", "I did not know what to do with that. Try saying it another way.").into());
    }
    route["actions"] = json!(items);
    route["jobs"] = json!(jobs);
    route["conductor"] = json!(true);
    let aid = uid();
    let status = if failed { "failed" } else { "done" };
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("INSERT INTO chat_messages (id, thread_id, role, content, route, status, created_at) VALUES (?1,?2,'assistant',?3,?4,?5,?6)", params![aid, thread_id, lines.join("\n\n"), route.to_string(), status, db::now()]).map_err(|e| e.to_string())?;
    let _ = conn.execute("UPDATE chat_threads SET updated_at = ?2 WHERE id = ?1", params![thread_id, db::now()]);
    let out = json!({"thread_id": thread_id, "user": chat::message_json(&conn, &user_id), "assistant": chat::message_json(&conn, &aid)});
    drop(conn);
    chat::emit(app, thread_id, &aid, status, "");
    let _ = app.emit("studio://data-changed", ());
    Ok(out)
}

/// The room for an open request: the one asked in, the one the words point to, or the project's.
fn room_for(conn: &Connection, asked_in: &str, route: &Value, pid: Option<&str>) -> String {
    let owner = route["owner_department"].as_str().unwrap_or("studio");
    if asked_in != "studio" {
        return owner.to_string();
    }
    if owner != "studio" {
        return owner.to_string();
    }
    pid.and_then(|p| conn.query_row("SELECT department FROM projects WHERE id = ?1", params![p], |r| r.get::<_, String>(0)).ok()).filter(|d| chat::dept(d).is_some()).unwrap_or_else(|| "studio".into())
}

/// Two jobs for the same room go to two people when there is someone free.
fn busy_aware(conn: &Connection, room: &str, first: Option<Value>, given: &[(Order, String)]) -> Value {
    let first = first.unwrap_or_else(|| json!({"id": "agent-nora", "name": "Nora"}));
    let busy = |id: &str| {
        given.iter().any(|(o, _)| o.agent_id.as_deref() == Some(id))
            || conn.query_row("SELECT COUNT(*) FROM executions WHERE agent_id = ?1 AND state IN ('received','running')", params![id], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0
    };
    if !busy(first["id"].as_str().unwrap_or("")) {
        return first;
    }
    conn.prepare("SELECT id, name FROM agents WHERE department = ?1 AND enabled = 1 ORDER BY (lead_of IS NULL), name")
        .and_then(|mut s| s.query_map(params![room], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map(|r| r.flatten().collect::<Vec<_>>()))
        .unwrap_or_default()
        .into_iter()
        .find(|a| !busy(&a.0))
        .map(|a| json!({"id": a.0, "name": a.1}))
        .unwrap_or(first)
}

fn edit_route<T>(conn: &Connection, message_id: &str, f: impl FnOnce(&mut Value) -> Result<T, String>) -> Result<T, String> {
    let raw: String = conn.query_row("SELECT route FROM chat_messages WHERE id = ?1", params![message_id], |r| r.get(0)).map_err(|e| e.to_string())?;
    let mut route: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let out = f(&mut route)?;
    conn.execute("UPDATE chat_messages SET route = ?2 WHERE id = ?1", params![message_id, route.to_string()]).map_err(|e| e.to_string())?;
    Ok(out)
}

fn take_back(conn: &Connection, u: &Value) -> Result<(), String> {
    let id = u["id"].as_str().unwrap_or("");
    let run = |sql: &str| conn.execute(sql, params![id]).map(|_| ()).map_err(|e| e.to_string());
    match u["do"].as_str().unwrap_or("") {
        "delete_task" => run("DELETE FROM tasks WHERE id = ?1"),
        "task_status" => conn.execute("UPDATE tasks SET status = ?2, completed_at = NULL WHERE id = ?1", params![id, u["status"].as_str().unwrap_or("backlog")]).map(|_| ()).map_err(|e| e.to_string()),
        "remove_project" => crate::commands::remove_or_archive_project(conn, id),
        "delete_client" => run("UPDATE projects SET client_id = NULL WHERE client_id = ?1").and_then(|_| run("DELETE FROM clients WHERE id = ?1")),
        "delete_event" => run("DELETE FROM calendar_events WHERE id = ?1"),
        "delete_idea" => run("DELETE FROM ideas WHERE id = ?1"),
        "forget" => run("DELETE FROM decisions WHERE id = ?1"),
        "mode" => {
            db::set_setting(conn, "office_mode", u["mode"].as_str().unwrap_or("turbo"));
            Ok(())
        }
        _ => Err("this cannot be undone".into()),
    }
}

/// "Undo": everything the latest message of this conversation did, if it can be taken back.
fn undo_last(conn: &Connection, thread: &str) -> Result<usize, String> {
    let id: String = conn.query_row("SELECT id FROM chat_messages WHERE thread_id = ?1 AND role = 'assistant' ORDER BY created_at DESC, rowid DESC LIMIT 1", params![thread], |r| r.get(0)).map_err(|e| e.to_string())?;
    edit_route(conn, &id, |route| {
        let mut n = 0;
        for item in route["actions"].as_array_mut().into_iter().flatten().rev() {
            if item["undone"] != true && !item["undo"].is_null() {
                take_back(conn, &item["undo"])?;
                item["undone"] = json!(true);
                n += 1;
            }
        }
        Ok(n)
    })
}

#[tauri::command]
pub fn conductor_undo(app: tauri::AppHandle, db: State<Db>, message_id: String, index: usize) -> Result<(), String> {
    let forgot = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        edit_route(&conn, &message_id, |route| {
            let item = route["actions"].get_mut(index).ok_or("nothing to undo")?;
            if item["undone"] == true || item["undo"].is_null() {
                return Err("nothing to undo".into());
            }
            take_back(&conn, &item["undo"])?;
            item["undone"] = json!(true);
            Ok(item["undo"]["do"] == "forget")
        })?
    };
    if forgot {
        crate::memory::request_sync(&app);
    }
    let _ = app.emit("studio://data-changed", ());
    Ok(())
}

/// The person chose the model (or allowed the executor) from the message: start what was waiting.
#[tauri::command]
pub fn conductor_start(app: tauri::AppHandle, db: State<Db>, message_id: String, index: usize, model: Option<String>) -> Result<Value, String> {
    let job = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        edit_route(&conn, &message_id, |r| Ok(r["jobs"].get(index).cloned().ok_or("that work is no longer waiting")?))?
    };
    if job["execution_id"].is_string() {
        return Err("it has already started".into());
    }
    let text = |v: &Value| v.as_str().map(String::from);
    let v = if let Some(id) = job["revise"]["id"].as_str() {
        let mut o = { let c = db.0.lock().map_err(|e| e.to_string())?; let e = exec::get(&c, id).ok_or("the earlier version is gone")?; Order { playbook: text(&e["playbook"]).unwrap_or_default(), project_id: text(&e["project_id"]), agent_id: text(&e["agent_id"]), title: text(&e["title"]), revises: Some(id.to_string()), ..Order::default() } };
        o.request = text(&job["revise"]["note"]).unwrap_or_default();
        o.model = model;
        exec::start(&app, o)?
    } else {
        let o = &job["order"];
        exec::start(&app, Order { playbook: text(&o["playbook"]).unwrap_or_default(), project_id: text(&o["project_id"]), request: text(&o["request"]).unwrap_or_default(), model, agent_id: text(&o["agent_id"]), title: text(&o["title"]), complexity: text(&o["complexity"]), revises: text(&o["revises"]), follows: None })?
    };
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    edit_route(&conn, &message_id, |r| {
        let j = &mut r["jobs"][index];
        if v.get("needs_model_approval").is_some() {
            j["needs"] = v["needs_model_approval"].clone();
            j["allow"] = json!(false);
        } else {
            j["execution_id"] = v["id"].clone();
            j["needs"] = Value::Null;
            j["allow"] = json!(false);
        }
        Ok(())
    })?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let dir = std::env::temp_dir().join(format!("sos_con_{}", uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = crate::db::init(&dir);
        c.execute("INSERT INTO clients (id, name, company, status, created_at, is_sample) VALUES ('c1','Alejandro','Compro Oro','active','x',0)", []).unwrap();
        c.execute("INSERT INTO projects (id, name, department, status, client_id, description, priority, created_at, updated_at, is_sample) VALUES ('p1','Compro Oro web','clients','active','c1','','medium','x','x',0)", []).unwrap();
        c
    }
    fn count(c: &Connection, t: &str) -> i64 {
        c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0)).unwrap()
    }
    fn go(c: &Connection, text: &str) -> Result<Value, String> {
        let a = plan(c, "none", text).expect(text).remove(0);
        apply(c, routing::language(text), &a, None, text)
    }

    #[test]
    fn every_studio_action_can_be_taken_back() {
        let c = conn();
        for (text, table) in [("crea una tarea para renovar el dominio", "tasks"), ("añade un cliente Marta Ruiz, marta@ruiz.es", "clients"), ("reunión con Alejandro mañana a las 10", "calendar_events"), ("idea: un juego de pesca", "ideas"), ("recuerda que los textos van sin emojis", "decisions")] {
            let before = count(&c, table);
            let v = go(&c, text).unwrap();
            assert_eq!(count(&c, table), before + 1, "{text}");
            take_back(&c, &v["undo"]).unwrap();
            assert_eq!(count(&c, table), before, "{text} undone");
        }
    }

    #[test]
    fn a_task_goes_to_the_named_project_or_to_the_inbox() {
        let c = conn();
        go(&c, "crea una tarea para revisar precios de Alejandro mañana").unwrap();
        go(&c, "tengo que llamar al gestor").unwrap();
        let rows: Vec<(String, String, Option<String>)> = c.prepare("SELECT title, project_id, due FROM tasks ORDER BY title").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().flatten().collect();
        assert_eq!((rows[0].0.as_str(), rows[0].1.as_str()), ("Llamar al gestor", INBOX));
        assert_eq!(rows[1].1, "p1");
        assert!(rows[1].2.is_some());
        let v = go(&c, "marca llamar al gestor como hecha").unwrap();
        assert!(v["label"].as_str().unwrap().contains("Llamar al gestor"));
        take_back(&c, &v["undo"]).unwrap();
        assert_eq!(c.query_row("SELECT status FROM tasks WHERE title = 'Llamar al gestor'", [], |r| r.get::<_, String>(0)).unwrap(), "backlog");
        assert!(go(&c, "marca comprar pan como hecha").is_err(), "nothing is guessed");
    }

    #[test]
    fn projects_get_a_room_a_client_and_only_real_folders() {
        let c = conn();
        go(&c, "crea un proyecto llamado Marea en Game Lab").unwrap();
        assert_eq!(c.query_row("SELECT department FROM projects WHERE name = 'Marea'", [], |r| r.get::<_, String>(0)).unwrap(), "game");
        let n = count(&c, "projects");
        go(&c, "crea un proyecto llamado Marea").unwrap();
        assert_eq!(count(&c, "projects"), n, "no duplicates");
        assert!(go(&c, "crea un proyecto llamado Fantasma en /no/existe/aqui").is_err());
        assert_eq!(count(&c, "projects"), n);
    }

    #[test]
    fn status_tells_what_is_there_and_nothing_else() {
        let c = conn();
        assert!(status(&c, Lang::En).starts_with("Nothing is pending"));
        go(&c, "crea una tarea para renovar el dominio hoy").unwrap();
        go(&c, "reunión con Alejandro mañana a las 10").unwrap();
        c.execute("INSERT INTO executions (id, department, agent_name, playbook, title, state, created_at) VALUES ('e','media','Coco','work.media','Post de Navidad','review_requested','x')", []).unwrap();
        let s = status(&c, Lang::Es);
        assert!(s.contains("Post de Navidad (Coco)") && s.contains("Renovar el dominio") && s.contains("mañana 10:00: Reunión con Alejandro"), "{s}");
    }

    #[test]
    fn a_finished_piece_is_on_the_table_only_in_its_conversation() {
        let c = conn();
        c.execute("INSERT INTO chat_threads (id, department, created_at, updated_at) VALUES ('t','studio','x','x')", []).unwrap();
        c.execute("INSERT INTO executions (id, department, playbook, title, state, created_at) VALUES ('e1','media','work.media','Post','review_requested','x')", []).unwrap();
        c.execute("INSERT INTO chat_messages (id, thread_id, role, content, route, created_at) VALUES ('m','t','assistant','ok','{\"jobs\":[{\"execution_id\":\"e1\"}]}','x')", []).unwrap();
        assert_eq!(on_the_table(&c, "t").as_deref(), Some("e1"));
        assert!(matches!(plan(&c, "t", "más corto").unwrap()[0], Action::Revise { .. }));
        assert!(plan(&c, "other", "más corto").is_none());
        c.execute("INSERT INTO executions (id, department, playbook, title, state, plan, created_at) VALUES ('e2','media','work.media','Post','review_requested','{\"revises\":\"e1\"}','y')", []).unwrap();
        assert_eq!(on_the_table(&c, "t").as_deref(), Some("e2"), "the newest version");
        c.execute("UPDATE executions SET state = 'running'", []).unwrap();
        assert!(plan(&c, "t", "más corto").is_none(), "nothing finished yet");
    }

    #[test]
    fn undo_takes_back_the_whole_last_message_once() {
        let c = conn();
        c.execute("INSERT INTO chat_threads (id, department, created_at, updated_at) VALUES ('t','studio','x','x')", []).unwrap();
        let a = go(&c, "crea una tarea para uno").unwrap();
        let b = go(&c, "idea: dos").unwrap();
        c.execute("INSERT INTO chat_messages (id, thread_id, role, content, route, created_at) VALUES ('m','t','assistant','ok',?1,'x')", params![json!({"actions": [a, b]}).to_string()]).unwrap();
        assert_eq!(undo_last(&c, "t"), Ok(2));
        assert_eq!((count(&c, "tasks"), count(&c, "ideas")), (0, 0));
        assert_eq!(undo_last(&c, "t"), Ok(0));
    }

    #[test]
    fn two_jobs_in_a_room_go_to_two_people() {
        let c = conn();
        c.execute("INSERT INTO agents (id, name, role, department, status, autonomy_level, provider, model, color, created_at) VALUES ('x2','Zoe','Copywriter','media','idle',1,'s','m','#000','x')", []).unwrap();
        let a = busy_aware(&c, "media", Some(json!({"id": "agent-coco", "name": "Coco"})), &[]);
        assert_eq!(a["name"], "Coco");
        let b = busy_aware(&c, "media", Some(json!({"id": "agent-coco", "name": "Coco"})), &[(Order { agent_id: Some("agent-coco".into()), ..Order::default() }, "Coco".into())]);
        assert_ne!(b["name"], "Coco");
    }
}
