//! Pane-pixel geometry: distances, clipping, angle snap and the OHLC magnet.

use crate::project::View;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

pub fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

impl Pt {
    pub fn dist(self, o: Pt) -> f64 {
        (self.x - o.x).hypot(self.y - o.y)
    }
    pub fn mid(self, o: Pt) -> Pt {
        pt((self.x + o.x) * 0.5, (self.y + o.y) * 0.5)
    }
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, o: Pt) -> Pt {
        pt(self.x + o.x, self.y + o.y)
    }
    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, o: Pt) -> Pt {
        pt(self.x - o.x, self.y - o.y)
    }
    pub fn scale(self, k: f64) -> Pt {
        pt(self.x * k, self.y * k)
    }
    pub fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn grow(&self, m: f64) -> Rect {
        Rect { x: self.x - m, y: self.y - m, w: self.w + 2.0 * m, h: self.h + 2.0 * m }
    }
    pub fn contains(&self, p: Pt) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }
}

pub fn dist_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let d = b.sub(a);
    let len = d.x * d.x + d.y * d.y;
    if len <= 1e-12 {
        return p.dist(a);
    }
    let t = (((p.x - a.x) * d.x + (p.y - a.y) * d.y) / len).clamp(0.0, 1.0);
    p.dist(a.add(d.scale(t)))
}

/// Even-odd point in polygon.
pub fn inside_polygon(p: Pt, pts: &[Pt]) -> bool {
    if pts.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Liang-Barsky clip of a segment (or ray / line when extended) to `r`.
/// `back` extends beyond `a`, `forward` beyond `b`.
pub fn clip_line(a: Pt, b: Pt, r: Rect, back: bool, forward: bool) -> Option<(Pt, Pt)> {
    if !a.finite() || !b.finite() {
        return None;
    }
    let d = b.sub(a);
    let degenerate = d.x.abs() < 1e-9 && d.y.abs() < 1e-9;
    let mut t0 = if back && !degenerate { f64::NEG_INFINITY } else { 0.0 };
    let mut t1 = if forward && !degenerate { f64::INFINITY } else { 1.0 };
    for (p, q) in [(-d.x, a.x - r.x), (d.x, r.right() - a.x), (-d.y, a.y - r.y), (d.y, r.bottom() - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
    }
    if t0 > t1 {
        return None;
    }
    // Clamp so rounding on huge inputs cannot leave the rectangle.
    let at = |t: f64| {
        let p = a.add(d.scale(t));
        pt(p.x.clamp(r.x, r.right()), p.y.clamp(r.y, r.bottom()))
    };
    Some((at(t0), at(t1)))
}

/// Sutherland-Hodgman clip of a filled polygon.
pub fn clip_polygon(pts: &[Pt], r: Rect) -> Vec<Pt> {
    let mut out = pts.to_vec();
    out.retain(|p| p.finite());
    if out.iter().all(|p| p.x >= r.x && p.x <= r.right() && p.y >= r.y && p.y <= r.bottom()) {
        return out;
    }
    // (is x, limit, keep greater)
    for (is_x, limit, greater) in [(true, r.x, true), (true, r.right(), false), (false, r.y, true), (false, r.bottom(), false)] {
        let input = std::mem::take(&mut out);
        let v = |p: Pt| if is_x { p.x } else { p.y };
        let inside = |p: Pt| if greater { v(p) >= limit } else { v(p) <= limit };
        for (i, &cur) in input.iter().enumerate() {
            let prev = input[(i + input.len() - 1) % input.len()];
            if inside(cur) != inside(prev) {
                let t = (limit - v(prev)) / (v(cur) - v(prev));
                let mut p = prev.add(cur.sub(prev).scale(t));
                if is_x {
                    p.x = limit;
                } else {
                    p.y = limit;
                }
                out.push(p);
            }
            if inside(cur) {
                out.push(cur);
            }
        }
    }
    out
}

/// Snaps `p` to the nearest 45 degree direction from `origin`.
pub fn snap_angle(origin: Pt, p: Pt) -> Pt {
    let d = p.sub(origin);
    let step = std::f64::consts::FRAC_PI_4;
    let a = (d.y.atan2(d.x) / step).round() * step;
    let len = d.x * a.cos() + d.y * a.sin();
    origin.add(pt(a.cos(), a.sin()).scale(len))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Magnet {
    #[default]
    Off,
    Weak,
    Strong,
}

pub const WEAK_MAGNET_PX: f64 = 20.0;

/// Nearest OHLC point of the nearest bar on screen, if the magnet takes hold.
pub fn magnet_snap(view: &View, p: Pt, mode: Magnet) -> Option<(i64, f64)> {
    if mode == Magnet::Off || view.bars.is_empty() {
        return None;
    }
    let i = view.index_at_x(p.x).round().clamp(0.0, (view.bars.len() - 1) as f64) as usize;
    let b = view.bars[i];
    let x = view.x_of_index(i as f64);
    let (price, y) = [b.open, b.high, b.low, b.close]
        .into_iter()
        .map(|v| (v, view.y(v)))
        .min_by(|a, b| (a.1 - p.y).abs().total_cmp(&(b.1 - p.y).abs()))?;
    if mode == Magnet::Weak && p.dist(pt(x, y)) > WEAK_MAGNET_PX {
        return None;
    }
    Some((view.time_of_index(i as f64), price))
}
