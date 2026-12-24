//! Testing a strategy over several inputs at once. Combinations are decoded from their index, so a
//! large grid is never built in memory, and only the best runs of each ranking are kept.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::script::{InputSpec, InputType, Inputs, js_round};

/// Top runs retained per ranking metric (at most four times as many unique runs).
pub const TOP_K_PER_METRIC: usize = 100;
/// Hard upper bound for sweeps an agent starts.
pub const MAX_SWEEP_COMBINATIONS: usize = 100_000;
/// Soft warning threshold in the interface.
pub const WARN_RUNS: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SweepRange {
    pub from: f64,
    pub to: f64,
    pub step: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SweepAxis {
    Range { key: String, range: SweepRange, int: bool },
    Choices { key: String, values: Vec<Value> },
}

impl SweepAxis {
    pub fn range(key: &str, from: f64, to: f64, step: f64, int: bool) -> Self {
        Self::Range { key: key.into(), range: SweepRange { from, to, step }, int }
    }

    pub fn choices(key: &str, values: Vec<Value>) -> Self {
        Self::Choices { key: key.into(), values }
    }

    pub fn key(&self) -> &str {
        match self {
            Self::Range { key, .. } | Self::Choices { key, .. } => key,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RankBy {
    #[default]
    Net,
    ProfitFactor,
    WinRate,
    Drawdown,
}

impl RankBy {
    pub const ALL: [(RankBy, &'static str); 4] =
        [(RankBy::Net, "Net P&L"), (RankBy::ProfitFactor, "Profit factor"), (RankBy::WinRate, "Win rate"), (RankBy::Drawdown, "Max drawdown")];
}

/// The figures a run is ranked by.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunFigures {
    pub net: f64,
    /// `None` without a losing trade.
    pub profit_factor: Option<f64>,
    /// A share from 0 to 1; `None` without closed trades.
    pub win_rate: Option<f64>,
    pub max_drawdown: f64,
    pub trades: u32,
    /// The same figures before and after the out-of-sample split.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split: Option<Split>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Split {
    pub is: Box<RunFigures>,
    pub oos: Box<RunFigures>,
}

impl RunFigures {
    /// In-sample only when the run holds trades back for the out-of-sample check.
    pub fn ranked(&self) -> &RunFigures {
        self.split.as_ref().map_or(self, |s| &s.is)
    }
}

pub fn is_numeric_sweepable(s: &InputSpec) -> bool {
    matches!(s.kind, InputType::Int | InputType::Float)
}

pub fn is_choice_sweepable(s: &InputSpec) -> bool {
    s.kind == InputType::Bool || (s.kind == InputType::String && s.options.as_ref().is_some_and(|o| o.len() > 1))
}

pub fn sweepable(s: &InputSpec) -> bool {
    is_numeric_sweepable(s) || is_choice_sweepable(s)
}

/// The discrete values a choice input can take.
pub fn choice_options(s: &InputSpec) -> Vec<Value> {
    match (s.kind, &s.options) {
        (InputType::Bool, _) => vec![true.into(), false.into()],
        (InputType::String, Some(options)) => options.iter().map(|o| o.clone().into()).collect(),
        _ => Vec::new(),
    }
}

struct Range {
    lo: f64,
    step: f64,
    count: f64,
    /// Every integer from here on, for an int input stepping by under one.
    first_int: Option<f64>,
}

const MAX_SAFE: f64 = 9_007_199_254_740_991.0;

fn range_spec(r: &SweepRange, int: bool) -> Range {
    let none = Range { lo: 0.0, step: 1.0, count: 0.0, first_int: None };
    if ![r.from, r.to, r.step].iter().all(|v| v.is_finite()) || !(r.step > 0.0) {
        return none;
    }
    let (lo, hi) = if r.from <= r.to { (r.from, r.to) } else { (r.to, r.from) };
    // The small epsilon keeps `to` in when float steps add up a hair past it.
    let last = ((hi - lo + r.step * 1e-9) / r.step).floor();
    if last < 0.0 {
        return none;
    }
    if !last.is_finite() || last >= MAX_SAFE {
        return Range { lo, step: r.step, count: f64::INFINITY, first_int: None };
    }
    if int && r.step < 1.0 {
        let first = js_round(lo);
        let count = (js_round(lo + last * r.step) - first + 1.0).max(0.0);
        return Range { lo, step: r.step, count, first_int: Some(first) };
    }
    Range { lo, step: r.step, count: last + 1.0, first_int: None }
}

/// Number of distinct values on one axis (infinite for an absurd range).
pub fn axis_length(axis: &SweepAxis) -> f64 {
    match axis {
        SweepAxis::Choices { values, .. } => values.len() as f64,
        SweepAxis::Range { range, int, .. } => range_spec(range, *int).count,
    }
}

fn number(v: f64, int: bool) -> Value {
    if int && v.abs() <= MAX_SAFE { (v as i64).into() } else { v.into() }
}

/// The `index`-th value on one axis; `index` is below [`axis_length`].
pub fn axis_value_at(axis: &SweepAxis, index: u64) -> Value {
    match axis {
        SweepAxis::Choices { values, .. } => values.get(index as usize).cloned().unwrap_or(Value::Null),
        SweepAxis::Range { range, int, .. } => {
            let spec = range_spec(range, *int);
            if let Some(first) = spec.first_int {
                return number(first + index as f64, true);
            }
            let v = spec.lo + index as f64 * spec.step;
            if *int {
                number(js_round(v), true)
            } else {
                // Twelve significant digits hide the float error of the steps.
                number(format!("{v:.11e}").parse().unwrap_or(v), false)
            }
        }
    }
}

/// Total combinations across `axes` (1 when no axis is active).
pub fn sweep_count(axes: &[SweepAxis]) -> f64 {
    axes.iter().map(axis_length).filter(|&n| n > 0.0).product()
}

/// The `index`-th combination over `base`; the first axis changes slowest.
pub fn combination_at(base: &Inputs, axes: &[SweepAxis], index: u64) -> Inputs {
    let mut out = base.clone();
    let mut rem = index;
    for axis in axes.iter().rev() {
        let len = axis_length(axis);
        if !len.is_finite() || len <= 0.0 {
            continue;
        }
        let len = len as u64;
        out.insert(axis.key().into(), axis_value_at(axis, rem % len));
        rem /= len;
    }
    out
}

/// The values of a range, both ends included; empty when invalid or endless.
pub fn range_values(range: SweepRange, int: bool) -> Vec<f64> {
    let count = range_spec(&range, int).count;
    // shortcut: a list of over a million values is refused; sweeps decode by index instead.
    if !(count > 0.0 && count <= 1e6) {
        return Vec::new();
    }
    let axis = SweepAxis::Range { key: String::new(), range, int };
    (0..count as u64).filter_map(|i| axis_value_at(&axis, i).as_f64()).collect()
}

/// Every combination of the swept values over `base`, the first swept input changing slowest.
pub fn combinations(base: &Inputs, swept: &[(&str, Vec<Value>)]) -> Vec<Inputs> {
    let mut out = vec![base.clone()];
    for (key, values) in swept.iter().filter(|s| !s.1.is_empty()) {
        out = out
            .iter()
            .flat_map(|combo| {
                values.iter().map(|v| {
                    let mut next = combo.clone();
                    next.insert((*key).into(), v.clone());
                    next
                })
            })
            .collect();
    }
    out
}

/// How many runs the value lists make (1 with none).
pub fn run_count(lengths: &[usize]) -> usize {
    lengths.iter().fold(1, |n, &l| n.saturating_mul(l.max(1)))
}

/// Higher is better.
fn score(f: &RunFigures, by: RankBy) -> f64 {
    match by {
        RankBy::Net => f.net,
        RankBy::Drawdown => -f.max_drawdown,
        RankBy::WinRate => f.win_rate.unwrap_or(f64::NEG_INFINITY),
        // No losing trade: endless when it made money, worst without trades.
        RankBy::ProfitFactor => f.profit_factor.unwrap_or(if f.net > 0.0 { f64::INFINITY } else { f64::NEG_INFINITY }),
    }
}

/// `Less` when `a` ranks before `b`, the net P&L breaking ties.
fn compare(a: &RunFigures, b: &RunFigures, by: RankBy) -> Ordering {
    let (a, b) = (a.ranked(), b.ranked());
    let cmp = |x: f64, y: f64| y.partial_cmp(&x).unwrap_or(Ordering::Equal);
    cmp(score(a, by), score(b, by)).then_with(|| cmp(a.net, b.net))
}

/// The runs, best first; equal scores fall to the higher net P&L, then the earlier run.
pub fn rank_runs<T: Clone>(runs: &[T], figures: impl Fn(&T) -> &RunFigures, by: RankBy) -> Vec<T> {
    let mut out = runs.to_vec();
    out.sort_by(|a, b| compare(figures(a), figures(b), by));
    out
}

/// The best `k` runs of all four rankings, however many runs are added.
pub struct TopK<T> {
    k: usize,
    seq: u64,
    buckets: [Vec<(u64, RunFigures, T)>; 4],
}

impl<T: Clone> TopK<T> {
    pub fn new(k: usize) -> Self {
        Self { k, seq: 0, buckets: Default::default() }
    }

    pub fn add(&mut self, run: T, figures: &RunFigures) {
        let seq = self.seq;
        self.seq += 1;
        for ((by, _), list) in RankBy::ALL.into_iter().zip(&mut self.buckets) {
            // Equal entries stay ahead of the newcomer: it ran later.
            let at = list.partition_point(|e| compare(&e.1, figures, by) != Ordering::Greater);
            if at < self.k {
                list.insert(at, (seq, figures.clone(), run.clone()));
                list.truncate(self.k);
            }
        }
    }

    /// The union of the four, in the order the runs were added.
    pub fn results(self) -> Vec<T> {
        let mut seen = BTreeMap::new();
        for (seq, _, run) in self.buckets.into_iter().flatten() {
            seen.insert(seq, run);
        }
        seen.into_values().collect()
    }
}

pub fn retain_top_runs<T: Clone>(runs: &[T], figures: impl Fn(&T) -> &RunFigures, k: usize) -> Vec<T> {
    if runs.len() <= k {
        return runs.to_vec();
    }
    let mut top = TopK::new(k);
    for run in runs {
        top.add(run.clone(), figures(run));
    }
    top.results()
}
