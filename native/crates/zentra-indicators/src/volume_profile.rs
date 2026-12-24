//! A volume profile per trading period (day, session or week): volume-by-price rows from the
//! period's first bar, with its point of control. Each bar's volume spreads over its high-low range.

use crate::shared::{color, timeframe_seconds, wall_clock, weekday, Session, Values, Zone, DAY, HOUR, MINUTE, ZONES};
use crate::{Context, Indicator, Input, Inputs, Ohlcv, Output};
use std::sync::Arc;

pub const TYPE: &str = "desktop.session-volume-profile";

const G_SET: &str = "Settings";
const G_SES: &str = "Sessions";
const G_STYLE: &str = "Style";
/// The sessions a day splits into, in New York time; the trading day starts at 18:00.
const SESSIONS: [[&str; 3]; 3] = [["asia", "Asia", "1800-0300"], ["london", "London", "0300-0800"], ["newyork", "New York", "0800-1700"]];
/// The trading day rolls over at 18:00 in the chosen zone.
const ROLLOVER: i64 = 18 * HOUR;

pub fn inputs() -> Vec<Input> {
    let mut v = vec![
        Input::text("period", "Profile per", "Day").options(&["Session", "Day", "Week"]).group(G_SET),
        Input::int("max_periods", "Profiles to show", 10).range(1.0, 100.0).group(G_SET),
        Input::int("rows", "Rows", 24).range(4.0, 200.0).group(G_SET),
        Input::int("value_area", "Value area %", 70).range(10.0, 100.0).group(G_SET),
        Input::int("width", "Width %", 60).range(10.0, 100.0).group(G_SET).tip("How much of the period's width the largest row takes"),
        Input::timeframe("tf_limit", "Timeframe Limit", "60").group(G_SET).tip("Profiles do not appear on timeframes greater than this"),
        Input::text("tz", "Timezone", "America/New_York").options(&ZONES).group(G_SET).tip("Days start at 18:00 in this zone; sessions are read in it too"),
    ];
    v.extend(SESSIONS.map(|[id, name, session]| Input::session(id, name, session).group(G_SES)));
    v.extend([
        Input::color("up_color", "Up volume", color::TEAL).group(G_STYLE),
        Input::color("down_color", "Down volume", color::RED).group(G_STYLE),
        Input::bool("show_poc", "Point of control", true).group(G_STYLE).inline("POC"),
        Input::color("poc_color", "", color::YELLOW).group(G_STYLE).inline("POC"),
        Input::bool("show_va", "Value area high and low", true).group(G_STYLE).inline("VA"),
        Input::color("va_color", "", color::BLUE).group(G_STYLE).inline("VA"),
    ]);
    v
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Period {
    Session,
    Day,
    Week,
}

#[derive(Debug, Clone)]
pub struct Settings {
    drawable: bool,
    period: Period,
    max_periods: usize,
    rows: usize,
    value_area: f64,
    zone: Zone,
    sessions: Vec<Session>,
    style: ProfileLayer,
}

pub fn settings(given: &Inputs, timeframe: &str) -> Settings {
    let v = Values::new(given, &inputs());
    let limit = v.s("tf_limit");
    Settings {
        drawable: timeframe_seconds(timeframe) <= timeframe_seconds(if limit.is_empty() { timeframe } else { &limit }),
        period: match v.s("period").as_str() {
            "Session" => Period::Session,
            "Week" => Period::Week,
            _ => Period::Day,
        },
        max_periods: v.count("max_periods", 1.0).min(100),
        rows: v.count("rows", 4.0).min(200),
        value_area: (v.n("value_area") / 100.0).clamp(0.1, 1.0),
        zone: Zone::parse(&v.s("tz")),
        sessions: SESSIONS.iter().filter_map(|x| Session::parse(&v.s(x[0]))).collect(),
        style: ProfileLayer {
            profiles: Vec::new(),
            width: (v.n("width") / 100.0).clamp(0.1, 1.0),
            up_color: v.s("up_color"),
            down_color: v.s("down_color"),
            poc_color: v.b("show_poc").then(|| v.s("poc_color")),
            va_color: v.b("show_va").then(|| v.s("va_color")),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Row {
    /// The row's lower edge.
    pub price: f64,
    pub up: f64,
    pub down: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub rows: Vec<Row>,
    pub row_height: f64,
    pub min: f64,
    pub max_total: f64,
    /// Point of control and the value area's first and last row, as row indices.
    pub poc: usize,
    pub va_from: usize,
    pub va_to: usize,
}

/// The volume-by-price rows of `bars`; `None` without a price range or volume.
pub fn build_profile(bars: &[Ohlcv], count: usize, value_area: f64) -> Option<Profile> {
    let min = bars.iter().map(|b| b.low).filter(|v| v.is_finite()).fold(f64::INFINITY, f64::min);
    let max = bars.iter().map(|b| b.high).filter(|v| v.is_finite()).fold(f64::NEG_INFINITY, f64::max);
    if max <= min || count == 0 {
        return None;
    }
    let h = (max - min) / count as f64;
    let mut rows: Vec<Row> = (0..count).map(|k| Row { price: min + k as f64 * h, ..Row::default() }).collect();
    let index = |price: f64| (((price - min) / h).floor().max(0.0) as usize).min(count - 1);
    for b in bars {
        if !(b.volume > 0.0 && b.high >= b.low && b.volume.is_finite()) {
            continue;
        }
        let up = b.close >= b.open;
        let mut put = |k: usize, v: f64| if up { rows[k].up += v } else { rows[k].down += v };
        if b.high == b.low {
            put(index(b.close), b.volume);
            continue;
        }
        for k in index(b.low)..=index(b.high) {
            let lo = min + k as f64 * h;
            let overlap = b.high.min(lo + h) - b.low.max(lo);
            if overlap > 0.0 {
                put(k, b.volume * overlap / (b.high - b.low));
            }
        }
    }
    let total = |k: usize| rows[k].up + rows[k].down;
    let sum: f64 = (0..count).map(total).sum();
    if sum <= 0.0 {
        return None;
    }
    let poc = (1..count).fold(0, |best, k| if total(k) > total(best) { k } else { best });
    let (mut from, mut to, mut held) = (poc, poc, total(poc));
    while held < sum * value_area && (from > 0 || to + 1 < count) {
        let below = if from > 0 { total(from - 1) } else { -1.0 };
        let above = if to + 1 < count { total(to + 1) } else { -1.0 };
        if below >= above {
            from -= 1;
            held += below;
        }
        if above >= below {
            to += 1;
            held += above;
        }
    }
    let max_total = total(poc);
    Some(Profile { rows, row_height: h, min, max_total, poc, va_from: from, va_to: to })
}

/// The bars one profile covers: `[i0, i1]`, from `start` to its nominal `end` (both ms).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfilePeriod {
    pub key: (usize, i64),
    pub start: i64,
    pub end: i64,
    pub i0: usize,
    pub i1: usize,
}

/// The period a bar belongs to, or `None` when it sits outside every session.
fn period_of(t: i64, s: &Settings) -> Option<((usize, i64), i64, i64)> {
    let local = t + s.zone.offset(t);
    if s.period == Period::Session {
        let at = wall_clock(t, s.zone);
        let (i, session) = s.sessions.iter().enumerate().find(|(_, x)| x.contains(at))?;
        let start = t - (at.minute - session.start + 1440) % 1440 * MINUTE - local.rem_euclid(MINUTE);
        // Keyed by the session's own start, so an overnight session stays one period.
        return Some(((i, start / MINUTE), start, start + session.length() * MINUTE));
    }
    let shifted = local - ROLLOVER;
    let day = shifted.div_euclid(DAY);
    let week = s.period == Period::Week;
    let first = if week { day - (weekday(day) - 1) } else { day };
    let start = t - (shifted - first * DAY);
    Some(((usize::MAX, first), start, start + if week { 7 } else { 1 } * DAY))
}

/// The last `max_periods` periods of `bars`, oldest first. Walks back from the newest bar only as far as it needs.
pub fn profile_periods(bars: &[Ohlcv], s: &Settings) -> Vec<ProfilePeriod> {
    let mut out: Vec<ProfilePeriod> = Vec::new();
    if !s.drawable {
        return out;
    }
    for (i, bar) in bars.iter().enumerate().rev() {
        let Some((key, start, end)) = period_of(bar.time_ms, s) else { continue };
        match out.last_mut() {
            Some(cur) if cur.key == key => {
                cur.i0 = i;
                continue;
            }
            _ => {}
        }
        if out.len() == s.max_periods {
            break;
        }
        out.push(ProfilePeriod { key, start, end, i0: i, i1: i });
    }
    out.reverse();
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct PeriodProfile {
    pub start: i64,
    pub end: i64,
    pub profile: Arc<Profile>,
}

/// What the painter draws. Rows are 50 % opaque inside the value area and 22 % outside; the value
/// area lines are dashed, the point of control solid.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileLayer {
    pub profiles: Vec<PeriodProfile>,
    /// Share of the period's width the largest row takes.
    pub width: f64,
    pub up_color: String,
    pub down_color: String,
    pub poc_color: Option<String>,
    pub va_color: Option<String>,
}

type CacheKey = ((usize, i64), i64, i64, usize);

/// A closed period's profile is kept; only the forming one is bucketed again on a tick.
#[derive(Default)]
pub struct VolumeProfile {
    settings: Option<Settings>,
    cache: Vec<(CacheKey, Option<Arc<Profile>>)>,
}

impl Indicator for VolumeProfile {
    fn set_inputs(&mut self, given: &Inputs, timeframe: &str) {
        self.settings = Some(settings(given, timeframe));
        self.cache.clear();
    }

    fn reset(&mut self) {
        self.cache.clear();
    }

    fn update(&mut self, ctx: &Context) -> Output {
        let Some(s) = &self.settings else { return Output::default() };
        let periods = profile_periods(ctx.bars, s);
        let mut next = Vec::new();
        let mut profiles = Vec::new();
        for (i, p) in periods.iter().enumerate() {
            // A closed period is keyed by its bars' span, so healed or extended history rebuilds it.
            let key = (p.key, ctx.bars[p.i0].time_ms, ctx.bars[p.i1].time_ms, p.i1 - p.i0);
            let forming = i == periods.len() - 1;
            let kept = self.cache.iter().find(|c| !forming && c.0 == key);
            let profile = match kept {
                Some(c) => c.1.clone(),
                None => build_profile(&ctx.bars[p.i0..=p.i1], s.rows, s.value_area).map(Arc::new),
            };
            if !forming {
                next.push((key, profile.clone()));
            }
            if let Some(profile) = profile {
                profiles.push(PeriodProfile { start: p.start, end: p.end, profile });
            }
        }
        self.cache = next;
        Output { profiles: Some(ProfileLayer { profiles, ..s.style.clone() }), ..Output::default() }
    }
}
