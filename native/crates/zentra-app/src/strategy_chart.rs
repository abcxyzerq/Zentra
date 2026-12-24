//! The charts on the Strategies canvas: each a price line with its linked strategies' plots and
//! the trades a test over the shown bars would have made. A preview: it sends nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Color;
use serde_json::{Map, Value, json};
use zentra_algo::backtest::{BacktestOptions, run_backtest};
use zentra_algo::properties::StrategyProps;
use zentra_algo::run_backtest::fallback_spec;
use zentra_algo::script::{ComparisonBars, Inputs, ScriptResult};
use zentra_chart::{ChartInteraction, Marks, PRICE_AXIS_WIDTH, TIME_AXIS_HEIGHT, TradeMark};
use zentra_core::{ChartType, Ohlcv, SymbolInfo};
use zentra_indicators::Request;
use zentra_trading::paper::Side;

use super::super::cell::Cell;
use super::super::script_run::{Job, Runner};
use super::super::{App, DataSource, script_app};
use super::{CANVAS, bare, canvas};
use crate::demo_data::{demo_symbol_info, generate_demo_bars};
use crate::mt5_sub::Mt5Command;

const BARS: usize = 600;
/// The shortest time between two script runs of one chart on live bars.
/// shortcut: plots and trades may lag the price by this much; lower it if that shows.
const RERUN: Duration = Duration::from_secs(1);

/// Symbol and timeframe.
type Markets = BTreeSet<(String, String)>;

pub struct Node {
    pub cell: Cell,
    /// What the chart shows: a change builds it again.
    sig: String,
    /// The fetch under way.
    asked: Option<u64>,
    /// Script runs under way: job to strategy.
    runs: BTreeMap<u64, String>,
    trades: BTreeMap<String, Vec<TradeMark>>,
    /// The bars are the terminal's: only then do live bars belong on it.
    real: bool,
    /// Any of it is on the canvas.
    on: bool,
    ran_at: Option<Instant>,
}

#[derive(Default)]
pub struct Charts {
    pub nodes: BTreeMap<String, Node>,
    runner: Option<Runner>,
    next: u64,
    /// The field of the shared settings being typed.
    pub shared_typed: Option<(String, String)>,
}

impl Charts {
    pub fn busy(&self) -> bool {
        self.nodes.values().any(|n| !n.runs.is_empty())
    }

    pub fn drop_all(&mut self) {
        self.nodes.clear();
    }

    /// The markets that need live bars, and of them those of charts on the canvas.
    pub fn markets(&self) -> (Markets, Markets) {
        let market = |n: &Node| (n.cell.engine.symbol.ticker.clone(), n.cell.engine.timeframe.clone());
        let real = || self.nodes.values().filter(|n| n.real);
        (real().map(market).collect(), real().filter(|n| n.on).map(market).collect())
    }

    /// A terminal's live bar, for the charts that show that market.
    pub fn live_bar(&mut self, symbol: &str, timeframe: &str, bar: Ohlcv) {
        for n in self.nodes.values_mut() {
            let cell = &mut n.cell;
            if n.real && cell.engine.symbol.ticker == symbol && cell.engine.timeframe == timeframe {
                let since = cell.last_price_at.replace(Instant::now()).map_or(u128::MAX, |t| t.elapsed().as_millis());
                cell.view_state.glide_price(&mut cell.engine, bar, since);
                cell.live_dirty = true;
            }
        }
    }

    /// A live bar waits to be drawn on a chart of the canvas.
    pub fn dirty(&self) -> bool {
        self.nodes.values().any(|n| n.on && n.cell.live_dirty)
    }

    pub fn input(&mut self, chart: &str, i: ChartInteraction) {
        if let Some(n) = self.nodes.get_mut(chart) {
            zentra_chart::apply_interaction(&mut n.cell.engine, &mut n.cell.view_state, i);
        }
    }

    pub fn reset(&mut self, chart: &str) {
        if let Some(n) = self.nodes.get_mut(chart) {
            n.cell.engine.price_scale_mut("main").auto_scale = true;
            n.cell.fit();
        }
    }
}

/// Builds the charts whose market, look or strategies changed, and sizes them to the zoom.
pub fn sync(app: &mut App) {
    let nodes = app.strategies.canvas.charts.clone();
    let theme = app.theme_id().to_string();
    let zone = app.zone().to_string();
    let stage = canvas::stage_size(app);
    app.strategies.charts.nodes.retain(|id, _| nodes.iter().any(|n| &n.id == id));
    let zoom = app.strategies.canvas.view.zoom as f32;
    for n in nodes {
        let links: Vec<(String, String, Inputs)> = app
            .strategies
            .canvas
            .links_of_chart(&n.id)
            .into_iter()
            .filter_map(|l| {
                // The code a link's chart draws: the live run's, else the saved script's.
                let source = app.strategies.running(&l.id).map(|r| r.strategy.source.clone()).or_else(|| app.scripts.get(&l.strategy_id).map(|s| s.source.clone()))?;
                Some((l.strategy_id.clone(), source, l.inputs.clone()))
            })
            .collect();
        let sig = format!("{}|{}|{:?}|{links:?}", n.symbol, n.timeframe, n.preset);
        if app.strategies.charts.nodes.get(&n.id).is_none_or(|node| node.sig != sig) {
            build(app, &n.id, &n.symbol, &n.timeframe, n.preset.as_deref(), sig);
        }
        let r = canvas::plot_rect(app, &n);
        let on = r.x < stage.width && r.y < stage.height && r.x + r.width > 0.0 && r.y + r.height > 0.0;
        let (w, h) = (n.w.unwrap_or(canvas::CHART_W) as f32 * zoom, n.h.unwrap_or(canvas::PLOT_H) as f32 * zoom);
        if let Some(node) = app.strategies.charts.nodes.get_mut(&n.id) {
            let (w, h) = ((w - PRICE_AXIS_WIDTH).max(1.0), (h - TIME_AXIS_HEIGHT).max(1.0));
            // Bars were held back while it was off the canvas.
            let back = on && !std::mem::replace(&mut node.on, on) && node.real;
            node.on = on;
            let cell = &mut node.cell;
            apply_look(cell, n.look.as_ref(), &theme, &zone);
            if (cell.last_plot_width - w).abs() > 0.5 || (cell.last_plot_height - h).abs() > 0.5 {
                (cell.last_plot_width, cell.last_plot_height) = (w, h);
                cell.view_state.last_plot_size = (w, h);
                cell.fit();
            }
            if back {
                fetch(app, &n.id);
            }
        }
    }
}

/// A line over the theme, then what the chart's own settings changed.
fn apply_look(cell: &mut Cell, look: Option<&Map<String, Value>>, theme: &str, zone: &str) {
    let get = |k: &str| look.and_then(|l| l.get(k)).cloned().unwrap_or(Value::Null);
    let kind = look.and_then(|l| l.get("priceStyle")).cloned().unwrap_or_else(|| json!("line"));
    let config = Value::Object(look.cloned().unwrap_or_default());
    cell.apply_look(json!([kind, config, get("watermark"), null, null, theme, zone]));
    // Today's preview line and its price tag are one blue, whatever way the bar went.
    let light = super::super::cell::is_light(Some(theme));
    let blue = if light { Color::from_rgb8(0x25, 0x63, 0xeb) } else { Color::from_rgb8(0x3b, 0x82, 0xf6) };
    let line = cell.engine.chart_type == ChartType::Line;
    cell.view_state.palette.accent = if line { blue } else { cell.view_state.palette.accent };
    cell.view_state.palette.last_price = line.then_some(blue);
}

fn build(app: &mut App, id: &str, symbol: &str, timeframe: &str, preset: Option<&str>, sig: String) {
    let ticker = bare(symbol);
    let info: SymbolInfo = demo_symbol_info(ticker);
    let mut cell = Cell::new(SymbolInfo { ticker: ticker.into(), ..info }, timeframe);
    // The preset's indicators, else none.
    let wanted = preset.and_then(|name| preset_indicators(app, name)).unwrap_or_else(|| json!([]));
    cell.apply_indicators(Some(&wanted));
    // No legend and no volume figure over so small a chart.
    cell.view_state.folded = true;
    (cell.view_state.status.prices, cell.view_state.status.change) = (false, false);
    cell.set_data_source(DataSource::Live);
    let mut real = false;
    // Keep the bars of the market already loaded.
    if let Some(old) = app.strategies.charts.nodes.get(id)
        && old.cell.engine.symbol.ticker == ticker
        && old.cell.engine.timeframe == timeframe
    {
        cell.last_plot_width = old.cell.last_plot_width;
        cell.last_plot_height = old.cell.last_plot_height;
        cell.apply_bars_and_fit(old.cell.engine.series.bars().to_vec());
        real = old.real;
    }
    let loaded = !cell.engine.series.bars().is_empty();
    app.strategies.charts.nodes.insert(id.into(), Node { cell, sig, asked: None, runs: BTreeMap::new(), trades: BTreeMap::new(), real, on: true, ran_at: None });
    if loaded {
        run_scripts(app, id);
    } else {
        fetch(app, id);
    }
}

/// The indicators of a saved layout's first chart.
fn preset_indicators(app: &App, name: &str) -> Option<serde_json::Value> {
    let library = app.library();
    let preset = library.presets.iter().find(|p| p.name == name)?;
    preset.state.get("charts")?.get(0)?.get("indicators").cloned()
}

/// The picture's clock and bars, the demo's bars, or the terminal's.
fn fetch(app: &mut App, id: &str) {
    let Some(node) = app.strategies.charts.nodes.get(id) else { return };
    let (symbol, timeframe) = (node.cell.engine.symbol.ticker.clone(), node.cell.engine.timeframe.clone());
    if app.trading.fixed_clock() || app.demo || app.offline {
        let pictured = app.trading.fixed_clock();
        let mut bars = if pictured { super::super::reference::bars(&symbol, &timeframe) } else { Vec::new() };
        // The demo's bars, also for a market the pictures' fixture does not have.
        if bars.is_empty() {
            bars = generate_demo_bars(&symbol, &timeframe, BARS);
        }
        set_bars(app, id, bars);
        if pictured && let Some(node) = app.strategies.charts.nodes.get_mut(id) {
            node.cell.view_state.set_clock(super::super::reference::now() + 3_600_000 - 18_870_000);
        }
        return;
    }
    app.strategies.charts.next += 1;
    let run = app.strategies.charts.next;
    let request = Request { symbol, timeframe, limit: BARS, from: None, to: None };
    if let Some(node) = app.strategies.charts.nodes.get_mut(id) {
        node.asked = Some(run);
    }
    app.send(Mt5Command::Fetch { key: (CANVAS.into(), id.into()), instance: CANVAS.into(), id: run, requests: vec![request] });
}

/// Draws the live bars that arrived: only charts on the canvas do any work.
pub fn flush(app: &mut App) -> bool {
    let mut due = Vec::new();
    let mut drawn = false;
    for (id, n) in &mut app.strategies.charts.nodes {
        if n.on && std::mem::take(&mut n.cell.live_dirty) {
            n.cell.engine.recompute_indicators();
            n.cell.refit();
            drawn = true;
            if n.runs.is_empty() && n.ran_at.is_none_or(|t| t.elapsed() >= RERUN) {
                due.push(id.clone());
            }
        }
    }
    for id in due {
        run_scripts(app, &id);
    }
    drawn
}

pub fn fetched(app: &mut App, id: &str, run: u64, bars: Vec<Ohlcv>) {
    let Some(node) = app.strategies.charts.nodes.get_mut(id) else { return };
    if node.asked != Some(run) || bars.is_empty() {
        return;
    }
    node.real = true;
    if node.cell.engine.series.bars() == bars.as_slice() {
        return;
    }
    set_bars(app, id, bars);
}

fn set_bars(app: &mut App, id: &str, bars: Vec<Ohlcv>) {
    let Some(node) = app.strategies.charts.nodes.get_mut(id) else { return };
    node.cell.apply_bars_and_fit(bars);
    run_scripts(app, id);
}

fn run_scripts(app: &mut App, id: &str) {
    let links: Vec<(String, Option<String>, Inputs)> = app
        .strategies
        .canvas
        .links_of_chart(id)
        .into_iter()
        .map(|l| {
            let source = app.strategies.running(&l.id).map(|r| r.strategy.source.clone()).or_else(|| app.scripts.get(&l.strategy_id).map(|s| s.source.clone()));
            (l.strategy_id.clone(), source, l.inputs.clone())
        })
        .collect();
    let charts = &mut app.strategies.charts;
    let Some(node) = charts.nodes.get_mut(id) else { return };
    let bars = node.cell.engine.visible_bars().to_vec();
    if bars.is_empty() {
        return;
    }
    node.ran_at = Some(Instant::now());
    for (strategy, source, inputs) in links {
        let Some(source) = source else { continue };
        charts.next += 1;
        let run = charts.next;
        let job = Job {
            key: (CANVAS.into(), id.into()),
            instance: strategy.clone(),
            run,
            source: Arc::from(source.as_str()),
            bars: bars.clone(),
            inputs,
            comparisons: ComparisonBars::new(),
            prepare: false,
        };
        if charts.runner.get_or_insert_with(Runner::start).submit(job) {
            node.runs.insert(run, strategy);
        } else {
            charts.runner = None;
        }
    }
}

/// Puts the finished runs on their charts.
pub fn results(app: &mut App) {
    let done = app.strategies.charts.runner.as_ref().map(Runner::take_done).unwrap_or_default();
    let ink = script_app::hex(app.view_state.palette.text);
    for done in done {
        let Some(node) = app.strategies.charts.nodes.get_mut(&done.key.1) else { continue };
        let Some(strategy) = node.runs.remove(&done.run) else { continue };
        let instance = format!("script:{strategy}");
        match done.result {
            Ok(out) => show(node, &instance, &strategy, &out, &ink),
            Err(e) => app.notice = Some(format!("{}: {e}", done.instance)),
        }
    }
}

fn show(node: &mut Node, instance: &str, strategy: &str, out: &ScriptResult, ink: &str) {
    let cell = &mut node.cell;
    let bars = cell.engine.visible_bars().to_vec();
    if cell.engine.indicators.get(instance).is_none() {
        cell.engine.indicators.add_external(instance, &out.title);
    }
    cell.engine.indicators.set_external(instance, &out.title, "main", script_app::plots(instance, out));
    let shapes = Arc::new(script_app::drawings(instance, &bars, out, ink));
    cell.view_state.script_shapes.retain(|s| s.2.boxes.is_empty() && s.2.labels.is_empty());
    cell.view_state.script_shapes.push(("main".into(), instance.into(), shapes));
    if let Some(target) = &out.target {
        let spec = fallback_spec(&cell.engine.symbol.ticker, &bars);
        let mut opts = BacktestOptions::new(spec);
        // Only where the trades fall is drawn: no margin of a guessed contract size may drop one.
        let mut props = StrategyProps { capital: 1e12, ..StrategyProps::default() };
        if let Some(volume) = out.strategy {
            props.size = volume;
        }
        opts.props = Some(props);
        let trades = run_backtest(&bars, target, &opts)
            .executions
            .iter()
            .filter_map(|e| {
                let bar = bars.get(bars.binary_search_by_key(&e.time, |b| b.time_ms).ok()?)?;
                let buy = e.side == Side::Buy;
                let sign = if buy { '+' } else { '-' };
                Some(TradeMark {
                    time: e.time,
                    price: e.price,
                    edge: if buy { bar.low } else { bar.high },
                    buy,
                    exit: !e.entry,
                    name: e.label.clone(),
                    size: format!("{sign}{}", e.qty),
                })
            })
            .collect();
        node.trades.insert(strategy.into(), trades);
    }
    // One market, one stack: a bar's exits stand nearer to it than its entries.
    let mut trades: Vec<TradeMark> = node.trades.values().flatten().cloned().collect();
    trades.sort_by_key(|t| (t.time, !t.exit));
    cell.view_state.set_marks(Marks { trades, ..Marks::default() });
    cell.refit();
}
