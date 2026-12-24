//! What the settings add on top of a tool's own picture: arrowheads and the figures of a line.

use super::{Ctx, Tool};
use super::lines::{bars_text, slate};
use crate::Rect;
use crate::geometry::{Pt, pt};
use crate::shape::{Align, Face, INK, Out, text_width};

pub(super) fn head(c: &Ctx, o: &mut Out, from: Pt, tip: Pt) {
    let angle = (tip.y - from.y).atan2(tip.x - from.x);
    let size = (c.width() * 3.5).max(9.0);
    let wing = |s: f64| tip.sub(pt((angle + s).cos(), (angle + s).sin()).scale(size));
    let spread = std::f64::consts::PI / 7.0;
    o.fill(&[tip, wing(-spread), wing(spread)], c.color(), true);
}

/// The statistics a trend line lists.
pub(super) fn stats(c: &Ctx) -> Vec<String> {
    let s = &c.d.style;
    let [a, b] = [&c.d.anchors[0], &c.d.anchors[1]];
    let delta = b.price - a.price;
    let price = (s.stat_price == Some(true)).then(|| format!("{delta:.p$}", p = c.v.precision));
    let percent = (s.stat_percent == Some(true)).then(|| format!("{:.2}%", if a.price != 0.0 { delta / a.price * 100.0 } else { 0.0 }));
    let mut out: Vec<String> = match (price, percent) {
        (Some(p), Some(pct)) => vec![format!("{p} ({pct})")],
        (p, pct) => p.or(pct).into_iter().collect(),
    };
    if s.stat_bars == Some(true) {
        out.push(bars_text(c.bars_between()));
    }
    if s.stat_time == Some(true) {
        out.push(super::trading::duration(b.time_ms - a.time_ms));
    }
    if s.stat_angle == Some(true) {
        out.push(format!("{:.0}°", (c.p[0].y - c.p[1].y).atan2(c.p[1].x - c.p[0].x).to_degrees()));
    }
    out
}

pub(super) fn paint_stats(c: &Ctx, o: &mut Out) {
    let rows = stats(c);
    if rows.is_empty() {
        return;
    }
    let (a, b) = (c.p[0], c.p[1]);
    let (left, right) = if b.x >= a.x { (a, b) } else { (b, a) };
    let w = rows.iter().map(|r| text_width(r, 12.0, Face::default())).fold(0.0, f64::max) + 16.0;
    let (x, y) = match c.d.style.stats_position.as_deref() {
        Some("left") => (left.x - 12.0 - w, left.y),
        Some("center") => ((a.x + b.x - w) * 0.5, (a.y + b.y) * 0.5),
        _ => (right.x + 12.0, right.y),
    };
    let y = y + 12.0;
    slate(o, Rect { x, y, w, h: rows.len() as f64 * 18.0 + 8.0 }, 4.0, true);
    for (i, r) in rows.into_iter().enumerate() {
        o.text(pt(x + 8.0, y + 13.0 + 18.0 * i as f64), r, INK, 12.0, Align::Start, Align::Center);
    }
}

/// The point a brush stroke's arrow comes from: far enough back to show where it was going.
fn aim(pts: &[Pt], tip: Pt) -> Option<Pt> {
    pts.iter().copied().find(|p| p.dist(tip) >= 8.0).or_else(|| pts.last().copied())
}

pub(super) fn paint(c: &Ctx, t: &Tool, o: &mut Out) {
    let s = &c.d.style;
    if let ("trendline" | "arrow-line" | "path" | "brush", [first, .., last]) = (t.id, &c.p[..]) {
        let back: Vec<Pt> = c.p.iter().rev().skip(1).copied().collect();
        let (start, end) = if t.id == "brush" { (aim(&c.p[1..], *first), aim(&back, *last)) } else { (Some(c.p[1]), Some(back[0])) };
        if let Some(from) = start.filter(|_| s.arrow_left == Some(true)) {
            head(c, o, from, *first);
        }
        // A path and an arrow end in one unless it is turned off.
        if let Some(from) = end.filter(|_| s.arrow_right.unwrap_or(matches!(t.id, "path" | "arrow-line"))) {
            head(c, o, from, *last);
        }
    }
    if t.id == "trendline" && c.p.len() > 1 && s.always_show_stats == Some(true) {
        paint_stats(c, o);
    }
}
