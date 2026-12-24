#![allow(dead_code)]
use zentra_core::{ChartEngine, Ohlcv, SymbolInfo};
use zentra_drawings::{Anchor, Chart, PaneRect, Rect, View};

pub const T0: i64 = 1_700_000_000_000;
pub const HOUR: i64 = 3_600_000;

pub fn bars(n: i64) -> Vec<Ohlcv> {
    (0..n)
        .map(|i| {
            let p = 100.0 + (i as f64 * 0.2).sin() * 5.0;
            Ohlcv { time_ms: T0 + i * HOUR, open: p, high: p + 1.0, low: p - 1.0, close: p + 0.5, volume: 10.0 + (i % 7) as f64 }
        })
        .collect()
}

pub fn engine_with(data: Vec<Ohlcv>) -> ChartEngine {
    let symbol = SymbolInfo { ticker: "TEST".into(), description: None, exchange: None, price_precision: 2, tick_size: 0.01 };
    let mut e = ChartEngine::new(symbol, "60");
    e.set_bars(data);
    e.auto_fit_scales(800.0, 600.0);
    let s = e.price_scale_mut("main");
    s.auto_scale = false;
    s.min = 80.0;
    s.max = 120.0;
    e
}

pub fn engine() -> ChartEngine {
    engine_with(bars(200))
}

pub fn chart(engine: &ChartEngine) -> Chart<'_> {
    Chart { engine, panes: vec![PaneRect { id: "main".into(), rect: Rect { x: 0.0, y: 0.0, w: 800.0, h: 600.0 } }] }
}

pub fn view(engine: &ChartEngine) -> View<'_> {
    chart(engine).view("main").unwrap()
}

/// Anchor `back` bars before the last one.
pub fn at(back: i64, price: f64) -> Anchor {
    Anchor { time_ms: T0 + (199 - back) * HOUR, price }
}
