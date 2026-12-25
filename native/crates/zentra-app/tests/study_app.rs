//! Zentra's indicators on a demo chart: each one draws, is saved with the workspace, and in
//! replay knows nothing past the cursor.

#![allow(dead_code)]

#[path = "../src/demo_data.rs"]
mod demo_data;
#[path = "../src/icons.rs"]
mod icons;
#[path = "../src/feed.rs"]
mod feed;
#[path = "../src/mt5_sub.rs"]
mod mt5_sub;
#[path = "../src/state.rs"]
mod state;
#[path = "../src/theme.rs"]
mod theme;

use state::replay_app::{ReplayCommand, ReplayMsg};
use state::{App, Message, study_app};

fn drawings(out: &zentra_indicators::Output) -> usize {
    out.boxes.len() + out.lines.len() + out.labels.len() + out.tables.len()
        + out.macros.as_ref().map_or(0, |m| m.windows.len())
        + out.profiles.as_ref().map_or(0, |p| p.profiles.len())
}

fn with(type_id: &str, timeframe: &str) -> App {
    let mut app = App::new_for_test();
    let _ = app.update(Message::StartDemoMode);
    let _ = app.update(Message::SelectTimeframe(timeframe.into()));
    let _ = app.update(Message::AddIndicator(type_id.into()));
    app
}

#[test]
fn every_indicator_draws_on_a_demo_chart_and_is_saved() {
    for desc in zentra_indicators::catalogue() {
        // The demo markets diverge on the hour chart; killzones stop at 30 minutes.
        let app = with(desc.type_id, if matches!(desc.type_id, "smt-divergence" | "desktop.opening-gaps") { "60" } else { "15" });
        let study = app.studies.last().unwrap_or_else(|| panic!("{} was not added", desc.type_id));
        assert!(drawings(&study.out) > 0 || study.out.visible.is_some(), "{} drew nothing", desc.type_id);
        let saved = app.indicator_list();
        assert!(saved.as_array().unwrap().iter().any(|e| e["id"] == desc.type_id), "{}", desc.type_id);
        assert!(!app.view_state.studies.is_empty());
    }
}

#[test]
fn a_hidden_chart_computes_nothing() {
    let mut app = App::new_for_test();
    let _ = app.update(Message::StartDemoMode);
    let _ = app.update(Message::AddIndicator("desktop.session-volume-profile".into()));
    let _ = app.update(Message::SetLayout(zentra_workspace::grid::LayoutId::TwoH));
    let other = app.cells.keys().find(|k| **k != app.active).unwrap().clone();
    let _ = app.update(Message::ToggleMaximize(other));
    let hidden = app.cells.values().find(|c| !c.studies.is_empty()).unwrap().view_state.studies.len();
    let _ = app.update(Message::Replay(ReplayMsg::Command(ReplayCommand::Toggle)));
    assert_eq!(app.cells.values().find(|c| !c.studies.is_empty()).unwrap().view_state.studies.len(), hidden);
}

#[test]
fn in_replay_no_indicator_sees_past_the_cursor() {
    for desc in zentra_indicators::catalogue() {
        let mut app = with(desc.type_id, "15");
        let _ = app.update(Message::Replay(ReplayMsg::Command(ReplayCommand::Toggle)));
        let tab = app.active.0.clone();
        let times = app.replay_times(&tab);
        let at = times[times.len() / 2];
        app.doc.tab_mut(&tab).unwrap().replay.as_mut().unwrap().seek(at, &times);
        let _ = app.update(Message::Replay(ReplayMsg::Command(ReplayCommand::Step)));
        let _ = app.update(Message::Replay(ReplayMsg::Command(ReplayCommand::StepBack)));
        let last = app.engine.series.bars().last().unwrap().time_ms;
        let study = app.studies.last().unwrap();
        assert!(last < *times.last().unwrap());
        assert!(study.supplied_to.is_none_or(|t| t <= last), "{}: comparison bars past the cursor", desc.type_id);
        // Nothing is drawn at a later time than the day's end allows: compare with a fresh run.
        let seen = app.engine.series.bars().to_vec();
        let mut fresh = desc.create(&study.inputs, "15");
        let ctx = zentra_indicators::Context { bars: &seen, symbol: &app.engine.symbol.ticker, timeframe: "15", live: false, now_ms: 0 };
        let want = fresh.compute(&ctx);
        if want.fetch.is_empty() {
            assert_eq!(drawings(&study.out), drawings(&want), "{}", desc.type_id);
        }
    }
}

#[test]
fn older_bars_leave_a_zoomed_out_chart_where_it_is() {
    let mut app = with("smt-divergence", "15");
    let all = app.engine.series.bars().to_vec();
    let (symbol, tf) = (app.engine.symbol.ticker.clone(), app.engine.timeframe.clone());
    let before = |ms: i64| zentra_backend::mt5_client::FeedBar { time_ms: all[0].time_ms - ms * 900_000, open: 1.0, high: 1.2, low: 0.9, close: 1.1, volume: 1.0 };
    let zoom = |app: &mut App| {
        app.engine.time_scale.bar_spacing = 2.0;
        app.engine.time_scale.right_offset = 1.0;
        (app.engine.time_scale.bar_spacing, app.engine.time_scale.right_offset)
    };
    let view = zoom(&mut app);
    let _ = app.update(Message::Feed(feed::FeedEvent::OlderBars { symbol, tf, bars: (1..400).rev().map(before).collect() }));
    assert_eq!(app.engine.series.bars().len(), all.len() + 399, "the page was taken");
    assert_eq!((app.engine.time_scale.bar_spacing, app.engine.time_scale.right_offset), view);
}

/// Indicators draw past the last bar, each timeframe by another number of bars: that is no reason
/// to move the chart.
#[test]
fn no_indicator_moves_the_chart_when_the_timeframe_changes() {
    for desc in zentra_indicators::catalogue() {
        let mut app = with(desc.type_id, "15");
        app.engine.time_scale.bar_spacing = 5.0;
        app.engine.time_scale.right_offset = -40.0;
        for tf in ["5", "60", "240", "D", "1", "15"] {
            let _ = app.update(Message::SelectTimeframe(tf.into()));
            assert_eq!((app.engine.time_scale.bar_spacing, app.engine.time_scale.right_offset), (5.0, 10.0), "{} on {tf}", desc.type_id);
        }
    }
}

#[test]
fn a_new_connection_keeps_the_view_and_another_timeframe_keeps_the_zoom() {
    use feed::FeedEvent;
    let mut app = App::new_for_test();
    let bar = |i: i64| zentra_backend::mt5_client::FeedBar { time_ms: i * 900_000, open: 1.0, high: 1.2, low: 0.9, close: 1.1, volume: 1.0 };
    let load = |app: &mut App, tf: &str, from: i64| {
        let _ = app.update(Message::Feed(FeedEvent::Bars { symbol: app.engine.symbol.ticker.clone(), tf: tf.into(), bars: (from..1000).map(bar).collect() }));
    };
    let tf = app.engine.timeframe.clone();
    load(&mut app, &tf, 0);
    // A reader far back in the history.
    app.engine.time_scale.bar_spacing = 2.0;
    app.engine.time_scale.right_offset = -700.0;
    app.set_data_source(state::DataSource::DisconnectedReal);
    load(&mut app, &tf, 500);
    assert_eq!((app.engine.time_scale.bar_spacing, app.engine.time_scale.right_offset), (2.0, -700.0));
    assert_eq!(app.engine.series.bars().len(), 1000, "the history from before stays");

    // Less history chosen in the settings: the view stays, the older bars go.
    app.engine.time_scale.right_offset = 3.0;
    load(&mut app, &tf, 500);
    assert_eq!((app.engine.series.bars().len(), app.engine.time_scale.right_offset), (500, 3.0));

    let market = (app.engine.symbol.ticker.clone(), "240".to_string());
    app.pending_load = Some(market);
    load(&mut app, "240", 0);
    assert_eq!((app.engine.time_scale.bar_spacing, app.engine.time_scale.right_offset), (2.0, 10.0));
}

#[test]
fn smt_waits_for_the_account_s_symbols() {
    use feed::{FeedCommand, FeedEvent};
    let mut app = App::new_for_test();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let _ = app.update(Message::Feed(FeedEvent::Connected(tx)));
    let _ = app.update(Message::Feed(FeedEvent::Status(zentra_backend::mt5_client::Mt5Status { terminal_connected: true, hello: None, ops: Vec::new() })));
    let _ = app.update(Message::SelectSymbol("NAS100".into()));
    let _ = app.update(Message::AddIndicator("smt-divergence".into()));
    let info = |name: &str| serde_json::from_value::<zentra_backend::mt5_client::FeedSymbol>(serde_json::json!({ "name": name, "digits": 2, "point": 0.01 })).unwrap();
    let (tf, start) = (app.engine.timeframe.clone(), 1_700_000_000_000i64);
    let bar = |i: i64| zentra_backend::mt5_client::FeedBar { time_ms: start + i * 3_600_000, open: 1.0, high: 1.2, low: 0.9, close: 1.1, volume: 1.0 };
    let _ = app.update(Message::Feed(FeedEvent::SymbolInfo(info("NAS100"))));
    let _ = app.update(Message::Feed(FeedEvent::Bars { symbol: "NAS100".into(), tf, bars: (0..300).map(bar).collect() }));
    let mut asked = || std::iter::from_fn(|| rx.try_recv().ok()).find_map(|c| match c {
        FeedCommand::Fetch { key, instance, id, requests } => Some((key, instance, id, requests)),
        _ => None,
    });
    assert!(asked().is_none(), "the symbols are not known yet");
    let _ = app.update(Message::Feed(FeedEvent::Symbols(vec![info("NAS100"), info("SP500")])));
    assert_eq!(asked().expect("the comparison is asked for").3[0].symbol, "SP500");
}

/// The indicators of this computer sit under "My scripts", not among the built-in ones.
#[test]
fn local_indicators_are_told_apart() {
    let local: Vec<_> = zentra_indicators::local_indicators().iter().map(|d| d.type_id).collect();
    for d in study_app::descriptors() {
        assert_eq!(study_app::is_local(d.type_id), local.contains(&d.type_id), "{}", d.type_id);
    }
    assert!(!study_app::is_local("smt-divergence") && !study_app::is_local("desktop.session-volume-profile"));
}
