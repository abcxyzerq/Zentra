//! The out-of-sample check: a sweep ranks on the earlier part of the range and scores on the
//! held-back rest; these rules mark combinations whose in-sample result did not carry over.

use serde::{Deserialize, Serialize};

use crate::script::js_round;
use crate::sweep::{RunFigures, Split, SweepAxis, axis_length};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverfitRules {
    pub min_trades: u32,
    pub min_oos_pf: f64,
    /// Lowest share of its in-sample pace a combination keeps out of sample.
    pub min_keep: f64,
    /// A lone peak: the neighbors' median in-sample net is under this share of its own.
    pub min_neighbor: f64,
    /// Cut lone peaks instead of only flagging them.
    pub cut_peaks: bool,
}

impl Default for OverfitRules {
    fn default() -> Self {
        Self { min_trades: 40, min_oos_pf: 1.0, min_keep: 0.5, min_neighbor: 0.5, cut_peaks: false }
    }
}

/// Numbers per combination in a sweep's split figures, and their offsets.
pub const SPLIT_STRIDE: usize = 4;
pub const IS_NET: usize = 0;
pub const IS_TRADES: usize = 1;
pub const OOS_NET: usize = 2;
pub const OOS_PF: usize = 3;

/// Why a combination is cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Cut {
    Few,
    IsLoss,
    OosLoss,
    Fades,
    Peak,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitCheck {
    /// The first rule the combination fails.
    pub cut: Option<Cut>,
    /// Out-of-sample pace over in-sample pace.
    pub keep: Option<f64>,
    pub peak: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Spans {
    pub is: f64,
    pub oos: f64,
}

/// The time that holds back the last `oos_share` of `[from, to]`.
pub fn split_time(from: i64, to: i64, oos_share: f64) -> i64 {
    js_round(to as f64 - (to - from) as f64 * oos_share) as i64
}

/// Endless without a losing trade when the trades made money, 0 without trades.
pub fn profit_factor_of(f: &RunFigures) -> f64 {
    f.profit_factor.unwrap_or(if f.net > 0.0 { f64::INFINITY } else { 0.0 })
}

pub fn keep_ratio(split: &Split, is_span: f64, oos_span: f64) -> Option<f64> {
    (split.is.net > 0.0 && is_span > 0.0 && oos_span > 0.0).then(|| split.oos.net / oos_span / (split.is.net / is_span))
}

/// The first rule a combination fails; lone peaks are left to [`check_run`].
pub fn cut_of(split: &Split, keep: Option<f64>, rules: &OverfitRules) -> Option<Cut> {
    if split.is.trades < rules.min_trades {
        Some(Cut::Few)
    } else if !(split.is.net > 0.0) {
        Some(Cut::IsLoss)
    } else if profit_factor_of(&split.oos) < rules.min_oos_pf {
        Some(Cut::OosLoss)
    } else if keep.is_some_and(|k| k < rules.min_keep) {
        Some(Cut::Fades)
    } else {
        None
    }
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    match values.len() {
        0 => None,
        n if n % 2 == 1 => Some(values[mid]),
        _ => Some((values[mid - 1] + values[mid]) / 2.0),
    }
}

/// The median in-sample net of the combinations one step from `index` on one axis. `nets[j *
/// stride]` is combination `j`'s net, the last axis changing fastest.
pub fn neighbor_median(nets: &[f64], axes: &[SweepAxis], index: usize, stride: usize) -> Option<f64> {
    let mut values = Vec::new();
    let mut step = 1usize;
    for axis in axes.iter().rev() {
        let len = axis_length(axis);
        if !len.is_finite() || len <= 0.0 {
            continue;
        }
        let len = len as usize;
        let pos = index / step % len;
        let at = |j: usize| nets.get(j * stride).copied().filter(|v| v.is_finite());
        if pos > 0 {
            values.extend(at(index - step));
        }
        if pos < len - 1 {
            values.extend(at(index + step));
        }
        step = step.saturating_mul(len);
    }
    median(values)
}

pub fn check_run(split: &Split, spans: Spans, neighbors: Option<f64>, rules: &OverfitRules) -> SplitCheck {
    let keep = keep_ratio(split, spans.is, spans.oos);
    let peak = split.is.net > 0.0 && neighbors.is_some_and(|n| n < split.is.net * rules.min_neighbor);
    let cut = cut_of(split, keep, rules).or((peak && rules.cut_peaks).then_some(Cut::Peak));
    SplitCheck { cut, keep, peak }
}

/// Check the combination at `index` of a sweep's split figures; `None` when it did not run.
pub fn check_combo(stats: &[f64], axes: &[SweepAxis], index: usize, spans: Spans, rules: &OverfitRules) -> Option<SplitCheck> {
    let c = stats.get(index * SPLIT_STRIDE..(index + 1) * SPLIT_STRIDE)?;
    if !c[IS_NET].is_finite() {
        return None;
    }
    let seg = |net, trades: f64, profit_factor| Box::new(RunFigures { net, trades: trades as u32, profit_factor, ..RunFigures::default() });
    let split = Split { is: seg(c[IS_NET], c[IS_TRADES], None), oos: seg(c[OOS_NET], 0.0, Some(c[OOS_PF])) };
    Some(check_run(&split, spans, neighbor_median(stats, axes, index, SPLIT_STRIDE), rules))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cuts {
    pub few: usize,
    pub is_loss: usize,
    pub oos_loss: usize,
    pub fades: usize,
    pub peak: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SplitSummary {
    pub combos: usize,
    pub holds: usize,
    pub profitable_oos: usize,
    pub median_oos: Option<f64>,
    pub cuts: Cuts,
    /// Lone peaks that were only flagged.
    pub flagged: usize,
}

pub fn summarize_split(stats: &[f64], axes: &[SweepAxis], spans: Spans, rules: &OverfitRules) -> SplitSummary {
    let mut out = SplitSummary::default();
    let mut oos = Vec::new();
    for i in 0..stats.len() / SPLIT_STRIDE {
        let Some(c) = check_combo(stats, axes, i, spans, rules) else { continue };
        out.combos += 1;
        let net = stats[i * SPLIT_STRIDE + OOS_NET];
        oos.push(net);
        if net > 0.0 {
            out.profitable_oos += 1;
        }
        match c.cut {
            Some(Cut::Few) => out.cuts.few += 1,
            Some(Cut::IsLoss) => out.cuts.is_loss += 1,
            Some(Cut::OosLoss) => out.cuts.oos_loss += 1,
            Some(Cut::Fades) => out.cuts.fades += 1,
            Some(Cut::Peak) => out.cuts.peak += 1,
            None => {
                out.holds += 1;
                out.flagged += usize::from(c.peak);
            }
        }
    }
    out.median_oos = median(oos);
    out
}
