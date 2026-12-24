use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::Ctx;
use super::label::{line_around, line_height};
use super::lines::perpendicular;
use super::opt::price_tag;
use crate::Rect;
use crate::geometry::{Pt, pt};
use crate::msg;
use crate::shape::{Align, BACK, Color, Dash, Face, Out, Stroke, arc, contrast, corner, rounded, stroke, text_width};

fn outline(c: &Ctx, o: &mut Out, pts: &[Pt]) {
    o.polygon(pts, c.stroke(), c.filled());
}

pub(super) fn corners(r: Rect) -> [Pt; 4] {
    [pt(r.x, r.y), pt(r.right(), r.y), pt(r.right(), r.bottom()), pt(r.x, r.bottom())]
}

pub(super) fn span(a: Pt, b: Pt) -> Rect {
    Rect { x: a.x.min(b.x), y: a.y.min(b.y), w: (b.x - a.x).abs(), h: (b.y - a.y).abs() }
}

/// The box on screen, run to the edges of the plot where it is extended.
fn rect_area(c: &Ctx) -> Rect {
    let mut r = span(c.p[0], c.p[1]);
    let (left, right) = c.ext();
    let end = if right { c.rect().right() } else { r.right() };
    if left {
        r.x = c.rect().x;
    }
    r.w = end - r.x;
    r
}

pub fn rect(c: &Ctx, o: &mut Out) {
    let r = rect_area(c);
    outline(c, o, &corners(r));
    if c.d.style.show_midline == Some(true) {
        let s = &c.d.style;
        let color = s.mid_color.as_deref().filter(|v| !v.is_empty()).and_then(Color::hex).unwrap_or_else(|| c.color());
        let line = Stroke { color, width: s.mid_width.unwrap_or(1.0), dash: Dash::named(Some(s.mid_style.as_deref().unwrap_or("dashed"))) };
        let y = r.y + r.h * 0.5;
        line_around(c, o, (pt(r.x, y), pt(r.right(), y)), (false, false), line);
    }
}

/// Two dragged corners, the two others, then the middles of the edges.
pub(super) fn rect_handles(c: &Ctx) -> Option<Vec<Pt>> {
    let [a, b] = c.p[..] else { return None };
    let m = a.mid(b);
    let r = span(a, b);
    Some(vec![a, b, pt(b.x, a.y), pt(a.x, b.y), pt(m.x, r.y), pt(r.right(), m.y), pt(m.x, r.bottom()), pt(r.x, m.y)])
}

pub fn rotated_rect(c: &Ctx, o: &mut Out) {
    let (a, b) = (c.p[0], c.p[1]);
    let off = perpendicular(a, b, c.p[2]);
    outline(c, o, &[a, b, b.add(off), a.add(off)]);
}

pub fn ellipse(c: &Ctx, o: &mut Out) {
    let r = span(c.p[0], c.p[1]);
    outline(c, o, &arc(c.p[0].mid(c.p[1]), r.w * 0.5, r.h * 0.5, 0.0, TAU));
}

pub fn circle(c: &Ctx, o: &mut Out) {
    let r = c.p[0].dist(c.p[1]);
    if r >= 1.0 {
        outline(c, o, &arc(c.p[0], r, r, 0.0, TAU));
    }
}

pub fn triangle(c: &Ctx, o: &mut Out) {
    outline(c, o, &c.p[..3]);
}

/// A dome over the first two points; the third gives its height.
pub fn arc_tool(c: &Ctx, o: &mut Out) {
    let (a, b) = (c.p[0], c.p[1]);
    let (mid, half) = (a.mid(b), b.sub(a).scale(0.5));
    let len = half.x.hypot(half.y);
    if len < 1e-6 {
        return o.line(a, b, c.stroke());
    }
    let normal = pt(-half.y / len, half.x / len);
    // Signed twice over, the height always points to the third point.
    let rise = normal.scale((c.p[2].y - mid.y) * normal.y);
    let dome: Vec<Pt> = (0..=40).map(|i| f64::from(i) / 40.0 * PI).map(|t| mid.add(half.scale(t.cos())).add(rise.scale(t.sin()))).collect();
    outline(c, o, &dome);
}

/// The third point pulls the line from the first to the second.
pub fn curve(c: &Ctx, o: &mut Out) {
    let (a, b, pull) = (c.p[0], c.p[1], c.p[2]);
    let pts: Vec<Pt> = (0..=48)
        .map(|i| f64::from(i) / 48.0)
        .map(|t| a.scale((1.0 - t) * (1.0 - t)).add(pull.scale(2.0 * (1.0 - t) * t)).add(b.scale(t * t)))
        .collect();
    if let Some(fill) = c.filled() {
        o.fill(&pts, fill, true);
    }
    o.path(&pts, c.stroke());
}

pub fn polyline(c: &Ctx, o: &mut Out) {
    o.path(&c.p, c.stroke());
}

pub fn highlighter(c: &Ctx, o: &mut Out) {
    let color = c.color();
    let color = if color.3 == 255 { color.alpha(c.d.style.fill_opacity.unwrap_or(1.0)) } else { color };
    o.path(&c.p, stroke(color, c.width()));
}

pub fn arrow_line(c: &Ctx, o: &mut Out) {
    o.line(c.p[0], c.p[1], c.stroke());
}

/// A block arrow with its tip on the point.
fn marker(c: &Ctx, o: &mut Out, down: f64) {
    let shape = [(0.0, 0.0), (-9.0, 11.0), (-3.5, 11.0), (-3.5, 22.0), (3.5, 22.0), (3.5, 11.0), (9.0, 11.0)];
    o.fill(&shape.map(|(x, y)| c.p[0].add(pt(x, y * down))), c.color(), true);
}

pub fn arrow_up(c: &Ctx, o: &mut Out) {
    marker(c, o, 1.0);
}
pub fn arrow_down(c: &Ctx, o: &mut Out) {
    marker(c, o, -1.0);
}

/// The characters a flag or icon can be, by the name they are saved under.
pub const GLYPHS: [(&str, &str); 12] = [
    ("star", "★"), ("star-outline", "☆"), ("circle", "●"), ("diamond", "◆"), ("triangle", "▲"), ("triangle-down", "▼"),
    ("arrow", "➤"), ("flag", "⚑"), ("plus", "✚"), ("cross", "✕"), ("heart", "❤"), ("suit", "♦"),
];

pub fn glyph(c: &Ctx, o: &mut Out) {
    let own = if c.d.tool == "flag-mark" { "flag" } else { "star" };
    let name = c.d.style.choice.as_deref().unwrap_or(own);
    let shape = GLYPHS.iter().find(|g| g.0 == name).or_else(|| GLYPHS.iter().find(|g| g.0 == own)).map_or("★", |g| g.1);
    let size = 22.0 * c.d.style.marker_size.unwrap_or(1.0);
    o.write(c.p[0], shape, c.color(), size, Align::Center, Align::Center, Face::default(), true);
}

/// Painted by the text every drawing can carry.
pub fn text(_: &Ctx, _: &mut Out) {}

struct Words {
    lines: Vec<String>,
    w: f64,
    h: f64,
}

fn words(c: &Ctx, text: &str, pad: Pt) -> Words {
    let lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let w = lines.iter().map(|l| text_width(l, c.size(), c.face())).fold(8.0, f64::max);
    let h = lines.len() as f64 * line_height(c.size());
    Words { lines, w: w + pad.x * 2.0, h: h + pad.y * 2.0 }
}

fn typed<'a>(c: &'a Ctx, fallback: &'static str) -> &'a str {
    c.d.style.text.as_deref().filter(|t| !t.is_empty()).unwrap_or(fallback)
}

fn ink(c: &Ctx, back: Color) -> Color {
    c.d.style.text_color.as_deref().and_then(Color::hex).unwrap_or_else(|| contrast(back))
}

/// A plate of text; `ring` is its outline.
fn plate(c: &Ctx, o: &mut Out, at: Pt, pad: Pt, text: Words, ring: &[Pt]) {
    let back = c.filled().unwrap_or(BACK);
    o.plate(ring, back, Some(c.stroke()), true);
    for (i, line) in text.lines.into_iter().enumerate() {
        // A price sits in the middle of its plate, typed text at the top of its lines.
        let priced = matches!(c.d.tool.as_str(), "price-note" | "price-label");
        let (y, v) = if priced { (line_height(c.size()) * 0.5 + 0.5, Align::Center) } else { (i as f64 * line_height(c.size()), Align::Start) };
        o.write(at.add(pt(pad.x, pad.y + y)), line, ink(c, back), c.size(), Align::Start, v, c.face(), true);
    }
}

const PAD: Pt = Pt { x: 9.0, y: 6.0 };

/// Rounded box centred on the second point with a tail to the first.
fn bubble(c: &Ctx, o: &mut Out, text: &str, radius: f64) {
    let tip = c.p[0];
    // One saved with a single point floats above it.
    let centre = c.p.get(1).copied().unwrap_or(tip.add(pt(0.0, -40.0)));
    let words = words(c, text, PAD);
    let (hw, hh) = (words.w * 0.5, words.h * 0.5);
    let r = radius.min(hw).min(hh);
    let area = Rect { x: centre.x - hw, y: centre.y - hh, w: words.w, h: words.h };
    let d = tip.sub(centre);
    let half = (words.w.min(words.h) * 0.18).max(6.0);
    // The side the tail leaves from: 0 top, 1 right, 2 bottom, 3 left.
    let side = match () {
        _ if d.x.abs() <= hw && d.y.abs() <= hh => None,
        _ if d.x.abs() / hw >= d.y.abs() / hh => Some(if d.x > 0.0 { 1 } else { 3 }),
        _ => Some(if d.y > 0.0 { 2 } else { 0 }),
    };
    let held = |v: f64, lo: f64, hi: f64| v.min(hi - r - half).max(lo + r + half);
    let (ax, ay) = (
        held(centre.x + d.x * hh / d.y.abs().max(1e-9), area.x, area.right()),
        held(centre.y + d.y * hw / d.x.abs().max(1e-9), area.y, area.bottom()),
    );
    let ends = [
        (pt(ax - half, area.y), pt(ax + half, area.y), pt(area.right() - r, area.y + r)),
        (pt(area.right(), ay - half), pt(area.right(), ay + half), pt(area.right() - r, area.bottom() - r)),
        (pt(ax + half, area.bottom()), pt(ax - half, area.bottom()), pt(area.x + r, area.bottom() - r)),
        (pt(area.x, ay + half), pt(area.x, ay - half), pt(area.x + r, area.y + r)),
    ];
    let mut ring = Vec::new();
    for (i, (from, to, turn)) in ends.into_iter().enumerate() {
        if side == Some(i) {
            ring.extend([from, tip, to]);
        }
        ring.extend(corner(turn, r, FRAC_PI_2 * (i as f64 - 1.0)));
    }
    plate(c, o, pt(area.x, area.y), PAD, words, &ring);
}

pub fn callout(c: &Ctx, o: &mut Out) {
    bubble(c, o, typed(c, msg("drawing.text.callout", "Callout")), 5.0);
}
pub fn comment(c: &Ctx, o: &mut Out) {
    bubble(c, o, typed(c, msg("drawing.text.comment", "Comment")), 999.0);
}

pub fn note(c: &Ctx, o: &mut Out) {
    let pad = pt(8.0, 5.0);
    let words = words(c, typed(c, msg("drawing.text.note", "Note")), pad);
    let area = Rect { x: c.p[0].x, y: c.p[0].y, w: words.w, h: words.h };
    plate(c, o, c.p[0], pad, words, &rounded(area, 5.0));
}

/// A plate centred on the second point, a line and a dot of radius `dot` at the first.
fn pointed(c: &Ctx, o: &mut Out, text: &str, dot: f64) {
    let (from, at) = (c.p[0], c.p[1]);
    let words = words(c, text, PAD);
    let area = Rect { x: at.x - words.w * 0.5, y: at.y - words.h * 0.5, w: words.w, h: words.h };
    o.line(from, at, c.stroke());
    o.fill(&arc(from, dot, dot, 0.0, TAU), c.color(), true);
    plate(c, o, pt(area.x, area.y), PAD, words, &rounded(area, 5.0));
}

pub fn signpost(c: &Ctx, o: &mut Out) {
    pointed(c, o, typed(c, msg("drawing.text.signpost", "Signpost")), 3.5);
}

pub fn price_note(c: &Ctx, o: &mut Out) {
    pointed(c, o, &price_tag(c.a_price(0)), 3.0);
}

pub fn price_label(c: &Ctx, o: &mut Out) {
    let p = c.p[0];
    let pad = pt(8.0, 4.0);
    let words = words(c, &price_tag(c.a_price(0)), pad);
    let area = Rect { x: p.x + 7.0, y: p.y - 15.0 - words.h, w: words.w, h: words.h };
    o.fill(&[p, pt(area.x + 3.0, area.bottom()), pt(area.x + 11.0, area.bottom())], c.filled().unwrap_or(BACK), true);
    plate(c, o, pt(area.x, area.y), pad, words, &rounded(area, 4.0));
}
