//! ABCD and the named harmonic patterns: legs, ratio labels and the verdict.

use super::Ctx;
use crate::geometry::{Pt, pt};
use crate::shape::{Align, Color, Face, INK, Out};

const PASS: Color = Color(0x0e, 0xcb, 0x81, 255);
const FAIL: Color = Color(0xf6, 0x46, 0x5d, 255);

/// `|num / den|`, or `None` for a flat leg.
pub(crate) fn ratio(num: f64, den: f64) -> Option<f64> {
    (den.abs() > 1e-12).then(|| (num / den).abs())
}

/// Allowed ratios, both ends included.
type Range = Option<(f64, f64)>;

/// Points `(a, b, c, d, range)`: `|p[b]-p[a]| / |p[d]-p[c]|` must lie in the range.
type Whole = (usize, usize, usize, usize, (f64, f64));

pub(crate) struct Harmonic {
    /// AB/XA, BC/AB, CD/BC: the ranges of the leg labels.
    legs: [Range; 3],
    /// Checks of the whole figure: `(a, b, c, d, range)` is `|ab| / |cd|` over the prices of
    /// the points X=0, A=1, B=2, C=3, D=4.
    whole: &'static [Whole],
}

pub(crate) const GARTLEY: Harmonic = Harmonic {
    legs: [Some((0.55, 0.68)), Some((0.382, 0.886)), Some((1.13, 1.618))],
    whole: &[(1, 4, 0, 1, (0.74, 0.83))],
};
pub(crate) const BAT: Harmonic = Harmonic {
    legs: [Some((0.382, 0.5)), Some((0.382, 0.886)), Some((1.618, 2.618))],
    whole: &[(1, 4, 0, 1, (0.84, 0.92))],
};
pub(crate) const BUTTERFLY: Harmonic = Harmonic {
    legs: [Some((0.74, 0.83)), Some((0.382, 0.886)), Some((1.618, 2.618))],
    whole: &[(1, 4, 0, 1, (1.272, 1.618))],
};
pub(crate) const CRAB: Harmonic = Harmonic {
    legs: [Some((0.382, 0.618)), Some((0.382, 0.886)), Some((2.618, 3.618))],
    whole: &[(1, 4, 0, 1, (1.55, 1.69))],
};
pub(crate) const SHARK: Harmonic = Harmonic {
    legs: [Some((0.382, 0.618)), Some((1.13, 1.618)), Some((1.618, 2.24))],
    whole: &[(1, 4, 0, 1, (0.886, 1.13))],
};
/// Cypher measures C and D against X, so only its first leg is judged on its own.
pub(crate) const CYPHER: Harmonic = Harmonic {
    legs: [Some((0.382, 0.618)), None, None],
    whole: &[(0, 3, 0, 1, (1.272, 1.414)), (3, 4, 0, 3, (0.74, 0.83))],
};

fn fits(r: Option<f64>, range: (f64, f64)) -> bool {
    r.is_some_and(|r| r >= range.0 - 1e-9 && r <= range.1 + 1e-9)
}

/// The three leg ratios and whether every check of `h` holds, from the prices X A B C D.
pub(crate) fn judge(h: &Harmonic, price: &[f64]) -> ([Option<f64>; 3], bool) {
    let leg = |i: usize| price[i + 1] - price[i];
    let ratios = [0, 1, 2].map(|i| ratio(leg(i + 1), leg(i)));
    let legs = ratios.iter().zip(h.legs).all(|(r, range)| range.is_none_or(|range| fits(*r, range)));
    let whole = h.whole.iter().all(|&(a, b, c, d, range)| fits(ratio(price[b] - price[a], price[d] - price[c]), range));
    (ratios, legs && whole)
}

/// Point letters, above a high and below a low.
pub(super) fn letters(c: &Ctx, o: &mut Out, names: &[&str]) {
    let y = |i: usize| c.p.get(i).map(|p| p.y);
    for (i, name) in names.iter().enumerate().filter(|(i, n)| *i < c.p.len() && !n.is_empty()) {
        let p = c.p[i];
        let around = (i.checked_sub(1).and_then(y).unwrap_or(p.y) + y(i + 1).unwrap_or(p.y)) * 0.5;
        above_or_below(o, p, p.y <= around, 7.0, name, INK);
    }
}

fn above_or_below(o: &mut Out, p: Pt, above: bool, gap: f64, text: &str, color: Color) {
    let (by, v) = if above { (-gap, Align::End) } else { (gap, Align::Start) };
    o.write(p.add(pt(0.0, by)), text, color, 12.0, Align::Center, v, Face { bold: true, ..Face::default() }, false);
}

/// A ratio beside the middle of the leg from point `i`.
fn leg_label(c: &Ctx, o: &mut Out, i: usize, r: Option<f64>, color: Color) {
    if let Some(r) = r {
        o.text(c.p[i].mid(c.p[i + 1]).add(pt(6.0, 0.0)), format!("{r:.3}"), color, 11.0, Align::Start, Align::Center);
    }
}

/// Every leg against the one before it.
fn legs(c: &Ctx, o: &mut Out) {
    for i in 1..c.p.len() - 1 {
        leg_label(c, o, i, ratio(c.a_price(i + 1) - c.a_price(i), c.a_price(i) - c.a_price(i - 1)), INK);
    }
}

pub fn abcd(c: &Ctx, o: &mut Out) {
    o.path(&c.p, c.stroke());
    letters(c, o, &["A", "B", "C", "D"]);
    legs(c, o);
}

fn wings(c: &Ctx, o: &mut Out, tint: Color) {
    let fill = c.filled().unwrap_or(tint.fade(0.1));
    // While it is placed the points come one by one.
    for wing in [0..3, 2..5] {
        if let Some(points) = c.p.get(wing) {
            o.fill(points, fill, true);
        }
    }
    o.path(&c.p, c.stroke());
    letters(c, o, &["X", "A", "B", "C", "D"]);
}

pub fn xabcd(c: &Ctx, o: &mut Out) {
    wings(c, o, c.color());
    legs(c, o);
}

fn harmonic(c: &Ctx, o: &mut Out, h: &Harmonic) {
    let name = crate::tools::tool(&c.d.tool).map_or("", |t| t.label());
    let name = name.strip_suffix(" Pattern").unwrap_or(name);
    let named = |o: &mut Out, pass: bool, ink: Color| {
        if let [.., before, last] = c.p[..] {
            above_or_below(o, last, last.y <= before.y, 22.0, &format!("{name} {}", if pass { "✓" } else { "✗" }), ink);
        }
    };
    if c.p.len() < 5 {
        // Nothing is judged before its last point.
        wings(c, o, c.color());
        for i in 1..c.p.len() - 1 {
            let ink = if h.legs[i - 1].is_some() { FAIL } else { INK };
            leg_label(c, o, i, ratio(c.a_price(i + 1) - c.a_price(i), c.a_price(i) - c.a_price(i - 1)), ink);
        }
        return named(o, false, PASS);
    }
    let price: Vec<f64> = (0..5).map(|i| c.a_price(i)).collect();
    let (ratios, pass) = judge(h, &price);
    let verdict = if pass { PASS } else { FAIL };
    wings(c, o, verdict);
    for (i, r) in ratios.into_iter().enumerate() {
        let color = match h.legs[i] {
            Some(range) if fits(r, range) => PASS,
            Some(_) => FAIL,
            None => INK,
        };
        leg_label(c, o, i + 1, r, color);
    }
    named(o, pass, verdict);
}

pub fn head_shoulders(c: &Ctx, o: &mut Out) {
    let p = &c.p;
    o.path(p, c.stroke());
    if let (Some(&a), Some(&b), n) = (p.get(2), p.get(4), p.len()) {
        let left = crossing(a, b, p[0], p[1]).unwrap_or(a);
        let right = crossing(a, b, p[n - 2], p[n - 1]).unwrap_or(b);
        o.line(left, right, c.stroke().dashed());
    }
    letters(c, o, &["", "LS", "", "H", "", "RS", ""]);
}

/// Where the line through `a` and `b` meets the segment `p`-`q`.
fn crossing(a: Pt, b: Pt, p: Pt, q: Pt) -> Option<Pt> {
    let (d, e) = (b.sub(a), q.sub(p));
    let cross = d.x * e.y - d.y * e.x;
    let from = p.sub(a);
    let t = (from.x * d.y - from.y * d.x) / cross;
    (cross.abs() > 1e-9 && (0.0..=1.0).contains(&t)).then(|| p.add(e.scale(t)))
}

fn waves(c: &Ctx, o: &mut Out, names: &[&str]) {
    o.path(&c.p, c.stroke());
    // One saved with its start point too leaves that one unnamed.
    let blank = c.p.len().saturating_sub(names.len());
    let all: Vec<&str> = std::iter::repeat_n("", blank).chain(names.iter().copied()).collect();
    letters(c, o, &all);
}

pub fn impulse(c: &Ctx, o: &mut Out) {
    waves(c, o, &["1", "2", "3", "4", "5"]);
}
pub fn correction(c: &Ctx, o: &mut Out) {
    waves(c, o, &["A", "B", "C"]);
}

pub fn gartley(c: &Ctx, o: &mut Out) {
    harmonic(c, o, &GARTLEY);
}
pub fn bat(c: &Ctx, o: &mut Out) {
    harmonic(c, o, &BAT);
}
pub fn butterfly(c: &Ctx, o: &mut Out) {
    harmonic(c, o, &BUTTERFLY);
}
pub fn crab(c: &Ctx, o: &mut Out) {
    harmonic(c, o, &CRAB);
}
pub fn shark(c: &Ctx, o: &mut Out) {
    harmonic(c, o, &SHARK);
}
pub fn cypher(c: &Ctx, o: &mut Out) {
    harmonic(c, o, &CYPHER);
}
