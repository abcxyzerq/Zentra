//! The result views on a real run of the reference strategy and on edge cases. With
//! `ZENTRA_RESULT_PICTURES=<dir>`, `pictures` writes each view as a PNG (no window, no port).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::advanced::layout::{Layout, Limits};
use iced::advanced::renderer::{self, Headless};
use iced::advanced::widget::{Operation, Tree};
use iced::{Element, Rectangle, Renderer, Size, mouse};
use zentra_algo::live_simulation::{LIVE_CURVE_STEPS, LiveBatch, LiveCurve, LiveOutcome};
use zentra_algo::pool::{SweepRequest, run_detail};
use zentra_algo::script::PreparedBars;
use zentra_trading::paper::PaperSpec;

use crate::ui::backtest_results::mc::{Levels, McMsg, Outcome, blend_distribution, blend_simulation, fade_level, line_key, live_range, path_growth, prop_outcome};
use crate::ui::backtest_results::*;
use zentra_algo::oos::{Cut, OverfitRules, Spans};
use zentra_algo::properties::StrategyProps;
use zentra_algo::reconcile::Direction;
use zentra_algo::report::TradeDetailRow;
use zentra_chart::ChartPalette;

const STRATEGY: &str = "
strategy('EMA cross', { overlay: true, volume: 0.1 });
const fast = input('fast', 10, { title: 'Fast EMA', min: 2, max: 50 });
const slow = input('slow', 30, { title: 'Slow EMA', min: 5, max: 200 });
const stopPct = input('stopPct', 0.3, { title: 'Stop (% of price)', min: 0.05, max: 5 });
const rr = input('rr', 2, { title: 'Target (multiple of the stop)', min: 0.5, max: 10 });
const a = ta.ema(close, fast);
const b = ta.ema(close, slow);
const n = close.length;
const signal = new Array(n).fill(null);
const sl = new Array(n).fill(null);
const tp = new Array(n).fill(null);
for (let i = 1; i < n; i++) {
    const up = a[i] > b[i] && a[i - 1] <= b[i - 1];
    const down = a[i] < b[i] && a[i - 1] >= b[i - 1];
    if (!up && !down) continue;
    const dir = up ? 1 : -1;
    const risk = close[i] * stopPct / 100;
    signal[i] = dir;
    sl[i] = close[i] - dir * risk;
    tp[i] = close[i] + dir * risk * rr;
}
target(signal, { sl, tp });
";

fn spec() -> PaperSpec {
    PaperSpec {
        symbol: "EURUSD".into(),
        digits: 5,
        tick_size: 0.00001,
        tick_value_profit: 1.0,
        tick_value_loss: 1.0,
        volume_min: 0.01,
        volume_max: 100.0,
        volume_step: 0.01,
        currency_profit: "USD".into(),
        spread: 0.0,
    }
}

fn run(id: u64, slow: u32) -> Shown {
    let bars = crate::state::reference::bars("EURUSD", "60");
    let (from, to) = (bars[0].time_ms, bars[bars.len() - 1].time_ms);
    let mut request = SweepRequest::new(zentra_script::compiler(STRATEGY), Arc::new(PreparedBars::new(bars, &Default::default())), spec());
    request.base.insert("slow".into(), slow.into());
    let detail = run_detail(&request).expect("the strategy runs").0;
    Shown { id, name: "EMA cross".into(), symbol: "EURUSD".into(), timeframe: "60".into(), from, to, digits: 5, props: StrategyProps { capital: 10_000.0, ..Default::default() }, detail: Arc::new(detail) }
}

/// The run with its trades replaced, one a day with these results.
fn with_nets(base: &Shown, id: u64, nets: &[f64]) -> Shown {
    let mut detail = (*base.detail).clone();
    let like = detail.report.analytics.trade_details[0].clone();
    detail.report.analytics.trade_details = nets
        .iter()
        .enumerate()
        .map(|(i, &net)| TradeDetailRow { num: i + 1, net, mae: net.min(0.0), mfe: net.max(0.0), opened_at: i as i64 * 60_000, closed_at: i as i64 * 60_000 + 1, cum_net: nets[..=i.min(50)].iter().sum(), ..like.clone() })
        .collect();
    Shown { id, detail: Arc::new(detail), ..base.clone() }
}

pub(crate) fn renderer() -> Renderer {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let renderer = runtime.block_on(<Renderer as Headless>::new(zentra_chart::TABULAR, iced::Pixels(16.0), Some("tiny-skia"))).expect("a software renderer");
    for font in crate::fonts::all() {
        iced::advanced::graphics::text::font_system().write().unwrap().load_font(font);
    }
    renderer
}

#[derive(Default)]
struct Texts(Vec<String>);

impl Operation for Texts {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
    fn text(&mut self, _: Option<&iced::advanced::widget::Id>, _: Rectangle, text: &str) {
        self.0.push(text.to_string());
    }
}

/// Lays the view out and draws it (the canvases too); returns its texts and the picture.
fn draw(element: Element<'_, ResultMsg>, size: Size, renderer: &mut Renderer) -> (Vec<String>, Vec<u8>) {
    draw_at(element, size, 1.0, ChartPalette::dark(), renderer)
}

/// The same with `scale` pixels to the unit, on the ground of `p`.
pub(crate) fn draw_at<M>(mut element: Element<'_, M>, size: Size, scale: f32, p: ChartPalette, renderer: &mut Renderer) -> (Vec<String>, Vec<u8>) {
    let mut tree = Tree::new(&element);
    let node = element.as_widget_mut().layout(&mut tree, renderer, &Limits::new(Size::ZERO, size));
    // A widget takes its enabled look at its first redraw.
    let mut messages = Vec::new();
    let redraw = iced::Event::Window(iced::window::Event::RedrawRequested(Instant::now()));
    let mut shell = iced::advanced::Shell::new(&mut messages);
    element.as_widget_mut().update(&mut tree, &redraw, Layout::new(&node), mouse::Cursor::Unavailable, renderer, &mut iced::advanced::clipboard::Null, &mut shell, &Rectangle::with_size(size));
    let mut texts = Texts::default();
    element.as_widget_mut().operate(&mut tree, Layout::new(&node), renderer, &mut texts);
    iced::advanced::Renderer::reset(renderer, Rectangle::with_size(size));
    element.as_widget().draw(&tree, renderer, &iced::Theme::Dark, &renderer::Style { text_color: p.text }, Layout::new(&node), mouse::Cursor::Unavailable, &Rectangle::with_size(size));
    let pixels = renderer.screenshot(Size::new((size.width * scale) as u32, (size.height * scale) as u32), scale, p.bg);
    (texts.0, pixels)
}

fn simulate(ui: &mut ResultsUi, run: &Shown) {
    ui.update(ResultMsg::Mc(McMsg::Seen { id: run.id, detail: run.detail.clone(), capital: run.props.capital }));
    if let Some(job) = ui.take_job() {
        ui.update(job());
    }
}

fn entries(a: &Shown, b: &Shown) -> Vec<CompareEntry> {
    vec![
        CompareEntry { id: "a".into(), name: "EMA cross".into(), slot: 0, markets: vec![a.clone()] },
        CompareEntry { id: "b".into(), name: "EMA cross slow".into(), slot: 1, markets: vec![b.clone()] },
    ]
}

fn oos_data(run: &Shown) -> OosData {
    // Twelve combinations on one axis: in-sample net, trades, out-of-sample net, its profit factor.
    let stats: Vec<f64> = (0..12).flat_map(|i| [f64::from(i) * 60.0 - 100.0, 40.0, f64::from((i * 7) % 12) * 30.0 - 90.0, f64::from(i % 4) * 0.6]).collect();
    let axis = zentra_algo::sweep::SweepAxis::Choices { key: "fast".into(), values: (1..=12).map(Into::into).collect() };
    OosData {
        markets: vec![OosMarket { label: "EURUSD 1h".into(), stats: Arc::new(stats), axes: vec![axis] }],
        split: run.from + (run.to - run.from) * 2 / 3,
        spans: Spans { is: 2.0, oos: 1.0 },
        capital: 10_000.0,
        rules: OverfitRules::default(),
        best: Some((5.0, -1.2)),
        best_holding: Some((3.0, 1.1, Some(1.4))),
        hide_overfit: false,
    }
}

/// Every view of a run, laid out and drawn at both widths; returns the texts.
fn all_views(ui: &mut ResultsUi, run: &Shown) -> Vec<String> {
    simulate(ui, run);
    let p = ChartPalette::dark();
    let mut r = renderer();
    let oos = oos_data(run);
    let both = entries(run, run);
    let mut texts = Vec::new();
    for (width, height) in [(640.0, 700.0), (1396.0, 814.0)] {
        let size = Size::new(width, height);
        for view in [
            ui.performance_page(run, width, height, p),
            ui.oos(&oos, width, p),
            ui.trades(run, width, 900.0, p),
            ui.simulation(run, width, p),
            ui.compare(&both, Some(&oos), width, p),
        ] {
            texts.extend(draw(view, size, &mut r).0);
        }
    }
    texts
}

fn clean(texts: &[String]) {
    assert!(!texts.is_empty());
    for t in texts {
        assert!(!t.contains("NaN") && !t.contains("inf"), "{t}");
    }
}

#[test]
fn empty_one_trade_and_all_losses_show_without_nan() {
    let base = run(1, 30);
    let mut empty = with_nets(&base, 2, &[]);
    {
        let detail = Arc::make_mut(&mut empty.detail);
        let mut result: zentra_algo::backtest::BacktestResult = zentra_algo::backtest::run_backtest(&[], &Default::default(), &zentra_algo::backtest::BacktestOptions { spec: spec(), props: None, start: None, split: None });
        result.trades.clear();
        detail.report = zentra_algo::report::backtest_report(&result, 10_000.0, "EURUSD", None, zentra_journal::time::utc);
        detail.exit_reasons.clear();
    }
    let one = with_nets(&base, 3, &[25.0]);
    let losses = with_nets(&base, 4, &[-10.0, -20.0, -5.0]);
    for shown in [empty, one, losses] {
        clean(&all_views(&mut ResultsUi::default(), &shown));
    }
}

#[test]
fn figures_without_a_value_read_as_a_dash_or_endless() {
    assert_eq!(factor(Some(f64::INFINITY)), "∞");
    assert_eq!(factor(None), "—");
    assert_eq!(number(Some(f64::NAN), 2), "—");
    assert_eq!(cagr(Some(f64::INFINITY)), "—");
    assert_eq!(usd(f64::NAN), "—");
    assert_eq!(signed_pct(f64::NAN, 1), "—");
    assert_eq!(signed_pct(-3.25, 1), "−3.2%");
}

#[test]
fn a_run_shows_its_figures_and_simulation() {
    let shown = run(1, 30);
    let trades = shown.detail.report.analytics.trade_details.len();
    assert!(trades > 10);
    let mut ui = ResultsUi::default();
    let texts = all_views(&mut ui, &shown);
    clean(&texts);
    for wanted in ["Net Profit", "Metric", "Account & Assumptions", "Closed Trades", "Simulated Net Profit Paths", "Streaks & Recovery", "Market × strategy", "Why combinations are cut"] {
        assert!(texts.iter().any(|t| t == wanted), "missing {wanted}");
    }
    let side = side_figures(&shown, ChartPalette::dark());
    assert_eq!(side.iter().map(|s| s.0).collect::<Vec<_>>(), ["Avg win", "Avg loss", "Best", "Worst", "Loss streak", "Avg hold", "Long win", "Short win"]);
}

#[test]
fn the_list_sorts_and_filters() {
    let base = run(1, 30);
    let shown = with_nets(&base, 2, &[5.0, -3.0, 9.0, 0.0, -7.0]);
    let mut trades = shown.detail.report.analytics.trade_details.clone();
    trades[1].side = Direction::Short;
    trades[4].side = Direction::Short;
    trades[0].side = Direction::Long;
    trades[2].side = Direction::Long;
    trades[3].side = Direction::Long;
    assert_eq!(trade_order(&trades, 0, 0, Col::Num, false), [4, 3, 2, 1, 0]);
    assert_eq!(trade_order(&trades, 0, 0, Col::Net, false), [2, 0, 3, 1, 4]);
    assert_eq!(trade_order(&trades, 0, 0, Col::Net, true), [4, 1, 3, 0, 2]);
    assert_eq!(trade_order(&trades, 2, 0, Col::Num, true), [1, 4]);
    assert_eq!(trade_order(&trades, 0, 1, Col::Num, true), [0, 2]);
    assert_eq!(trade_order(&trades, 1, 2, Col::Num, true), Vec::<u32>::new());

    let mut ui = ResultsUi::default();
    ui.update(ResultMsg::Sort(Col::Net));
    assert!(!ui.ascending);
    ui.update(ResultMsg::Sort(Col::Net));
    assert!(ui.ascending);
    ui.update(ResultMsg::Sort(Col::Mae));
    assert!(!ui.ascending);
    assert!(matches!(ui.update(ResultMsg::Show(10, 20)), Some(ResultOut::ShowTrade(10, 20))));
}

#[test]
fn fifty_thousand_trades_build_quickly() {
    let base = run(1, 30);
    let nets: Vec<f64> = (0..50_000).map(|i| f64::from(i % 17) - 8.0).collect();
    let shown = with_nets(&base, 9, &nets);
    let ui = ResultsUi::default();
    let p = ChartPalette::dark();
    let _ = ui.trades(&shown, 1396.0, 900.0, p);
    let started = Instant::now();
    for _ in 0..10 {
        let _ = ui.trades(&shown, 1396.0, 900.0, p);
    }
    let each = started.elapsed() / 10;
    assert!(each.as_millis() < 16, "{each:?}");
}

#[test]
fn the_simulation_runs_once_per_setting_and_its_animation_ends() {
    let shown = run(1, 30);
    let mut ui = ResultsUi::default();
    assert!(ui.take_job().is_none());
    ui.update(ResultMsg::Mc(McMsg::Seen { id: 1, detail: shown.detail.clone(), capital: 10_000.0 }));
    let job = ui.take_job().expect("a job");
    assert!(ui.take_job().is_none(), "one at a time");
    ui.update(job());
    assert!(ui.take_job().is_none());
    assert!(ui.animating());
    std::thread::sleep(std::time::Duration::from_millis(1650));
    ui.update(ui.tick());
    assert!(!ui.animating());
    ui.update(ResultMsg::Mc(McMsg::Shuffle(true)));
    let job = ui.take_job().expect("another method, another run");
    ui.update(ResultMsg::Mc(McMsg::Mult(3.0)));
    let newer = ui.take_job().expect("the newest setting wins");
    ui.update(job());
    assert!(ui.mc.result.as_ref().is_some_and(|r| !r.0.1), "a stale result is dropped");
    ui.update(newer());
    assert_eq!(ui.mc.result.as_ref().map(|r| r.1.dd_multiplier), Some(3.0));
}

// Ported from desktop-mc-blend.test.ts.

#[test]
fn prop_outcome_counts_targets_and_stops_at_the_loss() {
    let l = Some(Levels { loss: -100.0, target1: 50.0, target2: 100.0 });
    let out = |end, breached, tier| Outcome { end, breached, tier };
    assert_eq!(prop_outcome(&[0.0, 20.0, 40.0], l), out(2.0, false, 0));
    assert_eq!(prop_outcome(&[0.0, 60.0, 40.0], l), out(2.0, false, 1));
    assert_eq!(prop_outcome(&[0.0, 60.0, 120.0, 80.0], l), out(3.0, false, 2));
    assert_eq!(prop_outcome(&[0.0, -50.0, -150.0, 200.0], l), out(1.5, true, 0));
    assert_eq!(prop_outcome(&[0.0, 60.0, -100.0, 200.0], l), out(2.0, true, 1));
    assert_eq!(prop_outcome(&[0.0, -500.0, 500.0], None), out(2.0, false, 0));
}

fn sim(curve: &[f64], paths: &[&[f64]]) -> zentra_algo::monte_carlo::MonteCarloResult {
    use zentra_algo::monte_carlo::{Method, MonteCarloOptions, run_monte_carlo};
    let mut out = run_monte_carlo(&[], &MonteCarloOptions::new(1000.0, Method::Resample));
    out.trade_count = curve.len();
    out.actual_curve = curve.to_vec();
    let c = curve.to_vec();
    out.percentiles = zentra_algo::monte_carlo::Percentiles { p5: c.clone(), p25: c.clone(), p50: c.clone(), p75: c.clone(), p95: c };
    out.sampled_paths = paths
        .iter()
        .enumerate()
        .map(|(i, p)| zentra_algo::monte_carlo::SimulatedPath {
            run_no: i + 1,
            curve: p.to_vec(),
            final_net: 0.0,
            peak: 0.0,
            max_dd: 0.0,
            max_dd_pct: 0.0,
            max_loss_streak: 0,
            win_rate: 0.0,
            rank_from_top: 1,
            total_runs: 1,
            pct_rank: 0,
            tag: String::new(),
        })
        .collect();
    out
}

#[test]
fn a_blend_moves_every_curve_part_way_onto_the_new_axis() {
    let mid = blend_simulation(&sim(&[0.0, 10.0], &[&[0.0, 20.0]]), &sim(&[0.0, 40.0, 80.0], &[&[0.0, 0.0, 0.0]]), 0.5);
    assert_eq!(mid.trade_count, 3);
    assert_eq!(mid.actual_curve, [0.0, 22.5, 45.0]);
    assert_eq!(mid.sampled_paths[0].curve, [0.0, 5.0, 10.0]);
    let grown = blend_simulation(&sim(&[0.0, 10.0], &[]), &sim(&[0.0, 30.0], &[&[0.0, 30.0]]), 0.0);
    assert_eq!(grown.sampled_paths[0].curve, [0.0, 10.0]);
    let to = sim(&[0.0, 1.0], &[&[0.0, 2.0]]);
    assert_eq!(blend_simulation(&sim(&[0.0, 9.0], &[]), &to, 1.0), to);
    let first = blend_simulation(&sim(&[], &[]), &sim(&[0.0, 40.0], &[&[0.0, 80.0]]), 0.5);
    assert_eq!(first.actual_curve, [0.0, 20.0]);
    assert_eq!(first.sampled_paths[0].curve, [0.0, 40.0]);
}

#[test]
fn a_distribution_blend_moves_bars_and_markers() {
    use zentra_algo::monte_carlo::{Bin, Distribution};
    let dist = |counts: &[usize], p5, actual, p95| Distribution {
        bins: counts.iter().enumerate().map(|(i, &count)| Bin { min: i as f64, max: i as f64 + 1.0, count, cumulative_pct: 0.0 }).collect(),
        p5,
        actual,
        p95,
    };
    let grown = blend_distribution(&Distribution::default(), &dist(&[10, 20], 1.0, 2.0, 3.0), 0.5);
    assert_eq!(grown.bins.iter().map(|b| b.count).collect::<Vec<_>>(), [5, 10]);
    assert_eq!(grown.actual, 2.0);
    let mid = blend_distribution(&dist(&[0, 10], 0.0, 0.0, 10.0), &dist(&[10, 30], 10.0, 4.0, 20.0), 0.5);
    assert_eq!(mid.bins.iter().map(|b| b.count).collect::<Vec<_>>(), [5, 20]);
    assert_eq!((mid.p5, mid.actual, mid.p95), (5.0, 2.0, 15.0));
}

#[test]
fn paths_start_one_after_another() {
    assert_eq!(path_growth(0.0, 0, 40), 0.0);
    let early = [0, 20, 39].map(|i| path_growth(0.3, i, 40));
    assert!(early[0] > early[1] && early[1] > 0.0 && early[2] == 0.0);
    assert_eq!([0, 20, 39].map(|i| path_growth(1.0, i, 40)), [1.0, 1.0, 1.0]);
}

#[test]
fn verdicts_rules_and_colours_of_the_comparison() {
    let shown = run(1, 30);
    let oos = oos_data(&shown);
    let entry = |nets: &[f64]| CompareEntry { id: "a".into(), name: "a".into(), slot: 0, markets: vec![with_nets(&shown, 2, nets)] };
    // Trades open a minute apart, so a split at minute 40 leaves 40 in sample.
    let at = |nets: &[f64]| summarize(&entry(nets), Some(&OosData { split: 40 * 60_000, spans: Spans { is: 1.0, oos: 1.0 }, ..oos.clone() })).verdict;
    let steady: Vec<f64> = (0..80).map(|i| if i % 3 == 0 { -1.0 } else { 2.0 }).collect();
    assert_eq!(at(&steady), Some(Verdict::Holds));
    assert_eq!(at(&[1.0, 2.0]), Some(Verdict::Few));
    let turns: Vec<f64> = (0..80).map(|i| if i < 40 { 2.0 } else { -2.0 }).collect();
    assert_eq!(at(&turns), Some(Verdict::Overfit));
    let fades: Vec<f64> = (0..80).map(|i| if i < 40 { 10.0 } else if i % 3 == 0 { -1.0 } else { 1.0 }).collect();
    assert_eq!(at(&fades), Some(Verdict::Fades));
    let rules = OverfitRules::default();
    assert_eq!(with_rule(rules, 2, "40").map(|r| r.min_keep), Some(0.4));
    assert_eq!(with_rule(rules, 0, "-1"), None);
    assert_eq!(with_rule(rules, 1, "x"), None);
    assert_eq!(cut_label(Cut::Fades, &OverfitRules { min_keep: 0.4, ..rules }), "OOS keeps < 40%");
    let mut colours = HashMap::new();
    for slot in 0..6 {
        colours.insert(slot_color(slot, ChartPalette::dark()).into_rgba8(), slot);
    }
    assert_eq!(colours.len(), 6);
}

#[test]
fn pictures() {
    let Some(dir) = std::env::var_os("ZENTRA_RESULT_PICTURES").map(std::path::PathBuf::from) else { return };
    let (a, b) = (run(1, 30), run(2, 60));
    let mut ui = ResultsUi::default();
    ui.zone = |_| 7 * zentra_journal::time::HOUR;
    simulate(&mut ui, &a);
    std::thread::sleep(std::time::Duration::from_millis(1650));
    ui.update(ui.tick());
    let p = ChartPalette::dark();
    let both = entries(&a, &b);
    let oos = oos_data(&a);
    let mut r = renderer();
    // The content under the panel's tabs and head figures, as the reference shows it.
    let (full, tall) = (Size::new(1396.0, 737.0), Size::new(1396.0, 2400.0));
    let docked = Size::new(640.0, 700.0);
    let mut shot = |name: &str, view: Element<'_, ResultMsg>, size: Size| {
        let (_, pixels) = draw(view, size, &mut r);
        let file = std::fs::File::create(dir.join(format!("results-{name}.png"))).unwrap();
        let mut encoder = png::Encoder::new(file, size.width as u32, size.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    };
    shot("performance-full", ui.performance_page(&a, full.width, full.height, p), full);
    shot("performance-tall", ui.performance_page(&a, tall.width, 737.0, p), tall);
    shot("performance-docked", ui.performance_page(&a, docked.width, docked.height, p), docked);
    shot("trades-full", ui.trades(&a, full.width, 900.0, p), Size::new(1396.0, 815.0));
    shot("trades-tall", ui.trades(&a, tall.width, 900.0, p), Size::new(1396.0, 1900.0));
    shot("trades-docked", ui.trades(&a, docked.width, 900.0, p), docked);
    shot("simulation-full", ui.simulation(&a, full.width, p), Size::new(1396.0, 1000.0));
    shot("simulation-docked", ui.simulation(&a, docked.width, p), docked);
    shot("compare-full", ui.compare(&both, None, full.width, p), Size::new(1396.0, 1100.0));
    shot("compare-oos", ui.compare(&both, Some(&oos), full.width, p), Size::new(1396.0, 1150.0));
    shot("compare-docked", ui.compare(&both, None, docked.width, p), docked);
    shot("oos-full", ui.oos(&oos, full.width, p), Size::new(1396.0, 900.0));
    ui.live(live_batch(400, 0), 10_000.0);
    std::thread::sleep(Duration::from_millis(400));
    ui.update(ui.tick());
    shot("live-full", ui.live_simulation(full.width, p), Size::new(1396.0, 815.0));
    shot("live-docked", ui.live_simulation(docked.width, p), docked);
}

/// `n` runs with their own curves, ending above and below zero.
fn live_batch(n: usize, seed: usize) -> LiveBatch {
    let curves: Vec<LiveCurve> = (seed..seed + n)
        .map(|i| {
            let slope = ((i * 37) % 101) as f64 - 45.0;
            let points: Vec<f64> = (0..LIVE_CURVE_STEPS).map(|k| slope * k as f64 / 4.0 + ((i * 13 + k * 7) % 29) as f64 * 3.0).collect();
            LiveCurve { net: points[LIVE_CURVE_STEPS - 1], max_drawdown: 40.0, win_rate: 50.0, points, max_loss_streak: 3 }
        })
        .collect();
    let outcomes = curves.iter().map(|c| LiveOutcome { net: c.net, max_drawdown: c.max_drawdown, trades: 20, win_rate: Some(0.5) }).collect();
    LiveBatch { outcomes, curves }
}

#[test]
fn live_range_line_key_and_fade() {
    let first = live_range(None, [0.0, 100.0, -20.0]);
    assert!(first.0 < -20.0 && first.1 > 100.0);
    assert_eq!(live_range(Some(first), [50.0]), first);
    let wider = live_range(Some(first), [first.1 + 1.0]);
    assert!(wider.1 > first.1 + 1.0 && wider.0 <= first.0);
    assert_eq!(line_key(&[0.0, 1.5, 3.0], true), line_key(&[0.0, 1.5, 3.0], true));
    assert_ne!(line_key(&[0.0, 1.5, 3.0], true), line_key(&[0.0, 1.5, 3.0], false));
    assert_ne!(line_key(&[0.0, 1.5, 3.0], true), line_key(&[0.0, 1.5, 3.01], true));
    assert_eq!([250, 251, 500, 4000].map(fade_level), [0, 1, 2, 5]);
}

#[test]
fn live_batches_make_at_most_one_frame_per_33_ms() {
    let p = ChartPalette::dark();
    let mut r = renderer();
    let mut ui = ResultsUi::default();
    let (waiting, _) = draw(ui.live_simulation(1396.0, p), Size::new(1396.0, 700.0), &mut r);
    assert!(waiting.iter().any(|t| t == "Gathering runs…"));
    let started = Instant::now();
    for i in 0..50 {
        ui.live(live_batch(20, i * 20), 10_000.0);
    }
    assert!(ui.live_frame() <= 1 + started.elapsed().as_millis() as u64 / 33);
    assert!(ui.animating());
    let (texts, _) = draw(ui.live_simulation(1396.0, p), Size::new(1396.0, 700.0), &mut r);
    clean(&texts);
    assert!(texts.iter().any(|t| t == "Live") && !texts.iter().any(|t| t == "Worst"));
    // Once the figures and every line have caught up, nothing asks for more frames.
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(800));
        ui.update(ui.tick());
    }
    assert!(!ui.animating());
    ui.live_end();
    assert!(!ui.animating() && ui.live_frame() == 0);
}
