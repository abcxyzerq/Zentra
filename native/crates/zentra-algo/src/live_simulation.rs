//! Accumulates streamed sweep outcomes and thinned equity curves into Monte Carlo snapshots while
//! the sweep runs. The stored sample is bounded and stands for every run so far.

use crate::monte_carlo::{Method, MonteCarloResult, SimulatedPath, StreakRow, histogram, mulberry32, path_rank, percentiles, quantile, sorted};
use crate::script::js_round;

pub const LIVE_CURVE_STEPS: usize = 60;
const MAX_OUTCOMES: usize = 4000;
const MAX_CURVES: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveOutcome {
    pub net: f64,
    pub max_drawdown: f64,
    pub trades: u32,
    pub win_rate: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveCurve {
    pub net: f64,
    pub max_drawdown: f64,
    /// In percent.
    pub win_rate: f64,
    /// Net P&L at [`LIVE_CURVE_STEPS`] points.
    pub points: Vec<f64>,
    pub max_loss_streak: u32,
}

#[derive(Debug, Clone, Default)]
pub struct LiveBatch {
    pub outcomes: Vec<LiveOutcome>,
    pub curves: Vec<LiveCurve>,
}

/// Raw equity values minus the starting balance, at `steps` evenly spaced points.
pub fn resample_net_curve(equity: &[f64], start: f64, steps: usize) -> Vec<f64> {
    if equity.len() < 2 {
        return vec![equity.first().map_or(0.0, |e| e - start); steps];
    }
    let last = equity.len() - 1;
    (0..steps)
        .map(|i| {
            let idx = js_round(i as f64 / (steps - 1).max(1) as f64 * last as f64) as usize;
            equity[idx.min(last)] - start
        })
        .collect()
}

pub struct LiveSimulation {
    pub count: usize,
    pub dirty: bool,
    curve_count: usize,
    random: Box<dyn FnMut() -> f64 + Send>,
    outcomes: Vec<LiveOutcome>,
    curves: Vec<(usize, LiveCurve)>,
}

impl Default for LiveSimulation {
    fn default() -> Self {
        // Seeded so the same sweep samples the same runs.
        Self { count: 0, dirty: false, curve_count: 0, random: Box::new(mulberry32(0x9e37_79b9)), outcomes: Vec::new(), curves: Vec::new() }
    }
}

impl LiveSimulation {
    /// Reservoir slot for the `seen`-th item of a sample of `size`.
    fn slot(&mut self, seen: usize, size: usize) -> Option<usize> {
        let j = ((self.random)() * seen as f64).floor() as usize;
        (j < size).then_some(j)
    }

    pub fn add(&mut self, batch: LiveBatch) {
        self.dirty |= !batch.outcomes.is_empty() || !batch.curves.is_empty();
        for o in batch.outcomes {
            self.count += 1;
            if self.outcomes.len() < MAX_OUTCOMES {
                self.outcomes.push(o);
            } else if let Some(slot) = self.slot(self.count, MAX_OUTCOMES) {
                // Markets run one after another: overwriting in turn would keep only the latest.
                self.outcomes[slot] = o;
            }
        }
        for sample in batch.curves {
            if sample.points.len() != LIVE_CURVE_STEPS {
                continue;
            }
            let run_no = self.count.max(1);
            self.curve_count += 1;
            if self.curves.len() < MAX_CURVES {
                self.curves.push((run_no, sample));
                continue;
            }
            // Keep the best and worst curves; the rest is a sample of every curve so far.
            let (mut worst, mut best) = (0, 0);
            for i in 1..self.curves.len() {
                if self.curves[i].1.net < self.curves[worst].1.net {
                    worst = i;
                }
                if self.curves[i].1.net > self.curves[best].1.net {
                    best = i;
                }
            }
            let extreme = sample.net > self.curves[best].1.net || sample.net < self.curves[worst].1.net;
            let slot = if extreme { Some(((self.random)() * MAX_CURVES as f64).floor() as usize) } else { self.slot(self.curve_count, MAX_CURVES) };
            let Some(mut slot) = slot else { continue };
            if slot == worst || slot == best {
                if !extreme {
                    continue;
                }
                // A new extreme displaces a middle curve, never the other extreme.
                slot = (0..3).find(|&k| k != worst && k != best).unwrap_or(0);
            }
            self.curves[slot] = (run_no, sample);
        }
    }

    pub fn snapshot(&mut self, capital: f64, dd_multiplier: f64) -> MonteCarloResult {
        self.dirty = false;
        let cap = if capital == 0.0 || capital.is_nan() { 100_000.0 } else { capital }.max(1.0);
        let mult = if dd_multiplier == 0.0 || dd_multiplier.is_nan() { 2.0 } else { dd_multiplier }.max(0.25);
        let n = self.outcomes.len();
        let mut out = MonteCarloResult::empty(0, Method::Resample, mult);
        if n == 0 {
            return out;
        }
        let nets: Vec<f64> = self.outcomes.iter().map(|o| o.net).collect();
        let dds: Vec<f64> = self.outcomes.iter().map(|o| o.max_drawdown).collect();
        let (sorted_nets, sorted_dds) = (sorted(nets.clone()), sorted(dds.clone()));
        let mut best = self.outcomes[0];
        for o in &self.outcomes {
            if o.net > best.net {
                best = *o;
            }
        }
        let threshold = best.max_drawdown * mult;
        let pct = |count: usize| count as f64 / n as f64 * 100.0;

        let mut curves: Vec<&(usize, LiveCurve)> = self.curves.iter().collect();
        curves.sort_by(|a, b| a.1.net.total_cmp(&b.1.net));
        let total = curves.len();
        let steps = if total > 0 { LIVE_CURVE_STEPS } else { 0 };
        out.percentiles = percentiles(curves.iter().map(|c| c.1.points.as_slice()), steps);
        let count = total.min(40);
        out.sampled_paths = (0..count)
            .map(|k| {
                let (idx, pct_rank, tag) = path_rank(k, count, total);
                let (run_no, s) = curves[idx];
                SimulatedPath {
                    run_no: *run_no,
                    curve: s.points.clone(),
                    final_net: s.net,
                    peak: s.points.iter().copied().fold(0.0, f64::max),
                    max_dd: s.max_drawdown,
                    max_dd_pct: s.max_drawdown / cap,
                    max_loss_streak: s.max_loss_streak,
                    win_rate: s.win_rate,
                    rank_from_top: total - idx,
                    total_runs: total,
                    pct_rank,
                    tag,
                }
            })
            .collect();
        let streaks = sorted(curves.iter().map(|c| f64::from(c.1.max_loss_streak)).collect());
        let p95_streak = js_round(quantile(&streaks, 0.95));

        out.runs = self.count;
        out.trade_count = steps;
        out.prob_of_profit = pct(self.outcomes.iter().filter(|o| o.net > 0.0).count());
        out.median_outcome = quantile(&sorted_nets, 0.5);
        out.median_outcome_pct = out.median_outcome / cap * 100.0;
        out.p95_drawdown = quantile(&sorted_dds, 0.95);
        out.p99_drawdown = quantile(&sorted_dds, 0.99);
        out.p95_drawdown_pct = out.p95_drawdown / cap * 100.0;
        out.p99_drawdown_pct = out.p99_drawdown / cap * 100.0;
        out.risk_of_ruin = pct(self.outcomes.iter().filter(|o| o.max_drawdown >= cap * 0.5).count());
        out.dd_threshold = threshold;
        out.dd_threshold_pct = threshold / cap * 100.0;
        out.prob_drawdown_exceeds = pct(self.outcomes.iter().filter(|o| threshold > 0.0 && o.max_drawdown >= threshold).count());
        out.p95_max_loss_streak = p95_streak;
        out.actual_open_max_dd = best.max_drawdown;
        out.actual_open_max_dd_pct = best.max_drawdown / cap * 100.0;
        out.actual_curve = curves.last().map_or_else(Vec::new, |c| c.1.points.clone());
        out.outcome_dist = histogram(&nets, best.net);
        out.drawdown_dist = histogram(&dds, best.max_drawdown);
        out.longest_loss_streak = StreakRow {
            actual: curves.last().map_or(0.0, |c| f64::from(c.1.max_loss_streak)),
            median: js_round(quantile(&streaks, 0.5)),
            p95: p95_streak,
        };
        out
    }
}
