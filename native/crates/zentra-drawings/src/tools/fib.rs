use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::Ctx;
use super::opt::step_size;
use crate::geometry::{Pt, pt};
use crate::model::Level;
use crate::shape::{Align, Color, INK, NEUTRAL, Out, Stroke, arc, stroke};

/// The colour today's dialog gives each ratio.
fn level_hex(value: f64) -> &'static str {
    const BY_RATIO: [(f64, &str); 30] = [
        (0.236, "#f23645"), (0.25, "#f23645"), (0.382, "#ff9800"), (0.5, "#4caf50"), (0.618, "#089981"),
        (0.705, "#ffb74d"), (0.75, "#5b9cf6"), (0.786, "#5b9cf6"), (0.886, "#9c27b0"), (1.272, "#5b9cf6"),
        (1.382, "#ff9800"), (1.414, "#26a69a"), (1.618, "#f23645"), (2.272, "#ab47bc"), (2.382, "#ff9800"),
        (2.414, "#e91e63"), (2.618, "#ff9800"), (3.272, "#ef5350"), (3.618, "#9c27b0"), (4.236, "#4caf50"),
        (4.618, "#e91e63"), (0.62, "#ffb74d"), (0.79, "#ffb74d"), (-0.27, "#38c0fd"), (-0.272, "#38c0fd"), (-0.618, "#5b9cf6"),
        (-0.62, "#5b9cf6"), (-1.0, "#26a69a"), (-1.5, "#ab47bc"), (-2.5, "#e91e63"),
    ];
    BY_RATIO.iter().find(|c| (c.0 - value).abs() < 1e-9).map_or("#787b86", |c| c.1)
}

pub(super) fn levels(list: &[(f64, &str)]) -> Vec<Level> {
    list.iter().map(|&(value, color)| Level { value, color: Some(color.into()), visible: Some(true), label: None }).collect()
}

/// The level list a tool starts with; a value written negative in `off` starts switched off.
fn table(values: &[f64], off: &[f64]) -> Vec<Level> {
    values.iter().map(|&value| Level { value, color: Some(level_hex(value).into()), visible: Some(!off.contains(&value)), label: None }).collect()
}

/// A retracement's level sets, and whether each counts from the first point: the pullback, the
/// targets past the move, and the entry zone.
pub fn retracement_set(name: &str) -> (Vec<Level>, bool) {
    let on: &[f64] = match name {
        "extension" => &[0.0, 1.0, 1.272, 1.414, 1.618, 2.0, 2.618, 3.618, 4.236],
        "ote" => &[0.0, 0.5, 0.62, 0.705, 0.79, 1.0, -0.27, -0.62],
        _ => return (retracement_levels(), false),
    };
    let mut list = if name == "ote" {
        let all = [
            0.0, 0.236, 0.382, 0.5, 0.62, 0.705, 0.79, 0.886, 1.0, 1.272, 1.414, 1.618, 2.0, 2.618, 3.0, 3.618, 4.236, 4.618, -0.27, -0.62, -1.0,
            -1.5, -2.0, -2.5,
        ];
        table(&all, &[])
    } else {
        retracement_levels()
    };
    for l in &mut list {
        l.visible = Some(on.contains(&l.value));
        if l.value == -2.0 {
            l.color = Some("#9c27b0".into());
        }
    }
    (list, name == "extension")
}

pub fn retracement_levels() -> Vec<Level> {
    let all = [
        0.0, 0.236, 0.382, 0.5, 0.618, 0.705, 0.786, 0.886, 1.0, 1.272, 1.414, 1.618, 2.0, 2.272, 2.414, 2.618, 3.0, 3.272, 3.618, 4.236,
        4.618, -0.272, -0.618, -1.0,
    ];
    let on = [0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0];
    let off: Vec<f64> = all.into_iter().filter(|v| !on.contains(v)).collect();
    table(&all, &off)
}

/// The levels a tool starts with, as its dialog lists them.
pub fn default_levels(tool: &str) -> Option<Vec<Level>> {
    let mut list = ratios(tool)?;
    for l in &mut list {
        let own = match tool {
            "fib-ext" | "fib-extension" if l.value == 2.618 => "#9c27b0",
            "fib-time-zones" => "#38c0fd",
            "gann-fan" => match l.value {
                0.125 => "#f23645",
                0.25 => "#ff9800",
                0.5 => "#4caf50",
                1.0 => "#b2b5be",
                2.0 => "#089981",
                3.0 => "#5b9cf6",
                4.0 => "#26a69a",
                8.0 => "#9c27b0",
                _ => "#ffb74d",
            },
            _ => continue,
        };
        l.color = Some(own.into());
    }
    Some(list)
}

fn ratios(tool: &str) -> Option<Vec<Level>> {
    Some(match tool {
        "fib-retracement" => retracement_levels(),
        "fib-channel" => table(&[0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0, 1.618, 2.618], &[]),
        "fib-circles" | "fib-arcs" => table(&[0.236, 0.382, 0.5, 0.618, 0.786, 1.0, 1.618, 2.618], &[]),
        "fib-ratio-fan" | "fib-wedge" => table(&[0.236, 0.382, 0.5, 0.618, 0.786, 1.0], &[]),
        "fib-fan" => table(&[0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0], &[]),
        "fib-time-zones" => table(&[0.0, 1.0, 2.0, 3.0, 5.0, 8.0, 13.0, 21.0, 34.0], &[]),
        "fib-ext" => {
            let all = [
                0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0, 1.272, 1.414, 1.618, 2.0, 2.272, 2.414, 2.618, 3.0, 3.272, 3.618, 4.236, 4.618,
            ];
            let on = [0.0, 0.382, 0.618, 1.0, 1.272, 1.618, 2.618];
            let off: Vec<f64> = all.into_iter().filter(|v| !on.contains(v)).collect();
            table(&all, &off)
        }
        "fib-extension" => table(&[0.0, 0.382, 0.5, 0.618, 1.0, 1.618, 2.618], &[]),
        "fib-trend-time" => table(&[0.0, 0.382, 0.5, 0.618, 1.0, 1.382, 1.618, 2.0, 2.382, 2.618, 3.0], &[0.5]),
        "gann-fan" => table(&[0.125, 0.25, 0.333, 0.5, 1.0, 2.0, 3.0, 4.0, 8.0], &[]),
        "gann-box" => table(&[0.0, 0.25, 0.382, 0.5, 0.618, 0.75, 1.0], &[0.382, 0.618]),
        "gann-square" => table(&[0.0, 0.25, 0.382, 0.5, 0.618, 0.75, 1.0], &[]),
        _ => return None,
    })
}

/// Shown levels of this drawing.
pub(super) fn shown(c: &Ctx) -> Vec<Level> {
    let mut list = c.d.style.levels.clone().filter(|l| !l.is_empty()).or_else(|| default_levels(&c.d.tool)).unwrap_or_default();
    list.retain(|l| l.visible != Some(false) && l.value.is_finite());
    list
}

pub(super) fn level_color(c: &Ctx, l: &Level) -> Color {
    l.color.as_deref().and_then(Color::hex).unwrap_or_else(|| c.color())
}

fn tinted(c: &Ctx, color: Color) -> Stroke {
    Stroke { color, ..c.stroke() }
}

/// A level's number and its own name, as places on the screen.
struct Marks {
    number: String,
    at: Pt,
    h: Align,
    name_at: Pt,
}

fn ratio_text(v: f64) -> String {
    format!("{}", (v * 1e6).round() / 1e6)
}

/// A level line in its colour, then its number and its name.
fn level(c: &Ctx, o: &mut Out, l: &Level, (a, b): (Pt, Pt), forward: bool, m: Marks) {
    let color = level_color(c, l);
    o.line_ext(a, b, false, forward, tinted(c, color));
    mark(c, o, l, m);
}

fn mark(c: &Ctx, o: &mut Out, l: &Level, m: Marks) {
    let color = level_color(c, l);
    o.text(m.at, m.number, color, step_size(c.word("numbersSize", "small")), m.h, Align::Center);
    if let Some(name) = l.label.as_deref().filter(|n| !n.is_empty() && !c.d.tool.starts_with("gann-")) {
        o.text(m.name_at, name, color, step_size(c.word("labelsSize", "normal")), Align::Center, Align::Center);
    }
}

/// Horizontal level lines across the span of the points.
fn price_levels(c: &Ctx, o: &mut Out, price: impl Fn(f64) -> f64) {
    let (el, er) = c.ext();
    let x0 = if el { c.rect().x } else { c.p[0].x.min(c.p[1].x) };
    let x1 = if er { c.rect().right() } else { c.p[0].x.max(c.p[1].x) };
    let list = sorted(c);
    if c.flag("background", true) {
        for w in list.windows(2) {
            let (y0, y1) = (c.v.y(price(w[0].value)), c.v.y(price(w[1].value)));
            super::opt::quad(o, x0, y0, x1, y1, level_color(c, &w[1]).fade(0.2), false);
        }
    }
    if c.d.tool == "fib-retracement" && c.flag("trendLine", true) {
        o.line(c.p[0], c.p[1], stroke(INK.alpha(0.5), c.width()).dashed());
        // The levels and their numbers pick the drawing, not the line between its points.
        if let Some(line) = o.cmds.last_mut() {
            line.hit = false;
        }
    }
    let from = o.cmds.len();
    let right = c.word("labelSide", "left") == "right";
    let outside = if right { !er } else { !el };
    let x = match (right, outside) {
        (true, true) => x1 + 6.0,
        (true, false) => x1 - 4.0,
        (false, true) => x0 - 6.0,
        (false, false) => x0 + 4.0,
    };
    for l in &list {
        let value = price(l.value);
        let y = c.v.y(value);
        let price = c.d.style.show_prices != Some(false);
        let number = match (c.flag("showRatios", true), price) {
            (true, true) => format!("{} ({value:.p$})", ratio_text(l.value), p = c.v.precision),
            (true, false) => ratio_text(l.value),
            (false, true) => format!("{value:.p$}", p = c.v.precision),
            (false, false) => String::new(),
        };
        let at = pt(x, if outside { y } else { y - 7.0 });
        let h = if right == outside { Align::Start } else { Align::End };
        level(c, o, l, (pt(x0, y), pt(x1, y)), false, Marks { number, at, h, name_at: pt((x0 + x1) * 0.5, y - 7.0) });
    }
    o.cmds[from..].iter_mut().for_each(|c| c.hit = true);
}

/// `start + ratio * (end - start)`, in log price when asked for.
pub(super) fn between(c: &Ctx, start: f64, end: f64, ratio: f64) -> f64 {
    if c.flag("logScale", false) && start > 0.0 && end > 0.0 {
        (start.ln() + ratio * (end.ln() - start.ln())).exp()
    } else {
        start + ratio * (end - start)
    }
}

fn sorted(c: &Ctx) -> Vec<Level> {
    let mut list = shown(c);
    list.sort_by(|a, b| a.value.total_cmp(&b.value));
    list
}

pub fn retracement(c: &Ctx, o: &mut Out) {
    let (a, b) = (c.a_price(0), c.a_price(1));
    let (start, end) = if c.flag("reverse", false) { (a, b) } else { (b, a) };
    price_levels(c, o, |r| between(c, start, end, r));
}

/// The two-point extension: levels counted from the first point towards the second.
pub fn extension_two(c: &Ctx, o: &mut Out) {
    let (a, b) = (c.a_price(0), c.a_price(1));
    price_levels(c, o, |r| a + r * (b - a));
}

pub fn extension(c: &Ctx, o: &mut Out) {
    let x0 = c.p.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let x1 = c.p.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    for l in shown(c) {
        let value = c.a_price(2) + l.value * (c.a_price(1) - c.a_price(0));
        let y = c.v.y(value);
        let number = format!("{} ({value:.p$})", ratio_text(l.value), p = c.v.precision);
        level(c, o, &l, (pt(x0, y), pt(x1, y)), false, Marks { number, at: pt(x0 + 4.0, y - 7.0), h: Align::Start, name_at: pt((x0 + x1) * 0.5, y - 7.0) });
    }
}

pub fn channel(c: &Ctx, o: &mut Out) {
    let by = c.p[2].sub(c.p[0]);
    for l in shown(c) {
        let (a, b) = (c.p[0].add(by.scale(l.value)), c.p[1].add(by.scale(l.value)));
        let at = b.add(pt(5.0, 0.0));
        level(c, o, &l, (a, b), false, Marks { number: ratio_text(l.value), at, h: Align::Start, name_at: at.add(pt(0.0, 13.0)) });
    }
}

/// Rays from the first point through shares of the second one's price.
pub fn ratio_fan(c: &Ctx, o: &mut Out) {
    rays(c, o, |l| ratio_text(l.value));
}

pub fn gann_fan(c: &Ctx, o: &mut Out) {
    rays(c, o, |l| l.label.clone().unwrap_or_else(|| gann_name(l.value)));
}

fn rays(c: &Ctx, o: &mut Out, name: impl Fn(&Level) -> String) {
    let (a, rise) = (c.a_price(0), c.a_price(1) - c.a_price(0));
    for l in shown(c) {
        let to = pt(c.p[1].x, c.v.y(a + rise * l.value));
        let at = to.add(pt(5.0, 0.0));
        level(c, o, &l, (c.p[0], to), true, Marks { number: name(&l), at, h: Align::Start, name_at: at.add(pt(0.0, 13.0)) });
    }
}

fn gann_name(k: f64) -> String {
    if k < 0.999 { format!("1/{:.0}", 1.0 / k) } else { format!("{k:.0}/1") }
}

pub fn fan(c: &Ctx, o: &mut Out) {
    let (a, d) = (c.p[0], c.p[1].sub(c.p[0]));
    let ahead = d.x >= 0.0;
    for l in shown(c) {
        let to = a.add(pt(d.x, d.y * l.value));
        let (by, h) = if ahead { (5.0, Align::Start) } else { (-5.0, Align::End) };
        level(c, o, &l, (a, to), true, Marks { number: ratio_text(l.value), at: to.add(pt(by, 0.0)), h, name_at: to });
        // At 1 both rays are the same diagonal.
        if l.value != 1.0 {
            let to = a.add(pt(d.x * l.value, d.y));
            let by = if d.y >= 0.0 { 12.0 } else { -12.0 };
            level(c, o, &l, (a, to), true, Marks { number: ratio_text(l.value), at: to.add(pt(0.0, by)), h: Align::Center, name_at: to.add(pt(0.0, 12.0)) });
        }
    }
}

/// Arcs of the levels around `centre`, their ratios at the middle of the sweep.
fn rings(c: &Ctx, o: &mut Out, centre: Pt, radius: f64, (from, to): (f64, f64)) {
    if radius < 1.0 {
        return;
    }
    let mid = (from + to) * 0.5;
    for l in shown(c) {
        let r = radius * l.value;
        if r < 0.5 {
            continue;
        }
        let color = level_color(c, &l);
        o.path(&arc(centre, r, r, from, to), tinted(c, color));
        let at = centre.add(pt(mid.cos() * r + 3.0, mid.sin() * r));
        o.text(at, ratio_text(l.value), color, step_size(c.word("numbersSize", "small")), Align::Start, Align::Center);
    }
}

pub fn circles(c: &Ctx, o: &mut Out) {
    rings(c, o, c.p[0], c.p[0].dist(c.p[1]), (0.0, TAU));
}

pub fn arcs(c: &Ctx, o: &mut Out) {
    let d = c.p[1].sub(c.p[0]);
    let toward = d.y.atan2(d.x);
    rings(c, o, c.p[0], c.p[0].dist(c.p[1]), (toward - FRAC_PI_2, toward + FRAC_PI_2));
    o.line(c.p[0], c.p[1], c.stroke());
}

pub fn wedge(c: &Ctx, o: &mut Out) {
    let (a, d, e) = (c.p[0], c.p[1].sub(c.p[0]), c.p[2].sub(c.p[0]));
    let radius = d.x.hypot(d.y);
    let (one, two) = (d.y.atan2(d.x), e.y.atan2(e.x));
    let (mut from, mut to) = (one.min(two), one.max(two));
    // The narrow side.
    if to - from > PI {
        (from, to) = (to, from + TAU);
    }
    rings(c, o, a, radius, (from, to));
    o.line(a, c.p[1], c.stroke());
    let len = e.x.hypot(e.y);
    if len > 1e-6 {
        o.line(a, a.add(e.scale(radius / len)), c.stroke());
    }
}

/// Verticals counted in steps of the time between the first two points.
pub fn time_zones(c: &Ctx, o: &mut Out) {
    let t = |i: usize| c.d.anchors[i].time_ms as f64;
    let unit = t(1) - t(0);
    if unit == 0.0 {
        return;
    }
    let from = t(if c.d.tool == "fib-trend-time" { 2 } else { 0 });
    for l in shown(c) {
        let x = c.v.x((from + l.value * unit) as i64);
        let (top, bottom) = c.pane_span(x);
        level(c, o, &l, (top, bottom), false, Marks { number: ratio_text(l.value), at: pt(x, 9.0), h: Align::Center, name_at: pt(x, 24.0) });
    }
}

pub fn spiral(c: &Ctx, o: &mut Out) {
    let (p0, d) = (c.p[0], c.p[1].sub(c.p[0]));
    let radius = d.x.hypot(d.y);
    if radius < 1.0 {
        return;
    }
    let start = d.y.atan2(d.x);
    let growth = std::f64::consts::GOLDEN_RATIO.ln() / FRAC_PI_2;
    let inner = ((0.5 / radius).ln() / growth).max(-16.0 * PI);
    let steps = ((PI - inner) / (PI / 64.0)) as usize;
    let pts: Vec<Pt> = (0..=steps)
        .map(|i| inner + i as f64 * PI / 64.0)
        .map(|s| p0.add(pt((start + s).cos(), (start + s).sin()).scale(radius * (growth * s).exp())))
        .collect();
    o.path(&pts, c.stroke());
}

/// The time levels switched on in a Gann box.
pub const TIME_LEVELS: [f64; 2] = [0.0, 1.0];

/// Screen x and y of a share of the way between the two points.
fn share(c: &Ctx, k: f64) -> Pt {
    let (a, b) = (c.d.anchors[0], c.d.anchors[1]);
    pt(c.v.x(a.time_ms + (k * (b.time_ms - a.time_ms) as f64) as i64), c.v.y(a.price + k * (b.price - a.price)))
}

pub fn gann_box(c: &Ctx, o: &mut Out) {
    let f = super::shapes::span(c.p[0], c.p[1]);
    let times: Vec<f64> = c.d.style.extra.get("timeLevels").and_then(|v| v.as_array()).map_or(TIME_LEVELS.to_vec(), |a| a.iter().filter_map(serde_json::Value::as_f64).collect());
    let all = c.d.style.levels.clone().filter(|l| !l.is_empty()).or_else(|| default_levels(&c.d.tool)).unwrap_or_default();
    for l in &all {
        let name = |key: &str| if c.flag(key, true) { l.label.clone().unwrap_or_else(|| ratio_text(l.value)) } else { String::new() };
        let at = share(c, l.value);
        if l.visible != Some(false) {
            let left = pt(f.x - 5.0, at.y);
            level(c, o, l, (pt(f.x, at.y), pt(f.right(), at.y)), false, Marks { number: name("leftLabels"), at: left, h: Align::End, name_at: left });
            let right = pt(f.right() + 5.0, at.y);
            mark(c, o, l, Marks { number: name("rightLabels"), at: right, h: Align::Start, name_at: right });
        }
        if times.iter().any(|t| (t - l.value).abs() < 1e-9) {
            let top = pt(at.x, f.y - 5.0);
            level(c, o, l, (pt(at.x, f.y), pt(at.x, f.bottom())), false, Marks { number: name("topLabels"), at: top, h: Align::Center, name_at: top });
            let bottom = pt(at.x, f.bottom() + 5.0);
            mark(c, o, l, Marks { number: name("bottomLabels"), at: bottom, h: Align::Center, name_at: bottom });
        }
    }
    if c.flag("angles", false) {
        let color = all.iter().find(|l| l.value == 1.0).map_or(NEUTRAL, |l| level_color(c, l));
        o.line(pt(f.x, f.y), pt(f.right(), f.bottom()), tinted(c, color));
        o.line(pt(f.x, f.bottom()), pt(f.right(), f.y), tinted(c, color));
    }
}

pub fn gann_square(c: &Ctx, o: &mut Out) {
    let (a, d) = (c.p[0], c.p[1].sub(c.p[0]));
    let f = super::shapes::span(c.p[0], c.p[1]);
    for l in shown(c) {
        let at = share(c, l.value);
        let left = pt(f.x - 5.0, at.y);
        let number = l.label.clone().unwrap_or_else(|| ratio_text(l.value));
        level(c, o, &l, (pt(f.x, at.y), pt(f.right(), at.y)), false, Marks { number, at: left, h: Align::End, name_at: left });
        o.line(pt(at.x, f.y), pt(at.x, f.bottom()), tinted(c, level_color(c, &l)));
    }
    let hue = |s: &str| Color::hex(s).unwrap_or(NEUTRAL);
    for (name, w, h, color) in [("3x1", 3.0, 1.0, "#f23645"), ("2x1", 2.0, 1.0, "#ff9800"), ("1x1", 1.0, 1.0, "#b2b5be"), ("1x2", 1.0, 2.0, "#089981"), ("1x3", 1.0, 3.0, "#5b9cf6")] {
        let to = a.add(if w > h { pt(d.x, d.y * h / w) } else { pt(d.x * w / h, d.y) });
        o.line(a, to, tinted(c, hue(color)));
        o.text(to.add(pt(4.0, 0.0)), name, hue(color), step_size(c.word("numbersSize", "small")), Align::Start, Align::Center);
    }
    if d.x.abs() >= 1.0 && d.y.abs() >= 1.0 {
        for (k, color) in [(0.25, "#f23645"), (0.5, "#ff9800"), (0.75, "#4caf50"), (1.0, "#089981")] {
            let quarter: Vec<Pt> = (0..=24).map(|i| FRAC_PI_2 * f64::from(i) / 24.0).map(|t| a.add(pt(k * d.x * t.cos(), k * d.y * t.sin()))).collect();
            o.path(&quarter, tinted(c, hue(color)));
        }
    }
}
