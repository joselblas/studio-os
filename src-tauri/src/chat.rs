//! Shared department chat core.
//!
//! One orchestration path for all seven rooms: understand the request, decide which department
//! owns it, assemble evidence-based context, pick an agent persona and a model among the ones the
//! AI Lab has actually seen working, run it through the existing OpenCode integration, and persist
//! the answer together with the routing decision and measured usage.
//!
//! Hard rules: nothing is invented (no agents, skills, tools or models that are not in the
//! database or the scanned project), no paid model is used unless the user enabled it, a failure
//! is reported as a failure, and the chat never executes work. It proposes; a human turns a
//! proposal into a task.

use crate::db::{self, Db};
use crate::lab;
use crate::project_intel::{latest_snapshot, log_activity};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};
use uuid::Uuid;

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}
fn uid() -> String {
    Uuid::new_v4().to_string()
}

// ---------------------------------------------------------------------------------------
// Departments and routing (pure, unit tested)
// ---------------------------------------------------------------------------------------

pub struct Dept {
    pub id: &'static str,
    pub name: &'static str,
    pub scope: &'static str,
    pub keywords: &'static [&'static str],
}

pub const DEPTS: &[Dept] = &[
    Dept { id: "studio", name: "Studio Reception", scope: "General requests. The receptionist understands the request, finds the project or client, retrieves what the studio already knows and hands the work to the right room.", keywords: &[] },
    Dept { id: "game", name: "Game Lab", scope: "Game production: design, mechanics, characters, worlds, assets, engine work and playtesting.",
        keywords: &["juego", "game", "gameplay", "mecánica", "mecanica", "pixi", "sprite", "personaje", "character", "nivel", "level", "rig", "paralaje", "parallax", "escena", "cuentacolores", "marbles", "mundo", "zona"] },
    Dept { id: "video", name: "Video Production", scope: "Video projects: scripts, storyboards, editing workflows, assets, renders and deliverables.",
        keywords: &["video", "vídeo", "episodio", "episode", "guion", "script", "storyboard", "montaje", "edición", "edicion", "render", "ffmpeg", "corte", "locución", "doblaje", "youtube kids"] },
    Dept { id: "app", name: "App Factory", scope: "Software production: architecture, implementation, debugging, tests and releases.",
        keywords: &["app", "código", "codigo", "code", "bug", "error", "test", "build", "release", "refactor", "api", "deploy", "repo", "arquitectura", "architecture", "rust", "typescript", "capacitor"] },
    Dept { id: "design", name: "Design & Research", scope: "Design systems, UX research, design reviews, prototypes and design decisions.",
        keywords: &["diseño", "diseno", "design", "ux", "ui", "research", "investigación", "investigacion", "prototipo", "prototype", "wireframe", "usuario", "user", "accesibilidad", "sistema de diseño", "moodboard"] },
    Dept { id: "clients", name: "Client Services & Business", scope: "Clients, proposals, communications, commercial work, invoicing and business operations.",
        keywords: &["cliente", "client", "propuesta", "proposal", "presupuesto", "quote", "factura", "invoice", "contrato", "contract", "reunión", "reunion", "email", "negocio", "pricing", "tarifa"] },
    Dept { id: "media", name: "Media & Social", scope: "Content planning, social media production, publishing workflows and performance.",
        keywords: &["social", "instagram", "tiktok", "post", "contenido", "content", "publicar", "publish", "calendario editorial", "newsletter", "hashtag", "audiencia", "engagement"] },
    Dept { id: "ai", name: "AI Lab", scope: "Providers, models, benchmarks, routing, usage, costs and reliability.",
        keywords: &["modelo", "model", "benchmark", "provider", "proveedor", "token", "coste", "cost", "ollama", "opencode", "prompt", "routing", "latencia", "latency", "rayito", "capacidad"] },
];

pub fn dept(id: &str) -> Option<&'static Dept> {
    DEPTS.iter().find(|d| d.id == id)
}

/// Short keywords must be whole words: "ui" is not in "guion", nor "app" in "happy".
fn mentions(lower: &str, k: &str) -> bool {
    if k.chars().count() > 4 {
        return lower.contains(k);
    }
    lower.split(|c: char| !c.is_alphanumeric()).any(|w| w == k || (w.len() <= k.len() + 2 && w.trim_end_matches('s') == k))
}

fn hits(text: &str, d: &Dept) -> usize {
    let l = text.to_lowercase();
    d.keywords.iter().filter(|k| mentions(&l, k)).count()
}

/// Returns (owner department, handed_off, matched keywords of the owner).
pub fn owner_department(text: &str, current: &str) -> (String, bool, Vec<String>) {
    if current == "studio" {
        // Reception hands off on a single clear keyword hit; with none, the receptionist answers herself.
        let best = DEPTS.iter().filter(|d| d.id != "studio").map(|d| (d, hits(text, d))).max_by_key(|(_, h)| *h);
        if let Some((d, h)) = best {
            if h >= 1 {
                let l = text.to_lowercase();
                return (d.id.to_string(), true, d.keywords.iter().filter(|k| mentions(&l, k)).map(|k| k.to_string()).collect());
            }
        }
        return ("studio".into(), false, vec![]);
    }
    let cur_hits = dept(current).map(|d| hits(text, d)).unwrap_or(0);
    let mut best = (current.to_string(), cur_hits);
    for d in DEPTS.iter().filter(|d| d.id != current) {
        let h = hits(text, d);
        // A hand-off needs clear evidence: at least two keyword hits and strictly more than the current room.
        if h >= 2 && h > best.1 {
            best = (d.id.to_string(), h);
        }
    }
    let handoff = best.0 != current;
    let l = text.to_lowercase();
    let matched = dept(&best.0).map(|d| d.keywords.iter().filter(|k| mentions(&l, k)).map(|k| k.to_string()).collect()).unwrap_or_default();
    (best.0, handoff, matched)
}

pub fn classify_intent(text: &str) -> &'static str {
    let l = text.trim().to_lowercase();
    let first: String = l.split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    const TASK: &[&str] = &["crea", "crear", "create", "implementa", "implement", "arregla", "fix", "genera", "generate", "build", "añade", "añadir", "add", "ejecuta", "run", "refactoriza", "refactor", "escribe", "write", "integra", "integrate", "prepara", "prepare", "revisa", "review", "haz", "make", "actualiza", "update"];
    const PROPOSAL: &[&str] = &["propón", "propon", "propose", "planifica", "plan", "diseña", "disena", "sugiere", "suggest", "recomienda", "recommend"];
    if TASK.contains(&first.as_str()) {
        return "task";
    }
    if PROPOSAL.contains(&first.as_str()) || ["cómo debería", "como deberia", "how should", "what is the best way", "cuál es la mejor", "cual es la mejor", "estrategia", "approach"].iter().any(|p| l.contains(p)) {
        return "proposal";
    }
    "question"
}

const STOP: &[&str] = &["para", "como", "cómo", "esto", "esta", "este", "that", "this", "with", "from", "have", "what", "which", "where", "when", "about", "sobre", "tiene", "tengo", "hacer", "puedo", "debería", "deberia", "there", "their", "los", "las", "una", "uno", "del", "que", "qué"];

pub fn tokens(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 4 && !STOP.contains(w))
        .map(String::from)
        .collect()
}

pub fn overlap(a: &HashSet<String>, text: &str) -> usize {
    let b = tokens(text);
    a.iter().filter(|t| b.contains(*t) || b.iter().any(|w| w.len() > 5 && t.len() > 5 && (w.starts_with(t.as_str()) || t.starts_with(w.as_str())))).count()
}

/// Picks the most relevant paragraphs of a document for the question.
pub fn retrieve_paragraphs(content: &str, q: &HashSet<String>, n: usize, max_len: usize) -> Vec<String> {
    let mut scored: Vec<(usize, usize, String)> = content
        .split("\n\n")
        .enumerate()
        .map(|(i, p)| (overlap(q, p), i, p.trim().to_string()))
        .filter(|(s, _, p)| *s > 0 && !p.is_empty())
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().take(n).map(|(_, _, p)| p.chars().take(max_len).collect()).collect()
}

// ---------------------------------------------------------------------------------------
// Model selection: only models the AI Lab has seen work, free or local unless the user allows paid
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Candidate {
    pub model_ref: String,
    pub locality: String,
    pub free: bool,
    pub mean_score: Option<f64>,
    pub runs: i64,
}

pub fn model_candidates(conn: &Connection) -> Vec<Candidate> {
    let allow_paid = db::get_setting(conn, "chat_allow_paid").as_deref() == Some("1");
    let mut stmt = match conn.prepare(
        "SELECT m.id, m.locality, m.free,
                (SELECT AVG(score) FROM lab_runs r WHERE r.model_ref = m.id AND r.status = 'completed' AND r.score IS NOT NULL),
                (SELECT COUNT(*) FROM lab_runs r WHERE r.model_ref = m.id AND r.status = 'completed' AND r.score IS NOT NULL)
         FROM lab_models m
         WHERE m.blocked_reason IS NULL AND m.last_success IS NOT NULL AND m.availability IN ('available','listed')",
    ) {
        Ok(s) => s,
        Err(_) => return vec![],
    };
    let mut v: Vec<Candidate> = stmt
        .query_map([], |r| Ok(Candidate { model_ref: r.get(0)?, locality: r.get(1)?, free: r.get::<_, i64>(2)? == 1, mean_score: r.get(3)?, runs: r.get(4)? }))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();
    v.retain(|c| c.free || c.locality == "local" || allow_paid);
    // Models with no benchmark evidence are only used when the user picks them explicitly.
    v.retain(|c| c.runs > 0);
    v.sort_by(|a, b| {
        b.mean_score.unwrap_or(-1.0).partial_cmp(&a.mean_score.unwrap_or(-1.0)).unwrap_or(std::cmp::Ordering::Equal).then((a.locality != "local").cmp(&(b.locality != "local")))
    });
    v
}

// ---------------------------------------------------------------------------------------
// Context pack
// ---------------------------------------------------------------------------------------

pub struct Pack {
    pub text: String,
    pub used: Vec<Value>,
    pub tools: Vec<Value>,
}

const PACK_BUDGET: usize = 15_000;

fn push(text: &mut String, used: &mut Vec<Value>, kind: &str, title: &str, source: &str, body: &str) {
    if text.len() + body.len() > PACK_BUDGET {
        return;
    }
    text.push_str(&format!("\n### {title}\n{body}\n"));
    used.push(json!({"kind": kind, "title": title, "source": source, "chars": body.len()}));
}

pub fn build_pack(conn: &Connection, department: &str, project_id: Option<&str>, question: &str) -> Pack {
    let q = tokens(question);
    let mut text = String::new();
    let mut used = vec![];
    let mut tools = vec![];
    let d = dept(department);
    push(&mut text, &mut used, "room", &format!("Room: {}", d.map(|d| d.name).unwrap_or(department)), "studio", d.map(|d| d.scope).unwrap_or(""));

    if let Some(pid) = project_id {
        if let Ok((name, status, desc, goal, path)) = conn.query_row(
            "SELECT name, status, description, goal, workspace_path FROM projects WHERE id = ?1",
            params![pid],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?)),
        ) {
            push(&mut text, &mut used, "project", &format!("Project: {name}"), "projects", &format!("status: {status}\n{desc}\ngoal: {goal}\nworkspace: {}", path.unwrap_or_else(|| "none".into())));
        }
        if let Some((scanned, snap)) = latest_snapshot(conn, pid) {
            let g = &snap["git"];
            let qd = &snap["queue"];
            let mut s = format!(
                "scanned {scanned} (read-only adapter; states are what the project's own files claim, not verified by Studio OS)\ngit: branch {} head {} uncommitted paths: {}\nqueue: {} done, {} doing, {} todo, {} blocked\nstack: {}\n",
                g["branch"].as_str().unwrap_or("?"), g["head"].as_str().unwrap_or("?"), g["dirty_count"], qd["done"], qd["doing"], qd["todo"], qd["blocked"], snap["architecture"]["stack"].as_str().unwrap_or("unknown")
            );
            if let Some(items) = qd["items"].as_array() {
                let mut chosen: Vec<&Value> = items.iter().filter(|i| i["state"] == "doing").collect();
                let mut rel: Vec<(usize, &Value)> = items.iter().map(|i| (overlap(&q, i["full"].as_str().unwrap_or("")), i)).filter(|(s, _)| *s > 0).collect();
                rel.sort_by(|a, b| b.0.cmp(&a.0));
                chosen.extend(rel.into_iter().take(10).map(|(_, i)| i));
                chosen.dedup_by(|a, b| a["id"] == b["id"]);
                s.push_str("queue items (id | claimed state | owner | text):\n");
                for i in chosen.iter().take(14) {
                    s.push_str(&format!("{} | {} | {} | {}\n", i["id"].as_str().unwrap_or(""), i["state"].as_str().unwrap_or(""), i["owner"].as_str().unwrap_or(""), i["title"].as_str().unwrap_or("")));
                }
            }
            if let Some(ins) = snap["instructions"].as_array() {
                s.push_str("document dates (documents can be older than the queue and git history): ");
                s.push_str(&ins.iter().map(|d| format!("{} modified {}", d["path"].as_str().unwrap_or(""), d["modified"].as_str().unwrap_or("unknown"))).collect::<Vec<_>>().join("; "));
                s.push('\n');
            }
            if let Some(g) = g["recent_commits"].as_array() {
                s.push_str("recent commits: ");
                s.push_str(&g.iter().take(5).map(|c| format!("{} {} {}", c["hash"].as_str().unwrap_or(""), c["date"].as_str().unwrap_or(""), c["subject"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(" | "));
                s.push('\n');
            }
            if let Some(v) = snap["validation"].as_array() {
                s.push_str("project scripts (listed, never executed by Studio OS): ");
                s.push_str(&v.iter().map(|x| format!("{} = {}", x["id"].as_str().unwrap_or(""), x["command"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("; "));
                s.push('\n');
                for x in v {
                    tools.push(json!({"name": x["id"], "kind": "project script", "source": "package.json", "executable_from_chat": false}));
                }
            }
            if let Some(t) = snap["tools"].as_array() {
                s.push_str(&format!("project tools present: {}\n", t.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")));
                for x in t.iter().filter_map(|x| x.as_str()) {
                    tools.push(json!({"name": x, "kind": "project tool", "source": "tools/", "executable_from_chat": false}));
                }
            }
            if let Some(m) = snap["visual"]["pipeline_missions"].as_array() {
                for x in m {
                    s.push_str(&format!("asset mission {}: pieces {} approved {} rejected {}\n", x["name"].as_str().unwrap_or(""), x["pieces"], x["approved"], x["rejected"]));
                }
            }
            s.push_str(&format!("js modules: {}\nworld stages: {}\n", snap["architecture"]["js_modules"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(), snap["architecture"]["stages"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default()));
            push(&mut text, &mut used, "snapshot", "Project state (latest scan)", "project_snapshots", &s);
        }
        // Stored context items: the project's rules first, then the most relevant paragraphs.
        if let Ok(mut stmt) = conn.prepare("SELECT kind, title, content, stale, source_path FROM context_items WHERE project_id = ?1 AND review_status = 'approved' AND content != '' ORDER BY (kind = 'instruction') DESC, title") {
            let rows: Vec<(String, String, String, bool, Option<String>)> = stmt
                .query_map(params![pid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? == 1, r.get(4)?)))
                .map(|r| r.flatten().collect())
                .unwrap_or_default();
            for (kind, title, content, stale, source) in rows {
                let source = source.unwrap_or_default();
                let flag = if stale { " (source changed or removed since capture)" } else { "" };
                if kind == "instruction" && title == "CLAUDE.md" {
                    let head: String = content.chars().take(3500).collect();
                    push(&mut text, &mut used, "instruction", &format!("{title}{flag}"), &source, &head);
                } else {
                    let paras = retrieve_paragraphs(&content, &q, 4, 600);
                    if !paras.is_empty() {
                        push(&mut text, &mut used, &kind, &format!("{title}{flag} (relevant passages)"), &source, &paras.join("\n---\n"));
                    }
                }
            }
        }
        let pending: i64 = conn.query_row("SELECT COUNT(*) FROM context_items WHERE project_id = ?1 AND review_status = 'pending'", params![pid], |r| r.get(0)).unwrap_or(0);
        if pending > 0 {
            push(&mut text, &mut used, "review", "Imported knowledge waiting for review", "context_items", &format!("{pending} imported item(s) for this project have not been approved yet and are NOT part of this context. Say so if the answer might depend on them."));
        }
        if let Ok(mut stmt) = conn.prepare("SELECT title, decision, rationale FROM decisions WHERE (project_id = ?1 OR project_id IS NULL) AND status = 'accepted' ORDER BY decided_at DESC LIMIT 8") {
            let rows: Vec<String> = stmt.query_map(params![pid], |r| Ok(format!("- {}: {} ({})", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).map(|r| r.flatten().collect()).unwrap_or_default();
            if !rows.is_empty() {
                push(&mut text, &mut used, "decisions", "Accepted decisions", "decisions", &rows.join("\n"));
            }
        }
        if let Ok(mut stmt) = conn.prepare("SELECT title, status, priority FROM tasks WHERE project_id = ?1 AND status != 'done' ORDER BY created_at DESC LIMIT 12") {
            let rows: Vec<String> = stmt.query_map(params![pid], |r| Ok(format!("- {} [{}, {}]", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).map(|r| r.flatten().collect()).unwrap_or_default();
            if !rows.is_empty() {
                push(&mut text, &mut used, "tasks", "Open Studio OS tasks", "tasks", &rows.join("\n"));
            }
        }
    } else if department == "studio" {
        if let Ok(mut stmt) = conn.prepare("SELECT p.name, p.department, p.status, IFNULL(c.name || ' (' || c.company || ')', '-'), (SELECT COUNT(*) FROM context_items i WHERE i.project_id = p.id AND i.review_status = 'approved'), (SELECT COUNT(*) FROM context_items i WHERE i.project_id = p.id AND i.review_status = 'pending') FROM projects p LEFT JOIN clients c ON c.id = p.client_id WHERE p.is_sample = 0 AND p.archived_at IS NULL") {
            let rows: Vec<String> = stmt.query_map([], |r| Ok(format!("- {} (room {}, status {}, client {}; approved knowledge items {}, waiting for review {})", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?))).map(|r| r.flatten().collect()).unwrap_or_default();
            push(&mut text, &mut used, "projects", "Projects in the studio", "projects, clients, context_items", &if rows.is_empty() { "No projects are registered yet.".to_string() } else { rows.join("\n") });
        }
        let leads: Vec<String> = conn.prepare("SELECT name, role, lead_of FROM agents WHERE lead_of IS NOT NULL AND enabled = 1 ORDER BY name").and_then(|mut s| s.query_map([], |r| Ok(format!("- {} ({}) leads {}", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).map(|r| r.flatten().collect())).unwrap_or_default();
        push(&mut text, &mut used, "team", "Room leads", "agents", &leads.join("\n"));
    } else {
        if let Ok(mut stmt) = conn.prepare("SELECT name, status, description FROM projects WHERE department = ?1 AND is_sample = 0 AND archived_at IS NULL") {
            let rows: Vec<String> = stmt.query_map(params![department], |r| Ok(format!("- {} [{}] {}", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?.chars().take(160).collect::<String>()))).map(|r| r.flatten().collect()).unwrap_or_default();
            push(&mut text, &mut used, "projects", "Projects in this room", "projects", &if rows.is_empty() { "No projects are registered in this room yet.".to_string() } else { rows.join("\n") });
        }
    }
    if department == "ai" {
        let c = model_candidates(conn);
        let rows: Vec<String> = c.iter().map(|m| format!("- {} ({}, {}) mean benchmark score {} over {} scored runs", m.model_ref, m.locality, if m.free { "free" } else { "paid" }, m.mean_score.map(|s| format!("{s:.1}")).unwrap_or("n/a".into()), m.runs)).collect();
        push(&mut text, &mut used, "models", "Models eligible for routing (seen working by the AI Lab, free or local)", "lab_models, lab_runs", &if rows.is_empty() { "none".to_string() } else { rows.join("\n") });
    }
    // Recent conversation is added by the caller (needs the thread id).
    Pack { text, used, tools }
}

// ---------------------------------------------------------------------------------------
// Agents
// ---------------------------------------------------------------------------------------

pub fn pick_agent(conn: &Connection, owner: &str, text: &str) -> (Option<Value>, Vec<String>) {
    let mut notes = vec![];
    let q = |dept: &str| -> Vec<(String, String, String, String)> {
        conn.prepare("SELECT id, name, role, department FROM agents WHERE department = ?1 AND enabled = 1 ORDER BY (lead_of IS NULL), name")
            .and_then(|mut s| s.query_map(params![dept], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    };
    let mut pool = if owner == "studio" {
        conn.prepare("SELECT id, name, role, department FROM agents WHERE lead_of = 'studio' AND enabled = 1").and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|r| r.flatten().collect())).unwrap_or_default()
    } else {
        q(owner)
    };
    if pool.is_empty() {
        notes.push(format!("No specialist is registered for {}; using a studio-level agent from the operations team.", dept(owner).map(|d| d.name).unwrap_or(owner)));
        pool = q("operations");
    }
    let l = text.to_lowercase();
    let want_qa = ["test", "qa", "bug", "valida", "verify", "regresi"].iter().any(|k| l.contains(k));
    let want_plan = ["plan", "prioridad", "priority", "cola", "queue", "roadmap", "planifica"].iter().any(|k| l.contains(k));
    let want_research = ["investiga", "research", "referencia", "compara", "compare"].iter().any(|k| l.contains(k));
    let pick = pool
        .iter()
        .find(|a| (want_qa && a.2.to_lowercase().contains("qa")) || (want_plan && a.2.to_lowercase().contains("producer")) || (want_research && a.2.to_lowercase().contains("research")))
        .or(pool.first());
    (pick.map(|a| json!({"id": a.0, "name": a.1, "role": a.2, "department": a.3, "kind": "role persona"})), notes)
}

// ---------------------------------------------------------------------------------------
// Route
// ---------------------------------------------------------------------------------------

/// Finds the one project the request is about, by project name or client name. None when there is
/// no match or the match is ambiguous.
pub fn resolve_project(conn: &Connection, text: &str) -> Option<(String, String, String)> {
    let l = text.to_lowercase();
    let mut stmt = conn
        .prepare("SELECT p.id, p.name, p.department, IFNULL(c.name,''), IFNULL(c.company,'') FROM projects p LEFT JOIN clients c ON c.id = p.client_id WHERE p.is_sample = 0 AND p.archived_at IS NULL")
        .ok()?;
    let rows: Vec<(String, String, String, String, String)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).ok()?.flatten().collect();
    let matches: Vec<_> = rows
        .into_iter()
        .filter(|(_, name, _, cname, company)| {
            let n = name.to_lowercase();
            // Whole project name, or the client's name or business name (at least 5 characters, to avoid noise).
            (n.len() >= 5 && l.contains(&n)) || (cname.chars().count() >= 5 && l.contains(&cname.to_lowercase())) || (company.chars().count() >= 8 && l.contains(&company.to_lowercase()))
        })
        .collect();
    if matches.len() == 1 {
        let m = &matches[0];
        Some((m.0.clone(), m.1.clone(), m.2.clone()))
    } else {
        None
    }
}

pub fn build_route(conn: &Connection, current: &str, project_id: Option<&str>, text: &str, model_override: Option<&str>) -> Value {
    let (mut owner, mut handoff, mut matched) = owner_department(text, current);
    let intent = classify_intent(text);
    let mut notes_early: Vec<String> = vec![];
    // A project or client named in the request wins over the room's selection: the user asked about it.
    let resolved = if project_id.is_none() { resolve_project(conn, text) } else { None };
    let project_id = project_id.or(resolved.as_ref().map(|r| r.0.as_str()));
    if let Some((_, pname, pdept)) = &resolved {
        notes_early.push(format!("Matched the project \"{pname}\" from the request."));
        if current == "studio" && matched.is_empty() {
            owner = pdept.clone();
            handoff = owner != "studio";
        }
    }
    let (agent, mut notes) = pick_agent(conn, &owner, text);
    notes.extend(notes_early);
    let specialists: Vec<Value> = conn
        .prepare("SELECT name, role FROM agents WHERE department = ?1 AND enabled = 1 AND lead_of IS NULL ORDER BY name")
        .and_then(|mut s| s.query_map(params![owner], |r| Ok(json!({"name": r.get::<_, String>(0)?, "role": r.get::<_, String>(1)?}))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    let coordinator: Value = if current == "studio" {
        conn.query_row("SELECT name, role FROM agents WHERE lead_of = 'studio'", [], |r| Ok(json!({"name": r.get::<_, String>(0)?, "role": r.get::<_, String>(1)?}))).unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    // The pack is built for the owner department; the project stays the one selected in the room.
    let pack = build_pack(conn, &owner, project_id, text);
    let mut candidates = model_candidates(conn);
    if let Some(m) = model_override {
        if let Some(i) = candidates.iter().position(|c| c.model_ref == m) {
            let c = candidates.remove(i);
            candidates.insert(0, c);
            candidates.truncate(1);
        } else {
            candidates = vec![];
            notes.push(format!("Requested model {m} is not eligible: it has no successful probe, no benchmark evidence, is blocked, or is paid and paid models are disabled."));
        }
    }
    // Privacy default: automatic routing stays on local models. A remote model sees the project
    // context, so it is only used when the user picks it explicitly (or enables auto-remote in settings).
    if model_override.is_none() && db::get_setting(conn, "chat_auto_remote").as_deref() != Some("1") {
        let remote = candidates.iter().filter(|c| c.locality != "local").count();
        candidates.retain(|c| c.locality == "local");
        if remote > 0 {
            notes.push(format!("Automatic routing uses local models only. {remote} remote model(s) are eligible if you choose one yourself; a remote model receives the project context."));
        }
    }
    if handoff {
        notes.push(format!("The request matches {} better than {} (keywords: {}). Answering from {}.", dept(&owner).map(|d| d.name).unwrap_or(&owner), dept(current).map(|d| d.name).unwrap_or(current), matched.join(", "), dept(&owner).map(|d| d.name).unwrap_or(&owner)));
    }
    let skill = crate::capabilities::select_skill(conn, &owner, text);
    match &skill {
        Some(s) => notes.push(format!("Skill applied: {} from {} (guidance text given to the model; level {}). Nothing is executed.", s["name"].as_str().unwrap_or(""), s["source"].as_str().unwrap_or(""), s["level"].as_str().unwrap_or(""))),
        None => notes.push("No registered skill matched this request. Agents are role personas, not autonomous processes.".into()),
    }
    json!({
        "intent": intent,
        "current_department": current,
        "owner_department": owner,
        "handoff": handoff,
        "matched_keywords": matched,
        "project_id": project_id,
        "agent": agent,
        "coordinator": coordinator,
        "specialists": specialists,
        "skills": skill.map(|s| vec![s]).unwrap_or_default(),
        "tools": pack.tools,
        "context_used": pack.used,
        "context_chars": pack.text.len(),
        "models_considered": candidates.iter().map(|c| json!({"model": c.model_ref, "locality": c.locality, "free": c.free, "mean_score": c.mean_score, "scored_runs": c.runs})).collect::<Vec<_>>(),
        "executable": false,
        "notes": notes,
    })
}

// ---------------------------------------------------------------------------------------
// Prompt
// ---------------------------------------------------------------------------------------

pub fn build_prompt(route: &Value, pack_text: &str, history: &[(String, String)], question: &str) -> String {
    let mut agent = route["agent"]["name"].as_str().map(|n| format!("You answer as {}, the {} of this studio (a role persona, not a separate system).", n, route["agent"]["role"].as_str().unwrap_or("specialist"))).unwrap_or_else(|| "You are a studio specialist.".into());
    if let Some(nora) = route["coordinator"]["name"].as_str() {
        let lead = route["agent"]["name"].as_str().unwrap_or("the room lead");
        if route["handoff"] == true {
            agent = format!("You are {nora}, the studio's receptionist and coordinator. This request belongs to {} (led by {lead}). Begin with one short sentence saying that you are bringing {lead} in and why, then continue as {lead}. Available specialists in that room, who can be proposed but are not running: {}. Do not claim anyone has started working.", dept(route["owner_department"].as_str().unwrap_or("")).map(|d| d.name).unwrap_or("that room"),
                route["specialists"].as_array().map(|a| a.iter().map(|s| format!("{} ({})", s["name"].as_str().unwrap_or(""), s["role"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(", ")).filter(|s| !s.is_empty()).unwrap_or_else(|| "none registered".into()));
        } else {
            agent = format!("You are {nora}, the studio's receptionist and coordinator. If the request is a greeting or general, answer briefly and say which projects the studio has, from the context only.");
        }
    }
    let d = dept(route["owner_department"].as_str().unwrap_or("")).map(|d| d.name).unwrap_or("the studio");
    let skill_text = route["skills"].as_array().and_then(|a| a.first()).and_then(|s| {
        let body = crate::capabilities::skill_body(std::path::Path::new(s["path"].as_str()?), 3500)?;
        Some(format!("SKILL GUIDANCE ({} from {}). Follow it as method guidance; it does not give you any tool.\n{}\n\n", s["name"].as_str()?, s["source"].as_str()?, body))
    }).unwrap_or_default();
    let intent = route["intent"].as_str().unwrap_or("question");
    let shape = if intent == "question" {
        "Answer directly and briefly. Add detail only if it matters."
    } else {
        "Structure the answer with these short headed sections: Understanding, Context used, Recommendation, Approach, Deliverable, Validation criteria, Next executable step. Skip a section only if it truly does not apply."
    };
    let mut hist = String::new();
    for (role, content) in history {
        hist.push_str(&format!("{}: {}\n", role.to_uppercase(), content.chars().take(1200).collect::<String>()));
    }
    format!(
        "You are the assistant of {d} inside Studio OS, a local-first creative studio tool. {agent}\n\
RULES\n\
- Reply in the language of the user's message.\n\
- Use only the CONTEXT below. If something is not in the context, say it is unknown. Never invent files, agents, tools, skills, results or numbers.\n\
- For questions about what is current, rely on the queue items marked doing, the recent commits and task states first. Documents may be weeks old: give the date of any document you cite and do not present old plans as current.\n\
- Keep these statuses distinct and label them when you state project facts: Implemented, Tested, Approved, Proposed, In progress, Unknown. Statuses in the project's own queue are claims, not verified results.\n\
- In this answer you cannot run commands, edit files or call tools. The owner can ask the studio to do things in plain words (create a task, write something, change code); when it helps, end with the one sentence they could type.\n\
- The project repository is read-only for Studio OS. Never suggest committing or pushing on the user's behalf.\n\
- No em dashes, no emojis.\n\
- {shape}\n\n\
{skill_text}CONTEXT\n{pack_text}\n\
{}CURRENT REQUEST ({intent}):\n{question}\n",
        if hist.is_empty() { String::new() } else { format!("RECENT CONVERSATION\n{hist}\n") }
    )
}

// ---------------------------------------------------------------------------------------
// Persistence and commands
// ---------------------------------------------------------------------------------------

fn ensure_thread(conn: &Connection, department: &str, project_id: Option<&str>) -> Result<String, String> {
    if dept(department).is_none() {
        return Err(format!("unknown room '{department}'"));
    }
    let existing: Option<String> = conn
        .query_row("SELECT id FROM chat_threads WHERE department = ?1 AND IFNULL(project_id,'') = IFNULL(?2,'')", params![department, project_id], |r| r.get(0))
        .ok();
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = uid();
    let t = now();
    conn.execute("INSERT INTO chat_threads (id, department, project_id, created_at, updated_at) VALUES (?1,?2,?3,?4,?4)", params![id, department, project_id, t]).map_err(|e| e.to_string())?;
    Ok(id)
}

pub(crate) fn message_json(conn: &Connection, id: &str) -> Option<Value> {
    conn.query_row(
        "SELECT id, thread_id, role, content, route, status, model_ref, tokens_in, tokens_out, cost, usage_source, wall_ms, error, created_at FROM chat_messages WHERE id = ?1",
        params![id],
        row_to_json,
    )
    .ok()
}

fn row_to_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let route: String = r.get(4)?;
    Ok(json!({
        "id": r.get::<_, String>(0)?, "thread_id": r.get::<_, String>(1)?, "role": r.get::<_, String>(2)?, "content": r.get::<_, String>(3)?,
        "route": serde_json::from_str::<Value>(&route).unwrap_or(Value::Null), "status": r.get::<_, String>(5)?, "model_ref": r.get::<_, Option<String>>(6)?,
        "tokens_in": r.get::<_, Option<i64>>(7)?, "tokens_out": r.get::<_, Option<i64>>(8)?, "cost": r.get::<_, Option<f64>>(9)?, "usage_source": r.get::<_, String>(10)?,
        "wall_ms": r.get::<_, Option<i64>>(11)?, "error": r.get::<_, Option<String>>(12)?, "created_at": r.get::<_, String>(13)?,
    }))
}

#[tauri::command]
pub fn chat_thread(db: State<Db>, department: String, project_id: Option<String>) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let tid = ensure_thread(&conn, &department, project_id.as_deref())?;
    let mut stmt = conn
        .prepare("SELECT id, thread_id, role, content, route, status, model_ref, tokens_in, tokens_out, cost, usage_source, wall_ms, error, created_at FROM chat_messages WHERE thread_id = ?1 ORDER BY created_at, rowid")
        .map_err(|e| e.to_string())?;
    let messages: Vec<Value> = stmt.query_map(params![tid], row_to_json).map_err(|e| e.to_string())?.flatten().collect();
    Ok(json!({"thread_id": tid, "messages": messages}))
}

/// What would happen to this request, without running a model.
#[tauri::command]
pub fn chat_route_preview(db: State<Db>, department: String, project_id: Option<String>, text: String, model_override: Option<String>) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    Ok(build_route(&conn, &department, project_id.as_deref(), &text, model_override.as_deref()))
}

#[tauri::command]
pub fn chat_models(db: State<Db>) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    Ok(json!({
        "eligible": model_candidates(&conn).iter().map(|c| json!({"model": c.model_ref, "locality": c.locality, "free": c.free, "mean_score": c.mean_score, "scored_runs": c.runs})).collect::<Vec<_>>(),
        "allow_paid": db::get_setting(&conn, "chat_allow_paid").as_deref() == Some("1"),
        "work_only": crate::office::work_only_options(&conn),
    }))
}

/// Read-only snapshot for the AI Lab control tab: providers, routing policy, measured usage and
/// the most recent routing decisions. Everything comes from existing tables; nothing is inferred.
#[tauri::command]
pub fn ai_control(db: State<Db>) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let rows = |sql: &str, f: &dyn Fn(&rusqlite::Row) -> rusqlite::Result<Value>| -> Vec<Value> {
        conn.prepare(sql).and_then(|mut st| st.query_map([], |r| f(r)).map(|it| it.flatten().collect())).unwrap_or_default()
    };
    let providers = rows(
        "SELECT provider, COUNT(*), SUM(CASE WHEN availability IN ('available','listed') AND blocked_reason IS NULL THEN 1 ELSE 0 END),
                SUM(CASE WHEN last_success IS NOT NULL THEN 1 ELSE 0 END), MAX(locality), MAX(checked_at)
         FROM lab_models GROUP BY provider ORDER BY provider",
        &|r| Ok(json!({"provider": r.get::<_, String>(0)?, "models": r.get::<_, i64>(1)?, "usable": r.get::<_, i64>(2)?, "proven": r.get::<_, i64>(3)?, "locality": r.get::<_, String>(4)?, "checked_at": r.get::<_, Option<String>>(5)?})),
    );
    let usage = rows(
        "SELECT IFNULL(model_ref,'(none)'), COUNT(*), SUM(CASE WHEN usage_source='measured' THEN 1 ELSE 0 END),
                SUM(IFNULL(tokens_in,0)), SUM(IFNULL(tokens_out,0)), SUM(CASE WHEN status='failed' THEN 1 ELSE 0 END), AVG(wall_ms)
         FROM chat_messages WHERE role='assistant' AND status!='pending' GROUP BY model_ref ORDER BY COUNT(*) DESC",
        &|r| Ok(json!({"model": r.get::<_, String>(0)?, "answers": r.get::<_, i64>(1)?, "measured": r.get::<_, i64>(2)?, "tokens_in": r.get::<_, i64>(3)?, "tokens_out": r.get::<_, i64>(4)?, "failed": r.get::<_, i64>(5)?, "avg_wall_ms": r.get::<_, Option<f64>>(6)?})),
    );
    let recent = rows(
        "SELECT m.created_at, t.department, m.route, m.model_ref, m.status
         FROM chat_messages m JOIN chat_threads t ON t.id = m.thread_id
         WHERE m.role='assistant' AND m.status!='pending' ORDER BY m.created_at DESC LIMIT 12",
        &|r| {
            let route: Value = serde_json::from_str(&r.get::<_, Option<String>>(2)?.unwrap_or_default()).unwrap_or(Value::Null);
            Ok(json!({"at": r.get::<_, String>(0)?, "room": r.get::<_, String>(1)?, "owner": route["owner_department"], "agent": route["agent"]["name"], "intent": route["intent"], "model": r.get::<_, Option<String>>(3)?, "status": r.get::<_, String>(4)?}))
        },
    );
    Ok(json!({
        "providers": providers,
        "usage": usage,
        "recent": recent,
        "policy": {
            "allow_paid": db::get_setting(&conn, "chat_allow_paid").as_deref() == Some("1"),
            "auto_remote": db::get_setting(&conn, "chat_auto_remote").as_deref() == Some("1"),
        },
        "eligible": model_candidates(&conn).iter().map(|c| json!({"model": c.model_ref, "locality": c.locality, "free": c.free, "mean_score": c.mean_score, "scored_runs": c.runs})).collect::<Vec<_>>(),
    }))
}

#[tauri::command]
pub fn chat_send(app: tauri::AppHandle, db: State<Db>, department: String, project_id: Option<String>, text: String, model_override: Option<String>) -> Result<Value, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("empty message".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    // Executors and remote providers picked in the model list are for recorded work only; chat answers stay on benchmarked models.
    let work_model = model_override.clone().filter(|m| crate::office::work_only_options(&conn).iter().any(|o| o["model"] == m.as_str()));
    let model_override = if work_model.is_some() { None } else { model_override };
    let thread_id = ensure_thread(&conn, &department, project_id.as_deref())?;
    let route = build_route(&conn, &department, project_id.as_deref(), &text, model_override.as_deref());
    // The conductor does what the message asks. A campaign keeps the words that are about it.
    let mut plan = crate::conductor::plan(&conn, &thread_id, &text);
    if let Some(a) = &plan {
        let about_campaign = { let t = text.to_lowercase(); t.contains("campaña") || t.contains("campaign") };
        let is_status = matches!(a[0], ai_core_routing::Action::Status) && !about_campaign;
        let only_work = a.iter().all(|x| matches!(x, ai_core_routing::Action::Delegate { .. } | ai_core_routing::Action::Status | ai_core_routing::Action::Stop)) && !is_status;
        if !only_work {
            drop(conn);
            return crate::conductor::perform(&app, &thread_id, &department, project_id.as_deref(), &text, plan.take().unwrap_or_default(), work_model);
        }
    }
    // Reception understands campaigns: create (without duplicates), pause, resume, what is pending, revise one piece.
    if let Some(r) = crate::campaign::handle_chat(&conn, route["project_id"].as_str(), &text) {
        let (uid_msg, aid) = (uid(), uid());
        let t = now();
        conn.execute("INSERT INTO chat_messages (id, thread_id, role, content, created_at) VALUES (?1,?2,'user',?3,?4)", params![uid_msg, thread_id, text, t]).map_err(|e| e.to_string())?;
        drop(conn);
        let mut content = r.text.clone();
        if let Some(cid) = &r.start_inventory {
            if let Err(e) = crate::campaign::start_inventory(&app, cid) {
                content.push_str(&format!("\nThe inventory did not start: {e}"));
            }
        }
        let mut route2 = route.clone();
        route2["work"] = json!({"playbook": "campaign", "state": "handled", "campaign": r.campaign});
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        conn.execute("INSERT INTO chat_messages (id, thread_id, role, content, route, status, created_at) VALUES (?1,?2,'assistant',?3,?4,'done',?5)", params![aid, thread_id, content, route2.to_string(), now()]).map_err(|e| e.to_string())?;
        let _ = conn.execute("UPDATE chat_threads SET updated_at = ?2 WHERE id = ?1", params![thread_id, now()]);
        log_activity(&conn, route["project_id"].as_str(), "chat", &aid, "campaign_chat", "human", json!({}));
        let out = json!({"thread_id": thread_id, "user": message_json(&conn, &uid_msg), "assistant": message_json(&conn, &aid)});
        drop(conn);
        emit(&app, &thread_id, &aid, "done", "");
        let _ = app.emit("campaign://update", json!({}));
        return Ok(out);
    }
    if let Some(actions) = plan {
        drop(conn);
        return crate::conductor::perform(&app, &thread_id, &department, project_id.as_deref(), &text, actions, work_model);
    }
    // "Continue with <project>" starts the project's own playbook.
    if let Some((pb, pid, request)) = crate::exec::work_intent(&conn, &route, &text) {
        let (uid_msg, aid) = (uid(), uid());
        let t = now();
        conn.execute("INSERT INTO chat_messages (id, thread_id, role, content, created_at) VALUES (?1,?2,'user',?3,?4)", params![uid_msg, thread_id, text, t]).map_err(|e| e.to_string())?;
        drop(conn);
        let started = crate::exec::start_from_chat(&app, pb, pid.clone(), request, work_model.clone());
        let owner_dept = route["owner_department"].as_str().unwrap_or("").to_string();
        let lead = db.0.lock().ok().and_then(|c| c.query_row("SELECT name FROM agents WHERE lead_of = ?1", [owner_dept], |r| r.get::<_, String>(0)).ok()).unwrap_or_else(|| "The room lead".into());
        let (status, content, work) = match &started {
            Ok(v) if v.get("needs_model_approval").is_some() => ("done", format!("{lead} can do this ({}), but first choose which model to use.", crate::exec::playbook_title(pb)), json!({"title": crate::exec::playbook_title(pb), "agent": lead, "needs": v["needs_model_approval"], "order": {"playbook": pb, "project_id": pid, "request": text}})),
            Ok(v) => ("done", format!("{lead} started: {}.{} You can keep asking for things meanwhile.", crate::exec::playbook_title(pb), ""), json!({"title": crate::exec::playbook_title(pb), "agent": lead, "execution_id": v["id"]})),
            Err(e) => ("failed", format!("I could not start {}: {e}", crate::exec::playbook_title(pb)), Value::Null),
        };
        let mut route2 = route.clone();
        route2["jobs"] = if work.is_null() { json!([]) } else { json!([work]) };
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        conn.execute("INSERT INTO chat_messages (id, thread_id, role, content, route, status, created_at) VALUES (?1,?2,'assistant',?3,?4,?5,?6)", params![aid, thread_id, content, route2.to_string(), status, now()]).map_err(|e| e.to_string())?;
        let _ = conn.execute("UPDATE chat_threads SET updated_at = ?2 WHERE id = ?1", params![thread_id, now()]);
        log_activity(&conn, project_id.as_deref(), "chat", &aid, "started_work", "human", json!({"playbook": pb}));
        let out = json!({"thread_id": thread_id, "user": message_json(&conn, &uid_msg), "assistant": message_json(&conn, &aid)});
        drop(conn);
        emit(&app, &thread_id, &aid, status, "");
        return Ok(out);
    }
    let (uid_msg, aid) = (uid(), uid());
    let t = now();
    conn.execute("INSERT INTO chat_messages (id, thread_id, role, content, created_at) VALUES (?1,?2,'user',?3,?4)", params![uid_msg, thread_id, text, t]).map_err(|e| e.to_string())?;
    conn.execute("INSERT INTO chat_messages (id, thread_id, role, content, route, status, created_at) VALUES (?1,?2,'assistant','',?3,'pending',?4)", params![aid, thread_id, route.to_string(), t]).map_err(|e| e.to_string())?;
    let _ = conn.execute("UPDATE chat_threads SET updated_at = ?2 WHERE id = ?1", params![thread_id, t]);
    log_activity(&conn, project_id.as_deref(), "chat", &aid, "asked", "human", json!({"room": department, "owner": route["owner_department"], "intent": route["intent"]}));
    let out = json!({"thread_id": thread_id, "user": message_json(&conn, &uid_msg), "assistant": message_json(&conn, &aid)});
    drop(conn);

    let (a2, tid2, aid2) = (app.clone(), thread_id.clone(), aid.clone());
    std::thread::spawn(move || run_chat(a2, tid2, aid2, department, project_id, text, model_override));
    Ok(out)
}

pub(crate) fn emit(app: &tauri::AppHandle, thread_id: &str, message_id: &str, status: &str, progress: &str) {
    // The department lets the studio stage show which room is answering.
    let department: Option<String> = app.state::<Db>().0.lock().ok().and_then(|c| {
        c.query_row("SELECT department FROM chat_threads WHERE id = ?1", [thread_id], |r| r.get(0)).ok()
    });
    // The room that owns the answer can differ from the room asked (reception hands work to a lead).
    let owner: Option<String> = app.state::<Db>().0.lock().ok().and_then(|c| {
        c.query_row("SELECT route FROM chat_messages WHERE id = ?1", [message_id], |r| r.get::<_, String>(0)).ok()
    }).and_then(|r| serde_json::from_str::<Value>(&r).ok()).and_then(|v| v["owner_department"].as_str().map(String::from));
    let _ = app.emit("chat://update", json!({"thread_id": thread_id, "message_id": message_id, "status": status, "progress": progress, "department": department, "owner": owner}));
}

fn finish(app: &tauri::AppHandle, thread_id: &str, aid: &str, status: &str, content: &str, route: &Value, model: Option<&str>, usage: (Option<i64>, Option<i64>, Option<f64>), wall_ms: i64, error: Option<&str>) {
    let db = app.state::<Db>();
    if let Ok(conn) = db.0.lock() {
        let measured = usage.0.is_some() || usage.1.is_some() || usage.2.is_some();
        let _ = conn.execute(
            "UPDATE chat_messages SET content=?2, route=?3, status=?4, model_ref=?5, tokens_in=?6, tokens_out=?7, cost=?8, usage_source=?9, wall_ms=?10, error=?11 WHERE id=?1",
            params![aid, content, route.to_string(), status, model, usage.0, usage.1, usage.2, if measured { "measured" } else { "unavailable" }, wall_ms, error],
        );
        log_activity(&conn, route["project_id"].as_str(), "chat", aid, if status == "done" { "answered" } else { "failed" }, "system", json!({"model": model, "wall_ms": wall_ms, "error": error}));
    }
    emit(app, thread_id, aid, status, "");
}

fn run_chat(app: tauri::AppHandle, thread_id: String, aid: String, department: String, project_id: Option<String>, text: String, model_override: Option<String>) {
    let started = std::time::Instant::now();
    // Rebuild the route with live reachability and collect what the model needs.
    let (mut route, pack_text, history, rayito) = {
        let db = app.state::<Db>();
        let conn = match db.0.lock() {
            Ok(c) => c,
            Err(_) => return,
        };
        let route = build_route(&conn, &department, project_id.as_deref(), &text, model_override.as_deref());
        let owner = route["owner_department"].as_str().unwrap_or(&department).to_string();
        let resolved_project = route["project_id"].as_str().map(String::from);
        let pack = build_pack(&conn, &owner, resolved_project.as_deref(), &text);
        let history: Vec<(String, String)> = conn
            .prepare("SELECT role, content FROM chat_messages WHERE thread_id = ?1 AND id != ?2 AND status != 'pending' AND content != '' ORDER BY created_at DESC, rowid DESC LIMIT 6")
            .and_then(|mut s| s.query_map(params![thread_id, aid], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map(|r| r.flatten().collect::<Vec<_>>()))
            .unwrap_or_default()
            .into_iter()
            .rev()
            .collect();
        (route, pack.text, history, lab::rayito_url(&conn))
    };
    emit(&app, &thread_id, &aid, "pending", "preparing context");
    // Shared memory: searched before the model runs, outside the database lock, for every executor alike.
    let mut pack_text = pack_text;
    {
        let owner = route["owner_department"].as_str().unwrap_or(&department).to_string();
        let lead = crate::memory::lead_agent(&app, &owner);
        if department == "studio" {
            let _ = app.emit("office://activity", json!({"agent": "nora", "state": "inspecting", "label": "Nora coordinates memory retrieval", "ok": null}));
        }
        if let Some((block, used)) = crate::memory::block(&app, &lead, route["project_id"].as_str(), &text) {
            pack_text = format!("{block}\n{pack_text}");
            route["memory"] = json!(used);
        }
    }

    // A person's pick stands alone. Otherwise: local first, then an account they have allowed.
    let candidates: Vec<String> = route["models_considered"].as_array().map(|a| a.iter().filter_map(|m| m["model"].as_str().map(String::from)).collect()).unwrap_or_default();
    let candidates = if model_override.is_some() {
        candidates
    } else {
        let db = app.state::<Db>();
        let Ok(conn) = db.0.lock() else { return };
        let sensitive = route["owner_department"] == "clients" || route["project_id"].as_str().map(|p| crate::exec::is_client_project(&conn, p)).unwrap_or(false);
        let mode = ai_core_routing::Mode::parse(&crate::office::mode(&conn));
        ai_core_routing::chat_order(candidates, crate::office::allowed_accounts(&conn), &ai_core_routing::ChatPolicy { mode, sensitive })
    };
    let mut skipped: Vec<Value> = vec![];
    let mut attempts: Vec<Value> = vec![];
    let prompt = build_prompt(&route, &pack_text, &history, &text);
    let perm = json!({"edit": "deny", "bash": "deny", "webfetch": "deny", "external_directory": "deny"});
    let mut tried = 0;
    for m in candidates {
        if tried >= 3 {
            break;
        }
        if m.starts_with("rayito/") && lab::ollama_version(&rayito).is_err() {
            skipped.push(json!({"model": m, "reason": format!("Rayito (Ollama) is not reachable at {rayito}")}));
            continue;
        }
        tried += 1;
        emit(&app, &thread_id, &aid, "pending", &format!("asking {m}"));
        let tr = if ["claude-code/", "codex/", "vibe/"].iter().any(|p| m.starts_with(p)) {
            crate::office::run_cli(&app, &m, &prompt, 240)
        } else {
            let dir = std::env::temp_dir().join(format!("studio_os_chat_{}", uid()));
            let _ = std::fs::create_dir_all(&dir);
            let ctl = Arc::new(lab::RunCtl::default());
            let (a2, t2, id2, m2) = (app.clone(), thread_id.clone(), aid.clone(), m.clone());
            let tr = lab::exec_opencode_with(&m, &rayito, &prompt, &dir, 240, ctl, &move |_, s| emit(&a2, &t2, &id2, "pending", &format!("{m2}: {s}")), Some(perm.clone()));
            let _ = std::fs::remove_dir_all(&dir);
            tr
        };
        if tr.error.is_none() && !tr.final_text.trim().is_empty() {
            route["model"] = json!({"ref": m, "attempts": attempts, "skipped": skipped});
            let (text_out, style_notes) = crate::quality::clean(tr.final_text.trim());
            route["quality"] = json!({"style_fixed": style_notes, "truncated": crate::quality::looks_truncated(&text_out)});
            finish(&app, &thread_id, &aid, "done", &text_out, &route, Some(&m), (tr.tokens_in, tr.tokens_out, tr.cost), tr.wall_ms, None);
            return;
        }
        attempts.push(json!({"model": m, "error": tr.error.clone().unwrap_or_else(|| "empty response".into()), "wall_ms": tr.wall_ms}));
    }
    route["model"] = json!({"ref": null, "attempts": attempts, "skipped": skipped});
    let why = if attempts.is_empty() && skipped.is_empty() {
        "No eligible model. Eligible means: seen working by the AI Lab, with benchmark evidence, free or local (paid models are off). Run discovery and a benchmark in the AI Lab, or check your providers.".to_string()
    } else {
        let mut parts: Vec<String> = skipped.iter().map(|s| format!("{}: {}", s["model"].as_str().unwrap_or(""), s["reason"].as_str().unwrap_or(""))).collect();
        parts.extend(attempts.iter().map(|a| format!("{}: {}", a["model"].as_str().unwrap_or(""), a["error"].as_str().unwrap_or(""))));
        format!("No model answered. {}", parts.join(" | "))
    };
    let content = if ai_core_routing::language(&text) == ai_core_routing::Lang::Es {
        "Ahora mismo no me contesta ningún modelo, y no voy a inventarme la respuesta. Enciende Ollama en Rayito o permite uno de tus ejecutores y te lo contesto."
    } else {
        "No model is answering right now, and I will not make an answer up. Start Ollama on Rayito or allow one of your executors and I will answer."
    };
    route["allow"] = json!(true);
    finish(&app, &thread_id, &aid, "failed", content, &route, None, (None, None, None), started.elapsed().as_millis() as i64, Some(&why));
}

/// Turns a chat answer into a backlog task. The human decides; nothing runs.
#[tauri::command]
pub fn chat_make_task(db: State<Db>, message_id: String, title: String) -> Result<String, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("a task needs a title".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let (project_id, content): (Option<String>, String) = conn
        .query_row(
            "SELECT t.project_id, m.content FROM chat_messages m JOIN chat_threads t ON t.id = m.thread_id WHERE m.id = ?1 AND m.role = 'assistant'",
            params![message_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    let project_id = project_id.ok_or("select a project in this room first: a task belongs to a project")?;
    let id = uid();
    let t = now();
    conn.execute(
        "INSERT INTO tasks (id, project_id, title, description, status, assigned_agent, priority, due, created_at, completed_at, is_sample, source) VALUES (?1,?2,?3,?4,'backlog',NULL,'medium',NULL,?5,NULL,0,'chat')",
        params![id, project_id, title, content.chars().take(4000).collect::<String>(), t],
    )
    .map_err(|e| e.to_string())?;
    let _ = conn.execute("INSERT OR IGNORE INTO links (id, from_type, from_id, to_type, to_id, rel, created_at) VALUES (?1,'task',?2,'chat_message',?3,'derived_from',?4)", params![uid(), id, message_id, t]);
    log_activity(&conn, Some(&project_id), "task", &id, "created", "human", json!({"from": "chat", "message_id": message_id}));
    Ok(id)
}

/// Marks answers left pending by a closed window as failed, so nothing hangs forever.
pub fn recover_pending(conn: &Connection) {
    let _ = conn.execute("UPDATE chat_messages SET status = 'failed', content = CASE WHEN content = '' THEN 'The app closed before this answer finished. Nothing was lost; ask again.' ELSE content END, error = 'interrupted' WHERE status = 'pending'", []);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handoff_needs_clear_evidence() {
        let (o, h, _) = owner_department("how should I word the invoice and contract for the client", "game");
        assert_eq!(o, "clients");
        assert!(h);
        let (o, h, _) = owner_department("add a level to the game with a new sprite", "game");
        assert_eq!(o, "game");
        assert!(!h);
        // a single stray keyword does not move the conversation
        let (o, h, _) = owner_department("is the build ok for the game rig", "game");
        assert_eq!(o, "game");
        assert!(!h);
        assert_eq!(owner_department("escribe un guion corto", "studio").0, "video", "ui is not in guion");
        assert_eq!(owner_department("write two posts", "studio").0, "media");
    }

    #[test]
    fn intents() {
        assert_eq!(classify_intent("Crea una tarea para los sprites"), "task");
        assert_eq!(classify_intent("Propón un plan para el vestidor"), "proposal");
        assert_eq!(classify_intent("¿Qué falta para el parque?"), "question");
        assert_eq!(classify_intent("how should we approach the rig?"), "proposal");
    }

    #[test]
    fn retrieval_prefers_relevant_paragraphs() {
        let doc = "Intro sobre otra cosa.\n\nEl rig del personaje usa dos segmentos por extremidad.\n\nPrecios de la tienda y marbles.";
        let q = tokens("cómo funciona el rig del personaje");
        let p = retrieve_paragraphs(doc, &q, 1, 200);
        assert_eq!(p.len(), 1);
        assert!(p[0].contains("rig"));
    }

    #[test]
    fn models_need_evidence_and_paid_is_off_by_default() {
        let dir = std::env::temp_dir().join(format!("sos_chatm_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init(&dir);
        let ins = |id: &str, loc: &str, free: i64| {
            conn.execute("INSERT INTO lab_models (id, display_name, provider, model_id, locality, free, availability, last_success) VALUES (?1,?1,'p','m',?2,?3,'available','2026-01-01')", params![id, loc, free]).unwrap();
        };
        ins("p/free", "remote", 1);
        ins("p/paid", "remote", 0);
        ins("p/noevidence", "remote", 1);
        ins("p/local", "local", 0);
        let run = |m: &str, score: f64| {
            conn.execute("INSERT INTO lab_runs (id, batch_id, model_ref, scenario, rep, status, queued_at, score) VALUES (?1,'b',?2,'s',1,'completed','x',?3)", params![uid(), m, score]).unwrap();
        };
        run("p/free", 50.0);
        run("p/paid", 99.0);
        run("p/local", 40.0);
        let c = model_candidates(&conn);
        let ids: Vec<_> = c.iter().map(|c| c.model_ref.as_str()).collect();
        assert_eq!(ids, vec!["p/free", "p/local"], "paid and unevidenced models are excluded, best score first");
        conn.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('chat_allow_paid','1')", []).unwrap();
        assert_eq!(model_candidates(&conn)[0].model_ref, "p/paid");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn route_never_invents_agents_or_skills() {
        let dir = std::env::temp_dir().join(format!("sos_chatr_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init(&dir);
        let r = build_route(&conn, "media", None, "plan the content calendar", None);
        assert_eq!(r["skills"].as_array().unwrap().len(), 0);
        assert_eq!(r["executable"], false);
        assert_eq!(r["owner_department"], "media");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod reception_tests {
    use super::*;

    fn db(tag: &str) -> (std::path::PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!("sos_r_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init(&dir);
        (dir, conn)
    }

    #[test]
    fn reception_hands_off_by_project_and_names_the_lead() {
        let (dir, c) = db("recep");
        c.execute("INSERT INTO projects (id, name, department, status, description, priority, created_at, updated_at, is_sample) VALUES ('p1','Cuentacolores','game','active','','high','x','x',0)", []).unwrap();
        let r = build_route(&c, "studio", None, "¿En qué estado está Cuentacolores?", None);
        assert_eq!(r["owner_department"], "game");
        assert_eq!(r["project_id"], "p1");
        assert_eq!(r["agent"]["name"], "Pixel", "the room lead answers");
        assert_eq!(r["coordinator"]["name"], "Nora");
        assert!(r["specialists"].as_array().unwrap().iter().any(|s| s["name"] == "Bits"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reception_with_no_match_stays_with_nora() {
        let (dir, c) = db("recep2");
        let r = build_route(&c, "studio", None, "hola", None);
        assert_eq!(r["owner_department"], "studio");
        assert_eq!(r["agent"]["name"], "Nora");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unapproved_knowledge_is_not_in_the_context() {
        let (dir, c) = db("know");
        c.execute("INSERT INTO projects (id, name, department, status, description, priority, created_at, updated_at, is_sample) VALUES ('p','Compro Oro','clients','active','','medium','x','x',0)", []).unwrap();
        for (id, st, body) in [("a", "approved", "El presupuesto aprobado fue de dos reels semanales."), ("b", "pending", "El precio secreto pendiente de revisar.")] {
            c.execute("INSERT INTO context_items (id, project_id, kind, title, source_kind, content, discovered_at, updated_at, review_status) VALUES (?1,'p','doc',?1,'file',?2,'x','x',?3)", params![id, body, st]).unwrap();
        }
        let pack = build_pack(&c, "clients", Some("p"), "presupuesto precio reels semanales");
        assert!(pack.text.contains("dos reels"));
        assert!(!pack.text.contains("secreto"));
        assert!(pack.text.contains("waiting for review"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn client_name_resolves_the_project() {
        let (dir, c) = db("client");
        c.execute("INSERT INTO clients (id, name, company, status, created_at, is_sample) VALUES ('c','Alejandro','Compro Oro Puerta de Jerez','active','x',0)", []).unwrap();
        c.execute("INSERT INTO projects (id, name, department, status, client_id, description, priority, created_at, updated_at, is_sample) VALUES ('p','Alejandro — Compro Oro Puerta de Jerez','clients','active','c','','medium','x','x',0)", []).unwrap();
        assert_eq!(resolve_project(&c, "qué le prometimos a Alejandro la última vez").map(|r| r.0), Some("p".into()));
        assert_eq!(resolve_project(&c, "nada que ver"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
