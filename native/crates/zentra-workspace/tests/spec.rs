//! One test per sentence of Part 1 of the Phase 6D specification.

use serde_json::{Map, Value, json};
use zentra_workspace::app::App;
use zentra_workspace::grid::{Axis, LayoutId, Tracks};
use zentra_workspace::presets::Library;
use zentra_workspace::replay::*;
use zentra_workspace::settings::*;
use zentra_workspace::shortcuts::{COMMANDS, Shortcuts};
use zentra_workspace::workspace::{SyncLink, Workspace};

fn ids(ws: &Workspace) -> Vec<String> {
    ws.charts().iter().map(|c| c.id.clone()).collect()
}

#[test]
fn layouts_with_rects_maximise_swap_and_splits() {
    assert_eq!(LayoutId::NAMED.map(|l| l.len()), [1, 2, 2, 3, 3, 3, 3, 4, 4, 4, 8]);
    let grids = (1..=4).flat_map(|c| (1..=4).map(move |r| LayoutId::grid(c, r)));
    for l in LayoutId::NAMED.into_iter().chain(grids) {
        let rects = Tracks::even(l).rects(l, 802.0, 602.0, 2.0);
        let area: f32 = rects.iter().map(|r| r.w * r.h).sum();
        assert!(area > 802.0 * 602.0 * 0.97 && area <= 802.0 * 602.0, "{l:?}");
        assert_eq!(LayoutId::from_id(&l.id()), Some(l));
    }
    let mut ws = Workspace::new("EURUSD", "60");
    ws.set_layout(LayoutId::ThreeL);
    ws.toggle_maximize("c2");
    assert_eq!(ws.visible(100.0, 100.0, 0.0).len(), 1);
    ws.toggle_maximize("c2");
    assert!(ws.swap("c1", "c3"));
    assert_eq!(ids(&ws), ["c3", "c2", "c1"]);
    assert_eq!(ws.tracks.splitters(ws.layout(), 100.0, 100.0, 2.0).len(), 2);
    assert!(ws.resize(Axis::Columns, 0, 100.0, 800.0));
    assert_eq!(ws.tracks.cols, [0.625, 0.375]);
    ws.resize(Axis::Columns, 0, 10_000.0, 800.0);
    assert!((ws.tracks.cols[1] - 0.1).abs() < 1e-6);
}

#[test]
fn each_layout_keeps_its_sizes_and_old_ids_still_load() {
    let mut ws = Workspace::new("EURUSD", "60");
    ws.set_layout(LayoutId::FourL);
    // The seam beside the big chart is one line; the two between the small ones stop at it.
    let lines = ws.tracks.splitters(ws.layout(), 102.0, 104.0, 2.0);
    assert_eq!(lines.iter().map(|s| (s.axis, s.index, s.rect.h.round(), s.rect.w)).collect::<Vec<_>>()[0], (Axis::Columns, 0, 104.0, 2.0));
    assert_eq!(lines[1..].iter().map(|s| (s.index, s.rect.x)).collect::<Vec<_>>(), [(0, 52.0), (1, 52.0)]);
    ws.resize(Axis::Columns, 0, 100.0, 1000.0);
    ws.set_layout(LayoutId::grid(3, 3));
    assert_eq!((ws.layout().id().as_str(), ws.charts().len()), ("g3x3", 9));
    let mut ws = Workspace::from_value(&ws.to_value());
    ws.set_layout(LayoutId::FourL);
    assert!((ws.tracks.cols[0] - 0.6).abs() < 1e-4);
    ws.tracks.reset(Axis::Columns);
    assert_eq!(ws.tracks, Tracks::even(LayoutId::FourL));

    let old = |v| Workspace::from_value(&v);
    let ws = old(serde_json::json!({"layout": "3l", "trackSizes": {"cols": [0.7, 0.3], "rows": [0.5, 0.5]}}));
    assert_eq!((ws.layout(), ws.tracks.cols[0]), (LayoutId::ThreeL, 0.7));
    let ws = old(serde_json::json!({"layout": "3-top", "trackSizes": {"3-top": {"rows": [3, 1]}}}));
    assert_eq!((ws.layout(), ws.tracks.rows[0], ws.tracks.cols[0]), (LayoutId::ThreeT, 0.75, 0.5));
}

#[test]
fn a_smaller_layout_keeps_the_active_chart_and_a_larger_one_restores() {
    let mut ws = Workspace::new("EURUSD", "60");
    ws.set_layout(LayoutId::Four);
    ws.set_symbol("c4", "XAUUSD");
    ws.set_active("c4");
    ws.set_layout(LayoutId::TwoH);
    assert!(ids(&ws).contains(&"c4".into()));
    assert_eq!(ws.hidden().len(), 2);
    assert!(ws.set_layout(LayoutId::Four).is_empty());
    assert_eq!(ws.chart("c4").unwrap().symbol, "XAUUSD");
}

#[test]
fn tabs_add_close_reorder_rename_reopen_and_never_empty() {
    let mut app = App::default();
    assert!(!app.close_tab("main"));
    let b = app.add_tab("main").unwrap();
    assert!(app.reorder(&b, 0) && app.windows[0].active_tab().id == b);
    assert!(app.rename(&b, " Gold "));
    assert_eq!(app.tab(&b).unwrap().name.as_deref(), Some("Gold"));
    assert!(app.close_tab(&b));
    assert_eq!(app.reopen("main"), Some(b.clone()));
    assert_eq!(app.tab(&b).unwrap().name.as_deref(), Some("Gold"));
    let w = app.move_to_window(&b).unwrap();
    assert!(!app.close_tab("main"));
    assert!(app.close_window(&w) && app.windows.len() == 1 && app.windows[0].tabs.len() == 2);
}

#[test]
fn sync_links_charts() {
    let mut ws = Workspace::new("EURUSD", "60");
    ws.set_layout(LayoutId::Four);
    // A new workspace links nothing.
    assert!(ws.crosshair_targets("c1").is_empty());
    ws.set_sync(SyncLink::Crosshair, true);
    assert_eq!(ws.crosshair_targets("c1").len(), 3);
    assert_eq!(ws.set_symbol("c1", "XAUUSD"), ["c1"]);
    ws.set_sync(SyncLink::Timeframe, true);
    assert_eq!(ws.set_timeframe("c2", "5").len(), 4);
    ws.all_charts_mut()[0].rest.insert("priceStyle".into(), json!("line"));
    assert_eq!(ws.set_sync(SyncLink::Style, true).len(), 3);
    // Popped out and back.
    let popped = ws.pop_out();
    assert_eq!(ws.layout().len(), 3);
    assert!(ws.bring_back(&popped));
    assert_eq!((ws.layout(), ids(&ws)), (LayoutId::Four, vec!["c1".into(), "c2".into(), "c3".into(), "c4".into()]));
}

#[test]
fn a_synced_change_is_not_sent_on() {
    let mut ws = Workspace::new("EURUSD", "60");
    ws.set_layout(LayoutId::TwoH);
    ws.set_sync(SyncLink::Symbol, true);
    assert_eq!(ws.set_symbol("c1", "XAUUSD").len(), 2);
    assert!(ws.set_symbol("c2", "XAUUSD").is_empty());
}

#[test]
fn drawings_merge_when_sync_is_turned_on_and_nothing_is_deleted() {
    let mut ws = Workspace::new("EURUSD", "60");
    ws.set_layout(LayoutId::TwoH);
    ws.set_drawings("c1", vec![json!({"id":"dw-1","p":1})]);
    ws.set_drawings("c2", vec![json!({"id":"dw-1","p":2})]);
    ws.set_sync(SyncLink::Drawings, true);
    for c in ws.charts() {
        assert_eq!(c.drawings.len(), 2);
    }
}

#[test]
fn only_charts_of_one_symbol_share_drawings() {
    let mut ws = Workspace::new("EURUSD", "60");
    ws.set_layout(LayoutId::ThreeL);
    ws.set_symbol("c3", "XAUUSD");
    ws.set_sync(SyncLink::Drawings, true);
    assert_eq!(ws.set_drawings("c1", vec![json!({"id":"a"})]), ["c2"]);
    assert!(ws.chart("c3").unwrap().drawings.is_empty());
}

#[test]
fn one_document_for_all_tabs_windows_and_charts() {
    let mut app = App::default();
    let b = app.add_tab("main").unwrap();
    app.tab_mut(&b).unwrap().workspace.set_layout(LayoutId::grid(3, 2));
    app.move_to_window(&b).unwrap();
    let back = App::load(Some(&app.save()), &[]);
    assert!(!back.damaged);
    assert_eq!(back.app.save(), app.save());
    assert_eq!(back.app.tab(&b).unwrap().workspace.charts().len(), 6);

    let files = std::collections::BTreeMap::from([
        ("k-tabs".to_string(), r#"{"active":"x1","tabs":["main","x1"]}"#.to_string()),
        ("k-tab-x1".to_string(), r#"{"layout":"2v","charts":[{"id":"c1","symbol":"XAUUSD"}]}"#.to_string()),
    ]);
    let old = App::from_legacy("k", &files, &[]);
    assert_eq!(old.app.windows[0].active_tab().workspace.charts()[1].symbol, "XAUUSD");
}

#[test]
fn a_bad_value_takes_its_default_and_the_rest_loads() {
    let doc = json!({"version":1,"extra":7,"windows":[{"id":"main","tabs":[{"id":"main","later":true,"state":{
        "layout":"99","activeCellId":5,"trackSizes":"x","sync":{"symbol":true,"crosshair":"no"},"unknown":1,
        "charts":[{"id":"c1","symbol":4,"timeframe":"5","newField":[1]}]}}]}]});
    let loaded = App::load(Some(&doc.to_string()), &[]);
    assert!(!loaded.damaged);
    let ws = &loaded.app.windows[0].tabs[0].workspace;
    assert_eq!((ws.layout(), ws.active().symbol.as_str(), ws.active().timeframe.as_str()), (LayoutId::One, "EURUSD", "5"));
    assert!(ws.sync.get(SyncLink::Symbol) && !ws.sync.get(SyncLink::Crosshair));
    let saved: Value = serde_json::from_str(&loaded.app.save()).unwrap();
    assert_eq!(saved["extra"], 7);
    assert_eq!(saved["windows"][0]["tabs"][0]["later"], true);
    assert_eq!(saved["windows"][0]["tabs"][0]["state"]["unknown"], 1);
    assert_eq!(saved["windows"][0]["tabs"][0]["state"]["charts"][0]["newField"], json!([1]));
    for bad in ["{", "[]", r#"{"windows":[]}"#] {
        assert!(App::load(Some(bad), &[]).damaged, "{bad}");
    }
    assert!(!App::load(None, &[]).damaged);
}

#[test]
fn saved_layouts_hold_no_symbol_or_drawing() {
    let mut ws = Workspace::new("XAUUSD", "15");
    ws.set_drawings("c1", vec![json!({"id":"a"})]);
    let mut lib = Library::default();
    assert!(lib.save("B", &mut ws, &["box".into()], 1));
    lib.save("a", &mut ws, &[], 2);
    let text = lib.write();
    let state: Value = serde_json::from_str::<Value>(&text).unwrap()["presets"][0]["state"].clone();
    assert!(!text.contains("XAUUSD") && state["charts"][0].get("drawings").is_none());
    let mut back = Library::read(Some(&text));
    assert_eq!(back.presets[0].name, "a");
    assert_eq!(back.active_of(&ws), Some("a"));
    assert!(!back.rename("a", "B", false) && back.rename("a", "B", true));
    assert!(back.delete("B") && back.presets.is_empty());
    assert!(Library::read(Some("{")).damaged);
}

#[test]
fn shortcuts_have_defaults_changes_and_conflicts() {
    let s = Shortcuts::default();
    assert_eq!((COMMANDS.len(), s.conflicts().len()), (31, 0));
    assert_eq!(s.resolve("mod+t", false), Some("desktop.tabs.new"));
    let edited = Shortcuts::from_json(Some(r#"{"desktop.tabs.new":["ctrl+w"]}"#));
    assert_eq!(edited.conflicts(), [("ctrl+w".to_string(), vec!["desktop.tabs.new", "desktop.tabs.close"])]);
}

#[test]
fn typed_settings_with_defaults_ranges_and_a_change_set() {
    let saved: Map<String, Value> = serde_json::from_value(json!({"rightOffset": 9999, "upColor": "red", "showLastPriceLine": false})).unwrap();
    let mut form = Form::open(chart_schema(), &saved);
    assert_eq!((form.get("rightOffset"), form.get("upColor")), (Some(&json!(500)), Some(&json!("#26a69a"))));
    assert!(form.set("rightOffset", &json!(20)).is_some());
    assert_eq!(form.changes().len(), 1);
    assert_eq!(form.cancel()["rightOffset"], 500);
    assert!(form.changes().is_empty());
    assert_eq!(form.reset()["showLastPriceLine"], true);
    for i in chart_schema().iter().chain(&app_schema()) {
        assert_eq!(i.accept(&i.default).as_ref(), Some(&i.default), "{}", i.key);
    }
}

#[test]
fn input_schema_for_every_indicator_kind() {
    let cases = [
        (Kind::Number { min: 0.0, max: 1.0, step: 0.1 }, json!(0.5), json!("a")),
        (Kind::Integer { min: 1, max: 9 }, json!(3), json!(true)),
        (Kind::Bool, json!(true), json!(1)),
        (Kind::Choice(vec!["a".into()]), json!("a"), json!("b")),
        (Kind::Colour, json!("#aabbcc"), json!("#zz")),
        (Kind::Source, json!("hl2"), json!("mid")),
        (Kind::Symbol, json!("EURUSD"), json!("")),
        (Kind::Timeframe, json!("60"), json!(60)),
        (Kind::Session, json!("0930-1600"), json!("2500-1600")),
        (Kind::Text, json!("note"), json!(null)),
    ];
    for (kind, good, bad) in cases {
        let input = Input::new("k", "K", kind, good.clone());
        assert_eq!((input.accept(&good), input.accept(&bad)), (Some(good), None), "{:?}", input.kind);
    }
    let core = zentra_core::InputSchema::int("len", "Length", 14, 1.0, 100.0, 1.0);
    assert_eq!(Input::from_core(&core).accept(&json!(500)), Some(json!(100)));
}

#[test]
fn replay_speeds_step_and_go_to() {
    const H: i64 = 3_600_000;
    let times: Vec<i64> = (0..24 * 14).map(|i| i * H).collect();
    let mut r = Replay::default();
    assert_eq!(r.pick(10 * H + 5, &times), Seek::Moved { restart_account: true });
    assert_eq!((r.cursor(), r.visible_len(&times)), (Some(10 * H), 11));
    assert!(r.step(&times));
    assert_eq!(r.step_back(&times), Seek::Moved { restart_account: true });
    assert_eq!(r.seek(GoTo::Day.target(10 * H, "Etc/UTC") - 1, &times), Seek::Moved { restart_account: false });
    assert_eq!(r.cursor(), Some(23 * H));
    assert_eq!(GoTo::At(10_000 * H).target(0, "Etc/UTC"), 10_000 * H);
    assert_eq!(r.pick(*times.last().unwrap(), &times), Seek::Refused);
    r.faster(100, 0);
    assert_eq!(r.speed().0, "100x");
    assert!(interval_enabled("1", &["5"]) && !interval_enabled("60", &["5"]) && interval_enabled("auto", &[]));
}

#[test]
fn a_replay_of_several_charts_moves_by_the_interval_and_over_a_closed_market() {
    // One-minute bars, a gap, one-minute bars.
    let minute = 60_000;
    let times: Vec<i64> = (0..10).chain(100..110).map(|i| i * minute).collect();
    let mut r = Replay::default();
    r.stride = 5 * minute;
    r.pick(2 * minute - 1, &times);
    assert!(r.step(&times));
    assert_eq!((r.until(), r.cursor()), (Some(7 * minute - 1), Some(6 * minute)));
    r.step(&times);
    assert_eq!(r.cursor(), Some(9 * minute));
    r.step(&times);
    assert_eq!((r.until(), r.cursor()), (Some(105 * minute - 1), Some(104 * minute)));
    r.step(&times);
    assert_eq!(r.remaining(&times), 0);
    r.finish();
    assert_eq!((r.cursor(), r.until()), (None, None));
}

#[test]
fn replay_takes_the_time_as_a_parameter() {
    let times = [0, 1, 2];
    let mut r = Replay::default();
    r.pick(0, &times);
    r.toggle_play(1000);
    assert!(!r.tick(1999, &times));
    assert!(r.tick(2000, &times));
    assert_eq!(r.due(), Some(3000));
    assert!(r.tick(9000, &times));
    assert!(!r.playing() && r.due().is_none());
}

#[test]
fn the_crate_does_not_depend_on_drawings() {
    assert!(!include_str!("../Cargo.toml").contains("zentra-drawings"));
}

#[test]
fn wheel_holds_opens_and_picks() {
    use zentra_workspace::wheel::*;
    let mut w = Wheel::default();
    w.alt_down(0);
    assert!(!w.due(179) && w.due(180));
    w.show(0.0, 0.0, 800.0, 600.0, timeframe_items(&[], "60"));
    assert_eq!(w.click(154.0, 154.0), Outcome::SwitchMode(Mode::Timeframes));
    w.pointer(154.0, 60.0);
    assert_eq!(w.alt_up(), Outcome::Pick(Mode::Tools, "1".into()));
    w.alt_down(0);
    w.interrupt();
    assert!(!w.due(1000));
}

#[test]
fn take_look_copies_the_look_and_nothing_else() {
    let saved = |symbol: &str, theme: &str, extra: Value| {
        let tab = |id: &str| json!({"id": id, "state": {"theme": theme, "timezone": "Asia/Tokyo", "charts": [{"id": "c1", "symbol": symbol, "timeframe": "5"}]}});
        let mut doc = json!({"windows": [{"id": "main", "active": "a", "tabs": [tab("a"), tab("b")]}]});
        doc.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        App::load(Some(&doc.to_string()), &[]).app
    };
    let mut from = saved("EURUSD", "quiet-light", json!({"shortcuts": {"x": ["ctrl+y"]}}));
    let tab = from.windows[0].active_tab().id.clone();
    from.tab_mut(&tab).unwrap().workspace.all_charts_mut().iter_mut().for_each(|c| {
        c.rest.insert("priceStyle".into(), json!("bar"));
    });
    from.share_settings(&tab);
    let mut to = saved("BTCUSDT", "quiet-dark", json!({"language": "vi", "favoriteSymbols": ["ETHUSDT"]}));
    let markets = |a: &App| a.windows[0].tabs.iter().map(|t| (t.id.clone(), t.workspace.active().symbol.clone(), t.workspace.active().timeframe.clone())).collect::<Vec<_>>();
    let before = markets(&to);
    to.take_look(&from);
    for t in to.windows[0].tabs.iter() {
        assert_eq!((&t.workspace.rest["theme"], &t.workspace.active().rest["priceStyle"]), (&json!("quiet-light"), &json!("bar")));
        assert_eq!(t.workspace.rest["timezone"], json!("Asia/Tokyo"));
    }
    assert_eq!(markets(&to), before);
    assert_eq!(to.rest.get("shortcuts"), from.rest.get("shortcuts"));
    assert!(to.rest.get("language").is_none(), "English is the absence of a language");
    assert_eq!(to.rest["favoriteSymbols"], json!(["ETHUSDT"]));
}
