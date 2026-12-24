// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from "indexlibraryy" (© tradeforopp).

use crate::{InputValue, Inputs, LineStyle, Ohlcv, TextSize, Input};
use zentra_core::timeframe_to_ms;

/// The script's named colors.
pub mod color {
    pub const BLACK: &str = "#363A45";
    pub const BLUE: &str = "#2962FF";
    pub const GRAY: &str = "#787B86";
    pub const GREEN: &str = "#4CAF50";
    pub const ORANGE: &str = "#FF9800";
    pub const PURPLE: &str = "#9C27B0";
    pub const RED: &str = "#F23645";
    pub const TEAL: &str = "#089981";
    pub const YELLOW: &str = "#FDD835";
}

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 3_600_000;
pub const DAY: i64 = 86_400_000;

fn rgb(color: &str) -> Option<[u8; 3]> {
    let c = color.trim();
    if let Some(hex) = c.strip_prefix('#') {
        if !hex.is_ascii() {
            return None;
        }
        let full: String = if hex.len() == 3 || hex.len() == 4 { hex.chars().flat_map(|x| [x, x]).collect() } else { hex.into() };
        if full.len() != 6 && full.len() != 8 {
            return None;
        }
        let at = |i: usize| u8::from_str_radix(&full[i..i + 2], 16).ok();
        return Some([at(0)?, at(2)?, at(4)?]);
    }
    let body = c.strip_prefix("rgba(").or_else(|| c.strip_prefix("rgb("))?.strip_suffix(')')?;
    let mut parts = body.split(',').map(|p| p.trim().parse::<f64>().ok());
    let mut next = || parts.next().flatten().map(|v| v.round() as u8);
    Some([next()?, next()?, next()?])
}

/// `color` at a transparency of 0 (opaque) … 100 (invisible), replacing any alpha it had.
/// A color that cannot be read is returned as it is.
pub fn fade(color: &str, transparency: f64) -> String {
    match rgb(color) {
        Some([r, g, b]) => format!("rgba({r},{g},{b},{})", (100.0 - transparency.clamp(0.0, 100.0)) / 100.0),
        None => color.into(),
    }
}

/// Settings read over the schema's defaults.
pub struct Values<'a> {
    given: &'a Inputs,
    defaults: Inputs,
}

impl<'a> Values<'a> {
    pub fn new(given: &'a Inputs, schema: &[Input]) -> Self {
        Self { given, defaults: crate::default_inputs(schema) }
    }
    pub fn s(&self, key: &str) -> String {
        let read = |m: &Inputs| m.get(key).and_then(InputValue::as_str).map(String::from);
        read(self.given).or_else(|| read(&self.defaults)).unwrap_or_default()
    }
    pub fn n(&self, key: &str) -> f64 {
        let read = |m: &Inputs| m.get(key).and_then(InputValue::as_f64);
        read(self.given).or_else(|| read(&self.defaults)).unwrap_or(0.0)
    }
    /// A whole number, at least `min`.
    pub fn count(&self, key: &str, min: f64) -> usize {
        self.n(key).round().max(min) as usize
    }
    pub fn b(&self, key: &str) -> bool {
        let read = |m: &Inputs| m.get(key).and_then(InputValue::as_bool);
        read(self.given).or_else(|| read(&self.defaults)).unwrap_or(false)
    }
}

pub fn line_style(name: &str, fallback: LineStyle) -> LineStyle {
    match name {
        "Solid" | "⎯⎯⎯" => LineStyle::Solid,
        "Dotted" | "····" => LineStyle::Dotted,
        "Dashed" | "----" => LineStyle::Dashed,
        _ => fallback,
    }
}

/// A size choice (`Normal`, `large`) as a drawing text size.
pub fn text_size(v: &str) -> TextSize {
    match v.to_ascii_lowercase().as_str() {
        "auto" => TextSize::Auto,
        "tiny" => TextSize::Tiny,
        "small" => TextSize::Small,
        "large" => TextSize::Large,
        "huge" => TextSize::Huge,
        _ => TextSize::Normal,
    }
}

/// A price as label text, without float noise.
pub fn price_text(p: f64) -> String {
    format!("{p:.9e}").parse::<f64>().unwrap_or(p).to_string()
}

pub const ZONES: [&str; 28] = [
    "America/New_York", "GMT-12", "GMT-11", "GMT-10", "GMT-9", "GMT-8", "GMT-7", "GMT-6", "GMT-5", "GMT-4", "GMT-3", "GMT-2", "GMT-1", "GMT+0",
    "GMT+1", "GMT+2", "GMT+3", "GMT+4", "GMT+5", "GMT+6", "GMT+7", "GMT+8", "GMT+9", "GMT+10", "GMT+11", "GMT+12", "GMT+13", "GMT+14",
];

/// Days from 1 January 1970 to a date; a day or month past its end rolls over.
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year + (month - 1).div_euclid(12);
    let month = (month - 1).rem_euclid(12) + 1;
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468 + day - 1
}

/// `(year, month, day)` of a day count since 1970.
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Day of the week of a day count, 1 = Sunday … 7 = Saturday.
pub fn weekday(day: i64) -> i64 {
    (day + 4).rem_euclid(7) + 1
}

/// The `n`th Sunday of a month, counted from 1.
fn sunday(year: i64, month: i64, n: i64) -> i64 {
    let first = days_from_civil(year, month, 1);
    first + (8 - weekday(first)) % 7 + 7 * (n - 1)
}

/// US daylight saving: since 2007 the second Sunday of March to the first of November, before that
/// the first Sunday of April to the last of October; both changes at 02:00 local time.
fn new_york_offset(t: i64) -> i64 {
    let (year, ..) = civil_from_days(t.div_euclid(DAY));
    let (start, end) = if year >= 2007 {
        (sunday(year, 3, 2), sunday(year, 11, 1))
    } else {
        (sunday(year, 4, 1), sunday(year, 11, 1) - 7)
    };
    if t >= start * DAY + 7 * HOUR && t < end * DAY + 6 * HOUR { -4 * HOUR } else { -5 * HOUR }
}

/// A time zone of the settings: New York follows daylight saving, a GMT choice is a fixed offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    NewYork,
    Fixed(i64),
}

impl Zone {
    /// An unknown name reads as UTC.
    pub fn parse(name: &str) -> Zone {
        if name == "America/New_York" {
            return Zone::NewYork;
        }
        let hours = name.strip_prefix("GMT").and_then(|s| s.parse::<i64>().ok());
        Zone::Fixed(hours.filter(|h| h.abs() < 100).unwrap_or(0) * HOUR)
    }
    /// UTC offset in ms at a moment.
    pub fn offset(self, t: i64) -> i64 {
        match self {
            Zone::NewYork => new_york_offset(t),
            Zone::Fixed(o) => o,
        }
    }
}

/// Wall-clock parts of a moment in a zone.
#[derive(Debug, Clone, Copy)]
pub struct WallClock {
    /// Minute of the day.
    pub minute: i64,
    /// 1 = Sunday … 7 = Saturday.
    pub dow: i64,
    pub day: i64,
}

pub fn wall_clock(t: i64, zone: Zone) -> WallClock {
    let local = t + zone.offset(t);
    let day = local.div_euclid(DAY);
    WallClock { minute: local.div_euclid(MINUTE).rem_euclid(1440), dow: weekday(day), day }
}

/// A `HHMM-HHMM[:days]` session. `days` lists 1 = Sunday … 7 = Saturday; `None` means every day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub start: i64,
    pub end: i64,
    pub days: Option<Vec<i64>>,
}

impl Session {
    pub fn parse(text: &str) -> Option<Session> {
        let (span, days) = match text.trim().split_once(':') {
            Some((s, d)) => (s, Some(d)),
            None => (text.trim(), None),
        };
        let (a, b) = span.split_once('-')?;
        let minutes = |s: &str| {
            let ok = s.len() == 4 && s.bytes().all(|c| c.is_ascii_digit());
            let n: i64 = ok.then(|| s.parse().ok()).flatten()?;
            Some(n / 100 * 60 + n % 100)
        };
        let days = match days {
            None => None,
            Some(d) if !d.is_empty() && d.bytes().all(|c| (b'1'..=b'7').contains(&c)) => Some(d.bytes().map(|c| i64::from(c - b'0')).collect()),
            Some(_) => return None,
        };
        Some(Session { start: minutes(a)?, end: minutes(b)?, days })
    }

    /// Minutes the session lasts; a session ending where it starts lasts a day.
    pub fn length(&self) -> i64 {
        match (self.end - self.start + 1440) % 1440 {
            0 => 1440,
            n => n,
        }
    }

    /// Whether a bar opening at this wall-clock minute sits in the session. An overnight session
    /// belongs to the day it ends on.
    pub fn contains(&self, at: WallClock) -> bool {
        let mut day = at.dow;
        let inside = if self.start < self.end {
            at.minute >= self.start && at.minute < self.end
        } else if self.start > self.end {
            if at.minute >= self.start {
                day = at.dow % 7 + 1;
            }
            at.minute >= self.start || at.minute < self.end
        } else {
            true
        };
        inside && self.days.as_ref().is_none_or(|d| d.contains(&day))
    }
}

/// A timeframe in the chart's vocabulary: `1D`/`1W`/`1M` read as `D`/`W`/`M`.
pub fn normalize_timeframe(tf: &str) -> String {
    let t = tf.trim();
    if let Some(unit) = t.chars().last().filter(|c| "dwmDWM".contains(*c)) {
        let n = &t[..t.len() - 1];
        if n.bytes().all(|c| c.is_ascii_digit()) {
            let unit = unit.to_ascii_uppercase();
            return if n.is_empty() || n == "1" { unit.to_string() } else { format!("{n}{unit}") };
        }
    }
    t.to_string()
}

/// Length of a timeframe in seconds; a month counts as the scripts count it.
pub fn timeframe_seconds(tf: &str) -> i64 {
    let t = normalize_timeframe(tf);
    if t == "M" { 2_628_003 } else { timeframe_to_ms(&t) / 1000 }
}

/// The state at the last closed bar, kept between ticks; the forming bar is folded into a copy.
#[derive(Debug, Clone)]
pub(crate) struct Fold<S> {
    state: S,
    /// Index of the last folded bar, the first bar's time and that bar as it was folded.
    seen: Option<(usize, i64, Ohlcv)>,
}

impl<S: Default> Default for Fold<S> {
    fn default() -> Self {
        Self { state: S::default(), seen: None }
    }
}

impl<S: Clone> Fold<S> {
    pub fn reset(&mut self) {
        self.seen = None;
    }

    /// Fold the bars not folded yet and return the state with the forming bar on it. Everything is
    /// folded again when history landed in front, the bars were cut or a closed bar was healed.
    /// `step` hears whether this continues earlier work.
    pub fn run(&mut self, bars: &[Ohlcv], fresh: impl FnOnce() -> S, same: impl Fn(&Ohlcv, &Ohlcv) -> bool, mut step: impl FnMut(&mut S, usize, bool)) -> S {
        let kept = self.seen.is_some_and(|(i, first, bar)| bars.get(i).is_some_and(|at| bars[0].time_ms == first && at.time_ms == bar.time_ms && same(at, &bar)));
        if !kept {
            self.state = fresh();
            self.seen = None;
        }
        let n = bars.len();
        let from = self.seen.map_or(0, |s| s.0 + 1);
        for i in from..n.saturating_sub(1) {
            step(&mut self.state, i, kept);
        }
        if n >= 2 {
            self.seen = Some((n - 2, bars[0].time_ms, bars[n - 2]));
        }
        let mut view = self.state.clone();
        if n > 0 {
            step(&mut view, n - 1, kept);
        }
        view
    }
}

pub(crate) fn same_range(a: &Ohlcv, b: &Ohlcv) -> bool {
    a.high == b.high && a.low == b.low
}

/// A timeframe's short name: `5m`, `4H`, `1D`.
pub fn timeframe_name(raw: &str) -> String {
    let s = timeframe_seconds(raw);
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m", s as f64 / 60.0)
    } else if s < 86_400 {
        format!("{}H", s as f64 / 3600.0)
    } else if raw.starts_with(|c: char| c.is_ascii_digit()) {
        raw.into()
    } else {
        format!("1{raw}")
    }
}
