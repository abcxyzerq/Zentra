//! Monte Carlo over closed trades: resampling (with replacement) and shuffling (without), with
//! open drawdown from each trade's worst unrealized loss. Seeded, so results stay stable.

use serde::Serialize;

use crate::script::js_round;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    Resample,
    Shuffle,
}

/// One closed trade: its result and its worst unrealized loss.
#[derive(Debug, Clone, Copy)]
pub struct McTrade {
    pub net: f64,
    pub mae: f64,
}

#[derive(Debug, Clone)]
pub struct MonteCarloOptions {
    pub capital: f64,
    pub method: Method,
    pub runs: f64,
    /// Multiple of the actual open drawdown for the exceedance probability.
    pub dd_multiplier: f64,
    /// Capital share lost that counts as ruin.
    pub ruin_fraction: f64,
    pub seed: Option<u32>,
    /// Paths kept for display.
    pub sample_paths: usize,
}

impl MonteCarloOptions {
    pub fn new(capital: f64, method: Method) -> Self {
        Self { capital, method, runs: 1000.0, dd_multiplier: 2.0, ruin_fraction: 0.5, seed: None, sample_paths: 40 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulatedPath {
    pub run_no: usize,
    pub curve: Vec<f64>,
    pub final_net: f64,
    pub peak: f64,
    pub max_dd: f64,
    pub max_dd_pct: f64,
    pub max_loss_streak: u32,
    pub win_rate: f64,
    pub rank_from_top: usize,
    pub total_runs: usize,
    pub pct_rank: u32,
    pub tag: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bin {
    pub min: f64,
    pub max: f64,
    pub count: usize,
    pub cumulative_pct: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Distribution {
    pub bins: Vec<Bin>,
    pub p5: f64,
    pub actual: f64,
    pub p95: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct StreakRow {
    pub actual: f64,
    pub median: f64,
    pub p95: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Percentiles {
    pub p5: Vec<f64>,
    pub p25: Vec<f64>,
    pub p50: Vec<f64>,
    pub p75: Vec<f64>,
    pub p95: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonteCarloResult {
    pub runs: usize,
    pub trade_count: usize,
    pub method: Method,
    pub dd_multiplier: f64,
    pub prob_of_profit: f64,
    pub median_outcome: f64,
    pub median_outcome_pct: f64,
    pub p95_drawdown: f64,
    pub p99_drawdown: f64,
    pub p95_drawdown_pct: f64,
    pub p99_drawdown_pct: f64,
    pub risk_of_ruin: f64,
    pub dd_threshold: f64,
    pub dd_threshold_pct: f64,
    pub prob_drawdown_exceeds: f64,
    pub p95_max_loss_streak: f64,
    pub actual_open_max_dd: f64,
    pub actual_open_max_dd_pct: f64,
    pub actual_curve: Vec<f64>,
    pub percentiles: Percentiles,
    pub sampled_paths: Vec<SimulatedPath>,
    pub outcome_dist: Distribution,
    pub drawdown_dist: Distribution,
    pub longest_loss_streak: StreakRow,
    pub max_dd_duration: StreakRow,
    pub recovery_duration: StreakRow,
}

impl MonteCarloResult {
    pub(crate) fn empty(runs: usize, method: Method, dd_multiplier: f64) -> Self {
        Self {
            runs,
            trade_count: 0,
            method,
            dd_multiplier,
            prob_of_profit: 0.0,
            median_outcome: 0.0,
            median_outcome_pct: 0.0,
            p95_drawdown: 0.0,
            p99_drawdown: 0.0,
            p95_drawdown_pct: 0.0,
            p99_drawdown_pct: 0.0,
            risk_of_ruin: 0.0,
            dd_threshold: 0.0,
            dd_threshold_pct: 0.0,
            prob_drawdown_exceeds: 0.0,
            p95_max_loss_streak: 0.0,
            actual_open_max_dd: 0.0,
            actual_open_max_dd_pct: 0.0,
            actual_curve: Vec::new(),
            percentiles: Percentiles::default(),
            sampled_paths: Vec::new(),
            outcome_dist: Distribution::default(),
            drawdown_dist: Distribution::default(),
            longest_loss_streak: StreakRow::default(),
            max_dd_duration: StreakRow::default(),
            recovery_duration: StreakRow::default(),
        }
    }
}

/// The mulberry32 generator, in [0, 1).
pub(crate) fn mulberry32(seed: u32) -> impl FnMut() -> f64 {
    let mut a = seed;
    move || {
        a = a.wrapping_add(0x6d2b_79f5);
        let mut t = (a ^ (a >> 15)).wrapping_mul(a | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

pub(crate) fn quantile(sorted: &[f64], q: f64) -> f64 {
    let Some(last) = sorted.len().checked_sub(1) else { return 0.0 };
    let pos = (q * last as f64).min(last as f64).max(0.0);
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64)
}

pub(crate) fn sorted(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v
}

/// Pointwise percentiles across curves of `steps` points.
pub(crate) fn percentiles<'a>(curves: impl Iterator<Item = &'a [f64]> + Clone, steps: usize) -> Percentiles {
    let mut out = Percentiles::default();
    let mut col = Vec::new();
    for i in 0..steps {
        col.clear();
        col.extend(curves.clone().map(|c| c[i]));
        col.sort_by(f64::total_cmp);
        out.p5.push(quantile(&col, 0.05));
        out.p25.push(quantile(&col, 0.25));
        out.p50.push(quantile(&col, 0.5));
        out.p75.push(quantile(&col, 0.75));
        out.p95.push(quantile(&col, 0.95));
    }
    out
}

/// The tag, percent rank and index in `total` sorted paths of the `k`-th of `count` shown.
pub(crate) fn path_rank(k: usize, count: usize, total: usize) -> (usize, u32, String) {
    let idx = if count == 1 { 0 } else { (k as f64 / (count - 1) as f64 * (total - 1) as f64).floor() as usize };
    let pct = if total == 1 { 50 } else { js_round(idx as f64 / (total - 1) as f64 * 100.0) as u32 };
    let tag = if k + 1 == count { "Best".into() } else if k == 0 { "Worst".into() } else { format!("P{pct}") };
    (idx, pct, tag)
}

pub(crate) fn histogram(values: &[f64], actual: f64) -> Distribution {
    const BINS: usize = 24;
    if values.is_empty() {
        return Distribution { actual, ..Distribution::default() };
    }
    let s = sorted(values.to_vec());
    let (p5, p95) = (quantile(&s, 0.05), quantile(&s, 0.95));
    let (lo, hi) = (s[0].min(actual), s[s.len() - 1].max(actual));
    let span = hi - lo;
    if span <= 1e-9 {
        return Distribution { bins: vec![Bin { min: lo, max: lo, count: values.len(), cumulative_pct: 100.0 }], p5, actual, p95 };
    }
    let width = span / BINS as f64;
    let mut counts = [0usize; BINS];
    for v in values {
        counts[(((v - lo) / width).floor().max(0.0) as usize).min(BINS - 1)] += 1;
    }
    let mut acc = 0;
    let bins = counts
        .iter()
        .enumerate()
        .map(|(i, &count)| {
            acc += count;
            Bin { min: lo + i as f64 * width, max: lo + (i + 1) as f64 * width, count, cumulative_pct: acc as f64 / values.len() as f64 * 100.0 }
        })
        .collect();
    Distribution { bins, p5, actual, p95 }
}

struct Sequence {
    curve: Vec<f64>,
    final_net: f64,
    peak: f64,
    max_dd: f64,
    max_dd_pct: f64,
    max_loss_streak: u32,
    max_dd_duration: f64,
    recovery_duration: f64,
    win_rate: f64,
}

fn evaluate(seq: &[McTrade], capital: f64, record: bool) -> Sequence {
    let n = seq.len();
    let mut curve = Vec::with_capacity(if record { n } else { 0 });
    let (mut acc, mut peak, mut max_dd, mut max_dd_pct, mut max_dd_peak_val) = (0.0, 0.0, 0.0, 0.0, 0.0);
    // Indices are signed: a peak before the first trade is -1.
    let (mut peak_index, mut dd_peak, mut dd_trough) = (-1i64, -1i64, -1i64);
    let (mut streak, mut max_loss_streak, mut wins) = (0, 0, 0usize);
    for (i, &McTrade { net, mae }) in seq.iter().enumerate() {
        if net > 0.0 {
            wins += 1;
            streak = 0;
        } else if net < 0.0 {
            streak += 1;
            max_loss_streak = max_loss_streak.max(streak);
        }
        let mut fall = |dd: f64, peak: f64, peak_index: i64| {
            if dd > max_dd {
                max_dd = dd;
                max_dd_pct = if capital + peak > 0.0 { dd / (capital + peak) } else { 0.0 };
                dd_peak = peak_index;
                dd_trough = i as i64;
                max_dd_peak_val = peak;
            }
        };
        // Open drawdown counts each trade's worst unrealized loss from the running peak.
        fall(peak - (acc + mae.min(0.0)), peak, peak_index);
        acc += net;
        if record {
            curve.push(acc);
        }
        if acc > peak {
            peak = acc;
            peak_index = i as i64;
        }
        fall(peak - acc, peak, peak_index);
    }
    let max_dd_duration = if dd_trough >= 0 { (dd_trough - dd_peak).max(0) as f64 } else { 0.0 };
    let mut recovery_duration = 0.0;
    if dd_trough >= 0 && max_dd > 0.0 {
        let mut running = 0.0;
        let recovered = seq.iter().enumerate().find_map(|(i, t)| {
            running += t.net;
            (i as i64 > dd_trough && running >= max_dd_peak_val).then_some(i as i64)
        });
        recovery_duration = (recovered.unwrap_or(n as i64 - 1) - dd_trough) as f64;
    }
    Sequence {
        curve,
        final_net: acc,
        peak,
        max_dd,
        max_dd_pct,
        max_loss_streak,
        max_dd_duration,
        recovery_duration,
        win_rate: if n > 0 { wins as f64 / n as f64 * 100.0 } else { 0.0 },
    }
}

// `max`/`min` turn a NaN option into a bound, which `clamp` would keep.
#[allow(clippy::manual_clamp)]
pub fn run_monte_carlo(trades: &[McTrade], opts: &MonteCarloOptions) -> MonteCarloResult {
    let n = trades.len();
    let capital = if opts.capital == 0.0 || opts.capital.is_nan() { 100_000.0 } else { opts.capital }.max(1.0);
    let runs = js_round(opts.runs).min(5000.0).max(50.0) as usize;
    let dd_multiplier = opts.dd_multiplier.max(0.25);
    let ruin_fraction = opts.ruin_fraction.min(1.0).max(0.05);
    let sample_count = opts.sample_paths.min(runs).max(5);
    let items: Vec<McTrade> = trades.iter().map(|t| McTrade { net: t.net, mae: t.mae.min(0.0) }).collect();
    let mut out = MonteCarloResult::empty(runs, opts.method, dd_multiplier);
    if n == 0 {
        return out;
    }

    let actual = evaluate(&items, capital, true);
    let mut rand = mulberry32(opts.seed.unwrap_or(if opts.method == Method::Shuffle { 0x51a7f3 } else { 0x1337_c0de }));
    let mut seq = items.clone();
    let (mut finals, mut dds, mut dd_pcts) = (Vec::with_capacity(runs), Vec::with_capacity(runs), Vec::with_capacity(runs));
    let (mut streaks, mut dd_durations, mut recoveries) = (Vec::with_capacity(runs), Vec::with_capacity(runs), Vec::with_capacity(runs));
    // Compact curves for the percentile bands and sampled paths.
    let keep = runs.min(400);
    let mut kept: Vec<(usize, Sequence)> = Vec::with_capacity(keep);
    let (mut profitable, mut ruined, mut exceeded) = (0usize, 0usize, 0usize);
    let dd_threshold = actual.max_dd * dd_multiplier;
    let ruin_threshold = capital * ruin_fraction;

    for r in 0..runs {
        match opts.method {
            Method::Shuffle => {
                seq.copy_from_slice(&items);
                for i in (1..n).rev() {
                    let j = (rand() * (i + 1) as f64).floor() as usize;
                    seq.swap(i, j);
                }
            }
            Method::Resample => {
                for slot in &mut seq {
                    *slot = items[(rand() * n as f64).floor() as usize];
                }
            }
        }
        let st = evaluate(&seq, capital, r < keep);
        finals.push(st.final_net);
        dds.push(st.max_dd);
        dd_pcts.push(st.max_dd_pct);
        streaks.push(f64::from(st.max_loss_streak));
        dd_durations.push(st.max_dd_duration);
        recoveries.push(st.recovery_duration);
        profitable += usize::from(st.final_net > 0.0);
        ruined += usize::from(st.max_dd >= ruin_threshold);
        exceeded += usize::from(dd_threshold > 0.0 && st.max_dd >= dd_threshold);
        if r < keep {
            kept.push((r + 1, st));
        }
    }

    out.percentiles = percentiles(kept.iter().map(|k| k.1.curve.as_slice()), n);
    out.outcome_dist = histogram(&finals, actual.final_net);
    out.drawdown_dist = histogram(&dds, actual.max_dd);
    // A stratified sample of runs from worst to best.
    kept.sort_by(|a, b| a.1.final_net.total_cmp(&b.1.final_net));
    let total = kept.len();
    let count = sample_count.min(total);
    out.sampled_paths = (0..count)
        .map(|k| {
            let (idx, pct_rank, tag) = path_rank(k, count, total);
            let (run_no, s) = &kept[idx];
            SimulatedPath {
                run_no: *run_no,
                curve: s.curve.clone(),
                final_net: s.final_net,
                peak: s.peak,
                max_dd: s.max_dd,
                max_dd_pct: s.max_dd_pct,
                max_loss_streak: s.max_loss_streak,
                win_rate: s.win_rate,
                rank_from_top: total - idx,
                total_runs: total,
                pct_rank,
                tag,
            }
        })
        .collect();

    let (finals, dds, dd_pcts) = (sorted(finals), sorted(dds), sorted(dd_pcts));
    let (streaks, dd_durations, recoveries) = (sorted(streaks), sorted(dd_durations), sorted(recoveries));
    let row = |actual: f64, s: &[f64]| StreakRow { actual, median: js_round(quantile(s, 0.5)), p95: js_round(quantile(s, 0.95)) };
    let pct = |count: usize| count as f64 / runs as f64 * 100.0;
    out.trade_count = n;
    out.prob_of_profit = pct(profitable);
    out.median_outcome = quantile(&finals, 0.5);
    out.median_outcome_pct = out.median_outcome / capital * 100.0;
    out.p95_drawdown = quantile(&dds, 0.95);
    out.p99_drawdown = quantile(&dds, 0.99);
    out.p95_drawdown_pct = quantile(&dd_pcts, 0.95) * 100.0;
    out.p99_drawdown_pct = quantile(&dd_pcts, 0.99) * 100.0;
    out.risk_of_ruin = pct(ruined);
    out.dd_threshold = dd_threshold;
    out.dd_threshold_pct = actual.max_dd_pct * dd_multiplier * 100.0;
    out.prob_drawdown_exceeds = pct(exceeded);
    out.p95_max_loss_streak = js_round(quantile(&streaks, 0.95));
    out.actual_open_max_dd = actual.max_dd;
    out.actual_open_max_dd_pct = actual.max_dd_pct * 100.0;
    out.longest_loss_streak = row(f64::from(actual.max_loss_streak), &streaks);
    out.max_dd_duration = row(actual.max_dd_duration, &dd_durations);
    out.recovery_duration = row(actual.recovery_duration, &recoveries);
    out.actual_curve = actual.curve;
    out
}
