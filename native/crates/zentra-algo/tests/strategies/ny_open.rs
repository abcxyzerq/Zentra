//! ny-open-breakout.js

use zentra_algo::script::*;
use zentra_trading::paper::{civil_from_days, days_from_civil};

use super::*;

const OPEN: f64 = 9.0 * 60.0 + 30.0;
const DAY_MIN: f64 = 1440.0;

/// Minutes from UTC to New York time by the US daylight saving rule.
fn offset(t: i64) -> f64 {
    let year = civil_from_days(t.div_euclid(86_400_000)).0;
    let sunday = |month: u32, nth: i64| {
        let first = days_from_civil(year, month, 1);
        first + (-(first + 4)).rem_euclid(7) + 7 * (nth - 1)
    };
    let from = sunday(3, 2) * 86_400_000 + 7 * 3_600_000;
    let to = sunday(11, 1) * 86_400_000 + 6 * 3_600_000;
    if t >= from && t < to { -240.0 } else { -300.0 }
}

pub fn strategy(cx: &mut ScriptRun) -> Result<(), ScriptError> {
    let data = cx.data;
    cx.strategy("NY open breakout", Some(true), Some(0.01));
    let range_min = number(cx, "rangeMin", 30)?;
    let last_entry = number(cx, "lastEntry", 13.75)?;
    let flat_at = number(cx, "flatAt", 16)?;
    let trend_len = number(cx, "trendLen", 20)?;
    let stop_frac = number(cx, "stopFrac", 0.5)?;
    let min_stop_pct = number(cx, "minStopPct", 0.1)?;

    let n = data.close.len();
    let (mut signal, mut sl, mut top, mut bottom) = (vec![None; n], vec![None; n], vec![None; n], vec![None; n]);
    let mut steps: Vec<f64> = (1..n.min(50)).map(|i| (data.time[i] - data.time[i - 1]) as f64 / 60_000.0).collect();
    steps.sort_by(f64::total_cmp);
    let bar_min = if steps.is_empty() { 15.0 } else { steps[steps.len() / 2] };
    if bar_min > 30.0 {
        return Err("NY open breakout needs a 15- or 30-minute chart.".into());
    }

    let alpha = 2.0 / (trend_len + 1.0);
    let mut ema: Option<f64> = None;
    let mut closed_days = 0.0;
    let mut trend = 0.0;
    let mut trade_day = None;
    let mut day = None;
    let (mut hi, mut lo) = (f64::NEG_INFINITY, f64::INFINITY);
    let (mut broke, mut in_trade) = (false, false);

    for i in 0..n {
        let ny = data.time[i] as f64 / 60_000.0 + offset(data.time[i]);
        let td = ((ny + 7.0 * 60.0) / DAY_MIN).floor() as i64;
        if trade_day.is_some_and(|d| d != td) {
            let c = data.close[i - 1];
            let before = ema;
            let next = before.map_or(c, |e| e + (c - e) * alpha);
            ema = Some(next);
            closed_days += 1.0;
            let was = before.unwrap_or(0.0);
            trend = if closed_days <= trend_len / 2.0 {
                0.0
            } else if c > next && next > was {
                1.0
            } else if c < next && next < was {
                -1.0
            } else {
                0.0
            };
        }
        trade_day = Some(td);

        let d = (ny / DAY_MIN).floor() as i64;
        if day != Some(d) {
            if in_trade {
                signal[i] = Some(0.0);
            }
            in_trade = false;
            day = Some(d);
            (hi, lo) = (f64::NEG_INFINITY, f64::INFINITY);
            broke = false;
        }
        let weekday = (d + 4).rem_euclid(7);
        if weekday == 0 || weekday == 6 {
            continue;
        }
        let m = ny - d as f64 * DAY_MIN;
        if m >= OPEN && m < OPEN + range_min {
            hi = hi.max(data.high[i]);
            lo = lo.min(data.low[i]);
            continue;
        }
        if !(hi > lo) || m < OPEN || m >= flat_at * 60.0 {
            continue;
        }
        top[i] = Some(hi);
        bottom[i] = Some(lo);
        if m + bar_min >= flat_at * 60.0 {
            if in_trade {
                signal[i] = Some(0.0);
            }
            in_trade = false;
            continue;
        }
        if broke || m > last_entry * 60.0 {
            continue;
        }
        let close = data.close[i];
        let dir = if close > hi { 1.0 } else if close < lo { -1.0 } else { continue };
        broke = true;
        if trend_len > 0.0 && trend != dir {
            continue;
        }
        let stop = if dir > 0.0 { hi - stop_frac * (hi - lo) } else { lo + stop_frac * (hi - lo) };
        if dir * (close - stop) < min_stop_pct / 100.0 * close {
            continue;
        }
        signal[i] = Some(dir);
        sl[i] = Some(stop);
        in_trade = true;
    }

    cx.plot(&top, "Range high", PlotOptions { color: Some(UP.into()), ..Default::default() });
    cx.plot(&bottom, "Range low", PlotOptions { color: Some(DOWN.into()), ..Default::default() });
    cx.target(&signal, TargetOptions { sl: Some(sl), ..Default::default() })
}
