//! Checks for the Phase 6A/6B review (gemini-review-phase6ab.md). Section numbers match the
//! report. Every test states the behaviour that is expected; each one failed when the report
//! was written.

use zentra_chart::*;
use zentra_core::{ChartEngine, Ohlcv, SymbolInfo};

/// Price rises, so the oldest bars on screen have the lowest prices.
fn engine() -> ChartEngine {
    let mut engine = ChartEngine::new(SymbolInfo::default(), "60");
    engine.set_bars(
        (0..400)
            .map(|i| {
                let p = 100.0 + i as f64;
                Ohlcv { time_ms: i * 3_600_000, open: p, high: p + 1.0, low: p - 1.0, close: p, volume: 1.0 }
            })
            .collect(),
    );
    engine
}

fn pan(engine: &mut ChartEngine, view: &mut ChartViewState, delta_y: f32, plot_width: f32) {
    let event = ChartInteraction::PanPlot { delta_x: 0.0, delta_y, plot_width, plot_height: 600.0 };
    apply_interaction(engine, view, event);
}

#[test]
fn s5_1_resetting_the_price_axis_fits_the_bars_on_screen() {
    let (mut engine, mut view) = (engine(), ChartViewState::default());
    pan(&mut engine, &mut view, 0.0, 1600.0);
    apply_interaction(&mut engine, &mut view, ChartInteraction::ResetPriceScale { pane_id: "main".into() });
    let (from, _) = engine.time_scale.visible_range(400, 1600.0);
    let low = engine.visible_bars()[from].low;
    let min = engine.price_scales["main"].min;
    assert!(min <= low, "the axis starts at {min}, but a bar on screen reaches {low}");
}

#[test]
fn s5_3_a_vertical_drag_follows_the_pointer_when_there_is_an_indicator_pane() {
    let (mut engine, mut view) = (engine(), ChartViewState::default());
    engine.panes.add_pane("rsi-1", 1.0);
    engine.auto_fit_scales(800.0, 600.0);
    engine.price_scale_mut("main").auto_scale = false;
    let height = engine.panes.compute_bounds(600.0)[0].height;
    let before = engine.price_scales["main"].price_to_y(450.0, 0.0, height);
    pan(&mut engine, &mut view, 60.0, 800.0);
    let after = engine.price_scales["main"].price_to_y(450.0, 0.0, height);
    assert!((after - before - 60.0).abs() < 1.0, "the pointer moved 60 px, the chart {} px", after - before);
}

#[test]
fn a_drag_past_the_limit_comes_back_only_where_the_pointer_does() {
    let (mut engine, mut view) = (engine(), ChartViewState::default());
    let step = |engine: &mut ChartEngine, view: &mut ChartViewState, delta_x: f32| {
        apply_interaction(engine, view, ChartInteraction::PanPlot { delta_x, delta_y: 0.0, plot_width: 800.0, plot_height: 600.0 });
    };
    apply_interaction(&mut engine, &mut view, ChartInteraction::Pressed { hide_crosshair: false });
    let start = engine.time_scale.right_offset;
    step(&mut engine, &mut view, -100_000.0);
    let limit = engine.time_scale.right_offset;
    step(&mut engine, &mut view, 100.0);
    assert_eq!(engine.time_scale.right_offset, limit, "the pointer is still past the limit");
    step(&mut engine, &mut view, 99_900.0);
    assert!((engine.time_scale.right_offset - start).abs() < 1e-6);
    apply_interaction(&mut engine, &mut view, ChartInteraction::Released);
    // A move without a press counts from where the chart is.
    step(&mut engine, &mut view, -10.0);
    assert!(engine.time_scale.right_offset > start);
}

#[test]
fn a_chart_can_be_zoomed_until_two_bars_fill_it_and_moved_until_two_are_left() {
    let (mut engine, mut view) = (engine(), ChartViewState::default());
    let zoom = |engine: &mut ChartEngine, view: &mut ChartViewState, factor| {
        apply_interaction(engine, view, ChartInteraction::ZoomTime { factor, anchor_x: 800.0, plot_width: 800.0 });
    };
    zoom(&mut engine, &mut view, 1e6);
    assert_eq!(engine.time_scale.bar_spacing, 400.0);
    zoom(&mut engine, &mut view, 1e-9);
    assert_eq!(engine.time_scale.bar_spacing, 0.5);
    pan(&mut engine, &mut view, 0.0, 800.0);
    apply_interaction(&mut engine, &mut view, ChartInteraction::PanPlot { delta_x: 1e7, delta_y: 0.0, plot_width: 800.0, plot_height: 600.0 });
    assert_eq!(engine.time_scale.right_offset, 2.0 - 400.0);
}
