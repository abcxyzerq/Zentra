//! Volume profiles and the anchored VWAP.

use zentra_core::Ohlcv;

use super::Ctx;
use super::lines::{bar_at, bars_in, missing, series_key};
use super::opt::quad;
use crate::geometry::{Pt, pt};
use crate::shape::{Align, BEAR, BULL, CONTRAST, Color, Dash, INK, NEUTRAL, Out, Stroke};

/// The accent of a developing line and the hue of the average price.
const ACCENT: Color = Color(0x29, 0x62, 0xff, 255);
const INFO: Color = Color(0x5b, 0x9c, 0xf6, 255);
/// Most bars an anchored profile reads.
const PROFILE_BARS: usize = 20_000;
/// Most points of a developing line.
const DEVELOPING: usize = 200;

pub struct Profile {
    pub min: f64,
    pub row_height: f64,
    pub up: Vec<f64>,
    pub down: Vec<f64>,
    pub poc: usize,
    pub va_from: usize,
    pub va_to: usize,
}

/// Adds one bar's volume to the rows its range crosses.
fn add(b: &Ohlcv, min: f64, height: f64, up: &mut [f64], down: &mut [f64]) {
    let rows = up.len();
    let row = |price: f64| (((price - min) / height).floor().max(0.0) as usize).min(rows - 1);
    if b.volume.is_nan() || b.volume <= 0.0 {
        return;
    }
    let side = if b.close >= b.open { up } else { down };
    if b.high <= b.low {
        side[row(b.close)] += b.volume;
        return;
    }
    for (r, value) in side.iter_mut().enumerate().take(row(b.high) + 1).skip(row(b.low)) {
        let low = min + r as f64 * height;
        let overlap = b.high.min(low + height) - b.low.max(low);
        if overlap > 0.0 {
            *value += b.volume * overlap / (b.high - b.low);
        }
    }
}

/// `(point of control, value area from, to)` holding `share` of the volume.
fn value_area(up: &[f64], down: &[f64], share: f64) -> Option<(usize, usize, usize)> {
    let rows = up.len();
    let total = |r: usize| up[r] + down[r];
    let sum: f64 = (0..rows).map(total).sum();
    if sum <= 0.0 {
        return None;
    }
    let poc = (0..rows).fold(0, |best, r| if total(r) > total(best) { r } else { best });
    let (mut from, mut to, mut have) = (poc, poc, total(poc));
    while have < sum * share && (from > 0 || to < rows - 1) {
        let above = if to < rows - 1 { total(to + 1) } else { -1.0 };
        let below = if from > 0 { total(from - 1) } else { -1.0 };
        if above > below {
            to += 1;
            have += above;
        } else {
            from -= 1;
            have += below;
        }
    }
    Some((poc, from, to))
}

fn bounds(bars: &[Ohlcv], rows: usize) -> Option<(f64, f64, usize)> {
    let min = bars.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
    let max = bars.iter().map(|b| b.high).fold(f64::NEG_INFINITY, f64::max);
    if !min.is_finite() || !max.is_finite() || max <= min {
        return None;
    }
    let rows = rows.clamp(1, 500);
    Some((min, (max - min) / rows as f64, rows))
}

/// Volume by price over `bars`, spread over each bar's range; value area holds 70%.
pub fn volume_profile(bars: &[Ohlcv], rows: usize) -> Option<Profile> {
    profile_with(bars, rows, 0.7)
}

fn profile_with(bars: &[Ohlcv], rows: usize, share: f64) -> Option<Profile> {
    let (min, height, rows) = bounds(bars, rows)?;
    let (mut up, mut down) = (vec![0.0; rows], vec![0.0; rows]);
    for b in bars {
        add(b, min, height, &mut up, &mut down);
    }
    let (poc, va_from, va_to) = value_area(&up, &down, share)?;
    Some(Profile { min, row_height: height, up, down, poc, va_from, va_to })
}

/// `[bar, poc, value area low, high]` per step, as the profile grew bar by bar.
/// shortcut: sampled at 200 bars over the final price rows; go bar by bar if the steps show.
fn developing(bars: &[Ohlcv], rows: usize, share: f64) -> Vec<f64> {
    let Some((min, height, rows)) = bounds(bars, rows) else { return Vec::new() };
    let (mut up, mut down) = (vec![0.0; rows], vec![0.0; rows]);
    let every = bars.len().div_ceil(DEVELOPING).max(1);
    let mut out = Vec::new();
    for (i, b) in bars.iter().enumerate() {
        add(b, min, height, &mut up, &mut down);
        if (i % every == 0 || i + 1 == bars.len())
            && let Some((poc, from, to)) = value_area(&up, &down, share)
        {
            let at = |row: f64| min + row * height;
            out.extend([i as f64, at(poc as f64 + 0.5), at(from as f64), at(to as f64 + 1.0)]);
        }
    }
    out
}

struct Read<'a> {
    min: f64,
    height: f64,
    poc: usize,
    va: (usize, usize),
    up: &'a [f64],
    down: &'a [f64],
}

fn span(c: &Ctx) -> Option<(usize, usize)> {
    let s = c.v.source;
    let a = c.d.anchors[0].time_ms;
    let range = match c.d.anchors.get(1) {
        Some(b) if c.d.tool != "anchored-vp" => bars_in(s, a, b.time_ms),
        _ => s.partition_point(|b| b.time_ms < a).max(s.len().saturating_sub(PROFILE_BARS))..s.len(),
    };
    (!range.is_empty()).then(|| (range.start, range.end - 1))
}

/// Price rows asked for and the share of the value area.
fn inputs(c: &Ctx) -> (usize, f64) {
    let rows = c.d.style.vp_rows.unwrap_or(if c.d.tool == "anchored-vp" { 400 } else { 24 }) as usize;
    (rows, (c.number("valueAreaPct", 70.0) / 100.0).clamp(0.0, 1.0))
}

fn with_profile<R>(c: &Ctx, f: impl FnOnce(Read) -> R) -> Option<R> {
    let s = c.v.source;
    let (from, to) = span(c)?;
    let (rows, share) = inputs(c);
    let data = c.cache.get(&c.d.id, series_key(c, &format!("vp|{from}|{to}|{rows}|{share}")), || {
        profile_with(&s[from..=to], rows, share).map_or(Vec::new(), |p| {
            let mut v = vec![p.min, p.row_height, p.poc as f64, p.va_from as f64, p.va_to as f64];
            v.extend(p.up);
            v.extend(p.down);
            v
        })
    });
    if data.len() < 7 {
        return None;
    }
    let (up, down) = data[5..].split_at((data.len() - 5) / 2);
    let va = (data[3] as usize, data[4] as usize);
    Some(f(Read { min: data[0], height: data[1], poc: data[2] as usize, va, up, down }))
}

/// Value area high, point of control, value area low.
fn prices(p: &Read) -> [f64; 3] {
    let at = |row: f64| p.min + row * p.height;
    [at(p.va.1 as f64 + 1.0), at(p.poc as f64 + 0.5), at(p.va.0 as f64)]
}

const LEVELS: [(&str, &str, &str, Color); 3] =
    [("showVah", "vahColor", "vahStyle", NEUTRAL), ("showPoc", "pocColor", "pocStyle", CONTRAST), ("showVal", "valColor", "valStyle", NEUTRAL)];

/// The shown VAH, POC and VAL with their colours, for the price scale.
pub fn profile_tags(c: &Ctx) -> Vec<(f64, Color)> {
    if !c.d.style.price_labels.unwrap_or(c.d.tool == "anchored-vp") {
        return Vec::new();
    }
    with_profile(c, |p| {
        prices(&p)
            .into_iter()
            .zip(LEVELS)
            .filter(|(_, (show, ..))| c.flag(show, true))
            .map(|(price, (_, key, _, fallback))| (price, c.paint(key, fallback).opaque()))
            .collect()
    })
    .unwrap_or_default()
}

pub(super) fn profile_handles(c: &Ctx) -> Option<Vec<Pt>> {
    let y = with_profile(c, |p| c.v.y(prices(&p)[1]))?;
    let n = if c.d.tool == "anchored-vp" { 1 } else { 2 };
    let mut x: Vec<f64> = c.p.iter().take(n).map(|p| p.x).collect();
    // Left to right, as dragging them expects.
    x.sort_by(f64::total_cmp);
    Some(x.into_iter().map(|x| pt(x, y)).collect())
}

/// The histogram, levels and values between `left` and `right`.
fn paint(c: &Ctx, o: &mut Out, p: &Read, left: f64, right: f64) {
    let n = p.up.len();
    let mode = c.word("volumeMode", "updown");
    let total = |i: usize| p.up[i] + p.down[i];
    let size = |i: usize| if mode == "delta" { (p.up[i] - p.down[i]).abs() } else { total(i) };
    let max = (0..n).map(size).fold(0.0, f64::max);
    let y = |row: usize| c.v.y(p.min + row as f64 * p.height);
    let up = c.zone(&c.d.style.profit_color, "#08998166");
    let down = c.zone(&c.d.style.stop_color, "#f2364566");
    let va_up = c.paint("vaUpColor", BULL.alpha(0.75));
    let va_down = c.paint("vaDownColor", BEAR.alpha(0.75));
    let at_right = c.word("placement", if c.d.tool == "anchored-vp" { "right" } else { "left" }) == "right";
    let full = ((right - left) * c.number("widthPct", 30.0).clamp(0.0, 100.0) / 100.0).max(1.0);
    // The whole strip picks the profile, empty rows too.
    let (near, first, end) = (if at_right { right - full } else { left }, y(0), y(n));
    o.area(&super::shapes::corners(crate::geometry::Rect { x: near, y: first.min(end), w: full, h: (first - end).abs() }));
    for i in (0..n).filter(|i| max > 0.0 && total(*i) > 0.0) {
        let (a, b) = (y(i), y(i + 1));
        let (top, h) = (a.min(b), ((a - b).abs() - 1.0).max(1.0));
        let inside = (p.va.0..=p.va.1).contains(&i);
        let (rise, fall) = if inside { (va_up, va_down) } else { (up, down) };
        let w = size(i) / max * full;
        let x = if at_right { right - w } else { left };
        if c.flag("showProfile", true) {
            let split = match mode {
                "updown" => w * p.up[i] / total(i),
                "delta" if p.up[i] < p.down[i] => 0.0,
                _ => w,
            };
            quad(o, x, top, x + split, top + h, rise, true);
            quad(o, x + split, top, x + w, top + h, fall, true);
        }
        if c.flag("showValues", false) && w > 0.0 {
            let value = if mode == "delta" { p.up[i] - p.down[i] } else { total(i) };
            let (x, h_align) = if at_right { (x - 2.0, Align::End) } else { (x + w + 2.0, Align::Start) };
            o.text(pt(x, top + h * 0.5), format!("{value:.0}"), INK, 9.0, h_align, Align::Center);
        }
    }
    for (price, (show, key, dash, fallback)) in prices(p).into_iter().zip(LEVELS) {
        let color = c.paint(key, fallback);
        if c.flag(show, true) && color.3 > 0 {
            let at = c.v.y(price);
            o.line(pt(left, at), pt(right, at), Stroke { color, width: c.width(), dash: c.dash_of(dash, Dash::Solid) });
        }
    }
}

/// The developing point of control and value area, drawn over the bars.
fn paint_developing(c: &Ctx, o: &mut Out) {
    let (poc, va) = (c.flag("showDevelopingPoc", false), c.flag("showDevelopingVa", false));
    let Some((from, to)) = span(c).filter(|_| poc || va) else { return };
    let (rows, share) = inputs(c);
    let s = c.v.source;
    let data = c.cache.get(&format!("{}/developing", c.d.id), series_key(c, &format!("dev|{from}|{to}|{rows}|{share}")), || developing(&s[from..=to], rows, share));
    let line = |k: usize| -> Vec<Pt> { data.as_chunks::<4>().0.iter().map(|v| pt(c.v.x(s[from + v[0] as usize].time_ms), c.v.y(v[k]))).collect() };
    let of = |color: &str, dash: &str| Stroke { color: c.paint(color, ACCENT), width: c.width().max(1.0), dash: c.dash_of(dash, Dash::Dotted) };
    if poc {
        o.path(&line(1), of("developingPocColor", "developingPocStyle"));
    }
    if va {
        o.path(&line(2), of("developingVaColor", "developingVaStyle"));
        o.path(&line(3), of("developingVaColor", "developingVaStyle"));
    }
}

pub fn profile(c: &Ctx, o: &mut Out) {
    let a = c.p[0].x;
    let b = match span(c) {
        Some((_, to)) if c.d.tool == "anchored-vp" => c.v.x(c.v.source[to].time_ms),
        _ => c.p.get(1).map_or(a, |p| p.x),
    };
    if with_profile(c, |p| paint(c, o, &p, a.min(b), a.max(b))).is_none() {
        // Something to pick where no bar has volume.
        return missing(c, o);
    }
    paint_developing(c, o);
}

/// Cumulative VWAP of `hlc3` from the first bar, as `[vwap, deviation]` pairs.
pub fn vwap(bars: &[Ohlcv]) -> Vec<f64> {
    let (mut pv, mut volume, mut pv2) = (0.0, 0.0, 0.0);
    // Without any volume every bar weighs the same.
    let weighed = bars.iter().any(|b| b.volume > 0.0);
    let mut out = Vec::with_capacity(bars.len() * 2);
    for b in bars {
        let price = b.typical_price();
        let v = if weighed { b.volume.max(0.0) } else { 1.0 };
        pv += price * v;
        volume += v;
        pv2 += price * price * v;
        if volume <= 0.0 {
            out.extend([price, 0.0]);
            continue;
        }
        let mean = pv / volume;
        out.push(mean);
        out.push((pv2 / volume - mean * mean).max(0.0).sqrt());
    }
    out
}

fn average(c: &Ctx) -> Option<(usize, std::rc::Rc<Vec<f64>>)> {
    let src = c.v.source;
    let start = src.partition_point(|b| b.time_ms < c.d.anchors[0].time_ms);
    (start < src.len()).then(|| (start, c.cache.get(&c.d.id, series_key(c, &format!("vwap|{start}")), || vwap(&src[start..]))))
}

/// The start of the curve.
pub(super) fn vwap_handle(c: &Ctx) -> Option<Vec<Pt>> {
    let (start, data) = average(c)?;
    Some(vec![pt(c.v.x(c.v.source[start].time_ms), c.v.y(data[0]))])
}

pub fn anchored_vwap(c: &Ctx, o: &mut Out) {
    let src = c.v.source;
    let bars = c.v.bars;
    if src.is_empty() || bars.is_empty() {
        return;
    }
    let Some((start, data)) = average(c) else { return };
    let r = c.rect();
    let last = bars.len() - 1;
    let from = (c.v.index_at_x(r.x).floor() - 1.0).clamp(0.0, last as f64) as usize;
    let to = (c.v.index_at_x(r.right()).ceil() + 1.0).clamp(0.0, last as f64) as usize;
    // At most about one point per pixel.
    let stride = ((to - from) / (r.w.ceil().max(1.0) as usize)).max(1);
    let mut points: Vec<(f64, f64, f64)> = Vec::new();
    let mut i = from;
    loop {
        if bars[i].time_ms >= src[start].time_ms {
            let k = (bar_at(src, bars[i].time_ms).max(start) - start) * 2;
            points.push((c.v.x_of_index(i as f64), data[k], data[k + 1]));
        }
        if i == to {
            break;
        }
        i = (i + stride).min(to);
    }
    let line = |k: f64| -> Vec<Pt> { points.iter().map(|&(x, v, d)| pt(x, c.v.y(v + k * d))).collect() };
    if points.len() > 1 && c.d.style.vwap_bands != Some(false) {
        let by = c.number("multiplier", 1.0);
        let (upper, lower) = (line(by), line(-by));
        let mut ring = upper.clone();
        ring.extend(lower.iter().rev().copied());
        o.fill(&ring, c.paint("bandFill", INFO.alpha(0.2)), true);
        // The edges stay clear until a colour is picked for them.
        for (pts, color, dash) in [(upper, "upperColor", "upperStyle"), (lower, "lowerColor", "lowerStyle")] {
            let s = c.line_of(color, dash, Stroke { color: INFO.alpha(0.0), width: c.width(), dash: Dash::Solid });
            if s.color.3 > 0 {
                o.path(&pts, s);
            }
        }
    }
    o.path(&line(0.0), Stroke { color: c.color_or(&c.d.style.color, "#5b9cf6"), ..c.stroke() });
}
