use zentra_core::Ohlcv;

use super::Ctx;
use super::label::line_around;
use super::opt::{price_tag, quad};
use crate::geometry::{Pt, clip_line, pt};
use crate::shape::{Align, BEAR, BULL, Color, Dash, Face, INK, NEUTRAL, Out, SLATE, SLATE_EDGE, Stroke, arc, contrast, rounded, stroke, text_width};
use crate::Rect;

pub fn trendline(c: &Ctx, o: &mut Out) {
    line_around(c, o, (c.p[0], c.p[1]), c.ext(), c.stroke());
}

pub fn ray(c: &Ctx, o: &mut Out) {
    line_around(c, o, (c.p[0], c.p[1]), (false, true), c.stroke());
}

pub fn extended(c: &Ctx, o: &mut Out) {
    line_around(c, o, (c.p[0], c.p[1]), (true, true), c.stroke());
}

/// The slate plate behind the figures of a line.
pub(super) fn slate(o: &mut Out, area: Rect, radius: f64, edge: bool) {
    o.plate(&rounded(area, radius), SLATE.alpha(0.9), edge.then(|| stroke(SLATE_EDGE.alpha(0.9), 1.0)), false);
}

pub fn info(c: &Ctx, o: &mut Out) {
    let (a, b) = (c.p[0], c.p[1]);
    o.line(a, b, c.stroke());
    let delta = c.a_price(1) - c.a_price(0);
    let pct = if c.a_price(0) != 0.0 { delta / c.a_price(0) * 100.0 } else { 0.0 };
    let sign = if delta >= 0.0 { "+" } else { "" };
    let text = format!("{sign}{delta:.p$} ({sign}{pct:.2}%)  {}", bars_text(c.bars_between().abs()), p = c.v.precision);
    let face = Face { mono: true, ..Face::default() };
    let at = a.mid(b);
    let area = Rect { x: at.x - 2.0, y: at.y - 22.0, w: text_width(&text, 11.0, face) + 12.0, h: 18.0 };
    slate(o, area, 3.0, true);
    o.write(pt(area.x + 6.0, area.y + 9.0), text, if delta >= 0.0 { BULL } else { BEAR }, 11.0, Align::Start, Align::Center, face, false);
}

pub(super) fn bars_text(n: f64) -> String {
    let n = n.round();
    let name = if n.abs() == 1.0 { crate::msg("drawing.label.bar", "bar") } else { crate::msg("drawing.label.bars", "bars") };
    format!("{} {name}", if n == 0.0 { 0.0 } else { n })
}

pub fn trend_angle(c: &Ctx, o: &mut Out) {
    let (a, b) = (c.p[0], c.p[1]);
    let color = c.color();
    line_around(c, o, (a, b), (false, false), c.stroke());
    let d = b.sub(a);
    let r = (d.x.hypot(d.y) * 0.3).min(30.0);
    o.line(a, pt(a.x + d.x.abs().max(r + 20.0), a.y), Stroke { color: color.fade(0.4), width: 1.0, dash: Dash::Even });
    let end = d.y.atan2(d.x);
    if r > 1.0 {
        o.path(&arc(a, r, r, end.min(0.0), end.max(0.0)), stroke(color, 1.5));
    }
    let at = pt(a.x + r + 6.0, if d.y < 0.0 { a.y + 14.0 } else { a.y - 6.0 });
    let face = Face { halo: 3.0, ..Face::default() };
    o.write(at, format!("{:.1}°", (-d.y).atan2(d.x).to_degrees()), color, 11.0, Align::Start, Align::Base, face, false);
}

/// A tag in the line's colour, square, at the edge of the plot.
fn tag(o: &mut Out, x: impl Fn(f64) -> f64, top: f64, text: String, back: Color) {
    let w = text_width(&text, 11.0, Face::default()) + 10.0;
    let x = x(w);
    quad(o, x, top, x + w, top + 18.0, back, false);
    o.text(pt(x + 5.0, top + 9.0), text, contrast(back), 11.0, Align::Start, Align::Center);
}

pub fn hline(c: &Ctx, o: &mut Out) {
    let (r, y) = (c.rect(), c.p[0].y);
    o.line(pt(r.x, y), pt(r.right(), y), c.stroke());
    if c.d.style.show_prices == Some(true) {
        tag(o, |w| (r.right() - w).max(r.x), y - 9.0, price_tag(c.a_price(0)), c.color());
    }
}

pub fn hray(c: &Ctx, o: &mut Out) {
    let p = c.p[0];
    o.line(p, pt(c.rect().right(), p.y), c.stroke());
}

pub fn vline(c: &Ctx, o: &mut Out) {
    let x = c.p[0].x;
    let (top, bottom) = c.pane_span(x);
    o.line(top, bottom, c.stroke());
    if c.d.style.show_date != Some(false) {
        let r = c.rect();
        let text = crate::time_text(c.d.anchors[0].time_ms, c.v.timezone, c.v.interval < 86_400_000.0);
        tag(o, |w| (x - w * 0.5).min(r.right() - w).max(r.x), c.v.bottom - 18.0, text, c.color());
    }
}

pub fn crossline(c: &Ctx, o: &mut Out) {
    let (r, p) = (c.rect(), c.p[0]);
    o.line(pt(r.x, p.y), pt(r.right(), p.y), c.stroke());
    let (top, bottom) = c.pane_span(p.x);
    o.line(top, bottom, c.stroke());
}

/// Offset of `p2` perpendicular to the line `p0`-`p1`.
pub(super) fn perpendicular(p0: Pt, p1: Pt, p2: Pt) -> Pt {
    let d = p1.sub(p0);
    let len = d.x * d.x + d.y * d.y;
    let t = if len > 1e-6 { ((p2.x - p0.x) * d.x + (p2.y - p0.y) * d.y) / len } else { 0.0 };
    p2.sub(p0.add(d.scale(t)))
}

/// Two lines with the area between them shaded.
fn band(c: &Ctx, o: &mut Out, a: [Pt; 2], b: [Pt; 2]) {
    if let Some(fill) = c.filled() {
        o.fill(&[a[0], a[1], b[1], b[0]], fill, true);
    }
    o.line(a[0], a[1], c.stroke());
    o.line(b[0], b[1], c.stroke());
}

/// The third point is the parallel's price halfway along.
pub fn parallel_channel(c: &Ctx, o: &mut Out) {
    let by = c.a_price(2) - (c.a_price(0) + c.a_price(1)) * 0.5;
    let moved = |i: usize| pt(c.p[i].x, c.v.y(c.a_price(i) + by));
    band(c, o, [c.p[0], c.p[1]], [moved(0), moved(1)]);
}

pub fn flat_channel(c: &Ctx, o: &mut Out) {
    let y = c.p[2].y;
    band(c, o, [c.p[0], c.p[1]], [pt(c.p[0].x, y), pt(c.p[1].x, y)]);
}

pub fn disjoint_channel(c: &Ctx, o: &mut Out) {
    band(c, o, [c.p[0], c.p[1]], [c.p[2], c.p[3]]);
}

/// Where the third handle of a channel sits: halfway along, at its own price.
pub(super) fn channel_handles(c: &Ctx) -> Option<Vec<Pt>> {
    let [a, b, third] = c.p[..] else { return None };
    Some(vec![a, b, pt((a.x + b.x) * 0.5, third.y)])
}

/// Least squares of closes: `(intercept, slope, standard deviation)`.
pub(super) fn linear_regression(bars: &[Ohlcv]) -> Option<(f64, f64, f64)> {
    let n = bars.len() as f64;
    if n < 2.0 {
        return None;
    }
    let (mut sx, mut sy, mut sxy, mut sxx) = (0.0, 0.0, 0.0, 0.0);
    for (i, b) in bars.iter().enumerate() {
        let x = i as f64;
        sx += x;
        sy += b.close;
        sxy += x * b.close;
        sxx += x * x;
    }
    let slope = (n * sxy - sx * sy) / (n * sxx - sx * sx);
    let intercept = (sy - slope * sx) / n;
    let sq: f64 = bars.iter().enumerate().map(|(i, b)| (b.close - intercept - slope * i as f64).powi(2)).sum();
    Some((intercept, slope, (sq / n).sqrt()))
}

/// Index of the last bar at or before `time_ms` (0 if the time precedes all bars).
pub(super) fn bar_at(bars: &[Ohlcv], time_ms: i64) -> usize {
    bars.partition_point(|b| b.time_ms <= time_ms).saturating_sub(1)
}

/// Cache key of a computation over `source` bars.
pub(super) fn series_key(c: &Ctx, params: &str) -> String {
    let s = c.v.source;
    let first = s.first().map(|b| b.time_ms);
    let last = s.last().map(|b| (b.time_ms, b.high, b.low, b.close, b.volume));
    format!("{}|{first:?}|{last:?}|{params}", s.len())
}

/// The bars between two times, both ends included.
pub(super) fn bars_in(bars: &[Ohlcv], a: i64, b: i64) -> std::ops::Range<usize> {
    let from = bars.partition_point(|x| x.time_ms < a.min(b));
    from..bars.partition_point(|x| x.time_ms <= a.max(b)).max(from)
}

struct Fit {
    x: [f64; 2],
    mid: [f64; 2],
    dev: f64,
    r2: f64,
}

fn fit(c: &Ctx) -> Option<Fit> {
    let bars = c.v.source;
    let range = bars_in(bars, c.d.anchors.first()?.time_ms, c.d.anchors.get(1)?.time_ms);
    let part = &bars[range.clone()];
    let data = c.cache.get(&c.d.id, series_key(c, &format!("reg|{range:?}")), || {
        let Some((intercept, slope, dev)) = linear_regression(part) else { return Vec::new() };
        let mean = part.iter().map(|b| b.close).sum::<f64>() / part.len() as f64;
        let total: f64 = part.iter().map(|b| (b.close - mean).powi(2)).sum();
        let r2 = if total > 0.0 { (1.0 - dev * dev * part.len() as f64 / total).clamp(0.0, 1.0) } else { 0.0 };
        vec![intercept, intercept + slope * (part.len() - 1) as f64, dev, r2]
    });
    let [m0, m1, dev, r2] = data[..] else { return None };
    Some(Fit { x: [c.v.x(part[0].time_ms), c.v.x(part[part.len() - 1].time_ms)], mid: [m0, m1], dev, r2 })
}

pub(super) fn regression_handles(c: &Ctx) -> Option<Vec<Pt>> {
    let f = fit(c)?;
    Some(vec![pt(f.x[0], c.v.y(f.mid[0])), pt(f.x[1], c.v.y(f.mid[1]))])
}

pub fn regression(c: &Ctx, o: &mut Out) {
    let Some(f) = fit(c) else {
        // Something to grab where there is nothing to fit.
        o.line(c.p[0], c.p[1], c.stroke().dashed());
        return;
    };
    let line = |by: f64| [pt(f.x[0], c.v.y(f.mid[0] + by)), pt(f.x[1], c.v.y(f.mid[1] + by))];
    let (u, l, m) = (line(2.0 * f.dev), line(-2.0 * f.dev), line(0.0));
    o.fill(&[m[0], m[1], u[1], u[0]], c.paint("upperFill", BULL.alpha(0.15)), true);
    o.fill(&[m[0], m[1], l[1], l[0]], c.paint("lowerFill", BEAR.alpha(0.15)), true);
    let of = |color: Color| stroke(color, c.width());
    o.line(u[0], u[1], c.line_of("upperColor", "upperStyle", of(BULL)));
    o.line(l[0], l[1], c.line_of("lowerColor", "lowerStyle", of(BEAR)));
    let middle = c.d.style.mid_color.as_deref().and_then(Color::hex).unwrap_or(NEUTRAL);
    o.line(m[0], m[1], Stroke { dash: Dash::named(c.d.style.mid_style.as_deref()), ..of(middle) });
    if c.flag("showR2", true) {
        let text = format!("R² {:.0}%", f.r2 * 100.0);
        let w = text_width(&text, 11.0, Face::default()) + 10.0;
        let at = pt(m[0].x - 4.0 - w, m[0].y - 9.0);
        slate(o, Rect { x: at.x, y: at.y - 8.0, w, h: 16.0 }, 3.0, false);
        o.text(pt(at.x + 5.0, at.y), text, INK, 11.0, Align::Start, Align::Center);
    }
}

fn fork(c: &Ctx, o: &mut Out, origin: Pt, shifted: bool) {
    let (a, b, t) = (c.p[0], c.p[1], c.p[2]);
    let mid = b.mid(t);
    let d = mid.sub(origin);
    let s = c.stroke();
    o.line_ext(origin, mid, false, true, s);
    o.line_ext(b, b.add(d), false, true, s);
    o.line_ext(t, t.add(d), false, true, s);
    o.line(b, t, s);
    if shifted {
        o.line(a, b, s);
    }
}

pub fn pitchfork(c: &Ctx, o: &mut Out) {
    fork(c, o, c.p[0], false);
}
pub fn schiff(c: &Ctx, o: &mut Out) {
    fork(c, o, pt(c.p[0].x, c.v.y((c.a_price(0) + c.a_price(1)) * 0.5)), true);
}
pub fn modified_schiff(c: &Ctx, o: &mut Out) {
    fork(c, o, c.p[0].mid(c.p[1]), true);
}
pub fn inside(c: &Ctx, o: &mut Out) {
    let (a, b, t) = (c.p[0], c.p[1], c.p[2]);
    let (base, mid) = (a.mid(b), b.mid(t));
    let d = t.sub(base);
    let s = c.stroke();
    for from in [mid, b, t] {
        o.line_ext(from, from.add(d), false, true, s);
    }
    for (from, to) in [(b, t), (base, t), (a, b)] {
        o.line(from, to, s);
    }
}

/// A dashed line of the drawing's own over the pane, where a tool finds nothing to show.
pub(super) fn missing(c: &Ctx, o: &mut Out) {
    let (top, bottom) = c.pane_span(c.p[0].x.round() + 0.5);
    if clip_line(top, bottom, o.clip, false, false).is_some() {
        o.line(top, bottom, stroke(INK.alpha(0.35), 1.0).dashed());
    }
}
