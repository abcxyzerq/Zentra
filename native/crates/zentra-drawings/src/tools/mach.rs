//! Sonic figures and the Dedekind tessellation.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::fib::{level_color, shown};
use super::{Ctx, levels};
use crate::geometry::{Pt, Rect, pt};
use crate::model::Level;
use crate::shape::{Align, Out, Stroke, arc};

pub fn sonic_levels() -> Vec<Level> {
    let mut l = levels(&[
        (1.0, "#38c0fd"), (2.0, "#5b9cf6"), (3.0, "#089981"), (4.0, "#4caf50"), (5.0, "#ff9800"), (6.0, "#f23645"),
        (7.0, "#e91e63"), (8.0, "#9c27b0"), (9.0, "#787b86"), (10.0, "#26a69a"), (11.0, "#ab47bc"), (12.0, "#ef5350"),
    ]);
    // The last six wait switched off.
    l[6..].iter_mut().for_each(|level| level.visible = Some(false));
    l
}

pub fn golden_levels() -> Vec<Level> {
    levels(&[
        (0.236, "#f23645"), (0.382, "#ff9800"), (0.5, "#4caf50"), (0.618, "#089981"), (0.786, "#5b9cf6"), (1.0, "#787b86"),
        (1.618, "#f23645"), (2.618, "#ff9800"), (4.236, "#4caf50"), (6.854, "#089981"), (11.09, "#5b9cf6"),
    ])
}

/// Whether the circle's line passes through `r`.
fn crosses(r: Rect, centre: Pt, radius: f64) -> bool {
    let near = pt(centre.x.clamp(r.x, r.right()), centre.y.clamp(r.y, r.bottom()));
    let far = pt((centre.x - r.x).abs().max((centre.x - r.right()).abs()), (centre.y - r.y).abs().max((centre.y - r.bottom()).abs()));
    centre.dist(near) <= radius && far.x.hypot(far.y) >= radius
}

/// The outermost points of a sonic figure, its rays at their whole length.
pub(super) fn reach(c: &Ctx) -> Vec<Pt> {
    let (p0, p1) = (c.p[0], c.p[c.p.len() - 1]);
    let r = p0.dist(p1) * 0.5;
    let most = shown(c).iter().map(|l| l.value).fold(0.0, f64::max);
    if r < 1.0 || most <= 0.0 {
        return vec![p0, p1];
    }
    let mach = mach_of(c);
    let dir = p1.sub(p0).scale(0.5 / r);
    let nose = p0.mid(p1).sub(dir.scale(mach * r));
    let mut out = vec![nose];
    for l in shown(c).iter().filter(|l| l.value > 0.0) {
        let (radius, centre) = (r * l.value, nose.add(dir.scale(r * l.value * mach)));
        out.extend([centre.add(pt(radius, radius)), centre.sub(pt(radius, radius))]);
    }
    let len = mach * r * most + 2.0 * r;
    let (base, half) = (dir.y.atan2(dir.x), if mach <= 1.0 { FRAC_PI_2 } else { (1.0 / mach).asin() });
    out.extend([base + half, base - half].map(|a| nose.add(pt(a.cos(), a.sin()).scale(len))));
    out
}

fn mach_of(c: &Ctx) -> f64 {
    if c.d.tool.ends_with("supersonic") { c.d.style.mach.unwrap_or(MACH).clamp(1.01, 20.0) } else { 1.0 }
}

/// Circles of radius `k * r` whose centres sit `k * mach * r` from the nose. The circle of ratio 1
/// has the two points as a diameter; at `mach` 1 all of them touch at the first point.
pub fn waves(c: &Ctx, o: &mut Out) {
    let mach = mach_of(c);
    let (p0, p1) = (c.p[0], c.p[1]);
    let r = p0.dist(p1) * 0.5;
    let mut list = shown(c);
    list.retain(|l| l.value > 0.0);
    list.sort_by(|a, b| a.value.total_cmp(&b.value));
    if r < 1.0 || list.is_empty() {
        return o.line(p0, p1, c.stroke());
    }
    let dir = p1.sub(p0).scale(0.5 / r);
    let nose = p0.mid(p1).sub(dir.scale(mach * r));
    let mut names = Vec::new();
    for l in &list {
        let radius = r * l.value;
        let centre = nose.add(dir.scale(radius * mach));
        let color = level_color(c, l);
        // Nothing to tessellate when the ring passes wholly beside or around the pane.
        if crosses(o.clip, centre, radius) {
            // Chords within a third of a pixel of the circle.
            let steps = ((radius.sqrt() * 4.0).ceil() as usize).clamp(24, 240);
            let ring: Vec<Pt> = (0..=steps).map(|i| TAU * i as f64 / steps as f64).map(|a| centre.add(pt(a.cos(), a.sin()).scale(radius))).collect();
            o.path(&ring, Stroke { color, ..c.stroke() });
        }
        names.push((centre.add(dir.scale(radius)).add(pt(4.0, 0.0)), format!("{}", (l.value * 1000.0).round() / 1000.0), color));
    }
    let line = Stroke { width: c.width() + 0.5, ..c.stroke() };
    let len = mach * r * list[list.len() - 1].value + 2.0 * r;
    let base = dir.y.atan2(dir.x);
    let to = |a: f64| nose.add(pt(a.cos(), a.sin()).scale(len));
    if mach <= 1.0 {
        o.line(to(base - FRAC_PI_2), to(base + FRAC_PI_2), line);
    } else {
        let half = (1.0 / mach).asin();
        o.line(nose, to(base + half), line);
        o.line(nose, to(base - half), line);
    }
    let dot = (c.width() + 1.5).max(2.5);
    o.fill(&arc(nose, dot, dot, 0.0, TAU), c.color(), true);
    if c.flag("ratios", true) {
        for (at, name, color) in names {
            o.text(at, name, color, 12.0, Align::Start, Align::Center);
        }
    }
}

pub const MACH: f64 = 2.0;

pub const DEPTH: i64 = 24;

/// Whether a semicircle of radius `1/n` stands on `k/n`.
pub(crate) fn is_centre(k: i64, n: i64) -> bool {
    let q = k * k - 1;
    q % n == 0 && (n % 2 == 1 || n % 8 == 0 && (q / n) % 2 != 0)
}

/// The box is one unit high; the width shows as much of the real line as fits.
pub fn dedekind(c: &Ctx, o: &mut Out) {
    let area = super::shapes::span(c.p[0], c.p[1]);
    if area.w < 1.0 || area.h < 1.0 {
        return;
    }
    let s = c.stroke();
    o.polygon(&super::shapes::corners(area), Stroke { color: s.color.fade(0.45), ..s }, None);
    let depth = c.d.style.choice.as_deref().and_then(|d| d.parse().ok()).unwrap_or(DEPTH).clamp(1, 64);
    let span = area.w / area.h;
    let x = |u: f64| area.x + u * area.h;
    let bottom = area.bottom();
    let pane = o.clip;
    let (l, t) = (pane.x.max(area.x), pane.y.max(area.y));
    o.clip = Rect { x: l, y: t, w: (pane.right().min(area.right()) - l).max(0.0), h: (pane.bottom().min(bottom) - t).max(0.0) };
    for k in (1..=(span * 2.0).ceil() as i64).step_by(2) {
        o.line(pt(x(k as f64 * 0.5), bottom), pt(x(k as f64 * 0.5), area.y), s);
    }
    for n in 1..=depth {
        let radius = area.h / n as f64;
        if radius < 0.75 {
            break;
        }
        for k in (-n..=((span + 1.0) * n as f64).ceil() as i64).filter(|k| is_centre(*k, n)) {
            let centre = pt(x(k as f64 / n as f64), bottom);
            if centre.x + radius < area.x || centre.x - radius > area.right() {
                continue;
            }
            // shortcut: 64 chords at most per arc, raise when a box is drawn thousands of pixels high.
            let steps = ((radius.sqrt() * 3.0).ceil() as usize).clamp(8, 64);
            let pts: Vec<Pt> = (0..=steps).map(|i| PI + PI * i as f64 / steps as f64).map(|a| centre.add(pt(a.cos(), a.sin()).scale(radius))).collect();
            o.path(&pts, s);
        }
    }
    o.clip = pane;
}
