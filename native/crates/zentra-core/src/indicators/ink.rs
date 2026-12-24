//! Colours of the built-in indicators: red, green, blue, alpha.

use crate::types::Rgba;

pub const BULLISH: Rgba = [8, 153, 129, 255];
pub const NEUTRAL: Rgba = [120, 123, 134, 255];

/// `#rrggbb` or `#rrggbbaa`.
pub fn parse(s: &str) -> Option<Rgba> {
    let hex = s.trim().strip_prefix('#')?;
    let n = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some([(n >> 16) as u8, (n >> 8) as u8, n as u8, 255]),
        8 => Some(n.to_be_bytes()),
        _ => None,
    }
}

pub fn hex(c: Rgba) -> String {
    let [r, g, b, a] = c;
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

/// `c` so many percent see-through. One that already has an alpha keeps it.
pub fn faded(c: Rgba, percent: f64) -> Rgba {
    if c[3] != 255 {
        return c;
    }
    [c[0], c[1], c[2], ((100.0 - percent) / 100.0 * 255.0).round() as u8]
}

/// From one colour to the other by where `value` lies between `low` and `high`.
pub fn blend(value: f64, low: f64, high: f64, from: Rgba, to: Rgba) -> Rgba {
    if !value.is_finite() {
        return from;
    }
    let t = if high == low { 0.0 } else { ((value - low) / (high - low)).clamp(0.0, 1.0) };
    // A window without a full range has no top or bottom: stay at the start.
    let t = if t.is_nan() { 0.0 } else { t };
    let mix = |i: usize| (f64::from(from[i]) + (f64::from(to[i]) - f64::from(from[i])) * t + 0.5).floor() as u8;
    [mix(0), mix(1), mix(2), 255]
}

/// Along low, middle and high, in 255 steps a side.
pub fn ramp(value: f64, levels: [f64; 3], inks: [Rgba; 3]) -> Rgba {
    let (at, side) = if value <= levels[1] { (0, value) } else { (1, value) };
    let span = levels[at + 1] - levels[at];
    let k = if span == 0.0 { 0.0 } else { (((side - levels[at]) / span).clamp(0.0, 1.0) * 255.0).round() };
    blend(k / 255.0, 0.0, 1.0, inks[at], inks[at + 1])
}
