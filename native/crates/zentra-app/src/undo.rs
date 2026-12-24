//! Adding and removing indicators and scripts goes into the chart's undo history.

use serde_json::Value;

use super::cell::{Cell, Undo};

type Entries = Vec<(usize, Value)>;

/// The entries of `a` that `b` lacks, matched by id, with their places in `a`.
fn missing(a: &[Value], b: &[Value]) -> Entries {
    let mut left: Vec<&Value> = b.iter().map(|e| &e["id"]).collect();
    a.iter()
        .enumerate()
        .filter(|(_, e)| match left.iter().position(|id| **id == e["id"]) {
            Some(at) => {
                left.swap_remove(at);
                false
            }
            None => true,
        })
        .map(|(i, e)| (i, e.clone()))
        .collect()
}

/// Call before `list` replaces the chart's stored indicator list.
pub fn record(cell: &mut Cell, list: &Value) {
    let before = cell.indicators.as_ref().and_then(Value::as_array).cloned().unwrap_or_default();
    let after = list.as_array().cloned().unwrap_or_default();
    let (added, removed) = (missing(&after, &before), missing(&before, &after));
    // Where each entry's pane is, by its place: a move changes only this.
    let places = |list: &[Value]| list.iter().map(|e| e["pane"].clone()).collect::<Vec<_>>();
    let panes = [places(&before), places(&after)];
    if added.is_empty() && removed.is_empty() && panes[0] == panes[1] {
        return;
    }
    cell.redo.clear();
    cell.undo.push(Undo::Indicators { added, removed, panes });
    if cell.undo.len() > zentra_drawings::manager::HISTORY_LIMIT {
        cell.undo.remove(0);
    }
}

/// `list` with one history entry taken back (`back`) or done again.
pub fn indicators(list: Value, added: &Entries, removed: &Entries, panes: &[Vec<Value>; 2], back: bool) -> Value {
    let (take, put) = if back { (added, removed) } else { (removed, added) };
    let mut out = list.as_array().cloned().unwrap_or_default();
    for (at, entry) in take.iter().rev() {
        let same = |e: &Value| e["id"] == entry["id"];
        let found = if out.get(*at).is_some_and(same) { Some(*at) } else { out.iter().rposition(same) };
        if let Some(i) = found {
            out.remove(i);
        }
    }
    for (at, entry) in put {
        out.insert((*at).min(out.len()), entry.clone());
    }
    for (entry, pane) in out.iter_mut().zip(&panes[usize::from(!back)]) {
        match entry.as_object_mut() {
            Some(e) if pane.is_null() => {
                e.remove("pane");
            }
            Some(e) => {
                e.insert("pane".into(), pane.clone());
            }
            None => {}
        }
    }
    Value::Array(out)
}
