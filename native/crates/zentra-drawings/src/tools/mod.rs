//! The tool table. Every tool is one function from a drawing and a view to commands.

mod extras;
mod fib;
mod label;
mod lines;
mod mach;
mod magnifier;
mod opt;
mod position;
mod volume;
mod patterns;
mod shapes;
mod trading;
mod zones;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use zentra_core::Ohlcv;

use crate::geometry::{Pt, Rect, clip_line, dist_to_segment, pt};
use crate::model::{Drawing, DrawingStyle};
use crate::project::View;
use crate::shape::{CLIP_MARGIN, Cmd, Color, Dash, Face, Kind, Out, Stroke, hit_test, text_box, turned, unturn};

pub use mach::DEPTH;
pub use magnifier::{finer_timeframes, magnifier_timeframe};
pub use shapes::GLYPHS;
use fib::levels;

pub use fib::{TIME_LEVELS, default_levels, retracement_set};
pub use opt::{grouped, price_tag};
pub use position::{POSITION_STATS, default_position, move_handle, position_stats, simulate, snap};
pub use trading::ruler_text;
pub use volume::{Profile, volume_profile, vwap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Lines,
    Channels,
    Pitchforks,
    Fibonacci,
    PriceAction,
    Gann,
    Geometry,
    Patterns,
    Elliott,
    Harmonics,
    Brushes,
    Arrows,
    Shapes,
    Annotations,
    /// Measurements.
    Trading,
    Volume,
    Icons,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interaction {
    Click,
    /// Press-drag-release or two clicks.
    Drag,
    /// Records while the button is down.
    Freehand,
}

/// Controls that have an effect on a tool.
pub const COLOR: u8 = 1;
pub const WIDTH: u8 = 2;
pub const DASH: u8 = 4;
pub const FILL: u8 = 8;
pub const TEXT: u8 = 16;
pub const EXTEND: u8 = 32;
pub const LEVELS: u8 = 64;
const LINE: u8 = COLOR | WIDTH | DASH;

/// `style.choice` of a fair value gap saved as one point: the gap is found from the bars.
pub const DETECT: &str = "detect";

pub struct Tool {
    pub id: &'static str,
    pub group: Group,
    /// Points needed; 0 for a path of any length.
    pub points: usize,
    pub interaction: Interaction,
    pub fields: u8,
    pub name_id: &'static str,
    pub name: &'static str,
    draw: fn(&Ctx, &mut Out),
}

impl Tool {
    pub fn label(&self) -> &'static str {
        crate::msg(self.name_id, self.name)
    }
    /// Fewest anchors a stored drawing needs.
    pub fn min_anchors(&self) -> usize {
        match self.id {
            "position" | "shortposition" => 3,
            // One saved with a single point stays readable.
            "comment" => 1,
            _ if self.points == 0 => 2,
            _ => self.points,
        }
    }
    /// Brush strokes move as a whole and show no handles.
    pub fn has_handles(&self) -> bool {
        self.id != "highlighter"
    }
}

macro_rules! tools {
    ($($id:literal $group:ident $points:literal $how:ident $fields:expr, $name:literal => $draw:expr;)*) => {
        pub static TOOLS: &[Tool] = &[$(Tool {
            id: $id,
            group: Group::$group,
            points: $points,
            interaction: Interaction::$how,
            fields: $fields,
            name_id: concat!("drawing.tool.", $id),
            name: $name,
            draw: $draw,
        }),*];
    };
}

tools! {
    "trendline" Lines 2 Click LINE | TEXT, "Trend Line" => lines::trendline;
    "hline" Lines 1 Click LINE | TEXT, "Horizontal Line" => lines::hline;
    "ray" Lines 2 Click LINE, "Ray" => lines::ray;
    "extended-line" Lines 2 Click LINE, "Extended Line" => lines::extended;
    "vline" Lines 1 Click LINE | TEXT, "Vertical Line" => lines::vline;
    "hray" Lines 1 Click LINE | TEXT, "Horizontal Ray" => lines::hray;
    "crossline" Lines 1 Click LINE, "Cross Line" => lines::crossline;
    "info-line" Lines 2 Click LINE | EXTEND, "Info Line" => lines::info;
    "trend-angle" Lines 2 Click LINE, "Trend Angle" => lines::trend_angle;
    "parallel-channel" Channels 3 Click LINE | FILL | EXTEND, "Parallel Channel" => lines::parallel_channel;
    "disjoint-channel" Channels 4 Click LINE | FILL, "Disjoint Channel" => lines::disjoint_channel;
    "flat-channel" Channels 3 Click LINE | FILL, "Flat Top/Bottom" => lines::flat_channel;
    "regression-trend" Channels 2 Click LINE | FILL | EXTEND, "Linear Regression" => lines::regression;
    "pitchfork" Pitchforks 3 Click LINE | FILL | EXTEND, "Pitchfork" => lines::pitchfork;
    "schiff-pitchfork" Pitchforks 3 Click LINE | FILL | EXTEND, "Schiff Pitchfork" => lines::schiff;
    "modified-schiff-pitchfork" Pitchforks 3 Click LINE | FILL | EXTEND, "Modified Schiff Pitchfork" => lines::modified_schiff;
    "inside-pitchfork" Pitchforks 3 Click LINE | FILL | EXTEND, "Inside Pitchfork" => lines::inside;
    "fib-retracement" Fibonacci 2 Click LINE | LEVELS | EXTEND, "Fib Retracement" => fib::retracement;
    "fib-ext" Fibonacci 2 Click LINE | LEVELS | EXTEND, "Fib Extension" => fib::extension_two;
    "fib-extension" Fibonacci 3 Click LINE | LEVELS | EXTEND, "Trend-Based Fib Extension" => fib::extension;
    "fib-ratio-fan" Fibonacci 2 Click WIDTH | LEVELS, "Fib Fan" => fib::ratio_fan;
    "fib-time-zones" Fibonacci 2 Click LINE, "Fib Time Zones" => fib::time_zones;
    "fib-channel" Fibonacci 3 Click LINE | LEVELS | EXTEND, "Fib Channel" => fib::channel;
    "fib-fan" Fibonacci 2 Click LINE, "Fib Speed Resistance Fan" => fib::fan;
    "fib-trend-time" Fibonacci 3 Click WIDTH | LEVELS, "Trend-Based Fib Time" => fib::time_zones;
    "fib-circles" Fibonacci 2 Click LINE, "Fib Circles" => fib::circles;
    "fib-arcs" Fibonacci 2 Click LINE, "Fib Speed Resistance Arcs" => fib::arcs;
    "fib-wedge" Fibonacci 3 Click LINE, "Fib Wedge" => fib::wedge;
    "fib-spiral" Fibonacci 2 Click LINE, "Fib Spiral" => fib::spiral;
    "fvg" PriceAction 1 Click COLOR, "Fair Value Gap" => zones::gap;
    "order-block" PriceAction 1 Click COLOR, "Order Block" => zones::price_zone;
    "liquidity" PriceAction 1 Click LINE, "Liquidity" => zones::liquidity;
    "gann-fan" Gann 2 Click LINE, "Gann Fan" => fib::gann_fan;
    "gann-box" Gann 2 Click LINE | FILL, "Gann Box" => fib::gann_box;
    "gann-square" Gann 2 Click LINE | FILL, "Gann Square" => fib::gann_square;
    "dedekind" Geometry 2 Drag LINE | TEXT, "Dedekind Tessellation" => mach::dedekind;
    "sonic" Geometry 2 Drag LINE | LEVELS | TEXT, "Sonic" => mach::waves;
    "supersonic" Geometry 2 Drag LINE | LEVELS | TEXT, "Supersonic" => mach::waves;
    "golden-sonic" Geometry 2 Drag LINE | LEVELS | TEXT, "Golden Sonic" => mach::waves;
    "golden-supersonic" Geometry 2 Drag LINE | LEVELS | TEXT, "Golden Supersonic" => mach::waves;
    "xabcd" Patterns 5 Click LINE | FILL, "XABCD Pattern" => patterns::xabcd;
    "abcd" Patterns 4 Click LINE, "ABCD Pattern" => patterns::abcd;
    "head-shoulders" Patterns 7 Click LINE, "Head & Shoulders" => patterns::head_shoulders;
    "elliott-impulse" Elliott 5 Click LINE, "Elliott Impulse Wave (1-5)" => patterns::impulse;
    "elliott-correction" Elliott 3 Click LINE, "Elliott Correction Wave (ABC)" => patterns::correction;
    "gartley" Harmonics 5 Click LINE | FILL, "Gartley" => patterns::gartley;
    "bat" Harmonics 5 Click LINE | FILL, "Bat" => patterns::bat;
    "butterfly" Harmonics 5 Click LINE | FILL, "Butterfly" => patterns::butterfly;
    "crab" Harmonics 5 Click LINE | FILL, "Crab" => patterns::crab;
    "shark" Harmonics 5 Click LINE | FILL, "Shark" => patterns::shark;
    "cypher" Harmonics 5 Click LINE | FILL, "Cypher" => patterns::cypher;
    "position" Trading 1 Click COLOR, "Long Position" => position::position;
    "shortposition" Trading 1 Click COLOR, "Short Position" => position::position;
    "date-price-range" Trading 2 Click COLOR, "Date & Price Range" => trading::date_price_range;
    "magnifier" Trading 2 Drag LINE, "Magnifier" => magnifier::magnifier;
    "price-range" Trading 2 Click COLOR, "Price Range" => trading::price_range;
    "date-range" Trading 2 Click COLOR, "Date Range" => trading::date_range;
    "anchored-vwap" Volume 1 Click LINE, "Anchored VWAP" => volume::anchored_vwap;
    "anchored-vp" Volume 1 Click COLOR, "Anchored Volume Profile" => volume::profile;
    "fixed-range-vp" Volume 2 Click COLOR, "Fixed Range Volume Profile" => volume::profile;
    "brush" Brushes 2 Freehand LINE, "Brush" => shapes::polyline;
    "highlighter" Brushes 2 Freehand COLOR | WIDTH, "Highlighter" => shapes::highlighter;
    "arrow-line" Arrows 2 Click LINE, "Arrow" => shapes::arrow_line;
    "arrow-up" Arrows 1 Click COLOR, "Arrow Mark Up" => shapes::arrow_up;
    "arrow-down" Arrows 1 Click COLOR, "Arrow Mark Down" => shapes::arrow_down;
    "rect" Shapes 2 Drag LINE | FILL, "Rectangle" => shapes::rect;
    "ellipse" Shapes 2 Drag LINE | FILL, "Ellipse" => shapes::ellipse;
    "triangle" Shapes 3 Click LINE | FILL, "Triangle" => shapes::triangle;
    "polyline" Shapes 0 Click LINE, "Polyline" => shapes::polyline;
    "circle" Shapes 2 Drag LINE | FILL, "Circle" => shapes::circle;
    "rotated-rect" Shapes 3 Click LINE | FILL, "Rotated Rectangle" => shapes::rotated_rect;
    "path" Shapes 0 Click LINE | TEXT, "Path" => shapes::polyline;
    "arc" Shapes 3 Click LINE, "Arc" => shapes::arc_tool;
    "curve" Shapes 3 Click LINE, "Curve" => shapes::curve;
    "text" Annotations 1 Click COLOR | TEXT, "Text" => shapes::text;
    "callout" Annotations 2 Click COLOR | FILL | TEXT, "Callout" => shapes::callout;
    "note" Annotations 1 Click LINE | FILL | TEXT, "Note" => shapes::note;
    "price-note" Annotations 2 Click LINE | FILL, "Price Note" => shapes::price_note;
    "comment" Annotations 2 Click COLOR | FILL | TEXT, "Comment" => shapes::comment;
    "price-label" Annotations 1 Click COLOR, "Price Label" => shapes::price_label;
    "signpost" Annotations 2 Click LINE | FILL | TEXT, "Signpost" => shapes::signpost;
    "flag-mark" Icons 1 Click COLOR | TEXT, "Flag" => shapes::glyph;
    "icon" Icons 1 Click COLOR | TEXT, "Icon" => shapes::glyph;
}

pub fn tool(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.id == id)
}

/// The first `n` circles of a sonic tool.
pub fn sonic_circles(n: u32) -> Vec<crate::model::Level> {
    let base = mach::sonic_levels();
    let n = n as usize;
    (0..n.max(base.len()))
        .map(|i| crate::model::Level { value: (i + 1) as f64, visible: (i >= n).then_some(false), ..base[i % base.len()].clone() })
        .collect()
}

/// The width a new drawing's line has, as the reference toolbars show it.
fn line_width(id: &str) -> f64 {
    match id {
        "highlighter" => 14.0,
        "anchored-vwap" | "arc" | "brush" | "circle" | "curve" | "disjoint-channel" | "ellipse" | "flat-channel" | "hray" | "info-line"
        | "parallel-channel" | "path" | "polyline" | "ray" | "rect" | "rotated-rect" | "triangle" | "extended-line"
        | "arrow-line" | "trend-angle" | "pitchfork" | "schiff-pitchfork" | "modified-schiff-pitchfork"
        | "inside-pitchfork" | "fib-spiral" | "gann-box" => 2.0,
        _ => 1.0,
    }
}

/// Blue of a new drawing.
const BLUE: &str = "#38c0fd";

/// Style a new drawing of this tool starts with.
pub fn default_style(id: &str) -> DrawingStyle {
    let s = |v: &str| Some(v.to_string());
    let mut st = DrawingStyle { levels: default_levels(id), line_width: Some(line_width(id)), ..DrawingStyle::default() };
    let color = match id {
        // Coloured by what they find, or by the background.
        "position" | "shortposition" | "order-block" | "fvg" | "anchored-vp" | "fixed-range-vp" | "date-price-range" | "price-range"
        | "date-range" | "magnifier" => "",
        "regression-trend" => "#787b86",
        "anchored-vwap" => "#5b9cf6",
        "arrow-up" => "#089981",
        "arrow-down" => "#f23645",
        "flag-mark" => "#2962ff",
        "highlighter" => "#ff5d0059",
        "liquidity" => "#ff9800",
        _ => BLUE,
    };
    st.color = (!color.is_empty()).then(|| color.to_string());
    let dashed = matches!(id, "fib-time-zones" | "fib-trend-time");
    st.line_style = s(if dashed { "dashed" } else { "solid" });
    let shade = |st: &mut DrawingStyle, a: u8| {
        st.fill_color = s(BLUE);
        st.fill_opacity = Some(f64::from(a) / 255.0);
    };
    match id {
        "ray" => st.extend_right = Some(true),
        "extended-line" => (st.extend_left, st.extend_right) = (Some(true), Some(true)),
        "hline" => st.show_prices = Some(true),
        "rect" => {
            shade(&mut st, 0x26);
            st.show_midline = Some(true);
        }
        "rotated-rect" | "arc" => shade(&mut st, 0x26),
        "parallel-channel" | "flat-channel" | "disjoint-channel" | "ellipse" | "circle" | "triangle" => shade(&mut st, 0x1a),
        "callout" | "note" | "price-note" | "comment" | "price-label" | "signpost" => shade(&mut st, 0xd9),
        "sonic" | "supersonic" => st.levels = Some(mach::sonic_levels()),
        "golden-sonic" | "golden-supersonic" => st.levels = Some(mach::golden_levels()),
        "text" => st.font_size = Some(22.0),
        _ => {}
    }
    match id {
        "fvg" => st.choice = s(DETECT),
        "text" => st.text = s("Text"),
        "callout" => st.text = s(crate::msg("drawing.text.callout", "Callout")),
        "comment" => st.text = s(crate::msg("drawing.text.comment", "Comment")),
        "note" => st.text = s(crate::msg("drawing.text.note", "Note")),
        "signpost" => st.text = s(crate::msg("drawing.text.signpost", "Signpost")),
        _ => {}
    }
    st
}

/// The values a tool's own setting offers, as `(value, label)`, and the one in use. Empty for
/// tools without one.
pub fn choices(d: &Drawing, interval_ms: f64) -> (Vec<(&'static str, &'static str)>, String) {
    let chosen = d.style.choice.as_deref();
    match d.tool.as_str() {
        "dedekind" => (
            ["6", "12", "24", "36", "48"].map(|v| (v, v)).to_vec(),
            format!("n={}", chosen.unwrap_or("24")),
        ),
        "magnifier" => {
            let auto = crate::msg("drawing.magnifier.auto", "Auto");
            let current = chosen.and_then(|c| finer_timeframes(interval_ms).find(|t| t.0 == c));
            let list = std::iter::once(("auto", auto)).chain(finer_timeframes(interval_ms)).collect();
            (list, current.map_or(auto, |t| t.1).to_string())
        }
        "icon" | "flag-mark" => {
            let own = if d.tool == "flag-mark" { "flag" } else { "star" };
            let shape = |v: &str| GLYPHS.iter().find(|g| g.0 == v).map_or("★", |g| g.1);
            (GLYPHS.to_vec(), shape(chosen.unwrap_or(own)).to_string())
        }
        _ => (Vec::new(), String::new()),
    }
}

type Cached = (String, Rc<Vec<f64>>);

/// Numbers that are costly to compute, kept until bars or anchors change.
#[derive(Default)]
pub struct Cache {
    values: RefCell<HashMap<String, Cached>>,
    /// Bars of finer timeframes of the same symbol, for the magnifier.
    finer: RefCell<HashMap<String, Rc<Vec<Ohlcv>>>>,
}

impl Cache {
    fn get(&self, id: &str, key: String, build: impl FnOnce() -> Vec<f64>) -> Rc<Vec<f64>> {
        if let Some((k, v)) = self.values.borrow().get(id)
            && *k == key
        {
            return v.clone();
        }
        let v = Rc::new(build());
        self.values.borrow_mut().insert(id.to_string(), (key, v.clone()));
        v
    }
    pub fn clear(&self) {
        self.values.borrow_mut().clear();
        self.finer.borrow_mut().clear();
    }
    pub fn set_finer(&self, timeframe: &str, bars: Vec<Ohlcv>) {
        self.finer.borrow_mut().insert(timeframe.to_string(), Rc::new(bars));
    }
    pub fn finer(&self, timeframe: &str) -> Option<Rc<Vec<Ohlcv>>> {
        self.finer.borrow().get(timeframe).cloned()
    }
}

pub(crate) struct Ctx<'a, 'v> {
    pub d: &'a Drawing,
    pub v: &'a View<'v>,
    pub p: Vec<Pt>,
    pub cache: &'a Cache,
}

impl Ctx<'_, '_> {
    pub fn color_or(&self, value: &Option<String>, fallback: &str) -> Color {
        value.as_deref().and_then(Color::hex).or_else(|| Color::hex(fallback)).unwrap_or(crate::shape::WHITE)
    }
    pub fn color(&self) -> Color {
        self.color_or(&self.d.style.color, BLUE)
    }
    pub fn width(&self) -> f64 {
        self.d.style.line_width.filter(|w| w.is_finite()).unwrap_or(1.0).clamp(0.5, 60.0)
    }
    pub fn dash(&self) -> Dash {
        Dash::named(self.d.style.line_style.as_deref())
    }
    pub fn stroke(&self) -> Stroke {
        Stroke { color: self.color(), width: self.width(), dash: self.dash() }
    }
    pub fn ext(&self) -> (bool, bool) {
        (self.d.style.extend_left.unwrap_or(false), self.d.style.extend_right.unwrap_or(false))
    }
    /// Bars from the first point to the second.
    pub fn bars_between(&self) -> f64 {
        self.v.index_of_time(self.d.anchors[1].time_ms) - self.v.index_of_time(self.d.anchors[0].time_ms)
    }
    pub fn a_price(&self, i: usize) -> f64 {
        self.d.anchors[i].price
    }
    pub fn rect(&self) -> crate::geometry::Rect {
        self.v.rect
    }
    pub fn pane_span(&self, x: f64) -> (Pt, Pt) {
        (pt(x, self.v.rect.y), pt(x, self.v.rect.bottom()))
    }
}

fn context<'a, 'v>(d: &'a Drawing, v: &'a View<'v>, cache: &'a Cache) -> Ctx<'a, 'v> {
    Ctx { d, v, p: d.anchors.iter().map(|a| v.point(*a)).collect(), cache }
}

/// Screen points of the handles: the anchors, except where a tool puts them elsewhere.
pub fn handle_points(d: &Drawing, view: &View, cache: &Cache) -> Vec<Pt> {
    let c = context(d, view, cache);
    let own = match d.tool.as_str() {
        _ if d.anchors.is_empty() || view.bars.is_empty() => None,
        "position" | "shortposition" => position::handles(&c),
        "rect" => shapes::rect_handles(&c),
        "gann-box" => shapes::rect_handles(&c).map(|h| h[..4].to_vec()),
        "dedekind" if c.p.len() == 2 => {
            let r = shapes::span(c.p[0], c.p[1]);
            Some(vec![pt(r.x, r.y), pt(r.right(), r.bottom())])
        }
        "vline" => Some(vec![pt(c.p[0].x, view.bottom - 5.0)]),
        "parallel-channel" | "flat-channel" => lines::channel_handles(&c),
        "regression-trend" => lines::regression_handles(&c),
        "anchored-vwap" => volume::vwap_handle(&c),
        "anchored-vp" | "fixed-range-vp" => volume::profile_handles(&c),
        "order-block" => zones::zone_handle(&c),
        "fvg" if c.p.len() == 1 => zones::zone_handle(&c),
        "liquidity" => zones::liquidity_handle(&c),
        "callout" | "comment" | "price-note" | "signpost" => Some(vec![c.p[0]]),
        "brush" => Some(vec![c.p[0], c.p[c.p.len() - 1]]),
        "trendline" if d.style.middle_point == Some(true) && c.p.len() == 2 => Some(vec![c.p[0], c.p[1], c.p[0].mid(c.p[1])]),
        _ => None,
    };
    own.unwrap_or_else(|| c.p.clone())
}

/// Tools whose typed words stand on a plate of their own.
pub fn on_plate(tool: &str) -> bool {
    matches!(tool, "callout" | "comment" | "note" | "signpost")
}

/// The box around the letters typed on a drawing, before their turn. None for a drawing without any.
fn words_box(d: &Drawing, view: &View, cache: &Cache) -> Option<(Rect, Face)> {
    let cmds = if on_plate(&d.tool) {
        commands(d, view, cache)
    } else if d.anchors.is_empty() || view.bars.is_empty() || !shown_on(&d.style, view.interval) || tool(&d.tool).is_none() || UNLABELLED.contains(&d.tool.as_str()) {
        return None;
    } else {
        let c = context(d, view, cache);
        let mut out = Out::new(view.rect);
        label::paint(&c, &mut out, c.p.first().copied());
        out.cmds
    };
    cmds.iter()
        .filter_map(|c| match &c.kind {
            Kind::Text { pos, content, size, h, v, face, .. } => Some((text_box(*pos, content, *size, *h, *v, *face), *face)),
            Kind::Path { .. } => None,
        })
        .reduce(|(a, face), (b, _)| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            (Rect { x, y, w: a.right().max(b.right()) - x, h: a.bottom().max(b.bottom()) - y }, face)
        })
}

/// Whether `at` is on the letters typed on a drawing. No room is added: beside them are the body
/// and the handles, which move it.
pub fn on_words(d: &Drawing, view: &View, cache: &Cache, at: Pt) -> bool {
    words_box(d, view, cache).is_some_and(|(area, face)| area.contains(unturn(at, face)))
}

/// Where the words of a drawing are typed on the chart: its plate, or the lines of its text;
/// `empty` stands in for a text without letters.
pub fn typing_area(d: &Drawing, view: &View, cache: &Cache, empty: &str) -> Option<Rect> {
    if d.anchors.is_empty() || view.bars.is_empty() {
        return None;
    }
    let c = context(d, view, cache);
    if d.tool == "callout" {
        return bounds(d, view, cache);
    }
    let words = d.style.text.as_deref().filter(|t| !t.is_empty()).unwrap_or(empty);
    let (size, tall) = (c.size(), label::line_height(c.size()));
    let w = words.split('\n').map(|l| crate::shape::text_width(l, size, c.face())).fold(8.0, f64::max);
    let h = tall * words.split('\n').count() as f64;
    if d.tool == "note" {
        return Some(Rect { x: c.p[0].x, y: c.p[0].y, w: w + 20.0, h: h + 10.0 });
    }
    let centred = |at: Pt, w: f64, h: f64| Rect { x: at.x - w * 0.5, y: at.y - h * 0.5, w, h };
    if on_plate(&d.tool) {
        return Some(centred(c.p.get(1).copied().unwrap_or(c.p[0].add(pt(0.0, -40.0))), w + 22.0, h + 12.0));
    }
    if d.tool != "text" {
        let mut shown = d.clone();
        shown.style.text = Some(words.to_string());
        // A box too small for its words shows none: they are typed in its middle.
        let area = words_box(&shown, view, cache).or_else(|| Some((bounds(d, view, cache)?, Face::default())));
        return area.map(|(r, face)| centred(turned(pt(r.x + r.w * 0.5, r.y + r.h * 0.5), face), w, h));
    }
    Some(Rect { x: c.p[0].x + 2.0, y: c.p[0].y + 2.0 - (tall - size) * 0.5, w, h })
}

/// The box around a drawing its toolbar stands clear of.
pub fn bounds(d: &Drawing, view: &View, cache: &Cache) -> Option<Rect> {
    if d.anchors.is_empty() || view.bars.is_empty() {
        return None;
    }
    let c = context(d, view, cache);
    let first = c.p[0];
    let boxed = |lo: Pt, hi: Pt| Rect { x: lo.x, y: lo.y, w: hi.x - lo.x, h: hi.y - lo.y };
    let around = |points: &mut dyn Iterator<Item = Pt>| {
        points.map(|p| (p, p)).reduce(|a, b| (pt(a.0.x.min(b.0.x), a.0.y.min(b.0.y)), pt(a.1.x.max(b.1.x), a.1.y.max(b.1.y)))).map(|(lo, hi)| boxed(lo, hi))
    };
    let (pane, end) = (view.rect, view.rect.right());
    match d.tool.as_str() {
        "hline" => Some(boxed(pt(pane.x, first.y - 1.0), pt(end, first.y + 1.0))),
        "hray" => Some(boxed(pt(first.x, first.y - 1.0), pt(end.max(first.x), first.y + 1.0))),
        "vline" => Some(boxed(pt(first.x - 1.0, 0.0), pt(first.x + 1.0, view.bottom))),
        "callout" | "comment" | "price-note" | "signpost" | "text" | "note" | "price-label" => {
            // The letters counted at one width each: the toolbar keeps still while its text is styled.
            let priced = match d.tool.as_str() {
                "price-note" => Some(format!("{:.2}", c.a_price(0))),
                "price-label" => Some(opt::price_tag(c.a_price(0))),
                _ => None,
            };
            let words = priced.as_deref().or(d.style.text.as_deref()).unwrap_or("");
            let (rows, columns) = (words.split('\n').count() as f64, words.split('\n').map(|l| l.chars().count()).max().unwrap_or(0).max(1) as f64);
            let (wide, tall) = (columns * c.size() * 0.6, rows * c.size() * 1.4);
            if matches!(d.tool.as_str(), "text" | "note") {
                return Some(Rect { x: first.x, y: first.y, w: wide.max(12.0) + 8.0, h: tall + 4.0 });
            }
            // The tag alone: its tail and the point under it do not count.
            if d.tool == "price-label" {
                let h = tall + 8.0;
                return Some(Rect { x: first.x + 7.0, y: first.y - 15.0 - h, w: wide.max(12.0) + 16.0, h });
            }
            let at = c.p.get(1).copied().unwrap_or(first.add(pt(0.0, -40.0)));
            let (w, h) = (wide.max(20.0) + 16.0, tall + 12.0);
            Some(Rect { x: at.x - w * 0.5, y: at.y - h * 0.5, w, h })
        }
        "sonic" | "supersonic" | "golden-sonic" | "golden-supersonic" => around(&mut mach::reach(&c).into_iter()),
        "flag-mark" | "icon" => {
            let size = 22.0 * d.style.marker_size.unwrap_or(1.0);
            Some(Rect { x: first.x - size * 0.5, y: first.y - size * 0.5, w: size, h: size })
        }
        "liquidity" => {
            let mut out = Out::new(view.rect);
            zones::liquidity(&c, &mut out);
            let Some(Kind::Path { points, .. }) = out.cmds.first().map(|c| &c.kind) else { return None };
            Some(boxed(pt(points[0].x, points[0].y - 4.0), pt(points[1].x.min(end).max(points[0].x + 1.0), points[0].y + 4.0)))
        }
        "circle" | "ellipse" | "arrow-up" | "arrow-down" | "brush" | "highlighter" | "regression-trend" | "anchored-vwap" | "anchored-vp" | "fixed-range-vp" | "order-block" | "fvg" => {
            let cmds = commands(d, view, cache);
            let mut points = cmds.iter().filter(|c| c.hit).flat_map(|c| match &c.kind {
                Kind::Path { points, .. } => points.clone(),
                Kind::Text { pos, content, size, h, v, face, .. } => {
                    let r = crate::shape::text_box(*pos, content, *size, *h, *v, *face);
                    vec![pt(r.x, r.y), pt(r.right(), r.bottom())]
                }
            });
            around(&mut points)
        }
        _ => around(&mut handle_points(d, view, cache).into_iter()),
    }
}

/// Whether the pointer at `at` picks a drawing by its body. A selected box also answers inside.
pub fn picks(d: &Drawing, view: &View, cache: &Cache, at: Pt, tolerance: f64, selected: bool) -> bool {
    if d.anchors.is_empty() || view.bars.is_empty() {
        return false;
    }
    let c = context(d, view, cache);
    let boxed = |grow: f64| bounds(d, view, cache).is_some_and(|b| b.grow(grow).contains(at));
    let near = |points: &[Pt]| points.windows(2).any(|w| dist_to_segment(at, w[0], w[1]) <= tolerance);
    let along = |back: bool, forward: bool| clip_line(c.p[0], c.p[1], view.rect.grow(CLIP_MARGIN), back, forward).is_some_and(|(a, b)| near(&[a, b]));
    match (d.tool.as_str(), &c.p[..]) {
        ("trendline", [_, _]) => along(c.ext().0, c.ext().1),
        ("ray", [_, _]) => along(false, true),
        ("extended-line", [_, _]) => along(true, true),
        ("info-line" | "trend-angle", [_, _]) => along(false, false),
        ("rect", [a, b]) => {
            let r = shapes::span(*a, *b);
            let mut ring = shapes::corners(r).to_vec();
            ring.push(ring[0]);
            let filled = d.style.fill_opacity != Some(0.0) && d.style.fill_color.as_deref().and_then(Color::hex).is_some_and(|c| c.3 > 0);
            near(&ring) || (selected && filled && r.contains(at))
        }
        ("text" | "note" | "price-label", _) => boxed(0.0),
        ("callout" | "comment" | "price-note" | "signpost", points) => boxed(tolerance) || near(points),
        ("flag-mark" | "icon" | "gann-box" | "gann-square" | "dedekind", _) => boxed(tolerance),
        ("xabcd" | "abcd" | "head-shoulders" | "gartley" | "bat" | "butterfly" | "crab" | "shark" | "cypher" | "elliott-impulse" | "elliott-correction", points) => near(points),
        ("liquidity", _) => bounds(d, view, cache).is_some_and(|b| {
            at.x >= b.x - tolerance && at.x <= b.right() + tolerance && (at.y - b.y - 4.0).abs() <= tolerance
        }),
        _ => hit_test(&commands(d, view, cache), at, tolerance).is_some(),
    }
}

/// The prices a drawing keeps on the price axis, and their colours.
pub fn price_tags(d: &Drawing, view: &View, cache: &Cache) -> Vec<(f64, Color)> {
    if d.anchors.is_empty() || view.bars.is_empty() {
        return Vec::new();
    }
    let c = context(d, view, cache);
    match d.tool.as_str() {
        "position" | "shortposition" => position::tags(&c),
        "anchored-vp" | "fixed-range-vp" => volume::profile_tags(&c),
        "trendline" if d.style.price_labels == Some(true) => d.anchors.iter().map(|a| (a.price, c.color())).collect(),
        _ => Vec::new(),
    }
}

/// A drawing while it is placed: paler, and tools that read bars show their span only.
pub fn preview(d: &Drawing, view: &View, cache: &Cache) -> Vec<Cmd> {
    let mut out = Out::new(view.rect);
    let c = context(d, view, cache);
    match (d.tool.as_str(), &c.p[..]) {
        ("regression-trend" | "fixed-range-vp", p @ [a, ..]) => {
            let ink = crate::shape::stroke(crate::shape::NEUTRAL, 1.0);
            for p in p {
                let (top, bottom) = c.pane_span(p.x);
                out.line(top, bottom, Stroke { color: ink.color.fade(0.6), dash: Dash::Even, ..ink });
            }
            out.line(*a, p[p.len() - 1], ink);
        }
        ("magnifier", [a, b]) => {
            let line = crate::shape::stroke(crate::shape::CONTRAST, 1.0).dashed();
            out.polygon(&shapes::corners(shapes::span(*a, *b)), line, None);
        }
        _ => out.cmds = commands(d, view, cache),
    }
    out.fade(0, 0.7);
    out.cmds
}

/// How far a drawing is pointed out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    No,
    Hovered,
    Selected,
}

/// What shows over every drawing: a position's handles and stats, a line's statistics and the
/// frame of a text, while the drawing is pointed out.
pub fn overlay(d: &Drawing, view: &View, cache: &Cache, mark: Mark) -> Vec<Cmd> {
    let mut out = Out::new(view.rect);
    let full = tool(&d.tool).is_some_and(|t| d.anchors.len() >= t.min_anchors());
    if !full || view.bars.is_empty() || !shown_on(&d.style, view.interval) {
        return out.cmds;
    }
    let c = context(d, view, cache);
    let always = d.style.always_show_stats == Some(true);
    match d.tool.as_str() {
        "position" | "shortposition" if mark != Mark::No || always => position::overlay(&c, &mut out, mark != Mark::No),
        "trendline" if mark != Mark::No && !always => extras::paint_stats(&c, &mut out),
        "text" if mark != Mark::No => label::frame(&c, &mut out, if mark == Mark::Selected { 0.3 } else { 0.12 }),
        _ => {}
    }
    out.cmds
}

/// Tools that take no typed text, or place it themselves.
const UNLABELLED: [&str; 24] = [
    "position", "shortposition", "date-price-range", "price-range", "date-range", "magnifier", "xabcd", "abcd", "head-shoulders",
    "elliott-impulse", "elliott-correction", "gartley", "bat", "butterfly", "crab", "shark", "cypher", "comment", "callout", "note",
    "price-note", "signpost", "price-label", "hray",
];

/// The timeframes of the Visibility tab: key and shortest interval in milliseconds.
pub const SHOW_ON: [(&str, f64); 9] = [
    ("s", 0.0),
    ("1", 60e3),
    ("5", 300e3),
    ("15", 900e3),
    ("60", 3600e3),
    ("240", 14400e3),
    ("D", 86400e3),
    ("W", 604800e3),
    ("M", 2419200e3),
];

/// Whether a drawing shows on a chart of `interval` milliseconds.
pub fn shown_on(style: &DrawingStyle, interval: f64) -> bool {
    let Some(list) = &style.show_on else { return true };
    let bucket = SHOW_ON.iter().rev().find(|b| interval >= b.1).map_or("s", |b| b.0);
    list.iter().any(|k| k == bucket)
}

/// Commands of one drawing in one pane. Unknown tools paint nothing.
pub fn commands(d: &Drawing, view: &View, cache: &Cache) -> Vec<Cmd> {
    let Some(t) = tool(&d.tool) else {
        return Vec::new();
    };
    if d.anchors.is_empty() || view.bars.is_empty() || !shown_on(&d.style, view.interval) {
        return Vec::new();
    }
    let ctx = context(d, view, cache);
    let mut out = Out::new(view.rect);
    // A draft has fewer points than the tool needs: show the path so far.
    let building = matches!(t.group, Group::Patterns | Group::Elliott | Group::Harmonics) && d.anchors.len() > 1;
    if d.anchors.len() < t.min_anchors() && !building {
        match (t.id, &d.anchors[..]) {
            // Every level still lies on the first line.
            ("fib-channel", [_, b]) => {
                let mut flat = d.clone();
                flat.anchors.push(*b);
                (t.draw)(&context(&flat, view, cache), &mut out);
            }
            ("fib-extension" | "fib-trend-time", _) => {}
            _ => out.path(&ctx.p, ctx.stroke()),
        }
    } else {
        (t.draw)(&ctx, &mut out);
        extras::paint(&ctx, t, &mut out);
        if !UNLABELLED.contains(&t.id) {
            label::paint(&ctx, &mut out, Some(ctx.p[0]));
        }
    }
    out.cmds
}

/// What to do with an armed tool that does not tell by itself.
pub fn placement_hint(tool: &str) -> Option<&'static str> {
    use crate::msg;
    Some(match tool {
        "magnifier" => msg("drawing.magnifier.placementHint", "Drag over the bars you want to see on a lower timeframe"),
        "fvg" => msg("drawing.fairvaluegap.placementHint", "Click the gap's middle candle"),
        "order-block" => msg("drawing.orderblock.placementHint", "Click the block's candle"),
        "liquidity" => msg("drawing.liquidity.placementHint", "Click next to the high or low of a candle"),
        _ => return None,
    })
}
