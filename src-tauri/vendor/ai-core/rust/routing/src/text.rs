use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lang {
    Es,
    En,
}

/// Lower case without accents, one char out per char in, so positions can be mapped back.
pub fn fold(s: &str) -> String {
    s.chars()
        .map(|c| {
            let l = c.to_lowercase().next().unwrap_or(c);
            match l {
                'á' | 'à' | 'ä' | 'â' => 'a',
                'é' | 'è' | 'ë' | 'ê' => 'e',
                'í' | 'ì' | 'ï' | 'î' => 'i',
                'ó' | 'ò' | 'ö' | 'ô' => 'o',
                'ú' | 'ù' | 'ü' | 'û' => 'u',
                'ñ' => 'n',
                'ç' => 'c',
                '’' | '‘' => '\'',
                '\u{a0}' => ' ',
                o => o,
            }
        })
        .collect()
}

pub(crate) struct Folded {
    orig: Vec<char>,
    pub folded: String,
}

impl Folded {
    pub fn new(s: &str) -> Self {
        Folded { orig: s.chars().collect(), folded: fold(s) }
    }
    /// The original text for a byte range of the folded text.
    pub fn original(&self, a: usize, b: usize) -> String {
        let ca = self.folded[..a].chars().count();
        let cb = ca + self.folded[a..b].chars().count();
        self.orig[ca..cb].iter().collect()
    }
}

/// Spanish or English, by the small words. Used for the app's own replies.
pub fn language(text: &str) -> Lang {
    if text.chars().any(|c| "ñ¿¡áéíóúÁÉÍÓÚÑ".contains(c)) {
        return Lang::Es;
    }
    let t = fold(text);
    let count = |ws: &[&str]| t.split(|c: char| !c.is_alphanumeric()).filter(|w| ws.contains(w)).count();
    let es = count(&["el", "la", "los", "las", "un", "una", "de", "del", "que", "en", "para", "con", "por", "y", "crea", "haz", "pon", "anade", "tarea", "proyecto", "cliente", "escribe", "prepara", "manana", "hoy", "como", "mi", "hola", "arregla", "revisa", "apunta", "mas", "quiero", "deshaz", "deshazlo", "deshacer", "cancela", "cancelalo", "paralo", "corto", "corta", "descarta", "descartalo", "guardalo", "gusta", "perfecto", "recuerda", "recuerdame", "pendiente", "tengo", "modo", "se", "es"]);
    let en = count(&["the", "a", "an", "of", "to", "for", "with", "and", "in", "on", "is", "my", "create", "write", "add", "task", "project", "client", "make", "tomorrow", "today", "what", "please", "fix", "it", "shorter", "more"]);
    if es > en {
        Lang::Es
    } else {
        Lang::En
    }
}
