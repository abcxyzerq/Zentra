//! One tab's charts: the grid, the active and maximized chart, and the links between them.
//! Every method that changes charts returns the ids the caller has to redraw or reload; linked
//! charts are written directly, so a change that came from sync is never sent on.

use serde_json::{Map, Value, json};

use crate::grid::{Axis, LayoutId, Rect, Tracks};
use crate::{object, text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncLink {
    Symbol,
    Timeframe,
    Crosshair,
    Style,
    Drawings,
}

impl SyncLink {
    pub const ALL: [SyncLink; 5] = [Self::Symbol, Self::Timeframe, Self::Crosshair, Self::Style, Self::Drawings];

    pub fn id(self) -> &'static str {
        ["symbol", "timeframe", "crosshair", "style", "drawings"][self as usize]
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.id() == id)
    }
}

/// A new workspace links nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncSettings([bool; 5]);

impl SyncSettings {
    pub fn get(&self, link: SyncLink) -> bool {
        self.0[link as usize]
    }

    pub fn set(&mut self, link: SyncLink, on: bool) {
        self.0[link as usize] = on;
    }

    fn from_value(v: Option<&Value>) -> Self {
        let mut s = Self::default();
        for l in SyncLink::ALL {
            if let Some(b) = v.and_then(|v| v.get(l.id())).and_then(Value::as_bool) {
                s.set(l, b);
            }
        }
        s
    }

    fn to_value(self) -> Value {
        Value::Object(SyncLink::ALL.into_iter().map(|l| (l.id().to_string(), Value::Bool(self.get(l)))).collect())
    }
}

/// Chart fields a layout preset and the shared settings treat as the chart's look.
pub const SETTING_KEYS: [&str; 7] = [
    "rendererConfig", "priceStyle", "watermark", "replayWatermark", "indicatorTitles", "indicatorValues", "statuslineParts",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    pub id: String,
    pub symbol: String,
    pub timeframe: String,
    /// Opaque drawing objects, each with a string `id`.
    pub drawings: Vec<Value>,
    /// Every other saved field (indicators, look, unknown ones), as saved.
    pub rest: Map<String, Value>,
}

impl Chart {
    pub fn new(id: &str, symbol: &str, timeframe: &str) -> Self {
        Self { id: id.into(), symbol: symbol.into(), timeframe: timeframe.into(), drawings: Vec::new(), rest: Map::new() }
    }

    fn from_value(v: &Value, id: String) -> Self {
        let mut rest = object(Some(v));
        rest.remove("id");
        let symbol = text(rest.remove("symbol").as_ref()).unwrap_or_else(|| "EURUSD".into());
        let timeframe = text(rest.remove("timeframe").as_ref()).unwrap_or_else(|| "60".into());
        let drawings = rest.remove("drawings").map(|d| crate::drawings::list(Some(&d))).unwrap_or_default();
        Self { id, symbol, timeframe, drawings, rest }
    }

    fn to_value(&self) -> Value {
        let mut m = self.rest.clone();
        m.insert("id".into(), json!(self.id));
        m.insert("symbol".into(), json!(self.symbol));
        m.insert("timeframe".into(), json!(self.timeframe));
        if !self.drawings.is_empty() {
            m.insert("drawings".into(), json!({ "version": 1, "drawings": self.drawings }));
        }
        Value::Object(m)
    }
}

/// A chart popped into a window of its own, and how to put it back.
#[derive(Debug, Clone, PartialEq)]
pub struct Popped {
    pub chart: Chart,
    before: Option<LayoutId>,
    after: Option<LayoutId>,
    swapped_with: Option<String>,
}

impl Popped {
    /// The only chart of a grid goes out as a copy and stays where it was.
    pub fn is_copy(&self) -> bool {
        self.before.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    layout: LayoutId,
    /// The visible charts in cell order, then the ones a smaller layout hides.
    charts: Vec<Chart>,
    active: String,
    maximized: Option<String>,
    pub tracks: Tracks,
    /// The sizes the other layouts were dragged to.
    sizes: Vec<(LayoutId, Tracks)>,
    pub sync: SyncSettings,
    /// Document fields this crate does not read (theme, timezone, favorites, ext and unknown ones).
    pub rest: Map<String, Value>,
}

impl Workspace {
    pub fn new(symbol: &str, timeframe: &str) -> Self {
        Self {
            layout: LayoutId::One,
            charts: vec![Chart::new("c1", symbol, timeframe)],
            active: "c1".into(),
            maximized: None,
            tracks: Tracks::even(LayoutId::One),
            sizes: Vec::new(),
            sync: SyncSettings::default(),
            rest: Map::new(),
        }
    }

    pub fn layout(&self) -> LayoutId {
        self.layout
    }

    /// The charts on screen's grid, in cell order.
    pub fn charts(&self) -> &[Chart] {
        &self.charts[..self.layout.len().min(self.charts.len())]
    }

    pub fn hidden(&self) -> &[Chart] {
        &self.charts[self.charts().len()..]
    }

    pub fn chart(&self, id: &str) -> Option<&Chart> {
        self.charts.iter().find(|c| c.id == id)
    }

    pub fn chart_mut(&mut self, id: &str) -> Option<&mut Chart> {
        self.charts.iter_mut().find(|c| c.id == id)
    }

    pub fn all_charts_mut(&mut self) -> &mut [Chart] {
        &mut self.charts
    }

    pub fn active(&self) -> &Chart {
        self.chart(&self.active).unwrap_or(&self.charts[0])
    }

    pub fn set_active(&mut self, id: &str) -> bool {
        let ok = self.charts().iter().any(|c| c.id == id) && self.active != id;
        if ok {
            self.active = id.into();
            if self.maximized.is_some() {
                self.maximized = Some(id.into());
            }
        }
        ok
    }

    pub fn maximized(&self) -> Option<&str> {
        self.maximized.as_deref()
    }

    pub fn toggle_maximize(&mut self, id: &str) {
        if self.maximized.take().is_none() && self.charts().iter().any(|c| c.id == id) {
            self.maximized = Some(id.into());
            self.active = id.into();
        }
    }

    /// The chart in the top left corner.
    pub fn corner(&self) -> &str {
        let corner = self.layout.cells().iter().position(|c| (c.col, c.row) == (0, 0)).unwrap_or(0);
        self.maximized.as_deref().unwrap_or(&self.charts().get(corner).unwrap_or(&self.charts[0]).id)
    }

    /// The charts to draw and where: only these do drawing work.
    pub fn visible(&self, w: f32, h: f32, gap: f32) -> Vec<(&str, Rect)> {
        if let Some(id) = &self.maximized {
            return vec![(id.as_str(), Rect { x: 0.0, y: 0.0, w, h })];
        }
        let rects = self.tracks.rects(self.layout, w, h, gap);
        self.charts().iter().zip(rects).map(|(c, r)| (c.id.as_str(), r)).collect()
    }

    pub fn resize(&mut self, axis: Axis, index: usize, delta: f32, size: f32) -> bool {
        self.tracks.resize(axis, index, delta, size)
    }

    pub fn swap(&mut self, a: &str, b: &str) -> bool {
        let at = |id: &str| self.charts.iter().position(|c| c.id == id);
        match (at(a), at(b)) {
            (Some(i), Some(j)) if i != j => {
                self.charts.swap(i, j);
                true
            }
            _ => false,
        }
    }

    fn free_id(&self) -> String {
        (1..).map(|n| format!("c{n}")).find(|id| self.chart(id).is_none()).unwrap_or_default()
    }

    /// Returns the ids of the charts that were created (hidden ones coming back are not new).
    pub fn set_layout(&mut self, layout: LayoutId) -> Vec<String> {
        if layout == self.layout {
            return Vec::new();
        }
        let want = layout.len();
        // The active chart stays in sight: it takes the last place that is left.
        let at = self.charts.iter().position(|c| c.id == self.active).unwrap_or(0);
        if at >= want {
            let chart = self.charts.remove(at);
            self.charts.insert(want - 1, chart);
        }
        let mut created = Vec::new();
        while self.charts.len() < want {
            let mut chart = self.active().clone();
            chart.id = self.free_id();
            chart.drawings = Vec::new();
            if self.sync.get(SyncLink::Drawings) {
                chart.drawings = self.active().drawings.clone();
            }
            created.push(chart.id.clone());
            self.charts.push(chart);
        }
        let left = std::mem::replace(&mut self.layout, layout);
        let kept = self.sizes.iter().position(|s| s.0 == layout).map(|i| self.sizes.swap_remove(i).1);
        let old = std::mem::replace(&mut self.tracks, kept.unwrap_or_else(|| Tracks::even(layout)));
        if old != Tracks::even(left) {
            self.sizes.push((left, old));
        }
        self.maximized = None;
        created
    }

    /// Sets the market of chart `id` and its linked charts; returns the charts to reload.
    fn set_field(&mut self, id: &str, value: &str, link: SyncLink) -> Vec<String> {
        if value.is_empty() || self.chart(id).is_none() {
            return Vec::new();
        }
        let linked = self.sync.get(link);
        let shown = self.charts().len();
        let mut out = Vec::new();
        for (i, c) in self.charts.iter_mut().enumerate() {
            if c.id != id && !(linked && i < shown) {
                continue;
            }
            let field = if link == SyncLink::Symbol { &mut c.symbol } else { &mut c.timeframe };
            if field != value {
                *field = value.into();
                // Drawings belong to a symbol: the caller loads the new symbol's.
                if link == SyncLink::Symbol {
                    c.drawings.clear();
                }
                out.push(c.id.clone());
            }
        }
        out
    }

    pub fn set_symbol(&mut self, id: &str, symbol: &str) -> Vec<String> {
        self.set_field(id, symbol, SyncLink::Symbol)
    }

    pub fn set_timeframe(&mut self, id: &str, timeframe: &str) -> Vec<String> {
        self.set_field(id, timeframe, SyncLink::Timeframe)
    }

    /// The charts that show a ghost crosshair for a move on `from`.
    pub fn crosshair_targets(&self, from: &str) -> Vec<&Chart> {
        if !self.sync.get(SyncLink::Crosshair) {
            return Vec::new();
        }
        self.charts().iter().filter(|c| c.id != from).collect()
    }

    /// Takes chart `from`'s look to the others when style is linked; returns those that changed.
    pub fn sync_style(&mut self, from: &str) -> Vec<String> {
        let Some(source) = self.chart(from).cloned() else { return Vec::new() };
        if !self.sync.get(SyncLink::Style) {
            return Vec::new();
        }
        let config = shared_style(&source.rest);
        let mut out = Vec::new();
        for c in self.charts.iter_mut().filter(|c| c.id != from) {
            let before = c.rest.clone();
            if let Some(p) = source.rest.get("priceStyle") {
                c.rest.insert("priceStyle".into(), p.clone());
            }
            merge_style(&mut c.rest, &config);
            if c.rest != before {
                out.push(c.id.clone());
            }
        }
        out
    }

    /// Turns a link on or off. Turning drawings on merges them; nothing is deleted.
    pub fn set_sync(&mut self, link: SyncLink, on: bool) -> Vec<String> {
        self.sync.set(link, on);
        if !on {
            return Vec::new();
        }
        let active = self.active.clone();
        match link {
            SyncLink::Symbol => {
                let s = self.active().symbol.clone();
                self.set_field(&active, &s, link)
            }
            SyncLink::Timeframe => {
                let t = self.active().timeframe.clone();
                self.set_field(&active, &t, link)
            }
            SyncLink::Style => self.sync_style(&active),
            SyncLink::Drawings => self.merge_drawings(),
            SyncLink::Crosshair => Vec::new(),
        }
    }

    fn merge_drawings(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        let mut done: Vec<String> = Vec::new();
        for i in 0..self.charts.len() {
            let symbol = self.charts[i].symbol.clone();
            if done.contains(&symbol) {
                continue;
            }
            let group: Vec<usize> = (i..self.charts.len()).filter(|&j| self.charts[j].symbol == symbol).collect();
            let mut file = None;
            for &j in &group {
                file = Some(crate::drawings::merge(file, &self.charts[j].drawings));
            }
            let merged = file.map(|f| f.drawings).unwrap_or_default();
            for &j in &group {
                if self.charts[j].drawings != merged {
                    self.charts[j].drawings = merged.clone();
                    out.push(self.charts[j].id.clone());
                }
            }
            done.push(symbol);
        }
        out
    }

    /// Records chart `id`'s drawings after an edit; returns the peers that took them.
    pub fn set_drawings(&mut self, id: &str, drawings: Vec<Value>) -> Vec<String> {
        let linked = self.sync.get(SyncLink::Drawings);
        let Some(chart) = self.chart_mut(id) else { return Vec::new() };
        chart.drawings = drawings.clone();
        let symbol = chart.symbol.clone();
        let mut out = Vec::new();
        for c in self.charts.iter_mut().filter(|c| linked && c.id != id && c.symbol == symbol) {
            if c.drawings != drawings {
                c.drawings = drawings.clone();
                out.push(c.id.clone());
            }
        }
        out
    }

    /// Takes the active chart out into a window of its own. In a grid of several charts it
    /// leaves the grid; the only chart goes as a copy.
    pub fn pop_out(&mut self) -> Popped {
        let chart = self.active().clone();
        let mut popped = Popped { chart, before: None, after: None, swapped_with: None };
        let n = self.charts().len();
        let Some(smaller) = LayoutId::NAMED.into_iter().find(|l| l.len() + 1 == n) else { return popped };
        let id = popped.chart.id.clone();
        let last = self.charts()[n - 1].id.clone();
        if last != id {
            self.swap(&id, &last);
            popped.swapped_with = Some(last);
        }
        if let Some(other) = self.charts().iter().find(|c| c.id != id).map(|c| c.id.clone()) {
            self.set_active(&other);
        }
        popped.before = Some(self.layout);
        self.set_layout(smaller);
        popped.after = Some(smaller);
        popped
    }

    /// The popped window closed: its chart returns, unless the grid was changed meanwhile.
    pub fn bring_back(&mut self, popped: &Popped) -> bool {
        let (Some(before), Some(after)) = (popped.before, popped.after) else { return false };
        if self.layout != after {
            return false;
        }
        self.set_layout(before);
        let id = popped.chart.id.clone();
        if let Some(other) = &popped.swapped_with {
            self.swap(&id, other);
        }
        match self.chart_mut(&id) {
            Some(c) => {
                *c = popped.chart.clone();
                true
            }
            None => false,
        }
    }

    /// Reads a saved workspace field by field: a bad value takes its default and the rest loads.
    pub fn from_value(v: &Value) -> Self {
        let mut rest = object(Some(v));
        let layout = rest.remove("layout").and_then(|l| l.as_str().and_then(LayoutId::from_id)).unwrap_or_default();
        let mut charts: Vec<Chart> = Vec::new();
        for (i, c) in rest.remove("charts").as_ref().and_then(Value::as_array).into_iter().flatten().enumerate() {
            if !c.is_object() {
                continue;
            }
            let mut id = text(c.get("id")).unwrap_or_else(|| format!("c{}", i + 1));
            let mut n = 1;
            while charts.iter().any(|o| o.id == id) {
                id = format!("c{n}");
                n += 1;
            }
            charts.push(Chart::from_value(c, id));
        }
        let mut ws = Self::new("EURUSD", "60");
        if !charts.is_empty() {
            ws.charts = charts;
        }
        ws.active = text(rest.remove("activeCellId").as_ref()).unwrap_or_default();
        while ws.charts.len() < layout.len() {
            let mut chart = ws.charts[0].clone();
            chart.id = ws.free_id();
            chart.drawings = Vec::new();
            ws.charts.push(chart);
        }
        ws.layout = layout;
        if !ws.charts().iter().any(|c| c.id == ws.active) {
            ws.active = ws.charts[0].id.clone();
        }
        // By layout id. The first native builds wrote the sizes of the layout in use alone.
        let sizes = rest.remove("trackSizes");
        let read = |layout: LayoutId, v: &Value| {
            let even = Tracks::even(layout);
            let list = |key: &str, even: &[f32]| -> Vec<f32> {
                let Some(a) = v.get(key).and_then(Value::as_array) else { return even.to_vec() };
                let a: Vec<f32> = a.iter().filter_map(Value::as_f64).map(|f| f as f32).collect();
                let total: f32 = a.iter().sum();
                a.into_iter().map(|x| x / total).collect()
            };
            Tracks::checked(layout, list("cols", &even.cols), list("rows", &even.rows))
        };
        if let Some(own) = sizes.as_ref().filter(|s| s.get("cols").is_some_and(Value::is_array)) {
            ws.tracks = read(layout, own).unwrap_or_else(|| Tracks::even(layout));
        } else {
            ws.tracks = Tracks::even(layout);
            for (id, v) in sizes.as_ref().and_then(Value::as_object).into_iter().flatten() {
                let Some(tracks) = LayoutId::from_id(id).and_then(|l| Some((l, read(l, v)?))) else { continue };
                if tracks.0 == layout {
                    ws.tracks = tracks.1;
                } else {
                    ws.sizes.push(tracks);
                }
            }
        }
        ws.sync = SyncSettings::from_value(rest.remove("sync").as_ref());
        rest.remove("version");
        ws.rest = rest;
        ws
    }

    pub fn to_value(&self) -> Value {
        let mut m = self.rest.clone();
        m.insert("version".into(), json!(1));
        m.insert("layout".into(), json!(self.layout.id()));
        m.insert("activeCellId".into(), json!(self.active));
        m.insert("charts".into(), Value::Array(self.charts.iter().map(Chart::to_value).collect()));
        let own = (self.tracks != Tracks::even(self.layout)).then_some((self.layout, &self.tracks));
        let sizes: Map<String, Value> =
            self.sizes.iter().map(|(l, t)| (*l, t)).chain(own).map(|(l, t)| (l.id(), json!({ "cols": t.cols, "rows": t.rows }))).collect();
        if !sizes.is_empty() {
            m.insert("trackSizes".into(), Value::Object(sizes));
        }
        m.insert("sync".into(), self.sync.to_value());
        Value::Object(m)
    }
}

/// The part of a chart's `rendererConfig` every chart shares: all but the marks of its own trades.
pub(crate) fn shared_style(rest: &Map<String, Value>) -> Map<String, Value> {
    let mut config = object(rest.get("rendererConfig"));
    config.remove("trades");
    config
}

/// Writes a [`shared_style`] over a chart's `rendererConfig`.
pub(crate) fn merge_style(rest: &mut Map<String, Value>, config: &Map<String, Value>) {
    let mut mine = object(rest.get("rendererConfig"));
    mine.extend(config.clone());
    if !mine.is_empty() {
        rest.insert("rendererConfig".into(), Value::Object(mine));
    }
}
