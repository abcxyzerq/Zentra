//! Fair value gaps, order blocks and liquidity levels: found from the bars around one point.

use zentra_core::Ohlcv;

use super::lines::{missing, series_key};
use super::{Ctx, opt::quad};
use crate::geometry::{Pt, Rect, pt};
use crate::shape::{Color, Out, Stroke, arc, stroke};

/// How far from the clicked bar a gap is looked for.
const REACH: usize = 3;

/// The bar whose time is closest; the earlier one of two as close.
pub(super) fn nearest(s: &[Ohlcv], time: i64) -> usize {
    let i = s.partition_point(|b| b.time_ms < time).min(s.len() - 1);
    if i > 0 && (s[i - 1].time_ms - time).abs() <= (s[i].time_ms - time).abs() { i - 1 } else { i }
}

/// A price zone and the bars where it changed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Zone {
    pub index: usize,
    pub bull: bool,
    pub top: f64,
    pub bottom: f64,
    pub tested: Option<usize>,
    pub half: Option<usize>,
    /// Filled gap, broken block.
    pub done: Option<usize>,
    /// Inverted gap, retested breaker.
    pub after: Option<usize>,
}

fn gap_near(s: &[Ohlcv], i: usize) -> Option<(usize, bool, f64, f64)> {
    let at = |j: usize| {
        let (before, after) = (s.get(j.checked_sub(1)?)?, s.get(j + 1)?);
        match () {
            _ if after.low > before.high => Some((j, true, after.low, before.high)),
            _ if after.high < before.low => Some((j, false, before.low, after.high)),
            _ => None,
        }
    };
    (0..=REACH).find_map(|k| i.checked_sub(k).and_then(at).or_else(|| at(i + k)))
}

pub(crate) fn gap_zone(s: &[Ohlcv], i: usize) -> Option<Zone> {
    let (index, bull, top, bottom) = gap_near(s, i)?;
    let mid = (top + bottom) * 0.5;
    let mut z = Zone { index, bull, top, bottom, tested: None, half: None, done: None, after: None };
    let (near, far) = if bull { (top, bottom) } else { (bottom, top) };
    for (j, b) in s.iter().enumerate().skip(index + 2) {
        let into = |v: f64| if bull { b.low <= v } else { b.high >= v };
        let first = |slot: &mut Option<usize>, v: f64| {
            if slot.is_none() && into(v) {
                *slot = Some(j);
            }
        };
        first(&mut z.tested, near);
        first(&mut z.half, mid);
        first(&mut z.done, far);
        if z.done.is_some() && if bull { b.close < bottom } else { b.close > top } {
            z.after = Some(j);
            break;
        }
    }
    Some(z)
}

/// A falling candle is a bullish block. It counts as tested only after price has left it.
pub(crate) fn block_zone(s: &[Ohlcv], i: usize, wick: bool) -> Option<Zone> {
    let c = s.get(i)?;
    let bull = c.close < c.open;
    let (top, bottom) = if wick { (c.high, c.low) } else { (c.open.max(c.close), c.open.min(c.close)) };
    let mid = (top + bottom) * 0.5;
    let mut z = Zone { index: i, bull, top, bottom, tested: None, half: None, done: None, after: None };
    let (mut left, mut left_again) = (false, false);
    for (j, b) in s.iter().enumerate().skip(i + 1) {
        if z.done.is_none() {
            if !left {
                left = if bull { b.low > top } else { b.high < bottom };
            } else {
                if z.tested.is_none() && if bull { b.low <= top } else { b.high >= bottom } {
                    z.tested = Some(j);
                }
                if z.half.is_none() && if bull { b.low <= mid } else { b.high >= mid } {
                    z.half = Some(j);
                }
            }
            if if bull { b.close < bottom } else { b.close > top } {
                z.done = Some(j);
            }
        } else if !left_again {
            left_again = if bull { b.high < bottom } else { b.low > top };
        } else if if bull { b.high >= bottom } else { b.low <= top } {
            z.after = Some(j);
            break;
        }
    }
    Some(z)
}

fn store(z: Option<Zone>) -> Vec<f64> {
    let Some(z) = z else { return Vec::new() };
    let i = |v: Option<usize>| v.map_or(-1.0, |v| v as f64);
    vec![z.index as f64, f64::from(u8::from(z.bull)), z.top, z.bottom, i(z.tested), i(z.half), i(z.done), i(z.after)]
}

fn zone(c: &Ctx) -> Option<Zone> {
    let s = c.v.source;
    if s.is_empty() {
        return None;
    }
    let block = c.d.tool == "order-block";
    let k = nearest(s, c.d.anchors[0].time_ms);
    let wick = c.word("zone", "body") == "wick";
    let data = c.cache.get(&c.d.id, series_key(c, &format!("zone|{k}|{wick}")), || store(if block { block_zone(s, k, wick) } else { gap_zone(s, k) }));
    let [index, bull, top, bottom, tested, half, done, after] = data[..] else { return None };
    let i = |v: f64| (v >= 0.0).then_some(v as usize);
    Some(Zone { index: index as usize, bull: bull > 0.5, top, bottom, tested: i(tested), half: i(half), done: i(done), after: i(after) })
}

/// Screen x of a source bar.
fn bar_x(c: &Ctx, i: usize) -> f64 {
    c.v.x(c.v.source[i].time_ms)
}

fn half_bar(c: &Ctx, i: usize) -> f64 {
    let last = c.v.source.len() - 1;
    let (a, b) = (i.saturating_sub(1), i.max(1).min(last));
    if a == b { 3.0 } else { ((bar_x(c, b) - bar_x(c, a)).abs() * 0.5).max(1.0) }
}

fn right_edge(c: &Ctx, end: Option<usize>) -> f64 {
    match end {
        Some(i) => bar_x(c, i) + half_bar(c, i),
        None => c.rect().right().max(bar_x(c, c.v.source.len() - 1)),
    }
}

pub(super) fn zone_handle(c: &Ctx) -> Option<Vec<Pt>> {
    let z = zone(c)?;
    Some(vec![pt(bar_x(c, z.index), c.v.y((z.top + z.bottom) * 0.5))])
}

/// A zone's rectangle on whole pixels, outlined.
fn framed(o: &mut Out, x0: f64, x1: f64, (top, bottom): (f64, f64), s: Stroke) {
    let r = Rect { x: x0.round() + 0.5, y: top.round() + 0.5, w: (x1 - x0).round(), h: (bottom - top).round() };
    o.polygon(&super::shapes::corners(r), s, None);
}

pub fn price_zone(c: &Ctx, o: &mut Out) {
    let Some(z) = zone(c) else { return missing(c, o) };
    let block = c.d.tool == "order-block";
    let up = c.zone(&c.d.style.profit_color, if block { "#08998129" } else { "#08998133" });
    let down = c.zone(&c.d.style.stop_color, if block { "#f2364529" } else { "#f2364533" });
    let until = c.word("until", if block { "broken" } else { "filled" });
    let end = match until {
        "always" => None,
        "tested" => z.tested,
        "half" => z.half,
        _ => z.done,
    };
    // Broken for good, a zone works from the other side.
    let turned = match block {
        true => (c.flag("breaker", true) && until == "broken").then_some(z.done).flatten().map(|i| (i, z.after)),
        false => (c.flag("inverse", false) && until == "filled").then_some(z.after).flatten().map(|i| (i, None)),
    };
    let start = if block { z.index } else { z.index - 1 };
    let (x0, x1) = (bar_x(c, start) - half_bar(c, start), right_edge(c, end));
    let mid = (z.top + z.bottom) * 0.5;
    let edges = (c.v.y(z.top), c.v.y(z.bottom));
    let fill = if z.bull { up } else { down };
    let ink = fill.opaque();
    let from = o.cmds.len();
    quad(o, x0, edges.0, x1, edges.1, fill, true);
    if c.flag("border", block) {
        framed(o, x0, x1, edges, stroke(ink, 1.0));
    }
    if c.flag("midline", true) {
        let y = c.v.y(mid).round() + 0.5;
        o.line(pt(x0, y), pt(x1, y), stroke(ink, 1.0).dashed());
    }
    if end.is_some() && turned.is_none() && c.flag("fade", true) {
        o.fade(from, 0.6);
    }
    if let Some((i, to)) = turned {
        let other = if z.bull { down } else { up };
        let (x0, x1) = (bar_x(c, i) - half_bar(c, i), right_edge(c, to));
        quad(o, x0, edges.0, x1, edges.1, other, true);
        framed(o, x0, x1, edges, Stroke { dash: crate::Dash::Wide, ..stroke(other.opaque(), 1.0) });
    } else if let Some(i) = end {
        // The edge price had to reach.
        let price = match until {
            "half" => mid,
            "tested" => if z.bull { z.top } else { z.bottom },
            _ => if z.bull { z.bottom } else { z.top },
        };
        o.fill(&arc(pt(bar_x(c, i), c.v.y(price)), 3.5, 3.5, 0.0, std::f64::consts::TAU), ink, false);
    }
}

/// A swing price and the bars that traded and closed beyond it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Swing {
    pub index: usize,
    pub high: bool,
    pub price: f64,
    pub swept: Option<usize>,
    pub broken: Option<usize>,
}

pub(crate) fn swing(s: &[Ohlcv], i: usize, high: bool) -> Swing {
    let price = if high { s[i].high } else { s[i].low };
    let mut out = Swing { index: i, high, price, swept: None, broken: None };
    for (j, b) in s.iter().enumerate().skip(i + 1) {
        if if high { b.close > price } else { b.close < price } {
            out.broken = Some(j);
            break;
        }
        if out.swept.is_none() && if high { b.high > price } else { b.low < price } {
            out.swept = Some(j);
        }
    }
    out
}

/// The high or the low of the clicked bar, whichever half was clicked.
fn level(c: &Ctx) -> Option<Swing> {
    let s = c.v.source;
    if s.is_empty() {
        return None;
    }
    let i = nearest(s, c.d.anchors[0].time_ms);
    let high = c.a_price(0) >= (s[i].high + s[i].low) * 0.5;
    let data = c.cache.get(&c.d.id, series_key(c, &format!("liq|{i}|{high}")), || {
        let w = swing(s, i, high);
        [w.swept, w.broken].map(|v| v.map_or(-1.0, |v| v as f64)).to_vec()
    });
    let at = |k: usize| (data[k] >= 0.0).then_some(data[k] as usize);
    Some(Swing { index: i, high, price: if high { s[i].high } else { s[i].low }, swept: at(0), broken: at(1) })
}

pub(super) fn liquidity_handle(c: &Ctx) -> Option<Vec<Pt>> {
    let w = level(c)?;
    Some(vec![pt(bar_x(c, w.index), c.v.y(w.price))])
}

pub fn liquidity(c: &Ctx, o: &mut Out) {
    let Some(w) = level(c) else { return };
    let y = c.v.y(w.price).round() + 0.5;
    let end = match c.word("until", "swept") {
        "always" => None,
        "broken" => w.broken,
        _ => w.swept.or(w.broken),
    };
    o.line(pt(bar_x(c, w.index), y), pt(right_edge(c, end), y), c.stroke());
    if let Some(i) = w.swept.filter(|i| c.flag("markSweep", true) && end.is_none_or(|e| *i <= e)) {
        let b = c.v.source[i];
        let at = pt(bar_x(c, i), if w.high { c.v.y(b.high) - 9.0 } else { c.v.y(b.low) + 9.0 });
        for d in [pt(4.0, 4.0), pt(-4.0, 4.0)] {
            o.line(at.sub(d), at.add(d), stroke(c.color(), 1.75));
        }
    }
}

/// A gap saved as a box of two points.
pub fn gap(c: &Ctx, o: &mut Out) {
    let [a, b] = c.p[..] else { return price_zone(c, o) };
    let r = super::shapes::span(a, b);
    let right = if c.d.style.extend_right == Some(true) { c.rect().right() } else { r.right() };
    let color: Color = c.color();
    quad(o, r.x, r.y, right, r.bottom(), color.alpha(c.d.style.fill_opacity.unwrap_or(0.2)), true);
    let y = r.y + r.h * 0.5;
    o.line(pt(r.x, y), pt(right, y), stroke(color, 1.0).dashed());
}
