//! Pointer and key input as plain calls.

use crate::geometry::{Pt, Rect, magnet_snap, snap_angle};
use crate::geometry::Magnet;
use crate::manager::Manager;
use crate::model::{Anchor, Drawing};
use crate::project::{Chart, View};
use crate::shape::Cmd;
use crate::tools::{Cache, Interaction, commands, default_style, handle_points, move_handle as move_position, picks, snap, tool};

pub const HANDLE_RADIUS: f64 = 8.0;
pub const BODY_TOLERANCE: f64 = 3.0;
const DRAG_START: f64 = 3.0;
const FREEHAND_STEP: f64 = 4.0;
const DOUBLE_CLICK_MS: u64 = 350;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    Down { pos: Pt, mods: Mods, at_ms: u64 },
    Move { pos: Pt, mods: Mods, pressed: bool },
    Up { pos: Pt, mods: Mods },
    /// The middle button: deletes the drawing under it.
    Erase { pos: Pt },
    /// The right button while a tool or a mode is on: back to the pointer.
    Cancel,
}

/// What a press does without a tool.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Mode {
    #[default]
    Pointer,
    /// The next press starts the ruler.
    Measure,
    /// Presses and drags delete what they touch.
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Key {
    Escape,
    Enter,
    Delete,
    Undo,
    Redo,
    Duplicate,
    /// Pixels to the right and up.
    Arrow(i8, i8),
    Tool(&'static str),
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Cursor {
    #[default]
    Default,
    Cross,
    Hand,
    /// Over words that a click opens for typing.
    Text,
    Move,
    /// Sizing by a handle: across, up and down, and along either diagonal.
    ResizeX,
    ResizeY,
    /// Top left to bottom right.
    ResizeDown,
    /// Bottom left to top right.
    ResizeUp,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Response {
    /// The chart must not act on the input.
    pub used: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditRequest {
    pub id: String,
    /// The drawing was placed by this action.
    pub new: bool,
}

struct Draft {
    tool: &'static str,
    pane: String,
    points: Vec<Anchor>,
    hover: Option<Anchor>,
    press: Option<Pt>,
    /// Screen position of the last freehand point.
    last: Pt,
}

struct Drag {
    id: String,
    pane: String,
    handle: Option<usize>,
    start: Pt,
    origin: Vec<Anchor>,
    moved: bool,
    copy: bool,
    /// A press with Ctrl: without a move it changes the selection.
    toggle: bool,
    /// The other selected drawings and where they started; a body drag moves them too.
    others: Vec<(String, Vec<Anchor>)>,
}

/// The ruler: it measures and is gone with the next press.
struct Ruler {
    pane: String,
    from: Anchor,
    to: Anchor,
    /// Where the button went down, until it comes up.
    press: Option<Pt>,
    /// Its end still follows the pointer.
    open: bool,
}

#[derive(Default)]
pub struct Controller {
    pub manager: Manager,
    pub cache: Cache,
    draft: Option<Draft>,
    drag: Option<Drag>,
    hover: Option<(String, Option<usize>)>,
    last_down: Option<(u64, Pt)>,
    edit: Option<EditRequest>,
    /// The drawing whose words are being typed: its editor shows them, not the chart.
    pub typing: Option<String>,
    /// What dragging the handle under the pointer does, kept while it is dragged.
    resize: Cursor,
    /// A double click asked for the selected drawing's settings.
    settings_request: bool,
    mode: Mode,
    ruler: Option<Ruler>,
    /// The corners of the selection box being drawn.
    sweep: Option<(Pt, Pt)>,
    /// A press beside every drawing: it clears the selection unless it turns into a pan.
    beside: Option<Pt>,
    /// A press on a locked drawing: a click selects it, a drag moves the chart.
    locked: Option<(String, Pt)>,
    /// A press on a drawing's words: a click opens them for typing, a drag does what it does beside them.
    words: Option<(String, Pt)>,
    /// The pointer is over such words.
    on_words: bool,
    /// The eraser is held down.
    erasing: bool,
    /// Ctrl is held: a selection is being built.
    building: bool,
    /// The price of a bar the pointer is snapped to, and its pane.
    snapped: Option<(String, Anchor)>,
}

/// Handles that move along one direction only, then where the handle sits among the others.
fn resize_cursor(d: &Drawing, index: usize, handles: &[Pt]) -> Cursor {
    match (d.tool.as_str(), index) {
        ("vline", 0) => return Cursor::ResizeX,
        ("position" | "shortposition", 1 | 2) | ("hline", 0) => return Cursor::ResizeY,
        ("position" | "shortposition", 3) => return Cursor::ResizeX,
        ("position" | "shortposition" | "trendline" | "brush", _) => return Cursor::Default,
        _ => {}
    }
    let Some(&at) = handles.get(index).filter(|_| handles.len() > 1) else { return Cursor::Move };
    let (mut lo, mut hi) = (at, at);
    for h in handles {
        (lo.x, lo.y) = (lo.x.min(h.x), lo.y.min(h.y));
        (hi.x, hi.y) = (hi.x.max(h.x), hi.y.max(h.y));
    }
    let (half_w, half_h) = ((hi.x - lo.x) * 0.5, (hi.y - lo.y) * 0.5);
    let flat = 0.15 * half_w.max(half_h);
    let nx = if half_w > flat { (at.x - lo.x - half_w) / half_w } else { 0.0 };
    let ny = if half_h > flat { (at.y - lo.y - half_h) / half_h } else { 0.0 };
    match (nx.abs() >= 0.5, ny.abs() >= 0.5) {
        (true, true) if nx * ny > 0.0 => Cursor::ResizeDown,
        (true, true) => Cursor::ResizeUp,
        (false, true) => Cursor::ResizeY,
        (true, false) => Cursor::ResizeX,
        _ => Cursor::Move,
    }
}

fn is_position(id: &str) -> bool {
    matches!(id, "position" | "shortposition")
}

/// The tools Shift keeps at steps of 45 degrees.
fn angled(tool: &str) -> bool {
    matches!(tool, "trendline" | "ray" | "extended-line" | "info-line" | "trend-angle" | "arrow-line")
}

/// The point a placement or handle drag lands on.
fn place(view: &View, pos: Pt, mods: Mods, from: Option<Anchor>, magnet: Magnet) -> Anchor {
    if mods.shift && let Some(from) = from {
        return view.anchor(snap_angle(view.point(from), pos));
    }
    let magnet = if mods.ctrl { Magnet::Strong } else { magnet };
    if view.main && let Some((time_ms, price)) = magnet_snap(view, pos, magnet) {
        return Anchor { time_ms, price };
    }
    view.bar_anchor(pos)
}

/// New anchors when handle `i` of any other tool moves to `to`.
fn move_handle(tool: &str, mut a: Vec<Anchor>, i: usize, to: Anchor) -> Vec<Anchor> {
    let last = a.len() - 1;
    match (tool, i) {
        ("rect" | "gann-box", _) if a.len() == 2 => {
            let upper = usize::from(a[1].price > a[0].price);
            let later = usize::from(a[1].time_ms > a[0].time_ms);
            // Which point gives way in time and in price.
            let (x, y) = match i {
                0 | 1 => (Some(i), Some(i)),
                2 => (Some(1), Some(0)),
                3 => (Some(0), Some(1)),
                4 => (None, Some(upper)),
                5 => (Some(later), None),
                6 => (None, Some(1 - upper)),
                _ => (Some(1 - later), None),
            };
            if let Some(x) = x {
                a[x].time_ms = to.time_ms;
            }
            if let Some(y) = y {
                a[y].price = to.price;
            }
        }
        // Its handles are the left top and the right bottom, whichever way it was drawn.
        ("dedekind", _) if a.len() == 2 => {
            let (l, r) = (a[0].time_ms.min(a[1].time_ms), a[0].time_ms.max(a[1].time_ms));
            let (t, b) = (a[0].price.max(a[1].price), a[0].price.min(a[1].price));
            a = vec![Anchor { time_ms: l, price: t }, Anchor { time_ms: r, price: b }];
            a[i.min(1)] = to;
        }
        ("parallel-channel" | "flat-channel", 2) => a[2].price = to.price,
        ("vline", _) => a[0].time_ms = to.time_ms,
        ("hline", _) => a[0].price = to.price,
        ("brush", 1) => a[last] = to,
        ("regression-trend" | "fixed-range-vp", _) if a.len() == 2 => {
            a.sort_by_key(|p| p.time_ms);
            a[i.min(1)].time_ms = to.time_ms;
        }
        ("anchored-vp" | "anchored-vwap", _) => a[0].time_ms = to.time_ms,
        _ if i <= last => a[i] = to,
        _ => {}
    }
    a
}

/// The point a draft keeps for where the pointer is. A parallel channel keeps its second line at
/// the middle of the first, so that line passes through the pointer.
fn stored(draft: &Draft, at: Anchor) -> Anchor {
    let ("parallel-channel", [a, b]) = (draft.tool, &draft.points[..]) else { return at };
    let span = (b.time_ms - a.time_ms) as f64;
    let along = if span == 0.0 { 0.0 } else { (at.time_ms - a.time_ms) as f64 / span };
    let gap = at.price - (a.price + (b.price - a.price) * along);
    Anchor { time_ms: (a.time_ms + b.time_ms) / 2, price: (a.price + b.price) / 2.0 + gap }
}

/// New anchors of a drawing moved whole by `delta` pixels.
fn moved(view: &View, d: &Drawing, origin: &[Anchor], delta: Pt) -> Vec<Anchor> {
    if is_position(&d.tool)
        && let Some(entry) = origin.first()
    {
        // The whole trade moves by the same number of ticks.
        let to = view.bar_anchor(view.point(*entry).add(delta));
        let by = snap(to.price, view.tick) - entry.price;
        let bars = view.index_of_time(to.time_ms) - view.index_of_time(entry.time_ms);
        let shifted = |a: &Anchor| Anchor { time_ms: view.time_of_index(view.index_of_time(a.time_ms) + bars), price: snap(a.price + by, view.tick) };
        return origin.iter().map(shifted).collect();
    }
    // The pointed end of these stays where it points: only the text moves.
    let pinned = origin.len() == 2 && matches!(d.tool.as_str(), "callout" | "comment" | "price-note" | "signpost");
    origin.iter().enumerate().map(|(i, a)| if pinned && i == 0 { *a } else { view.bar_anchor(view.point(*a).add(delta)) }).collect()
}

impl Controller {
    pub fn set_tool(&mut self, id: Option<&str>) {
        self.cancel_gesture();
        self.manager.set_tool(id);
        self.hover = None;
        self.mode = Mode::Pointer;
        self.ruler = None;
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Takes the place of an armed tool, and a tool takes its place.
    pub fn set_mode(&mut self, mode: Mode) {
        self.set_tool(None);
        self.mode = mode;
    }

    /// A tool, a mode or an unfinished ruler is on: the right button ends it.
    pub fn busy(&self) -> bool {
        self.manager.tool().is_some() || self.mode != Mode::Pointer || self.ruler.as_ref().is_some_and(|r| r.open)
    }

    /// The chart moved under the ruler.
    pub fn drop_ruler(&mut self) {
        self.ruler = None;
    }

    /// The ruler's pane and ends.
    pub fn ruler(&self) -> Option<(&str, Anchor, Anchor)> {
        self.ruler.as_ref().map(|r| (r.pane.as_str(), r.from, r.to))
    }

    /// The selection box on screen: left, top, width, height.
    pub fn sweep(&self) -> Option<Rect> {
        let (a, b) = self.sweep?;
        Some(Rect { x: a.x.min(b.x), y: a.y.min(b.y), w: (a.x - b.x).abs(), h: (a.y - b.y).abs() })
    }

    /// The drawing under the pointer, whose handles show.
    pub fn hovered_id(&self) -> Option<&str> {
        self.hover.as_ref().filter(|_| self.mode == Mode::Pointer && !self.building).map(|h| h.0.as_str())
    }

    /// Ends draft and drag without keeping them. True if there was one.
    pub fn cancel_gesture(&mut self) -> bool {
        let drafting = self.draft.take().is_some() | self.sweep.take().is_some() | self.ruler.take().is_some();
        if self.drag.take().is_some() {
            self.manager.cancel();
            return true;
        }
        drafting
    }

    /// For a symbol change.
    pub fn reset(&mut self) {
        self.cancel_gesture();
        self.manager.reset();
        self.cache.clear();
        self.hover = None;
        self.edit = None;
        self.typing = None;
    }

    pub fn take_edit_request(&mut self) -> Option<EditRequest> {
        self.edit.take()
    }

    pub fn take_settings_request(&mut self) -> bool {
        std::mem::take(&mut self.settings_request)
    }

    /// Saves the text of the editor. A text left without letters is removed.
    pub fn commit_text(&mut self, request: &EditRequest, text: &str) {
        let text = text.trim_end().to_string();
        let gone = text.trim().is_empty() && self.manager.get(&request.id).is_some_and(|d| d.tool == "text");
        if gone && !request.new {
            self.manager.remove(&request.id);
        } else if request.new {
            if gone {
                self.manager.discard_new(&request.id);
            } else {
                self.manager.amend(&request.id, |d| d.style.text = Some(text));
            }
        } else {
            self.manager.edit(&request.id, |d| d.style.text = Some(text));
        }
    }

    pub fn commands(&self, chart: &Chart, d: &Drawing) -> Vec<Cmd> {
        chart.view(&d.pane_id).map_or(Vec::new(), |v| commands(d, &v, &self.cache))
    }

    /// Screen points of the handles of a drawing.
    pub fn handles(&self, chart: &Chart, d: &Drawing) -> Vec<Pt> {
        match (tool(&d.tool), chart.view(&d.pane_id)) {
            (Some(t), Some(v)) if t.has_handles() => handle_points(d, &v, &self.cache),
            _ => Vec::new(),
        }
    }

    /// Where the words of a drawing are typed, in the chart's pixels.
    pub fn typing_area(&self, chart: &Chart, d: &Drawing, empty: &str) -> Option<Rect> {
        crate::tools::typing_area(d, &chart.view(&d.pane_id)?, &self.cache, empty)
    }

    /// Whether the chart leaves the words of `d` to its editor. A callout's editor covers them.
    pub fn typed_over(&self, d: &Drawing) -> bool {
        d.tool == "text" && self.typing.as_deref() == Some(d.id.as_str())
    }

    /// `d` without the words that its editor shows in their place.
    pub fn without_typed(&self, d: &Drawing) -> Option<Drawing> {
        if self.typing.as_deref() != Some(d.id.as_str()) || crate::tools::on_plate(&d.tool) {
            return None;
        }
        let mut d = d.clone();
        d.style.text = None;
        Some(d)
    }

    /// The box around a drawing, in the chart's pixels.
    pub fn bounds(&self, chart: &Chart, d: &Drawing) -> Option<Rect> {
        crate::tools::bounds(d, &chart.view(&d.pane_id)?, &self.cache)
    }

    /// The drawing being created, with the pointer as its next point.
    pub fn draft(&self) -> Option<Drawing> {
        let d = self.draft.as_ref()?;
        let mut points = d.points.clone();
        points.extend(d.hover);
        let mut out = Drawing::new(d.tool, points);
        out.id = "draft".to_string();
        out.pane_id = d.pane.clone();
        out.style = default_style(d.tool);
        if let Some(t) = self.manager.settings.templates.get(d.tool) {
            out.style = out.style.merged(t);
        }
        Some(out)
    }

    /// The points of the draft placed so far.
    pub fn placed(&self) -> Option<(&str, &[Anchor])> {
        self.draft.as_ref().map(|d| (d.pane.as_str(), &d.points[..]))
    }

    pub fn dragged_id(&self) -> Option<&str> {
        self.drag.as_ref().filter(|d| d.moved).map(|d| d.id.as_str())
    }

    /// Selected handles first, then bodies from top to bottom.
    pub fn hit(&self, chart: &Chart, pos: Pt) -> Option<(String, Option<usize>)> {
        let pane = chart.pane_at(pos)?;
        let hovered = self.hovered_id().and_then(|id| self.manager.get(id));
        let selected = self.manager.selected_ids();
        for d in selected.iter().filter_map(|id| self.manager.get(id)).chain(hovered).filter(|d| d.visible && d.pane_id == pane) {
            let reach = if is_position(&d.tool) { 7.0 } else { HANDLE_RADIUS };
            if let Some(i) = self.handles(chart, d).iter().position(|h| h.dist(pos) <= reach) {
                return Some((d.id.clone(), Some(i)));
            }
        }
        let view = chart.view(pane)?;
        self.manager
            .all()
            .iter()
            .rev()
            .filter(|d| d.visible && d.pane_id == pane)
            .find(|d| picks(d, &view, &self.cache, pos, BODY_TOLERANCE, selected.contains(&d.id)))
            .map(|d| (d.id.clone(), None))
    }

    /// The drawing whose typed words are at `pos`, unless another drawing lies over them.
    fn words_at(&self, chart: &Chart, pos: Pt) -> Option<String> {
        let pane = chart.pane_at(pos)?;
        let view = chart.view(pane)?;
        for d in self.manager.all().iter().rev().filter(|d| d.visible && d.pane_id == pane) {
            if crate::tools::on_words(d, &view, &self.cache, pos) {
                return (!d.locked).then(|| d.id.clone());
            }
            if picks(d, &view, &self.cache, pos, BODY_TOLERANCE, false) {
                return None;
            }
        }
        None
    }

    /// A right press selects the drawing under it, before the chart's menu opens.
    pub fn select_under(&mut self, chart: &Chart, pos: Pt) {
        if self.manager.tool().is_none()
            && let Some((id, _)) = self.hit(chart, pos)
            && !self.manager.selected_ids().contains(&id)
        {
            self.manager.select(Some(&id));
        }
    }

    /// Whether a press at `pos` belongs to the drawings rather than to the chart.
    pub fn would_use(&self, chart: &Chart, pos: Pt, mods: Mods) -> bool {
        if self.busy() {
            return chart.pane_at(pos).is_some();
        }
        // The ruler or the selection box, unless the press meets a drawing.
        if (mods.shift || mods.ctrl) && self.hit(chart, pos).is_none() {
            return chart.pane_at(pos).is_some();
        }
        self.hit(chart, pos).is_some_and(|(id, _)| self.manager.get(&id).is_some_and(|d| !d.locked))
    }

    pub fn cursor(&self) -> Cursor {
        if self.mode == Mode::Eraser {
            return Cursor::Hand;
        }
        if self.busy() || self.sweep.is_some() {
            return Cursor::Cross;
        }
        if self.on_words && self.drag.is_none() {
            return Cursor::Text;
        }
        let target = match &self.drag {
            Some(d) => Some((d.id.as_str(), d.handle)),
            None => self.hover.as_ref().map(|(id, h)| (id.as_str(), *h)),
        };
        match target {
            Some((_, Some(_))) => self.resize,
            Some((id, None)) if self.manager.get(id).is_some_and(|d| !d.locked) => Cursor::Hand,
            _ => Cursor::Default,
        }
    }

    /// Whether moves matter at all.
    pub fn wants_moves(&self) -> bool {
        self.busy() || self.drag.is_some() || self.sweep.is_some() || self.ruler.is_some() || !self.manager.all().is_empty()
    }

    /// Where the magnet holds the pointer: the pane and the point.
    pub fn snapped(&self) -> Option<(&str, Anchor)> {
        self.snapped.as_ref().map(|(pane, at)| (pane.as_str(), *at))
    }

    fn snap_at(&self, chart: &Chart, pos: Pt, mods: Mods) -> Option<(String, Anchor)> {
        let pane = if let Some(r) = self.ruler.as_ref().filter(|r| r.open) {
            r.pane.as_str()
        } else if let Some(d) = &self.draft {
            (!(mods.shift && angled(d.tool))).then_some(d.pane.as_str())?
        } else if let Some(d) = &self.drag {
            (d.moved && d.handle.is_some()).then_some(d.pane.as_str())?
        } else {
            self.manager.tool()?;
            chart.pane_at(pos)?
        };
        if self.manager.tool().and_then(tool).is_some_and(|t| t.interaction == Interaction::Freehand) {
            return None;
        }
        let view = chart.view(pane).filter(|v| v.main)?;
        let magnet = if mods.ctrl { Magnet::Strong } else { self.manager.settings.magnet };
        let (time_ms, price) = magnet_snap(&view, pos, magnet)?;
        Some((pane.to_owned(), Anchor { time_ms, price }))
    }

    pub fn handle(&mut self, chart: &Chart, input: Input) -> Response {
        let response = self.act(chart, input);
        self.snapped = match input {
            Input::Move { pos, mods, .. } => self.snap_at(chart, pos, mods),
            _ => None,
        };
        response
    }

    fn act(&mut self, chart: &Chart, input: Input) -> Response {
        match input {
            Input::Down { pos, mods, at_ms } => self.down(chart, pos, mods, at_ms),
            Input::Move { pos, mods, pressed } => self.moved(chart, pos, mods, pressed),
            Input::Up { pos, mods } => self.up(chart, pos, mods),
            Input::Erase { pos } => {
                let hit = self.hit(chart, pos);
                if let Some((id, _)) = &hit {
                    let ids = self.manager.selected_ids();
                    self.erase(if ids.contains(id) { ids } else { vec![id.clone()] });
                }
                Response { used: hit.is_some() }
            }
            Input::Cancel => {
                self.set_tool(None);
                Response { used: true }
            }
        }
    }

    /// Deletes all of `ids` that are not locked, as one step.
    fn erase(&mut self, ids: Vec<String>) {
        let free: Vec<String> = ids.into_iter().filter(|id| self.manager.get(id).is_some_and(|d| !d.locked)).collect();
        if !free.is_empty() {
            self.manager.remove_all(&free);
        }
        self.hover = None;
    }

    /// Starts the ruler, or sets its other end.
    fn measure(&mut self, chart: &Chart, pos: Pt, mods: Mods) -> Response {
        let magnet = self.manager.settings.magnet;
        if let Some(r) = self.ruler.as_mut().filter(|r| r.open) {
            if let Some(view) = chart.view(&r.pane) {
                r.to = place(&view, pos, mods, Some(r.from), magnet);
            }
            r.open = false;
            self.mode = Mode::Pointer;
            return Response { used: true };
        }
        let Some((pane, view)) = chart.pane_at(pos).and_then(|p| Some((p.to_string(), chart.view(p)?))) else {
            return Response::default();
        };
        // Shift asked for the ruler here; it has no angle to keep yet.
        let at = place(&view, pos, Mods { shift: false, ..mods }, None, magnet);
        self.ruler = Some(Ruler { pane, from: at, to: at, press: Some(pos), open: true });
        Response { used: true }
    }

    fn down(&mut self, chart: &Chart, pos: Pt, mods: Mods, at_ms: u64) -> Response {
        let used = Response { used: true };
        // A press while dragging means the release was lost.
        self.end_drag();
        let double = self
            .last_down
            .is_some_and(|(t, p)| at_ms.saturating_sub(t) <= DOUBLE_CLICK_MS && p.dist(pos) < 5.0);
        self.last_down = (!double).then_some((at_ms, pos));
        if chart.engine.display_bars_ref().is_empty() {
            return Response::default();
        }
        self.beside = None;
        self.locked = None;
        self.words = None;
        if self.mode == Mode::Measure || self.ruler.as_ref().is_some_and(|r| r.open) {
            return self.measure(chart, pos, mods);
        }
        self.ruler = None;
        if self.mode == Mode::Eraser {
            self.erasing = true;
            self.manager.begin();
            self.erase(self.hit(chart, pos).into_iter().map(|h| h.0).collect());
            return used;
        }
        let Some(tool_id) = self.manager.tool() else {
            return self.select_at(chart, pos, mods, double);
        };
        let Some(t) = tool(tool_id) else { return Response::default() };
        let pane = match (&self.draft, chart.pane_at(pos)) {
            (Some(d), Some(_)) => d.pane.clone(),
            (None, Some(p)) => p.to_string(),
            (_, None) => return Response::default(),
        };
        let Some(view) = chart.view(&pane) else { return Response::default() };
        let from = self.draft.as_ref().filter(|d| angled(d.tool)).and_then(|d| d.points.last().copied());
        let point = place(&view, pos, mods, from, self.manager.settings.magnet);
        let Some(draft) = &mut self.draft else {
            let draft = Draft { tool: tool_id, pane, points: vec![point], hover: None, press: Some(pos), last: pos };
            self.draft = Some(draft);
            if t.points == 1 {
                self.finish(chart);
            }
            return used;
        };
        draft.press = Some(pos);
        if t.points == 0 && double {
            // The first click of the pair already added this point.
            if draft.points.len() >= 2 {
                self.finish(chart);
            }
        } else {
            draft.points.push(stored(draft, point));
            draft.hover = None;
            if t.points > 0 && draft.points.len() >= t.points {
                self.finish(chart);
            }
        }
        used
    }

    fn select_at(&mut self, chart: &Chart, pos: Pt, mods: Mods, double: bool) -> Response {
        let hit = self.hit(chart, pos);
        if !mods.ctrl && !mods.shift && hit.as_ref().is_none_or(|h| h.1.is_none()) {
            self.words = self.words_at(chart, pos).map(|id| (id, pos));
        }
        let Some((id, handle)) = hit else {
            if mods.ctrl {
                self.sweep = Some((pos, pos));
                return Response { used: true };
            }
            if mods.shift {
                return self.measure(chart, pos, mods);
            }
            if self.words.is_none() {
                self.beside = Some(pos);
            }
            return Response::default();
        };
        if mods.shift {
            self.manager.toggle_select(&id);
            return Response { used: true };
        }
        let toggle = mods.ctrl;
        let double = double && !toggle;
        // A press on one of several keeps them all, to drag them together. A drawing that is not
        // selected is by a click only, not by a drag.
        if double {
            self.manager.select(Some(&id));
        } else if !toggle && !self.manager.selected_ids().contains(&id) {
            self.manager.select(None);
        }
        let Some(d) = self.manager.get(&id) else { return Response::default() };
        // These are edited where they stand; every other drawing opens its settings.
        if double {
            if self.words.is_some() {
                // Its release opens them.
            } else if matches!(d.tool.as_str(), "text" | "callout") && !d.locked {
                self.edit = Some(EditRequest { id, new: false });
            } else {
                self.settings_request = true;
            }
            return Response { used: true };
        }
        if d.locked {
            if toggle {
                self.manager.toggle_select(&id);
            } else {
                // A drag from here moves the chart.
                self.locked = Some((id, pos));
            }
            return Response { used: toggle };
        }
        if let Some(i) = handle {
            self.resize = resize_cursor(d, i, &self.handles(chart, d));
        }
        // A trend line's middle point moves the whole line.
        let handle = handle.filter(|&i| !(d.tool == "trendline" && i == 2));
        let others = if handle.is_some() {
            Vec::new()
        } else {
            let ids = self.manager.selected_ids();
            let all = self.manager.all().iter();
            // A drag of what is not selected leaves the selection where it is.
            let together = ids.contains(&id);
            all.filter(|o| together && o.id != id && !o.locked && ids.contains(&o.id)).map(|o| (o.id.clone(), o.anchors.clone())).collect()
        };
        self.drag = Some(Drag {
            others,
            pane: d.pane_id.clone(),
            origin: d.anchors.clone(),
            handle,
            start: pos,
            moved: false,
            copy: mods.ctrl && handle.is_none(),
            toggle,
            id,
        });
        Response { used: true }
    }

    fn moved(&mut self, chart: &Chart, pos: Pt, mods: Mods, pressed: bool) -> Response {
        let used = Response { used: true };
        if let Some(r) = self.ruler.as_mut().filter(|r| r.open) {
            if let Some(view) = chart.view(&r.pane) {
                r.to = place(&view, pos, mods, Some(r.from), self.manager.settings.magnet);
            }
            return used;
        }
        if let Some((_, to)) = &mut self.sweep {
            *to = pos;
            if !pressed {
                self.end_sweep(chart);
            }
            return used;
        }
        if self.erasing {
            if pressed {
                self.erase(self.hit(chart, pos).into_iter().map(|h| h.0).collect());
            } else {
                self.erasing = false;
                self.manager.commit();
            }
            return used;
        }
        if let Some(draft) = &mut self.draft {
            let Some(view) = chart.view(&draft.pane) else { return Response::default() };
            let freehand = tool(draft.tool).is_some_and(|t| t.interaction == Interaction::Freehand);
            if freehand {
                if !pressed {
                    self.finish(chart);
                } else if draft.last.dist(pos) > FREEHAND_STEP {
                    draft.points.push(view.anchor(pos));
                    draft.last = pos;
                }
            } else {
                if !pressed {
                    draft.press = None;
                }
                let from = draft.points.last().copied().filter(|_| angled(draft.tool));
                draft.hover = Some(stored(draft, place(&view, pos, mods, from, self.manager.settings.magnet)));
            }
            return Response { used: true };
        }
        if self.drag.is_some() {
            if pressed {
                self.drag_to(chart, pos, mods);
            } else {
                self.end_drag();
            }
            return Response { used: true };
        }
        // The keys that build a selection leave handles to what is selected.
        self.building = mods.ctrl;
        self.on_words = false;
        self.hover = if self.manager.tool().is_none() { self.hit(chart, pos) } else { None };
        if let Some((id, Some(i))) = &self.hover
            && let Some(d) = self.manager.get(id)
        {
            self.resize = resize_cursor(d, *i, &self.handles(chart, d));
        } else if self.manager.tool().is_none() && self.mode == Mode::Pointer && !mods.ctrl && !mods.shift {
            self.on_words = self.words_at(chart, pos).is_some();
        }
        Response::default()
    }

    fn up(&mut self, chart: &Chart, pos: Pt, mods: Mods) -> Response {
        let used = Response { used: true };
        if let Some(r) = self.ruler.as_mut().filter(|r| r.open) {
            // Dragged out in one go; a click leaves the end following the pointer.
            if r.press.take().is_some_and(|p| p.dist(pos) > DRAG_START) {
                return self.measure(chart, pos, mods);
            }
            return used;
        }
        if let Some((_, to)) = &mut self.sweep {
            *to = pos;
            self.end_sweep(chart);
            return used;
        }
        if std::mem::take(&mut self.erasing) {
            self.manager.commit();
            return used;
        }
        let words = self.words.take().filter(|w| w.1.dist(pos) <= DRAG_START).map(|w| w.0);
        if self.beside.take().is_some_and(|p| p.dist(pos) <= DRAG_START) {
            self.manager.select(None);
        }
        if let Some((id, at)) = self.locked.take()
            && at.dist(pos) <= DRAG_START
        {
            self.manager.select(Some(&id));
        }
        if let Some(draft) = &mut self.draft {
            let press = draft.press.take();
            match tool(draft.tool).map(|t| t.interaction) {
                Some(Interaction::Freehand) => self.finish(chart),
                Some(Interaction::Drag) if draft.points.len() == 1 && press.is_some_and(|p| p.dist(pos) > DRAG_START) => {
                    if let Some(view) = chart.view(&draft.pane) {
                        let from = draft.points.first().copied().filter(|_| angled(draft.tool));
                        let point = place(&view, pos, mods, from, self.manager.settings.magnet);
                        draft.points.push(point);
                        self.finish(chart);
                    }
                }
                _ => {}
            }
            return Response { used: true };
        }
        if self.drag.is_some() {
            self.drag_to(chart, pos, mods);
            let clicked = self.drag.as_ref().filter(|d| !d.moved).map(|d| (d.id.clone(), d.toggle));
            self.end_drag();
            match clicked {
                Some(_) if words.is_some() => self.open_words(words),
                Some((id, true)) => self.manager.toggle_select(&id),
                Some((id, false)) => self.manager.select(Some(&id)),
                None => {}
            }
            return Response { used: true };
        }
        self.open_words(words);
        Response::default()
    }

    fn open_words(&mut self, id: Option<String>) {
        if let Some(id) = id {
            self.on_words = false;
            self.manager.select(Some(&id));
            self.edit = Some(EditRequest { id, new: false });
        }
    }

    fn can_finish(&self) -> bool {
        let open = |t: &crate::tools::Tool| t.points == 0 && t.interaction != Interaction::Freehand;
        self.draft.as_ref().is_some_and(|d| d.points.len() >= 2 && tool(d.tool).is_some_and(open))
    }

    fn finish(&mut self, chart: &Chart) {
        let Some(draft) = self.draft.take() else { return };
        let view = chart.view(&draft.pane);
        let mut d = Drawing::new(draft.tool, draft.points);
        d.pane_id = draft.pane;
        // A click with a brush records one point and is dropped here.
        let Some(id) = self.manager.add(d, view.as_ref()) else { return };
        self.manager.select(Some(&id));
        if !self.manager.settings.keep_drawing {
            self.manager.set_tool(None);
        }
        if matches!(draft.tool, "text" | "callout") {
            self.edit = Some(EditRequest { id, new: true });
        }
    }

    fn drag_to(&mut self, chart: &Chart, pos: Pt, mods: Mods) {
        let Some(drag) = &mut self.drag else { return };
        if !drag.moved {
            if drag.start.dist(pos) < DRAG_START {
                return;
            }
            drag.moved = true;
            self.manager.begin();
            if drag.copy {
                // The copies take the place of what was picked up, and of the selection.
                let ids = std::iter::once(&mut drag.id).chain(drag.others.iter_mut().map(|o| &mut o.0));
                let mut copies = Vec::new();
                for id in ids {
                    if let Some(copy) = self.manager.get(id).map(|d| d.anchors.clone()).and_then(|a| self.manager.duplicate(id, a)) {
                        *id = copy.clone();
                        copies.push(copy);
                    }
                }
                self.manager.select_all(&copies);
            } else if drag.toggle && !self.manager.selected_ids().contains(&drag.id) {
                self.manager.select(Some(&drag.id));
            }
        }
        let Some(view) = chart.view(&drag.pane) else { return };
        let Some(dragged) = self.manager.get(&drag.id) else { return };
        let tool_id = dragged.tool.clone();
        let delta = pos.sub(drag.start);
        let anchors = if delta.x.abs() < 0.5 && delta.y.abs() < 0.5 {
            drag.origin.clone()
        } else {
            match drag.handle {
                None => moved(&view, dragged, &drag.origin, delta),
                Some(i) => {
                    let other = drag.origin.get(if i == 0 { 1 } else { i - 1 }).copied().filter(|_| angled(&tool_id));
                    let to = place(&view, pos, mods, other, self.manager.settings.magnet);
                    let a = drag.origin.clone();
                    if is_position(&tool_id) && a.len() == 3 {
                        move_position(a, i, to, tool_id == "position", view.tick)
                    } else {
                        move_handle(&tool_id, a, i, to)
                    }
                }
            }
        };
        self.manager.amend(&drag.id, |d| d.anchors = anchors);
        for (id, origin) in &drag.others {
            let Some(d) = self.manager.get(id) else { continue };
            let Some(view) = chart.view(&d.pane_id) else { continue };
            let anchors = moved(&view, d, origin, delta);
            self.manager.amend(id, |d| d.anchors = anchors);
        }
    }

    /// Everything the box touches joins the selection.
    fn end_sweep(&mut self, chart: &Chart) {
        let Some(area) = self.sweep() else { return };
        self.sweep = None;
        if area.w < DRAG_START && area.h < DRAG_START {
            return;
        }
        let ids: Vec<String> = self.manager.all().iter().filter(|d| d.visible && self.bounds(chart, d).is_some_and(|b| b.x <= area.right() && area.x <= b.right() && b.y <= area.bottom() && area.y <= b.bottom())).map(|d| d.id.clone()).collect();
        let chosen = self.manager.selected_ids();
        let all: Vec<String> = chosen.iter().chain(ids.iter().filter(|id| !chosen.contains(id))).cloned().collect();
        self.manager.select_all(&all);
    }

    fn end_drag(&mut self) {
        if self.drag.take().is_some_and(|d| d.moved) {
            self.manager.commit();
        }
    }

    pub fn key(&mut self, chart: &Chart, key: Key) -> Response {
        let used = Response { used: true };
        match key {
            // Enough points of a line of any length are kept.
            Key::Escape if self.can_finish() => self.finish(chart),
            Key::Escape => {
                if !self.cancel_gesture() {
                    if self.busy() {
                        self.set_tool(None);
                    } else {
                        self.manager.select(None);
                    }
                }
            }
            Key::Enter => {
                if self.can_finish() {
                    self.finish(chart);
                }
            }
            Key::Undo => {
                self.cancel_gesture();
                self.manager.undo();
            }
            Key::Redo => {
                self.cancel_gesture();
                self.manager.redo();
            }
            Key::Tool(id) => self.set_tool(Some(id)),
            Key::Delete | Key::Duplicate | Key::Arrow(..) => {
                if self.drag.is_some() {
                    return used;
                }
                let mut ids = self.manager.selected_ids();
                // With nothing selected, Delete takes what the pointer is on.
                if ids.is_empty() && key == Key::Delete {
                    ids.extend(self.hovered_id().map(str::to_string));
                }
                if ids.is_empty() {
                    return Response::default();
                }
                let free: Vec<String> = ids.iter().filter(|id| self.manager.get(id).is_some_and(|d| !d.locked)).cloned().collect();
                match key {
                    // A lock protects a drawing among several, not one asked for alone.
                    Key::Delete => self.manager.remove_all(if ids.len() == 1 { &ids } else { &free }),
                    Key::Duplicate => {
                        // Right on top of the originals, ready to drag away.
                        let sources: Vec<Drawing> = ids.iter().filter_map(|id| self.manager.get(id).cloned()).collect();
                        self.manager.paste(&sources);
                    }
                    Key::Arrow(dx, dy) => {
                        self.manager.edit_all(&free, |d| {
                            let Some(view) = chart.view(&d.pane_id) else { return };
                            for a in &mut d.anchors {
                                if dx != 0 {
                                    a.time_ms = view.time_of_index((view.index_of_time(a.time_ms) + f64::from(dx)).round());
                                }
                                if view.tick > 0.0 {
                                    a.price += f64::from(dy) * view.tick;
                                } else if dy != 0 {
                                    a.price = view.price_at(view.y(a.price) - f64::from(dy));
                                }
                            }
                        });
                    }
                    _ => {}
                }
            }
        }
        used
    }
}
