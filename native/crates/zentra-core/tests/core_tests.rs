use std::collections::HashMap;

use zentra_core::{
    BarSeries, BarUpdateAction, ChartEngine, ChartType, IndicatorRegistry, InputValue, Ohlcv,
    PaneLayout, PriceScale, PriceScaleMode, ReplayEngine, ReplayStatus, SymbolInfo, TimeScale,
    compute_heikin_ashi, compute_renko, format_timeframe_label, normalize_timeframe,
    timeframe_to_ms, to_mt5_timeframe,
};

fn make_bar(i: usize, o: f64, h: f64, l: f64, c: f64, v: f64) -> Ohlcv {
    Ohlcv {
        time_ms: 1_700_000_000_000 + (i as i64) * 3_600_000,
        open: o,
        high: h,
        low: l,
        close: c,
        volume: v,
    }
}

fn ramp_bars(n: usize) -> Vec<Ohlcv> {
    (0..n)
        .map(|i| {
            let p = 100.0 + i as f64;
            make_bar(i, p, p + 0.5, p - 0.5, p, 1000.0)
        })
        .collect()
}

fn sine_bars(n: usize) -> Vec<Ohlcv> {
    (0..n)
        .map(|i| {
            let x = i as f64 * 0.25;
            let c = 100.0 + 15.0 * x.sin();
            let o = 100.0 + 15.0 * (x - 0.1).sin();
            let h = o.max(c) + 1.5;
            let l = o.min(c) - 1.5;
            make_bar(i, o, h, l, c, 500.0 + (i % 7) as f64 * 100.0)
        })
        .collect()
}

fn flat_bars(n: usize, price: f64, volume: f64) -> Vec<Ohlcv> {
    (0..n)
        .map(|i| make_bar(i, price, price, price, price, volume))
        .collect()
}

#[test]
fn timeframe_algebra() {
    assert_eq!(normalize_timeframe("M1"), "1");
    assert_eq!(normalize_timeframe("1m"), "1");
    assert_eq!(normalize_timeframe("H1"), "60");
    assert_eq!(normalize_timeframe("1h"), "60");
    assert_eq!(normalize_timeframe("H4"), "240");
    assert_eq!(normalize_timeframe("D1"), "D");
    assert_eq!(normalize_timeframe("W1"), "W");
    assert_eq!(normalize_timeframe("MN1"), "M");
    assert_eq!(normalize_timeframe("1M"), "M");

    assert_eq!(timeframe_to_ms("1"), 60_000);
    assert_eq!(timeframe_to_ms("60"), 3_600_000);
    assert_eq!(timeframe_to_ms("D"), 86_400_000);

    assert_eq!(format_timeframe_label("1"), "1m");
    assert_eq!(format_timeframe_label("60"), "1h");
    assert_eq!(format_timeframe_label("240"), "4h");
    assert_eq!(format_timeframe_label("D"), "1D");
    assert_eq!(format_timeframe_label("W"), "1W");
    assert_eq!(format_timeframe_label("M"), "1M");

    assert_eq!(to_mt5_timeframe("1"), "1");
    assert_eq!(to_mt5_timeframe("5"), "5");
    assert_eq!(to_mt5_timeframe("60"), "60");
    assert_eq!(to_mt5_timeframe("240"), "240");
    assert_eq!(to_mt5_timeframe("D"), "D");
    assert_eq!(to_mt5_timeframe("W"), "W");
    assert_eq!(to_mt5_timeframe("M"), "M");
}

#[test]
fn bar_series_operations_and_transforms() {
    let mut s = BarSeries::new();
    let b1 = make_bar(1, 10.0, 11.0, 9.0, 10.5, 100.0);
    let b2 = make_bar(2, 10.5, 12.0, 10.0, 11.5, 120.0);
    let b2_dup = make_bar(2, 10.5, 12.5, 10.0, 12.0, 150.0);
    s.set_bars(vec![b2, b1, b2_dup]);
    assert_eq!(s.len(), 2);
    assert_eq!(s.last().unwrap().close, 12.0);
    assert_eq!(s.find_index_by_time(b1.time_ms), Some(0));
    assert_eq!(s.find_index_by_time(b2.time_ms), Some(1));

    let b3 = make_bar(3, 12.0, 13.0, 11.5, 12.5, 200.0);
    assert_eq!(s.update_bar(b3), BarUpdateAction::Appended);
    assert_eq!(s.update_bar(b3), BarUpdateAction::Updated);
    assert_eq!(s.update_bar(b1), BarUpdateAction::Ignored);

    let b0 = make_bar(0, 9.0, 10.0, 8.5, 9.5, 80.0);
    assert_eq!(s.prepend_bars(vec![b0, b1]), 1);
    assert_eq!(s.len(), 4);

    let ha = compute_heikin_ashi(s.bars());
    assert_eq!(ha.len(), 4);
    assert!((ha[0].close - (9.0 + 10.0 + 8.5 + 9.5) * 0.25).abs() < 1e-9);

    let renko = compute_renko(&ramp_bars(30), Some(2.0));
    assert!(!renko.is_empty());
    for brick in &renko {
        assert!(((brick.close - brick.open).abs() - 2.0).abs() < 1e-9);
    }
}

#[test]
fn price_and_time_scale_roundtrips() {
    for mode in [
        PriceScaleMode::Linear,
        PriceScaleMode::Logarithmic,
        PriceScaleMode::Percentage,
        PriceScaleMode::Indexed,
    ] {
        let mut ps = PriceScale::new(mode);
        ps.base_value = 100.0;
        ps.fit(80.0, 160.0);
        for &inverted in &[false, true] {
            ps.inverted = inverted;
            for &price in &[85.0, 100.0, 120.0, 155.0] {
                let y = ps.price_to_y(price, 10.0, 400.0);
                let back = ps.y_to_price(y, 10.0, 400.0);
                assert!((back - price).abs() < 1e-3, "mode={mode:?} inverted={inverted} price={price} back={back}");
            }
        }
        let ticks = ps.nice_ticks(400.0);
        assert!(!ticks.is_empty());
    }

    let mut ts = TimeScale::default();
    let x = ts.index_to_x(50.0, 100, 800.0);
    let idx = ts.x_to_index(x, 100, 800.0);
    assert!((idx - 50.0).abs() < 1e-6);

    let anchor_x = 320.0_f32;
    let before = ts.x_to_index(anchor_x, 100, 800.0);
    ts.zoom_at(1.5, anchor_x, 100, 800.0);
    let after = ts.x_to_index(anchor_x, 100, 800.0);
    assert!((before - after).abs() < 1e-6);
}

#[test]
fn pane_layout_and_replay() {
    let mut layout = PaneLayout::new();
    layout.add_pane("rsi-1", 0.3);
    assert!(layout.has_pane("main"));
    assert!(layout.has_pane("rsi-1"));
    assert!(!layout.remove_pane("main"));
    layout.resize_divider(0, 40.0, 500.0);
    let bounds = layout.compute_bounds(500.0);
    assert_eq!(bounds.len(), 2);
    assert!((bounds[1].top + bounds[1].height - 500.0).abs() < 1e-3);

    let bars = ramp_bars(10);
    let mut replay = ReplayEngine::new();
    assert_eq!(replay.status(), ReplayStatus::Idle);
    replay.start_at_index(4, bars.len());
    assert_eq!(replay.visible_bars(&bars).len(), 5);
    assert!(replay.step_forward(2, bars.len()));
    assert_eq!(replay.visible_bars(&bars).len(), 7);
    assert!(replay.step_back(1));
    assert_eq!(replay.visible_bars(&bars).len(), 6);
    replay.play();
    assert_eq!(replay.status(), ReplayStatus::Playing);
    replay.pause();
    assert_eq!(replay.status(), ReplayStatus::Paused);
    replay.exit();
    assert_eq!(replay.status(), ReplayStatus::Idle);
}

#[test]
fn every_indicator_is_finite_on_edge_datasets() {
    let reg = IndicatorRegistry::new();

    let empty: Vec<Ohlcv> = Vec::new();
    let one = ramp_bars(1);
    let two = ramp_bars(2);
    let flat = flat_bars(80, 100.0, 1000.0);
    let zero_vol = flat_bars(80, 100.0, 0.0);
    let ramp = ramp_bars(120);
    let sine = sine_bars(120);

    let datasets: &[(&str, &[Ohlcv])] = &[
        ("empty", &empty),
        ("1-bar", &one),
        ("2-bar", &two),
        ("flat", &flat),
        ("zero-vol", &zero_vol),
        ("ramp", &ramp),
        ("sine", &sine),
    ];

    for desc in reg.list() {
        let inputs = reg.default_inputs(desc.id).unwrap();
        for &(name, data) in datasets {
            let out = reg.compute(desc.id, data, &inputs).unwrap();
            for plot in &out.plots {
                assert_eq!(
                    plot.values.len(),
                    data.len(),
                    "indicator {} on {} plot {} length mismatch",
                    desc.id,
                    name,
                    plot.id
                );
                for (i, val) in plot.values.iter().enumerate() {
                    if let Some(v) = val {
                        assert!(
                            v.is_finite(),
                            "non-finite value in {} ({}) plot {} at {}: {}",
                            desc.id,
                            name,
                            plot.id,
                            i,
                            v
                        );
                    }
                }
            }
            for line in &out.lines {
                assert!(line.x1.is_finite() && line.y1.is_finite());
                assert!(line.x2.is_finite() && line.y2.is_finite());
            }
        }
    }
}

#[test]
fn exact_indicator_formulas() {
    let reg = IndicatorRegistry::new();
    let ramp = ramp_bars(60);

    // SMA(3) on 100, 101, 102 == 101
    let mut sma_in = HashMap::new();
    sma_in.insert("length".to_string(), InputValue::Int(3));
    let sma_out = reg.compute("sma", &ramp, &sma_in).unwrap();
    assert!((sma_out.plots[0].values[2].unwrap() - 101.0).abs() < 1e-9);

    // ZigZag on sine wave emits line segments between bars
    let sine = sine_bars(150);
    let zz_in = reg.default_inputs("zigzag").unwrap();
    let zz_out = reg.compute("zigzag", &sine, &zz_in).unwrap();
    assert!(!zz_out.lines.is_empty());
    assert!(zz_out.lines.iter().all(|l| !l.x_is_time));

    // RSI on strictly rising bars should be 100 after warmup
    let rsi_in = reg.default_inputs("rsi").unwrap();
    let rsi_out = reg.compute("rsi", &ramp, &rsi_in).unwrap();
    assert!((rsi_out.plots[0].values[59].unwrap() - 100.0).abs() < 1e-9);
}

#[test]
fn fractals_mark_confirmed_turns() {
    let reg = IndicatorRegistry::new();
    let marked = |highs: &[f64]| {
        let bars: Vec<Ohlcv> = highs.iter().enumerate().map(|(i, &h)| Ohlcv { time_ms: i as i64, open: h, high: h, low: h - 20.0, close: h, volume: 1.0 }).collect();
        let out = reg.compute("williams-fractal", &bars, &reg.default_inputs("williams-fractal").unwrap()).unwrap();
        let at = |k: usize| out.plots[k].values.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))).collect::<Vec<_>>();
        (at(0), at(1))
    };
    let none = Vec::new;
    assert_eq!(marked(&[1.0, 2.0, 5.0, 3.0, 2.0, 2.5]), (vec![(2, 5.0)], none()));
    assert_eq!(marked(&[5.0, 4.0, 1.0, 2.0, 3.0, 3.0]), (none(), vec![(2, -19.0)]));
    // The second bar after the turn still forms.
    assert_eq!(marked(&[1.0, 2.0, 5.0, 3.0, 2.0]), (none(), none()));
    // One mark for equal highs, on the last; a flat start has nothing before it.
    assert_eq!(marked(&[1.0, 2.0, 5.0, 5.0, 3.0, 2.0, 2.0]).0, vec![(3, 5.0)]);
    assert_eq!(marked(&[5.0, 5.0, 5.0, 3.0, 2.0, 2.0]).0, none());
    assert_eq!(marked(&[1.0, 2.0]), (none(), none()));
}

#[test]
fn engine_integration_and_50k_sanity() {
    let mut engine = ChartEngine::new(
        SymbolInfo {
            ticker: "EURUSD".to_string(),
            price_precision: 5,
            tick_size: 0.00001,
            ..Default::default()
        },
        "H1",
    );
    assert_eq!(engine.timeframe, "60");
    assert_eq!(engine.symbol.format_price(1.23456), "1.23456");

    engine.set_bars(sine_bars(120));
    let vis = engine.replay.visible_bars(engine.series.bars());
    engine.indicators.add("sma", Some("main"), None, vis);
    engine.indicators.add("rsi", Some("rsi-pane"), None, vis);
    engine.panes.add_pane("rsi-pane", 0.3);
    engine.auto_fit_scales(800.0, 600.0);

    assert!(engine.price_scales.get("main").unwrap().max > engine.price_scales.get("main").unwrap().min);
    assert!(engine.price_scales.contains_key("rsi-pane"));

    engine.set_chart_type(ChartType::HeikinAshi);
    assert_eq!(engine.display_bars().len(), 120);

    // 50,000-bar compute sanity check
    let big = sine_bars(50_000);
    let reg = IndicatorRegistry::new();
    let sma_in = reg.default_inputs("sma").unwrap();
    let out = reg.compute("sma", &big, &sma_in).unwrap();
    assert_eq!(out.plots[0].values.len(), 50_000);
    assert!(out.plots[0].values[49_999].unwrap().is_finite());
}
