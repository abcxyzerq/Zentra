//! The pictures on the cards of the Indicators dialog. To take them anew, after an indicator was
//! added or draws differently: `cargo test -p zentra-app --bin zentra-native take_pictures`, with
//! `ZENTRA_INDICATOR_PICTURES` set to `all` or to ids with commas between.

use std::path::PathBuf;

use iced::Size;
use serde_json::{Value, json};
use zentra_chart::layout::{PRICE_AXIS_WIDTH, TIME_AXIS_HEIGHT};
use zentra_chart::chart_canvas;
use zentra_backend::mt5_client::FeedBar;
use zentra_core::Ohlcv;

use crate::backtest_results_test::{draw_at, renderer};
use crate::feed::FeedEvent;
use crate::state::{App, DataSource, Message, study_app};

/// Pixels to the unit: sharp on a screen at 150 %.
const SCALE: f32 = 1.5;
/// The plot of a picture; the axes are cut off.
const PLOT: Size = Size::new(280.0, 160.0);

fn ids(app: &App) -> Vec<String> {
    let own = study_app::descriptors().iter().map(|d| d.type_id.to_string());
    app.engine.indicators.registry().list().iter().map(|d| d.id.to_string()).chain(own).collect()
}

/// Pictures of this computer's own indicators lie with them, outside git.
fn file(id: &str, look: &str) -> PathBuf {
    let dir = if study_app::is_local(id) { "../zentra-indicators/src/local/pictures" } else { "assets/indicators" };
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(dir).join(format!("{id}-{look}.png"))
}

/// What shows an indicator at its best where its defaults do not: the timeframe, the room right of
/// the last bar, how far the price range grows, and inputs.
fn staging(id: &str) -> (&'static str, f64, f64, Value) {
    match id {
        "zigzag" => ("60", 2.0, 1.0, json!({ "deviation": 1.0 })),
        "smt-divergence" => ("60", -64.0, 1.9, json!({ "remove_broken": false })),
        "htf-candles" => ("15", 36.0, 1.6, json!({ "htf1_show": false, "htf2_show": false, "htf3_max": 5, "htf_4": "120", "htf4_max": 3, "htf5_show": false, "htf6_show": false, "offset": 5, "htf_buffer": 5, "htf_timer_show": false, "htf_label_size": "small", "label_position": "Top" })),
        "desktop.session-levels" => ("30", 2.0, 1.0, json!({ "show_d_open": true, "dhl": true, "ds": true })),
        "desktop.session-volume-profile" => ("30", 2.0, 1.0, json!({})),
        "desktop.opening-gaps" => ("15", 14.0, 1.0, json!({ "i_NDOG_settings_max_count": 2 })),
        "killzones" => ("15", 2.0, 1.4, json!({})),
        "macros" => ("15", 2.0, 1.4, json!({ "gap": 8 })),
        _ if study_app::descriptor(id).is_some() => ("15", 2.0, 1.0, json!({})),
        _ => ("60", 2.0, 1.0, json!({})),
    }
}

/// On whole quarters of an hour, the market closed from 17:00 to 18:00 New York, and opened away from its close.
fn with_gaps(bars: &[Ohlcv]) -> Vec<Ohlcv> {
    const HOUR: i64 = 3_600_000;
    let mut shift = 0.0;
    let mut out = Vec::new();
    for b in bars {
        let time_ms = b.time_ms - b.time_ms % (HOUR / 4);
        // The sample ends in February: New York is five hours behind.
        let of_day = (time_ms - 5 * HOUR).rem_euclid(24 * HOUR);
        if of_day == 18 * HOUR {
            shift += if (time_ms / (24 * HOUR)) % 2 == 0 { 0.0016 } else { -0.0016 };
        }
        if of_day / HOUR != 17 {
            out.push(Ohlcv { time_ms, open: b.open + shift, high: b.high + shift, low: b.low + shift, close: b.close + shift, ..*b });
        }
    }
    out
}

/// The bars of a timeframe of `step` ms.
fn longer(bars: &[Ohlcv], step: i64) -> Vec<FeedBar> {
    let whole = bars.chunk_by(|a, b| a.time_ms / step == b.time_ms / step);
    whole
        .map(|part| FeedBar {
            time_ms: part[0].time_ms / step * step,
            open: part[0].open,
            high: part.iter().map(|b| b.high).fold(f64::MIN, f64::max),
            low: part.iter().map(|b| b.low).fold(f64::MAX, f64::min),
            close: part[part.len() - 1].close,
            volume: part.iter().map(|b| b.volume).sum(),
        })
        .collect()
}

/// The chart with this one indicator on it, as RGBA.
fn picture(id: &str, light: bool, renderer: &mut iced::Renderer) -> (u32, u32, Vec<u8>) {
    let (timeframe, room, grown, inputs) = staging(id);
    let mut app = App::new_for_test();
    if light {
        let _ = app.update(Message::ToggleTheme);
    }
    let _ = app.update(Message::SelectTimeframe(timeframe.into()));
    let old: Vec<String> = app.shown_indicators().into_iter().map(|i| i.0).collect();
    for instance in old {
        let _ = app.update(Message::RemoveIndicator(instance));
    }
    if id == "desktop.opening-gaps" {
        let bars = with_gaps(app.engine.series.bars());
        app.apply_bars_and_fit(bars);
    }
    if id == "htf-candles" {
        // The demo's timeframes do not agree with each other: it is answered below.
        app.set_data_source(DataSource::Live);
    }
    let _ = app.update(Message::AddIndicator(id.into()));
    assert_eq!(app.shown_indicators().len(), 1, "{id}");
    let mut list = app.indicator_list();
    for (key, value) in inputs.as_object().unwrap() {
        assert!(!list[0]["inputs"][key].is_null(), "{id} has no {key}");
        list[0]["inputs"][key] = value.clone();
    }
    for value in list[0]["inputs"].as_object_mut().unwrap().values_mut() {
        // Ink made for a light chart.
        if let Some(rest) = value.as_str().and_then(|v| v.strip_prefix("#363A45")).filter(|_| !light) {
            *value = json!(format!("#D1D4DC{rest}"));
        } else if let Some(rest) = value.as_str().and_then(|v| v.strip_prefix("rgba(54,58,69,")).filter(|_| !light) {
            *value = json!(format!("rgba(209,212,220,{rest}"));
        }
    }
    app.edit_chart(|rest| {
        rest.insert("indicators".into(), list);
        rest.insert("volumeOff".into(), json!(true));
    });
    let _ = app.update(Message::PickerHover(String::new(), false));
    if id == "htf-candles" {
        for (n, hours) in [(1, 1), (2, 2)] {
            let bars = vec![longer(app.engine.series.bars(), hours * 3_600_000)];
            let answer = FeedEvent::Fetched { key: app.active.clone(), instance: app.shown_indicators()[0].0.clone(), id: n, bars };
            let _ = app.update(Message::Feed(answer));
        }
    }
    let size = Size::new(PLOT.width + PRICE_AXIS_WIDTH, PLOT.height + TIME_AXIS_HEIGHT);
    let options = &mut app.engine.options;
    (options.grid_vert, options.grid_horz, options.show_last_price_line, options.last_price_label) = (false, false, false, false);
    (app.last_plot_width, app.last_plot_height) = (PLOT.width, PLOT.height);
    app.view_state.scale_factor = SCALE;
    app.engine.time_scale.bar_spacing = 4.0;
    app.engine.time_scale.right_offset = room;
    if app.engine.panes.panes().len() > 1 {
        app.engine.panes.set_stretches(&[1.0, 0.8]);
    }
    app.refit();
    if grown > 1.0 {
        let scale = app.engine.price_scale_mut("main");
        let more = (scale.max - scale.min) * (grown - 1.0) / 2.0;
        (scale.auto_scale, scale.min, scale.max) = (false, scale.min - more, scale.max + more);
        app.view_state.invalidate_base();
    }
    let p = app.view_state.on_chart();
    let (_, all) = draw_at(chart_canvas(&app.engine, &app.view_state, |_| ()), size, SCALE, p, renderer);
    let (width, height) = ((PLOT.width * SCALE) as u32, (PLOT.height * SCALE) as u32);
    let line = (size.width * SCALE) as usize * 4;
    let pixels = all.chunks(line).take(height as usize).flat_map(|row| &row[..width as usize * 4]).copied().collect();
    (width, height, pixels)
}

fn save(id: &str, renderer: &mut iced::Renderer) {
    for (look, light) in [("dark", false), ("light", true)] {
        let (width, height, pixels) = picture(id, light, renderer);
        let file = file(id, look);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut encoder = png::Encoder::new(std::fs::File::create(file).unwrap(), width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(png::Compression::Best);
        let rgb: Vec<u8> = pixels.chunks(4).flat_map(|c| &c[..3]).copied().collect();
        encoder.write_header().unwrap().write_image_data(&rgb).unwrap();
    }
}

#[test]
fn every_indicator_has_its_pictures() {
    for id in ids(&App::new_for_test()) {
        for light in [false, true] {
            assert!(crate::icons::pictures::indicator(&id, light).is_some(), "{id}: take its pictures, see the top of this file");
        }
    }
}

#[test]
fn take_pictures() {
    let Ok(wanted) = std::env::var("ZENTRA_INDICATOR_PICTURES") else { return };
    let ids: Vec<String> = ids(&App::new_for_test()).into_iter().filter(|id| wanted == "all" || wanted.split(',').any(|w| w == id)).collect();
    std::thread::scope(|threads| {
        for some in ids.chunks(ids.len().div_ceil(4).max(1)) {
            threads.spawn(move || {
                let mut renderer = renderer();
                some.iter().for_each(|id| save(id, &mut renderer));
            });
        }
    });
}
