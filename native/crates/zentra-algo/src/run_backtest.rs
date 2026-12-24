//! Loading a strategy's bars (warm-up included) and backtesting it. The caller fetches the bars.

use zentra_core::{Ohlcv, timeframe_to_ms};
use zentra_journal::time::Zone;
use zentra_trading::paper::{PaperSpec, civil_from_days};

use crate::backtest::{BacktestOptions, BacktestResult, run_backtest};
use crate::properties::{StrategyProps, strategy_props};
use crate::report::{BacktestReport, backtest_report};
use crate::script::{ComparisonBars, InputSpec, Inputs, PreparedBars, RunOptions, Script, comparison_keys, load_comparisons, run_prepared};

const DAY_MS: i64 = 86_400_000;
const WARM_UP_MS: i64 = 365 * DAY_MS;
const MIN_WARM_UP_BARS: i64 = 300;
const MAX_WARM_UP_BARS: i64 = 30_000;
/// Loaded bars are used again for this long when only the strategy or its properties change.
pub const BARS_FRESH_MS: i64 = 5 * 60_000;

/// Where to start loading bars of `step` ms so the script's averages are settled at `from`: a year,
/// within a bar cap that keeps the shortest timeframes fast.
pub fn warm_up_from(from: i64, step: i64) -> i64 {
    let step = step.max(1);
    let bars = ((WARM_UP_MS + step - 1) / step).clamp(MIN_WARM_UP_BARS, MAX_WARM_UP_BARS);
    from.saturating_sub(bars.saturating_mul(step)).max(0)
}

/// What a test reads when the terminal gives no details for a symbol.
pub fn fallback_spec(symbol: &str, bars: &[Ohlcv]) -> PaperSpec {
    let decimals = bars[bars.len().saturating_sub(50)..]
        .iter()
        .map(|b| format!("{}", b.close).split_once('.').map_or(0, |(_, d)| d.len()))
        .max()
        .unwrap_or(0)
        .min(8) as u32;
    let tick_size = 10f64.powi(-(decimals as i32));
    PaperSpec {
        symbol: symbol.into(),
        digits: decimals,
        tick_size,
        tick_value_profit: tick_size * 100_000.0,
        tick_value_loss: tick_size * 100_000.0,
        volume_min: 0.01,
        volume_max: 100.0,
        volume_step: 0.01,
        currency_profit: "USD".into(),
        spread: 0.0,
    }
}

#[derive(Debug, Clone)]
pub struct BarCache {
    key: String,
    at: i64,
    list: Vec<Ohlcv>,
    comparisons: Option<(String, ComparisonBars)>,
}

/// What to load. `symbol` is as the data provider serves it.
#[derive(Debug, Clone)]
pub struct LoadRequest<'a> {
    pub source: &'a str,
    pub symbol: &'a str,
    pub timeframe: &'a str,
    pub from: i64,
    pub to: i64,
    pub inputs: &'a Inputs,
    /// The wall clock, for the cache.
    pub now: i64,
}

#[derive(Debug, Clone)]
pub struct LoadedBars {
    /// From the warm-up start to `to`.
    pub loaded: Vec<Ohlcv>,
    /// How many fall in `from..=to`.
    pub traded: usize,
    pub comparisons: ComparisonBars,
}

fn day_parts(t: i64) -> (i64, u32, u32) {
    civil_from_days(t.div_euclid(DAY_MS))
}

fn short_date(t: i64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"];
    let (y, m, d) = day_parts(t);
    format!("{d} {} {y}", MONTHS[m as usize - 1])
}

fn calls_symbol_bars(source: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    source.match_indices("symbolBars").any(|(i, m)| !word(source[..i].chars().next_back()) && !word(source[i + m.len()..].chars().next()))
}

/// `fetch(symbol, from, to)` loads bars of the request's timeframe; `pair` names the chart
/// symbol's usual pair; `inputs_of` reads the script's inputs, only for a script that compares.
pub fn load_strategy_bars(
    req: &LoadRequest,
    cache: &mut Option<BarCache>,
    mut fetch: impl FnMut(&str, i64, i64) -> Result<Vec<Ohlcv>, String>,
    pair: impl Fn(&str) -> Option<String>,
    inputs_of: impl FnOnce() -> Result<Vec<InputSpec>, String>,
) -> Result<LoadedBars, String> {
    let LoadRequest { symbol, from, to, .. } = *req;
    let step = timeframe_to_ms(req.timeframe);
    let start = warm_up_from(from, if step > 0 { step } else { 60_000 });
    let (a, b) = (day_parts(from), day_parts(to));
    let key = format!("{symbol}|{}|{a:?}|{b:?}", req.timeframe);
    let mut bars_of = |symbol: &str| -> Result<Vec<Ohlcv>, String> {
        let mut list = fetch(symbol, start, to)?;
        list.retain(|b| b.time_ms <= to);
        Ok(list)
    };
    if cache.as_ref().is_none_or(|c| c.key != key || req.now - c.at > BARS_FRESH_MS) {
        *cache = Some(BarCache { key: key.clone(), at: req.now, list: bars_of(symbol)?, comparisons: None });
    }
    let Some(cached) = cache.as_mut() else { return Err("No bars.".into()) };
    let traded = cached.list.iter().filter(|b| b.time_ms >= from).count();
    if traded == 0 {
        return Err(format!("No {symbol} bars between {} and {}.", short_date(from), short_date(to)));
    }
    let keys = if calls_symbol_bars(req.source) { comparison_keys(&inputs_of()?, req.inputs) } else { Vec::new() };
    let mut comparisons = ComparisonBars::new();
    if !keys.is_empty() {
        let tag = keys.join(",");
        match &cached.comparisons {
            Some((t, bars)) if *t == tag => comparisons = bars.clone(),
            _ => {
                comparisons = load_comparisons(&keys, symbol, pair, bars_of)?;
                cached.comparisons = Some((tag, comparisons.clone()));
            }
        }
    }
    Ok(LoadedBars { loaded: cached.list.clone(), traded, comparisons })
}

#[derive(Debug, Clone)]
pub struct StrategyRun {
    pub result: BacktestResult,
    pub props: StrategyProps,
    pub report: BacktestReport,
    /// Bars in the tested range, and the first one's time.
    pub bars: usize,
    pub first: i64,
}

/// Run a script over loaded bars and trade its target from `from` on.
#[allow(clippy::too_many_arguments)]
pub fn backtest_strategy(
    script: &dyn Script,
    loaded: &LoadedBars,
    inputs: &Inputs,
    prop_values: &Inputs,
    spec: Option<PaperSpec>,
    symbol: &str,
    from: i64,
    name: &str,
    zone: Zone,
) -> Result<StrategyRun, String> {
    let prepared = PreparedBars::new(loaded.loaded.clone(), &loaded.comparisons);
    let out = run_prepared(script, &prepared, inputs, RunOptions::default()).map_err(|e| e.to_string())?;
    let (Some(target), Some(volume)) = (out.target, out.strategy) else {
        let name = if name.is_empty() { "This script" } else { name };
        return Err(format!("{name} is not a strategy: it never calls target()."));
    };
    let spec = spec.unwrap_or_else(|| fallback_spec(symbol, &prepared.bars));
    let props = strategy_props(prop_values, volume);
    let opts = BacktestOptions { spec, props: Some(props.clone()), start: Some(from), split: None };
    let result = run_backtest(&prepared.bars, &target, &opts);
    let report = backtest_report(&result, props.capital, symbol, None, zone);
    let first = prepared.time.first().map_or(from, |&t| t.max(from));
    Ok(StrategyRun { result, props, report, bars: loaded.traded, first })
}
