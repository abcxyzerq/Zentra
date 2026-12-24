//! Commands, their default keys, the user's changes and conflicts. A chord is written
//! `ctrl+alt+shift+key`; `mod` in a default means Ctrl.

use std::collections::BTreeMap;

pub struct Command {
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub keys: &'static [&'static str],
    /// Only answers while the tab's replay is open.
    pub needs_replay: bool,
}

const fn cmd(id: &'static str, label: &'static str, category: &'static str, keys: &'static [&'static str], needs_replay: bool) -> Command {
    Command { id, label, category, keys, needs_replay }
}

pub const COMMANDS: [Command; 31] = [
    cmd("desktop.screenshot", "Save a picture of the layout", "Chart", &["ctrl+alt+s"], false),
    cmd("desktop.view.reset", "Reset view (all history)", "Chart", &["alt+r"], false),
    cmd("desktop.view.log", "Toggle logarithmic scale", "Chart", &["alt+l"], false),
    cmd("desktop.view.percent", "Toggle percent scale", "Chart", &["alt+p"], false),
    cmd("desktop.view.zoom_in", "Zoom in", "Chart", &["ctrl+arrowup"], false),
    cmd("desktop.view.zoom_out", "Zoom out", "Chart", &["ctrl+arrowdown"], false),
    cmd("desktop.view.pan_left", "Pan toward history", "Chart", &["ctrl+arrowleft"], false),
    cmd("desktop.view.pan_right", "Pan toward now", "Chart", &["ctrl+arrowright"], false),
    cmd("desktop.drawing.trendline", "Arm the trend line tool", "Drawings", &["alt+t"], false),
    cmd("desktop.drawing.hline", "Horizontal line at the pointer", "Drawings", &["alt+h"], false),
    cmd("desktop.drawing.vline", "Vertical line at the pointer", "Drawings", &["alt+v"], false),
    cmd("desktop.drawing.fib", "Arm the Fibonacci tool", "Drawings", &["alt+f"], false),
    cmd("desktop.drawing.rect", "Arm the rectangle tool", "Drawings", &["alt+b"], false),
    cmd("desktop.drawing.duplicate", "Copy the selected drawing in place", "Drawings", &["mod+d"], false),
    cmd("desktop.drawing.delete", "Delete the selected drawing", "Drawings", &["delete", "backspace"], false),
    cmd("desktop.edit.undo", "Undo (active chart)", "Edit", &["mod+z"], false),
    cmd("desktop.edit.redo", "Redo (active chart)", "Edit", &["mod+y", "mod+shift+z"], false),
    cmd("desktop.indicators.open", "Open the indicator picker", "Indicators", &["/"], false),
    cmd("desktop.help.shortcuts", "Show this shortcuts panel", "Help", &["?"], false),
    cmd("desktop.tabs.new", "New tab", "Tabs", &["mod+t"], false),
    cmd("desktop.tabs.close", "Close tab", "Tabs", &["mod+w"], false),
    cmd("desktop.tabs.next", "Next tab", "Tabs", &["ctrl+tab", "ctrl+pagedown"], false),
    cmd("desktop.tabs.previous", "Previous tab", "Tabs", &["ctrl+shift+tab", "ctrl+pageup"], false),
    cmd("desktop.replay.toggle", "Open or close replay", "Replay", &["alt+shift+r"], false),
    cmd("desktop.replay.play", "Play or pause", "Replay", &["alt+1", "shift+arrowdown"], true),
    cmd("desktop.replay.step", "Forward one update", "Replay", &["ctrl+space", "shift+arrowright"], true),
    cmd("desktop.replay.select", "Select bar", "Replay", &["alt+2"], true),
    cmd("desktop.replay.faster", "Faster", "Replay", &["alt+arrowup"], true),
    cmd("desktop.replay.slower", "Slower", "Replay", &["alt+arrowdown"], true),
    cmd("desktop.trade.buy", "Show or hide the buy lines", "Trading", &["alt+shift+b"], false),
    cmd("desktop.trade.sell", "Show or hide the sell lines", "Trading", &["alt+shift+s"], false),
];

/// The chord of a keystroke, or `None` for a modifier pressed alone.
pub fn chord_of(key: &str, ctrl: bool, alt: bool, shift: bool) -> Option<String> {
    let key = match key {
        " " => "space".to_string(),
        k => k.to_lowercase(),
    };
    if key.is_empty() || ["alt", "control", "ctrl", "shift", "meta", "altgraph"].contains(&key.as_str()) {
        return None;
    }
    // A sign such as `?` is what the keys typed: the Shift that made it is not part of the chord.
    let shift = shift && !(key.len() == 1 && key.bytes().all(|b| b.is_ascii_punctuation()));
    let mut out = String::new();
    for (on, name) in [(ctrl, "ctrl+"), (alt, "alt+"), (shift, "shift+")] {
        if on {
            out.push_str(name);
        }
    }
    out.push_str(&key);
    Some(out)
}

fn normalize(chord: &str) -> String {
    let chord = chord.to_lowercase();
    let (mods, key) = chord.rsplit_once('+').unwrap_or(("", &chord));
    let has = |m: &[&str]| mods.split('+').any(|x| m.contains(&x));
    chord_of(key, has(&["ctrl", "mod"]), has(&["alt"]), has(&["shift"])).unwrap_or_default()
}

/// The keys the user set per command id (empty for none); a command absent keeps its default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shortcuts {
    rebinds: BTreeMap<String, Vec<String>>,
}

impl Shortcuts {
    /// Reads the saved `{id: [chord]}` object; bad entries are skipped.
    pub fn from_json(raw: Option<&str>) -> Self {
        let v: serde_json::Value = raw.and_then(|r| serde_json::from_str(r).ok()).unwrap_or_default();
        let rebinds = crate::object(Some(&v))
            .into_iter()
            .filter(|(_, keys)| keys.as_array().is_some_and(|a| a.iter().all(serde_json::Value::is_string)))
            .map(|(id, keys)| (id, crate::strings(Some(&keys))))
            .collect();
        Self { rebinds }
    }

    pub fn to_json(&self) -> String {
        serde_json::json!(self.rebinds).to_string()
    }

    pub fn keys(&self, id: &str) -> Vec<String> {
        match self.rebinds.get(id) {
            Some(k) => k.iter().map(|k| normalize(k)).collect(),
            None => COMMANDS.iter().find(|c| c.id == id).map(|c| c.keys.iter().map(|k| normalize(k)).collect()).unwrap_or_default(),
        }
    }

    /// Sets a command's keys: `Some("")` leaves it with none, `None` restores the default. A chord
    /// is one command's, so it comes off any other. Returns the ids that changed.
    pub fn set(&mut self, id: &str, chord: Option<&str>) -> Vec<&'static str> {
        let Some(command) = COMMANDS.iter().find(|c| c.id == id) else { return Vec::new() };
        match chord {
            None => {
                self.rebinds.remove(id);
            }
            Some(c) => {
                let c = normalize(c);
                self.rebinds.insert(id.into(), if c.is_empty() { Vec::new() } else { vec![c] });
            }
        }
        let mut touched = vec![command.id];
        // A restored default takes no chord away from another command.
        for c in chord.map(|_| self.keys(id)).unwrap_or_default() {
            for other in COMMANDS.iter().filter(|o| o.id != id) {
                let keys = self.keys(other.id);
                if keys.contains(&c) {
                    self.rebinds.insert(other.id.into(), keys.into_iter().filter(|k| *k != c).collect());
                    touched.push(other.id);
                }
            }
        }
        touched
    }

    /// Chords that more than one command answers to (possible in a hand-edited file).
    pub fn conflicts(&self) -> Vec<(String, Vec<&'static str>)> {
        let mut by_chord: BTreeMap<String, Vec<&'static str>> = BTreeMap::new();
        for c in &COMMANDS {
            for k in self.keys(c.id) {
                by_chord.entry(k).or_default().push(c.id);
            }
        }
        by_chord.into_iter().filter(|(_, ids)| ids.len() > 1).collect()
    }

    /// The command a keystroke runs in a tab.
    pub fn resolve(&self, chord: &str, replay_open: bool) -> Option<&'static str> {
        let chord = normalize(chord);
        COMMANDS.iter().find(|c| (replay_open || !c.needs_replay) && self.keys(c.id).contains(&chord)).map(|c| c.id)
    }
}
