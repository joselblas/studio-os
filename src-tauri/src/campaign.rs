//! Campaigns: a reusable way to run a multi-phase production (social video first) on top of the
//! existing execution contract. Nothing here is a second execution engine. A phase points at an
//! ordinary execution; gates are human approvals; the rules about facts and publishing are code.
//!
//! What this module can do by itself: technical inventory and technical QA (ffprobe/ffmpeg),
//! the fact registry, per-publication approvals and the guided Meta checklist. Creative planning
//! and copy use the normal executors. Editing is delegated to Productora (contract in docs/).
//! Studio OS never publishes, schedules or uploads anything.

use crate::db::{self, Db};
use crate::exec;
use crate::lab;
use crate::video_tools as vt;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tauri::{Emitter, Manager, State};

fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn data_dir() -> PathBuf {
    lab::app_dir_default().join("campaigns")
}
fn cdir(id: &str) -> PathBuf {
    data_dir().join(id)
}
fn notify(app: &tauri::AppHandle, id: &str) {
    let _ = app.emit("campaign://update", json!({"id": id}));
}

pub const PHASES: &[(&str, &str, &str)] = &[
    ("inventory", "none", "Media inventory (technical)"),
    ("creative", "plan", "Creative direction"),
    ("edit", "none", "Editing and motion design"),
    ("qa", "visual", "Quality control"),
    ("copy", "captions", "Social copy and fact check"),
    ("publish", "publication", "Publication (guided Meta Business Suite)"),
];

fn deps(phase: &str) -> &'static [&'static str] {
    match phase {
        "creative" => &["inventory"],
        "edit" => &["creative"],
        "qa" => &["edit"],
        "copy" => &["creative"],
        "publish" => &["qa", "copy"],
        _ => &[],
    }
}

// ---------------------------------------------------------------------------------------
// Productora and capability honesty
// ---------------------------------------------------------------------------------------

const PRODUCTORA_TYPES: &[&str] = &["video.inventario", "video.montaje", "video.control"];

fn productora_dir() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Estudio/productora")
}

/// Which of the contract's job types the Productora checkout really defines. Reads file names only.
pub fn productora_types() -> (bool, Vec<String>) {
    let dir = productora_dir().join("trabajos");
    let present = std::fs::read_dir(&dir).map(|rd| rd.flatten().filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".json").map(String::from)).collect::<Vec<_>>()).unwrap_or_default();
    (dir.is_dir(), present)
}

fn have(bin: &str) -> bool {
    exec::tool_path(bin).is_some()
}

pub fn capability_matrix() -> Vec<Value> {
    let (found, present) = productora_types();
    let missing: Vec<&str> = PRODUCTORA_TYPES.iter().filter(|t| !present.iter().any(|p| p == *t)).cloned().collect();
    let whisper = ["whisper", "whisper-cli", "mlx_whisper", "whisper-cpp"].iter().any(|b| have(b));
    let item = |name: &str, level: &str, detail: String| json!({"name": name, "level": level, "detail": detail});
    vec![
        item("Technical inventory (ffprobe)", if have("ffprobe") { "implemented" } else { "pending" }, if have("ffprobe") { "ffprobe found; incremental, read-only".into() } else { "ffprobe not installed".into() }),
        item("Thumbnails", if have("ffmpeg") { "implemented" } else { "pending" }, "one frame per clip, bounded per run".into()),
        item("Contact sheets of the library", "pending", "not implemented".into()),
        item("Transcription", if whisper { "available" } else { "pending" }, if whisper { "a Whisper command exists on this Mac but no Studio OS phase calls it yet".into() } else { "no Whisper command found on this Mac; not part of this release".into() }),
        item("Semantic analysis (people, products, moments)", "pending", "no vision or transcript pipeline; clips are never described as containing anything".into()),
        item("Creative plan and copy", "implemented", "through the executors you allowed; checked only with real runs".into()),
        item("Editing and motion design", if have("ffmpeg") { "implemented" } else { "pending" }, if have("ffmpeg") { "Studio OS assembles each piece with ffmpeg: short real segments, scaled and cropped, silent audio track, no motion graphics. The selection is mechanical (nobody has watched the clips), so the visual review decides. Productora can replace it later".into() } else { "ffmpeg not installed".into() }),
        item("Technical QA of exports", if have("ffmpeg") { "implemented" } else { "pending" }, "dimensions, codec, fps, integrity, black frames, loudness, peaks, frame sheet; text and framing need a person".into()),
        item("Fact registry and publication rules", "implemented", "tested with synthetic cases".into()),
        item("Meta Business Suite", "guided", "checklist and per-publication approval; uploading, scheduling and verifying are done by you".into()),
    ]
}

// ---------------------------------------------------------------------------------------
// Fact registry (deterministic, no model)
// ---------------------------------------------------------------------------------------

const RISKY_PHRASES: &[&str] = &["transferencia inmediata", "pago inmediato", "pago al instante", "mejor precio", "sin comisión", "sin comision", "gratis", "garantizado", "garantía", "garantia", "descuento", "immediate transfer", "best price", "no commission", "free", "guaranteed"];

fn norm(s: &str) -> String {
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn short_hash(s: &str) -> String {
    let mut h: u64 = 1469598103934665603;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    format!("{:08x}", (h & 0xffff_ffff) as u32)
}

/// Numbers, years, amounts, quantities, percentages and risky commercial phrases in a text.
pub fn extract_claims(text: &str, source: &str) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let push = |out: &mut Vec<Value>, kind: &str, t: String, ctx: String| {
        let id = format!("c-{}", short_hash(&format!("{kind}|{}", norm(&t))));
        if !out.iter().any(|c| c["id"] == id.as_str()) {
            out.push(json!({"id": id, "kind": kind, "text": t, "context": ctx, "source": source, "status": "pending", "note": ""}));
        }
    };
    while i < chars.len() {
        if chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_alphanumeric()) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || ((chars[i] == '.' || chars[i] == ',') && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())) {
                i += 1;
            }
            // skip times such as 10:00 and hashtags such as #2026
            if i < chars.len() && chars[i] == ':' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                continue;
            }
            if start > 0 && chars[start - 1] == '#' {
                continue;
            }
            let num: String = chars[start..i].iter().collect();
            let rest: String = chars[i..].iter().take(14).collect::<String>().to_lowercase();
            let rest_t = rest.trim_start();
            let before: String = chars[start.saturating_sub(2)..start].iter().collect();
            let digits_only: String = num.chars().filter(|c| c.is_ascii_digit()).collect();
            let kind = if rest_t.starts_with('€') || before.contains('€') || rest_t.starts_with("eur") || rest_t.starts_with("euro") {
                "amount"
            } else if rest_t.starts_with('%') || rest_t.starts_with("por ciento") || rest_t.starts_with("percent") {
                "percent"
            } else if digits_only.len() == 4 && num.len() == 4 && (1000..=2099).contains(&digits_only.parse::<i32>().unwrap_or(0)) {
                "year"
            } else {
                "number"
            };
            let end = (i + 18).min(chars.len());
            let ctx: String = chars[start.saturating_sub(24)..end].iter().collect::<String>().replace('\n', " ");
            let shown: String = chars[start.saturating_sub(if kind == "amount" && before.contains('€') { 2 } else { 0 })..(i + rest_t.chars().take_while(|c| !c.is_whitespace()).count() + (rest.len() - rest_t.len()).min(1)).min(chars.len())].iter().collect();
            let shown = if kind == "year" { num.clone() } else { shown.trim().trim_end_matches(|c: char| ".,;:!?)".contains(c)).to_string() };
            push(&mut out, kind, shown, ctx.trim().to_string());
        } else {
            i += 1;
        }
    }
    let low = text.to_lowercase();
    for p in RISKY_PHRASES {
        if low.contains(p) {
            push(&mut out, "commercial", p.to_string(), format!("phrase \"{p}\" appears in the text"));
        }
    }
    out
}

const FLAGS: &[(&str, &str)] = &[
    ("flag-people", "People on camera: consent and who appears"),
    ("flag-ownership", "Ownership of the items shown belongs to the shop"),
    ("flag-commercial", "Commercial information (name, address, offers) is current"),
    ("flag-transcript", "Subtitles transcribed by ear were checked against the audio"),
    ("flag-music", "Music licence and attribution"),
];

/// Recomputes the registry for a piece from everything it says, keeping decisions already taken.
pub fn rebuild_claims(existing: &[Value], texts: &[(&str, String)], has_music: bool, has_subtitles: bool) -> Vec<Value> {
    let mut fresh: Vec<Value> = vec![];
    for (source, t) in texts {
        for c in extract_claims(t, source) {
            if !fresh.iter().any(|f| f["id"] == c["id"]) {
                fresh.push(c);
            }
        }
    }
    let years: BTreeSet<String> = fresh.iter().filter(|c| c["kind"] == "year").filter_map(|c| c["text"].as_str().map(String::from)).collect();
    if years.len() >= 2 {
        let t = format!("years differ: {}", years.iter().cloned().collect::<Vec<_>>().join(", "));
        fresh.push(json!({"id": "year-conflict", "kind": "year_conflict", "text": t, "context": "two different years appear in this piece (for example spoken and written)", "source": "registry", "status": "pending", "note": ""}));
    }
    for (id, label) in FLAGS {
        let na = (*id == "flag-music" && !has_music) || (*id == "flag-transcript" && !has_subtitles);
        fresh.push(json!({"id": id, "kind": "flag", "text": label, "context": "", "source": "standing", "status": if na { "not_applicable" } else { "pending" }, "note": ""}));
    }
    for f in fresh.iter_mut() {
        if let Some(old) = existing.iter().find(|o| o["id"] == f["id"]) {
            let keep_na = f["status"] == "not_applicable" && f["kind"] == "flag" && old["status"] == "pending";
            if !keep_na {
                f["status"] = old["status"].clone();
            }
            f["note"] = old["note"].clone();
        }
    }
    fresh
}

pub fn unresolved(claims: &[Value]) -> Vec<String> {
    claims.iter().filter(|c| !matches!(c["status"].as_str(), Some("confirmed") | Some("not_applicable"))).map(|c| format!("{} ({})", c["text"].as_str().unwrap_or(""), c["status"].as_str().unwrap_or("pending"))).collect()
}

pub const CLAIM_STATUSES: &[&str] = &["confirmed", "pending", "unverified", "not_applicable"];

// ---------------------------------------------------------------------------------------
// Publications: one approval per piece and platform, bound to exactly what was approved
// ---------------------------------------------------------------------------------------

pub const PLATFORMS: &[&str] = &["instagram", "facebook"];

pub fn caption_hash(piece: &Value, platform: &str) -> String {
    short_hash(piece["copy"][platform].as_str().unwrap_or(""))
}

fn file_sig(path: &str) -> String {
    std::fs::metadata(path).map(|m| format!("{}:{}", m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0))).unwrap_or_default()
}

/// The state a publication is really in now. An approval that no longer matches the caption or the
/// file is reported as stale, never as approved.
pub fn publication_state(piece: &Value, platform: &str) -> String {
    let p = &piece["publications"][platform];
    let st = p["state"].as_str().unwrap_or("not_ready");
    if matches!(st, "approved" | "upload_confirmed" | "scheduled" | "verified" | "processing") {
        let same = p["caption_hash"] == json!(caption_hash(piece, platform)) && p["file_sig"] == json!(file_sig(piece["export_path"].as_str().unwrap_or("")));
        if !same && st != "verified" {
            return "approval_stale".into();
        }
    }
    st.to_string()
}

pub fn publication_blockers(piece: &Value, platform: &str, qa_gate_ok: bool) -> Vec<String> {
    let mut b = vec![];
    if !PLATFORMS.contains(&platform) {
        return vec![format!("unknown platform {platform}")];
    }
    let path = piece["export_path"].as_str().unwrap_or("");
    if path.is_empty() || !Path::new(path).is_file() {
        b.push("the exported video file is not there".into());
    }
    if !qa_gate_ok {
        b.push("quality control has not been approved".into());
    }
    if piece["qa"]["failed"].as_i64().unwrap_or(1) != 0 {
        b.push("the machine checks of this video did not pass".into());
    }
    if piece["copy"][platform].as_str().map(|c| c.trim().is_empty()).unwrap_or(true) {
        b.push(format!("there is no {platform} caption"));
    }
    if piece["copy"]["date"].as_str().unwrap_or("").is_empty() || piece["copy"]["time"].as_str().unwrap_or("").is_empty() {
        b.push("date and time are not set".into());
    }
    let un = unresolved(piece["claims"].as_array().map(|a| a.as_slice()).unwrap_or(&[]));
    if !un.is_empty() {
        b.push(format!("{} claim(s) or check(s) not confirmed: {}", un.len(), un.iter().take(4).cloned().collect::<Vec<_>>().join("; ")));
    }
    b
}

/// Applies a person's action to one publication. There is deliberately no "publish now" action.
pub fn publication_action(piece: &mut Value, platform: &str, action: &str, data: &Value, qa_gate_ok: bool) -> Result<(), String> {
    let cur = publication_state(piece, platform);
    let now = db::now();
    let mut p = piece["publications"][platform].clone();
    if !p.is_object() {
        p = json!({});
    }
    let mut log = p["history"].as_array().cloned().unwrap_or_default();
    match action {
        "approve" => {
            let b = publication_blockers(piece, platform, qa_gate_ok);
            if !b.is_empty() {
                return Err(format!("cannot approve this publication yet: {}", b.join(" | ")));
            }
            p["state"] = json!("approved");
            p["caption_hash"] = json!(caption_hash(piece, platform));
            p["file_sig"] = json!(file_sig(piece["export_path"].as_str().unwrap_or("")));
            p["approved_at"] = json!(now);
        }
        "revoke" => {
            p["state"] = json!("not_ready");
        }
        "confirm_upload" => {
            if cur != "approved" {
                return Err(format!("the publication must be approved first (now: {cur})"));
            }
            p["state"] = json!("upload_confirmed");
            p["upload_confirmed_at"] = json!(now);
        }
        "confirm_scheduled" => {
            if cur != "upload_confirmed" {
                return Err(format!("confirm the upload first (now: {cur})"));
            }
            let tz = data["timezone"].as_str().unwrap_or("").trim();
            let (d, t) = (data["date"].as_str().unwrap_or("").trim(), data["time"].as_str().unwrap_or("").trim());
            if tz.is_empty() || d.is_empty() || t.is_empty() {
                return Err("date, time and the time zone shown by Meta are all required; Studio OS does not assume the time zone".into());
            }
            p["state"] = json!("scheduled");
            p["scheduled"] = json!({"date": d, "time": t, "timezone": tz});
            p["scheduled_confirmed_at"] = json!(now);
        }
        "report_processing" => {
            if !matches!(cur.as_str(), "scheduled" | "processing") {
                return Err("only a scheduled publication can be processing".into());
            }
            p["state"] = json!("processing");
        }
        "confirm_verified" => {
            if !matches!(cur.as_str(), "scheduled" | "processing") {
                return Err(format!("only a scheduled publication can be verified (now: {cur})"));
            }
            let missing: Vec<&str> = ["video", "caption", "account", "date", "time", "timezone"].iter().filter(|k| data["checks"][**k] != json!(true)).cloned().collect();
            if !missing.is_empty() {
                return Err(format!("verification in Scheduled content is incomplete: {} not confirmed", missing.join(", ")));
            }
            p["state"] = json!("verified");
            p["verified_at"] = json!(now);
        }
        other => return Err(format!("unknown action {other}")),
    }
    log.push(json!({"action": action, "at": now}));
    p["history"] = json!(log);
    piece["publications"][platform] = p;
    Ok(())
}

pub fn guide_steps(platform: &str, piece: &Value) -> Vec<String> {
    let acct = if platform == "instagram" { "Instagram account" } else { "Facebook Page" };
    vec![
        "Open Meta Business Suite yourself and sign in. Studio OS does not log in for you; stop at any login, CAPTCHA or verification.".into(),
        format!("Check that the connected {acct} is the client's. Do not switch accounts or change permissions."),
        format!("Prepare this one publication only: piece {} for {platform}.", piece["position"]),
        format!("Upload the exported file yourself: {}", piece["export_path"].as_str().unwrap_or("(no export)")),
        "Paste the approved caption exactly as approved here. If you change it, the approval becomes stale.".into(),
        "Set the date and time. Read the time zone shown by Meta and write it down when you confirm: it is not assumed.".into(),
        "Look at the preview. Leave the default subtitle and remix options as they are. Do not touch ads, budgets or page settings.".into(),
        "Use Schedule or Save as draft. Never Share now.".into(),
        "Open Content > Scheduled and check video, caption, account, date, time and time zone. If it says Processing, report that here and check again later.".into(),
    ]
}

// ---------------------------------------------------------------------------------------
// Parsing model output into pieces and copy, and natural-language revisions
// ---------------------------------------------------------------------------------------

pub fn parse_pieces(md: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut cur: Option<(String, String)> = None;
    for l in md.lines() {
        let t = l.trim_start_matches('#').trim();
        let is_h = l.starts_with('#');
        let low = t.to_lowercase();
        if is_h && (low.starts_with("piece ") || low.starts_with("pieza ") || low.starts_with("reel ")) {
            if let Some(c) = cur.take() {
                out.push(c);
            }
            let title = t.split_once(':').map(|x| x.1.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| t.to_string());
            cur = Some((title, String::new()));
        } else if is_h && cur.is_some() && l.starts_with("## ") {
            out.push(cur.take().unwrap());
        } else if let Some(c) = cur.as_mut() {
            c.1.push_str(l);
            c.1.push('\n');
        }
    }
    if let Some(c) = cur {
        out.push(c);
    }
    out.into_iter().map(|(t, c)| (t, c.trim().to_string())).collect()
}

pub fn parse_copy(md: &str) -> Vec<(usize, Value)> {
    let mut out: Vec<(usize, Value)> = vec![];
    let mut cur: Option<(usize, serde_json::Map<String, Value>)> = None;
    for l in md.lines() {
        let t = l.trim_start_matches('#').trim();
        let low = t.to_lowercase();
        if l.starts_with('#') && (low.starts_with("piece ") || low.starts_with("pieza ")) {
            if let Some((n, m)) = cur.take() {
                out.push((n, Value::Object(m)));
            }
            let n: usize = low.split_whitespace().nth(1).map(|x| x.trim_end_matches(':').chars().take_while(|c| c.is_ascii_digit()).collect::<String>()).and_then(|x| x.parse().ok()).unwrap_or(0);
            cur = Some((n, serde_json::Map::new()));
        } else if let Some((_, m)) = cur.as_mut() {
            let l2 = t.trim_start_matches(['-', '*', ' ']).trim_start_matches("**");
            for (key, field) in [("instagram", "instagram"), ("facebook", "facebook"), ("hook", "hook"), ("cta", "cta"), ("hashtags", "hashtags"), ("date", "date"), ("fecha", "date"), ("time", "time"), ("hora", "time"), ("notes", "notes"), ("notas", "notes")] {
                let ll = l2.to_lowercase();
                if ll.starts_with(key) {
                    if let Some((_, v)) = l2.split_once(':') {
                        let v = v.trim().trim_start_matches("**").trim();
                        if !v.is_empty() {
                            m.insert(field.into(), json!(v));
                        }
                    }
                }
            }
        }
    }
    if let Some((n, m)) = cur {
        out.push((n, Value::Object(m)));
    }
    out.into_iter().filter(|(n, _)| *n > 0).collect()
}

/// Which piece a comment is about: "el segundo vídeo", "reel 3", "piece 2", "the fifth".
pub fn piece_from_text(text: &str, count: usize) -> Option<usize> {
    let low = text.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    for (i, w) in words.iter().enumerate() {
        if matches!(*w, "video" | "vídeo" | "reel" | "pieza" | "piece" | "clip") {
            if let Some(n) = words.get(i + 1).and_then(|x| x.parse::<usize>().ok()) {
                if n >= 1 && n <= count {
                    return Some(n);
                }
            }
        }
    }
    let ord = [("primer", 1), ("primero", 1), ("primera", 1), ("first", 1), ("segundo", 2), ("segunda", 2), ("second", 2), ("tercer", 3), ("tercero", 3), ("tercera", 3), ("third", 3), ("cuarto", 4), ("cuarta", 4), ("fourth", 4), ("quinto", 5), ("quinta", 5), ("fifth", 5), ("sexto", 6), ("sexta", 6), ("sixth", 6)];
    for w in &words {
        if let Some((_, n)) = ord.iter().find(|(o, _)| o == w) {
            if *n <= count {
                return Some(*n);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------------------
// Storage helpers
// ---------------------------------------------------------------------------------------

fn j(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}

fn campaign_row(conn: &Connection, id: &str) -> Option<Value> {
    conn.query_row("SELECT id, project_id, client_id, title, brief, state, config, created_at, updated_at FROM campaigns WHERE id = ?1", params![id], |r| {
        Ok(json!({"id": r.get::<_, String>(0)?, "project_id": r.get::<_, Option<String>>(1)?, "client_id": r.get::<_, Option<String>>(2)?, "title": r.get::<_, String>(3)?, "brief": r.get::<_, String>(4)?, "state": r.get::<_, String>(5)?, "config": j(&r.get::<_, String>(6)?), "created_at": r.get::<_, String>(7)?, "updated_at": r.get::<_, String>(8)?}))
    })
    .ok()
}

fn phases(conn: &Connection, id: &str) -> Vec<Value> {
    let mut v: Vec<Value> = conn
        .prepare("SELECT phase, state, gate, attempt, execution_id, history, artifacts, note, updated_at FROM campaign_phases WHERE campaign_id = ?1")
        .and_then(|mut s| {
            s.query_map(params![id], |r| Ok(json!({"phase": r.get::<_, String>(0)?, "state": r.get::<_, String>(1)?, "gate": r.get::<_, String>(2)?, "attempt": r.get::<_, i64>(3)?, "execution_id": r.get::<_, Option<String>>(4)?, "history": j(&r.get::<_, String>(5)?), "artifacts": j(&r.get::<_, String>(6)?), "note": r.get::<_, Option<String>>(7)?, "updated_at": r.get::<_, String>(8)?}))).map(|it| it.flatten().collect())
        })
        .unwrap_or_default();
    let order = |p: &Value| PHASES.iter().position(|x| p["phase"] == x.0).unwrap_or(9);
    v.sort_by_key(order);
    v
}

fn phase_state(conn: &Connection, id: &str, phase: &str) -> String {
    conn.query_row("SELECT state FROM campaign_phases WHERE campaign_id = ?1 AND phase = ?2", params![id, phase], |r| r.get(0)).unwrap_or_else(|_| "pending".into())
}

fn set_phase(conn: &Connection, id: &str, phase: &str, state: &str, note: Option<&str>) {
    let _ = conn.execute("UPDATE campaign_phases SET state = ?3, note = COALESCE(?4, note), updated_at = ?5 WHERE campaign_id = ?1 AND phase = ?2", params![id, phase, state, note, db::now()]);
    let _ = conn.execute("UPDATE campaigns SET updated_at = ?2 WHERE id = ?1", params![id, db::now()]);
}

/// Starts a new attempt: the previous execution and outcome go to history, nothing is erased.
fn begin_attempt(conn: &Connection, id: &str, phase: &str) -> i64 {
    let row: Option<(i64, Option<String>, String, Option<String>, String)> = conn.query_row("SELECT attempt, execution_id, state, note, history FROM campaign_phases WHERE campaign_id = ?1 AND phase = ?2", params![id, phase], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).ok();
    let Some((attempt, exec_id, state, note, hist)) = row else { return 1 };
    let mut h: Vec<Value> = serde_json::from_str(&hist).unwrap_or_default();
    if attempt > 0 {
        h.push(json!({"attempt": attempt, "execution_id": exec_id, "state": state, "note": note, "at": db::now()}));
    }
    let _ = conn.execute("UPDATE campaign_phases SET attempt = ?3, history = ?4, execution_id = NULL, state = 'running', updated_at = ?5 WHERE campaign_id = ?1 AND phase = ?2", params![id, phase, attempt + 1, Value::Array(h).to_string(), db::now()]);
    attempt + 1
}

fn add_artifact(conn: &Connection, id: &str, phase: &str, label: &str, path: &str, kind: &str, attempt: i64) {
    let cur: String = conn.query_row("SELECT artifacts FROM campaign_phases WHERE campaign_id = ?1 AND phase = ?2", params![id, phase], |r| r.get(0)).unwrap_or_else(|_| "[]".into());
    let mut v: Vec<Value> = serde_json::from_str(&cur).unwrap_or_default();
    v.push(json!({"label": label, "path": path, "kind": kind, "attempt": attempt}));
    let _ = conn.execute("UPDATE campaign_phases SET artifacts = ?3 WHERE campaign_id = ?1 AND phase = ?2", params![id, phase, Value::Array(v).to_string()]);
}

fn pieces(conn: &Connection, id: &str) -> Vec<Value> {
    conn.prepare("SELECT id, position, title, concept, spec, spec_version, spec_history, export_path, qa, claims, copy, publications FROM campaign_pieces WHERE campaign_id = ?1 ORDER BY position")
        .and_then(|mut s| {
            s.query_map(params![id], |r| {
                Ok(json!({"id": r.get::<_, String>(0)?, "position": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?, "concept": r.get::<_, String>(3)?, "spec": j(&r.get::<_, String>(4)?), "spec_version": r.get::<_, i64>(5)?, "spec_history": j(&r.get::<_, String>(6)?),
                          "export_path": r.get::<_, Option<String>>(7)?, "qa": j(&r.get::<_, String>(8)?), "claims": j(&r.get::<_, String>(9)?), "copy": j(&r.get::<_, String>(10)?), "publications": j(&r.get::<_, String>(11)?)}))
            })
            .map(|it| it.flatten().collect())
        })
        .unwrap_or_default()
}

fn piece_by_id(conn: &Connection, piece_id: &str) -> Option<(String, Value)> {
    let cid: String = conn.query_row("SELECT campaign_id FROM campaign_pieces WHERE id = ?1", params![piece_id], |r| r.get(0)).ok()?;
    pieces(conn, &cid).into_iter().find(|p| p["id"] == piece_id).map(|p| (cid, p))
}

fn save_piece(conn: &Connection, p: &Value) {
    let _ = conn.execute(
        "UPDATE campaign_pieces SET title=?2, concept=?3, spec=?4, spec_version=?5, spec_history=?6, export_path=?7, qa=?8, claims=?9, copy=?10, publications=?11, updated_at=?12 WHERE id=?1",
        params![p["id"].as_str().unwrap_or(""), p["title"].as_str().unwrap_or(""), p["concept"].as_str().unwrap_or(""), p["spec"].to_string(), p["spec_version"].as_i64().unwrap_or(1), p["spec_history"].to_string(), p["export_path"].as_str(), p["qa"].to_string(), p["claims"].to_string(), p["copy"].to_string(), p["publications"].to_string(), db::now()],
    );
}

fn add_piece(conn: &Connection, cid: &str, position: i64, title: &str, concept: &str) -> String {
    let id = uid();
    let claims = rebuild_claims(&[], &[("concept", concept.to_string())], false, false);
    let _ = conn.execute("INSERT INTO campaign_pieces (id, campaign_id, position, title, concept, claims, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)", params![id, cid, position, title, concept, Value::Array(claims).to_string(), db::now()]);
    id
}

/// Recomputes one piece's fact registry from its caption, spec and transcript text.
fn refresh_claims(p: &mut Value) {
    let mut texts: Vec<(&str, String)> = vec![];
    for k in ["instagram", "facebook", "hook", "cta"] {
        if let Some(t) = p["copy"][k].as_str() {
            texts.push(("caption", t.to_string()));
        }
    }
    let mut spec_text = String::new();
    for k in ["titles", "labels", "caps"] {
        if let Some(a) = p["spec"][k].as_array() {
            for x in a {
                if let Some(t) = x["text"].as_str() {
                    spec_text.push_str(&t.replace("\\N", " ").replace("\\n", " "));
                    spec_text.push('\n');
                }
            }
        }
    }
    if let Some(e) = p["spec"]["endcard"].as_object() {
        for v in e.values() {
            if let Some(s) = v.as_str() {
                spec_text.push_str(s);
                spec_text.push('\n');
            }
            if let Some(a) = v.as_array() {
                for s in a.iter().filter_map(|x| x.as_str()) {
                    spec_text.push_str(s);
                    spec_text.push('\n');
                }
            }
        }
    }
    if !spec_text.is_empty() {
        texts.push(("on-screen text", spec_text));
    }
    if let Some(t) = p["spec"]["transcript"].as_str() {
        texts.push(("transcript", t.to_string()));
    }
    texts.push(("concept", p["concept"].as_str().unwrap_or("").to_string()));
    let has_music = p["spec"]["music"].is_object() || p["spec"]["music"].as_str().map(|s| !s.is_empty()).unwrap_or(false);
    let has_subs = p["spec"]["caps"].as_array().map(|a| !a.is_empty()).unwrap_or(false) || p["spec"]["transcript"].is_string();
    let existing = p["claims"].as_array().cloned().unwrap_or_default();
    p["claims"] = json!(rebuild_claims(&existing, &texts, has_music, has_subs));
}

// ---------------------------------------------------------------------------------------
// Tool executions (inventory and QA appear in Work like any other execution)
// ---------------------------------------------------------------------------------------

fn record_tool_exec(app: &tauri::AppHandle, project_id: Option<&str>, department: &str, playbook: &str, title: &str, request: &str, steps: Vec<Value>, deliverable: &str, evidence: Vec<Value>, validation: Value, wall_ms: i64, gate: bool, error: Option<&str>) -> String {
    let id = uid();
    let db = app.state::<Db>();
    if let Ok(conn) = db.0.lock() {
        let agent: Option<(String, String)> = conn.query_row("SELECT id, name FROM agents WHERE lead_of = ?1", params![department], |r| Ok((r.get(0)?, r.get(1)?))).ok();
        let (state, review, note) = if error.is_some() { ("failed", "none", None) } else if gate { ("review_requested", "requested", None) } else { ("approved", "approved", Some("Automatic: read-only technical step, no approval gate. Nothing was changed.")) };
        let t = db::now();
        let _ = conn.execute(
            "INSERT INTO executions (id, project_id, department, agent_id, agent_name, playbook, title, request, state, steps, plan, deliverable, evidence, validation, review_status, review_note, reviewed_at, usage_source, wall_ms, error, created_at, started_at, finished_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,'unavailable',?18,?19,?20,?20,?20)",
            params![id, project_id, department, agent.as_ref().map(|a| a.0.clone()), agent.map(|a| a.1).unwrap_or_else(|| "Studio".into()), playbook, title, request, state, Value::Array(steps).to_string(),
                    json!({"playbook": playbook, "model": null, "model_reason": "No model: deterministic tools only (ffprobe / ffmpeg)", "complexity": "n/a"}).to_string(), deliverable, Value::Array(evidence).to_string(), validation.to_string(), review, note, if gate || error.is_some() { None } else { Some(t.clone()) }, wall_ms, error, t],
        );
    }
    id
}

fn st(stage: &str, status: &str, detail: &str) -> Value {
    json!({"stage": stage, "status": status, "detail": detail, "at": db::now()})
}

fn activity(app: &tauri::AppHandle, agent: &str, state: &str, label: &str) {
    let _ = app.emit("office://activity", json!({"agent": agent, "state": state, "label": label, "ok": null}));
}

fn fmt_secs(s: f64) -> String {
    format!("{}:{:02}:{:02}", (s / 3600.0) as i64, ((s % 3600.0) / 60.0) as i64, (s % 60.0) as i64)
}

pub fn inventory_markdown(r: &Value) -> String {
    let mut m = String::from("# Media inventory (technical only)\n\n");
    m.push_str(&format!("- Videos found: {}. Probed in this run: {}. Reused from the previous inventory: {}. Unreadable: {}.\n", r["files_found"], r["probed_now"], r["reused_from_cache"], r["unreadable"]));
    m.push_str(&format!("- Total duration: {}. Clips without an audio track: {}. Thumbnails: {} ({} new).\n", fmt_secs(r["total_seconds"].as_f64().unwrap_or(0.0)), r["with_no_audio"], r["thumbnails"], r["thumbnails_made_now"]));
    if r["interrupted"] == true {
        m.push_str("- This run was paused part of the way. Running it again continues without repeating work.\n");
    }
    m.push_str("\n## What this is not\nThis is a technical inventory made with ffprobe. No clip was watched, listened to, transcribed or described. Nothing here says who or what appears in any clip.\nNot done: ");
    m.push_str(&r["not_done"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("; ")).unwrap_or_default());
    m.push_str(".\n\n## By folder\n| Folder | Clips | Duration |\n|---|---|---|\n");
    for f in r["by_folder"].as_array().cloned().unwrap_or_default() {
        m.push_str(&format!("| {} | {} | {} |\n", f["folder"].as_str().unwrap_or(""), f["clips"], fmt_secs(f["seconds"].as_f64().unwrap_or(0.0))));
    }
    m.push_str("\n## Formats\n");
    for f in r["by_format"].as_array().cloned().unwrap_or_default() {
        m.push_str(&format!("- {}: {} clip(s)\n", f["format"].as_str().unwrap_or(""), f["clips"]));
    }
    let d = r["probable_duplicates"].as_array().cloned().unwrap_or_default();
    m.push_str(&format!("\n## Probable duplicates ({} group(s))\nSame size, same duration and same first megabyte. Probable, not proven.\n", d.len()));
    for g in d.iter().take(20) {
        m.push_str(&format!("- {}\n", g.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" = ")).unwrap_or_default()));
    }
    let errs = r["errors"].as_array().cloned().unwrap_or_default();
    if !errs.is_empty() {
        m.push_str("\n## Problems\n");
        for e in errs.iter().take(30) {
            m.push_str(&format!("- {}: {}\n", e["path"].as_str().unwrap_or(""), e["error"].as_str().unwrap_or("")));
        }
    }
    m
}

/// A compact view of the inventory that is safe and cheap to give a model.
pub fn inventory_summary(report: &Value, max_clips: usize) -> String {
    let mut s = format!("Technical inventory only (no clip has been watched, transcribed or described): {} videos, {} in total.\n", report["files_found"], fmt_secs(report["total_seconds"].as_f64().unwrap_or(0.0)));
    for f in report["by_folder"].as_array().cloned().unwrap_or_default().iter().take(25) {
        s.push_str(&format!("folder {}: {} clips, {}\n", f["folder"].as_str().unwrap_or(""), f["clips"], fmt_secs(f["seconds"].as_f64().unwrap_or(0.0))));
    }
    let mut clips = report["clips"].as_array().cloned().unwrap_or_default();
    clips.sort_by(|a, b| b["duration"].as_f64().partial_cmp(&a["duration"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
    s.push_str("longest clips (path, seconds, orientation, recorded):\n");
    for c in clips.iter().take(max_clips) {
        s.push_str(&format!("- {} | {:.0} s | {} | {}\n", c["path"].as_str().unwrap_or(""), c["duration"].as_f64().unwrap_or(0.0), c["orientation"].as_str().unwrap_or(""), c["creation_time"].as_str().unwrap_or("unknown")));
    }
    s
}

pub struct PlanInputs {
    pub title: String,
    pub brief: String,
    pub inventory: String,
    pub brand: String,
    pub pieces: Vec<(i64, String, String)>,
    pub target: i64,
    pub campaign_id: String,
}

/// Reads what a creative or copy run needs, from the campaign named in the request marker.
pub fn plan_inputs(conn: &Connection, request: &str) -> Option<PlanInputs> {
    let id = request.strip_prefix("[campaign:")?.split(']').next()?.to_string();
    let c = campaign_row(conn, &id)?;
    let inv: Value = std::fs::read_to_string(cdir(&id).join("inventory-report.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let brand = c["config"]["brand_json"].as_str().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| t.chars().take(2000).collect::<String>()).unwrap_or_default();
    Some(PlanInputs {
        title: c["title"].as_str().unwrap_or("").into(),
        brief: c["brief"].as_str().unwrap_or("").into(),
        inventory: if inv.is_null() { String::new() } else { inventory_summary(&inv, 25) },
        brand,
        pieces: pieces(conn, &id).iter().map(|p| (p["position"].as_i64().unwrap_or(0), p["title"].as_str().unwrap_or("").to_string(), p["concept"].as_str().unwrap_or("").to_string())).collect(),
        target: c["config"]["target_pieces"].as_i64().unwrap_or(6),
        campaign_id: id,
    })
}

// ---------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------

fn config_default(conn: &Connection, project_id: Option<&str>, roots: Vec<String>) -> Value {
    let roots = if roots.is_empty() { project_id.map(|p| registered_folders(conn, p)).unwrap_or_default() } else { roots };
    json!({"media_roots": roots, "formats": ["4x5"], "target_pieces": 6, "brand_json": project_id.and_then(|p| db::get_setting(conn, &format!("campaign_brand_json:{p}")))})
}

pub fn create(conn: &Connection, project_id: Option<&str>, title: &str, brief: &str, roots: Vec<String>) -> Result<String, String> {
    let client: Option<String> = project_id.and_then(|p| conn.query_row("SELECT client_id FROM projects WHERE id = ?1", params![p], |r| r.get::<_, Option<String>>(0)).ok().flatten());
    let id = uid();
    let t = db::now();
    conn.execute("INSERT INTO campaigns (id, project_id, client_id, title, brief, config, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)", params![id, project_id, client, title, brief, config_default(conn, project_id, roots).to_string(), t]).map_err(|e| e.to_string())?;
    let (_, present) = productora_types();
    for (phase, gate, _) in PHASES {
        let _ = &present;
        let blocked = *phase == "edit" && vt::ffmpeg_bin().is_none();
        let note = if blocked { Some("ffmpeg is not installed, so Studio OS cannot assemble the pieces. You can attach exports made elsewhere to continue.") } else { None };
        conn.execute("INSERT INTO campaign_phases (id, campaign_id, phase, state, gate, note, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7)", params![uid(), id, phase, if blocked { "blocked" } else { "pending" }, gate, note, t]).map_err(|e| e.to_string())?;
    }
    Ok(id)
}

#[tauri::command]
pub fn campaign_create(db: State<Db>, project_id: Option<String>, title: String, brief: String, media_roots: Option<Vec<String>>) -> Result<String, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    create(&conn, project_id.as_deref(), title.trim(), brief.trim(), media_roots.unwrap_or_default())
}

#[tauri::command]
pub fn campaign_list(db: State<Db>, project_id: Option<String>) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let rows: Vec<Value> = conn
        .prepare("SELECT id FROM campaigns WHERE (?1 IS NULL OR project_id = ?1) ORDER BY created_at DESC")
        .and_then(|mut s| s.query_map(params![project_id], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect::<Vec<_>>()))
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter_map(|id| campaign_row(&conn, &id).map(|c| json!({"campaign": c, "phases": phases(&conn, &id).iter().map(|p| json!({"phase": p["phase"], "state": p["state"]})).collect::<Vec<_>>()})))
        .collect();
    Ok(json!(rows))
}

pub fn costs(conn: &Connection, id: &str) -> Value {
    let mut rows = vec![];
    let (mut tin, mut tout, mut wall) = (0i64, 0i64, 0i64);
    for p in phases(conn, id) {
        let mut ids: Vec<String> = p["history"].as_array().cloned().unwrap_or_default().iter().filter_map(|h| h["execution_id"].as_str().map(String::from)).collect();
        if let Some(e) = p["execution_id"].as_str() {
            ids.push(e.to_string());
        }
        for e in ids {
            if let Ok((model, ti, to, usage, w, state)) = conn.query_row("SELECT model_ref, tokens_in, tokens_out, usage_source, wall_ms, state FROM executions WHERE id = ?1", params![e], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<i64>>(4)?, r.get::<_, String>(5)?))) {
                tin += ti.unwrap_or(0);
                tout += to.unwrap_or(0);
                wall += w.unwrap_or(0);
                rows.push(json!({"phase": p["phase"], "execution_id": e, "executor": model.clone().unwrap_or_else(|| "none (deterministic tools)".into()), "tokens_in": ti, "tokens_out": to, "tokens": if model.is_none() { "no AI used" } else if usage == "measured" { "Measured" } else { "Not reported" }, "wall_ms": w, "state": state}));
            }
        }
    }
    json!({"rows": rows, "measured_tokens_in": tin, "measured_tokens_out": tout, "wall_ms": wall, "note": "Cost in money is not reported by the executors; subscriptions are not billed per token. Tokens count only where the CLI reported them."})
}

/// Brings a phase that runs through an ordinary execution in line with that execution.
fn sync_from_execution(conn: &Connection, id: &str, p: &Value) {
    if p["state"] != "running" {
        return;
    }
    let Some(e) = p["execution_id"].as_str() else { return };
    let st: Option<String> = conn.query_row("SELECT state FROM executions WHERE id = ?1", params![e], |r| r.get(0)).ok();
    match (p["phase"].as_str().unwrap_or(""), st.as_deref()) {
        (ph, Some("review_requested")) if ph == "creative" || ph == "copy" => set_phase(conn, id, ph, "review", Some("Waiting for your approval in this campaign and in Work")),
        (ph, Some("approved")) if ph == "creative" || ph == "copy" => set_phase(conn, id, ph, "review", Some("Approved in Work. Confirm it here to continue the campaign.")),
        (ph, Some("rejected")) if ph == "creative" || ph == "copy" => set_phase(conn, id, ph, "rejected", Some("Rejected in Work. Run the phase again for a new attempt.")),
        (ph, Some("failed")) => set_phase(conn, id, ph, "failed", Some("The execution failed. Retry keeps the earlier attempt.")),
        _ => {}
    }
}

#[tauri::command]
pub fn campaign_get(db: State<Db>, id: String) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let c = campaign_row(&conn, &id).ok_or("campaign not found")?;
    for p in phases(&conn, &id) {
        sync_from_execution(&conn, &id, &p);
    }
    let ph = phases(&conn, &id);
    let qa_ok = ph.iter().any(|p| p["phase"] == "qa" && p["state"] == "approved");
    let mut ps = pieces(&conn, &id);
    for p in ps.iter_mut() {
        let mut states = serde_json::Map::new();
        let mut blockers = serde_json::Map::new();
        for pl in PLATFORMS {
            states.insert(pl.to_string(), json!(publication_state(p, pl)));
            blockers.insert(pl.to_string(), json!(publication_blockers(p, pl, qa_ok)));
        }
        p["publication_state"] = Value::Object(states);
        p["publication_blockers"] = Value::Object(blockers);
        p["unresolved"] = json!(unresolved(p["claims"].as_array().map(|a| a.as_slice()).unwrap_or(&[])));
    }
    let inv: Value = std::fs::read_to_string(cdir(&id).join("inventory-report.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let inv_view = if inv.is_null() { Value::Null } else { let mut v = inv.clone(); v["clips"] = json!(inv["clips"].as_array().map(|a| a.iter().take(40).cloned().collect::<Vec<_>>()).unwrap_or_default()); v };
    let (found, present) = productora_types();
    let ph: Vec<Value> = ph.into_iter().map(|mut p| { let d = phase_detail(&conn, &id, &c, &p); p["detail"] = d; p }).collect();
    let folders: Vec<Value> = roots_of(&c["config"]).iter().map(|r| folder_info(r)).collect();
    let feed = activity_feed(&conn, &id);
    Ok(json!({"campaign": c, "phases": ph, "pieces": ps, "folders": folders, "activity": feed, "costs": costs(&conn, &id), "capabilities": capability_matrix(), "inventory": inv_view,
              "productora": {"found": found, "present": present, "required": PRODUCTORA_TYPES}, "guide_for": PLATFORMS}))
}

#[tauri::command]
pub fn campaign_set_config(db: State<Db>, id: String, patch: Value) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let c = campaign_row(&conn, &id).ok_or("campaign not found")?;
    let mut cfg = c["config"].clone();
    for k in ["media_roots", "brand_json", "formats", "target_pieces"] {
        if !patch[k].is_null() {
            cfg[k] = patch[k].clone();
        }
    }
    if let (Some(list), Some(p)) = (patch["media_roots"].as_array(), c["project_id"].as_str()) {
        let mut reg = registered_folders(&conn, p);
        for r in list.iter().filter_map(|x| x.as_str()) {
            if !reg.contains(&r.to_string()) {
                reg.push(r.to_string());
            }
        }
        db::set_setting(&conn, &folders_key(p), &json!(reg).to_string());
    }
    if let (Some(b), Some(p)) = (patch["brand_json"].as_str(), c["project_id"].as_str()) {
        db::set_setting(&conn, &format!("campaign_brand_json:{p}"), b.trim());
    }
    conn.execute("UPDATE campaigns SET config = ?2, updated_at = ?3 WHERE id = ?1", params![id, cfg.to_string(), db::now()]).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn campaign_set_state(app: tauri::AppHandle, db: State<Db>, id: String, state: String) -> Result<(), String> {
    if !["active", "paused", "cancelled"].contains(&state.as_str()) {
        return Err("state must be active, paused or cancelled".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("UPDATE campaigns SET state = ?2, updated_at = ?3 WHERE id = ?1", params![id, state, db::now()]).map_err(|e| e.to_string())?;
    drop(conn);
    notify(&app, &id);
    if state == "active" {
        advance(&app, &id);
    }
    Ok(())
}

fn deps_ok(conn: &Connection, id: &str, phase: &str) -> Result<(), String> {
    for d in deps(phase) {
        let s = phase_state(conn, id, d);
        if s != "approved" {
            return Err(format!("the {d} phase must be approved first (now: {s})"));
        }
    }
    Ok(())
}

#[tauri::command]
pub fn campaign_run_phase(app: tauri::AppHandle, id: String, phase: String, model_override: Option<String>) -> Result<Value, String> {
    let r = run_phase_inner(&app, id.clone(), phase, model_override);
    if r.is_ok() {
        advance(&app, &id);
    }
    r
}

pub fn run_phase_inner(app: &tauri::AppHandle, id: String, phase: String, model_override: Option<String>) -> Result<Value, String> {
    let app = app.clone();
    let db = app.state::<Db>();
    let (c, cur) = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        let c = campaign_row(&conn, &id).ok_or("campaign not found")?;
        if c["state"] != "active" {
            return Err(format!("the campaign is {}; resume it first", c["state"].as_str().unwrap_or("")));
        }
        if !PHASES.iter().any(|p| p.0 == phase) {
            return Err("unknown phase".into());
        }
        deps_ok(&conn, &id, &phase)?;
        let cur = phase_state(&conn, &id, &phase);
        if cur == "running" {
            return Err("this phase is already running".into());
        }
        if cur == "approved" && phase != "inventory" {
            return Err("this phase is approved. Request a revision of a piece, or reject the phase result to redo it".into());
        }
        (c, cur)
    };
    let _ = cur;
    match phase.as_str() {
        "inventory" => run_inventory(app, id, c),
        "qa" => run_qa(app, id, c),
        "creative" | "copy" => {
            let pb = if phase == "creative" { "video.creative_plan" } else { "video.copy" };
            let project = c["project_id"].as_str().map(String::from);
            let request = format!("[campaign:{id}] {}", c["brief"].as_str().unwrap_or(""));
            {
                let conn = db.0.lock().map_err(|e| e.to_string())?;
                if phase == "copy" && pieces(&conn, &id).is_empty() {
                    return Err("there are no pieces yet: approve the creative plan first".into());
                }
            }
            let r = exec::exec_start(app.clone(), app.state::<Db>(), pb.into(), project, request, model_override)?;
            if r.get("needs_model_approval").is_some() {
                return Ok(r);
            }
            let eid = r["id"].as_str().unwrap_or("").to_string();
            let conn = db.0.lock().map_err(|e| e.to_string())?;
            begin_attempt(&conn, &id, &phase);
            let _ = conn.execute("UPDATE campaign_phases SET execution_id = ?3 WHERE campaign_id = ?1 AND phase = ?2", params![id, phase, eid]);
            drop(conn);
            notify(&app, &id);
            Ok(json!({"started": true, "execution_id": eid}))
        }
        "edit" => run_edit(app, id, c),
        _ => Err("publication is guided: use the per-publication actions on each piece".into()),
    }
}

// ---------------------------------------------------------------------------------------
// Media folders: remembered per project, chosen with the native dialog, never typed by hand
// ---------------------------------------------------------------------------------------

fn folders_key(project_id: &str) -> String {
    format!("media_folders:{project_id}")
}

fn registered_folders(conn: &Connection, project_id: &str) -> Vec<String> {
    db::get_setting(conn, &folders_key(project_id)).and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok()).unwrap_or_default()
}

pub fn roots_of(config: &Value) -> Vec<String> {
    let mut v: Vec<String> = config["media_roots"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    if v.is_empty() {
        if let Some(r) = config["media_root"].as_str().filter(|r| !r.trim().is_empty()) {
            v.push(r.to_string());
        }
    }
    v
}

/// What the user needs to see before choosing a folder: is it reachable, how many videos, how much space.
/// Counts file names and sizes only; no video is opened.
pub fn folder_info(path: &str) -> Value {
    let p = Path::new(path);
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string());
    if !p.is_dir() {
        let volume = path.strip_prefix("/Volumes/").map(|r| r.split('/').next().unwrap_or("").to_string()).filter(|v| !v.is_empty());
        let msg = match volume {
            Some(v) if !Path::new("/Volumes").join(&v).exists() => format!("The volume \"{v}\" is not mounted. Connect it and try again."),
            _ => "This folder is not available. It may have been moved or renamed.".to_string(),
        };
        return json!({"path": path, "name": name, "available": false, "videos": null, "bytes": null, "problem": msg});
    }
    let mut files = vec![];
    vt::walk_public(p, &mut files, 20000);
    let bytes: u64 = files.iter().filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum();
    json!({"path": path, "name": name, "available": true, "videos": files.len(), "bytes": bytes, "capped": files.len() >= 20000, "problem": null})
}

#[tauri::command]
pub fn media_folders(db: State<Db>, project_id: String) -> Result<Value, String> {
    let list = { let conn = db.0.lock().map_err(|e| e.to_string())?; registered_folders(&conn, &project_id) };
    Ok(json!(list.iter().map(|f| folder_info(f)).collect::<Vec<_>>()))
}

#[tauri::command]
pub fn media_folder_add(db: State<Db>, project_id: String, path: String) -> Result<Value, String> {
    let path = path.trim().trim_end_matches('/').to_string();
    let info = folder_info(&path);
    if info["available"] != true {
        return Err(info["problem"].as_str().unwrap_or("folder not available").to_string());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut list = registered_folders(&conn, &project_id);
    if !list.contains(&path) {
        list.push(path.clone());
    }
    db::set_setting(&conn, &folders_key(&project_id), &json!(list).to_string());
    Ok(info)
}

#[tauri::command]
pub fn media_folder_remove(db: State<Db>, project_id: String, path: String) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let list: Vec<String> = registered_folders(&conn, &project_id).into_iter().filter(|f| *f != path).collect();
    db::set_setting(&conn, &folders_key(&project_id), &json!(list).to_string());
    Ok(())
}

/// Folders of several roots become one report. Paths are prefixed with the folder name only when there is more than one.
pub fn merge_inventories(parts: Vec<(String, Value)>) -> Value {
    if parts.len() == 1 {
        return parts.into_iter().next().unwrap().1;
    }
    let mut out = json!({"files_found": 0, "probed_now": 0, "reused_from_cache": 0, "unreadable": 0, "errors": [], "total_seconds": 0.0, "with_no_audio": 0, "interrupted": false,
        "by_folder": [], "by_format": [], "probable_duplicates": [], "thumbnails": 0, "thumbnails_made_now": 0, "clips": [], "roots": [],
        "not_done": ["transcription", "semantic analysis (people, products, moments)", "contact sheets", "repeated-fragment detection"]});
    let mut formats: std::collections::BTreeMap<String, i64> = Default::default();
    for (label, r) in parts {
        for k in ["files_found", "probed_now", "reused_from_cache", "unreadable", "with_no_audio", "thumbnails", "thumbnails_made_now"] {
            out[k] = json!(out[k].as_i64().unwrap_or(0) + r[k].as_i64().unwrap_or(0));
        }
        out["total_seconds"] = json!(out["total_seconds"].as_f64().unwrap_or(0.0) + r["total_seconds"].as_f64().unwrap_or(0.0));
        if r["interrupted"] == true {
            out["interrupted"] = json!(true);
        }
        let pre = |x: &str| format!("{label}/{x}");
        for f in r["by_folder"].as_array().cloned().unwrap_or_default() {
            out["by_folder"].as_array_mut().unwrap().push(json!({"folder": pre(f["folder"].as_str().unwrap_or("")), "clips": f["clips"], "seconds": f["seconds"]}));
        }
        for f in r["by_format"].as_array().cloned().unwrap_or_default() {
            *formats.entry(f["format"].as_str().unwrap_or("").to_string()).or_default() += f["clips"].as_i64().unwrap_or(0);
        }
        for g in r["probable_duplicates"].as_array().cloned().unwrap_or_default() {
            out["probable_duplicates"].as_array_mut().unwrap().push(json!(g.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(pre).collect::<Vec<_>>()).unwrap_or_default()));
        }
        for e in r["errors"].as_array().cloned().unwrap_or_default() {
            out["errors"].as_array_mut().unwrap().push(json!({"path": pre(e["path"].as_str().unwrap_or("")), "error": e["error"]}));
        }
        for mut c in r["clips"].as_array().cloned().unwrap_or_default() {
            c["path"] = json!(pre(c["path"].as_str().unwrap_or("")));
            out["clips"].as_array_mut().unwrap().push(c);
        }
        out["roots"].as_array_mut().unwrap().push(json!(label));
    }
    out["by_format"] = json!(formats.iter().map(|(k, v)| json!({"format": k, "clips": v})).collect::<Vec<_>>());
    out
}

fn run_inventory(app: tauri::AppHandle, id: String, c: Value) -> Result<Value, String> {
    let roots = roots_of(&c["config"]);
    if roots.is_empty() {
        return Err("select the media folder first".into());
    }
    let problems: Vec<String> = roots.iter().map(|r| folder_info(r)).filter(|i| i["available"] != true).map(|i| format!("{}: {}", i["name"].as_str().unwrap_or(""), i["problem"].as_str().unwrap_or(""))).collect();
    if !problems.is_empty() {
        return Err(problems.join(" "));
    }
    let attempt = {
        let db = app.state::<Db>();
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        begin_attempt(&conn, &id, "inventory")
    };
    notify(&app, &id);
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        activity(&app, "agent-dante", "inspecting", "Dante inventories the media library (ffprobe)");
        let dir = cdir(&id);
        let thumbs = dir.join("thumbs");
        let app2 = app.clone();
        let id2 = id.clone();
        let stop = move || app2.state::<Db>().0.lock().map(|c| campaign_row(&c, &id2).map(|x| x["state"] != "active").unwrap_or(true)).unwrap_or(false);
        let mut parts: Vec<(String, Value)> = vec![];
        let mut failure: Option<String> = None;
        for r in &roots {
            let label = Path::new(r).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "media".into());
            let cache = dir.join(format!("inventory-cache-{}.json", crate::memory::slug(r)));
            match vt::inventory(&vt::InvOptions { root: Path::new(r), cache: &cache, thumbs: &thumbs, thumb_limit: 80, max_files: 5000, stop: &stop }) {
                Ok(v) => parts.push((label, v)),
                Err(e) => { failure = Some(e); break; }
            }
        }
        let res = match failure { Some(e) => Err(e), None => Ok(merge_inventories(parts)) };
        let wall = started.elapsed().as_millis() as i64;
        let project = c["project_id"].as_str();
        let root = roots.join(", ");
        match res {
            Ok(r) => {
                let md = inventory_markdown(&r);
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(dir.join("inventory-report.json"), r.to_string());
                let _ = std::fs::write(dir.join("inventory.md"), &md);
                let steps = vec![st("scan", "done", &format!("{} videos found in {} folder(s) (read-only)", r["files_found"], roots.len())), st("probe", "done", &format!("{} probed now, {} reused from the previous inventory", r["probed_now"], r["reused_from_cache"])), st("scope", "done", "technical inventory only: no transcription, no semantic analysis")];
                let ev = vec![json!({"label": "inventory.json", "kind": "file", "path": dir.join("inventory-report.json").to_string_lossy()}), json!({"label": "inventory.md", "kind": "file", "path": dir.join("inventory.md").to_string_lossy()})];
                let eid = record_tool_exec(&app, project, "video", "video.inventory", "Technical media inventory", &format!("[campaign:{id}] {root}"), steps, &md, ev, json!({"ok": true, "checks": [{"name": "ffprobe on every new or changed file", "ok": true}, {"name": "media folders not modified", "ok": true}]}), wall, false, None);
                let interrupted = r["interrupted"] == true;
                if let Ok(conn) = app.state::<Db>().0.lock() {
                    let _ = conn.execute("UPDATE campaign_phases SET execution_id = ?2 WHERE campaign_id = ?1 AND phase = 'inventory'", params![id, eid]);
                    add_artifact(&conn, &id, "inventory", "inventory.md", &dir.join("inventory.md").to_string_lossy(), "report", attempt);
                    add_artifact(&conn, &id, "inventory", "inventory.json", &dir.join("inventory-report.json").to_string_lossy(), "data", attempt);
                    if interrupted {
                        set_phase(&conn, &id, "inventory", "pending", Some("Paused part of the way. Run again to continue; finished files are not repeated."));
                    } else {
                        set_phase(&conn, &id, "inventory", "approved", Some("Technical inventory complete. Transcription and semantic analysis were not run."));
                    }
                }
            }
            Err(e) => {
                let eid = record_tool_exec(&app, project, "video", "video.inventory", "Technical media inventory", &format!("[campaign:{id}] {root}"), vec![st("scan", "failed", &e)], "", vec![], json!({"ok": false}), wall, false, Some(&e));
                if let Ok(conn) = app.state::<Db>().0.lock() {
                    let _ = conn.execute("UPDATE campaign_phases SET execution_id = ?2 WHERE campaign_id = ?1 AND phase = 'inventory'", params![id, eid]);
                    set_phase(&conn, &id, "inventory", "failed", Some(&e));
                }
            }
        }
        activity(&app, "agent-dante", "ready", "Dante finished the inventory");
        notify(&app, &id);
        let _ = app.emit("exec://update", json!({}));
    });
    Ok(json!({"started": true}))
}

fn run_qa(app: tauri::AppHandle, id: String, c: Value) -> Result<Value, String> {
    let pcs: Vec<Value> = {
        let db = app.state::<Db>();
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        pieces(&conn, &id).into_iter().filter(|p| p["export_path"].as_str().map(|s| !s.is_empty()).unwrap_or(false)).collect()
    };
    if pcs.is_empty() {
        return Err("no exported videos are attached: attach the exports folder first".into());
    }
    let attempt = {
        let db = app.state::<Db>();
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        begin_attempt(&conn, &id, "qa")
    };
    notify(&app, &id);
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        activity(&app, "agent-dante", "reviewing", "Dante runs the technical checks on the exports");
        let fmts = vt::formats(&c["config"]["formats"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default());
        let mut md = String::from("# Technical QA of the exports\nMachine checks only. Frame sheets are for your visual review: text cut-off, overlaps, legibility, subtitle fit, sync and framing are NOT judged by a machine.\n\n");
        let (mut steps, mut evidence, mut any_fail, mut errors) = (vec![], vec![], false, vec![]);
        for p in &pcs {
            let path = p["export_path"].as_str().unwrap_or("");
            let tag = format!("piece{:02}_v{}", p["position"].as_i64().unwrap_or(0), p["spec_version"].as_i64().unwrap_or(1));
            match vt::qa_export(Path::new(path), &fmts, &cdir(&id).join("qa"), &tag) {
                Ok(r) => {
                    let failed = r["failed"].as_i64().unwrap_or(0);
                    any_fail |= failed > 0;
                    md.push_str(&format!("## Piece {}: {}\n{}\n\n| Check | Result | Detail |\n|---|---|---|\n", p["position"], p["title"].as_str().unwrap_or(""), r["machine_verdict"].as_str().unwrap_or("")));
                    for ch in r["checks"].as_array().cloned().unwrap_or_default() {
                        let res = match ch["ok"] { Value::Bool(true) => "pass", Value::Bool(false) => "FAIL", _ => "needs a person" };
                        md.push_str(&format!("| {} | {} | {} |\n", ch["name"].as_str().unwrap_or(""), res, ch["detail"].as_str().unwrap_or("")));
                    }
                    md.push('\n');
                    if let Some(f) = r["frame_sheet"].as_str() {
                        evidence.push(json!({"label": format!("Frame sheet, piece {}", p["position"]), "kind": "file", "path": f}));
                    }
                    steps.push(st("qa", if failed == 0 { "done" } else { "warning" }, &format!("piece {}: {} failed, {} warnings", p["position"], failed, r["warnings"])));
                    if let Ok(conn) = app.state::<Db>().0.lock() {
                        let mut np = p.clone();
                        np["qa"] = r;
                        save_piece(&conn, &np);
                    }
                }
                Err(e) => {
                    any_fail = true;
                    errors.push(format!("piece {}: {e}", p["position"]));
                    steps.push(st("qa", "failed", &format!("piece {}: {e}", p["position"])));
                    md.push_str(&format!("## Piece {}: could not be checked\n{e}\n\n", p["position"]));
                }
            }
        }
        let wall = started.elapsed().as_millis() as i64;
        let eid = record_tool_exec(&app, c["project_id"].as_str(), "video", "video.qa", "Technical QA of the exports", &format!("[campaign:{id}]"), steps, &md, evidence, json!({"ok": !any_fail, "checks": [{"name": "every export measured with ffprobe and ffmpeg", "ok": errors.is_empty()}]}), wall, true, None);
        if let Ok(conn) = app.state::<Db>().0.lock() {
            let _ = conn.execute("UPDATE campaign_phases SET execution_id = ?2 WHERE campaign_id = ?1 AND phase = 'qa'", params![id, eid]);
            let report = cdir(&id).join(format!("qa-report-attempt{attempt}.md"));
            let _ = std::fs::write(&report, &md);
            add_artifact(&conn, &id, "qa", &format!("QA report (attempt {attempt})"), &report.to_string_lossy(), "report", attempt);
            set_phase(&conn, &id, "qa", "review", Some(if any_fail { "Machine checks failed on some exports: request corrections. You cannot approve until they pass." } else { "Machine checks passed. Look at the frame sheets and play the videos, then approve or request corrections." }));
        }
        activity(&app, "agent-dante", "asking", "Dante asks you to review the exports");
        notify(&app, &id);
        let _ = app.emit("exec://update", json!({}));
    });
    Ok(json!({"started": true}))
}

#[tauri::command]
pub fn campaign_attach_exports(app: tauri::AppHandle, db: State<Db>, id: String, folder: String) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    campaign_row(&conn, &id).ok_or("campaign not found")?;
    let dir = PathBuf::from(folder.trim());
    if !dir.is_dir() {
        return Err("folder not found".into());
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("mp4")).unwrap_or(false)).collect();
    files.sort();
    if files.is_empty() {
        return Err("no .mp4 files in that folder".into());
    }
    let mut existing = pieces(&conn, &id);
    let mut n = 0;
    for (i, f) in files.iter().enumerate() {
        let path = f.to_string_lossy().to_string();
        let title = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if let Some(p) = existing.iter_mut().find(|p| p["position"] == json!(i as i64 + 1)) {
            if p["export_path"].as_str().map(|o| !o.is_empty() && o != path).unwrap_or(false) {
                let mut hist = p["spec_history"].as_array().cloned().unwrap_or_default();
                hist.push(json!({"version": p["spec_version"], "export_path": p["export_path"], "qa": p["qa"], "kind": "export", "at": db::now()}));
                p["spec_history"] = json!(hist);
            }
            p["export_path"] = json!(path);
            p["qa"] = json!({});
            save_piece(&conn, p);
        } else {
            let pid = add_piece(&conn, &id, i as i64 + 1, &title, "");
            let _ = conn.execute("UPDATE campaign_pieces SET export_path = ?2 WHERE id = ?1", params![pid, path]);
        }
        n += 1;
    }
    // Exports made outside Studio OS: the creative and editing phases are recorded as done outside, never as Studio OS work.
    for ph in ["creative", "edit"] {
        if matches!(phase_state(&conn, &id, ph).as_str(), "pending" | "blocked") {
            set_phase(&conn, &id, ph, "approved", Some("Exports were attached from a folder: this phase was done outside Studio OS."));
        }
    }
    if phase_state(&conn, &id, "inventory") == "pending" {
        set_phase(&conn, &id, "inventory", "approved", Some("Not run: exports attached directly."));
    }
    drop(conn);
    notify(&app, &id);
    advance(&app, &id);
    Ok(json!({"attached": n}))
}

#[tauri::command]
pub fn campaign_review_phase(app: tauri::AppHandle, db: State<Db>, id: String, phase: String, decision: String, note: Option<String>) -> Result<Value, String> {
    if decision != "approved" && decision != "rejected" {
        return Err("decision must be approved or rejected".into());
    }
    let (state, exec_id, gate) = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        sync_from_execution(&conn, &id, &json!({"phase": phase, "state": phase_state(&conn, &id, &phase), "execution_id": conn.query_row("SELECT execution_id FROM campaign_phases WHERE campaign_id=?1 AND phase=?2", params![id, phase], |r| r.get::<_, Option<String>>(0)).ok().flatten()}));
        let row: (String, Option<String>, String) = conn.query_row("SELECT state, execution_id, gate FROM campaign_phases WHERE campaign_id = ?1 AND phase = ?2", params![id, phase], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|_| "phase not found".to_string())?;
        row
    };
    if gate == "none" || gate == "publication" {
        return Err("this phase has no approval gate here".into());
    }
    if state != "review" {
        return Err(format!("nothing to review: the phase is {state}"));
    }
    if decision == "approved" && phase == "qa" {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        let bad: Vec<i64> = pieces(&conn, &id).iter().filter(|p| p["export_path"].as_str().map(|s| !s.is_empty()).unwrap_or(false) && p["qa"]["failed"].as_i64().unwrap_or(1) != 0).map(|p| p["position"].as_i64().unwrap_or(0)).collect();
        if !bad.is_empty() {
            return Err(format!("machine checks did not pass on piece(s) {}: request corrections instead", bad.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")));
        }
    }
    if let Some(e) = &exec_id {
        let _ = exec::exec_review(app.clone(), app.state::<Db>(), e.clone(), decision.clone(), note.clone());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    set_phase(&conn, &id, &phase, &decision, note.as_deref());
    let mut created = 0;
    if decision == "approved" && phase == "creative" {
        if let Some(e) = &exec_id {
            let md: String = conn.query_row("SELECT deliverable FROM executions WHERE id = ?1", params![e], |r| r.get(0)).unwrap_or_default();
            if pieces(&conn, &id).is_empty() {
                let parsed = parse_pieces(&md);
                let target = campaign_row(&conn, &id).map(|c| c["config"]["target_pieces"].as_i64().unwrap_or(6)).unwrap_or(6);
                if parsed.is_empty() {
                    for n in 1..=target {
                        add_piece(&conn, &id, n, &format!("Piece {n} (define the concept)"), "");
                        created += 1;
                    }
                } else {
                    for (i, (t, cpt)) in parsed.iter().enumerate() {
                        add_piece(&conn, &id, i as i64 + 1, t, cpt);
                        created += 1;
                    }
                }
            }
        }
    }
    if decision == "approved" && phase == "copy" {
        if let Some(e) = &exec_id {
            let md: String = conn.query_row("SELECT deliverable FROM executions WHERE id = ?1", params![e], |r| r.get(0)).unwrap_or_default();
            let mut ps = pieces(&conn, &id);
            for (n, cp) in parse_copy(&md) {
                if let Some(p) = ps.iter_mut().find(|p| p["position"] == json!(n as i64)) {
                    p["copy"] = cp;
                    refresh_claims(p);
                    save_piece(&conn, p);
                }
            }
        }
    }
    drop(conn);
    notify(&app, &id);
    if decision == "approved" {
        advance(&app, &id);
    }
    Ok(json!({"phase": phase, "decision": decision, "pieces_created": created}))
}

#[tauri::command]
pub fn campaign_piece_update(app: tauri::AppHandle, db: State<Db>, piece_id: String, patch: Value) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let (cid, mut p) = piece_by_id(&conn, &piece_id).ok_or("piece not found")?;
    if let Some(t) = patch["title"].as_str() {
        p["title"] = json!(t);
    }
    if let Some(t) = patch["concept"].as_str() {
        p["concept"] = json!(t);
    }
    if let Some(c) = patch["copy"].as_object() {
        for (k, v) in c {
            p["copy"][k] = v.clone();
        }
    }
    if let Some(t) = patch["transcript"].as_str() {
        p["spec"]["transcript"] = json!(t);
    }
    if let Some(m) = patch["music"].as_str() {
        p["spec"]["music"] = json!(m);
    }
    refresh_claims(&mut p);
    save_piece(&conn, &p);
    drop(conn);
    notify(&app, &cid);
    Ok(())
}

/// Replaces a piece's editing spec. The previous one is kept; the export and QA become outdated.
#[tauri::command]
pub fn campaign_piece_spec(app: tauri::AppHandle, db: State<Db>, piece_id: String, spec: Value, reason: Option<String>) -> Result<i64, String> {
    if !spec.is_object() {
        return Err("a spec must be a JSON object".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let (cid, mut p) = piece_by_id(&conn, &piece_id).ok_or("piece not found")?;
    let mut hist = p["spec_history"].as_array().cloned().unwrap_or_default();
    hist.push(json!({"version": p["spec_version"], "spec": p["spec"], "reason": reason, "at": db::now()}));
    p["spec_history"] = json!(hist);
    let v = p["spec_version"].as_i64().unwrap_or(1) + 1;
    p["spec_version"] = json!(v);
    p["spec"] = spec;
    p["qa"] = json!({});
    refresh_claims(&mut p);
    save_piece(&conn, &p);
    drop(conn);
    notify(&app, &cid);
    Ok(v)
}

#[tauri::command]
pub fn campaign_claim_set(app: tauri::AppHandle, db: State<Db>, piece_id: String, claim_id: String, status: String, note: Option<String>) -> Result<(), String> {
    if !CLAIM_STATUSES.contains(&status.as_str()) {
        return Err("status must be confirmed, pending, unverified or not_applicable".into());
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let (cid, mut p) = piece_by_id(&conn, &piece_id).ok_or("piece not found")?;
    let claims = p["claims"].as_array_mut().ok_or("no claims")?;
    let c = claims.iter_mut().find(|c| c["id"] == claim_id.as_str()).ok_or("claim not found")?;
    c["status"] = json!(status);
    if let Some(n) = note {
        c["note"] = json!(n);
    }
    save_piece(&conn, &p);
    drop(conn);
    notify(&app, &cid);
    Ok(())
}

#[tauri::command]
pub fn campaign_publication(app: tauri::AppHandle, db: State<Db>, piece_id: String, platform: String, action: String, data: Option<Value>) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let (cid, mut p) = piece_by_id(&conn, &piece_id).ok_or("piece not found")?;
    let qa_ok = phase_state(&conn, &cid, "qa") == "approved";
    publication_action(&mut p, &platform, &action, &data.unwrap_or(Value::Null), qa_ok)?;
    save_piece(&conn, &p);
    crate::project_intel::log_activity(&conn, None, "campaign_piece", &piece_id, &format!("{platform}:{action}"), "human", json!({"campaign": cid}));
    // The publish phase is done only when every publication of every piece is verified.
    let all: Vec<Value> = pieces(&conn, &cid);
    let done = !all.is_empty() && all.iter().all(|p| PLATFORMS.iter().all(|pl| publication_state(p, pl) == "verified"));
    if done {
        set_phase(&conn, &cid, "publish", "approved", Some("Every publication was verified in Scheduled content by you."));
    } else if matches!(phase_state(&conn, &cid, "publish").as_str(), "pending") {
        set_phase(&conn, &cid, "publish", "review", Some("Publications are handled one by one."));
    }
    drop(conn);
    notify(&app, &cid);
    Ok(json!({"state": publication_state(&p, &platform)}))
}

#[tauri::command]
pub fn campaign_guide(db: State<Db>, piece_id: String, platform: String) -> Result<Vec<String>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let (_, p) = piece_by_id(&conn, &piece_id).ok_or("piece not found")?;
    Ok(guide_steps(&platform, &p))
}

/// "El segundo vídeo empieza demasiado lento...": finds the piece and records a localized revision request.
pub fn revise(conn: &Connection, id: &str, text: &str) -> Result<Value, String> {
    let mut ps = pieces(conn, id);
    let n = piece_from_text(text, ps.len()).ok_or("I could not tell which video you mean. Say, for example, \"video 2\" or \"the second one\".")?;
    let p = ps.iter_mut().find(|p| p["position"] == json!(n as i64)).ok_or("piece not found")?;
    let mut hist = p["spec_history"].as_array().cloned().unwrap_or_default();
    hist.push(json!({"version": p["spec_version"], "spec": p["spec"], "reason": "revision requested", "at": db::now()}));
    let mut spec = p["spec"].clone();
    if !spec.is_object() {
        spec = json!({});
    }
    let mut notes = spec["revision_requests"].as_array().cloned().unwrap_or_default();
    notes.push(json!({"text": text, "at": db::now(), "from_version": p["spec_version"]}));
    spec["revision_requests"] = json!(notes);
    p["spec"] = spec;
    p["spec_history"] = json!(hist);
    p["spec_version"] = json!(p["spec_version"].as_i64().unwrap_or(1) + 1);
    p["qa"] = json!({});
    for pl in PLATFORMS {
        if p["publications"][*pl]["state"] != "verified" {
            p["publications"][*pl]["state"] = json!("not_ready");
        }
    }
    save_piece(conn, p);
    for ph in ["edit", "qa", "publish"] {
        let s = phase_state(conn, id, ph);
        if matches!(s.as_str(), "approved" | "review") {
            let _ = begin_attempt(conn, id, ph);
            set_phase(conn, id, ph, if ph == "edit" && !PRODUCTORA_TYPES.is_empty() && !productora_types().1.iter().any(|t| t == "video.montaje") { "blocked" } else { "pending" }, Some(&format!("Revision requested on piece {n}: only that piece is redone; other pieces and earlier approvals are kept.")));
        }
    }
    Ok(json!({"piece": n, "new_spec_version": p["spec_version"]}))
}

#[tauri::command]
pub fn campaign_revise(app: tauri::AppHandle, db: State<Db>, id: String, text: String) -> Result<Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let r = revise(&conn, &id, &text)?;
    drop(conn);
    notify(&app, &id);
    Ok(r)
}

#[tauri::command]
pub fn campaign_image(path: String) -> Result<String, String> {
    let p = PathBuf::from(&path).canonicalize().map_err(|e| e.to_string())?;
    let base = data_dir().canonicalize().map_err(|e| e.to_string())?;
    if !p.starts_with(&base) || p.extension().and_then(|e| e.to_str()) != Some("jpg") {
        return Err("not a Studio OS campaign image".into());
    }
    Ok(exec::b64(&std::fs::read(&p).map_err(|e| e.to_string())?))
}

// ---------------------------------------------------------------------------------------
// Reception: natural language starts a campaign
// ---------------------------------------------------------------------------------------

pub fn is_campaign_request(text: &str) -> bool {
    let t = text.to_lowercase();
    let what = ["reels", "reel ", "resumen audiovisual", "campaña de vídeo", "campaña de video", "campaña audiovisual", "video campaign", "social video", "audiovisual summary"];
    let verb = ["prepara", "crea", "haz ", "quiero", "monta", "prepare", "create", "make", "build", "i want"];
    what.iter().any(|w| t.contains(w)) && verb.iter().any(|v| t.contains(v))
}

const PHASE_AGENT: &[(&str, &str, &str)] = &[
    ("inventory", "agent-dante", "Dante"),
    ("creative", "agent-dante", "Dante"),
    ("edit", "bda082d4-3aa3-4e65-967a-f82d13cebdd5", "Reel"),
    ("qa", "agent-dante", "Dante"),
    ("copy", "agent-coco", "Coco"),
    ("publish", "agent-coco", "Coco"),
];

fn latest_campaign(conn: &Connection, project_id: Option<&str>) -> Option<Value> {
    let ids: Vec<String> = conn
        .prepare("SELECT id FROM campaigns WHERE state IN ('active','paused') AND (?1 IS NULL OR project_id = ?1) ORDER BY created_at DESC")
        .and_then(|mut s| s.query_map(params![project_id], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect()))
        .unwrap_or_default();
    if project_id.is_none() && ids.len() != 1 {
        return None;
    }
    ids.first().and_then(|id| campaign_row(conn, id))
}

/// "What is pending": read from the state, never from a model.
pub fn pending_summary(conn: &Connection, id: &str) -> String {
    let ph = phases(conn, id);
    let ps = pieces(conn, id);
    let mut lines: Vec<String> = vec![];
    for p in &ph {
        let label = PHASES.iter().find(|x| p["phase"] == x.0).map(|x| x.2).unwrap_or("");
        let st = p["state"].as_str().unwrap_or("");
        if st != "approved" {
            lines.push(format!("- {label}: {}{}", STATE_WORDS.iter().find(|x| x.0 == st).map(|x| x.1).unwrap_or(st), p["note"].as_str().filter(|n| !n.is_empty()).map(|n| format!(" ({n})")).unwrap_or_default()));
        }
    }
    let qa_ok = phase_state(conn, id, "qa") == "approved";
    for p in &ps {
        let n = p["position"].as_i64().unwrap_or(0);
        let un = unresolved(p["claims"].as_array().map(|a| a.as_slice()).unwrap_or(&[]));
        let mut parts = vec![];
        if p["copy"]["instagram"].as_str().unwrap_or("").is_empty() && p["copy"]["facebook"].as_str().unwrap_or("").is_empty() {
            parts.push("no caption".to_string());
        }
        if !un.is_empty() {
            parts.push(format!("{} fact(s) to confirm", un.len()));
        }
        let unpub: Vec<&str> = PLATFORMS.iter().filter(|pl| !matches!(publication_state(p, pl).as_str(), "verified")).cloned().collect();
        if !unpub.is_empty() {
            parts.push(format!("not yet verified on {}", unpub.join(" and ")));
        }
        if !qa_ok {
            parts.push("waiting for quality control".into());
        }
        if !parts.is_empty() {
            lines.push(format!("- Piece {n}: {}", parts.join(", ")));
        }
    }
    if lines.is_empty() { "Nothing is pending: every phase is approved and every publication is verified.".into() } else { lines.join("\n") }
}

const STATE_WORDS: &[(&str, &str)] = &[("pending", "not started"), ("running", "running"), ("review", "waiting for you"), ("approved", "approved"), ("rejected", "rejected"), ("failed", "failed"), ("blocked", "blocked")];

/// Creates one campaign from an instruction. Roots default to the project's remembered folders.
/// Returns the campaign id and whether the inventory can start now.
pub fn start_campaign(conn: &Connection, project_id: &str, brief: &str, roots: Vec<String>) -> Result<(String, String), String> {
    let pname: String = conn.query_row("SELECT name FROM projects WHERE id = ?1", params![project_id], |r| r.get(0)).unwrap_or_default();
    let title = format!("{} · {}", pname, brief.chars().take(60).collect::<String>());
    let id = create(conn, Some(project_id), &title, brief, roots)?;
    Ok((id, pname))
}

/// A short description of what Studio OS already knows, so nothing is asked twice.
fn context_line(conn: &Connection, project_id: &str, id: &str) -> String {
    let docs: i64 = conn.query_row("SELECT COUNT(*) FROM context_items WHERE project_id = ?1 AND review_status = 'approved' AND kind = 'doc'", params![project_id], |r| r.get(0)).unwrap_or(0);
    let earlier: Vec<String> = conn.prepare("SELECT title FROM campaigns WHERE project_id = ?1 AND id != ?2 ORDER BY created_at DESC LIMIT 3").and_then(|mut s| s.query_map(params![project_id, id], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect())).unwrap_or_default();
    let brand = campaign_row(conn, id).and_then(|c| c["config"]["brand_json"].as_str().map(|s| !s.is_empty())).unwrap_or(false);
    format!("Approved client documents available: {docs}. Brand values file: {}. Earlier campaigns for this client: {}.", if brand { "set" } else { "not set (using what the approved documents say)" }, if earlier.is_empty() { "none".to_string() } else { earlier.join("; ") })
}

pub struct ChatReply {
    pub text: String,
    pub start_inventory: Option<String>,
    pub campaign: Option<String>,
}

/// Reception understands a campaign: it creates one, resumes the one that exists, pauses, answers what is pending,
/// and records a revision of one piece. Returns None when the message is not about a campaign.
pub fn handle_chat(conn: &Connection, project_id: Option<&str>, text: &str) -> Option<ChatReply> {
    let t = text.to_lowercase();
    let about_campaign = t.contains("campaña") || t.contains("campaign");
    let existing = latest_campaign(conn, project_id);
    let reply = |text: String, campaign: Option<String>| Some(ChatReply { text, start_inventory: None, campaign });
    if let Some(c) = &existing {
        let id = c["id"].as_str().unwrap_or("").to_string();
        let title = c["title"].as_str().unwrap_or("").to_string();
        let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
        if about_campaign && has(&["pausa", "pause", "detén", "deten ", "para la"]) && c["state"] == "active" {
            let _ = conn.execute("UPDATE campaigns SET state='paused', updated_at=?2 WHERE id=?1", params![id, db::now()]);
            return reply(format!("Campaign paused: {title}. Nothing is lost; say \"reanuda la campaña\" to continue."), Some(id));
        }
        if about_campaign && has(&["reanuda", "resume", "continúa la", "continua la", "sigue con la"]) && c["state"] == "paused" {
            let _ = conn.execute("UPDATE campaigns SET state='active', updated_at=?2 WHERE id=?1", params![id, db::now()]);
            return reply(format!("Campaign resumed: {title}.\n\n{}", pending_summary(conn, &id)), Some(id));
        }
        if (about_campaign && has(&["pendiente", "falta", "pending", "left"])) || has(&["queda pendiente", "qué falta", "que falta", "pendiente para publicar", "what is pending", "what's pending", "what is left", "what remains"]) {
            return reply(format!("{title}\n\n{}", pending_summary(conn, &id)), Some(id));
        }
        if has(&["revisa los captions", "revisa los textos", "review the captions", "review captions", "revisar los captions"]) {
            let ps = pieces(conn, &id);
            let mut lines = vec![];
            for p in &ps {
                let un = unresolved(p["claims"].as_array().map(|a| a.as_slice()).unwrap_or(&[]));
                let have = ["instagram", "facebook"].iter().filter(|k| !p["copy"][**k].as_str().unwrap_or("").is_empty()).count();
                lines.push(format!("Piece {}: {} caption(s), {} fact(s) to confirm", p["position"], have, un.len()));
            }
            return reply(format!("Captions for {title}. Open Campaigns > pieces to approve each one; I do not approve them for you.\n\n{}", if lines.is_empty() { "There are no pieces yet.".to_string() } else { lines.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n") }), Some(id));
        }
        if piece_from_text(text, pieces(conn, &id).len()).is_some() && has(&["cambia", "cambiar", "change", "empieza", "demasiado", "too ", "más ", "mas ", "quiero que", "i want", "acorta", "alarga", "shorter", "longer"]) {
            return match revise(conn, &id, text) {
                Ok(r) => reply(format!("Revision recorded on piece {} only (spec v{}). The other pieces and earlier approvals are untouched. Quality control has to run again for that piece.", r["piece"], r["new_spec_version"]), Some(id)),
                Err(e) => reply(e, Some(id)),
            };
        }
    }
    if is_campaign_request(text) {
        let pid = project_id?;
        let wants_new = t.contains("nueva campaña") || t.contains("new campaign") || t.contains("otra campaña");
        if let Some(c) = existing.filter(|c| c["project_id"].as_str() == Some(pid) && !wants_new) {
            let id = c["id"].as_str().unwrap_or("").to_string();
            return reply(format!("There is already an open campaign for this client: {}. I did not create a second one.\n\n{}\nSay \"nueva campaña\" if you really want another.", c["title"].as_str().unwrap_or(""), pending_summary(conn, &id)), Some(id));
        }
        let (id, pname) = match start_campaign(conn, pid, text, vec![]) {
            Ok(v) => v,
            Err(e) => return reply(format!("I could not create the campaign: {e}"), None),
        };
        let roots = campaign_row(conn, &id).map(|c| roots_of(&c["config"])).unwrap_or_default();
        let mut msg = format!("Campaign created for {pname}. {}\nPhases: inventory, creative direction (you approve the plan), editing, quality control (you review the videos), social copy with fact checks, and guided publication (you approve each one).\n", context_line(conn, pid, &id));
        if roots.is_empty() {
            msg.push_str("The only thing I need is the folder with the client's videos: Video Production > Campaigns > Select video folder.");
            return reply(msg, Some(id));
        }
        let bad: Vec<String> = roots.iter().map(|r| folder_info(r)).filter(|i| i["available"] != true).map(|i| format!("{}: {}", i["name"].as_str().unwrap_or(""), i["problem"].as_str().unwrap_or(""))).collect();
        if !bad.is_empty() {
            msg.push_str(&format!("I could not start the inventory. {}", bad.join(" ")));
            return reply(msg, Some(id));
        }
        msg.push_str(&format!("Dante is starting the technical inventory of {} folder(s), read-only. It does not watch or transcribe anything. You will see it in Video Production > Campaigns.", roots.len()));
        return Some(ChatReply { text: msg, start_inventory: Some(id.clone()), campaign: Some(id) });
    }
    None
}

pub fn start_inventory(app: &tauri::AppHandle, id: &str) -> Result<(), String> {
    let c = { let db = app.state::<Db>(); let conn = db.0.lock().map_err(|e| e.to_string())?; campaign_row(&conn, id).ok_or("campaign not found")? };
    let roots = roots_of(&c["config"]);
    if roots.is_empty() {
        return Err("select the media folder first".into());
    }
    let problems: Vec<String> = roots.iter().map(|r| folder_info(r)).filter(|i| i["available"] != true).map(|i| format!("{}: {}", i["name"].as_str().unwrap_or(""), i["problem"].as_str().unwrap_or("not available"))).collect();
    if !problems.is_empty() {
        return Err(problems.join(" "));
    }
    advance(app, id);
    Ok(())
}

/// The same path as Reception, from the Campaigns tab: one instruction, the project's folders, inventory started.
#[tauri::command]
pub fn campaign_start(app: tauri::AppHandle, db: State<Db>, project_id: String, brief: String, media_roots: Vec<String>) -> Result<Value, String> {
    let (id, roots) = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        let (id, _) = start_campaign(&conn, &project_id, brief.trim(), media_roots)?;
        let roots = campaign_row(&conn, &id).map(|c| roots_of(&c["config"])).unwrap_or_default();
        if let Some(p) = campaign_row(&conn, &id).and_then(|c| c["project_id"].as_str().map(String::from)) {
            let mut reg = registered_folders(&conn, &p);
            for r in &roots { if !reg.contains(r) { reg.push(r.clone()); } }
            db::set_setting(&conn, &folders_key(&p), &json!(reg).to_string());
        }
        (id, roots)
    };
    let mut started = false;
    let mut problem: Option<String> = None;
    if roots.is_empty() {
        problem = Some("Select the folder with the videos to start the inventory.".into());
    } else {
        match start_inventory(&app, &id) { Ok(_) => started = true, Err(e) => problem = Some(e) }
    }
    notify(&app, &id);
    Ok(json!({"id": id, "inventory_started": started, "problem": problem}))
}

// ---------------------------------------------------------------------------------------
// What the screen needs: who does what, what happened, what a piece looks like
// ---------------------------------------------------------------------------------------

fn short(s: &str, n: usize) -> String {
    let t: String = s.chars().take(n).collect();
    if s.chars().count() > n { format!("{t}...") } else { t }
}

/// Events come from rows that exist: executions, phase history, publications. Nothing is invented.
pub fn activity_feed(conn: &Connection, id: &str) -> Vec<Value> {
    let mut ev: Vec<(String, String, String)> = vec![];
    if let Some(c) = campaign_row(conn, id) {
        ev.push((c["created_at"].as_str().unwrap_or("").into(), "Nora".into(), format!("Campaign created: {}", short(c["title"].as_str().unwrap_or(""), 80))));
    }
    for p in phases(conn, id) {
        let ph = p["phase"].as_str().unwrap_or("");
        let agent = PHASE_AGENT.iter().find(|x| x.0 == ph).map(|x| x.2).unwrap_or("Studio");
        let label = PHASES.iter().find(|x| x.0 == ph).map(|x| x.2).unwrap_or(ph);
        for h in p["history"].as_array().cloned().unwrap_or_default() {
            ev.push((h["at"].as_str().unwrap_or("").into(), agent.into(), format!("{label}: attempt {} ended as {}. It stays in the history.", h["attempt"], h["state"].as_str().unwrap_or(""))));
        }
        let mut eids: Vec<String> = p["history"].as_array().cloned().unwrap_or_default().iter().filter_map(|h| h["execution_id"].as_str().map(String::from)).collect();
        if let Some(e) = p["execution_id"].as_str() { eids.push(e.to_string()); }
        for e in eids {
            let steps: String = conn.query_row("SELECT steps FROM executions WHERE id = ?1", params![e], |r| r.get(0)).unwrap_or_else(|_| "[]".into());
            for sv in serde_json::from_str::<Vec<Value>>(&steps).unwrap_or_default() {
                let d = sv["detail"].as_str().unwrap_or("");
                if !d.is_empty() && matches!(sv["stage"].as_str(), Some("scan") | Some("probe") | Some("qa") | Some("deliverable") | Some("validation") | Some("context")) {
                    ev.push((sv["at"].as_str().unwrap_or("").into(), agent.into(), short(d, 140)));
                }
            }
        }
        let st = p["state"].as_str().unwrap_or("");
        let note = p["note"].as_str().unwrap_or("");
        let text = match st {
            "blocked" => Some(format!("{label} is blocked: {}", short(note, 160))),
            "review" => Some(format!("Waiting for your approval: {label}")),
            "failed" => Some(format!("{label} failed: {}", short(note, 160))),
            "approved" => Some(format!("{label} approved{}", if note.is_empty() { String::new() } else { format!(". {}", short(note, 120)) })),
            "rejected" => Some(format!("{label} rejected. A new attempt keeps this one.")),
            _ => None,
        };
        if let Some(t) = text { ev.push((p["updated_at"].as_str().unwrap_or("").into(), agent.into(), t)); }
    }
    for pc in pieces(conn, id) {
        for pl in PLATFORMS {
            for h in pc["publications"][*pl]["history"].as_array().cloned().unwrap_or_default() {
                ev.push((h["at"].as_str().unwrap_or("").into(), "You".into(), format!("Piece {}, {}: {}", pc["position"], pl, h["action"].as_str().unwrap_or("").replace('_', " "))));
            }
        }
        for h in pc["spec_history"].as_array().cloned().unwrap_or_default() {
            if h["reason"].is_string() {
                ev.push((h["at"].as_str().unwrap_or("").into(), "You".into(), format!("Piece {}: {} (spec v{} kept)", pc["position"], h["reason"].as_str().unwrap_or(""), h["version"])));
            }
        }
    }
    ev.sort_by(|a, b| b.0.cmp(&a.0));
    ev.dedup_by(|a, b| a.0 == b.0 && a.2 == b.2);
    ev.into_iter().take(80).map(|(at, who, text)| json!({"at": at, "who": who, "text": text})).collect()
}

/// Per phase: who is responsible, what goes in, what comes out, what blocks it.
pub fn phase_detail(conn: &Connection, id: &str, c: &Value, p: &Value) -> Value {
    let ph = p["phase"].as_str().unwrap_or("");
    let agent = PHASE_AGENT.iter().find(|x| x.0 == ph).map(|x| json!({"id": x.1, "name": x.2})).unwrap_or(Value::Null);
    let inputs: Vec<String> = match ph {
        "inventory" => roots_of(&c["config"]).iter().map(|r| format!("Folder: {r}")).collect(),
        "creative" => vec!["Campaign brief".into(), "Technical inventory summary".into(), "Approved client documents and shared memory".into()],
        "edit" => vec!["Approved creative plan".into(), "Piece specs (versioned)".into(), "Brand values file".into()],
        "qa" => vec!["Exported videos".into()],
        "copy" => vec!["Approved pieces".into(), "Approved client documents".into()],
        _ => vec!["Approved captions and verified QA".into()],
    };
    let blocked_by: Vec<String> = deps(ph).iter().filter(|d| phase_state(conn, id, d) != "approved").map(|d| format!("needs {d} approved first")).collect();
    let mut evidence: Vec<Value> = vec![];
    if let Some(e) = p["execution_id"].as_str() {
        let ev: String = conn.query_row("SELECT evidence FROM executions WHERE id = ?1", params![e], |r| r.get(0)).unwrap_or_else(|_| "[]".into());
        for x in serde_json::from_str::<Vec<Value>>(&ev).unwrap_or_default().into_iter().take(6) {
            evidence.push(json!({"label": x["label"], "path": x["path"]}));
        }
    }
    json!({"agent": agent, "inputs": inputs, "blocked_by": blocked_by, "evidence": evidence})
}

/// Thumbnail, duration and format of an export, plus permission for the player to read exactly that file.
#[tauri::command]
pub fn campaign_piece_media(app: tauri::AppHandle, db: State<Db>, piece_id: String, path: Option<String>) -> Result<Value, String> {
    let (cid, p) = { let conn = db.0.lock().map_err(|e| e.to_string())?; piece_by_id(&conn, &piece_id).ok_or("piece not found")? };
    let mut allowed: Vec<String> = p["export_path"].as_str().map(|s| vec![s.to_string()]).unwrap_or_default();
    for h in p["spec_history"].as_array().cloned().unwrap_or_default() {
        if let Some(e) = h["export_path"].as_str() { allowed.push(e.to_string()); }
    }
    let target = path.unwrap_or_else(|| allowed.first().cloned().unwrap_or_default());
    if !allowed.contains(&target) || !Path::new(&target).is_file() {
        return Err("this piece has no export available".into());
    }
    let probe = vt::ffprobe(Path::new(&target))?;
    let sig = file_sig(&target);
    let thumb = cdir(&cid).join("piece-thumbs").join(format!("{}-{}.jpg", piece_id, crate::memory::slug(&sig)));
    if !thumb.is_file() {
        if let Some(ffm) = vt::ffmpeg_bin() {
            let _ = std::fs::create_dir_all(thumb.parent().unwrap());
            let t = format!("{:.2}", (probe.duration * 0.15).max(0.0));
            let _ = exec::run_cmd(Path::new("/"), &ffm, &["-y", "-v", "error", "-ss", &t, "-i", &target, "-frames:v", "1", "-vf", "scale=360:-2", "-q:v", "5", &thumb.to_string_lossy()], 60);
        }
    }
    app.asset_protocol_scope().allow_file(&target).map_err(|e| e.to_string())?;
    let (w, h) = probe.display();
    Ok(json!({"path": target, "thumb": if thumb.is_file() { Some(thumb.to_string_lossy().to_string()) } else { None }, "duration": probe.duration, "width": w, "height": h, "fps": probe.fps,
              "size": std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0)}))
}


// ---------------------------------------------------------------------------------------
// Editing inside Studio OS: a deterministic assembly with ffmpeg, written only to Studio OS's own folder
// ---------------------------------------------------------------------------------------

/// Chooses source segments for one piece without watching anything: clips the concept names first,
/// then an even spread over the library, so pieces do not reuse each other's clips. (path, start, length)
pub fn select_clips(report: &Value, piece_count: usize, piece_idx: usize, concept: &str, per_piece: usize) -> Vec<(String, f64, f64)> {
    let mut clips: Vec<(String, f64, String)> = report["clips"].as_array().cloned().unwrap_or_default().iter()
        .filter_map(|c| Some((c["path"].as_str()?.to_string(), c["duration"].as_f64()?, c["creation_time"].as_str().unwrap_or("").to_string())))
        .filter(|c| c.1 >= 2.0)
        .collect();
    clips.sort_by(|a, b| (a.2.as_str(), a.0.as_str()).cmp(&(b.2.as_str(), b.0.as_str())));
    if clips.is_empty() {
        return vec![];
    }
    let low = concept.to_lowercase();
    let mut chosen: Vec<usize> = vec![];
    for (i, c) in clips.iter().enumerate() {
        let name = Path::new(&c.0).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !name.is_empty() && low.contains(&name) && chosen.len() < per_piece {
            chosen.push(i);
        }
    }
    let n = piece_count.max(1);
    let mut j = 0;
    while chosen.len() < per_piece.min(clips.len()) {
        let idx = (piece_idx + j * n) % clips.len();
        if !chosen.contains(&idx) {
            chosen.push(idx);
        }
        j += 1;
        if j > clips.len() * 2 + per_piece {
            break;
        }
    }
    chosen.into_iter().map(|i| {
        let (path, dur, _) = &clips[i];
        let len = (dur * 0.7).min(3.0);
        (path.clone(), (dur - len) * 0.3, len)
    }).collect()
}

/// Inventory paths are relative to their folder (and prefixed with the folder name when there are several).
pub fn resolve_clip(roots: &[String], rel: &str) -> Option<PathBuf> {
    for r in roots {
        let root = Path::new(r);
        let label = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let candidates = [Some(root.join(rel)), rel.strip_prefix(&format!("{label}/")).map(|x| root.join(x))];
        for c in candidates.into_iter().flatten() {
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

fn assemble_piece(segs: &[(String, f64, f64)], out: &Path, w: i64, h: i64, fps: f64) -> Result<(), String> {
    let ff = vt::ffmpeg_bin().ok_or("ffmpeg is not installed")?;
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = out.with_extension("part.mp4");
    let mut cmd = std::process::Command::new(ff);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
    let mut filt = String::new();
    for (i, (path, start, len)) in segs.iter().enumerate() {
        cmd.args(["-ss", &format!("{start:.2}"), "-t", &format!("{len:.2}"), "-i", path]);
        filt.push_str(&format!("[{i}:v]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},setsar=1,fps={fps}[v{i}];"));
    }
    for i in 0..segs.len() {
        filt.push_str(&format!("[v{i}]"));
    }
    filt.push_str(&format!("concat=n={}:v=1:a=0[v]", segs.len()));
    // Meta wants an audio track: a silent one, since no music or voice is added here.
    cmd.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"]);
    cmd.args(["-filter_complex", &filt, "-map", "[v]", "-map", &format!("{}:a", segs.len()), "-shortest", "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p", "-r", &format!("{fps}"), "-c:a", "aac", "-b:a", "96k", "-movflags", "+faststart"]).arg(&tmp);
    let o = cmd.output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("ffmpeg failed: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")));
    }
    std::fs::rename(&tmp, out).map_err(|e| e.to_string())
}

fn run_edit(app: tauri::AppHandle, id: String, c: Value) -> Result<Value, String> {
    if vt::ffmpeg_bin().is_none() {
        return Err("ffmpeg is not installed, so Studio OS cannot assemble the pieces".into());
    }
    let report: Value = std::fs::read_to_string(cdir(&id).join("inventory-report.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    if report.is_null() {
        return Err("the inventory is not ready: no clips to assemble".into());
    }
    let pcs = { let db = app.state::<Db>(); let conn = db.0.lock().map_err(|e| e.to_string())?; pieces(&conn, &id) };
    if pcs.is_empty() {
        return Err("there are no pieces yet: approve the creative plan first".into());
    }
    let attempt = { let db = app.state::<Db>(); let conn = db.0.lock().map_err(|e| e.to_string())?; begin_attempt(&conn, &id, "edit") };
    notify(&app, &id);
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        activity(&app, "bda082d4-3aa3-4e65-967a-f82d13cebdd5", "working", "Reel assembles the pieces with ffmpeg");
        let fmt = vt::formats(&c["config"]["formats"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default())[0].clone();
        let (mut steps, mut evidence, mut errors) = (vec![], vec![], vec![]);
        let mut md = String::from("# Assembly of the pieces\nBuilt by Studio OS with ffmpeg from the technical inventory: short segments of real clips, scaled and cropped to the format, joined in order, with a silent audio track (no music or voice is added). Nobody has watched the clips: the choice is mechanical, so the visual review is what decides.\n\n");
        let n = pcs.len();
        for (i, p) in pcs.iter().enumerate() {
            let pos = p["position"].as_i64().unwrap_or(0);
            let ver = p["spec_version"].as_i64().unwrap_or(1);
            let out = cdir(&id).join("exports").join(format!("pieza_{pos:02}_v{ver}.mp4"));
            let already = out.is_file() && p["export_path"].as_str() == Some(out.to_string_lossy().as_ref());
            if already {
                steps.push(st("assemble", "done", &format!("piece {pos}: reused, nothing changed since the last assembly")));
                continue;
            }
            let roots = roots_of(&c["config"]);
            let segs: Vec<(String, f64, f64)> = select_clips(&report, n, i, p["concept"].as_str().unwrap_or(""), 4).into_iter().map(|(rel, a, b)| (resolve_clip(&roots, &rel).map(|x| x.to_string_lossy().to_string()).unwrap_or(rel), a, b)).collect();
            let missing: Vec<&String> = segs.iter().map(|s| &s.0).filter(|x| !Path::new(x.as_str()).is_file()).collect();
            if segs.is_empty() || !missing.is_empty() {
                let why = if segs.is_empty() { "the inventory has no usable clip".to_string() } else { format!("a source clip is not reachable ({}): connect the disk and try again", missing[0]) };
                errors.push(format!("piece {pos}: {why}"));
                steps.push(st("assemble", "failed", &format!("piece {pos}: {why}")));
                continue;
            }
            match assemble_piece(&segs, &out, fmt.w, fmt.h, fmt.fps) {
                Ok(()) => {
                    md.push_str(&format!("## Piece {pos}: {}\n", p["title"].as_str().unwrap_or("")));
                    for (path, start, len) in &segs {
                        md.push_str(&format!("- {} from {:.1} s, {:.1} s\n", path, start, len));
                    }
                    md.push('\n');
                    steps.push(st("assemble", "done", &format!("piece {pos}: {} segments, {}x{}", segs.len(), fmt.w, fmt.h)));
                    evidence.push(json!({"label": format!("Piece {pos} export"), "kind": "file", "path": out.to_string_lossy()}));
                    if let Ok(conn) = app.state::<Db>().0.lock() {
                        let mut np = p.clone();
                        let prev = np["export_path"].as_str().unwrap_or("").to_string();
                        if !prev.is_empty() && prev != out.to_string_lossy() {
                            let mut hist = np["spec_history"].as_array().cloned().unwrap_or_default();
                            hist.push(json!({"version": np["spec_version"], "export_path": np["export_path"], "qa": np["qa"], "kind": "export", "at": db::now()}));
                            np["spec_history"] = json!(hist);
                        }
                        np["export_path"] = json!(out.to_string_lossy());
                        np["qa"] = json!({});
                        np["spec"]["assembly"] = json!({"segments": segs.iter().map(|s| json!({"path": s.0, "start": s.1, "length": s.2})).collect::<Vec<_>>(), "audio": "silent track", "selection": "mechanical, not watched"});
                        save_piece(&conn, &np);
                        add_artifact(&conn, &id, "edit", &format!("Piece {pos} export (attempt {attempt})"), &out.to_string_lossy(), "video", attempt);
                    }
                }
                Err(e) => {
                    errors.push(format!("piece {pos}: {e}"));
                    steps.push(st("assemble", "failed", &format!("piece {pos}: {e}")));
                }
            }
            notify(&app, &id);
        }
        let wall = started.elapsed().as_millis() as i64;
        let err = if errors.is_empty() { None } else { Some(errors.join("; ")) };
        let eid = record_tool_exec(&app, c["project_id"].as_str(), "video", "video.edit_local", "Assembly of the pieces", &format!("[campaign:{id}]"), steps, &md, evidence, json!({"ok": err.is_none(), "checks": [{"name": "originals read only, outputs in Studio OS's own folder", "ok": true}]}), wall, false, err.as_deref());
        if let Ok(conn) = app.state::<Db>().0.lock() {
            let _ = conn.execute("UPDATE campaign_phases SET execution_id = ?2 WHERE campaign_id = ?1 AND phase = 'edit'", params![id, eid]);
            match &err {
                None => set_phase(&conn, &id, "edit", "approved", Some("Pieces assembled by Studio OS from the inventory. The selection is mechanical: the visual review decides if it is good.")),
                Some(e) => set_phase(&conn, &id, "edit", "failed", Some(e)),
            }
        }
        activity(&app, "bda082d4-3aa3-4e65-967a-f82d13cebdd5", if err.is_none() { "ready" } else { "failed" }, "Reel finished the assembly");
        notify(&app, &id);
        advance(&app, &id);
    });
    Ok(json!({"started": true}))
}

// ---------------------------------------------------------------------------------------
// Autopilot: the campaign moves by itself and stops only where a person must decide
// ---------------------------------------------------------------------------------------

fn drivers() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static D: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::OnceLock::new();
    D.get_or_init(Default::default)
}

/// What the autopilot should do next: pure, so it can be tested. Returns the phase to start,
/// or why it stops: "wait" (something is running), "human" (needs you), "done".
pub fn next_step(states: &[(&str, &str)], can_edit: bool) -> (&'static str, Option<String>) {
    for (ph, _, _) in PHASES {
        let st = states.iter().find(|x| x.0 == *ph).map(|x| x.1).unwrap_or("pending");
        match st {
            "approved" => continue,
            "running" => return ("wait", None),
            "review" | "rejected" | "failed" => return ("human", Some(ph.to_string())),
            "blocked" if *ph == "edit" && can_edit => return ("start", Some(ph.to_string())),
            "blocked" => return ("human", Some(ph.to_string())),
            _ => {
                if *ph == "publish" {
                    return ("human", Some(ph.to_string()));
                }
                return ("start", Some(ph.to_string()));
            }
        }
    }
    ("done", None)
}

/// Starts (once per campaign) a background loop that runs every phase that needs no decision.
pub fn advance(app: &tauri::AppHandle, id: &str) {
    {
        let mut d = drivers().lock().unwrap();
        if !d.insert(id.to_string()) {
            return;
        }
    }
    let app = app.clone();
    let id = id.to_string();
    std::thread::spawn(move || {
        let mut idle_waits = 0;
        loop {
            let step = {
                let db = app.state::<Db>();
                let Ok(conn) = db.0.lock() else { break };
                let Some(c) = campaign_row(&conn, &id) else { break };
                if c["state"] != "active" {
                    break;
                }
                for p in phases(&conn, &id) {
                    sync_from_execution(&conn, &id, &p);
                }
                let ps = phases(&conn, &id);
                let states: Vec<(String, String)> = ps.iter().map(|p| (p["phase"].as_str().unwrap_or("").to_string(), p["state"].as_str().unwrap_or("").to_string())).collect();
                let refs: Vec<(&str, &str)> = states.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
                let step = next_step(&refs, vt::ffmpeg_bin().is_some());
                if step.0 == "start" && step.1.as_deref() == Some("edit") && phase_state(&conn, &id, "edit") == "blocked" {
                    set_phase(&conn, &id, "edit", "pending", Some("Studio OS assembles the pieces itself."));
                }
                step
            };
            match step {
                ("wait", _) => {
                    idle_waits += 1;
                    if idle_waits > 3600 {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_secs(2));
                }
                ("start", Some(ph)) => {
                    idle_waits = 0;
                    match run_phase_inner(&app, id.clone(), ph.clone(), None) {
                        Ok(v) if v.get("needs_model_approval").is_some() => {
                            if let Ok(conn) = app.state::<Db>().0.lock() {
                                set_phase(&conn, &id, &ph, "pending", Some("Needs your OK to use a model for this step. Press Run on this phase to choose it."));
                            }
                            break;
                        }
                        Ok(_) => std::thread::sleep(std::time::Duration::from_secs(1)),
                        Err(e) => {
                            if let Ok(conn) = app.state::<Db>().0.lock() {
                                set_phase(&conn, &id, &ph, "failed", Some(&e));
                            }
                            break;
                        }
                    }
                    notify(&app, &id);
                }
                _ => break,
            }
        }
        drivers().lock().unwrap().remove(&id);
        notify(&app, &id);
    });
}

/// After a restart: a step that was running in this process is not running any more, and the
/// autopilot continues every active campaign. Finished work and caches are reused.
pub fn resume_all(app: &tauri::AppHandle) {
    let ids: Vec<String> = {
        let db = app.state::<Db>();
        let Ok(conn) = db.0.lock() else { return };
        let _ = conn.execute("UPDATE campaign_phases SET state='pending', note='Interrupted when the app closed. It continues by itself; finished work is reused.' WHERE state='running' AND phase IN ('inventory','edit','qa')", []);
        conn.prepare("SELECT id FROM campaigns WHERE state='active'").and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect())).unwrap_or_default()
    };
    for id in ids {
        advance(app, &id);
    }
}

/// What each campaign agent is doing right now, for the studio floor. Real phase state only.
#[tauri::command]
pub fn campaign_floor(db: State<Db>) -> Result<Vec<Value>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let ids: Vec<(String, String)> = conn.prepare("SELECT id, title FROM campaigns WHERE state='active'").and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.flatten().collect())).map_err(|e| e.to_string())?;
    let mut out: Vec<Value> = vec![];
    for (id, _title) in ids {
        for p in phases(&conn, &id) {
            let ph = p["phase"].as_str().unwrap_or("");
            let (mode, label) = match (ph, p["state"].as_str().unwrap_or("")) {
                ("inventory", "running") => ("inspecting", "Inventory"),
                ("creative", "running") => ("thinking", "Creative plan"),
                ("edit", "running") => ("working", "Editing"),
                ("qa", "running") => ("reviewing", "Quality check"),
                ("copy", "running") => ("working", "Captions"),
                (_, "review") => ("asking", "Needs you"),
                (_, "failed") => ("failed", "Stopped"),
                _ => continue,
            };
            let Some(a) = PHASE_AGENT.iter().find(|x| x.0 == ph) else { continue };
            out.push(json!({"agent_id": a.1, "mode": mode, "label": label, "campaign_id": id, "phase": ph}));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> (PathBuf, Connection) {
        let dir = std::env::temp_dir().join(format!("sos_camp_{}_{}", std::process::id(), uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = db::init(&dir);
        c.execute("INSERT INTO projects (id, name, department, status, description, priority, created_at, updated_at, is_sample, project_type, adapter_kind, adapter_config, goal, client_id) VALUES ('p1','Synthetic Client','clients','active','','medium','t','t',0,'client','folder','{}','','c1')", []).unwrap();
        (dir, c)
    }

    #[test]
    fn creating_a_campaign_makes_ordered_phases_and_remembers_nothing_it_was_not_told() {
        let (_d, c) = conn();
        let id = create(&c, Some("p1"), "Summer reels", "six reels", vec![]).unwrap();
        let ph = phases(&c, &id);
        assert_eq!(ph.iter().map(|p| p["phase"].as_str().unwrap()).collect::<Vec<_>>(), vec!["inventory", "creative", "edit", "qa", "copy", "publish"]);
        assert_eq!(campaign_row(&c, &id).unwrap()["client_id"], "c1");
        assert!(deps_ok(&c, &id, "creative").is_err(), "creative needs the inventory first");
        set_phase(&c, &id, "inventory", "approved", None);
        assert!(deps_ok(&c, &id, "creative").is_ok());
        assert!(deps_ok(&c, &id, "copy").is_err());
    }

    #[test]
    fn a_retry_keeps_the_earlier_attempt_artifacts_and_approvals() {
        let (_d, c) = conn();
        let id = create(&c, Some("p1"), "t", "b", vec![]).unwrap();
        assert_eq!(begin_attempt(&c, &id, "inventory"), 1);
        add_artifact(&c, &id, "inventory", "inv v1", "/x/inv1.md", "report", 1);
        set_phase(&c, &id, "inventory", "failed", Some("volume not mounted"));
        assert_eq!(begin_attempt(&c, &id, "inventory"), 2);
        add_artifact(&c, &id, "inventory", "inv v2", "/x/inv2.md", "report", 2);
        let p = &phases(&c, &id)[0];
        assert_eq!(p["attempt"], 2);
        assert_eq!(p["history"].as_array().unwrap().len(), 1);
        assert_eq!(p["history"][0]["state"], "failed");
        assert_eq!(p["artifacts"].as_array().unwrap().len(), 2, "artifacts of attempt 1 are kept");
        // other phases keep their state while one is retried
        set_phase(&c, &id, "creative", "approved", None);
        begin_attempt(&c, &id, "inventory");
        assert_eq!(phase_state(&c, &id, "creative"), "approved");
    }

    #[test]
    fn claims_catch_amounts_years_quantities_and_conflicting_years() {
        let c = extract_claims("Serían 2.584 € por todo. Es transferencia inmediata. Hay 150.000 sets y la moneda es de 1883.", "transcript");
        let kinds: Vec<(String, String)> = c.iter().map(|x| (x["kind"].as_str().unwrap().to_string(), x["text"].as_str().unwrap().to_string())).collect();
        assert!(kinds.iter().any(|(k, t)| k == "amount" && t.contains("2.584")), "{kinds:?}");
        assert!(kinds.iter().any(|(k, t)| k == "number" && t.contains("150.000")), "{kinds:?}");
        assert!(kinds.iter().any(|(k, t)| k == "year" && t == "1883"), "{kinds:?}");
        assert!(kinds.iter().any(|(k, t)| k == "commercial" && t == "transferencia inmediata"), "{kinds:?}");
        assert!(extract_claims("Abrimos a las 10:00 #2026", "caption").is_empty(), "times and hashtags are not claims");
        let both = rebuild_claims(&[], &[("transcript", "el año 1885".into()), ("on-screen text", "moneda de 1883".into())], false, false);
        assert!(both.iter().any(|c| c["kind"] == "year_conflict"), "spoken and written years differ");
    }

    #[test]
    fn standing_checks_exist_and_decisions_survive_a_rebuild() {
        let first = rebuild_claims(&[], &[("caption", "Tasamos por 100 €".into())], true, true);
        assert!(first.iter().any(|c| c["id"] == "flag-people" && c["status"] == "pending"));
        assert!(first.iter().any(|c| c["id"] == "flag-music" && c["status"] == "pending"), "music in the spec needs a licence check");
        let mut decided = first.clone();
        for c in decided.iter_mut() {
            if c["kind"] == "amount" {
                c["status"] = json!("confirmed");
                c["note"] = json!("checked with the owner");
            }
        }
        let again = rebuild_claims(&decided, &[("caption", "Tasamos por 100 € hoy".into())], true, true);
        let amount = again.iter().find(|c| c["kind"] == "amount").unwrap();
        assert_eq!(amount["status"], "confirmed");
        assert_eq!(amount["note"], "checked with the owner");
        let no_music = rebuild_claims(&[], &[("caption", "x".into())], false, false);
        assert!(no_music.iter().any(|c| c["id"] == "flag-music" && c["status"] == "not_applicable"));
    }

    fn ready_piece(dir: &Path) -> Value {
        let f = dir.join("v.mp4");
        std::fs::write(&f, b"fake video bytes").unwrap();
        let claims: Vec<Value> = FLAGS.iter().map(|(id, l)| json!({"id": id, "kind": "flag", "text": l, "status": "confirmed", "note": ""})).collect();
        json!({"id": "pc", "position": 1, "export_path": f.to_string_lossy(), "qa": {"failed": 0}, "claims": claims, "copy": {"instagram": "Caption IG", "facebook": "Caption FB", "date": "2026-12-23", "time": "10:00"}, "publications": {}, "spec": {}})
    }

    #[test]
    fn a_publication_needs_its_own_approval_and_cannot_skip_steps() {
        let dir = std::env::temp_dir().join(format!("sos_pub_{}", uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = ready_piece(&dir);
        assert!(publication_action(&mut p, "instagram", "approve", &Value::Null, false).is_err(), "QA not approved");
        publication_action(&mut p, "instagram", "approve", &Value::Null, true).unwrap();
        assert_eq!(publication_state(&p, "instagram"), "approved");
        assert_eq!(publication_state(&p, "facebook"), "not_ready", "approving Instagram does not approve Facebook");
        assert!(publication_action(&mut p, "instagram", "confirm_scheduled", &json!({"date": "d", "time": "t", "timezone": "z"}), true).is_err(), "upload must be confirmed first");
        publication_action(&mut p, "instagram", "confirm_upload", &Value::Null, true).unwrap();
        assert!(publication_action(&mut p, "instagram", "confirm_scheduled", &json!({"date": "2026-12-23", "time": "10:00"}), true).is_err(), "the time zone is never assumed");
        publication_action(&mut p, "instagram", "confirm_scheduled", &json!({"date": "2026-12-23", "time": "10:00", "timezone": "Europe/Vienna"}), true).unwrap();
        assert!(publication_action(&mut p, "instagram", "confirm_verified", &json!({"checks": {"video": true, "caption": true}}), true).is_err(), "all six checks are required");
        publication_action(&mut p, "instagram", "report_processing", &Value::Null, true).unwrap();
        assert_eq!(publication_state(&p, "instagram"), "processing");
        publication_action(&mut p, "instagram", "confirm_verified", &json!({"checks": {"video": true, "caption": true, "account": true, "date": true, "time": true, "timezone": true}}), true).unwrap();
        assert_eq!(publication_state(&p, "instagram"), "verified");
        assert!(publication_action(&mut p, "instagram", "publish_now", &Value::Null, true).is_err(), "there is no publish-now action");
        assert!(publication_action(&mut p, "instagram", "share", &Value::Null, true).is_err());
    }

    #[test]
    fn an_approval_goes_stale_when_the_caption_or_the_file_changes_and_unresolved_claims_block() {
        let dir = std::env::temp_dir().join(format!("sos_pub2_{}", uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = ready_piece(&dir);
        publication_action(&mut p, "facebook", "approve", &Value::Null, true).unwrap();
        p["copy"]["facebook"] = json!("Caption FB, edited later");
        assert_eq!(publication_state(&p, "facebook"), "approval_stale");
        assert!(publication_action(&mut p, "facebook", "confirm_upload", &Value::Null, true).is_err(), "a stale approval authorises nothing");
        let mut q = ready_piece(&dir);
        q["claims"].as_array_mut().unwrap().push(json!({"id": "c-1", "kind": "amount", "text": "2.584 €", "status": "pending"}));
        let e = publication_action(&mut q, "instagram", "approve", &Value::Null, true).unwrap_err();
        assert!(e.contains("2.584 €"), "{e}");
        q["claims"][5]["status"] = json!("unverified");
        assert!(publication_action(&mut q, "instagram", "approve", &Value::Null, true).is_err(), "not verified is not confirmed");
    }

    #[test]
    fn model_output_is_split_into_pieces_and_copy_and_revisions_find_their_piece() {
        let md = "## Summary\nx\n### Piece 1: Gold bracelets\nConcept A\n- Goal: y\n### Piece 2: Silver tray\nConcept B\n## Facts to verify\nz";
        let p = parse_pieces(md);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].0, "Gold bracelets");
        assert!(p[1].1.contains("Concept B") && !p[1].1.contains("Facts"));
        let copy = parse_copy("### Piece 1\n- Instagram: Hola **mundo**\n- Facebook: Hola FB\n- Hook: ¿Cuánto?\n- Date: 2026-12-23\n- Time: 10:00\n### Pieza 2\nInstagram: segundo");
        assert_eq!(copy.len(), 2);
        assert_eq!(copy[0].1["facebook"], "Hola FB");
        assert_eq!(copy[0].1["time"], "10:00");
        assert_eq!(piece_from_text("El segundo vídeo empieza demasiado lento", 6), Some(2));
        assert_eq!(piece_from_text("reel 4 needs a longer title", 6), Some(4));
        assert_eq!(piece_from_text("the fifth one", 6), Some(5));
        assert_eq!(piece_from_text("everything is slow", 6), None);
        assert_eq!(piece_from_text("pieza 9", 6), None);
    }

    #[test]
    fn a_revision_changes_one_piece_and_keeps_its_history_and_the_others() {
        let (_d, c) = conn();
        let id = create(&c, Some("p1"), "t", "b", vec![]).unwrap();
        for n in 1..=3 {
            add_piece(&c, &id, n, &format!("Piece {n}"), "");
        }
        for ph in ["inventory", "creative", "edit", "qa"] {
            set_phase(&c, &id, ph, "approved", None);
        }
        let r = revise(&c, &id, "El segundo vídeo empieza demasiado lento. Quiero que entre directamente la frase de Salud y que el titular permanezca un segundo más.").unwrap();
        assert_eq!(r["piece"], 2);
        let ps = pieces(&c, &id);
        assert_eq!(ps[1]["spec_version"], 2);
        assert_eq!(ps[1]["spec_history"].as_array().unwrap().len(), 1, "version 1 is kept");
        assert!(ps[1]["spec"]["revision_requests"][0]["text"].as_str().unwrap().contains("titular"));
        assert_eq!(ps[0]["spec_version"], 1);
        assert_eq!(ps[2]["spec_version"], 1);
        assert_eq!(phase_state(&c, &id, "creative"), "approved", "earlier approvals are kept");
        assert_eq!(phase_state(&c, &id, "qa"), "pending", "QA must run again");
        assert!(revise(&c, &id, "it is all slow").is_err());
    }

    #[test]
    fn reception_recognises_a_campaign_request_but_not_a_question() {
        assert!(is_campaign_request("Prepara un resumen audiovisual de 2026 para Alejandro y seis reels distintos"));
        assert!(is_campaign_request("I want to make three reels for the shop"));
        assert!(!is_campaign_request("¿Qué hicimos con los reels el año pasado?"));
        assert!(!is_campaign_request("What is the state of Cuentacolores?"));
    }

    #[test]
    fn the_capability_matrix_never_claims_what_does_not_exist() {
        let m = capability_matrix();
        let by = |n: &str| m.iter().find(|x| x["name"].as_str().unwrap().starts_with(n)).unwrap().clone();
        assert_eq!(by("Semantic analysis")["level"], "pending");
        assert_eq!(by("Contact sheets")["level"], "pending");
        assert_eq!(by("Meta")["level"], "guided");
        assert_ne!(by("Transcription")["level"], "implemented");
    }

    #[test]
    fn inventory_text_says_what_was_not_done() {
        let md = inventory_markdown(&json!({"files_found": 575, "probed_now": 575, "reused_from_cache": 0, "unreadable": 0, "total_seconds": 7200.0, "with_no_audio": 3, "thumbnails": 80, "thumbnails_made_now": 80, "interrupted": false,
            "not_done": ["transcription", "semantic analysis (people, products, moments)"], "by_folder": [], "by_format": [], "probable_duplicates": [], "errors": []}));
        assert!(md.contains("No clip was watched, listened to, transcribed or described"));
        assert!(md.contains("transcription"));
        let s = inventory_summary(&json!({"files_found": 2, "total_seconds": 60.0, "by_folder": [], "clips": [{"path": "a.mov", "duration": 30.0, "orientation": "vertical", "creation_time": null}]}), 5);
        assert!(s.starts_with("Technical inventory only"));
    }

    #[test]
    fn folder_info_explains_a_missing_volume_and_counts_without_reading_videos() {
        let i = folder_info("/Volumes/NoSuchDisk123/clips");
        assert_eq!(i["available"], false);
        assert!(i["problem"].as_str().unwrap().contains("NoSuchDisk123") && i["problem"].as_str().unwrap().contains("not mounted"));
        assert!(folder_info("/tmp/definitely/not/here")["problem"].as_str().unwrap().contains("not available"));
        let d = std::env::temp_dir().join(format!("sos_fi_{}", uid()));
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::write(d.join("a/x.mp4"), vec![0u8; 2048]).unwrap();
        std::fs::write(d.join("note.txt"), "t").unwrap();
        let i = folder_info(d.to_str().unwrap());
        assert_eq!((i["available"].clone(), i["videos"].clone(), i["bytes"].clone()), (json!(true), json!(1), json!(2048)));
    }

    #[test]
    fn several_folders_make_one_report_and_old_single_root_configs_still_work() {
        let r = |n: i64| json!({"files_found": n, "probed_now": n, "reused_from_cache": 0, "unreadable": 0, "errors": [], "total_seconds": 10.0, "with_no_audio": 0, "interrupted": false, "by_folder": [{"folder": "sub", "clips": n, "seconds": 10.0}],
            "by_format": [{"format": "1080x1920 vertical 30 fps h264", "clips": n}], "probable_duplicates": [], "thumbnails": n, "thumbnails_made_now": 0, "clips": [{"path": "sub/a.mov", "duration": 5.0}], "not_done": ["transcription"]});
        let m = merge_inventories(vec![("Mayo".into(), r(2)), ("Junio".into(), r(3))]);
        assert_eq!(m["files_found"], 5);
        assert_eq!(m["by_format"][0]["clips"], 5);
        assert_eq!(m["clips"][1]["path"], "Junio/sub/a.mov");
        assert_eq!(roots_of(&json!({"media_root": "/x"})), vec!["/x".to_string()]);
        assert_eq!(roots_of(&json!({"media_roots": ["/a", "/b"], "media_root": "/x"})).len(), 2);
    }

    #[test]
    fn reception_creates_once_resumes_pauses_answers_and_revises() {
        let (_d, c) = conn();
        let dir = std::env::temp_dir().join(format!("sos_chat_{}", uid()));
        std::fs::create_dir_all(&dir).unwrap();
        db::set_setting(&c, "media_folders:p1", &json!([dir.to_str().unwrap()]).to_string());
        let r = handle_chat(&c, Some("p1"), "Prepara seis reels para Synthetic Client").unwrap();
        let id = r.campaign.clone().unwrap();
        assert_eq!(r.start_inventory.as_deref(), Some(id.as_str()), "the remembered folder is used and the inventory starts");
        assert!(!r.text.contains("Select video folder"), "no folder question when the folder is known");
        let again = handle_chat(&c, Some("p1"), "Prepara seis reels para Synthetic Client").unwrap();
        assert!(again.start_inventory.is_none() && again.text.contains("already an open campaign"));
        assert_eq!(c.query_row("SELECT COUNT(*) FROM campaigns", [], |r| r.get::<_, i64>(0)).unwrap(), 1, "no duplicate");
        assert!(handle_chat(&c, Some("p1"), "Pausa la campaña").unwrap().text.contains("paused"));
        assert_eq!(campaign_row(&c, &id).unwrap()["state"], "paused");
        assert!(handle_chat(&c, None, "Reanuda la campaña").unwrap().text.contains("resumed"));
        assert!(handle_chat(&c, Some("p1"), "¿Qué queda pendiente para publicar?").unwrap().text.contains("Media inventory"));
        assert!(handle_chat(&c, Some("p1"), "Qué está pendiente de la campaña?").unwrap().text.contains("Media inventory"));
        for n in 1..=3 { add_piece(&c, &id, n, &format!("Piece {n}"), ""); }
        let rv = handle_chat(&c, Some("p1"), "Cambia el segundo vídeo, empieza demasiado lento").unwrap();
        assert!(rv.text.contains("piece 2"), "{}", rv.text);
        assert_eq!(pieces(&c, &id)[1]["spec_version"], 2);
        assert!(handle_chat(&c, Some("p1"), "What is the state of the project?").is_none(), "other messages are not hijacked");
    }

    #[test]
    fn a_campaign_without_a_folder_asks_only_for_the_folder_and_an_unmounted_volume_blocks_the_inventory() {
        let (_d, c) = conn();
        let r = handle_chat(&c, Some("p1"), "Quiero preparar reels de 2026").unwrap();
        assert!(r.start_inventory.is_none() && r.text.contains("Select video folder"));
        let (_d2, c2) = conn();
        db::set_setting(&c2, "media_folders:p1", &json!(["/Volumes/NoSuchDisk123/x"]).to_string());
        let r = handle_chat(&c2, Some("p1"), "Prepara reels de 2026").unwrap();
        assert!(r.start_inventory.is_none() && r.text.contains("not mounted"), "{}", r.text);
    }

    #[test]
    fn the_activity_feed_only_reports_what_the_database_holds() {
        let (_d, c) = conn();
        let id = create(&c, Some("p1"), "t", "b", vec![]).unwrap();
        let f = activity_feed(&c, &id);
        assert!(f.iter().any(|e| e["text"].as_str().unwrap().contains("Campaign created")), "{f:?}");
        assert!(!f.iter().any(|e| e["text"].as_str().unwrap().contains("inventory complete")));
        begin_attempt(&c, &id, "inventory");
        set_phase(&c, &id, "inventory", "failed", Some("volume gone"));
        begin_attempt(&c, &id, "inventory");
        let f = activity_feed(&c, &id);
        assert!(f.iter().any(|e| e["text"].as_str().unwrap().contains("attempt 1 ended as failed")), "{f:?}");
    }

    #[test]
    fn the_autopilot_stops_only_where_a_person_decides() {
        fn all<'a>(a: &'a str, b: &'a str, c: &'a str, d: &'a str, e: &'a str, f: &'a str) -> Vec<(&'static str, &'a str)> { vec![("inventory", a), ("creative", b), ("edit", c), ("qa", d), ("copy", e), ("publish", f)] }
        assert_eq!(next_step(&all("pending", "pending", "pending", "pending", "pending", "pending"), true), ("start", Some("inventory".into())));
        assert_eq!(next_step(&all("running", "pending", "pending", "pending", "pending", "pending"), true).0, "wait");
        assert_eq!(next_step(&all("approved", "review", "pending", "pending", "pending", "pending"), true), ("human", Some("creative".into())));
        assert_eq!(next_step(&all("approved", "approved", "blocked", "pending", "pending", "pending"), true), ("start", Some("edit".into())));
        assert_eq!(next_step(&all("approved", "approved", "blocked", "pending", "pending", "pending"), false), ("human", Some("edit".into())));
        assert_eq!(next_step(&all("approved", "approved", "approved", "review", "pending", "pending"), true), ("human", Some("qa".into())));
        assert_eq!(next_step(&all("approved", "approved", "approved", "approved", "failed", "pending"), true), ("human", Some("copy".into())));
        assert_eq!(next_step(&all("approved", "approved", "approved", "approved", "approved", "pending"), true), ("human", Some("publish".into())));
        assert_eq!(next_step(&all("approved", "approved", "approved", "approved", "approved", "approved"), true).0, "done");
    }

    #[test]
    fn clip_selection_is_deterministic_spreads_pieces_and_honours_named_clips() {
        let clips: Vec<Value> = (0..24).map(|i| json!({"path": format!("/m/clip{i:02}.mov"), "duration": 10.0 + i as f64, "creation_time": format!("2026-10-{:02}", i + 1)})).chain([json!({"path": "/m/short.mov", "duration": 1.0})]).collect();
        let rep = json!({"clips": clips});
        let a = select_clips(&rep, 3, 0, "", 4);
        let b = select_clips(&rep, 3, 1, "", 4);
        assert_eq!(a, select_clips(&rep, 3, 0, "", 4));
        assert_eq!(a.len(), 4);
        assert!(a.iter().all(|s| s.0 != "/m/short.mov" && s.2 <= 3.0 && s.1 >= 0.0));
        assert!(a.iter().all(|x| !b.iter().any(|y| y.0 == x.0)), "pieces do not share clips");
        let named = select_clips(&rep, 3, 2, "usa clip07.mov y clip03.mov", 4);
        assert!(named[0].0.ends_with("clip03.mov") || named[0].0.ends_with("clip07.mov"));
        assert!(select_clips(&json!({"clips": []}), 3, 0, "", 4).is_empty());
    }

    #[test]
    fn assembly_produces_a_vertical_video_of_the_expected_size_and_never_touches_the_sources() {
        let Some(ff) = vt::ffmpeg_bin() else { return };
        let dir = std::env::temp_dir().join(format!("sos_asm_{}_{}", std::process::id(), uid()));
        std::fs::create_dir_all(&dir).unwrap();
        struct D(PathBuf);
        impl D { fn path(&self) -> &Path { &self.0 } }
        let d = D(dir);
        let mut segs = vec![];
        for (i, (w, h)) in [(1920, 1080), (1080, 1920)].iter().enumerate() {
            let p = d.path().join(format!("src{i}.mp4"));
            let ok = std::process::Command::new(&ff).args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", &format!("testsrc=size={w}x{h}:rate=24:duration=4"), "-pix_fmt", "yuv420p"]).arg(&p).status().unwrap().success();
            assert!(ok);
            segs.push((p.to_string_lossy().to_string(), 0.5, 2.0));
        }
        let before: Vec<u64> = segs.iter().map(|s| std::fs::metadata(&s.0).unwrap().len()).collect();
        let out = d.path().join("exports").join("pieza_01_v1.mp4");
        assemble_piece(&segs, &out, 1080, 1350, 24.0).unwrap();
        let p = vt::ffprobe(&out).unwrap();
        assert_eq!(p.display(), (1080, 1350));
        assert!(p.duration > 3.5 && p.duration < 4.5, "{}", p.duration);
        assert_eq!(p.acodec.as_deref(), Some("aac"));
        assert!((p.fps - 24.0).abs() < 0.1, "{}", p.fps);
        assert_eq!(before, segs.iter().map(|s| std::fs::metadata(&s.0).unwrap().len()).collect::<Vec<_>>());
        assert!(!out.with_extension("part.mp4").exists());
    }

    #[test]
    fn clip_paths_resolve_against_one_or_several_folders() {
        let dir = std::env::temp_dir().join(format!("sos_res_{}_{}", std::process::id(), uid()));
        let (a, b) = (dir.join("obra"), dir.join("tienda"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("c1.mp4"), "x").unwrap();
        std::fs::write(b.join("c2.mp4"), "x").unwrap();
        let roots = vec![a.to_string_lossy().to_string(), b.to_string_lossy().to_string()];
        assert_eq!(resolve_clip(&roots, "obra/c1.mp4"), Some(a.join("c1.mp4")));
        assert_eq!(resolve_clip(&roots, "tienda/c2.mp4"), Some(b.join("c2.mp4")));
        assert_eq!(resolve_clip(&roots[..1], "c1.mp4"), Some(a.join("c1.mp4")));
        assert_eq!(resolve_clip(&roots, "obra/missing.mp4"), None);
    }
}
