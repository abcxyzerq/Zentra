//! `desktop-script-runtime` and `-script-comparison`, through the engine.

mod common;

use common::*;
use serde_json::json;
use zentra_algo::backtest::{BacktestOptions, run_backtest};
use zentra_algo::script::{Comparison, ComparisonBars, InputType, RunOptions};
use zentra_core::Ohlcv;
use zentra_trading::paper::PaperSpec;

fn tolerant() -> RunOptions {
    RunOptions { tolerant: true, headless: false }
}

#[test]
fn reads_title_overlay_and_inputs_and_applies_overrides() {
    let src = "indicator('Two MAs', { overlay: false });
const n = input('length', 3, { title: 'Length', min: 1 });
const on = input('show', true);
const mode = input('mode', 'a', { options: ['a', 'b'] });
plot(ta.sma(close, n), 'SMA');";
    let out = run(src, closes(&[1.0, 2.0, 3.0, 4.0, 5.0]), json!({ "length": 2 })).unwrap();
    assert_eq!(out.title, "Two MAs");
    assert!(!out.overlay);
    let read: Vec<_> = out.inputs.iter().map(|i| (i.key.as_str(), i.kind, i.defval.as_f64().map_or(i.defval.clone(), |v| json!(v)))).collect();
    assert_eq!(read, [("length", InputType::Int, json!(3.0)), ("show", InputType::Bool, json!(true)), ("mode", InputType::String, json!("a"))]);
    assert_eq!(out.inputs[0].title, "Length");
    assert_eq!(out.inputs[0].min, Some(1.0));
    assert_eq!(out.inputs[2].options.as_deref(), Some(&["a".to_string(), "b".to_string()][..]));
    assert_eq!(out.plots[0].values, [None, Some(1.5), Some(2.5), Some(3.5), Some(4.5)]);
}

#[test]
fn broadcasts_a_number_plot_and_maps_style_options() {
    let out = run("plot(70, 'Level', { style: 'step', lineStyle: 'dashed', width: 2 });", closes(&[1.0, 2.0]), json!({})).unwrap();
    let p = &out.plots[0];
    assert_eq!((p.values.clone(), p.kind.as_str(), p.line_style.as_str(), p.width), (vec![Some(70.0), Some(70.0)], "step", "dashed", 2.0));
}

#[test]
fn reports_syntax_and_runtime_errors_with_the_script_line() {
    let syntax = run("const a = ;", Vec::new(), json!({})).unwrap_err();
    assert_eq!(syntax.line, Some(1));
    assert_eq!(run("indicator('x');\n\nconst a = ;", Vec::new(), json!({})).unwrap_err().line, Some(3));
    let err = run("indicator('x');\nconst a = 1;\nnope();", closes(&[1.0]), json!({})).unwrap_err();
    assert_eq!((err.line, err.message.as_str()), (Some(3), "nope is not defined"));
}

#[test]
fn returns_what_was_declared_before_a_runtime_error_when_tolerant() {
    let out = run_with("indicator('Late');\ninput('n', 5);\nclose[0].toFixed();", Vec::new(), json!({}), &ComparisonBars::new(), tolerant()).unwrap();
    assert_eq!((out.title.as_str(), out.inputs.len()), ("Late", 1));
}

#[test]
fn records_boxes_and_labels_and_validates_their_numbers() {
    let src = "box(1, 3, 1, 2, { color: 'red', text: 'Zone' }); label(2, 1.5, 'Here', { style: 'up', size: 'huge' });";
    let out = run(src, closes(&[1.0, 2.0, 3.0, 4.0]), json!({})).unwrap();
    let b = &out.boxes[0];
    assert_eq!((b.left, b.right, b.top, b.bottom, b.color.as_str(), b.text.as_deref(), b.border.as_deref()), (1, 3, 2.0, 1.0, "red", Some("Zone"), None));
    let l = &out.labels[0];
    assert_eq!((l.bar, l.price, l.text.as_str(), l.style.as_str(), l.size.as_str()), (2, 1.5, "Here", "up", "small"));
    let err = run("box(0, 1, null, 2);", closes(&[1.0, 2.0]), json!({})).unwrap_err();
    assert_eq!(err.message, "box top must be a number");
}

#[test]
fn skips_drawings_in_headless_mode() {
    let src = "strategy('H'); const x = input('x', 1); target(close.map(() => 1)); plot(close); box(0, 1, 2, 1); label(0, 1, 'a');";
    let out = run_with(src, closes(&[1.0, 2.0, 3.0]), json!({ "x": 2 }), &ComparisonBars::new(), RunOptions { tolerant: false, headless: true }).unwrap();
    assert_eq!(out.target.unwrap().signal, [Some(1.0); 3]);
    assert!(out.plots.is_empty() && out.boxes.is_empty() && out.labels.is_empty());
}

const H: i64 = 3_600_000;
fn hour(t: i64, c: f64) -> Ohlcv {
    bar(t * H, c, c + 1.0, c - 1.0, c, 1.0)
}
fn other(symbol: &str, key: &str, bars: Vec<Ohlcv>) -> ComparisonBars {
    ComparisonBars::from([(key.to_string(), Comparison { symbol: symbol.into(), bars })])
}
const READ: &str = "indicator('Compare');
const other = symbolBars(input('cmp', '', { type: 'symbol' }));
plot(other.close, other.symbol);";

#[test]
fn lines_the_other_symbol_up_with_the_chart_bars_by_time() {
    let chart = vec![hour(1, 10.0), hour(2, 11.0), hour(3, 12.0), hour(4, 13.0)];
    let comparisons = other("SP500", "SP500", vec![hour(0, 99.0), hour(1, 20.0), hour(3, 22.0), hour(4, 23.0)]);
    let out = run_with(READ, chart, json!({ "cmp": "SP500" }), &comparisons, RunOptions::default()).unwrap();
    assert_eq!(out.plots[0].title, "SP500");
    assert_eq!(out.plots[0].values, [Some(20.0), None, Some(22.0), Some(23.0)]);
}

#[test]
fn declares_a_symbol_input_and_reads_the_inputs_without_loaded_bars() {
    let out = run_with(READ, Vec::new(), json!({}), &ComparisonBars::new(), tolerant()).unwrap();
    assert_eq!((out.inputs[0].key.as_str(), out.inputs[0].kind, out.inputs[0].defval.clone()), ("cmp", InputType::Symbol, json!("")));
}

#[test]
fn names_the_missing_symbol_when_nothing_was_loaded_for_it() {
    let named = run(READ, vec![hour(1, 10.0)], json!({ "cmp": "SP500" })).unwrap_err();
    assert!(named.message.contains("symbolBars(\"SP500\"): no bars loaded"), "{named}");
    let unnamed = run(READ, vec![hour(1, 10.0)], json!({})).unwrap_err();
    assert!(unnamed.message.contains("no comparison symbol"), "{unnamed}");
}

// The reference runs this through its backtest worker; here the script and the backtest run directly.
#[test]
fn a_strategy_backtests_on_comparison_bars() {
    let src = "strategy('Leader', { overlay: true });
const o = symbolBars(input('cmp', '', { type: 'symbol' }));
target(close.map((_, i) => (o.close[i] != null && o.close[i] > 20 ? 1 : 0)));";
    let chart: Vec<_> = (0..40).map(|i| hour(i, 10.0 + (i % 5) as f64)).collect();
    let lead: Vec<_> = (0..40).map(|i| hour(i, if (20..30).contains(&i) { 30.0 } else { 10.0 })).collect();
    let target = run_with(src, chart.clone(), json!({}), &other("B", "", lead), RunOptions::default()).unwrap().target.unwrap();
    let spec = PaperSpec { symbol: "A".into(), digits: 0, tick_size: 1.0, tick_value_profit: 100_000.0, tick_value_loss: 100_000.0, volume_min: 0.01, volume_max: 100.0, volume_step: 0.01, currency_profit: "USD".into(), spread: 0.0 };
    assert_eq!(run_backtest(&chart, &target, &BacktestOptions::new(spec)).trades.len(), 1);
}
