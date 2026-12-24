//! What a tool returns: clipped paths and texts. Painting and hit testing read the same list.

use crate::geometry::{Pt, Rect, clip_line, clip_polygon, dist_to_segment, inside_polygon, pt};

/// Commands stay within the pane grown by this margin.
pub const CLIP_MARGIN: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color(pub u8, pub u8, pub u8, pub u8);

impl Color {
    /// `#rrggbb` or `#rrggbbaa`.
    pub fn hex(s: &str) -> Option<Color> {
        let s = s.trim().trim_start_matches('#');
        if !(s.len() == 6 || s.len() == 8) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Color(v(0)?, v(2)?, v(4)?, if s.len() == 8 { v(6)? } else { 255 }))
    }
    /// `by` times as opaque.
    pub fn fade(self, by: f64) -> Color {
        Color(self.0, self.1, self.2, (f64::from(self.3) * by).round() as u8)
    }
    pub fn opaque(self) -> Color {
        Color(self.0, self.1, self.2, 255)
    }
    pub fn alpha(self, a: f64) -> Color {
        Color(self.0, self.1, self.2, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
    }
}

pub const WHITE: Color = Color(255, 255, 255, 255);
pub const BLACK: Color = Color(0, 0, 0, 255);
/// Stand-ins the painter turns into colours of the theme; their alpha is kept.
/// The theme's text colour.
pub const INK: Color = Color(1, 254, 3, 255);
/// The chart's background.
pub const BACK: Color = Color(3, 254, 1, 255);
/// Black or white, whichever reads on the background.
pub const CONTRAST: Color = Color(2, 254, 2, 255);

/// The candle colours of the chart.
pub const UP: Color = Color(4, 254, 1, 255);
pub const DOWN: Color = Color(4, 254, 2, 255);

/// Colours the tools share.
pub const BULL: Color = Color(0x08, 0x99, 0x81, 255);
pub const BEAR: Color = Color(0xf2, 0x36, 0x45, 255);
pub const NEUTRAL: Color = Color(0x78, 0x7b, 0x86, 255);
pub const SLATE: Color = Color(0x1e, 0x29, 0x3b, 255);
pub const SLATE_EDGE: Color = Color(0x47, 0x55, 0x69, 255);

/// Black or white, whichever reads on `c`.
pub fn contrast(c: Color) -> Color {
    match c {
        _ if (c.0, c.1, c.2) == (BACK.0, BACK.1, BACK.2) => CONTRAST,
        _ if (0.299 * f64::from(c.0) + 0.587 * f64::from(c.1) + 0.114 * f64::from(c.2)) / 255.0 > 0.55 => BLACK,
        _ => WHITE,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Dash {
    #[default]
    Solid,
    Dashed,
    Dotted,
    /// Four on, four off, at any width.
    Even,
    /// Five on, four off, at any width.
    Wide,
}

impl Dash {
    pub fn named(name: Option<&str>) -> Dash {
        match name {
            Some("dashed") => Dash::Dashed,
            Some("dotted") => Dash::Dotted,
            _ => Dash::Solid,
        }
    }
    /// On and off lengths; a wider line has longer ones.
    pub fn pattern(self, width: f64) -> [f64; 2] {
        let w = width.max(1.0);
        match self {
            Dash::Solid => [0.0, 0.0],
            Dash::Dashed => [4.0 * w, 3.0 * w],
            Dash::Dotted => [w, 2.0 * w],
            Dash::Even => [4.0, 4.0],
            Dash::Wide => [5.0, 4.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f64,
    pub dash: Dash,
}

pub fn stroke(color: Color, width: f64) -> Stroke {
    Stroke { color, width, dash: Dash::Solid }
}

impl Stroke {
    pub fn dashed(self) -> Stroke {
        Stroke { dash: Dash::Dashed, ..self }
    }
}

/// Which part of the text sits on its point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Align {
    Start,
    Center,
    End,
    /// Vertical only: the baseline.
    Base,
}

/// How a text looks beside its size and colour.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Face {
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    /// Digits of equal width, as in every text over the candles.
    pub tabular: bool,
    /// Width of the line in the background's colour around the letters; 0 for none.
    pub halo: f64,
    /// Turned by this angle around the origin; `pos` is relative to it.
    pub turn: Option<(f64, Pt)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Path { points: Vec<Pt>, closed: bool, stroke: Option<Stroke>, fill: Option<Color> },
    /// `pos` is aligned by `h` / `v`.
    Text { pos: Pt, content: String, color: Color, size: f64, h: Align, v: Align, face: Face },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cmd {
    pub kind: Kind,
    pub hit: bool,
}

/// Width of a text as laid out: text, size, face.
pub type Measure = fn(&str, f64, Face) -> f64;

static MEASURE: std::sync::OnceLock<Measure> = std::sync::OnceLock::new();

/// The painter's font metrics; the first call wins. Without one, widths are estimates.
pub fn set_measure(measure: Measure) {
    let _ = MEASURE.set(measure);
}

pub fn text_width(text: &str, size: f64, face: Face) -> f64 {
    let longest = |f: &dyn Fn(&str) -> f64| text.lines().map(f).fold(0.0, f64::max);
    match MEASURE.get() {
        Some(m) => longest(&|l| m(l, size, face)),
        None => longest(&|l| l.chars().count() as f64 * size * 0.6),
    }
}

/// Box of a text's letters, before any turn.
pub fn text_box(pos: Pt, content: &str, size: f64, h: Align, v: Align, face: Face) -> Rect {
    let w = text_width(content, size, face);
    let height = size * content.lines().count().max(1) as f64;
    let shift = |a: Align, len: f64| match a {
        Align::Start => 0.0,
        Align::Center => len * 0.5,
        Align::End => len,
        Align::Base => size * 0.8,
    };
    Rect { x: pos.x - shift(h, w), y: pos.y - shift(v, height), w, h: height }
}

/// `p` in the plane of a turned text, and back.
pub(crate) fn unturn(p: Pt, face: Face) -> Pt {
    let Some((angle, origin)) = face.turn else { return p };
    let d = p.sub(origin);
    pt(d.x * angle.cos() + d.y * angle.sin(), d.y * angle.cos() - d.x * angle.sin())
}

pub fn turned(p: Pt, face: Face) -> Pt {
    let Some((angle, origin)) = face.turn else { return p };
    origin.add(pt(p.x * angle.cos() - p.y * angle.sin(), p.x * angle.sin() + p.y * angle.cos()))
}

fn text_corners(b: Rect, face: Face) -> [Pt; 4] {
    [pt(b.x, b.y), pt(b.right(), b.y), pt(b.right(), b.bottom()), pt(b.x, b.bottom())].map(|p| turned(p, face))
}

pub struct Out {
    pub clip: Rect,
    pub cmds: Vec<Cmd>,
}

impl Out {
    pub fn new(pane: Rect) -> Out {
        Out { clip: pane.grow(CLIP_MARGIN), cmds: Vec::new() }
    }

    fn push_path(&mut self, points: Vec<Pt>, closed: bool, stroke: Option<Stroke>, fill: Option<Color>, hit: bool) {
        self.cmds.push(Cmd { kind: Kind::Path { points, closed, stroke, fill }, hit });
    }

    /// Segment, ray (`forward` / `back`) or full line.
    pub fn line_ext(&mut self, a: Pt, b: Pt, back: bool, forward: bool, s: Stroke) {
        if let Some((a, b)) = clip_line(a, b, self.clip, back, forward) {
            self.push_path(vec![a, b], false, Some(s), None, true);
        }
    }

    pub fn line(&mut self, a: Pt, b: Pt, s: Stroke) {
        self.line_ext(a, b, false, false, s);
    }

    /// Open polyline, split where it leaves the pane.
    pub fn path(&mut self, pts: &[Pt], s: Stroke) {
        let c = self.clip;
        if pts.len() > 1 && pts.iter().all(|p| p.x >= c.x && p.x <= c.right() && p.y >= c.y && p.y <= c.bottom()) {
            self.push_path(pts.to_vec(), false, Some(s), None, true);
            return;
        }
        let mut run: Vec<Pt> = Vec::new();
        for w in pts.windows(2) {
            let Some((a, b)) = clip_line(w[0], w[1], self.clip, false, false) else {
                continue;
            };
            if run.last() != Some(&a) {
                if run.len() > 1 {
                    self.push_path(std::mem::take(&mut run), false, Some(s), None, true);
                }
                run = vec![a];
            }
            run.push(b);
        }
        if run.len() > 1 {
            self.push_path(run, false, Some(s), None, true);
        }
    }

    /// Area fill. `hit` false for faint backgrounds that must not catch the pointer.
    pub fn fill(&mut self, pts: &[Pt], color: Color, hit: bool) {
        let points = clip_polygon(pts, self.clip);
        if points.len() > 2 && color.3 > 0 {
            self.push_path(points, true, None, Some(color), hit);
        }
    }

    /// Paints nothing, and picks its drawing when the pointer is inside.
    pub fn area(&mut self, pts: &[Pt]) {
        let points = clip_polygon(pts, self.clip);
        if points.len() > 2 {
            self.push_path(points, true, None, Some(Color(0, 0, 0, 0)), true);
        }
    }

    /// Closed outline plus optional fill.
    pub fn polygon(&mut self, pts: &[Pt], s: Stroke, fill: Option<Color>) {
        if let Some(c) = fill {
            self.fill(pts, c, true);
        }
        let mut ring = pts.to_vec();
        ring.extend(pts.first());
        self.path(&ring, s);
    }

    /// Fill and outline without the edge being hittable.
    pub fn plate(&mut self, pts: &[Pt], fill: Color, edge: Option<Stroke>, hit: bool) {
        self.fill(pts, fill, hit);
        if let Some(s) = edge {
            let from = self.cmds.len();
            let mut ring = pts.to_vec();
            ring.extend(pts.first());
            self.path(&ring, s);
            self.cmds[from..].iter_mut().for_each(|c| c.hit = hit);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn write(&mut self, pos: Pt, content: impl Into<String>, color: Color, size: f64, h: Align, v: Align, face: Face, hit: bool) {
        let content = content.into();
        if !pos.finite() || content.is_empty() {
            return;
        }
        let corners = text_corners(text_box(pos, &content, size, h, v, face), face);
        let c = self.clip;
        let out = |f: &dyn Fn(Pt) -> bool| corners.iter().all(|p| f(*p));
        if out(&|p| p.x > c.right()) || out(&|p| p.x < c.x) || out(&|p| p.y > c.bottom()) || out(&|p| p.y < c.y) {
            return;
        }
        self.cmds.push(Cmd { kind: Kind::Text { pos, content, color, size, h, v, face }, hit });
    }

    /// Plain text that does not catch the pointer.
    pub fn text(&mut self, pos: Pt, content: impl Into<String>, color: Color, size: f64, h: Align, v: Align) {
        self.write(pos, content, color, size, h, v, Face::default(), false);
    }

    /// Multiplies the alpha of everything painted since `from`.
    pub fn fade(&mut self, from: usize, by: f64) {
        fade(&mut self.cmds[from..], by);
    }
}

pub fn fade(cmds: &mut [Cmd], by: f64) {
    let dim = |c: &mut Color| *c = c.fade(by);
    for cmd in cmds {
        match &mut cmd.kind {
            Kind::Path { stroke, fill, .. } => {
                if let Some(s) = stroke {
                    dim(&mut s.color);
                }
                if let Some(f) = fill {
                    dim(f);
                }
            }
            Kind::Text { color, .. } => dim(color),
        }
    }
}

/// Outline of a rectangle with corners of radius `radius`.
pub fn rounded(r: Rect, radius: f64) -> Vec<Pt> {
    use std::f64::consts::{FRAC_PI_2, PI};
    let q = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
    [
        (pt(r.right() - q, r.y + q), -FRAC_PI_2),
        (pt(r.right() - q, r.bottom() - q), 0.0),
        (pt(r.x + q, r.bottom() - q), FRAC_PI_2),
        (pt(r.x + q, r.y + q), PI),
    ]
    .iter()
    .flat_map(|&(centre, a)| corner(centre, q, a))
    .collect()
}

/// A quarter turn from angle `from`.
pub fn corner(centre: Pt, radius: f64, from: f64) -> impl Iterator<Item = Pt> {
    let steps = (radius.ceil() as i32).clamp(4, 12);
    (0..=steps).map(move |i| from + std::f64::consts::FRAC_PI_2 * f64::from(i) / f64::from(steps)).map(move |a| centre.add(pt(a.cos(), a.sin()).scale(radius)))
}

/// Distance from `p` to the hittable commands, if within reach.
pub fn hit_test(cmds: &[Cmd], p: Pt, tolerance: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    let mut take = |d: f64| best = Some(best.map_or(d, |b: f64| b.min(d)));
    for c in cmds.iter().filter(|c| c.hit) {
        match &c.kind {
            Kind::Path { points, stroke, fill, .. } => {
                if let Some(s) = stroke {
                    let d = points.windows(2).map(|w| dist_to_segment(p, w[0], w[1])).fold(f64::INFINITY, f64::min);
                    if s.width > 0.0 && d <= tolerance {
                        take(d);
                    }
                }
                if fill.is_some() && inside_polygon(p, points) {
                    take(tolerance);
                }
            }
            Kind::Text { pos, content, size, h, v, face, .. } => {
                if text_box(*pos, content, *size, *h, *v, *face).grow(tolerance).contains(unturn(p, *face)) {
                    take(0.0);
                }
            }
        }
    }
    best
}

/// Points of an elliptic arc from angle `a0` to `a1`.
pub fn arc(center: Pt, rx: f64, ry: f64, a0: f64, a1: f64) -> Vec<Pt> {
    let span = a1 - a0;
    let n = ((span.abs() * rx.abs().max(ry.abs()) / 6.0).ceil() as usize).clamp(24, 360);
    (0..=n)
        .map(|i| {
            let a = a0 + span * i as f64 / n as f64;
            pt(center.x + rx * a.cos(), center.y + ry * a.sin())
        })
        .collect()
}
