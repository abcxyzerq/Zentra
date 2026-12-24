//! A box that shows its bars in a finer timeframe.

use super::Ctx;
use super::lines::bars_in;
use super::shapes::{corners, span};
use crate::geometry::{Rect, pt};
use crate::msg;
use crate::shape::{Align, BACK, CONTRAST, Color, DOWN, Face, INK, Out, UP, rounded, stroke, text_width};

/// Timeframes the magnifier knows, with their length in minutes.
const TIMEFRAMES: [(&str, i64, &str); 8] = [
    ("1", 1, "1m"), ("3", 3, "3m"), ("5", 5, "5m"), ("15", 15, "15m"),
    ("30", 30, "30m"), ("60", 60, "1h"), ("240", 240, "4h"), ("D", 1440, "1D"),
];

/// `(id, label)` of the timeframes finer than a bar of `interval_ms`.
pub fn finer_timeframes(interval_ms: f64) -> impl Iterator<Item = (&'static str, &'static str)> {
    TIMEFRAMES.iter().filter(move |t| ((t.1 * 60_000) as f64) < interval_ms).map(|t| (t.0, t.2))
}

/// The timeframe a magnifier shows: the chosen one, else the coarsest with at least 4 bars
/// inside one chart bar.
pub fn magnifier_timeframe(choice: Option<&str>, interval_ms: f64) -> Option<(&'static str, &'static str)> {
    finer_timeframes(interval_ms).find(|t| Some(t.0) == choice).or_else(|| {
        let auto = TIMEFRAMES.iter().rev().find(|t| ((t.1 * 240_000) as f64) <= interval_ms).map(|t| (t.0, t.2));
        auto.or_else(|| finer_timeframes(interval_ms).next())
    })
}

/// Most finer bars one magnifier paints.
const MAGNIFIED: usize = 3000;

pub fn magnifier(c: &Ctx, o: &mut Out) {
    let r = span(c.p[0], c.p[1]);
    o.fill(&corners(r), BACK, true);
    let timeframe = magnifier_timeframe(c.d.style.choice.as_deref(), c.v.interval);
    let bars = timeframe.and_then(|tf| c.cache.finer(tf.0));
    let (t0, t1) = (c.d.anchors[0].time_ms, c.d.anchors[1].time_ms);
    let (t0, t1) = (t0.min(t1), t0.max(t1) + c.v.interval as i64);
    let inside = bars.as_ref().map_or(&[][..], |s| {
        let range = bars_in(s, t0, t1);
        &s[range.start.max(range.end.saturating_sub(MAGNIFIED))..range.end]
    });
    let picked = |v: &Option<String>, own: Color| v.as_deref().and_then(Color::hex).unwrap_or(own);
    let (up, down) = (picked(&c.d.style.profit_color, UP), picked(&c.d.style.stop_color, DOWN));
    if let (Some(first), Some(tf)) = (inside.first(), timeframe) {
        let minutes = TIMEFRAMES.iter().find(|x| x.0 == tf.0).map_or(1, |x| x.1);
        let cell = c.v.time_scale.bar_spacing * (minutes * 60_000) as f64 / c.v.interval;
        // A bar's time is where it starts; the chart draws a bar around its time.
        let shift = (cell - c.v.time_scale.bar_spacing) * 0.5;
        let pane = o.clip;
        let (x, y) = (pane.x.max(r.x), pane.y.max(r.y));
        o.clip = Rect { x, y, w: (pane.right().min(r.right()) - x).max(0.0), h: (pane.bottom().min(r.bottom()) - y).max(0.0) };
        // One pixel column per step when bars are narrower than that.
        let pixels = (c.v.x(inside[inside.len() - 1].time_ms) - c.v.x(first.time_ms)).abs().max(1.0);
        let stride = ((inside.len() as f64 / pixels) as usize).max(1);
        for b in inside.iter().step_by(stride) {
            let x = c.v.x(b.time_ms) + shift;
            let color = if b.close >= b.open { up } else { down };
            o.line(pt(x, c.v.y(b.high)), pt(x, c.v.y(b.low)), stroke(color, 1.0));
            if cell >= 3.0 {
                let (h, y0, y1) = (cell * 0.35, c.v.y(b.open.max(b.close)), c.v.y(b.open.min(b.close)));
                super::opt::quad(o, x - h, y0, x + h, y1.max(y0 + 1.0), color, false);
            }
        }
        o.clip = pane;
    } else if r.w >= 60.0 && r.h >= 20.0 {
        let none = msg("drawing.magnifier.none", "No finer bars");
        o.text(pt(r.x + r.w * 0.5, r.y + r.h * 0.5), none, INK.alpha(0.55), 11.0, Align::Center, Align::Center);
    }
    let edge = c.d.style.color.as_deref().and_then(Color::hex).unwrap_or(CONTRAST);
    o.polygon(&corners(r), crate::shape::Stroke { color: edge, ..c.stroke() }, None);
    if r.w <= 44.0 {
        return;
    }
    // The timeframe's name in a chip under the box, above it where there is no room.
    let label = timeframe.map_or("-", |t| t.1);
    let w = text_width(label, 10.0, Face::default());
    let below = r.bottom() + 21.0 <= c.rect().bottom();
    let chip = Rect { x: r.x, y: if below { r.bottom() + 4.0 } else { r.y - 21.0 }, w: w + 23.0, h: 17.0 };
    o.plate(&rounded(chip, 3.0), BACK, Some(stroke(INK.alpha(0.28), 1.0)), false);
    o.text(pt(chip.x + 6.0, chip.y + 9.0), label, INK, 10.0, Align::Start, Align::Center);
    let at = pt(chip.x + 11.0 + w, chip.y + 8.5);
    o.path(&[at.add(pt(0.0, -1.5)), at.add(pt(2.5, 1.5)), at.add(pt(5.0, -1.5))], stroke(INK.alpha(0.7), 1.2));
}
