use iced::widget::canvas::Frame;
use iced::{Color, Font, Pixels, Renderer, Size};
use iced_core::renderer::Headless;
use iced_wgpu::graphics::geometry::Renderer as GeometryRenderer;
use zentra_chart::layout::ChartGeometry;
use zentra_chart::painters::{
    draw_axes_layer, draw_bg_and_grid_layer, draw_overlay_hud_layer, draw_overlay_lines_layer,
    draw_plots, draw_series_layer,
};
use zentra_chart::palette::ChartPalette;
use zentra_chart::widget::CrosshairState;
use zentra_core::{ChartEngine, ChartType, Ohlcv, SymbolInfo};

fn make_test_engine() -> ChartEngine {
    let mut engine = ChartEngine::new(
        SymbolInfo {
            ticker: "EURUSD".to_string(),
            description: None,
            exchange: None,
            price_precision: 5,
            tick_size: 0.00001,
        },
        "60",
    );

    let mut bars = Vec::with_capacity(120);
    let mut price = 1.0800_f64;
    for i in 0..120 {
        let wave = ((i as f64) * 0.25).sin() * 0.0018;
        let open = price;
        let delta = if i % 2 == 0 { 0.0012 } else { -0.0010 } + wave * 0.2;
        let close = (open + delta).max(1.05);
        let high = open.max(close) + 0.0006;
        let low = open.min(close) - 0.0006;
        bars.push(Ohlcv {
            time_ms: 1_700_000_000_000 + (i as i64) * 3_600_000,
            open,
            high,
            low,
            close,
            volume: 150.0 + (i as f64) * 2.0,
        });
        price = close;
    }

    engine.set_bars(bars);

    // Add EMA overlay on main pane and RSI oscillator in a second pane.
    let display_bars = engine.display_bars_ref().to_vec();
    let _ = engine.indicators.add("ema", Some("main"), Some([("color".to_string(), zentra_core::InputValue::Color("#ff6d00".into()))].into()), &display_bars);
    engine.panes.add_pane("rsi_pane", 0.35);
    let _ = engine.indicators.add("rsi", Some("rsi_pane"), Some(["color", "oversoldColor", "overboughtColor"].map(|k| (k.to_string(), zentra_core::InputValue::Color("#7e57c2".into()))).into()), &display_bars);

    engine.time_scale.fit_content(120, 726.0);
    engine.auto_fit_scales(726.0, 474.0);
    engine
}

fn color_dist(r1: u8, g1: u8, b1: u8, target: Color) -> f32 {
    let tr = (target.r * 255.0).round();
    let tg = (target.g * 255.0).round();
    let tb = (target.b * 255.0).round();
    let dr = r1 as f32 - tr;
    let dg = g1 as f32 - tg;
    let db = b1 as f32 - tb;
    (dr * dr + dg * dg + db * db).sqrt()
}

#[tokio::test]
async fn wgpu_renders_candles_and_indicators_above_background() {
    let size = Size::new(800.0, 500.0);
    let engine = make_test_engine();
    let palette = ChartPalette::dark();
    let geom = ChartGeometry::compute(size, &engine.panes, engine.options.price_scale_position);
    let crosshair = CrosshairState {
        visible: true,
        x: 360.0,
        y: 180.0,
        pane_id: "main".to_string(),
        bar_index: Some(60),
        time_ms: engine.visible_bars().get(60).map(|b| b.time_ms),
        price: engine.visible_bars().get(60).map(|b| b.close),
    };

    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(12.0), None)
        .await
        .expect("wgpu headless renderer should initialize");

    let mut bg_frame = Frame::new(&renderer, size);
    draw_bg_and_grid_layer(&mut bg_frame, &engine, &geom, &palette);
    renderer.draw_geometry(bg_frame.into_geometry());

    let mut series_frame = Frame::new(&renderer, size);
    draw_series_layer(&mut series_frame, &engine, &geom, &palette);
    engine.indicators.list().iter().for_each(|i| draw_plots(&mut series_frame, i, &engine, &geom, &palette));
    renderer.draw_geometry(series_frame.into_geometry());

    let mut axes_frame = Frame::new(&renderer, size);
    draw_axes_layer(&mut axes_frame, &engine, &geom, &palette);
    renderer.draw_geometry(axes_frame.into_geometry());

    let mut overlay_lines_frame = Frame::new(&renderer, size);
    draw_overlay_lines_layer(&mut overlay_lines_frame, &engine, &geom, &crosshair, &palette);
    renderer.draw_geometry(overlay_lines_frame.into_geometry());

    let mut overlay_hud_frame = Frame::new(&renderer, size);
    draw_overlay_hud_layer(&mut overlay_hud_frame, &engine, &geom, &crosshair, &palette);
    renderer.draw_geometry(overlay_hud_frame.into_geometry());

    let pixels = renderer.screenshot(iced_core::Size::new(800, 500), 1.0, Color::BLACK);
    assert_eq!(pixels.len(), 800 * 500 * 4);

    let ema_color = Color::from_rgb8(0xff, 0x6d, 0x00);
    let rsi_color = Color::from_rgb8(0x7e, 0x57, 0xc2);

    let main_bottom = geom.panes[0].top + geom.panes[0].height;
    let rsi_top = geom.panes[1].top;
    let rsi_bottom = rsi_top + geom.panes[1].height;

    let mut bull_count = 0usize;
    let mut bear_count = 0usize;
    let mut ema_pixels = 0usize;
    let mut rsi_pixels = 0usize;

    for (i, px) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let y = (i / 800) as f32;
        let (r, g, b) = (px[0], px[1], px[2]);
        if color_dist(r, g, b, palette.bull) < 25.0 {
            bull_count += 1;
        }
        if color_dist(r, g, b, palette.bear) < 25.0 {
            bear_count += 1;
        }
        if y < main_bottom && color_dist(r, g, b, ema_color) < 40.0 {
            ema_pixels += 1;
        }
        if y >= rsi_top && y < rsi_bottom && color_dist(r, g, b, rsi_color) < 40.0 {
            rsi_pixels += 1;
        }
    }

    println!(
        "wgpu pixel counts: bull={bull_count}, bear={bear_count}, ema={ema_pixels}, rsi={rsi_pixels}"
    );
    assert!(bull_count > 100, "expected >100 bull pixels, got {bull_count}");
    assert!(bear_count > 100, "expected >100 bear pixels, got {bear_count}");
    assert!(ema_pixels > 30, "expected >30 EMA orange pixels in main pane, got {ema_pixels}");
    assert!(rsi_pixels > 30, "expected >30 RSI purple pixels in lower pane, got {rsi_pixels}");
}

#[tokio::test]
async fn wgpu_renko_renders_bricks_and_indicators_inside_pane() {
    let size = Size::new(800.0, 500.0);
    let mut engine = ChartEngine::new(
        SymbolInfo {
            ticker: "XAUUSD".to_string(),
            description: None,
            exchange: None,
            price_precision: 2,
            tick_size: 0.01,
        },
        "60",
    );
    let mut bars = Vec::with_capacity(300);
    let mut price = 2000.0_f64;
    for i in 0..300 {
        let wave = ((i as f64) * 0.14).sin() * 4.5 + ((i as f64) * 0.05).cos() * 2.0;
        let open = price;
        let close = (open + wave * 0.6).max(1800.0);
        let high = open.max(close) + 1.5;
        let low = open.min(close) - 1.5;
        bars.push(Ohlcv {
            time_ms: 1_700_000_000_000 + (i as i64) * 3_600_000,
            open,
            high,
            low,
            close,
            volume: 200.0,
        });
        price = close;
    }
    engine.set_bars(bars);
    engine.set_chart_type(ChartType::Renko);

    let display_bars = engine.display_bars_ref().to_vec();
    let _ = engine.indicators.add("ema", Some("main"), Some([("color".to_string(), zentra_core::InputValue::Color("#ff6d00".into()))].into()), &display_bars);
    engine.panes.add_pane("rsi_pane", 0.35);
    let _ = engine.indicators.add("rsi", Some("rsi_pane"), Some(["color", "oversoldColor", "overboughtColor"].map(|k| (k.to_string(), zentra_core::InputValue::Color("#7e57c2".into()))).into()), &display_bars);

    let brick_count = engine.display_bars_ref().len();
    assert!(brick_count > 10, "expected >10 renko bricks, got {brick_count}");
    engine.time_scale.fit_content(brick_count, 726.0);
    engine.auto_fit_scales(726.0, 474.0);

    let palette = ChartPalette::dark();
    let geom = ChartGeometry::compute(size, &engine.panes, engine.options.price_scale_position);
    let crosshair = CrosshairState::default();

    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(12.0), None)
        .await
        .expect("wgpu headless renderer should initialize");

    let mut bg_frame = Frame::new(&renderer, size);
    draw_bg_and_grid_layer(&mut bg_frame, &engine, &geom, &palette);
    renderer.draw_geometry(bg_frame.into_geometry());

    let mut series_frame = Frame::new(&renderer, size);
    draw_series_layer(&mut series_frame, &engine, &geom, &palette);
    engine.indicators.list().iter().for_each(|i| draw_plots(&mut series_frame, i, &engine, &geom, &palette));
    renderer.draw_geometry(series_frame.into_geometry());

    let mut axes_frame = Frame::new(&renderer, size);
    draw_axes_layer(&mut axes_frame, &engine, &geom, &palette);
    renderer.draw_geometry(axes_frame.into_geometry());

    let mut overlay_lines_frame = Frame::new(&renderer, size);
    draw_overlay_lines_layer(&mut overlay_lines_frame, &engine, &geom, &crosshair, &palette);
    renderer.draw_geometry(overlay_lines_frame.into_geometry());

    let mut overlay_hud_frame = Frame::new(&renderer, size);
    draw_overlay_hud_layer(&mut overlay_hud_frame, &engine, &geom, &crosshair, &palette);
    renderer.draw_geometry(overlay_hud_frame.into_geometry());

    let pixels = renderer.screenshot(iced_core::Size::new(800, 500), 1.0, Color::BLACK);
    let ema_color = Color::from_rgb8(0xff, 0x6d, 0x00);
    let rsi_color = Color::from_rgb8(0x7e, 0x57, 0xc2);

    let main_bottom = geom.panes[0].top + geom.panes[0].height;
    let rsi_top = geom.panes[1].top;
    let rsi_bottom = rsi_top + geom.panes[1].height;

    let mut bull_count = 0usize;
    let mut bear_count = 0usize;
    let mut ema_pixels = 0usize;
    let mut rsi_pixels = 0usize;
    let mut out_of_pane_brick_pixels = 0usize;

    for (i, px) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let x = (i % 800) as f32;
        let y = (i / 800) as f32;
        let (r, g, b) = (px[0], px[1], px[2]);
        let is_bull = color_dist(r, g, b, palette.bull) < 25.0;
        let is_bear = color_dist(r, g, b, palette.bear) < 25.0;
        if is_bull {
            bull_count += 1;
        }
        if is_bear {
            bear_count += 1;
        }
        if (is_bull || is_bear) && x < geom.plot_x + geom.plot_width && y >= main_bottom {
            out_of_pane_brick_pixels += 1;
        }
        if y < main_bottom && color_dist(r, g, b, ema_color) < 40.0 {
            ema_pixels += 1;
        }
        if y >= rsi_top && y < rsi_bottom && color_dist(r, g, b, rsi_color) < 40.0 {
            rsi_pixels += 1;
        }
    }

    println!(
        "wgpu renko pixel counts: bricks={brick_count}, bull={bull_count}, bear={bear_count}, ema={ema_pixels}, rsi={rsi_pixels}, out_of_pane={out_of_pane_brick_pixels}"
    );
    assert!(bull_count > 100, "expected >100 renko bull pixels, got {bull_count}");
    assert!(bear_count > 100, "expected >100 renko bear pixels, got {bear_count}");
    assert!(
        ema_pixels > 30,
        "expected >30 EMA orange pixels in main pane on renko chart, got {ema_pixels}"
    );
    assert!(
        rsi_pixels > 30,
        "expected >30 RSI purple pixels in lower pane on renko chart, got {rsi_pixels}"
    );
    assert_eq!(
        out_of_pane_brick_pixels, 0,
        "expected 0 renko brick pixels below main pane, got {out_of_pane_brick_pixels}"
    );
}

#[tokio::test]
async fn hollow_candles_and_ohlc_bars_follow_the_candle_switches() {
    let size = Size::new(800.0, 500.0);
    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(12.0), None).await.expect("a renderer");
    let mark = Color::from_rgb8(0xff, 0x00, 0xff);
    let none = Color::TRANSPARENT;
    let mut marked = |kind: ChartType, set: &dyn Fn(&mut ChartPalette)| {
        let mut engine = make_test_engine();
        engine.set_chart_type(kind);
        let mut palette = ChartPalette::dark();
        set(&mut palette);
        let geom = ChartGeometry::compute(size, &engine.panes, engine.options.price_scale_position);
        let mut frame = Frame::new(&renderer, size);
        draw_series_layer(&mut frame, &engine, &geom, &palette);
        iced_core::Renderer::reset(&mut renderer, iced_core::Rectangle::with_size(size));
        renderer.draw_geometry(frame.into_geometry());
        let pixels = renderer.screenshot(iced_core::Size::new(800, 500), 1.0, Color::BLACK);
        pixels.as_chunks::<4>().0.iter().filter(|px| color_dist(px[0], px[1], px[2], mark) < 60.0).count()
    };
    for kind in [ChartType::HollowCandle, ChartType::Bar] {
        assert!(marked(kind, &|p| (p.wick_up, p.wick_down) = (mark, mark)) > 50, "{kind:?} wick on");
        assert_eq!(marked(kind, &|p| (p.wick_up, p.wick_down) = (none, none)), 0, "{kind:?} wick off");
    }
    assert!(marked(ChartType::HollowCandle, &|p| (p.edge_up, p.edge_down) = (mark, mark)) > 50, "borders");
    // The falling candle's fill follows the body switch.
    assert!(marked(ChartType::HollowCandle, &|p| p.body_down = mark) > 50, "body on");
    assert_eq!(marked(ChartType::HollowCandle, &|p| p.body_down = none), 0, "body off");
}
