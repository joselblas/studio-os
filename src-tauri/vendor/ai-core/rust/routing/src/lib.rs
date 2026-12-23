//! AI Core OS routing: one sentence in, a list of things to do out.
//!
//! Every app of the family (Studio OS, Lara's Studio OS, Hireframe) has the same need: the person
//! writes what they want in Spanish or English and the app does it, without a form. This crate is
//! the shared part of that. It is deterministic: no model call, no network, no database, so it
//! answers in microseconds, costs nothing and can be tested. Whatever it does not recognise comes
//! back as [`Action::Ask`] and the host hands it to a model.
//!
//! The host owns the data: it passes a [`Catalog`] with the names it knows and decides how each
//! action is carried out, recorded and undone.

mod dates;
mod policy;
mod text;

pub use dates::{parse_when, When};
pub use policy::{chat_order, ChatPolicy, Mode};
pub use text::{fold, language, Lang};

use chrono::NaiveDate;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use text::Folded;

/// Something the host knows by name.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Named {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// The project has a code repository on this machine.
    #[serde(default)]
    pub repo: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Catalog {
    pub projects: Vec<Named>,
    /// Who works here: "Coco, write a post" is an order for Coco.
    #[serde(default)]
    pub people: Vec<Named>,
    /// The conversation ends in a finished piece of work, so "shorter" or "keep it" refer to it.
    #[serde(default)]
    pub has_deliverable: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    CreateTask { title: String, project_id: Option<String>, due: Option<NaiveDate> },
    CompleteTask { query: String },
    CreateProject { name: String, path: Option<String> },
    CreateClient { name: String, company: Option<String>, email: Option<String> },
    CreateEvent { title: String, date: NaiveDate, time: Option<String>, event: String },
    CreateIdea { title: String },
    Remember { text: String, project_id: Option<String> },
    /// What is going on: today, waiting, running.
    Status,
    Approve,
    Reject,
    Revise { note: String },
    Stop,
    /// Take back what the last message did.
    Undo,
    SetMode { mode: Mode },
    /// Work for a specialist. `code` means changing files of a repository the catalog knows.
    Delegate { request: String, project_id: Option<String>, code: bool, complexity: Complexity },
    /// A question or conversation: answer it.
    Ask { text: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Complexity {
    Low,
    Medium,
    High,
}

impl Complexity {
    pub fn as_str(self) -> &'static str {
        match self {
            Complexity::Low => "low",
            Complexity::Medium => "medium",
            Complexity::High => "high",
        }
    }
}

const MAX_ACTIONS: usize = 8;

macro_rules! re {
    ($p:expr) => {{
        static R: OnceLock<Regex> = OnceLock::new();
        R.get_or_init(|| Regex::new($p).expect("valid pattern"))
    }};
}

/// The whole message to actions. A list ("- one\n- two") or clear chained orders ("... y luego ...")
/// become several actions; anything else is one.
pub fn understand(message: &str, today: NaiveDate, cat: &Catalog) -> Vec<Action> {
    // "Do this: a; b; c" is a, b and c.
    let f = Folded::new(message.trim());
    let lead = re!(r"^(?:(?:por favor|please)[\s,]+)?(?:haz(?:me)?|do|quiero|necesito|i need)\s+(?:esto|estas (?:\w+ )?cosas|lo siguiente|this|these(?: \w+)? things|the following)\s*:\s*").find(&f.folded).map(|m| m.end()).unwrap_or(0);
    let trimmed = f.original(lead, f.folded.len());
    let message = if trimmed.trim().is_empty() { message } else { trimmed.as_str() };
    let parts = split_requests(message, today, cat);
    let mut out: Vec<Action> = parts.iter().map(|p| one(p, today, cat)).collect();
    out.truncate(MAX_ACTIONS);
    out
}

/// Splits only when every piece is an order by itself. Pasted text with bullets stays whole.
fn split_requests(message: &str, today: NaiveDate, cat: &Catalog) -> Vec<String> {
    let whole = vec![message.trim().to_string()];
    let is_order = |p: &str| !matches!(one(p, today, &Catalog { has_deliverable: false, ..cat.clone() }), Action::Ask { .. });
    let bullet = re!(r"^\s*(?:[-*•]|\d{1,2}[.)])\s+(.+)$");
    let lines: Vec<&str> = message.lines().filter(|l| !l.trim().is_empty()).collect();
    let items: Vec<String> = lines.iter().filter_map(|l| bullet.captures(l).map(|c| c[1].trim().to_string())).collect();
    if items.len() >= 2 && items.len() <= MAX_ACTIONS && items.len() + 1 >= lines.len() && items.iter().all(|i| is_order(i)) {
        return items;
    }
    if lines.len() == 1 {
        let f = Folded::new(message.trim());
        let mut parts = vec![];
        let mut last = 0;
        for m in re!(r"\s*(?:[,;]?\s+y luego\s+|[,;]?\s+y despues\s+|[,;]?\s+y tambien\s+|[,;]?\s+and then\s+|[,;]?\s+and also\s+|;\s+)").find_iter(&f.folded) {
            parts.push(f.original(last, m.start()));
            last = m.end();
        }
        if !parts.is_empty() {
            parts.push(f.original(last, f.folded.len()));
            if parts.len() <= MAX_ACTIONS && parts.iter().all(|p| is_order(p)) {
                return parts;
            }
        }
    }
    whole
}

const POLITE: &str = r"^(?:[¿¡\s]*)(?:(?:hola|hey|hi|hello|oye|ok|okay|vale|nora|por favor|porfa|please|ahora|now|mira|bueno)\b[\s,.:!]*)*(?:(?:me )?(?:puedes|podrias|podeis|can you|could you|would you)\s+|(?:quiero|necesito|me gustaria) que(?: me)?\s+|i(?:'d like| want| need) you to\s+)?(?:please\s+|por favor\s+)?";

/// Imperatives, infinitives (after "puedes") and subjunctives (after "quiero que").
const MAKE: &str = r"(?:cre(?:a|ar|es|ame)|anad(?:e|ir|as|eme)|apunt(?:a|ar|es|ame)|anot(?:a|ar|es|ame)|agreg(?:a|ar|ues)|pon(?:er|gas|me)?|abr(?:e|ir|as)|mete|meter|empieza|registra|registrar|add|create|make|open|new|nuev[oa]|put|start|set up|note|log)";

fn one(part: &str, today: NaiveDate, cat: &Catalog) -> Action {
    let raw = part.trim();
    let ask = || Action::Ask { text: raw.to_string() };
    let full = Folded::new(raw);
    let mut start = re!(POLITE).find(&full.folded).map(|m| m.end()).unwrap_or(0);
    if let Some((_, end)) = addressed(&full.folded[start..], cat) {
        start += end;
        start += re!(POLITE).find(&full.folded[start..]).map(|m| m.end()).unwrap_or(0);
    }
    let body = full.original(start, full.folded.len());
    let f = Folded::new(body.trim());
    let t = f.folded.as_str();
    let words = t.split_whitespace().count();
    if t.is_empty() {
        return ask();
    }

    // --- control of what is running, and the piece on the table ---
    if re!(r"^(?:para(?:lo|la|los)?|para (?:eso|todo|ya)|stop(?: it| that| everything)?|cancela(?:lo|la)?(?: (?:eso|todo|el trabajo))?|cancel(?: it| that| the work)?|deten(?:te|lo)?)[.! ]*$").is_match(t) {
        return Action::Stop;
    }
    if re!(r"^(?:deshaz(?:lo)?(?: eso)?|deshacer|undo(?: it| that)?)[.! ]*$").is_match(t) {
        return Action::Undo;
    }
    if let Some(c) = re!(r"^(?:pon(?:te)?(?: en)?|activa|cambia a|usa|use|switch to|set)?\s*(?:el |the )?(?:modo|mode)?\s*(turbo|economico|economia|economy|calidad|quality)\s*(?:mode|modo)?[.! ]*$").captures(t) {
        return Action::SetMode { mode: Mode::parse(&c[1]) };
    }
    if cat.has_deliverable && words <= 8 {
        if re!(r"^(?:aprueb(?:a|alo|ala)|aprobad[oa]|(?:me gusta|perfecto|genial|lo quiero|guarda(?:lo|la)|queda(?:telo|tela)|looks? (?:good|great)|approved?|approve it|keep it|i like it|perfect|great))\b").is_match(t) && !t.contains(" pero") && !t.contains(" but") {
            return Action::Approve;
        }
        if re!(r"^(?:descarta(?:lo|la)?|tira(?:lo|la)|no me (?:sirve|gusta|vale)|discard(?: it)?|reject(?: it)?|throw it away)[.! ]*$").is_match(t) {
            return Action::Reject;
        }
    }

    // --- status ---
    if words <= 14
        && re!(r"^(?:y )?(?:que (?:tengo|hay|tenemos|me queda|queda)(?: (?:pendiente|para|por|hoy|manana|esta semana|en la agenda|que hacer))|que (?:estais|estas|estan|esta) haciendo|en que (?:estais|estas|estan) trabajando|como va(?:mos| todo| el dia)|resumen (?:del dia|de hoy)|(?:mi )?dia de hoy|que falta por (?:aprobar|revisar|hacer)|what(?:'s| is| do i have)(?: my| on)?(?: (?:pending|today|on today|up today|on my plate|waiting|running))|what are you (?:doing|working on)|how(?:'s| is) it going|(?:daily|today's) (?:summary|brief(?:ing)?)|status)\b").is_match(t)
    {
        return Action::Status;
    }

    // --- memory ---
    if let Some(m) = re!(r"^(?:recuerda(?: siempre)? que|ten en cuenta que|que sepas que|remember that|keep in mind that|hemos decidido(?: que)?|he decidido(?: que)?|we(?: have)? decided(?: that| to)?|i(?: have)? decided(?: that| to)?|decision:)\s*").find(t) {
        let text = f.original(m.end(), t.len());
        if text.split_whitespace().count() >= 2 {
            return Action::Remember { project_id: project_in(&text, cat).map(|p| p.id.clone()), text: sentence(&text) };
        }
    }
    if re!(r"^(?:a partir de ahora|desde ahora|from now on)\b").is_match(t) && words >= 5 {
        return Action::Remember { project_id: project_in(&body, cat).map(|p| p.id.clone()), text: sentence(&body) };
    }

    // --- ideas ---
    if let Some(m) = re!(&format!(r"^(?:(?:{MAKE}|guarda|save|tengo|i have)\s+)?(?:(?:esta|la|una|un|nueva|an|a|this|new)\s+)*idea(?:\s+(?:de|para|for|about)\s+|\s*[:,]\s*|\s+)")).find(t) {
        let title = f.original(m.end(), t.len());
        if !title.trim().is_empty() && !t.ends_with('?') {
            return Action::CreateIdea { title: sentence(&title) };
        }
    }

    // --- done ---
    for (p, tail) in [
        (re!(r"^(?:marca|marcar|marques|mark|set)\s+(?:la tarea |the task |task )?(.+?)\s+(?:como |as )?(?:hech[oa]|terminad[oa]|completad[oa]|list[oa]|done|finished|complete)[.! ]*$"), true),
        (re!(r"^(?:ya )?(?:he |hemos )?(?:termin(?:ado|e)|acabado|acabe|completado|hecho) (?:con )?(?:la tarea (?:de )?|lo de )?(.+)$"), false),
        (re!(r"^i(?:'ve| have)? (?:finished|completed|done) (?:the task )?(.+)$"), false),
    ] {
        if let Some(c) = p.captures(t) {
            let g = c.get(1).unwrap();
            if tail || words <= 14 {
                return Action::CompleteTask { query: trim_punct(&f.original(g.start(), g.end())) };
            }
        }
    }

    // --- projects and clients ---
    if let Some(m) = re!(&format!(r"^{MAKE}\s+(?:(?:un|el|a|an|the|nuevo|new|otro|another)\s+)*(?:proyecto|project)\b\s*(?:nuevo\s*)?(?:(?:llamado|que se llame|called|named|de|para|for)\s+|[:,]\s*)?")).find(t) {
        let rest = f.original(m.end(), t.len());
        let (rest, path) = take_path(&rest);
        // "for Marta called Web": who it is for is the host's business, the name comes after "called".
        let g = Folded::new(&rest);
        let from = re!(r"\b(?:llamad[oa]|que se llame|called|named)\s+").find(&g.folded).map(|m| m.end()).unwrap_or(0);
        let name = strip_room_tail(&trim_punct(&g.original(from, g.folded.len())));
        if !name.is_empty() {
            return Action::CreateProject { name, path };
        }
        return ask();
    }
    if let Some(m) = re!(&format!(r"^{MAKE}\s+(?:(?:un|una|el|a|an|the|nuevo|nueva|new|otro|another|a)\s+)*(?:client[ea]?)\b\s*(?:nuev[oa]\s*)?(?:(?:llamad[oa]|que se llama|called|named)\s+|[:,]\s*)?")).find(t) {
        let rest = f.original(m.end(), t.len());
        if let Some(a) = client(&rest) {
            return a;
        }
        return ask();
    }

    // --- agenda and tasks ---
    let when = parse_when(&body, today);
    let remind = re!(r"^(?:recuerdame|recordarme|me recuerdes|acuerdate de|remind me(?: to| about)?)\s+(?:que\s+(?:tengo que\s+)?|de\s+)?").find(t).map(|m| m.end());
    if let Some(e) = remind {
        if let Some(w) = &when {
            let title = title_without(&f, e, w);
            if !title.is_empty() {
                return Action::CreateEvent { event: event_kind(t).into(), title, date: w.date, time: w.time.clone() };
            }
        }
        return task(&f.original(e, t.len()), None, cat, ask());
    }
    if let Some(m) = re!(&format!(r"^{MAKE}\s+(?:(?:una|un|la|a|an|the|nueva|new|otra|another|esta|como)\s+)*(?:tarea|task|to-?do|pendiente)\b\s*(?:(?:de|para|que diga|to|for)\s+|[:,]\s*)?")).find(t) {
        return task(&f.original(m.end(), t.len()), when.as_ref(), cat, ask());
    }
    if let Some(m) = re!(r"^(?:tengo que|hay que|tenemos que|i (?:have|need) to|we (?:have|need) to)\s+").find(t) {
        if !t.ends_with('?') && words <= 24 {
            return task(&f.original(m.end(), t.len()), when.as_ref(), cat, ask());
        }
    }
    if let Some(w) = &when {
        const NOUN: &str = r"(?:evento|cita|reunion|llamada|videollamada|sesion|entrega|event|meeting|call|appointment|session|deadline|fecha limite|cumple(?:anos)?|visita|dentista|medico|cole)";
        let verb = re!(&format!(r"^(?:{MAKE}|agenda|agendar|programa|programar|schedule|book|reserva|bloquea|block)\s+(?:(?:en|in|on) (?:la agenda|el calendario|the agenda|the calendar|my calendar)\s+)?(?:(?:un|una|la|el|a|an|the)\s+)?")).find(t).map(|m| m.end());
        let noun_first = re!(&format!(r"^(?:(?:un|una|la|el|a|an|the|tengo|i have)\s+)*{NOUN}\b")).is_match(t);
        let names_event = re!(&format!(r"\b{NOUN}\b|\b(?:agenda|calendario|calendar)\b")).is_match(t);
        let scheduling = re!(r"^(?:agenda|agendar|programa|programar|schedule|book|bloquea|block)\b").is_match(t);
        if !t.contains('?') && words <= 24 && ((verb.is_some() && names_event) || scheduling || noun_first) {
            let from = if noun_first { re!(r"^(?:tengo|i have)\s+(?:(?:un|una|a|an)\s+)?").find(t).map(|m| m.end()).unwrap_or(0) } else { verb.unwrap_or(0) };
            let title = title_without(&f, from, w);
            if !title.is_empty() {
                return Action::CreateEvent { event: event_kind(t).into(), title, date: w.date, time: w.time.clone() };
            }
        }
    }

    // --- changes to the piece on the table ---
    if cat.has_deliverable
        && words <= 40
        && re!(r"^(?:pero |but |y |and )?(?:cambia|cambialo|cambiale|hazl[oa]|ponl[oa]|ponle|mas |menos |quita|quitale|anade|anadele|traduce(?:l[oa])|reescribe|acorta|alarga|demasiado|muy |sin |con un tono|usa |me gusta(?: mucho)?,? pero|make it|shorter|longer|change |remove |add |translate it|rewrite|too |less |more |without |i like it,? but)").is_match(t)
    {
        return Action::Revise { note: sentence(&body) };
    }

    // --- work for a specialist ---
    let project = project_in(raw, cat);
    let verb = re!(r"^(?:escrib(?:e|ir|as|eme)|redact(?:a|ar|es|ame)|prepar(?:a|ar|es|ame)|haz(?:me)?|hacer(?:me)?|hagas|crea(?:r|s|me)?|crees|gener(?:a|ar|es|ame)|disen(?:a|ar|es|ame)|investig(?:a|ar|ues)|compar(?:a|ar|es)|resum(?:e|ir|as|eme)|traduc(?:e|ir|eme)|traduzcas|planific(?:a|ar)|planifiques|propon(?:er|gas|me)?|revis(?:a|ar|es)|analiz(?:a|ar)|analices|mejor(?:a|ar|es)|corrig(?:e|ir)|corrijas|organiz(?:a|ar)|organices|optimiz(?:a|ar)|desarroll(?:a|ar)|monta(?:r|me)?|dame (?:un|una|unos|unas|ideas|\d+)|write|draft|prepare|make|create|generate|design|research|compare|summari[sz]e|translate|plan|propose|review|analy[sz]e|improve|organi[sz]e|optimi[sz]e|develop|outline|brainstorm|give me (?:a|an|some|ideas|\d+)|come up with)\b").is_match(t);
    let code_verb = re!(r"^(?:arregl(?:a|ar|es|ame)|fix|implement(?:a|ar|es)?|refactor(?:iza|izar|ices)?|program(?:a|ar|es)|cambi(?:a|ar|es)|anad(?:e|ir|as)|actualiz(?:a|ar)|actualices|quit(?:a|ar|es)|corrig(?:e|ir)|corrijas|migra|change|update|add|remove|rename|code|build|debug)\b").is_match(t);
    if code_verb {
        if let Some(p) = project.filter(|p| p.repo) {
            return Action::Delegate { request: raw.to_string(), project_id: Some(p.id.clone()), code: true, complexity: Complexity::High };
        }
    }
    if (verb && words >= 2) || (code_verb && words >= 3) {
        return Action::Delegate { request: raw.to_string(), project_id: project.map(|p| p.id.clone()), code: false, complexity: complexity(raw) };
    }
    ask()
}

fn addressed<'a>(folded: &str, cat: &'a Catalog) -> Option<(&'a Named, usize)> {
    cat.people.iter().find_map(|p| {
        let rest = folded.strip_prefix(Folded::new(&p.name).folded.as_str())?;
        let sep = rest.len() - rest.trim_start_matches([',', ':', ' ']).len();
        (sep > 0).then(|| (p, folded.len() - rest.len() + sep))
    })
}

/// The person the message speaks to by name, if any.
pub fn person_in<'a>(message: &str, cat: &'a Catalog) -> Option<&'a Named> {
    let f = Folded::new(message.trim());
    let start = re!(POLITE).find(&f.folded).map(|m| m.end()).unwrap_or(0);
    addressed(&f.folded[start..], cat).map(|a| a.0)
}

/// How much the task asks of a model. A rough guide for the host's bar, not a measurement.
pub fn complexity(text: &str) -> Complexity {
    let f = Folded::new(text);
    let t = &f.folded;
    let words = t.split_whitespace().count();
    if re!(r"\b(?:estrategia|strategy|arquitectura|architecture|propuesta|proposal|contrato|contract|caso de estudio|case study|plan de negocio|business plan|auditoria|audit|roadmap|presupuesto|investiga|research)\b").is_match(t) || words > 120 {
        Complexity::High
    } else if words <= 14 && re!(r"\b(?:resume|resumeme|summari[sz]e|traduce|translate|titulo|titulos|title|titles|nombre|nombres|names?|asunto|subject|hashtags?|lista|list)\b").is_match(t) {
        Complexity::Low
    } else {
        Complexity::Medium
    }
}

/// The one project the text names. None when nothing or more than one matches.
pub fn project_in<'a>(text: &str, cat: &'a Catalog) -> Option<&'a Named> {
    let t = Folded::new(text).folded;
    let named = |n: &str| {
        let n = Folded::new(n).folded;
        n.chars().count() >= 4 && word_find(&t, &n).is_some()
    };
    let hits: Vec<&Named> = cat.projects.iter().filter(|p| named(&p.name) || p.aliases.iter().any(|a| named(a))).collect();
    match hits.len() {
        1 => Some(hits[0]),
        // "Studio OS" and "Studio OS web": the longest name that matches wins if it contains the rest.
        n if n > 1 => {
            let best = hits.iter().max_by_key(|p| p.name.chars().count())?;
            let b = Folded::new(&best.name).folded;
            hits.iter().all(|p| b.contains(&Folded::new(&p.name).folded)).then_some(*best)
        }
        _ => None,
    }
}

fn word_find(hay: &str, needle: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    while let Some(i) = hay[from..].find(needle).map(|i| i + from) {
        let end = i + needle.len();
        let before = hay[..i].chars().next_back().map(|c| !c.is_alphanumeric()).unwrap_or(true);
        let after = hay[end..].chars().next().map(|c| !c.is_alphanumeric()).unwrap_or(true);
        if before && after {
            return Some((i, end));
        }
        from = end;
    }
    None
}

fn task(rest: &str, when: Option<&When>, cat: &Catalog, fallback: Action) -> Action {
    let mut title = rest.trim().to_string();
    if let Some(w) = when {
        title = w.remove_from(&title);
    }
    let project = project_in(&title, cat);
    if let Some(p) = project {
        // "in Marea: review the pitch"
        if let Some((head, tail)) = title.split_once(':') {
            let h = Folded::new(head).folded;
            if re!(r"^(?:en|para|in|for)\s").is_match(h.trim()) && project_in(head, cat).map(|x| &x.id) == Some(&p.id) && !tail.trim().is_empty() {
                title = tail.to_string();
            }
        }
        // "... en Cuentacolores" at the end is where it goes, not part of the title.
        for n in std::iter::once(&p.name).chain(p.aliases.iter()) {
            let f = Folded::new(&title);
            let n = Folded::new(n).folded;
            let re = Regex::new(&format!(r"[\s,]*\b(?:en|para|de|in|for|on)\s+(?:el proyecto\s+|the project\s+|project\s+)?{}[.! ]*$", regex::escape(&n))).unwrap();
            if let Some(m) = re.find(&f.folded) {
                if m.start() > 0 {
                    title = f.original(0, m.start());
                    break;
                }
            }
        }
    }
    let title = sentence(&title);
    if title.is_empty() {
        return fallback;
    }
    Action::CreateTask { title, project_id: project.map(|p| p.id.clone()), due: when.map(|w| w.date) }
}

fn title_without(f: &Folded, from: usize, w: &When) -> String {
    let t = w.remove_from(&f.original(from, f.folded.len()));
    let g = Folded::new(&t);
    let end = re!(r"[\s,]*\b(?:en|a|al|to|in|on)\s+(?:la |el |my |the )?(?:agenda|calendario|calendar)[.! ]*$").find(&g.folded).map(|m| m.start()).unwrap_or(g.folded.len());
    sentence(&g.original(0, end))
}

fn event_kind(t: &str) -> &'static str {
    if re!(r"\b(?:llam(?:ada|ar)|videollamada|call|reunion|meeting|zoom|meet)\b").is_match(t) {
        "call"
    } else if re!(r"\b(?:entreg(?:a|ar)|deadline|fecha limite|vence|deliver|due|submit|enviar|send)\b").is_match(t) {
        "deadline"
    } else if re!(r"\b(?:public(?:ar|a|acion)|publish|post|lanz(?:ar|amiento)|launch)\b").is_match(t) {
        "publish"
    } else {
        "milestone"
    }
}

fn client(rest: &str) -> Option<Action> {
    let email = re!(r"[^\s,;<>()]+@[^\s,;<>()]+\.[a-zA-Z]{2,}").find(rest).map(|m| m.as_str().to_string());
    let mut r = rest.to_string();
    if let Some(e) = &email {
        r = r.replace(e.as_str(), " ");
    }
    let f = Folded::new(r.trim());
    let noise = re!(r"[\s,]*\b(?:con (?:el )?(?:email|correo)|with (?:the )?email|(?:su )?(?:email|correo)(?: es| is)?)\b[\s:,]*$");
    let end = noise.find(&f.folded).map(|m| m.start()).unwrap_or(f.folded.len());
    let r = f.original(0, end);
    let f = Folded::new(&r);
    let (name, company) = match re!(r"\s*(?:,|\(|\s-\s|\b(?:de la empresa|de la tienda|del estudio|from the company|from|at)\b)\s*").find(&f.folded) {
        Some(m) if m.start() > 0 => (f.original(0, m.start()), Some(trim_punct(&f.original(m.end(), f.folded.len())))),
        _ => (r.clone(), None),
    };
    let name = trim_punct(&name);
    (!name.is_empty()).then(|| Action::CreateClient { name, company: company.filter(|c| !c.is_empty()), email })
}

fn take_path(rest: &str) -> (String, Option<String>) {
    let quoted = re!(r#"[\s,]*(?:\b(?:en|in|at|carpeta|folder)\s+)*["'“]((?:~|/)[^"'”]+)["'”]"#);
    let bare = re!(r"(?:^|[\s,])(?:(?:en|in|at|la|carpeta|folder)\s+)*((?:~/|/)\S+)");
    for r in [quoted, bare] {
        if let Some(c) = r.captures(rest) {
            let all = c.get(0).unwrap();
            return (format!("{}{}", &rest[..all.start()], &rest[all.end()..]), Some(c[1].trim_end_matches(['.', ',']).to_string()));
        }
    }
    (rest.to_string(), None)
}

/// "Marea en Game Lab" -> "Marea". The host picks the room from the whole sentence.
fn strip_room_tail(name: &str) -> String {
    let f = Folded::new(name);
    let end = re!(r"[\s,]*\b(?:en|in)\s+(?:la sala (?:de )?|the )?(?:game lab|video production|video|app factory|design(?: & research| and research)?|client services|clientes|clients|media(?: & social)?|redes|ai lab|juegos|diseno)(?: room)?$").find(&f.folded).map(|m| m.start()).unwrap_or(f.folded.len());
    trim_punct(&f.original(0, end))
}

fn trim_punct(s: &str) -> String {
    s.trim().trim_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | '"' | '\'' | '“' | '”' | '«' | '»' | '!' | '¡' | ')' | '(')).trim().to_string()
}

/// Tidy single line with a capital first letter.
fn sentence(s: &str) -> String {
    let s = trim_punct(&s.split_whitespace().collect::<Vec<_>>().join(" "));
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

#[cfg(test)]
mod tests;
