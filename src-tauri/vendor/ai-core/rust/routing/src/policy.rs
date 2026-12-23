use serde::{Deserialize, Serialize};

/// How the person wants the studio to spend: the same three modes in every app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Turbo,
    Economy,
    Quality,
}

impl Mode {
    pub fn parse(s: &str) -> Mode {
        match crate::fold(s).as_str() {
            "economy" | "economico" | "economia" => Mode::Economy,
            "quality" | "calidad" => Mode::Quality,
            _ => Mode::Turbo,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Turbo => "turbo",
            Mode::Economy => "economy",
            Mode::Quality => "quality",
        }
    }
}

pub struct ChatPolicy {
    pub mode: Mode,
    /// Client material: it never leaves the machine without a yes for that message.
    pub sensitive: bool,
}

/// The order in which models are tried for a chat answer. `local` are the host's own ranked models;
/// `allowed` are the accounts the person has already said yes to (Claude Code, Codex...).
/// Local first, because it is free and private. An allowed account steps in when local cannot
/// answer, or goes first in Quality. Never for client material, never in Economy.
pub fn chat_order(local: Vec<String>, allowed: Vec<String>, p: &ChatPolicy) -> Vec<String> {
    if p.sensitive || p.mode == Mode::Economy {
        return local;
    }
    if p.mode == Mode::Quality {
        allowed.into_iter().chain(local).collect()
    } else {
        // At most two local tries, so a failing small model does not keep the person waiting.
        local.into_iter().take(2).chain(allowed).collect()
    }
}
