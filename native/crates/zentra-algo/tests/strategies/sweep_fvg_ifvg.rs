//! sweep-fvg-ifvg-retest.js

use zentra_algo::script::*;

use super::*;

const INVERTED: &str = "#ff9800";

#[derive(Clone, Copy)]
struct Swing {
    price: f64,
    bar: usize,
    swept: bool,
}

#[derive(Clone, Copy)]
struct Gap {
    dir: f64,
    top: f64,
    bottom: f64,
    bar: usize,
    formed: usize,
    inverse: bool,
    inverted_bar: usize,
}

#[derive(Clone, Copy)]
struct Trade {
    dir: f64,
    stop: f64,
    target: f64,
    bar: usize,
}

fn draw_gap(cx: &mut ScriptRun, g: &Gap, end: usize) -> Result<(), ScriptError> {
    let color = if g.inverse { INVERTED } else if g.dir > 0.0 { UP } else { DOWN };
    cx.draw_box(g.bar as f64 - 1.0, end as f64, g.top, g.bottom, paint(&format!("{color}2e"), color, if g.inverse { "IFVG" } else { "FVG" }))
}

pub fn strategy(cx: &mut ScriptRun) -> Result<(), ScriptError> {
    let data = cx.data;
    cx.strategy("Sweep · FVG / IFVG retest", Some(true), Some(0.01));
    let pivot = number(cx, "pivot", 5)? as usize;
    let sweep_window = number(cx, "sweepWindow", 20)? as usize;
    let max_gap_age = number(cx, "maxGapAge", 50)? as usize;
    let rr = 2.0;
    let (high, low, close) = (&data.high, &data.low, &data.close);

    let n = close.len();
    let (mut signal, mut sl, mut tp) = (vec![None; n], vec![None; n], vec![None; n]);
    let is_pivot = |j: usize, hi: bool| {
        let at = |k: usize| if hi { high[k] } else { -low[k] };
        (j - pivot..=j + pivot).all(|k| k == j || if k < j { at(k) < at(j) } else { at(k) <= at(j) })
    };
    let (mut swing_high, mut swing_low): (Option<Swing>, Option<Swing>) = (None, None);
    let mut armed = 0.0;
    let mut sweep_bar = 0;
    let mut sweep_extreme = 0.0;
    let mut gap: Option<Gap> = None;
    let mut trade: Option<Trade> = None;

    for i in 0..n {
        if let Some(t) = trade
            && i > t.bar
        {
            let hit_stop = if t.dir > 0.0 { low[i] <= t.stop } else { high[i] >= t.stop };
            let hit_target = if t.dir > 0.0 { high[i] >= t.target } else { low[i] <= t.target };
            if hit_stop || hit_target {
                signal[i] = Some(0.0);
                trade = None;
            }
        }
        if let Some(j) = i.checked_sub(pivot)
            && j >= pivot
        {
            if is_pivot(j, true) {
                swing_high = Some(Swing { price: high[j], bar: j, swept: false });
            }
            if is_pivot(j, false) {
                swing_low = Some(Swing { price: low[j], bar: j, swept: false });
            }
        }
        let bear = swing_high.filter(|s| !s.swept && high[i] > s.price && close[i] < s.price);
        let bull = swing_low.filter(|s| !s.swept && low[i] < s.price && close[i] > s.price);
        if bear.is_some()
            && let Some(s) = &mut swing_high
        {
            s.swept = true;
        }
        if bull.is_some()
            && let Some(s) = &mut swing_low
        {
            s.swept = true;
        }

        if bull.is_some() != bear.is_some()
            && let Some(level) = bull.or(bear)
        {
            let dir = if bull.is_some() { 1.0 } else { -1.0 };
            let color = if dir > 0.0 { UP } else { DOWN };
            armed = dir;
            sweep_bar = i;
            sweep_extreme = if bull.is_some() { low[i] } else { high[i] };
            if let Some(g) = &gap {
                draw_gap(cx, g, i)?;
            }
            gap = None;
            cx.draw_box(level.bar as f64, i as f64, level.price, level.price, paint(CLEAR, color, if dir > 0.0 { "SSL" } else { "BSL" }))?;
            cx.label(i as f64, sweep_extreme, "Sweep", LabelOptions { size: Some("tiny".into()), ..tag(dir > 0.0, color) })?;
        }
        if armed != 0.0 && i - sweep_bar > sweep_window {
            armed = 0.0;
        }

        if gap.is_none() && armed != 0.0 && i > sweep_bar && i >= 2 {
            let new = |dir: f64, top: f64, bottom: f64| Gap { dir, top, bottom, bar: i - 1, formed: i, inverse: false, inverted_bar: 0 };
            if armed > 0.0 && low[i] > high[i - 2] {
                gap = Some(new(1.0, low[i], high[i - 2]));
            } else if armed < 0.0 && high[i] < low[i - 2] {
                gap = Some(new(-1.0, low[i - 2], high[i]));
            }
            if gap.is_some() {
                armed = 0.0;
            }
        }

        let Some(mut g) = gap else { continue };
        if !g.inverse && i > g.formed && (if g.dir > 0.0 { close[i] < g.bottom } else { close[i] > g.top }) {
            g.inverse = true;
            g.inverted_bar = i;
            gap = Some(g);
        }
        if i - g.formed > max_gap_age {
            draw_gap(cx, &g, i)?;
            gap = None;
            continue;
        }
        let dir = if g.inverse { -g.dir } else { g.dir };
        let touched = low[i] <= g.top && high[i] >= g.bottom;
        let eligible = touched && i > if g.inverse { g.inverted_bar } else { g.formed };
        let stop = if !g.inverse { sweep_extreme } else if g.dir > 0.0 { g.top } else { g.bottom };
        let mid = (g.top + g.bottom) / 2.0;
        let entry = close[i];
        if eligible && (if dir > 0.0 { entry > mid && entry > stop } else { entry < mid && entry < stop }) {
            if trade.is_none() {
                let target = entry + rr * (entry - stop);
                signal[i] = Some(dir);
                sl[i] = Some(stop);
                tp[i] = Some(target);
                trade = Some(Trade { dir, stop, target, bar: i });
                cx.label(i as f64, if dir > 0.0 { low[i] } else { high[i] }, "Retest", tag(dir > 0.0, if dir > 0.0 { UP } else { DOWN }))?;
            }
            draw_gap(cx, &g, i)?;
            gap = None;
        }
    }
    if let Some(g) = &gap {
        draw_gap(cx, g, n - 1)?;
    }
    cx.target(&signal, TargetOptions { sl: Some(sl), tp: Some(tp), volume: None })
}
