//! Import of conversation exports (ChatGPT `conversations.json`, Claude `conversations.json`,
//! zip files that contain one). Each conversation becomes one pending knowledge item with its
//! provenance. Candidate decisions, requirements and open questions are picked by keywords only
//! and are labelled as such: a model's or a person's statement in a chat is not a confirmed fact.

use crate::db::Db;
use crate::knowledge::{store, Found};
use serde_json::{json, Value};
use std::path::Path;
use tauri::State;

const MAX_CONV_CHARS: usize = 60_000;

struct Msg {
    role: String,
    text: String,
}

struct Conv {
    id: String,
    title: String,
    date: String,
    msgs: Vec<Msg>,
}

fn date_of(secs: f64) -> String {
    chrono::DateTime::<chrono::Local>::from(std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(secs.max(0.0))).format("%Y-%m-%d").to_string()
}

fn chatgpt(v: &Value) -> Vec<Conv> {
    let mut out = vec![];
    for c in v.as_array().cloned().unwrap_or_default() {
        let Some(map) = c["mapping"].as_object() else { continue };
        let mut nodes: Vec<(f64, Msg)> = map
            .values()
            .filter_map(|n| {
                let m = &n["message"];
                let role = m["author"]["role"].as_str()?;
                if role != "user" && role != "assistant" {
                    return None;
                }
                let parts = m["content"]["parts"].as_array()?;
                let text: String = parts.iter().filter_map(|p| p.as_str()).collect::<Vec<_>>().join("\n");
                if text.trim().is_empty() {
                    return None;
                }
                Some((m["create_time"].as_f64().unwrap_or(0.0), Msg { role: role.to_string(), text }))
            })
            .collect();
        nodes.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let created = c["create_time"].as_f64().or_else(|| nodes.first().map(|n| n.0)).unwrap_or(0.0);
        out.push(Conv { id: c["id"].as_str().or(c["conversation_id"].as_str()).unwrap_or("").to_string(), title: c["title"].as_str().unwrap_or("(untitled)").to_string(), date: if created > 0.0 { date_of(created) } else { String::new() }, msgs: nodes.into_iter().map(|n| n.1).collect() });
    }
    out
}

fn claude(v: &Value) -> Vec<Conv> {
    let mut out = vec![];
    for c in v.as_array().cloned().unwrap_or_default() {
        let Some(ms) = c["chat_messages"].as_array() else { continue };
        let msgs: Vec<Msg> = ms
            .iter()
            .filter_map(|m| {
                let role = match m["sender"].as_str()? { "human" => "user", "assistant" => "assistant", _ => return None };
                let text = m["text"].as_str().map(String::from).or_else(|| {
                    m["content"].as_array().map(|a| a.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"))
                })?;
                if text.trim().is_empty() { None } else { Some(Msg { role: role.to_string(), text }) }
            })
            .collect();
        let date = c["created_at"].as_str().map(|s| s.chars().take(10).collect()).unwrap_or_default();
        out.push(Conv { id: c["uuid"].as_str().unwrap_or("").to_string(), title: c["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("(untitled)").to_string(), date, msgs });
    }
    out
}

pub fn parse_export(v: &Value) -> Result<(&'static str, Vec<Conv>), String> {
    let first = v.as_array().and_then(|a| a.first()).ok_or("the file is not a list of conversations")?;
    if first.get("mapping").is_some() {
        Ok(("chatgpt", chatgpt(v)))
    } else if first.get("chat_messages").is_some() {
        Ok(("claude", claude(v)))
    } else {
        Err("unknown export format: expected a ChatGPT or Claude conversations.json".into())
    }
}

/// Sentences that look like a decision, a requirement or an open question. Keyword-based, shown as
/// candidates only.
pub fn candidates(msgs: &[Msg]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut dec, mut req, mut open) = (vec![], vec![], vec![]);
    let norm = |s: &str| s.trim().trim_start_matches(['-', '*', '#', '>', ' ']).chars().take(220).collect::<String>();
    for m in msgs {
        for raw in m.text.split(['\n', '.']) {
            let l = norm(raw);
            if l.chars().count() < 12 {
                continue;
            }
            let low = l.to_lowercase();
            let tag = |v: &mut Vec<String>| if v.len() < 12 && !v.contains(&l) { v.push(format!("({}) {}", m.role, l)) };
            if m.role == "user" && ["decidimos", "he decidido", "vamos a ", "we decided", "let's go with", "final decision", "decisión:", "decision:"].iter().any(|k| low.contains(k)) {
                tag(&mut dec);
            } else if ["debe ", "tiene que", "necesito que", "need to", "must ", "requirement", "requisito", "quiero que"].iter().any(|k| low.contains(k)) && m.role == "user" {
                tag(&mut req);
            } else if m.role == "user" && l.ends_with('?') || low.contains("pendiente") || low.contains("todo:") || low.contains("sin resolver") || low.contains("open question") {
                tag(&mut open);
            }
        }
    }
    (dec, req, open)
}

fn render(source: &str, file: &str, c: &Conv) -> String {
    let (dec, req, open) = candidates(&c.msgs);
    let list = |v: &Vec<String>| if v.is_empty() { "(none found by keyword)\n".to_string() } else { v.iter().map(|s| format!("- {s}\n")).collect() };
    let mut t = format!(
        "Conversation from a {source} export ({file}), dated {}. {} messages. A conversation records what was said; none of it is verified, and an assistant's proposal is not a confirmed implementation.\n\n## Candidate decisions (keyword-selected, unverified)\n{}\n## Candidate requirements (keyword-selected, unverified)\n{}\n## Open questions (keyword-selected)\n{}\n## Transcript\n",
        if c.date.is_empty() { "unknown date" } else { &c.date }, c.msgs.len(), list(&dec), list(&req), list(&open)
    );
    for m in &c.msgs {
        if t.chars().count() > MAX_CONV_CHARS {
            t.push_str("\n[transcript truncated here]\n");
            break;
        }
        t.push_str(&format!("\n{}: {}\n", m.role.to_uppercase(), m.text));
    }
    t
}

pub fn read_export_file(path: &Path) -> Result<Value, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let bytes = if ext == "zip" {
        let o = std::process::Command::new("/usr/bin/unzip").args(["-p"]).arg(path).arg("conversations.json").output().map_err(|e| e.to_string())?;
        if !o.status.success() || o.stdout.is_empty() {
            return Err("the zip does not contain conversations.json".into());
        }
        o.stdout
    } else if ext == "json" {
        std::fs::read(path).map_err(|e| format!("cannot read the file: {e}"))?
    } else {
        return Err("choose a conversations.json or an export .zip".into());
    };
    serde_json::from_slice(&bytes).map_err(|e| format!("not valid JSON: {e}"))
}

pub fn to_found(source: &str, file: &str, convs: &[Conv]) -> Vec<Found> {
    convs
        .iter()
        .filter(|c| c.msgs.len() >= 2)
        .map(|c| {
            let content = render(source, file, c);
            Found {
                path: format!("export:{source}:{}", if c.id.is_empty() { &c.title } else { &c.id }),
                title: format!("Conversation: {}", c.title),
                kind: "doc",
                category: "history",
                // A chat is a claim by people and a model, never a confirmed fact.
                confidence: "low",
                bytes: content.len() as i64,
                content,
                source_date: c.date.clone(),
            }
        })
        .collect()
}

#[tauri::command]
pub fn knowledge_import_export(db: State<Db>, project_id: String, file_path: String) -> Result<Value, String> {
    let path = std::path::PathBuf::from(file_path.trim());
    if !path.is_file() {
        return Err("that file does not exist".into());
    }
    let v = read_export_file(&path)?;
    let (source, convs) = parse_export(&v)?;
    let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("export").to_string();
    let found = to_found(source, &file, &convs);
    if found.is_empty() {
        return Err("the export has no conversation with at least two messages".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stats = store(&conn, &project_id, &format!("export:{source}:{file}"), &found);
    stats["conversations"] = json!(found.len());
    stats["format"] = json!(source);
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chatgpt_export_is_ordered_and_marked_unverified() {
        let v = json!([{"id": "c1", "title": "Oro", "create_time": 1_700_000_000.0, "mapping": {
            "b": {"message": {"author": {"role": "assistant"}, "create_time": 2.0, "content": {"parts": ["Propongo usar plantilla A."]}}},
            "a": {"message": {"author": {"role": "user"}, "create_time": 1.0, "content": {"parts": ["Necesito que el informe tenga cifras reales. ¿Hay datos de septiembre?"]}}},
            "s": {"message": {"author": {"role": "system"}, "create_time": 0.5, "content": {"parts": ["x"]}}}
        }}]);
        let (src, convs) = parse_export(&v).unwrap();
        assert_eq!(src, "chatgpt");
        let f = to_found(src, "conversations.json", &convs);
        assert_eq!(f.len(), 1);
        assert!(f[0].content.find("USER:").unwrap() < f[0].content.find("ASSISTANT:").unwrap());
        assert_eq!(f[0].confidence, "low");
        assert!(f[0].content.contains("Candidate requirements (keyword-selected, unverified)"));
        assert!(f[0].content.contains("(user) Necesito que el informe tenga cifras reales"));
        assert!(f[0].path.starts_with("export:chatgpt:c1"));
    }

    #[test]
    fn claude_export_is_read_and_reimport_is_idempotent() {
        let v = json!([{"uuid": "u1", "name": "SEO", "created_at": "2026-05-29T10:00:00Z", "chat_messages": [
            {"sender": "human", "text": "Vamos a priorizar la ficha de Google. Decisión: empezar por reseñas."},
            {"sender": "assistant", "text": "De acuerdo."}]}]);
        let (src, convs) = parse_export(&v).unwrap();
        assert_eq!(src, "claude");
        let found = to_found(src, "x.json", &convs);
        assert_eq!(found[0].source_date, "2026-05-29");
        let dir = std::env::temp_dir().join(format!("sos_conv_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = crate::db::init(&dir);
        conn.execute("INSERT INTO projects (id, name, department, status, created_at, updated_at) VALUES ('p','P','clients','active','t','t')", []).unwrap();
        let s1 = store(&conn, "p", "export:claude:x.json", &found);
        let s2 = store(&conn, "p", "export:claude:x.json", &found);
        assert_eq!(s1["added"], 1);
        assert_eq!(s2["unchanged"], 1);
        let st: String = conn.query_row("SELECT review_status FROM context_items WHERE project_id='p'", [], |r| r.get(0)).unwrap();
        assert_eq!(st, "pending");
        assert!(parse_export(&json!([{"foo": 1}])).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
