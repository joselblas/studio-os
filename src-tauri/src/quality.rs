//! Output quality enforcement shared by chat and executions. Deterministic checks only:
//! nothing here asks a model to grade a model.

use serde_json::{json, Value};
use std::collections::HashSet;

fn is_emoji(c: char) -> bool {
    let u = c as u32;
    (0x1F300..=0x1FAFF).contains(&u) || (0x2600..=0x27BF).contains(&u) || (0x1F000..=0x1F2FF).contains(&u) || u == 0xFE0F || u == 0x200D || (0x2B00..=0x2BFF).contains(&u)
}

/// House style: no emoji, no em dashes. Returns the cleaned text and what was changed.
pub fn clean(text: &str) -> (String, Vec<String>) {
    let mut notes = vec![];
    let emoji = text.chars().filter(|c| is_emoji(*c)).count();
    let mut t: String = text.chars().filter(|c| !is_emoji(*c)).collect();
    if emoji > 0 {
        notes.push(format!("removed {emoji} emoji characters"));
        // headings left with a dangling space after the marker
        t = t
            .lines()
            .map(|l| {
                let l = l.trim_end();
                let hashes = l.chars().take_while(|c| *c == '#').count();
                if hashes > 0 && l[hashes..].starts_with(' ') { format!("{} {}", &l[..hashes], l[hashes..].trim_start()) } else { l.to_string() }
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    let dashes = t.matches('\u{2014}').count();
    if dashes > 0 {
        t = t.replace(" \u{2014} ", ", ").replace('\u{2014}', ",");
        notes.push(format!("replaced {dashes} em dashes"));
    }
    (t, notes)
}

/// Heuristic for a cut-off answer: unclosed code fence, or the last line stops mid-sentence.
pub fn looks_truncated(text: &str) -> Option<String> {
    let t = text.trim_end();
    if t.is_empty() {
        return Some("empty".into());
    }
    if t.matches("```").count() % 2 == 1 {
        return Some("an unclosed code block".into());
    }
    let last = t.lines().last().unwrap_or("").trim();
    let ends_ok = last.ends_with(['.', '!', '?', ':', ')', '|', '`', '*', '"', ']', '}', '>']) || last.starts_with(['-', '*', '|', '#', '>']) || last.chars().last().map(|c| c.is_ascii_digit()).unwrap_or(false);
    let long_open = !ends_ok && last.chars().count() > 40 && !last.starts_with('#');
    if long_open {
        return Some("the last sentence has no ending".into());
    }
    None
}

/// Required `## ` headings for a structured deliverable. Returns the missing ones.
pub fn missing_sections(text: &str, required: &[&str]) -> Vec<String> {
    let heads: Vec<String> = text.lines().filter(|l| l.trim_start().starts_with('#')).map(|l| l.trim_start_matches(|c| c == '#' || c == ' ').trim().to_lowercase()).collect();
    // An entry can list alternatives ("Summary|Resumen") for deliverables written in another language.
    required.iter().filter(|r| !r.split('|').any(|alt| heads.iter().any(|h| h.contains(&alt.trim().to_lowercase())))).map(|r| r.split('|').next().unwrap_or(r).to_string()).collect()
}

fn numbers(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut HashSet<String>| {
        let n: String = cur.trim_matches(|c| c == '.' || c == ',').to_string();
        if n.chars().filter(|c| c.is_ascii_digit()).count() >= 2 {
            out.insert(n.replace(['.', ','], ""));
        }
        cur.clear();
    };
    for c in text.chars() {
        if c.is_ascii_digit() || ((c == '.' || c == ',') && !cur.is_empty()) {
            cur.push(c);
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Numbers (two digits or more) that the deliverable states but the source material never contains.
pub fn unsupported_numbers(deliverable: &str, source: &str) -> Vec<String> {
    let src = numbers(source);
    let mut v: Vec<String> = numbers(deliverable).into_iter().filter(|n| !src.contains(n)).collect();
    v.sort();
    v
}

/// Statuses must stay distinct. A deliverable that calls something "done" or "implemented" without
/// the source saying so is flagged for the reviewer, not rewritten.
pub fn status_words(text: &str) -> Vec<String> {
    let l = text.to_lowercase();
    ["implemented", "tested", "approved", "verified"].iter().filter(|w| l.contains(**w)).map(|w| w.to_string()).collect()
}

/// Lines that advise an action Studio OS never takes on its own. They are flagged for the reviewer.
pub fn boundary_flags(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| { let l = l.to_lowercase(); l.contains("git push") || l.contains("commit the") || l.contains("commit these") || l.contains("optionally, commit") || l.contains("push to ") || l.contains("deploy to") || l.contains("send the email") || l.contains("send it to") })
        .map(|l| l.trim().chars().take(140).collect())
        .collect()
}

pub fn report(text: &str, required: &[&str], source: &str) -> Value {
    let (_, cleaned) = clean(text);
    let trunc = looks_truncated(text);
    let missing = missing_sections(text, required);
    let unsupported = unsupported_numbers(text, source);
    let ok = trunc.is_none() && missing.is_empty();
    json!({
        "ok": ok,
        "style_fixed": cleaned,
        "truncated": trunc,
        "missing_sections": missing,
        "unsupported_numbers": unsupported.iter().take(20).collect::<Vec<_>>(),
        "unsupported_count": unsupported.len(),
        "boundary_flags": boundary_flags(text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_is_enforced() {
        let (t, n) = clean("## \u{1F680} Plan\nUna cosa \u{2014} otra \u{2705}");
        assert!(!t.contains('\u{1F680}') && !t.contains('\u{2014}') && !t.contains('\u{2705}'));
        assert!(t.starts_with("## Plan"));
        assert_eq!(n.len(), 2);
        assert!(clean("plain text, nothing to fix.").1.is_empty());
    }

    #[test]
    fn truncation_detection() {
        assert!(looks_truncated("Intro.\n```js\nlet a = 1;").is_some());
        assert!(looks_truncated("This sentence just stops in the middle of the explanation of the thing").is_some());
        assert!(looks_truncated("Complete answer.").is_none());
        assert!(looks_truncated("- item one\n- item two without period").is_none());
    }

    #[test]
    fn sections_and_numbers() {
        assert_eq!(missing_sections("## Summary\ntext\n## Risks\n", &["summary", "next step"]), vec!["next step"]);
        assert!(missing_sections("## Resumen\n## Hallazgos\n", &["Summary|Resumen", "Findings|Hallazgos"]).is_empty());
        let bad = unsupported_numbers("Traffic grew 45% to 1.280 sessions", "Sessions: 1.280. Growth 12%");
        assert_eq!(bad, vec!["45"]);
    }
}
