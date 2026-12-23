use crate::text::Folded;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// A date (and maybe a time) said in words, plus the words themselves so a title can drop them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct When {
    pub date: NaiveDate,
    /// HH:MM, 24 hours.
    pub time: Option<String>,
    #[serde(skip)]
    phrases: Vec<String>,
}

impl When {
    pub(crate) fn remove_from(&self, text: &str) -> String {
        let mut t = text.to_string();
        for p in &self.phrases {
            let f = Folded::new(&t);
            if let Some(i) = f.folded.find(p.as_str()) {
                t = format!("{} {}", f.original(0, i), f.original(i + p.len(), f.folded.len()));
            }
        }
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        // A connector left hanging where the date was.
        let f = Folded::new(&t);
        static R: OnceLock<Regex> = OnceLock::new();
        let r = R.get_or_init(|| Regex::new(r"[\s,]+(?:el|la|para|para el|a|al|on|by|for|en|de|at)\s*$").unwrap());
        match r.find(&f.folded) {
            Some(m) => f.original(0, m.start()),
            None => t,
        }
        .replace(" ,", ",")
    }
}

const MONTHS: [(&str, u32); 24] = [
    ("enero", 1), ("febrero", 2), ("marzo", 3), ("abril", 4), ("mayo", 5), ("junio", 6), ("julio", 7), ("agosto", 8), ("septiembre", 9), ("octubre", 10), ("noviembre", 11), ("diciembre", 12),
    ("january", 1), ("february", 2), ("march", 3), ("april", 4), ("may", 5), ("june", 6), ("july", 7), ("august", 8), ("september", 9), ("october", 10), ("november", 11), ("december", 12),
];

fn month(s: &str) -> Option<u32> {
    MONTHS.iter().find(|(n, _)| *n == s || (s.len() == 3 && n.starts_with(s))).map(|m| m.1)
}

fn weekday(s: &str) -> Option<Weekday> {
    Some(match s {
        "lunes" | "monday" => Weekday::Mon,
        "martes" | "tuesday" => Weekday::Tue,
        "miercoles" | "wednesday" => Weekday::Wed,
        "jueves" | "thursday" => Weekday::Thu,
        "viernes" | "friday" => Weekday::Fri,
        "sabado" | "saturday" => Weekday::Sat,
        "domingo" | "sunday" => Weekday::Sun,
        _ => return None,
    })
}

fn patterns() -> &'static Vec<(&'static str, Regex)> {
    static P: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    P.get_or_init(|| {
        let pre = r"(?:\b(?:para |antes del? |by |before |on )?(?:el |the |este |esta |this )?)";
        let mon = r"(enero|febrero|marzo|abril|mayo|junio|julio|agosto|septiembre|octubre|noviembre|diciembre|january|february|march|april|may|june|july|august|september|october|november|december|jan|feb|mar|apr|jun|jul|aug|sep|oct|nov|dec|ene|abr|ago|dic)";
        [
            ("iso", r"\b(?:el |on |by |para el )?(\d{4})-(\d{2})-(\d{2})\b".to_string()),
            ("slash", format!(r"{pre}(\d{{1,2}})/(\d{{1,2}})(?:/(\d{{2,4}}))?\b")),
            ("dmy", format!(r"{pre}(?:dia )?(\d{{1,2}})(?:st|nd|rd|th)?(?: de| of)? {mon}\b(?:(?: de| del|,)? (\d{{4}}))?")),
            ("mdy", format!(r"{pre}{mon} (\d{{1,2}})(?:st|nd|rd|th)?\b(?:,? (\d{{4}}))?")),
            ("after_tomorrow", r"\b(?:para )?pasado manana\b|\b(?:the )?day after tomorrow\b".to_string()),
            ("tomorrow", r"\b(?:para |de |by |for )?(?:manana|tomorrow)\b(?: por la (?:manana|tarde|noche)| (?:morning|afternoon|evening))?".to_string()),
            ("today", r"\b(?:para |for )?(?:hoy(?: mismo)?|today|tonight|esta (?:tarde|noche|manana))\b".to_string()),
            ("in_days", r"\b(?:en|dentro de|in) (\d{1,3}|un|una|a|dos|two|tres|three) (dias?|days?|semanas?|weeks?)\b".to_string()),
            ("next_week", r"\b(?:para |for )?(?:la )?(?:semana que viene|proxima semana)\b|\b(?:for )?next week\b".to_string()),
            ("weekday", format!(r"{pre}(?:next |proximo )?(lunes|martes|miercoles|jueves|viernes|sabado|domingo|monday|tuesday|wednesday|thursday|friday|saturday|sunday)\b(?: que viene| proximo)?(?: por la (?:manana|tarde|noche))?")),
            ("day", r"\b(?:para el|el|on the) (?:dia )?(\d{1,2})(?:st|nd|rd|th)?\b".to_string()),
        ]
        .into_iter()
        .map(|(k, p)| (k, Regex::new(&p).expect("valid pattern")))
        .collect()
    })
}

/// The first date found, read from `today`. Weekdays and bare days mean the next one to come.
pub fn parse_when(text: &str, today: NaiveDate) -> Option<When> {
    let t = Folded::new(text).folded;
    let mut found: Option<(NaiveDate, String)> = None;
    for (kind, r) in patterns() {
        let Some(c) = r.captures(&t) else { continue };
        let g = |i: usize| c.get(i).map(|m| m.as_str());
        let n = |i: usize| g(i).and_then(|s| s.parse::<u32>().ok());
        let next_year = |m: u32, d: u32, y: Option<u32>| -> Option<NaiveDate> {
            if let Some(y) = y {
                return NaiveDate::from_ymd_opt(if y < 100 { 2000 + y as i32 } else { y as i32 }, m, d);
            }
            let this = NaiveDate::from_ymd_opt(today.year(), m, d)?;
            if this < today { NaiveDate::from_ymd_opt(today.year() + 1, m, d) } else { Some(this) }
        };
        let date = match *kind {
            "iso" => NaiveDate::from_ymd_opt(n(1)? as i32, n(2)?, n(3)?),
            "slash" => next_year(n(2)?, n(1)?, n(3)),
            "dmy" => month(g(2)?).and_then(|m| next_year(m, n(1)?, n(3))),
            "mdy" => month(g(1)?).and_then(|m| next_year(m, n(2)?, n(3))),
            "after_tomorrow" => Some(today + Duration::days(2)),
            "tomorrow" => {
                // "por la mañana" alone is a time of day, not tomorrow.
                let s = c.get(0).unwrap().start();
                if t[..s].ends_with("por la ") || t[..s].ends_with("de la ") || t[..s].ends_with("esta ") { None } else { Some(today + Duration::days(1)) }
            }
            "today" => Some(today),
            "in_days" => {
                let k = match g(1)? { "un" | "una" | "a" => 1, "dos" | "two" => 2, "tres" | "three" => 3, s => s.parse::<i64>().ok()? };
                Some(today + Duration::days(if g(2)?.starts_with('d') { k } else { k * 7 }))
            }
            "next_week" => Some(today + Duration::days(7 - today.weekday().num_days_from_monday() as i64)),
            "weekday" => weekday(g(1)?).map(|w| {
                let diff = (w.num_days_from_monday() as i64 - today.weekday().num_days_from_monday() as i64 + 7) % 7;
                today + Duration::days(if diff == 0 { 7 } else { diff })
            }),
            "day" => {
                let d = n(1)?;
                let this = NaiveDate::from_ymd_opt(today.year(), today.month(), d).filter(|x| *x >= today);
                this.or_else(|| {
                    let (y, m) = if today.month() == 12 { (today.year() + 1, 1) } else { (today.year(), today.month() + 1) };
                    NaiveDate::from_ymd_opt(y, m, d)
                })
            }
            _ => None,
        };
        if let Some(d) = date {
            found = Some((d, c.get(0).unwrap().as_str().trim().to_string()));
            break;
        }
    }
    let (date, phrase) = found?;
    let mut phrases = vec![phrase];
    let mut time = None;
    static T: OnceLock<Regex> = OnceLock::new();
    let r = T.get_or_init(|| Regex::new(r"\b(?:a las? |at |sobre las? )(\d{1,2})(?:[:.h](\d{2}))?(?: y (media|cuarto))?\s?(am\b|pm\b|de la manana\b|de la tarde\b|de la noche\b|por la tarde\b|por la manana\b)?|\b(\d{1,2}):(\d{2})\b\s?(am\b|pm\b)?").unwrap());
    if let Some(c) = r.captures(&t) {
        let h = c.get(1).or(c.get(5)).and_then(|m| m.as_str().parse::<u32>().ok());
        let m = c.get(2).or(c.get(6)).and_then(|m| m.as_str().parse::<u32>().ok()).unwrap_or(match c.get(3).map(|m| m.as_str()) { Some("media") => 30, Some(_) => 15, None => 0 });
        let half = c.get(4).or(c.get(7)).map(|m| m.as_str()).unwrap_or("");
        if let Some(mut h) = h.filter(|h| *h < 24 && m < 60) {
            let late = half == "pm" || half.ends_with("tarde") || half.ends_with("noche") || ((t.contains("por la tarde") || t.contains("esta tarde") || t.contains("esta noche") || t.contains("tonight") || t.contains("afternoon")) && half.is_empty());
            if late && h < 12 {
                h += 12;
            }
            if half == "am" && h == 12 {
                h = 0;
            }
            time = Some(format!("{h:02}:{m:02}"));
            phrases.push(c.get(0).unwrap().as_str().trim().to_string());
        }
    }
    Some(When { date, time, phrases })
}
