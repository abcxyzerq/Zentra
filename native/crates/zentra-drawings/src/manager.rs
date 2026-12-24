//! Drawings of one symbol: order, selection, tool, history, templates.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::geometry::Magnet;
use crate::model::{Anchor, Document, Drawing, DrawingStyle};
use crate::project::View;
use crate::tools::{self, default_position, tool};

pub const HISTORY_LIMIT: usize = 100;

/// Preferences shared by all symbols.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// The default style of each tool.
    pub templates: BTreeMap<String, DrawingStyle>,
    /// Saved templates: tool, then name.
    pub named: BTreeMap<String, BTreeMap<String, DrawingStyle>>,
    /// Where the floating toolbar was last dropped.
    pub toolbar: Option<(f32, f32)>,
    pub favourites: Vec<String>,
    pub magnet: Magnet,
    pub keep_drawing: bool,
}

/// Drawings are kept bottom to top.
#[derive(Debug, Default)]
pub struct Manager {
    items: Vec<Drawing>,
    skipped: Vec<Value>,
    selected: Option<String>,
    /// Further selected drawings (Ctrl or Command click).
    extra: Vec<String>,
    /// Changes with anything that needs a repaint but is no finished edit.
    stamp: u64,
    tool: Option<&'static str>,
    undo: Vec<Vec<Drawing>>,
    redo: Vec<Vec<Drawing>>,
    pending: Option<Vec<Drawing>>,
    /// The default styles as they were when `pending` began.
    pending_defaults: BTreeMap<String, DrawingStyle>,
    next_id: u64,
    revision: u64,
    pub settings: Settings,
    /// Black or white, whichever reads on the chart: a new note keeps it for good.
    pub ink: Option<&'static str>,
}

fn id_number(id: &str) -> u64 {
    id.strip_prefix("dw-").and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// What a drawing hands to the next of its kind: neither its words nor where it shows.
fn look(style: &DrawingStyle) -> DrawingStyle {
    DrawingStyle { text: None, show_on: None, ..style.clone() }
}

impl Manager {
    pub fn all(&self) -> &[Drawing] {
        &self.items
    }
    pub fn get(&self, id: &str) -> Option<&Drawing> {
        self.items.iter().find(|d| d.id == id)
    }
    fn index(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|d| d.id == id)
    }
    /// Changes with every finished edit; drags in progress do not count.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn selected_id(&self) -> Option<&str> {
        self.selected.as_deref()
    }
    pub fn selected(&self) -> Option<&Drawing> {
        self.selected.as_deref().and_then(|id| self.get(id))
    }
    pub fn select(&mut self, id: Option<&str>) {
        self.selected = id.filter(|id| self.index(id).is_some()).map(str::to_string);
        self.extra.clear();
    }
    /// Every selected drawing, the main one first.
    pub fn selected_ids(&self) -> Vec<String> {
        self.selected.iter().chain(&self.extra).filter(|id| self.index(id).is_some()).cloned().collect()
    }
    /// Adds `id` to the selection, or takes it out.
    pub fn toggle_select(&mut self, id: &str) {
        if self.selected.as_deref() == Some(id) {
            self.selected = (!self.extra.is_empty()).then(|| self.extra.remove(0));
        } else if let Some(i) = self.extra.iter().position(|e| e == id) {
            self.extra.remove(i);
        } else if self.selected.is_none() {
            self.select(Some(id));
        } else if self.index(id).is_some() {
            self.extra.push(id.to_string());
        }
    }
    /// Selects exactly `ids`, the first as the main one.
    pub fn select_all(&mut self, ids: &[String]) {
        self.select(ids.first().map(String::as_str));
        self.extra = ids.iter().skip(1).filter(|id| self.index(id).is_some()).cloned().collect();
    }
    /// Copies on top, unlocked and selected, as one step.
    pub fn paste(&mut self, sources: &[Drawing]) {
        let mut ids = Vec::new();
        let mut copies = Vec::new();
        for source in sources {
            let mut copy = source.clone();
            copy.id = self.allocate_id();
            copy.locked = false;
            ids.push(copy.id.clone());
            copies.push(copy);
        }
        self.step(|m| m.items.extend(copies));
        self.select_all(&ids);
    }
    pub fn stamp(&self) -> u64 {
        self.stamp
    }
    /// A change for looking only (a hovered template): no history, not saved.
    pub fn peek(&mut self, id: &str, f: impl FnOnce(&mut Drawing)) {
        let Some(i) = self.index(id) else { return };
        f(&mut self.items[i]);
        self.stamp += 1;
    }
    /// Several edits as one undo step.
    pub fn edit_all(&mut self, ids: &[String], mut f: impl FnMut(&mut Drawing)) {
        self.stamp += 1;
        let mut restyled = None;
        self.step(|m| {
            for d in m.items.iter_mut().filter(|d| ids.contains(&d.id)) {
                let before = d.style.clone();
                f(d);
                if look(&before) != look(&d.style) {
                    restyled = Some(d.id.clone());
                }
            }
        });
        if let Some(id) = restyled {
            self.save_default(&id);
        }
    }
    pub fn remove_all(&mut self, ids: &[String]) {
        self.step(|m| m.items.retain(|d| !ids.contains(&d.id)));
        self.drop_stale_selection();
    }
    pub fn save_template(&mut self, id: &str, name: &str) {
        let Some(d) = self.get(id) else { return };
        let (tool, style) = (d.tool.clone(), DrawingStyle { text: None, ..d.style.clone() });
        self.settings.named.entry(tool).or_default().insert(name.to_string(), style);
    }
    pub fn delete_template(&mut self, tool: &str, name: &str) {
        if let Some(list) = self.settings.named.get_mut(tool) {
            list.remove(name);
        }
    }
    pub fn tool(&self) -> Option<&'static str> {
        self.tool
    }
    pub fn set_tool(&mut self, id: Option<&str>) {
        self.tool = id.and_then(tool).map(|t| t.id);
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn push_history(&mut self, before: Vec<Drawing>) {
        self.undo.push(before);
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Runs one user action; it becomes one undo step if anything changed.
    fn step<R>(&mut self, f: impl FnOnce(&mut Manager) -> R) -> R {
        if self.pending.is_some() {
            return f(self);
        }
        let before = self.items.clone();
        let out = f(self);
        if before != self.items {
            self.push_history(before);
            self.revision += 1;
        }
        out
    }

    pub fn begin(&mut self) {
        if self.pending.is_none() {
            self.pending = Some(self.items.clone());
            self.pending_defaults.clone_from(&self.settings.templates);
        }
    }
    pub fn commit(&mut self) {
        if let Some(before) = self.pending.take()
            && before != self.items
        {
            self.push_history(before);
            self.revision += 1;
        }
    }
    pub fn cancel(&mut self) {
        if let Some(before) = self.pending.take() {
            self.items = before;
            self.settings.templates = std::mem::take(&mut self.pending_defaults);
            self.stamp += 1;
            self.drop_stale_selection();
        }
    }
    fn drop_stale_selection(&mut self) {
        if self.selected.as_deref().is_some_and(|id| self.index(id).is_none()) {
            self.selected = None;
        }
        let items = &self.items;
        self.extra.retain(|id| items.iter().any(|d| d.id == *id));
    }

    fn allocate_id(&mut self) -> String {
        loop {
            self.next_id += 1;
            let id = format!("dw-{}", self.next_id);
            if self.index(&id).is_none() {
                return id;
            }
        }
    }

    /// Adds `d` on top with the tool's default and template style under its own.
    /// `view` completes a position given by its entry only.
    pub fn add(&mut self, mut d: Drawing, view: Option<&View>) -> Option<String> {
        if !d.id.is_empty() && self.index(&d.id).is_some() {
            return None;
        }
        if d.anchors.is_empty() || d.anchors.iter().any(|a| !a.price.is_finite()) {
            return None;
        }
        if let Some(t) = tool(&d.tool) {
            if let (true, 1, Some(v)) = (matches!(t.id, "position" | "shortposition"), d.anchors.len(), view) {
                d.anchors = default_position(v, d.anchors[0], t.id == "position");
            }
            if d.anchors.len() < t.min_anchors() {
                return None;
            }
        }
        let mut style = tools::default_style(&d.tool);
        if let Some(template) = self.settings.templates.get(&d.tool) {
            style = style.merged(&DrawingStyle { text: None, ..template.clone() });
        }
        d.style = style.merged(&d.style);
        if d.style.text_color.is_none() && matches!(d.tool.as_str(), "text" | "callout" | "note" | "price-note" | "comment" | "signpost") {
            d.style.text_color = self.ink.map(str::to_string);
        }
        if d.id.is_empty() {
            d.id = self.allocate_id();
        } else {
            self.next_id = self.next_id.max(id_number(&d.id));
        }
        let id = d.id.clone();
        self.step(|m| m.put(d));
        Some(id)
    }

    /// On top of its own side of the candles.
    fn put(&mut self, d: Drawing) {
        let at = if d.over() { self.items.len() } else { self.items.partition_point(|o| !o.over()) };
        self.items.insert(at, d);
    }

    /// Copy of `id` on top, unlocked, with new anchors.
    pub fn duplicate(&mut self, id: &str, anchors: Vec<Anchor>) -> Option<String> {
        let mut copy = self.get(id)?.clone();
        copy.id = self.allocate_id();
        copy.anchors = anchors;
        copy.locked = false;
        let new_id = copy.id.clone();
        self.step(|m| m.put(copy));
        self.select(Some(&new_id));
        Some(new_id)
    }

    pub fn edit(&mut self, id: &str, f: impl FnOnce(&mut Drawing)) {
        let mut f = Some(f);
        self.edit_all(&[id.to_string()], |d| {
            if let Some(f) = f.take() {
                f(d);
            }
        });
    }

    /// Change without a history step: the rest of a creation or a running drag.
    pub fn amend(&mut self, id: &str, f: impl FnOnce(&mut Drawing)) {
        let Some(i) = self.index(id) else { return };
        f(&mut self.items[i]);
        if self.pending.is_none() {
            self.revision += 1;
        }
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let Some(i) = self.index(id) else { return false };
        self.step(|m| m.items.remove(i));
        self.drop_stale_selection();
        true
    }

    /// Removes a just created drawing as if it had never been added.
    pub fn discard_new(&mut self, id: &str) {
        let Some(i) = self.index(id) else { return };
        self.items.remove(i);
        if self.undo.last().is_some_and(|before| *before == self.items) {
            self.undo.pop();
        }
        self.revision += 1;
        self.drop_stale_selection();
    }

    pub fn clear(&mut self) {
        self.step(|m| m.items.clear());
        self.drop_stale_selection();
    }

    /// Locks all drawings, or unlocks them when all are locked.
    pub fn toggle_lock_all(&mut self) {
        let lock = !self.items.iter().all(|d| d.locked);
        self.step(|m| m.items.iter_mut().for_each(|d| d.locked = lock));
    }
    pub fn toggle_hide_all(&mut self) {
        let show = self.items.iter().all(|d| !d.visible);
        self.step(|m| m.items.iter_mut().for_each(|d| d.visible = show));
    }

    pub fn bring_to_front(&mut self, id: &str) {
        let Some(i) = self.index(id) else { return };
        self.step(|m| {
            let mut d = m.items.remove(i);
            d.over = Some(true);
            m.items.push(d);
        });
    }
    pub fn send_to_back(&mut self, id: &str) {
        let Some(i) = self.index(id) else { return };
        self.step(|m| {
            let mut d = m.items.remove(i);
            d.over = Some(false);
            m.items.insert(0, d);
        });
    }

    pub fn undo(&mut self) -> bool {
        self.cancel();
        let Some(prev) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.items, prev));
        self.revision += 1;
        self.drop_stale_selection();
        true
    }
    pub fn redo(&mut self) -> bool {
        self.cancel();
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.items, next));
        self.revision += 1;
        self.drop_stale_selection();
        true
    }

    /// The next drawing of this kind starts as this one looks. The built-in look is not kept,
    /// so that a later change of it still arrives.
    fn save_default(&mut self, id: &str) {
        let Some(d) = self.get(id) else { return };
        let (tool, mut style) = (d.tool.clone(), look(&d.style));
        // The ink of the ground was not chosen: another theme needs another one.
        if style.text_color.as_deref() == self.ink {
            style.text_color = None;
        }
        if style == look(&tools::default_style(&tool)) {
            self.settings.templates.remove(&tool);
        } else {
            self.settings.templates.insert(tool, style);
        }
    }
    pub fn toggle_favourite(&mut self, tool: &str) -> bool {
        let f = &mut self.settings.favourites;
        match f.iter().position(|t| t == tool) {
            Some(i) => {
                f.remove(i);
                false
            }
            None => {
                f.push(tool.to_string());
                true
            }
        }
    }

    /// Replaces all drawings and empties history, selection and drag.
    pub fn load(&mut self, document: &Value) -> Result<(), String> {
        let doc: Document = serde_json::from_value(document.clone()).map_err(|e| e.to_string())?;
        if doc.version != 1 {
            return Err(format!("unsupported drawing version {}", doc.version));
        }
        self.reset();
        for raw in doc.drawings {
            self.next_id = self.next_id.max(raw.get("id").and_then(Value::as_str).map_or(0, id_number));
            match serde_json::from_value::<Drawing>(raw.clone()) {
                Ok(d) if !d.id.is_empty() && !d.tool.is_empty() && self.index(&d.id).is_none() => self.items.push(d),
                _ => self.skipped.push(raw),
            }
        }
        self.items.sort_by(|a, b| a.over().cmp(&b.over()).then(a.z_order.total_cmp(&b.z_order)));
        Ok(())
    }

    /// Empties everything that belongs to the current symbol.
    pub fn reset(&mut self) {
        self.items.clear();
        self.skipped.clear();
        self.selected = None;
        self.extra.clear();
        self.undo.clear();
        self.redo.clear();
        self.pending = None;
        self.revision += 1;
    }

    pub fn document(&self) -> Value {
        // A drag in progress is not saved.
        let items = self.pending.as_ref().unwrap_or(&self.items);
        let mut out: Vec<Value> = items
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                let mut v = serde_json::to_value(d).ok()?;
                v["zOrder"] = json!(i + 1);
                Some(v)
            })
            .collect();
        out.extend(self.skipped.iter().cloned());
        json!({ "version": 1, "drawings": out })
    }
}
