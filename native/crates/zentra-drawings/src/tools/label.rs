//! The text typed on a drawing: where it sits, how it wraps and the gap it leaves in a line.

use super::Ctx;
use crate::geometry::{Pt, clip_line, pt};
use crate::shape::{Align, Face, INK, Out, Stroke, rounded, stroke, text_box, text_width, turned};

const BOX_PAD: f64 = 5.0;
const GAP_PAD: f64 = 6.0;

pub(super) fn line_height(size: f64) -> f64 {
    (size * 1.4).round()
}

struct Place {
    x: f64,
    top: f64,
    h: Align,
    turn: Option<(f64, Pt)>,
    /// On the line itself, which breaks around it.
    on_line: bool,
    /// Room inside a box: width, height and middle.
    fit: Option<(f64, f64, f64)>,
}

impl Ctx<'_, '_> {
    pub fn size(&self) -> f64 {
        self.d.style.font_size.filter(|v| v.is_finite()).unwrap_or(14.0).clamp(6.0, 60.0)
    }
    pub fn face(&self) -> Face {
        Face { bold: self.d.style.bold == Some(true), italic: self.d.style.italic == Some(true), ..Face::default() }
    }
    fn typed(&self) -> Option<&str> {
        self.d.style.text.as_deref().filter(|t| !t.is_empty())
    }
}

/// Where the text is asked to go across and along: `-1`, `0` or `1` each.
fn wanted(c: &Ctx) -> (i8, i8) {
    let h = match (c.word("hAlign", ""), c.word("place", "")) {
        ("left", _) | ("", "start") => -1,
        ("right", _) | ("", "end") => 1,
        _ => 0,
    };
    let v = match (c.word("vAlign", ""), c.word("side", "")) {
        ("top", _) | ("", "above") => -1,
        ("bottom", _) | ("", "below") => 1,
        ("center", _) => 0,
        _ if c.d.tool == "rect" => 0,
        _ => -1,
    };
    (h, v)
}

fn along(h: i8) -> Align {
    match h {
        -1 => Align::Start,
        1 => Align::End,
        _ => Align::Center,
    }
}

fn place(c: &Ctx, first: Option<Pt>) -> Option<Place> {
    let block = line_height(c.size()) * c.typed()?.split('\n').count() as f64;
    let plain = |x: f64, top: f64, h: Align| Place { x, top, h, turn: None, on_line: false, fit: None };
    let p = first?;
    Some(match c.d.tool.as_str() {
        "text" => plain(p.x + 2.0, p.y + 2.0, Align::Start),
        "hline" => plain(p.x + 8.0, p.y - 4.0 - block, Align::Start),
        "arrow-up" => plain(p.x, p.y + 26.0, Align::Center),
        "arrow-down" => plain(p.x, p.y - 26.0 - block, Align::Center),
        "trendline" | "ray" | "extended-line" | "info-line" | "trend-angle" if c.p.len() > 1 => {
            let (a, b) = (c.p[0], c.p[1]);
            let (h, v) = wanted(c);
            let mut angle = (b.y - a.y).atan2(b.x - a.x);
            if angle > std::f64::consts::FRAC_PI_2 {
                angle -= std::f64::consts::PI;
            }
            if angle < -std::f64::consts::FRAC_PI_2 {
                angle += std::f64::consts::PI;
            }
            let x = f64::from(h) * (a.dist(b) * 0.5 - BOX_PAD);
            let top = match v {
                1 => 6.0,
                0 => -block * 0.5,
                _ => -6.0 - block,
            };
            Place { turn: Some((angle, a.mid(b))), on_line: v == 0, ..plain(if h == 0 { 0.0 } else { x }, top, along(h)) }
        }
        "rect" if c.p.len() > 1 => {
            let (a, b) = (c.p[0], c.p[1]);
            let (l, r, t, bottom) = (a.x.min(b.x), a.x.max(b.x), a.y.min(b.y), a.y.max(b.y));
            let (h, v) = wanted(c);
            let pad = if v == 0 { BOX_PAD } else { 0.0 };
            let x = match h {
                -1 => l + pad,
                1 => r - pad,
                _ => (l + r) * 0.5,
            };
            let mid = (t + bottom) * 0.5;
            let top = match v {
                -1 => t - 4.0 - block,
                1 => bottom + 4.0,
                _ => mid - block * 0.5,
            };
            let inside = v == 0;
            Place {
                on_line: inside && c.d.style.show_midline == Some(true),
                fit: inside.then_some((r - l - BOX_PAD * 2.0, bottom - t, mid)),
                ..plain(x, top, along(h))
            }
        }
        _ => plain(p.x, p.y, Align::Start),
    })
}

/// The lines as shown: wrapped to the room of a box and cut where it ends.
fn lines(c: &Ctx, at: &Place) -> Vec<String> {
    let text = c.typed().unwrap_or("");
    let Some((w, h, _)) = at.fit else { return text.split('\n').map(str::to_string).collect() };
    let (size, face) = (c.size(), c.face());
    let wide = |s: &str| text_width(s, size, face) > w;
    let mut out = Vec::new();
    if text.chars().filter(|ch| !ch.is_whitespace()).any(|ch| wide(&ch.to_string())) {
        out.extend(text.split('\n').map(str::to_string));
    } else {
        for line in text.split('\n') {
            let mut now = String::new();
            for word in line.split(' ') {
                let joined = if now.is_empty() { word.to_string() } else { format!("{now} {word}") };
                if !wide(&joined) {
                    now = joined;
                    continue;
                }
                if !now.is_empty() {
                    out.push(std::mem::take(&mut now));
                }
                for ch in word.chars() {
                    if !now.is_empty() && wide(&format!("{now}{ch}")) {
                        out.push(std::mem::take(&mut now));
                    }
                    now.push(ch);
                }
            }
            out.push(now);
        }
    }
    out.truncate((h / size).max(0.0) as usize);
    out
}

/// A line with a gap where the drawing's text sits on it.
pub(super) fn line_around(c: &Ctx, o: &mut Out, (a, b): (Pt, Pt), (back, forward): (bool, bool), s: Stroke) {
    let at = place(c, c.p.first().copied()).filter(|p| p.on_line);
    let shown = at.as_ref().map(|p| lines(c, p)).filter(|l| !l.is_empty());
    let (Some(at), Some(shown)) = (at, shown) else { return o.line_ext(a, b, back, forward, s) };
    let Some((from, to)) = clip_line(a, b, o.clip, back, forward) else { return };
    let w = shown.iter().map(|l| text_width(l, c.size(), c.face())).fold(0.0, f64::max);
    let x0 = GAP_PAD.mul_add(-1.0, at.x - match at.h { Align::End => w, Align::Center => w * 0.5, _ => 0.0 });
    let len = from.dist(to).max(1e-9);
    let dir = to.sub(from).scale(1.0 / len);
    let spot = |x: f64| {
        let p = match at.turn {
            Some((angle, origin)) => origin.add(pt(angle.cos(), angle.sin()).scale(x)),
            None => pt(x, from.y),
        };
        let d = p.sub(from);
        d.x * dir.x + d.y * dir.y
    };
    let (g0, g1) = (spot(x0), spot(x0 + w + GAP_PAD * 2.0));
    let (g0, g1) = (g0.min(g1), g0.max(g1));
    if g0 > 0.0 {
        o.line(from, from.add(dir.scale(g0.min(len))), s);
    }
    if g1 < len {
        let at = |d: f64| from.add(dir.scale(d.min(len)));
        let mut d = g1.max(0.0);
        // The dashes go on as if the line had no gap: what is left of the one at the cut, then the next.
        let [on, off] = s.dash.pattern(s.width);
        if on > 0.0 {
            let into = d % (on + off);
            if into < on {
                o.line(at(d), at(d + on - into), Stroke { dash: crate::Dash::Solid, ..s });
            }
            d += on + off - into;
        }
        if d < len {
            o.line(at(d), to, s);
        }
    }
}

/// Whether candles stand behind any of the letters.
fn over_candles(c: &Ctx, at: &Place, shown: &[String]) -> bool {
    let (size, face) = (c.size(), Face { turn: at.turn, ..c.face() });
    let tall = line_height(size) * shown.len() as f64;
    let rows = shown.iter().map(|l| text_box(pt(at.x, at.top), l, size, at.h, Align::Start, face));
    let Some(wide) = rows.max_by(|a, b| a.w.total_cmp(&b.w)).filter(|_| c.v.main) else { return false };
    // Up to 12 px a step, so that the box of a steep text stays close to its letters.
    let steps = (wide.w / 12.0).ceil().max(1.0);
    let half = c.v.time_scale.bar_spacing * 0.5;
    (0..steps as usize).any(|i| {
        let (x0, x1) = (wide.x + wide.w * i as f64 / steps, wide.x + wide.w * (i + 1) as f64 / steps);
        let corners = [pt(x0, at.top), pt(x1, at.top), pt(x0, at.top + tall), pt(x1, at.top + tall)].map(|p| turned(p, face));
        let span = |f: fn(&Pt) -> f64| corners.iter().map(f).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let ((left, right), (top, bottom)) = (span(|p| p.x), span(|p| p.y));
        let index = |x: f64| c.v.index_at_x(x).clamp(0.0, c.v.bars.len() as f64);
        let (from, to) = (index(left - half).ceil() as usize, index(right + half).floor() as usize + 1);
        c.v.bars[from.min(c.v.bars.len())..to.min(c.v.bars.len())].iter().any(|b| c.v.y(b.high) <= bottom && c.v.y(b.low) >= top)
    })
}

pub(super) fn paint(c: &Ctx, o: &mut Out, first: Option<Pt>) {
    let Some(at) = place(c, first) else { return };
    let size = c.size();
    let bare = matches!(c.d.tool.as_str(), "text" | "rect");
    let ink = c.d.style.text_color.as_deref().and_then(crate::Color::hex).unwrap_or(INK);
    let shown = lines(c, &at);
    let halo = if over_candles(c, &at, &shown) { 5.0 } else if bare { 0.0 } else { 3.0 };
    let face = Face { turn: at.turn, halo, ..c.face() };
    let count = shown.len() as f64;
    for (i, line) in shown.into_iter().enumerate() {
        let i = i as f64;
        match at.fit {
            // Centred by the height of its capitals.
            Some((_, _, mid)) => o.write(pt(at.x, mid + size * 0.3635 - (count - 1.0) * size * 0.5 + i * size), line, ink, size, at.h, Align::Base, face, false),
            None => o.write(pt(at.x, at.top + i * line_height(size)), line, ink, size, at.h, Align::Start, face, false),
        }
    }
}

/// The frame around a picked or hovered text.
pub(super) fn frame(c: &Ctx, o: &mut Out, alpha: f64) {
    let Some(at) = place(c, c.p.first().copied()) else { return };
    let (size, shown) = (c.size(), lines(c, &at));
    let lh = line_height(size);
    let w = shown.iter().map(|l| text_width(l, size, c.face())).fold(8.0, f64::max);
    let area = crate::Rect { x: at.x - 5.0, y: at.top - (lh - size) * 0.5 - 3.0, w: w + 10.0, h: shown.len() as f64 * lh + 6.0 };
    let mut ring = rounded(area, 4.0);
    ring.push(ring[0]);
    o.path(&ring, stroke(INK.alpha(alpha), 1.0));
}
