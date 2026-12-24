//! hvn-absorption.js

use std::collections::VecDeque;

use zentra_algo::script::*;

use super::*;

const HVN_LINE: &str = "#f0b90b";
const DAY: i64 = 86_400_000;

fn spread(arr: &mut [f64], base: f64, step: f64, l: f64, h: f64, v: f64) {
    let last = arr.len() - 1;
    let cell = |p: f64| (((p - base) / step).floor().max(0.0) as usize).min(last);
    let (a, b) = (cell(l), cell(h));
    if a == b {
        arr[a] += v;
        return;
    }
    let range = h - l;
    for (r, out) in arr.iter_mut().enumerate().take(b + 1).skip(a) {
        let overlap = h.min(base + (r + 1) as f64 * step) - l.max(base + r as f64 * step);
        if overlap > 0.0 {
            *out += v * overlap / range;
        }
    }
}

struct Peaks {
    rows: usize,
    span: i64,
    min: f64,
}

impl Peaks {
    fn of(&self, bins: &[f64], lo: f64, size: f64, total: f64) -> Vec<f64> {
        let floor = self.min * total / self.rows as f64;
        let mut out = Vec::new();
        for r in 0..self.rows {
            if !(bins[r] > 0.0) || bins[r] < floor {
                continue;
            }
            let at = r as i64;
            let peak = (at - self.span..=at + self.span).all(|j| {
                if j == at || j < 0 || j >= self.rows as i64 {
                    return true;
                }
                if j < at { bins[j as usize] < bins[r] } else { bins[j as usize] <= bins[r] }
            });
            if peak {
                out.push(lo + (r as f64 + 0.5) * size);
            }
        }
        out
    }
}

fn extent(data: &PreparedBars, from: usize, to: usize) -> (f64, f64) {
    let lo = data.low[from..to].iter().copied().fold(f64::INFINITY, f64::min);
    let hi = data.high[from..to].iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (lo, hi)
}

fn hvns(data: &PreparedBars, peaks: &Peaks, from: usize, to: usize) -> Vec<f64> {
    let (lo, hi) = extent(data, from, to);
    if !(hi > lo) {
        return Vec::new();
    }
    let size = (hi - lo) / peaks.rows as f64;
    let mut bins = vec![0.0; peaks.rows];
    let mut total = 0.0;
    for k in from..to {
        let v = data.volume[k];
        if !(v > 0.0) {
            continue;
        }
        total += v;
        spread(&mut bins, lo, size, data.low[k], data.high[k], v);
    }
    peaks.of(&bins, lo, size, total)
}

/// The rolling profile on a fixed fine price grid.
struct Rolling {
    fine: Vec<f64>,
    base: f64,
    step: f64,
    total: f64,
    min_q: VecDeque<usize>,
    max_q: VecDeque<usize>,
    lookback: usize,
}

impl Rolling {
    fn new(data: &PreparedBars, lookback: usize, rows: usize) -> Self {
        let n = data.bars.len();
        let (mn, mx) = extent(data, 0, n);
        let every = ((n - lookback) / 1000).max(1);
        let mut widths: Vec<f64> = (lookback..n)
            .step_by(every)
            .filter_map(|i| {
                let (lo, hi) = extent(data, i - lookback, i);
                (hi > lo).then_some(hi - lo)
            })
            .collect();
        widths.sort_by(f64::total_cmp);
        let width = mx - mn;
        let mut step = if widths.is_empty() { 0.0 } else { widths[widths.len() / 10] / rows as f64 / 4.0 };
        if !(step > 0.0) {
            step = if width / 10_000.0 > 0.0 { width / 10_000.0 } else { 1.0 };
        }
        step = step.max(width / 2_000_000.0);
        let fine = vec![0.0; (width / step).floor() as usize + 1];
        Self { fine, base: mn, step, total: 0.0, min_q: VecDeque::new(), max_q: VecDeque::new(), lookback }
    }

    fn slide(&mut self, data: &PreparedBars, i: usize) {
        let k = i - 1;
        if data.volume[k] > 0.0 {
            spread(&mut self.fine, self.base, self.step, data.low[k], data.high[k], data.volume[k]);
            self.total += data.volume[k];
        }
        while self.min_q.back().is_some_and(|&b| data.low[b] >= data.low[k]) {
            self.min_q.pop_back();
        }
        self.min_q.push_back(k);
        while self.max_q.back().is_some_and(|&b| data.high[b] <= data.high[k]) {
            self.max_q.pop_back();
        }
        self.max_q.push_back(k);
        let Some(out) = k.checked_sub(self.lookback) else { return };
        if data.volume[out] > 0.0 {
            spread(&mut self.fine, self.base, self.step, data.low[out], data.high[out], -data.volume[out]);
            self.total -= data.volume[out];
        }
        while self.min_q.front().is_some_and(|&f| f <= out) {
            self.min_q.pop_front();
        }
        while self.max_q.front().is_some_and(|&f| f <= out) {
            self.max_q.pop_front();
        }
    }

    fn hvns(&self, data: &PreparedBars, peaks: &Peaks) -> Vec<f64> {
        let lo = data.low[self.min_q[0]];
        let hi = data.high[self.max_q[0]];
        if !(hi > lo) {
            return Vec::new();
        }
        let size = (hi - lo) / peaks.rows as f64;
        let mut bins = vec![0.0; peaks.rows];
        let a = ((lo - self.base) / self.step).floor().max(0.0) as usize;
        let b = (((hi - self.base) / self.step).floor().max(0.0) as usize).min(self.fine.len() - 1);
        let residue = 1e-9 * self.total;
        for f in a..=b {
            let v = self.fine[f];
            if !(v > residue) {
                continue;
            }
            let l = lo.max(self.base + f as f64 * self.step);
            spread(&mut bins, lo, size, l, l.max(hi.min(self.base + (f + 1) as f64 * self.step)), v);
        }
        peaks.of(&bins, lo, size, self.total)
    }
}

struct Trade<'a> {
    side: View<'a>,
    entry: f64,
    stop: f64,
    target: f64,
    bar: usize,
    level: f64,
}

fn draw(cx: &mut ScriptRun, t: &Trade, end: usize) -> Result<(), ScriptError> {
    let s = t.side;
    let main = if s.dir > 0.0 { UP } else { DOWN };
    let (from, end) = (t.bar as f64, end as f64);
    cx.draw_box(from, end, t.level, t.level, paint(CLEAR, HVN_LINE, "HVN"))?;
    cx.label(from, s.real(s.lo(t.bar)), "Absorption", tag(s.dir > 0.0, main))?;
    cx.draw_box(from + 1.0, end, s.real(t.entry), s.real(t.target), paint("rgba(8, 153, 129, 0.12)", "", ""))?;
    cx.draw_box(from + 1.0, end, s.real(t.entry), s.real(t.stop), paint("rgba(242, 54, 69, 0.12)", "", ""))
}

pub fn strategy(cx: &mut ScriptRun) -> Result<(), ScriptError> {
    let (data, ta) = (cx.data, cx.ta);
    cx.strategy("HVN absorption", Some(true), Some(0.01));
    let source = text(cx, "source", "Rolling", &["Rolling", "Previous day", "Previous week"])?;
    let lookback = number(cx, "lookback", 200)? as usize;
    let rows = number(cx, "rows", 50)? as usize;
    let span = number(cx, "span", 2)? as i64;
    let min = number(cx, "hvnMin", 1.5)?;
    let vol_len = number(cx, "volLen", 20)?;
    let vol_mult = number(cx, "volMult", 1.5)?;
    let body_atr = number(cx, "bodyAtr", 0.5)?;
    let wick_pct = number(cx, "wickPct", 0.5)?;
    let atr_len = number(cx, "atrLen", 14)?;
    let stop_atr = number(cx, "stopAtr", 0.1)?;

    let n = data.close.len();
    let (mut signal, mut sl, mut tp) = (vec![None; n], vec![None; n], vec![None; n]);
    let atr = ta.atr(atr_len)?;
    let avg_vol = ta.sma(&data.volume, vol_len)?;
    let peaks = Peaks { rows, span, min };
    let mut rolling = (source == "Rolling" && n > lookback).then(|| Rolling::new(data, lookback, rows));
    let week = source == "Previous week";
    let period_of = |t: i64| if week { (t.div_euclid(DAY) + 3).div_euclid(7) } else { t.div_euclid(DAY) };
    let sides = [View { dir: 1.0, data }, View { dir: -1.0, data }];
    let mut trade: Option<Trade> = None;
    let mut levels: Vec<f64> = Vec::new();
    let mut levels_from = 0;
    let mut period: Option<(i64, usize)> = None;
    let mut periods = 0;

    for i in 0..n {
        if let Some(t) = &trade
            && i > t.bar
            && (t.side.lo(i) <= t.stop || t.side.hi(i) >= t.target)
        {
            draw(cx, t, i)?;
            signal[i] = Some(0.0);
            trade = None;
        }

        if source == "Rolling" {
            if i >= 1
                && let Some(r) = &mut rolling
            {
                r.slide(data, i);
            }
            if i < lookback {
                continue;
            }
            levels_from = i - lookback;
            if let Some(r) = &rolling {
                levels = r.hvns(data, &peaks);
            }
        } else {
            let key = period_of(data.time[i]);
            if period.is_none_or(|p| p.0 != key) {
                if let Some((_, start)) = period {
                    periods += 1;
                    levels_from = start;
                    levels = if periods >= 2 { hvns(data, &peaks, start, i) } else { Vec::new() };
                }
                period = Some((key, i));
            }
        }
        if trade.is_some() || i < 1 || levels.is_empty() {
            continue;
        }
        let (Some(atr), Some(avg)) = (atr[i], avg_vol[i - 1]) else { continue };

        for s in sides {
            let mut own: Vec<f64> = levels.iter().map(|&v| s.real(v)).collect();
            if s.dir < 0.0 {
                own.reverse();
            }
            let Some(level) = own.iter().copied().find(|&v| s.lo(i) <= v && v < s.cl(i) && s.cl(i - 1) > v) else { continue };
            let range = s.hi(i) - s.lo(i);
            let body = (s.cl(i) - s.op(i)).abs();
            let wick = s.op(i).min(s.cl(i)) - s.lo(i);
            let heavy = data.volume[i] >= vol_mult * avg && body <= body_atr * atr;
            let rejected = range > 0.0 && wick >= wick_pct * range && data.volume[i] > avg;
            if !heavy && !rejected {
                continue;
            }
            let entry = s.cl(i);
            let stop = s.lo(i) - stop_atr * atr;
            let target = own.iter().copied().find(|&v| v > entry);
            let Some(target) = target.filter(|_| entry > stop) else { continue };
            signal[i] = Some(s.dir);
            sl[i] = Some(s.real(stop));
            tp[i] = Some(s.real(target));
            trade = Some(Trade { side: s, entry, stop, target, bar: i, level: s.real(level) });
            break;
        }
    }
    if let Some(t) = &trade {
        draw(cx, t, n - 1)?;
    }
    for &v in &levels {
        cx.draw_box(levels_from as f64, n as f64 - 1.0, v, v, paint(CLEAR, HVN_LINE, ""))?;
    }
    cx.target(&signal, TargetOptions { sl: Some(sl), tp: Some(tp), volume: None })
}
