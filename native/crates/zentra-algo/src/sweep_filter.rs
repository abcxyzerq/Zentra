//! Filtering, ranking and grouping the runs of a multi-symbol, multi-timeframe or input sweep.

use std::collections::{HashMap, HashSet};

use crate::sweep::{RankBy, RunFigures, rank_runs};

pub trait FilterableRun {
    fn symbol(&self) -> &str;
    fn timeframe(&self) -> &str;
    fn figures(&self) -> &RunFigures;
}

#[derive(Debug, Clone, PartialEq)]
pub struct SweepFilter {
    /// Empty: all.
    pub symbols: Vec<String>,
    pub timeframes: Vec<String>,
    pub min_trades: Option<u32>,
    pub max_trades: Option<u32>,
    pub min_profit_factor: Option<f64>,
    /// In percent.
    pub min_win_rate_pct: Option<f64>,
    pub max_drawdown: Option<f64>,
    pub profitable_only: bool,
    pub rank_by: RankBy,
    /// Most rows to show (0: all).
    pub limit: usize,
}

impl SweepFilter {
    pub fn new(rank_by: RankBy) -> Self {
        Self {
            symbols: Vec::new(),
            timeframes: Vec::new(),
            min_trades: None,
            max_trades: None,
            min_profit_factor: None,
            min_win_rate_pct: None,
            max_drawdown: None,
            profitable_only: false,
            rank_by,
            limit: 100,
        }
    }

    pub fn active(&self) -> usize {
        [
            !self.symbols.is_empty(),
            !self.timeframes.is_empty(),
            self.min_trades.is_some(),
            self.max_trades.is_some(),
            self.min_profit_factor.is_some(),
            self.min_win_rate_pct.is_some(),
            self.max_drawdown.is_some(),
            self.profitable_only,
        ]
        .into_iter()
        .filter(|&on| on)
        .count()
    }

    fn keeps<T: FilterableRun>(&self, run: &T) -> bool {
        let f = run.figures();
        let profit_factor = f.profit_factor.unwrap_or(if f.net > 0.0 && f.trades > 0 { f64::INFINITY } else { 0.0 });
        (self.symbols.is_empty() || self.symbols.iter().any(|s| s.eq_ignore_ascii_case(run.symbol())))
            && (self.timeframes.is_empty() || self.timeframes.iter().any(|t| t == run.timeframe()))
            && self.min_trades.is_none_or(|n| f.trades >= n)
            && self.max_trades.is_none_or(|n| f.trades <= n)
            && self.min_profit_factor.is_none_or(|n| profit_factor >= n)
            && self.min_win_rate_pct.is_none_or(|n| f.win_rate.map_or(-1.0, |w| w * 100.0) >= n)
            && self.max_drawdown.is_none_or(|n| f.max_drawdown <= n)
            && !(self.profitable_only && f.net <= 0.0)
    }
}

/// Every matching run, best first, and the rows to show.
pub fn filter_and_rank<T: FilterableRun + Clone>(runs: &[T], filter: &SweepFilter) -> (Vec<T>, Vec<T>) {
    let kept: Vec<T> = runs.iter().filter(|r| filter.keeps(*r)).cloned().collect();
    let matched = rank_runs(&kept, |r| r.figures(), filter.rank_by);
    let limit = if filter.limit > 0 { filter.limit } else { matched.len() };
    let visible = matched.iter().take(limit).cloned().collect();
    (matched, visible)
}

/// The top-ranked run of each symbol, in rank order.
pub fn best_per_symbol<T: FilterableRun + Clone>(ranked: &[T]) -> Vec<T> {
    let mut seen = HashSet::new();
    ranked.iter().filter(|r| seen.insert(r.symbol().to_uppercase())).cloned().collect()
}

/// The top-ranked run of each (upper-case symbol, timeframe) cell.
pub fn symbol_timeframe_matrix<T: FilterableRun + Clone>(ranked: &[T], symbols: &[&str], timeframes: &[&str]) -> HashMap<(String, String), T> {
    let mut map = HashMap::new();
    for r in ranked {
        if symbols.iter().any(|s| s.eq_ignore_ascii_case(r.symbol())) && timeframes.contains(&r.timeframe()) {
            map.entry((r.symbol().to_uppercase(), r.timeframe().to_string())).or_insert_with(|| r.clone());
        }
    }
    map
}
