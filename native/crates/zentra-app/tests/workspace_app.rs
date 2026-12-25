//! The workspace in the app: tabs, grids, shared drawings, replay, saving and message files.
//! `zentra-app` has no library target, so the modules are included by path.
#![allow(dead_code)]

#[path = "../src/demo_data.rs"]
mod demo_data;
#[path = "../src/icons.rs"]
mod icons;
#[path = "../src/drawing_view.rs"]
mod drawing_view;
#[path = "../src/overlays.rs"]
mod overlays;
#[path = "../src/ui.rs"]
mod ui;
use state::prefs::PrefMsg;
use state::i18n;
#[path = "../src/feed.rs"]
mod feed;
#[path = "../src/mt5_sub.rs"]
mod mt5_sub;
#[path = "../src/state.rs"]
mod state;
#[path = "../src/theme.rs"]
mod theme;

use std::path::PathBuf;

use feed::{FeedCommand, FeedEvent};
use mt5_sub::Coalescer;
use serde_json::json;
use state::dialogs::{Dialog, DialogMsg, Question};
use state::drawing_app::DrawingMsg;
use state::replay_app::{ReplayCommand, ReplayMsg};
use state::{App, ChartKey, LaunchOptions, Message};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use zentra_backend::mt5_client::{FeedBar, Mt5Status};
use zentra_chart::{ChartInteraction, CrosshairState};
use zentra_core::Ohlcv;
use zentra_drawings::{Anchor, Drawing, Input};
use zentra_workspace::grid::LayoutId;
use zentra_workspace::replay::GoTo;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zentra-ws-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn send(app: &mut App, m: Message) {
    let _ = app.update(m);
}

fn keys(app: &App) -> Vec<ChartKey> {
    app.cells.keys().cloned().collect()
}

fn line(app: &mut App, price: f64) {
    let bars = app.engine.visible_bars();
    let (a, b) = (bars[bars.len() - 60].time_ms, bars[bars.len() - 40].time_ms);
    let d = Drawing::new("trendline", vec![Anchor { time_ms: a, price }, Anchor { time_ms: b, price }]);
    app.view_state.drawings.manager.add(d, None).unwrap();
    send(app, Message::DismissError);
}

fn drawn(app: &App, key: &ChartKey) -> usize {
    app.cells[key].view_state.drawings.manager.all().len()
}

#[test]
fn a_demo_run_has_no_relay_and_no_data_folder() {
    let (app, _) = App::new_with_options(LaunchOptions { demo: true, ..LaunchOptions::default() });
    assert!(!app.uses_mt5());
    assert!(!app.workspace_file.persistent() && !app.layouts_file.persistent());
    assert!(app.using_demo);
}

#[test]
fn charts_of_one_symbol_share_drawings_and_each_keeps_its_own_undo() {
    let mut app = App::new_for_test();
    send(&mut app, Message::SetLayout(LayoutId::TwoH));
    let k = keys(&app);
    assert_eq!(k.len(), 2);
    let first = app.active.clone();
    let other = k.iter().find(|x| **x != first).unwrap().clone();
    let price = app.engine.visible_bars().last().unwrap().close;
    line(&mut app, price);
    assert_eq!((drawn(&app, &first), drawn(&app, &other)), (1, 1));

    // The other chart did not make the line: its undo leaves it.
    app.activate(other.clone());
    send(&mut app, Message::Drawing(DrawingMsg::Undo));
    assert_eq!(drawn(&app, &first), 1);
    line(&mut app, price * 1.001);
    app.activate(first.clone());
    send(&mut app, Message::Drawing(DrawingMsg::Undo));
    assert_eq!((drawn(&app, &first), drawn(&app, &other)), (1, 1));
    send(&mut app, Message::Drawing(DrawingMsg::Redo));
    assert_eq!(drawn(&app, &other), 2);

    // Kept across a symbol change, and shown in a new tab.
    send(&mut app, Message::SelectSymbol("XAUUSD".into()));
    assert_eq!(drawn(&app, &first), 0);
    send(&mut app, Message::SelectSymbol("EURUSD".into()));
    assert_eq!(drawn(&app, &first), 2);
    send(&mut app, Message::AddTab);
    let added = app.active.clone();
    send(&mut app, Message::SelectSymbol("EURUSD".into()));
    assert_eq!(drawn(&app, &added), 2);
}

/// Invented bars with a huge spike at the end: anything that shows it has seen the future.
fn spiked(app: &mut App) -> Vec<Ohlcv> {
    let mut bars = app.engine.visible_bars().to_vec();
    let last = bars.last_mut().unwrap();
    (last.high, last.close, last.volume) = (last.high * 3.0, last.high * 3.0, 1e12);
    app.apply_bars_and_fit(bars.clone());
    bars
}

fn pick(app: &mut App, bars: &[Ohlcv], at: usize) {
    send(app, Message::Replay(ReplayMsg::Command(ReplayCommand::Toggle)));
    send(app, Message::Replay(ReplayMsg::Interval("auto")));
    app.view_state.crosshair = CrosshairState {
        visible: true,
        time_ms: Some(bars[at].time_ms),
        bar_index: Some(at),
        pane_id: "main".into(),
        ..app.view_state.crosshair.clone()
    };
    send(app, Message::Chart(ChartInteraction::Pressed { hide_crosshair: false }));
    send(app, Message::Chart(ChartInteraction::Released));
    // The chart glides to the picked bar first.
    let start = std::time::Instant::now();
    for frame in 0..80 {
        send(app, Message::Animate(start + std::time::Duration::from_millis(frame * 16)));
    }
}

#[test]
fn replay_shows_nothing_after_its_position() {
    let mut app = App::new_for_test();
    for id in ["ema", "rsi"] {
        send(&mut app, Message::AddIndicator(id.into()));
    }
    let bars = spiked(&mut app);
    let price = bars[100].close;
    for tool in ["anchored-vwap", "position", "fixed-range-vp"] {
        let anchors: Vec<Anchor> = [50, 120, 140]
            .iter()
            .take(if tool == "anchored-vwap" { 1 } else if tool == "position" { 3 } else { 2 })
            .map(|&i| Anchor { time_ms: bars[i].time_ms, price })
            .collect();
        app.view_state.drawings.manager.add(Drawing::new(tool, anchors), None).unwrap();
    }
    pick(&mut app, &bars, 150);
    let t = bars[150].time_ms;
    assert_eq!(app.replay().and_then(|r| r.cursor()), Some(t));

    // Series, the bars painted (candles and volume) and the last price line.
    assert_eq!(app.engine.series.bars(), &bars[..=150]);
    assert_eq!(app.engine.display_bars_ref().last().unwrap().time_ms, t);
    assert!(app.engine.visible_bars().iter().all(|b| b.volume < 1e12));
    // Indicator lines and the legend values taken from them.
    let indicators = app.engine.indicators.list();
    assert_eq!(indicators.len(), 2);
    for i in indicators {
        for plot in &i.output.plots {
            assert_eq!(plot.values.len(), 151, "{}", i.indicator_id);
        }
    }
    // The price scale.
    let top = bars[..=150].iter().map(|b| b.high).fold(0.0, f64::max);
    assert!(app.engine.price_scales["main"].max < top * 1.2);
    // What drawings that depend on bars are computed from: anchored VWAP, profile, position.
    let geom = app.chart_geometry();
    let cell: &state::Cell = &app;
    let chart = zentra_chart::drawing_chart(&cell.engine, &geom);
    assert_eq!(cell.view_state.drawings.manager.all().len(), 3);
    for d in cell.view_state.drawings.manager.all() {
        let handles = cell.view_state.drawings.handles(&chart, d);
        let last_x = geom.plot_x + cell.engine.time_scale.index_to_x(150.0, 151, geom.plot_width);
        if d.tool == "anchored-vwap" {
            assert!(handles.iter().all(|h| h.x <= f64::from(last_x)));
        }
    }
    // The crosshair reads only what is there.
    send(
        &mut app,
        Message::Chart(ChartInteraction::CrosshairMoved(CrosshairState {
            visible: true,
            bar_index: Some(150),
            time_ms: Some(t),
            ..CrosshairState::default()
        })),
    );
    assert!(app.engine.display_bars_ref().get(150).is_some() && app.engine.display_bars_ref().get(151).is_none());
    // Object Tree lists drawings and indicator names; its indicator values are the cut ones.

    // Stepping reveals one bar, and leaving gives everything back.
    send(&mut app, Message::Replay(ReplayMsg::Command(ReplayCommand::Step)));
    assert_eq!(app.engine.series.bars(), &bars[..=151]);
    send(&mut app, Message::Replay(ReplayMsg::Command(ReplayCommand::StepBack)));
    assert_eq!(app.engine.series.bars(), &bars[..=150]);
    send(&mut app, Message::Replay(ReplayMsg::Leave));
    assert_eq!(app.engine.series.bars(), &bars[..]);
}

#[test]
fn go_to_counts_from_the_newest_bar_before_a_start_bar_is_picked() {
    let mut app = App::new_for_test();
    send(&mut app, Message::Replay(ReplayMsg::Command(ReplayCommand::Toggle)));
    send(&mut app, Message::Replay(ReplayMsg::GoTo(GoTo::Day)));
    assert_eq!(app.replay().and_then(|r| r.cursor()), None);
    assert_eq!(app.notice.as_deref(), Some("That time is past the loaded history."));
    send(&mut app, Message::Replay(ReplayMsg::Leave));
    let bars = app.engine.visible_bars().to_vec();
    pick(&mut app, &bars, 10);
    send(&mut app, Message::Replay(ReplayMsg::GoTo(GoTo::Day)));
    assert!(app.replay().and_then(|r| r.until()).unwrap() >= bars[10].time_ms + 3_600_000);
}

fn bar(time_ms: i64, close: f64) -> FeedBar {
    FeedBar { time_ms, open: close, high: close, low: close, close, volume: 1.0 }
}

/// Connected, with real bars on every chart.
fn online(app: &mut App) -> UnboundedReceiver<FeedCommand> {
    let (tx, rx) = unbounded_channel();
    send(app, Message::Feed(FeedEvent::Connected(tx)));
    send(app, Message::Feed(FeedEvent::Status(Mt5Status { terminal_connected: true, hello: None, ops: Vec::new() })));
    rx
}

fn drain(rx: &mut UnboundedReceiver<FeedCommand>) -> Vec<String> {
    std::iter::from_fn(|| rx.try_recv().ok())
        .filter_map(|c| match c {
            FeedCommand::Subscribe { symbol, tf } => Some(format!("+{symbol} {tf}")),
            FeedCommand::Unsubscribe { symbol, tf } => Some(format!("-{symbol} {tf}")),
            _ => None,
        })
        .collect()
}

#[test]
fn one_subscription_per_market_and_hidden_charts_are_not_drawn() {
    let mut app = App::new_for_test();
    send(&mut app, Message::SetLayout(LayoutId::TwoH));
    let mut rx = online(&mut app);
    let (symbol, tf) = (app.engine.symbol.ticker.clone(), app.engine.timeframe.clone());
    let bars = vec![bar(1_767_571_200_000, 1.1), bar(1_767_574_800_000, 1.2)];
    send(&mut app, Message::Feed(FeedEvent::Bars { symbol: symbol.clone(), tf: tf.clone(), bars }));
    assert_eq!(drain(&mut rx), [format!("+{symbol} {tf}")]);

    // Minimised: live bars reach the series but nothing is drawn.
    let id = app.windows["main"];
    send(&mut app, Message::WindowResized(id, iced::Size::ZERO));
    let before = app.live_redraw_count;
    let live = vec![(symbol.clone(), tf.clone(), bar(1_767_578_400_000, 1.3))];
    send(&mut app, Message::Feed(FeedEvent::LiveBars(live)));
    assert_eq!(app.live_redraw_count, before);
    assert!(app.cells.values().all(|c| c.all_bars().len() == 3));
    send(&mut app, Message::WindowResized(id, iced::Size::new(1200.0, 800.0)));

    // The last chart that leaves a market ends its subscription.
    send(&mut app, Message::SelectTimeframe("5".into()));
    assert!(drain(&mut rx).is_empty());
    send(&mut app, Message::SetLayout(LayoutId::One));
    assert_eq!(drain(&mut rx), [format!("-{symbol} {tf}")]);
}

#[test]
fn leaving_the_demo_gives_each_chart_its_symbol_back() {
    let status = |on: bool| Message::Feed(FeedEvent::Status(Mt5Status { terminal_connected: on, hello: None, ops: Vec::new() }));
    let symbols = |app: &App| app.workspace().charts().iter().map(|c| c.symbol.clone()).collect::<Vec<_>>();
    let mut app = App::new_for_test();
    let _rx = online(&mut app);
    send(&mut app, Message::SetLayout(LayoutId::TwoH));
    for chart in app.doc.windows[0].tabs[0].workspace.all_charts_mut() {
        chart.symbol = "USTECc".into();
    }
    send(&mut app, status(false));
    let before = symbols(&app);
    send(&mut app, Message::StartDemoMode);
    assert!(symbols(&app).contains(&"EURUSD".to_string()));
    // Another demo market does not replace what is remembered.
    send(&mut app, Message::SelectSymbol("XAUUSD".into()));
    send(&mut app, status(true));
    assert!(!app.demo);
    assert_eq!(symbols(&app), before);
    // Given back once: a market chosen later stays.
    send(&mut app, Message::SelectSymbol("EURUSD".into()));
    let chosen = symbols(&app);
    send(&mut app, status(false));
    send(&mut app, status(true));
    assert_eq!(symbols(&app), chosen);
}

#[test]
fn a_demo_left_by_closing_the_app_still_gives_the_symbol_back() {
    let dir = folder("demo-restart");
    let mut app = App::new_in(dir.clone());
    app.doc.windows[0].tabs[0].workspace.all_charts_mut()[0].symbol = "USTECc".into();
    // The chart takes the market before the demo starts.
    send(&mut app, Message::DismissError);
    send(&mut app, Message::StartDemoMode);
    assert_eq!(app.workspace().active().symbol, "EURUSD");
    let generation = app.save_generation;
    send(&mut app, Message::SaveWorkspace(generation));
    drop(app);
    let mut again = App::new_in(dir.clone());
    assert_eq!(again.workspace().active().symbol, "EURUSD");
    send(&mut again, Message::Feed(FeedEvent::Status(Mt5Status { terminal_connected: true, hello: None, ops: Vec::new() })));
    assert_eq!(again.workspace().active().symbol, "USTECc");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_market_that_fails_to_load_leaves_the_other_charts_waiting() {
    let mut app = App::new_for_test();
    send(&mut app, Message::SetLayout(LayoutId::TwoH));
    let charts = app.doc.windows[0].tabs[0].workspace.all_charts_mut();
    charts[0].symbol = "NAS100".into();
    charts[1].symbol = "USTECc".into();
    let _rx = online(&mut app);
    let tf = app.workspace().charts()[1].timeframe.clone();
    send(&mut app, Message::Feed(FeedEvent::BarsFailed { symbol: "NAS100".into(), tf: tf.clone(), error: "NAS100".into() }));
    assert!(app.last_error.is_some());
    let bars = (1..50).map(|i| zentra_backend::mt5_client::FeedBar { time_ms: i * 60_000, open: 1.0, high: 2.0, low: 0.5, close: 1.5, volume: 1.0 }).collect();
    send(&mut app, Message::Feed(FeedEvent::Bars { symbol: "USTECc".into(), tf, bars }));
    let cell = app.cells.values().find(|c| c.want.0 == "USTECc").unwrap();
    assert_eq!((cell.engine.symbol.ticker.to_lowercase(), cell.all_bars().len()), ("ustecc".into(), 49));
}

#[test]
fn quotes_follow_the_ticks_only_while_someone_is_there() {
    let mut app = App::new_for_test();
    let mut rx = online(&mut app);
    let (symbol, tf) = (app.engine.symbol.ticker.clone(), app.engine.timeframe.clone());
    let mut asked = |app: &mut App| {
        send(app, Message::Feed(FeedEvent::Snapshots(Vec::new())));
        std::thread::sleep(std::time::Duration::from_millis(120));
        while rx.try_recv().is_ok() {}
        send(app, Message::Feed(FeedEvent::LiveBars(vec![(symbol.clone(), tf.clone(), bar(1_767_578_400_000, 1.3))])));
        std::iter::from_fn(|| rx.try_recv().ok()).filter(|c| matches!(c, FeedCommand::Snapshot(_))).count()
    };
    assert_eq!(asked(&mut app), 1);
    app.last_input = std::time::Instant::now() - std::time::Duration::from_secs(61);
    assert_eq!(asked(&mut app), 0);
    let window = app.windows["main"];
    send(&mut app, Message::Pointer(window, iced::Point::ORIGIN));
    assert_eq!(asked(&mut app), 1);
}

#[test]
fn live_bars_reach_the_screen_at_most_thirty_times_a_second() {
    let mut held = Coalescer::default();
    let markets: Vec<String> = (0..8).map(|i| format!("S{i}")).collect();
    held.watch(markets.iter().skip(1).map(|s| (s.clone(), "60".into())).collect());
    // One second: each market sends 10 updates, and a batch leaves every `BATCH`.
    let batch = mt5_sub::BATCH.as_millis() as i64;
    let mut batches = 0;
    for ms in 0..1000_i64 {
        if ms % 100 == 0 {
            for m in &markets {
                held.push(m, "H1", bar(0, ms as f64));
            }
        }
        if ms % 12 == 0 {
            held.push("S1", "H1", bar(0, ms as f64));
        }
        if ms % batch == 0 {
            let due = held.take();
            assert!(due.iter().all(|d| d.0 != "S0"), "nothing on screen shows S0");
            batches += usize::from(!due.is_empty());
        }
    }
    assert!((1..=31).contains(&batches), "{batches}");
    held.watch([("S0".to_string(), "60".to_string())].into());
    assert_eq!(held.take().len(), 1);
    assert!(held.take().is_empty(), "idle sends nothing");
}

#[test]
fn settings_apply_at_once_reset_returns_the_defaults_and_indicator_dialogs_cancel() {
    let mut app = App::new_for_test();
    let dialog = |app: &mut App, m| send(app, Message::Dialog(m));
    let pref = |app: &mut App, key, value| send(app, Message::Dialog(DialogMsg::Pref(PrefMsg::Set(key, value))));
    let default_up = app.view_state.palette.bull;
    dialog(&mut app, DialogMsg::OpenChart);
    pref(&mut app, "candles.up", json!("#2962ff"));
    pref(&mut app, "candles.body", json!(false));
    pref(&mut app, "gridVertical", json!(false));
    pref(&mut app, "crosshairStyle", json!("dotted"));
    send(&mut app, Message::Dialog(DialogMsg::Pref(PrefMsg::Typed("rightOffset", "25".into()))));
    assert_ne!(app.view_state.palette.bull, default_up);
    assert_eq!(app.view_state.palette.body_up.a, 0.0);
    assert!(!app.engine.options.grid_vert && app.engine.options.grid_horz);
    assert_eq!(app.view_state.palette.crosshair_style, 2);
    assert_eq!(app.engine.time_scale.right_offset, 25.0);
    dialog(&mut app, DialogMsg::Ok);
    assert!(app.dialog.is_none() && !app.engine.options.grid_vert);

    dialog(&mut app, DialogMsg::OpenChart);
    dialog(&mut app, DialogMsg::Pref(PrefMsg::Reset));
    assert!(app.engine.options.grid_vert);
    assert_eq!(app.view_state.palette.bull, default_up);
    assert_eq!(app.view_state.palette.body_up, default_up);

    // A shortcut takes its keys from the command that had them.
    dialog(&mut app, DialogMsg::Pref(PrefMsg::Capture("desktop.tabs.close")));
    send(&mut app, Message::KeyPress { window: iced::window::Id::unique(), chord: Some("ctrl+t".into()), key: None });
    assert_eq!(app.shortcuts.keys("desktop.tabs.close"), ["ctrl+t"]);
    assert!(app.shortcuts.keys("desktop.tabs.new").is_empty());
    assert!(app.notice.is_some());
    dialog(&mut app, DialogMsg::Pref(PrefMsg::ResetKey("desktop.tabs.new")));
    assert_eq!(app.shortcuts.keys("desktop.tabs.new"), ["ctrl+t"]);
    dialog(&mut app, DialogMsg::Ok);

    send(&mut app, Message::AddIndicator("ema".into()));
    let ema = app.engine.indicators.list()[0].instance_id.clone();
    let before = state::cell::input_to_value(&app.engine.indicators.get(&ema).unwrap().inputs["length"]);
    dialog(&mut app, DialogMsg::OpenIndicator(ema.clone()));
    dialog(&mut app, DialogMsg::Typed("length".into(), "50".into()));
    let length = |app: &App| state::cell::input_to_value(&app.engine.indicators.get(&ema).unwrap().inputs["length"]);
    assert_eq!(length(&app), json!(50));
    dialog(&mut app, DialogMsg::Cancel);
    assert_eq!(length(&app), before);
}

#[test]
fn layouts_are_saved_replaced_only_after_a_question_and_loaded() {
    let dir = folder("layouts");
    let mut app = App::new_in(dir.clone());
    let dialog = |app: &mut App, m| send(app, Message::Dialog(m));
    let question = |app: &App| match &app.dialog {
        Some(Dialog::Layouts(d)) => d.question.clone(),
        _ => None,
    };
    send(&mut app, Message::SelectTimeframe("5".into()));
    send(&mut app, Message::AddIndicator("macd".into()));
    dialog(&mut app, DialogMsg::OpenLayouts);
    dialog(&mut app, DialogMsg::LayoutName("fast".into()));
    dialog(&mut app, DialogMsg::LayoutSave);
    assert_eq!(question(&app), None);
    dialog(&mut app, DialogMsg::LayoutSave);
    assert_eq!(question(&app), Some(Question::Replace("fast".into())));
    dialog(&mut app, DialogMsg::Deny);
    dialog(&mut app, DialogMsg::Ok);
    let macd = app.engine.indicators.list().last().unwrap().instance_id.clone();
    send(&mut app, Message::RemoveIndicator(macd));
    send(&mut app, Message::SelectTimeframe("60".into()));
    send(&mut app, Message::SetLayout(LayoutId::Four));
    // As in today's app, a saved layout goes onto the tab's own grid and symbol.
    dialog(&mut app, DialogMsg::OpenLayouts);
    dialog(&mut app, DialogMsg::LayoutLoad("fast".into()));
    assert_eq!(app.cells.len(), 4);
    assert_eq!(app.engine.timeframe, "5");
    assert_eq!(app.engine.indicators.list().len(), 1);
    assert!(dir.join("presets/native-layouts.json").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_workspace_is_saved_a_damaged_file_is_kept_and_a_failed_save_is_shown() {
    let dir = folder("workspace");
    let presets = dir.join("presets");
    std::fs::create_dir_all(&presets).unwrap();
    std::fs::write(presets.join("native-workspace.json"), "{not json").unwrap();
    let mut app = App::new_in(dir.clone());
    assert_eq!(std::fs::read_to_string(presets.join("native-workspace.json.bad")).unwrap(), "{not json");
    assert!(app.last_error.is_some());

    send(&mut app, Message::SetLayout(LayoutId::Four));
    let generation = app.save_generation;
    send(&mut app, Message::SaveWorkspace(generation));
    drop(app);
    let mut again = App::new_in(dir.clone());
    assert_eq!(again.cells.len(), 4);

    // A folder where the file belongs: the write fails.
    let file = presets.join("native-workspace.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    again.last_error = None;
    send(&mut again, Message::SetLayout(LayoutId::One));
    let generation = again.save_generation;
    send(&mut again, Message::SaveWorkspace(generation));
    assert!(again.last_error.is_some());
    assert!(again.save_generation > generation, "tried again later");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_tab_moves_to_its_own_window_and_back() {
    let mut app = App::new_for_test();
    send(&mut app, Message::AddTab);
    let tab = app.active.0.clone();
    send(&mut app, Message::TabToWindow(tab.clone()));
    assert_eq!((app.doc.windows.len(), app.windows.len()), (2, 2));
    let second = app.windows[&app.doc.windows[1].id];
    send(&mut app, Message::WindowCloseRequested(second));
    assert_eq!((app.doc.windows.len(), app.windows.len()), (1, 1));
    assert!(app.doc.tab(&tab).is_some());
}

/// Every message id the app and the chart use is in both files.
#[test]
fn every_message_has_a_text_in_both_languages() {
    let mut ids = Vec::new();
    for dir in ["src", "../zentra-chart/src"] {
        for file in std::fs::read_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(dir)).unwrap() {
            let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
            for part in text.split("msg(").skip(1) {
                if let Some(rest) = part.trim_start().strip_prefix('"')
                    && let Some(id) = rest.split('"').next()
                {
                    ids.push(id.to_string());
                }
            }
        }
    }
    ids.extend(zentra_drawings::TOOLS.iter().map(|t| t.name_id.to_string()));
    ids.extend(zentra_workspace::settings::chart_schema().iter().map(|i| format!("setting.{}", i.key)));
    ids.extend(["theme", "timezone", "language"].map(|k| format!("setting.{k}")));
    assert!(ids.len() > 200);
    for (file, (language, _)) in i18n::FILES.iter().zip(i18n::LANGUAGES) {
        let table: std::collections::HashMap<String, String> = serde_json::from_str(file).unwrap();
        let missing: Vec<&String> = ids.iter().filter(|id| table.get(*id).is_none_or(String::is_empty)).collect();
        assert!(missing.is_empty(), "{language}: {missing:?}");
    }
}

#[test]
fn a_drawing_input_from_a_chart_makes_it_the_active_one() {
    let mut app = App::new_for_test();
    send(&mut app, Message::SetLayout(LayoutId::TwoH));
    let other = keys(&app).into_iter().find(|k| *k != app.active).unwrap();
    let input = Input::Down { pos: zentra_drawings::Pt { x: 10.0, y: 10.0 }, mods: Default::default(), at_ms: 0 };
    send(&mut app, Message::Cell(other.clone(), ChartInteraction::Drawing { input, size: iced::Size::new(600.0, 500.0), crosshair: None }));
    assert_eq!(app.active, other);
}

/// Cost of the app's own work. Run with `--release -- --ignored --nocapture`.
#[test]
#[ignore = "timing"]
fn speed_of_eight_charts() {
    let mut app = App::new_for_test();
    send(&mut app, Message::SetLayout(LayoutId::Eight));
    online(&mut app);
    let t0 = 1_700_000_000_000_i64;
    let bars: Vec<FeedBar> = (0..5000).map(|i| bar(t0 + i * 3_600_000, 1.1 + (i as f64 * 0.05).sin() * 0.01)).collect();
    let (symbol, tf) = (app.engine.symbol.ticker.clone(), app.engine.timeframe.clone());
    send(&mut app, Message::Feed(FeedEvent::Bars { symbol: symbol.clone(), tf: tf.clone(), bars }));
    assert_eq!(app.visible_charts().len(), 8);
    assert!(app.cells.values().all(|c| c.all_bars().len() == 5000), "eight charts of one market");

    let key = app.active.clone();
    let start = std::time::Instant::now();
    for i in 0..200 {
        let state = CrosshairState {
            visible: true,
            x: i as f32,
            y: 50.0,
            pane_id: "main".into(),
            bar_index: Some(4000 + i),
            time_ms: Some(t0 + (4000 + i as i64) * 3_600_000),
            price: Some(1.1),
        };
        send(&mut app, Message::Cell(key.clone(), ChartInteraction::CrosshairMoved(state)));
    }
    println!("crosshair move, update: {:.3} ms", start.elapsed().as_secs_f64() * 5.0);
    let id = app.windows["main"];
    let start = std::time::Instant::now();
    for _ in 0..200 {
        std::hint::black_box(ui::view(&app, id));
    }
    println!("view: {:.3} ms", start.elapsed().as_secs_f64() * 5.0);

    let start = std::time::Instant::now();
    for i in 0..30 {
        app.last_live_flush = None;
        let live = vec![(symbol.clone(), tf.clone(), bar(t0 + 4999 * 3_600_000, 1.1 + f64::from(i) * 1e-5))];
        send(&mut app, Message::Feed(FeedEvent::LiveBars(live)));
    }
    println!("live batch to 8 charts, update: {:.3} ms", start.elapsed().as_secs_f64() * 1000.0 / 30.0);
}

/// Every input of every indicator, changed in its dialog, is there after a restart.
#[test]
fn indicator_settings_survive_a_restart() {
    use zentra_workspace::settings::Kind;
    let dir = folder("inputs");
    let mut app = App::new_in(dir.clone());
    let core: Vec<String> = app.engine.indicators.registry().list().iter().map(|d| d.id.to_string()).collect();
    let own = state::study_app::descriptors().iter().map(|d| d.type_id.to_string());
    let ids: std::collections::BTreeSet<String> = core.into_iter().chain(own).collect();
    let mut changed = 0;
    for id in ids {
        for old in app.shown_indicators() {
            send(&mut app, Message::RemoveIndicator(old.0));
        }
        send(&mut app, Message::AddIndicator(id.clone()));
        let Some(instance) = app.shown_indicators().last().map(|s| s.0.clone()) else { continue };
        send(&mut app, Message::Dialog(DialogMsg::OpenIndicator(instance)));
        let Some(Dialog::Settings(d)) = &app.dialog else { panic!("{id}: no dialog") };
        let new: Vec<(String, serde_json::Value)> = d
            .form
            .schema
            .iter()
            .filter_map(|i| {
                let now = d.form.get(&i.key)?.clone();
                let v = match &i.kind {
                    Kind::Bool => json!(!now.as_bool()?),
                    Kind::Colour => json!("#123456"),
                    Kind::Choice(all) => json!(all.iter().find(|o| json!(o) != now)?),
                    Kind::Integer { min, max } => json!(if now.as_i64()? < *max { now.as_i64()? + 1 } else { (now.as_i64()? - 1).max(*min) }),
                    Kind::Number { min, max, .. } => json!(if now.as_f64()? + 0.5 <= *max { now.as_f64()? + 0.5 } else { (now.as_f64()? - 0.5).max(*min) }),
                    Kind::Session => json!("0101-0202"),
                    _ => return None,
                };
                Some((i.key.clone(), v))
            })
            .collect();
        for (key, v) in &new {
            send(&mut app, Message::Dialog(DialogMsg::Set(key.clone(), v.clone())));
        }
        send(&mut app, Message::Dialog(DialogMsg::Ok));
        let generation = app.save_generation;
        send(&mut app, Message::SaveWorkspace(generation));
        let again = App::new_in(dir.clone());
        for (key, v) in new {
            assert_eq!(app.indicator_list()[0]["inputs"][&key], v, "{id}.{key} in use");
            assert_eq!(again.indicator_list()[0]["inputs"][&key], v, "{id}.{key} after a restart");
            changed += 1;
        }
    }
    println!("{changed} inputs");
    assert!(changed > 100);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_restyled_drawing_sets_the_look_of_the_next_one_also_after_a_restart() {
    let dir = folder("looks");
    let mut app = App::new_in(dir.clone());
    let newest = |app: &App| app.view_state.drawings.manager.all().last().unwrap().clone();
    let place = |app: &mut App| {
        let anchors = [(1_700_000_000_000, 1.0), (1_700_000_600_000, 2.0)].map(|(time_ms, price)| Anchor { time_ms, price }).to_vec();
        let id = app.view_state.drawings.manager.add(Drawing::new("trendline", anchors), None).unwrap();
        app.view_state.drawings.manager.select(Some(&id));
        send(app, Message::DismissError);
    };
    place(&mut app);
    app.open_settings();
    send(&mut app, Message::Drawing(DrawingMsg::Set("color", json!("#0a0b0c"))));
    send(&mut app, Message::Drawing(DrawingMsg::SettingsOk));
    place(&mut app);
    assert_eq!(newest(&app).style.color.as_deref(), Some("#0a0b0c"));
    send(&mut app, Message::Quit);
    drop(app);
    let mut again = App::new_in(dir.clone());
    place(&mut again);
    assert_eq!(newest(&again).style.color.as_deref(), Some("#0a0b0c"));
    send(&mut again, Message::Drawing(DrawingMsg::ResetDefault));
    place(&mut again);
    assert_eq!(newest(&again).style.color, zentra_drawings::default_style("trendline").color);
    let _ = std::fs::remove_dir_all(dir);
}
