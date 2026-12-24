//! Checks for the Phase 6A/6B review (gemini-review-phase6ab.md). Section numbers match the
//! report. Every test states the behaviour that is expected; each one failed when the report
//! was written.


use zentra_core::*;

const HOUR: i64 = 3_600_000;
/// 2026-01-05 00:00 UTC
const T0: i64 = 1_767_571_200_000;

/// The same bars were given to `src/core/indicators` to get the reference values below.
fn wave(n: usize) -> Vec<Ohlcv> {
    let c = |k: f64| 100.0 + 10.0 * (k * 0.11).sin() + 4.0 * (k * 0.37).sin() + k * 0.02;
    (0..n)
        .map(|i| {
            let k = i as f64;
            let (open, close) = (c(k - 1.0), c(k));
            Ohlcv {
                time_ms: T0 + i as i64 * HOUR,
                open,
                high: open.max(close) + 0.5 + 0.3 * k.sin(),
                low: open.min(close) - 0.5 - 0.3 * k.cos(),
                close,
                volume: 1000.0 + 500.0 * (k * 0.7).sin(),
            }
        })
        .collect()
}

fn engine_with(bars: Vec<Ohlcv>) -> ChartEngine {
    let symbol = SymbolInfo { ticker: "EURUSDm".into(), price_precision: 5, tick_size: 0.00001, ..Default::default() };
    let mut engine = ChartEngine::new(symbol, "60");
    engine.set_bars(bars);
    engine
}

#[test]
fn s1_3_timeframe_keys_are_the_ones_the_expert_advisor_accepts() {
    // ParseTimeframe in desktop/mt5/ZentraBridge.mq5
    for (app, ea) in [("1", "1"), ("15", "15"), ("60", "60"), ("240", "240"), ("1D", "D"), ("1W", "W"), ("1M", "M")] {
        assert_eq!(to_mt5_timeframe(app), ea);
    }
}

// 4. Indicators

#[test]
fn s5_2_auto_scale_covers_the_visible_renko_bricks() {
    let mut engine = engine_with(wave(300));
    engine.set_chart_type(ChartType::Renko);
    engine.time_scale.pan_px(1500.0);
    engine.auto_fit_scales(800.0, 400.0);
    let bricks = engine.display_bars();
    let (from, to) = engine.time_scale.visible_range(bricks.len(), 800.0);
    let scale = &engine.price_scales["main"];
    for b in &bricks[from..=to] {
        assert!(b.low >= scale.min && b.high <= scale.max, "brick {b:?} is outside {}..{}", scale.min, scale.max);
    }
}

#[test]
fn s5_4_a_new_bar_does_not_move_the_history_the_user_looks_at() {
    let mut engine = engine_with(wave(300));
    engine.time_scale.pan_px(900.0);
    let before = engine.time_scale.index_to_x(150.0, engine.visible_bars().len(), 800.0);
    let mut next = *engine.series.last().unwrap();
    next.time_ms += HOUR;
    engine.update_bar(next);
    let after = engine.time_scale.index_to_x(150.0, engine.visible_bars().len(), 800.0);
    assert_eq!(before, after);
}

#[test]
fn s5_5_the_chart_cannot_be_dragged_out_of_view() {
    let mut engine = engine_with(wave(300));
    engine.time_scale.pan_px(1_000_000.0);
    // Any operation that knows the plot width may apply the limit.
    engine.auto_fit_scales(800.0, 400.0);
    let first = engine.time_scale.index_to_x(0.0, 300, 800.0);
    let last = engine.time_scale.index_to_x(299.0, 300, 800.0);
    assert!(first < 800.0 && last > 0.0, "bars are at x {first}..{last}");
}

#[test]
fn s5_6_loading_older_bars_keeps_the_replay_position() {
    let all = wave(300);
    let mut engine = engine_with(all[100..].to_vec());
    engine.replay.start_at_index(50, 200);
    let before = engine.visible_bars().last().unwrap().time_ms;
    engine.prepend_bars(all[..100].to_vec());
    assert_eq!(engine.visible_bars().last().unwrap().time_ms, before);
}

#[test]
fn s5_7_a_flat_price_gets_a_sensible_axis() {
    let mut bar = wave(1)[0];
    (bar.open, bar.high, bar.low, bar.close) = (1.08, 1.08, 1.08, 1.08);
    let mut engine = engine_with(vec![bar]);
    engine.auto_fit_scales(800.0, 400.0);
    let scale = &engine.price_scales["main"];
    assert!(scale.max - scale.min < 0.3, "axis runs from {} to {}", scale.min, scale.max);
}
