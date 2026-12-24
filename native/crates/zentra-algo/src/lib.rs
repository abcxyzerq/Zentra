//! Strategies and their backtests: properties, the simulator, sweeps, checks, reports, exports and
//! the rules of the live runner. No script language, file, network or clock access.

#![forbid(unsafe_code)]
// Comparisons are negated on purpose: a NaN must fail the check.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

pub mod backtest;
pub mod compare;
pub mod export;
pub mod live_runner;
pub mod live_simulation;
pub mod monte_carlo;
pub mod oos;
pub mod pool;
pub mod properties;
pub mod reconcile;
pub mod report;
pub mod run_backtest;
pub mod script;
pub mod strategy_links;
pub mod sweep;
pub mod sweep_filter;
pub mod ta;
pub mod wire_route;
