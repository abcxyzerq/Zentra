//! Ported from desktop-script-runtime.test.ts and desktop-script-comparison.test.ts.

mod common;

use std::sync::Arc;

use common::*;
use serde_json::json;
use zentra_algo::pool::{SweepRequest, run_detail};
use zentra_algo::run_backtest::fallback_spec;
use zentra_algo::script::*;
use zentra_algo::ta::Ta;
use zentra_core::Ohlcv;

fn bars(closes: &[f64]) -> Vec<Ohlcv> {
    closes.iter().enumerate().map(|(i, &c)| Ohlcv { time_ms: i as i64 * M, open: c, high: c + 1.0, low: c - 1.0, close: c, volume: 10.0 }).collect()
}

#[test]
fn reads_title_overlay_and_inputs_and_applies_overrides() {
    let script = |cx: &mut ScriptRun| -> Result<(), ScriptError> {
        let (data, ta) = (cx.data, cx.ta);
        cx.indicator("Two MAs", Some(false), None);
        let n = cx.input("length", 3, InputOptions { title: Some("Length".into()), min: Some(1.0), ..Default::default() })?;
        cx.input("show", true, InputOptions::default())?;
        cx.input("mode", "a", InputOptions { options: Some(vec!["a".into(), "b".into()]), ..Default::default() })?;
        cx.plot(&ta.sma(&data.close, n.as_f64().unwrap_or(0.0))?, "SMA", PlotOptions::default());
        Ok(())
    };
    let out = run(&script, &bars(&[1.0, 2.0, 3.0, 4.0, 5.0]), &[("length", json!(2))]).unwrap();
    assert_eq!((out.title.as_str(), out.overlay), ("Two MAs", false));
    let got: Vec<_> = out.inputs.iter().map(|i| (i.key.as_str(), i.kind, i.defval.clone())).collect();
    assert_eq!(got, vec![("length", InputType::Int, json!(3)), ("show", InputType::Bool, json!(true)), ("mode", InputType::String, json!("a"))]);
    assert_eq!(out.inputs[2].options, Some(vec!["a".into(), "b".into()]));
    assert_eq!(out.plots[0].values, opt(&[f64::NAN, 1.5, 2.5, 3.5, 4.5]));
}

#[test]
fn broadcasts_a_number_plot_and_maps_style_options() {
    let script = |cx: &mut ScriptRun| -> Result<(), ScriptError> {
        cx.plot(70.0, "Level", PlotOptions { style: Some("step".into()), line_style: Some("dashed".into()), width: Some(2.0), ..Default::default() });
        Ok(())
    };
    let p = run(&script, &bars(&[1.0, 2.0]), &[]).unwrap().plots.remove(0);
    assert_eq!((p.values, p.kind.as_str(), p.line_style.as_str(), p.width), (some(&[70.0, 70.0]), "step", "dashed", 2.0));
}

#[test]
fn errors_carry_their_line_and_tolerant_keeps_what_was_declared() {
    assert_eq!(ScriptError { message: "nope is not defined".into(), line: Some(3) }.to_string(), "Line 3: nope is not defined");
    let script = |cx: &mut ScriptRun| -> Result<(), ScriptError> {
        cx.indicator("Late", None, None);
        cx.input("n", 5, InputOptions::default())?;
        Err("boom".into())
    };
    let empty = PreparedBars::default();
    assert!(run_prepared(&script, &empty, &Inputs::new(), RunOptions::default()).is_err());
    let out = run_prepared(&script, &empty, &Inputs::new(), RunOptions { tolerant: true, headless: false }).unwrap();
    assert_eq!((out.title.as_str(), out.inputs.len()), ("Late", 1));
}

#[test]
fn computes_the_ta_helpers() {
    let b = bars(&[1.0, 2.0, 3.0, 4.0, 5.0, 4.0, 3.0]);
    let ta = Ta { bars: &b };
    const N: f64 = f64::NAN;
    let x = some(&[1.0, 2.0, 3.0, 4.0, 5.0, 4.0, 3.0]);
    assert_eq!(ta.ema(&x, 3.0).unwrap(), opt(&[N, N, 2.0, 3.0, 4.0, 4.0, 3.5]));
    assert_eq!(ta.highest(&x, 2.0).unwrap(), opt(&[N, 2.0, 3.0, 4.0, 5.0, 5.0, 4.0]));
    let y = some(&[1.0, 2.0, 4.0, 4.0, 5.0, 4.0, 3.0]);
    assert_eq!(ta.change(&y, 2.0).unwrap(), opt(&[N, N, 3.0, 2.0, 1.0, 0.0, -2.0]));
    let rsi = ta.rsi(&x, 2.0).unwrap();
    assert_eq!(rsi[2], Some(100.0));
    assert!(rsi[6].unwrap() < 50.0);
    assert!(ta.sma(&x, 0.0).is_err());
}

#[test]
fn marks_crosses_only_on_their_bar() {
    let b = bars(&[0.0; 5]);
    let ta = Ta { bars: &b };
    let a = some(&[1.0, 2.0, 3.0, 2.0, 1.0]);
    assert_eq!(ta.crossover(&a, 2.5), [false, false, true, false, false]);
    assert_eq!(ta.crossunder(&a, 2.5), [false, false, false, true, false]);
    let b = bars(&[0.0; 3]);
    assert_eq!(Ta { bars: &b }.crossover(&some(&[1.0, 2.0, 1.0]), 2.0), [false, false, false]);
}

#[test]
fn records_boxes_and_labels_and_validates_numbers() {
    let script = |cx: &mut ScriptRun| -> Result<(), ScriptError> {
        cx.draw_box(1.0, 3.0, 1.0, 2.0, BoxOptions { color: Some("red".into()), text: Some("Zone".into()), ..Default::default() })?;
        cx.label(2.0, 1.5, "Here", LabelOptions { style: Some("up".into()), size: Some("huge".into()), ..Default::default() })
    };
    let out = run(&script, &bars(&[1.0, 2.0, 3.0, 4.0]), &[]).unwrap();
    assert_eq!(out.boxes, vec![ScriptBox { left: 1, right: 3, top: 2.0, bottom: 1.0, color: "red".into(), border: None, text: Some("Zone".into()), text_color: None }]);
    assert_eq!(out.labels, vec![ScriptLabel { bar: 2, price: 1.5, text: "Here".into(), color: None, text_color: None, style: "up".into(), size: "small".into() }]);
    let bad = |cx: &mut ScriptRun| cx.draw_box(0.0, 1.0, f64::NAN, 2.0, BoxOptions::default());
    assert_eq!(run(&bad, &bars(&[1.0, 2.0]), &[]).unwrap_err().to_string(), "box top must be a number");
}

#[test]
fn rolling_helpers_survive_gaps_and_headless_skips_drawings() {
    const N: f64 = f64::NAN;
    let b = bars(&[1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 2.0]);
    let ta = Ta { bars: &b };
    let s = opt(&[1.0, 2.0, N, 4.0, 6.0, 8.0, 2.0]);
    assert_eq!(ta.sma(&s, 2.0).unwrap(), opt(&[N, 1.5, N, N, 5.0, 7.0, 5.0]));
    assert_eq!(ta.highest(&s, 2.0).unwrap(), opt(&[N, 2.0, N, N, 6.0, 8.0, 8.0]));
    assert_eq!(ta.lowest(&s, 2.0).unwrap(), opt(&[N, 1.0, N, N, 4.0, 6.0, 2.0]));
    assert_eq!(ta.wma(&s, 2.0).unwrap(), opt(&[N, 5.0 / 3.0, N, N, 16.0 / 3.0, 22.0 / 3.0, 4.0]));
    assert_eq!(ta.stdev(&s, 2.0).unwrap(), opt(&[N, 0.5, N, N, 1.0, 1.0, 3.0]));

    let script = |cx: &mut ScriptRun| -> Result<(), ScriptError> {
        let data = cx.data;
        cx.strategy("H", None, None);
        cx.input("x", 1, InputOptions::default())?;
        cx.target(&vec![Some(1.0); data.bars.len()], TargetOptions::default())?;
        cx.plot(&data.close, "", PlotOptions::default());
        cx.draw_box(0.0, 1.0, 2.0, 1.0, BoxOptions::default())?;
        cx.label(0.0, 1.0, "a", LabelOptions::default())
    };
    let data = PreparedBars::new(bars(&[1.0, 2.0, 3.0]), &ComparisonBars::new());
    let out = run_prepared(&script, &data, &Inputs::new(), RunOptions { headless: true, tolerant: false }).unwrap();
    assert_eq!(out.target.unwrap().signal, some(&[1.0; 3]));
    assert!(out.plots.is_empty() && out.boxes.is_empty() && out.labels.is_empty());
}

fn hbar(t: i64, c: f64) -> Ohlcv {
    bar(t * H, c, c + 1.0, c - 1.0, c)
}

fn read(cx: &mut ScriptRun) -> Result<(), ScriptError> {
    cx.indicator("Compare", None, None);
    let name = cx.input("cmp", "", InputOptions { kind: Some(InputType::Symbol), ..Default::default() })?;
    let other = cx.symbol_bars(name.as_str().unwrap_or(""))?;
    cx.plot(&other.close, &other.symbol, PlotOptions::default());
    Ok(())
}

fn comparison(key: &str, symbol: &str, bars: Vec<Ohlcv>) -> ComparisonBars {
    ComparisonBars::from([(key.to_string(), Comparison { symbol: symbol.into(), bars })])
}

#[test]
fn lines_the_other_symbol_up_by_time_and_names_a_missing_one() {
    let chart = vec![hbar(1, 10.0), hbar(2, 11.0), hbar(3, 12.0), hbar(4, 13.0)];
    let other = vec![hbar(0, 99.0), hbar(1, 20.0), hbar(3, 22.0), hbar(4, 23.0)];
    let inputs: Inputs = [("cmp".to_string(), json!("SP500"))].into_iter().collect();
    let data = PreparedBars::new(chart, &comparison("SP500", "SP500", other));
    let out = run_prepared(&read, &data, &inputs, RunOptions::default()).unwrap();
    assert_eq!(out.plots[0].title, "SP500");
    assert_eq!(out.plots[0].values, opt(&[20.0, f64::NAN, 22.0, 23.0]));

    let out = run_prepared(&read, &PreparedBars::default(), &Inputs::new(), RunOptions { tolerant: true, headless: false }).unwrap();
    assert_eq!((out.inputs[0].key.as_str(), out.inputs[0].kind, out.inputs[0].defval.clone()), ("cmp", InputType::Symbol, json!("")));

    let err = run(&read, &[hbar(1, 10.0)], &[("cmp", json!("SP500"))]).unwrap_err().to_string();
    assert!(err.contains("symbolBars(\"SP500\"): no bars loaded"), "{err}");
    assert!(run(&read, &[hbar(1, 10.0)], &[]).unwrap_err().to_string().contains("no comparison symbol"));
}

/// The usual pairs the reference's `pairedSymbol` gives for the symbols of this test.
fn pair(symbol: &str) -> Option<String> {
    match symbol {
        "NAS100.r" => Some("SP500.r".into()),
        "BTCUSDT" => Some("ETHUSDT".into()),
        _ => None,
    }
}

#[test]
fn loads_each_symbol_input_once() {
    let schema = run_prepared(&read, &PreparedBars::default(), &Inputs::new(), RunOptions { tolerant: true, headless: false }).unwrap().inputs;
    assert_eq!(comparison_keys(&schema, &Inputs::new()), [""]);
    let mut asked = Vec::new();
    let got = load_comparisons(&[String::new(), "XAGUSD".into()], "NAS100.r", pair, |s| {
        asked.push(s.to_string());
        Ok(vec![hbar(1, 1.0)])
    })
    .unwrap();
    asked.sort();
    assert_eq!(asked, ["SP500.r", "XAGUSD"]);
    assert_eq!(got[""].symbol, "SP500.r");
    assert_eq!(comparison_tag(&got), "|=SP500.r,XAGUSD=XAGUSD");
    let crypto = load_comparisons(&[String::new()], "BTCUSDT", pair, |_| Ok(Vec::new())).unwrap();
    assert_eq!(crypto, comparison("", "ETHUSDT", Vec::new()));
    assert!(load_comparisons(&[String::new()], "USDJPY", pair, |_| Ok(Vec::new())).unwrap().is_empty());
}

#[test]
fn a_backtest_reads_the_comparison_bars_it_got() {
    let chart: Vec<Ohlcv> = (0..40).map(|i| hbar(i, 10.0 + (i % 5) as f64)).collect();
    let other: Vec<Ohlcv> = (0..40).map(|i| hbar(i, if (20..30).contains(&i) { 30.0 } else { 10.0 })).collect();
    let spec = fallback_spec("A", &chart);
    let compile: Compile = Arc::new(|| {
        Ok(Box::new(|cx: &mut ScriptRun| -> Result<(), ScriptError> {
            cx.strategy("Leader", Some(true), None);
            let name = cx.input("cmp", "", InputOptions { kind: Some(InputType::Symbol), ..Default::default() })?;
            let o = cx.symbol_bars(name.as_str().unwrap_or(""))?;
            let signal: Vec<Option<f64>> = o.close.iter().map(|c| Some(if c.is_some_and(|c| c > 20.0) { 1.0 } else { 0.0 })).collect();
            cx.target(&signal, TargetOptions::default())
        }) as Box<dyn Script>)
    });
    let data = Arc::new(PreparedBars::new(chart, &comparison("", "B", other)));
    let req = SweepRequest { start: Some(0), curve_points: 10, ..SweepRequest::new(compile, data, spec) };
    assert_eq!(run_detail(&req).unwrap().0.report.stats.trades, 1);
}
