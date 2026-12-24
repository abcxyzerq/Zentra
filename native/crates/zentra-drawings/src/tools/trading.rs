//! What two points measure, and how durations read.

use super::Ctx;
use super::opt::quad;
use super::shapes::{corners, span};
use crate::geometry::pt;
use crate::shape::{Align, BEAR, BULL, INK, Out, Stroke};
use crate::{Anchor, View};

fn change(from: f64, to: f64, precision: usize) -> String {
    let delta = to - from;
    let pct = if from != 0.0 { delta / from.abs() * 100.0 } else { 0.0 };
    let sign = if delta >= 0.0 { "+" } else { "" };
    format!("{sign}{delta:.precision$} ({sign}{pct:.2}%)")
}

fn price_change(c: &Ctx) -> String {
    change(c.a_price(0), c.a_price(1), c.v.precision)
}

pub(crate) fn duration(ms: i64) -> String {
    let mins = (ms.unsigned_abs() + 30_000) / 60_000;
    let (h, m) = (mins / 60, mins % 60);
    let (d, rh) = (h / 24, h % 24);
    match () {
        _ if mins < 60 => format!("{mins}m"),
        _ if h < 24 && m == 0 => format!("{h}h"),
        _ if h < 24 => format!("{h}h {m}m"),
        _ if rh == 0 => format!("{d}d"),
        _ => format!("{d}d {rh}h"),
    }
}

fn between(v: &View, a: i64, b: i64) -> String {
    let bars = (v.index_of_time(b) - v.index_of_time(a)).abs();
    format!("{}, {}", super::lines::bars_text(bars), duration(b - a))
}

fn elapsed(c: &Ctx) -> String {
    between(c.v, c.d.anchors[0].time_ms, c.d.anchors[1].time_ms)
}

/// What the ruler reads between two points: the price change, then bars and time.
pub fn ruler_text(v: &View, from: Anchor, to: Anchor) -> [String; 2] {
    [change(from.price, to.price, v.precision), between(v, from.time_ms, to.time_ms)]
}

/// A tinted box with its change and its length written in the middle.
fn measure(c: &Ctx, o: &mut Out, lines: Vec<String>) {
    let r = span(c.p[0], c.p[1]);
    let color = if c.a_price(1) >= c.a_price(0) { BULL } else { BEAR };
    quad(o, r.x, r.y, r.right(), r.bottom(), color.alpha(0.12), true);
    o.polygon(&corners(r), Stroke { color, ..c.stroke() }, None);
    let size = c.size();
    let lh = (size * 1.35).round();
    let top = r.y + r.h * 0.5 - (lines.len().saturating_sub(1)) as f64 * lh * 0.5;
    let ink = c.d.style.text_color.as_deref().and_then(crate::Color::hex).unwrap_or(INK);
    for (i, line) in lines.into_iter().enumerate() {
        o.text(pt(r.x + r.w * 0.5, top + i as f64 * lh), line, ink, size, Align::Center, Align::Center);
    }
}

pub fn price_range(c: &Ctx, o: &mut Out) {
    measure(c, o, vec![price_change(c)]);
}

pub fn date_range(c: &Ctx, o: &mut Out) {
    measure(c, o, vec![elapsed(c)]);
}

pub fn date_price_range(c: &Ctx, o: &mut Out) {
    let price = c.flag("showPrice", true).then(|| price_change(c));
    let date = (c.d.style.show_date != Some(false)).then(|| elapsed(c));
    measure(c, o, price.into_iter().chain(date).collect());
}
