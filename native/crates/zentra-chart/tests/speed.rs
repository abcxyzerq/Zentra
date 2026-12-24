//! Cost of eight charts of 5,000 bars. Run with `--release -- --ignored --nocapture`.

use std::time::Instant;

use iced::widget::canvas::Frame;
use iced::{Font, Pixels, Renderer, Size};
use iced_core::renderer::Headless;
use zentra_chart::layout::ChartGeometry;
use zentra_chart::{ChartPalette, CrosshairState};
use zentra_chart::painters::{draw_axes_layer, draw_bg_and_grid_layer, draw_overlay_hud_layer, draw_overlay_lines_layer, draw_series_layer};
use zentra_core::{ChartEngine, Ohlcv, SymbolInfo};

#[tokio::test]
#[ignore = "timing"]
async fn eight_charts_of_five_thousand_bars() {
    let symbol = SymbolInfo { ticker: "T".into(), description: None, exchange: None, price_precision: 5, tick_size: 0.00001 };
    let bars: Vec<Ohlcv> = (0..5000)
        .map(|i| {
            let p = 1.1 + (i as f64 * 0.05).sin() * 0.01;
            Ohlcv { time_ms: i * 3_600_000, open: p, high: p + 0.001, low: p - 0.001, close: p + 0.0005, volume: 100.0 }
        })
        .collect();
    let size = Size::new(350.0, 400.0);
    let charts: Vec<(ChartEngine, ChartGeometry)> = (0..8)
        .map(|_| {
            let mut engine = ChartEngine::new(symbol.clone(), "60");
            engine.set_bars(bars.clone());
            let geom = ChartGeometry::compute(size, &engine.panes, engine.options.price_scale_position);
            engine.time_scale.fit_content(5000, geom.plot_width);
            engine.auto_fit_scales(geom.plot_width, geom.plot_height);
            (engine, geom)
        })
        .collect();
    let renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(12.0), None).await.expect("headless renderer");
    let palette = ChartPalette::dark();
    let crosshair = CrosshairState {
        visible: true,
        x: 100.0,
        y: 100.0,
        pane_id: "main".into(),
        bar_index: Some(2500),
        time_ms: Some(2500 * 3_600_000),
        price: Some(1.1),
    };
    let rounds = 50;

    let start = Instant::now();
    for _ in 0..rounds {
        for (engine, geom) in &charts {
            let mut frame = Frame::new(&renderer, size);
            draw_overlay_lines_layer(&mut frame, engine, geom, &crosshair, &palette);
            draw_overlay_hud_layer(&mut frame, engine, geom, &crosshair, &palette);
            std::hint::black_box(frame.into_geometry());
        }
    }
    println!("crosshair layers, 8 charts: {:.3} ms", start.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds));

    let start = Instant::now();
    for _ in 0..rounds {
        for (engine, geom) in &charts {
            let mut frame = Frame::new(&renderer, size);
            draw_bg_and_grid_layer(&mut frame, engine, geom, &palette);
            draw_series_layer(&mut frame, engine, geom, &palette);
            draw_axes_layer(&mut frame, engine, geom, &palette);
            std::hint::black_box(frame.into_geometry());
        }
    }
    println!("full redraw, 8 charts: {:.3} ms", start.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds));
}
