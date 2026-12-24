//! The quick wheel: hold Alt alone and a ring of starred tools opens around the pointer.

use crate::replay::timeframe_ms;

pub const HOLD_MS: i64 = 180;
pub const R_OUT: f32 = 150.0;
pub const R_RING: f32 = 62.0;
pub const R_CENTER: f32 = 54.0;
const MAX_SLICES: usize = 12;
pub const DEFAULT_TOOLS: [&str; 9] = ["trendline", "hline", "vline", "ray", "box", "fibretracement", "parallelchannel", "text", "freehand"];
pub const DEFAULT_TIMEFRAMES: [&str; 6] = ["1", "5", "15", "60", "240", "D"];
pub const CURSOR: &str = "cursor";

/// The slice under an offset from the center, or -1 in the center disc. Slices run clockwise
/// from the top, the first centered on it; any distance past the disc counts.
pub fn slice_at(dx: f32, dy: f32, count: usize) -> isize {
    if count < 1 || dx.hypot(dy) < R_CENTER {
        return -1;
    }
    let deg = (dx.atan2(-dy).to_degrees() + 360.0) % 360.0;
    let step = 360.0 / count as f32;
    ((((deg + step / 2.0) % 360.0) / step).floor() as usize % count) as isize
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub current: bool,
}

/// The starred tools (or a starter set) with the cursor at the bottom. `tools` are the (id,
/// label) pairs that exist; `armed` is the tool in use.
pub fn tool_items(tools: &[(&str, &str)], starred: &[&str], armed: Option<&str>) -> Vec<Item> {
    let exists = |id: &&str| tools.iter().any(|t| t.0 == *id);
    let mut ids: Vec<&str> = starred.iter().copied().filter(exists).collect();
    if ids.is_empty() {
        ids = DEFAULT_TOOLS.iter().copied().filter(exists).collect();
    }
    ids.truncate(MAX_SLICES - 1);
    let mut items: Vec<Item> = ids
        .iter()
        .filter_map(|&id| tools.iter().find(|t| t.0 == id))
        .map(|&(id, label)| Item { id: id.into(), label: label.into(), current: armed == Some(id) })
        .collect();
    items.insert(items.len().div_ceil(2), Item { id: CURSOR.into(), label: "Cursor".into(), current: armed.is_none() });
    items
}

/// The starred timeframes in duration order, or a starter set.
pub fn timeframe_items(starred: &[&str], now: &str) -> Vec<Item> {
    let mut list: Vec<&str> = if starred.is_empty() { DEFAULT_TIMEFRAMES.to_vec() } else { starred.to_vec() };
    list.sort_by_key(|t| timeframe_ms(t));
    list.dedup();
    list.truncate(MAX_SLICES);
    let label = |tf: &str| match tf.strip_suffix('S') {
        Some(n) => format!("{n}s"),
        None => zentra_core::format_timeframe_label(tf),
    };
    list.iter().map(|&tf| Item { id: tf.into(), label: label(tf), current: tf == now }).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Tools,
    Timeframes,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    pub cx: f32,
    pub cy: f32,
    pub mode: Mode,
    pub items: Vec<Item>,
    /// The slice under the pointer, -1 on the center.
    pub hot: isize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    Closed,
    /// The center was clicked: give the other ring's items to [`Wheel::switch`].
    SwitchMode(Mode),
    Pick(Mode, String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wheel {
    pressed_at: Option<i64>,
    pub open: Option<Open>,
}

impl Wheel {
    /// Alt went down alone (the caller checks no other modifier, no repeat, no text field).
    pub fn alt_down(&mut self, now: i64) {
        self.pressed_at = Some(now);
    }

    /// Another key or a press: an Alt chord never opens the wheel.
    pub fn interrupt(&mut self) {
        self.pressed_at = None;
    }

    /// True once Alt has been held long enough; the caller then calls [`Wheel::show`].
    pub fn due(&self, now: i64) -> bool {
        self.open.is_none() && self.pressed_at.is_some_and(|t| now.saturating_sub(t) >= HOLD_MS)
    }

    /// Opens at the pointer, kept inside a `w` by `h` window.
    pub fn show(&mut self, x: f32, y: f32, w: f32, h: f32, items: Vec<Item>) {
        let keep = |v: f32, size: f32| v.max(R_OUT + 4.0).min(size - R_OUT - 4.0);
        self.pressed_at = None;
        self.open = Some(Open { cx: keep(x, w), cy: keep(y, h), mode: Mode::Tools, items, hot: -1 });
    }

    pub fn pointer(&mut self, x: f32, y: f32) -> bool {
        let Some(o) = &mut self.open else { return false };
        let hot = slice_at(x - o.cx, y - o.cy, o.items.len());
        let changed = hot != o.hot;
        o.hot = hot;
        changed
    }

    fn choose(&mut self) -> Option<Outcome> {
        let o = self.open.as_ref()?;
        let item = o.items.get(usize::try_from(o.hot).ok()?)?;
        let pick = Outcome::Pick(o.mode, item.id.clone());
        self.open = None;
        Some(pick)
    }

    /// Letting go over a slice picks it; anywhere else the wheel just closes.
    pub fn alt_up(&mut self) -> Outcome {
        self.pressed_at = None;
        if self.open.is_none() {
            return Outcome::Nothing;
        }
        self.choose().unwrap_or_else(|| self.close())
    }

    pub fn click(&mut self, x: f32, y: f32) -> Outcome {
        self.pointer(x, y);
        let Some(o) = &self.open else { return Outcome::Nothing };
        if (x - o.cx).hypot(y - o.cy) > R_OUT + 24.0 {
            return self.close();
        }
        if o.hot < 0 {
            return Outcome::SwitchMode(if o.mode == Mode::Tools { Mode::Timeframes } else { Mode::Tools });
        }
        self.choose().unwrap_or(Outcome::Nothing)
    }

    pub fn switch(&mut self, mode: Mode, items: Vec<Item>) {
        if let Some(o) = &mut self.open {
            (o.mode, o.items, o.hot) = (mode, items, -1);
        }
    }

    /// Escape, a right click, lost focus or a closed tab.
    pub fn close(&mut self) -> Outcome {
        self.pressed_at = None;
        match self.open.take() {
            Some(_) => Outcome::Closed,
            None => Outcome::Nothing,
        }
    }
}
