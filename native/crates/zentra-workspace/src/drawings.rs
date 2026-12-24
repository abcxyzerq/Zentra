//! Drawings belong to their symbol. A drawing is an opaque JSON object with a string `id`.

use std::collections::{BTreeMap, HashSet};

use serde_json::{Value, json};

/// How many fingerprints a symbol keeps: the oldest go first.
pub const SEEN_MAX: usize = 2000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SymbolDrawings {
    pub drawings: Vec<Value>,
    /// Every drawing this symbol ever held, so an old tab cannot bring a removed one back.
    pub seen: Vec<String>,
}

fn id_of(d: &Value) -> Option<&str> {
    d.get("id").and_then(Value::as_str)
}

/// The drawings of a `{version, drawings}` document or a bare array.
pub fn list(v: Option<&Value>) -> Vec<Value> {
    let a = v.and_then(|v| v.get("drawings").unwrap_or(v).as_array());
    a.into_iter().flatten().filter(|d| id_of(d).is_some()).cloned().collect()
}

/// A short hash of a drawing's whole content (FNV-1a over UTF-16, base 36).
pub fn fingerprint(d: &Value) -> String {
    let mut h: u32 = 2_166_136_261;
    for unit in d.to_string().encode_utf16() {
        h = (h ^ u32::from(unit)).wrapping_mul(16_777_619);
    }
    let mut out = Vec::new();
    loop {
        out.push(char::from_digit(h % 36, 36).unwrap_or('0'));
        h /= 36;
        if h == 0 {
            break;
        }
    }
    out.iter().rev().collect()
}

pub fn remember(seen: &[String], drawings: &[Value]) -> Vec<String> {
    let mut set = HashSet::new();
    let mut out: Vec<String> = seen.iter().cloned().chain(drawings.iter().map(fingerprint)).filter(|f| set.insert(f.clone())).collect();
    out.drain(..out.len().saturating_sub(SEEN_MAX));
    out
}

/// The stored file of a symbol, or `None` when it has none or it cannot be read.
pub fn read(raw: Option<&str>) -> Option<SymbolDrawings> {
    let v: Value = serde_json::from_str(raw?).ok()?;
    v.get("drawings")?.as_array()?;
    let drawings = list(Some(&v));
    let seen: Vec<String> = v.get("seen").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    Some(SymbolDrawings { seen: remember(&seen, &drawings), drawings })
}

pub fn write(file: &SymbolDrawings) -> String {
    json!({ "drawings": file.drawings, "seen": file.seen }).to_string()
}

fn dw(id: &str) -> u64 {
    id.strip_prefix("dw-").and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// `file` with the drawings of `own` it never held. A taken id gets the next free `dw-N`.
pub fn merge(file: Option<SymbolDrawings>, own: &[Value]) -> SymbolDrawings {
    let Some(file) = file else {
        return SymbolDrawings { drawings: own.to_vec(), seen: remember(&[], own) };
    };
    let seen: HashSet<&String> = file.seen.iter().collect();
    let extra: Vec<Value> = own.iter().filter(|d| !seen.contains(&fingerprint(d))).cloned().collect();
    if extra.is_empty() {
        return file;
    }
    let mut ids: HashSet<String> = file.drawings.iter().filter_map(id_of).map(str::to_string).collect();
    let mut next = ids.iter().map(|i| dw(i)).chain(extra.iter().filter_map(id_of).map(dw)).max().unwrap_or(0);
    let mut joined = Vec::new();
    for mut d in extra.clone() {
        let id = id_of(&d).unwrap_or_default().to_string();
        if !ids.insert(id) {
            next = next.saturating_add(1);
            let id = format!("dw-{next}");
            ids.insert(id.clone());
            d["id"] = json!(id);
        }
        joined.push(d);
    }
    let all: Vec<Value> = extra.into_iter().chain(joined.iter().cloned()).collect();
    let seen = remember(&file.seen, &all);
    let mut drawings = file.drawings;
    drawings.extend(joined);
    SymbolDrawings { drawings, seen }
}

/// The file a symbol's drawings live in, with every character outside the file-name set escaped.
pub fn file_key(symbol: &str) -> String {
    let mut out = String::from("vela-desktop-drawings-");
    for b in symbol.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'.' {
            out.push(b as char);
        } else {
            out.push_str(&format!("_{b:02X}"));
        }
    }
    out
}

/// The open symbols. The caller reads a symbol's file once and writes it when told it changed.
#[derive(Debug, Clone, Default)]
pub struct Store {
    files: BTreeMap<String, SymbolDrawings>,
}

impl Store {
    pub fn is_open(&self, symbol: &str) -> bool {
        self.files.contains_key(symbol)
    }

    pub fn get(&self, symbol: &str) -> Option<&SymbolDrawings> {
        self.files.get(symbol)
    }

    /// A chart shows `symbol`: `raw` is its file (used the first time), `own` the drawings the
    /// chart carried. Returns true when the file has to be written.
    pub fn open(&mut self, symbol: &str, raw: Option<&str>, own: &[Value]) -> bool {
        let before = self.files.get(symbol).cloned().or_else(|| read(raw));
        let merged = merge(before.clone(), own);
        let changed = before.as_ref() != Some(&merged) && !merged.drawings.is_empty();
        self.files.insert(symbol.to_string(), merged);
        changed
    }

    /// An edit on a chart of `symbol`: every chart on it now shows `drawings`.
    pub fn edit(&mut self, symbol: &str, drawings: Vec<Value>) -> bool {
        let file = self.files.entry(symbol.to_string()).or_default();
        if file.drawings == drawings {
            return false;
        }
        file.seen = remember(&file.seen, &drawings);
        file.drawings = drawings;
        true
    }
}
