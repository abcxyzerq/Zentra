#![forbid(unsafe_code)]

//! Zentra's own indicators behind one interface: bars in (plus comparison bars the indicator asks
//! for, plus "now"), drawings in time or bar index and price out, alerts as data.

macro_rules! descriptor {
    ($id:expr, $title:expr, $short:expr, $multi:expr, $clock:expr, $inputs:path, $ty:ty) => {
        $crate::Descriptor { type_id: $id, title: $title, short_title: $short, multi_instance: $multi, clock: $clock, inputs: $inputs, create: || Box::new(<$ty>::default()) }
    };
}

#[cfg(local_indicators)]
pub mod local;
pub mod shared;
pub mod smt;
pub mod symbols;
pub mod visible_profile;
pub mod volume_profile;

use std::collections::HashMap;
pub use zentra_core::{InputValue, LineStyle, Ohlcv};

pub type Inputs = HashMap<String, InputValue>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputType {
    Int,
    Float,
    Bool,
    String,
    Color,
    Session,
    Timeframe,
    Symbol,
}

/// One setting of an indicator, as the settings dialog lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub key: std::string::String,
    pub title: &'static str,
    pub kind: InputType,
    pub default: InputValue,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub options: Vec<&'static str>,
    pub group: &'static str,
    pub inline: std::string::String,
    pub tooltip: &'static str,
}

impl Input {
    fn new(key: impl Into<std::string::String>, title: &'static str, kind: InputType, default: InputValue) -> Self {
        Self { key: key.into(), title, kind, default, min: None, max: None, step: None, options: Vec::new(), group: "", inline: Default::default(), tooltip: "" }
    }
    pub(crate) fn int(key: impl Into<std::string::String>, title: &'static str, v: i64) -> Self {
        Self::new(key, title, InputType::Int, InputValue::Int(v))
    }
    pub(crate) fn float(key: impl Into<std::string::String>, title: &'static str, v: f64) -> Self {
        Self::new(key, title, InputType::Float, InputValue::Float(v))
    }
    pub(crate) fn bool(key: impl Into<std::string::String>, title: &'static str, v: bool) -> Self {
        Self::new(key, title, InputType::Bool, InputValue::Bool(v))
    }
    pub(crate) fn text(key: impl Into<std::string::String>, title: &'static str, v: &str) -> Self {
        Self::new(key, title, InputType::String, InputValue::Str(v.into()))
    }
    pub(crate) fn color(key: impl Into<std::string::String>, title: &'static str, v: impl Into<std::string::String>) -> Self {
        Self::new(key, title, InputType::Color, InputValue::Color(v.into()))
    }
    pub(crate) fn session(key: impl Into<std::string::String>, title: &'static str, v: &str) -> Self {
        Self::new(key, title, InputType::Session, InputValue::Str(v.into()))
    }
    pub(crate) fn timeframe(key: impl Into<std::string::String>, title: &'static str, v: &str) -> Self {
        Self::new(key, title, InputType::Timeframe, InputValue::Str(v.into()))
    }
    pub(crate) fn symbol(key: impl Into<std::string::String>, title: &'static str) -> Self {
        Self::new(key, title, InputType::Symbol, InputValue::Str(Default::default()))
    }
    pub(crate) fn range(mut self, min: f64, max: f64) -> Self {
        (self.min, self.max) = (Some(min), Some(max));
        self
    }
    pub(crate) fn min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }
    pub(crate) fn step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }
    pub(crate) fn options(mut self, o: &[&'static str]) -> Self {
        self.options = o.to_vec();
        self
    }
    pub(crate) fn group(mut self, g: &'static str) -> Self {
        self.group = g;
        self
    }
    pub(crate) fn inline(mut self, i: impl Into<std::string::String>) -> Self {
        self.inline = i.into();
        self
    }
    pub(crate) fn tip(mut self, t: &'static str) -> Self {
        self.tooltip = t;
        self
    }
}

pub fn default_inputs(schema: &[Input]) -> Inputs {
    schema.iter().map(|i| (i.key.clone(), i.default.clone())).collect()
}

/// Saved plain JSON values as inputs; anything that is not a string, number or boolean is skipped.
pub fn inputs_from_json(value: &serde_json::Value) -> Inputs {
    use serde_json::Value;
    let Some(map) = value.as_object() else { return Inputs::new() };
    map.iter()
        .filter_map(|(k, v)| {
            let v = match v {
                Value::Bool(b) => InputValue::Bool(*b),
                Value::Number(n) => n.as_i64().map(InputValue::Int).or_else(|| n.as_f64().map(InputValue::Float))?,
                Value::String(s) => InputValue::Str(s.clone()),
                _ => return None,
            };
            Some((k.clone(), v))
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum XLoc {
    /// x is a time in ms.
    #[default]
    Time,
    /// x is a bar index; it may lie past the last bar.
    Bar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextSize {
    Auto,
    Tiny,
    Small,
    #[default]
    Normal,
    Large,
    Huge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LabelStyle {
    /// Text only, centred on the point.
    #[default]
    None,
    /// The label sits below the point.
    Up,
    /// The label sits above the point.
    Down,
    /// The label sits right of the point.
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum YLoc {
    #[default]
    Price,
    /// Pinned to the top of the pane; y is unused.
    Top,
    /// Pinned to the bottom of the pane; y is unused.
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoxShape {
    pub id: String,
    pub xloc: XLoc,
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub bg: Option<String>,
    pub border: Option<String>,
    pub text: Option<String>,
    pub text_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    pub id: String,
    pub xloc: XLoc,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    /// Extended without end in both directions.
    pub extend_both: bool,
    pub color: String,
    pub width: f64,
    pub style: LineStyle,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Label {
    pub id: String,
    pub xloc: XLoc,
    pub x: f64,
    pub y: f64,
    pub yloc: YLoc,
    pub text: String,
    pub style: LabelStyle,
    pub text_color: String,
    /// Background fill; `None` draws the text alone.
    pub bg: Option<String>,
    pub size: TextSize,
    pub monospace: bool,
    pub italic: bool,
    pub tooltip: Option<String>,
}

/// A band between two lines, named by their ids.
#[derive(Debug, Clone, PartialEq)]
pub struct LineFill {
    pub id: String,
    pub line1: String,
    pub line2: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    pub text: String,
    pub text_color: Option<String>,
    pub bg: Option<String>,
    pub size: TextSize,
    pub monospace: bool,
    pub bold: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub id: String,
    /// `top_right`, `bottom_center`, …
    pub position: String,
    pub frame_color: String,
    pub frame_width: f64,
    pub border_color: String,
    pub cells: Vec<Vec<Cell>>,
}

/// One window as traded: from its start to its end time, its high and low.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MacroWindow {
    pub start: i64,
    pub end: i64,
    pub high: f64,
    pub low: f64,
}

/// What the painter draws: the windows and how. The two lines sit `gap` pixels outside the range,
/// the label 6 pixels past the top line.
#[derive(Debug, Clone, PartialEq)]
pub struct MacroLayer {
    pub windows: Vec<MacroWindow>,
    pub gap: f64,
    pub color: String,
    pub style: LineStyle,
    pub width: f64,
    pub label: Option<String>,
    pub label_px: f64,
    pub text_color: String,
}

/// Bars an indicator wants. The caller resolves the symbol and fetches.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub symbol: String,
    pub timeframe: String,
    pub limit: usize,
    pub from: Option<i64>,
    pub to: Option<i64>,
}

/// Requests answered together, through [`Indicator::supply`] with this id.
#[derive(Debug, Clone, PartialEq)]
pub struct Fetch {
    pub id: u64,
    pub requests: Vec<Request>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Output {
    pub boxes: Vec<BoxShape>,
    pub lines: Vec<Line>,
    pub labels: Vec<Label>,
    pub fills: Vec<LineFill>,
    pub tables: Vec<Table>,
    pub macros: Option<MacroLayer>,
    pub profiles: Option<volume_profile::ProfileLayer>,
    /// Counted by the chart from the bars on screen.
    pub visible: Option<visible_profile::VisibleProfile>,
    pub alerts: Vec<String>,
    /// Asked once; answer with [`Indicator::supply`], then update again.
    pub fetch: Vec<Fetch>,
    /// Live bars wanted through [`Indicator::stream_bar`] while this is set.
    pub stream: Option<Request>,
}

#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    /// Oldest first; the last one is still forming when `live`.
    pub bars: &'a [Ohlcv],
    pub symbol: &'a str,
    pub timeframe: &'a str,
    /// False in a replay.
    pub live: bool,
    pub now_ms: i64,
}

/// One instance per chart, symbol and timeframe: build a new one when either of those changes.
pub trait Indicator {
    fn set_inputs(&mut self, inputs: &Inputs, timeframe: &str);
    /// The last bar changed or bars were added: only what needs it is folded again. Alerts come only from here.
    fn update(&mut self, ctx: &Context) -> Output;
    /// Forget what was folded from the chart's bars and draw from the start, without alerts.
    fn compute(&mut self, ctx: &Context) -> Output {
        self.reset();
        self.update(ctx)
    }
    fn reset(&mut self) {}
    /// One list of bars per request of the fetch, in order; empty for one that failed. Stale ids are ignored.
    fn supply(&mut self, _ctx: &Context, _id: u64, _bars: Vec<Vec<Ohlcv>>) {}
    fn stream_bar(&mut self, _bar: Ohlcv) {}
    /// Shown again after being hidden.
    fn resume(&mut self) {}
}

pub struct Descriptor {
    pub type_id: &'static str,
    pub title: &'static str,
    pub short_title: &'static str,
    pub multi_instance: bool,
    /// Wants an update every second on a live chart.
    pub clock: bool,
    pub inputs: fn() -> Vec<Input>,
    create: fn() -> Box<dyn Indicator>,
}

impl Descriptor {
    pub fn create(&self, inputs: &Inputs, timeframe: &str) -> Box<dyn Indicator> {
        let mut out = (self.create)();
        out.set_inputs(inputs, timeframe);
        out
    }
}

/// Every indicator of the desktop: those of this repository, then those of this computer alone.
pub fn catalogue() -> Vec<Descriptor> {
    let mut all = built_in();
    all.extend(local_indicators());
    all
}

/// The indicators kept on this computer; none in a public build.
pub fn local_indicators() -> Vec<Descriptor> {
    #[cfg(local_indicators)]
    return local::catalogue();
    #[cfg(not(local_indicators))]
    Vec::new()
}

/// A saved workspace whose old session script gives way to the local indicators that replaced it;
/// `None` leaves it as it is.
pub fn add_session_indicators(_raw: &str) -> Option<String> {
    #[cfg(local_indicators)]
    return local::migrate::add_session_indicators(_raw);
    #[cfg(not(local_indicators))]
    None
}

fn built_in() -> Vec<Descriptor> {
    vec![
        descriptor!(smt::TYPE, "SMT Divergence", "SMT", true, false, smt::inputs, smt::SmtIndicator),
        descriptor!(volume_profile::TYPE, "Session Volume Profile", "SVP", false, false, volume_profile::inputs, volume_profile::VolumeProfile),
        descriptor!(visible_profile::TYPE, "Visible Range Volume Profile", "VRVP", false, false, visible_profile::inputs, visible_profile::Visible),
    ]
}
