//! Message files per language, English as the fallback.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const LANGUAGES: [(&str, &str); 2] = [("en", "English"), ("vi", "Tiếng Việt")];
pub const FILES: [&str; 2] = [include_str!("../locales/en.json"), include_str!("../locales/vi.json")];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

pub fn set_language(id: &str) {
    CURRENT.store(LANGUAGES.iter().position(|l| l.0 == id).unwrap_or(0), Ordering::Relaxed);
}

fn tables() -> &'static [HashMap<String, &'static str>; 2] {
    static TABLES: OnceLock<[HashMap<String, &'static str>; 2]> = OnceLock::new();
    TABLES.get_or_init(|| {
        FILES.map(|file| {
            let map: HashMap<String, String> = serde_json::from_str(file).unwrap_or_default();
            map.into_iter().map(|(k, v)| (k, &*v.leak())).collect()
        })
    })
}

/// The current language's text of message `id`, if it has one.
pub fn translated(id: &str) -> Option<&'static str> {
    tables()[CURRENT.load(Ordering::Relaxed)].get(id).copied()
}

/// A refusal of the gate, a guard or the ticket in the current language; other texts, such as
/// the broker's, as they are.
pub fn reason(text: &str) -> String {
    let Some((id, values)) = zentra_trading::reasons::code(text) else { return text.to_string() };
    let Some(template) = translated(id) else { return text.to_string() };
    let mut out = String::new();
    let mut values = values.into_iter();
    for (i, piece) in template.split("{}").enumerate() {
        if i > 0 {
            out.push_str(match values.next().unwrap_or_default() {
                "buy" => msg("reason.side.buy", "buy"),
                "sell" => msg("reason.side.sell", "sell"),
                value => value,
            });
        }
        out.push_str(piece);
    }
    out
}

/// The text of message `id` in the current language, else `default_en`.
pub fn msg(id: &str, default_en: &'static str) -> &'static str {
    translated(id).unwrap_or(default_en)
}
