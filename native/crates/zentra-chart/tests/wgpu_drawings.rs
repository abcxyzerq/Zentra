use iced::widget::canvas::Frame;
use iced::{Color, Font, Pixels, Renderer, Size};
use iced_core::renderer::Headless;
use iced_wgpu::graphics::geometry::Renderer as GeometryRenderer;
use zentra_chart::drawing_chart;
use zentra_chart::drawings_layer::draw_finished;
use zentra_chart::layout::ChartGeometry;
use zentra_core::{ChartEngine, Ohlcv, SymbolInfo};
use zentra_drawings::{Anchor, Controller, Drawing};

#[tokio::test]
async fn wgpu_renders_a_drawing_inside_its_pane_only() {
    let symbol = SymbolInfo { ticker: "T".into(), description: None, exchange: None, price_precision: 2, tick_size: 0.01 };
    let mut engine = ChartEngine::new(symbol, "60");
    let bars: Vec<Ohlcv> = (0..120)
        .map(|i| Ohlcv { time_ms: i * 3_600_000, open: 100.0, high: 101.0, low: 99.0, close: 100.0, volume: 1.0 })
        .collect();
    engine.set_bars(bars);
    engine.time_scale.fit_content(120, 726.0);
    engine.auto_fit_scales(726.0, 474.0);

    let size = Size::new(800.0, 500.0);
    let geom = ChartGeometry::compute(size, &engine.panes, engine.options.price_scale_position);
    let mut controller = Controller::default();
    let mut line = Drawing::new("hline", vec![Anchor { time_ms: 0, price: 100.0 }]);
    line.style.color = Some("#ff00ff".into());
    line.style.line_width = Some(4.0);
    controller.manager.add(line, None).unwrap();

    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(12.0), None)
        .await
        .expect("wgpu headless renderer should initialize");
    let mut frame = Frame::new(&renderer, size);
    draw_finished(&mut frame, &drawing_chart(&engine, &geom), &controller, &zentra_chart::ChartPalette::dark(), false);
    renderer.draw_geometry(frame.into_geometry());
    let pixels = renderer.screenshot(iced_core::Size::new(800, 500), 1.0, Color::BLACK);

    let (mut inside, mut outside) = (0, 0);
    for (i, px) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let x = (i % 800) as f32;
        // The price badge has its own text pixels; only the drawing colour counts.
        if px[0] > 200 && px[1] < 60 && px[2] > 200 {
            if x < geom.plot_x + geom.plot_width + 1.0 { inside += 1 } else { outside += 1 }
        }
    }
    assert!(inside > 500, "drawing pixels in the pane: {inside}");
    assert_eq!(outside, 0, "drawing pixels on the price axis");
}
