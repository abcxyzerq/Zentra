//! The last items of the workspace phase: swapping charts, drawing sync, the replay interval,
//! the favourites bar, indicator names and the indicator history.

use iced::Point;
use serde_json::{Value, json};
use zentra_drawings::{Anchor, Drawing};
use zentra_workspace::grid::LayoutId;

use crate::state::drawing_app::DrawingMsg;
use crate::state::drawing_store::DrawingStore;
use crate::state::replay_app::{ReplayCommand, ReplayMsg};
use crate::state::swap::SwapMsg;
use crate::state::{App, ChartKey, Message};

fn send(app: &mut App, message: Message) {
    let _ = app.update(message);
}

fn keys(app: &App) -> Vec<ChartKey> {
    let tab = app.doc.tab(&app.active.0).unwrap();
    tab.workspace.charts().iter().map(|c| (tab.id.clone(), c.id.clone())).collect()
}

fn two_charts() -> App {
    let mut app = App::new_for_test();
    send(&mut app, Message::SetLayout(LayoutId::TwoH));
    app
}

#[test]
fn a_dragged_chart_swaps_with_the_one_it_is_dropped_on() {
    let mut app = two_charts();
    let (first, second) = (keys(&app)[0].clone(), keys(&app)[1].clone());
    let window = app.windows.get(&app.focus).copied().unwrap_or_else(iced::window::Id::unique);
    let drag = |app: &mut App, over: Option<&ChartKey>| {
        send(app, Message::Swap(SwapMsg::Grab(first.clone())));
        send(app, Message::Pointer(window, Point::new(10.0, 10.0)));
        send(app, Message::Pointer(window, Point::new(900.0, 10.0)));
        send(app, Message::Swap(SwapMsg::Enter(second.1.clone())));
        if over.is_none() {
            send(app, Message::Swap(SwapMsg::Leave(second.1.clone())));
        }
    };
    let before = keys(&app);

    drag(&mut app, None);
    send(&mut app, Message::PointerReleased);
    assert_eq!(keys(&app), before, "dropped outside");

    drag(&mut app, Some(&second));
    send(&mut app, Message::KeyPress { window, chord: None, key: Some(zentra_drawings::Key::Escape) });
    send(&mut app, Message::PointerReleased);
    assert_eq!(keys(&app), before, "Escape");

    drag(&mut app, Some(&second));
    send(&mut app, Message::PointerReleased);
    assert_eq!(keys(&app), [second.clone(), first.clone()]);

    // A click without a drag still changes places with the next chart.
    send(&mut app, Message::Swap(SwapMsg::Grab(first.clone())));
    send(&mut app, Message::PointerReleased);
    assert_eq!(keys(&app), before);
}

/// Real prices, so that drawings go to disk.
fn saved_app(dir: &std::path::Path) -> App {
    let mut app = two_charts();
    app.demo = false;
    app.drawing_store = DrawingStore::new(Some(dir.to_path_buf()));
    for cell in app.cells.values_mut() {
        cell.using_demo = false;
        cell.loaded = None;
    }
    send(&mut app, Message::PointerReleased);
    app
}

fn draw(app: &mut App, key: &ChartKey, price: f64) {
    let cell = app.cells.get_mut(key).unwrap();
    let line = Drawing::new("hline", vec![Anchor { time_ms: 0, price }]);
    assert!(cell.view_state.drawings.manager.add(line, None).is_some());
    send(app, Message::PointerReleased);
}

fn prices(app: &App, key: &ChartKey) -> Vec<f64> {
    let mut out: Vec<f64> = app.cells[key].view_state.drawings.manager.all().iter().map(|d| d.anchors[0].price).collect();
    out.sort_by(f64::total_cmp);
    out
}

#[test]
fn drawings_of_a_symbol_are_shared_and_survive_a_restart() {
    let dir = std::env::temp_dir().join(format!("zentra-sync-{}", crate::state::script_store::new_id()));
    std::fs::create_dir_all(dir.join("presets")).unwrap();
    let mut app = saved_app(&dir);
    let (a, b) = (keys(&app)[0].clone(), keys(&app)[1].clone());
    draw(&mut app, &a, 1.0);
    draw(&mut app, &b, 2.0);
    send(&mut app, Message::ToggleDrawingSync);
    draw(&mut app, &a, 3.0);
    for key in [&a, &b] {
        assert_eq!(prices(&app, key), [1.0, 2.0, 3.0], "each once");
    }
    app.drawing_store.flush(&app.view_state.drawings.manager.settings.clone(), false).unwrap();

    let again = saved_app(&dir);
    assert_eq!(prices(&again, &keys(&again)[0]), [1.0, 2.0, 3.0]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_later_replay_opens_on_the_interval_last_picked() {
    let mut app = App::new_for_test();
    let toggle = Message::Replay(ReplayMsg::Command(ReplayCommand::Toggle));
    send(&mut app, toggle.clone());
    assert_eq!(app.replay().unwrap().interval, "1");
    send(&mut app, Message::Replay(ReplayMsg::Interval("5")));
    send(&mut app, toggle.clone());
    assert!(app.replay().is_none());
    send(&mut app, toggle);
    assert_eq!(app.replay().unwrap().interval, "5");
}

#[test]
fn the_favourites_bar_shows_only_with_favourites_and_stays_in_the_window() {
    let mut app = App::new_for_test();
    app.doc.rest.insert("favoritesMode".into(), "bar".into());
    assert_eq!(app.favorites_place(), None);
    send(&mut app, Message::Drawing(DrawingMsg::Star("hline")));
    assert_eq!(app.favorites_place().map(|at| at.y), Some(45.0));
    app.doc.rest.insert("favoritesBar".into(), json!([9000.0, 9000.0]));
    let at = app.favorites_place().unwrap();
    let size = app.window_size(&app.focus);
    assert!(at.x < size.width - 50.0 && at.y < size.height - 30.0, "{at:?} {size:?}");
    send(&mut app, Message::Drawing(DrawingMsg::Star("hline")));
    assert_eq!(app.favorites_place(), None);
}

#[test]
fn every_built_in_indicator_has_a_name_in_both_languages() {
    let app = App::new_for_test();
    let files: Vec<Value> = crate::state::i18n::FILES.iter().map(|f| serde_json::from_str(f).unwrap()).collect();
    for d in app.engine.indicators.registry().list() {
        let id = format!("indicator.{}.name", d.id);
        assert_eq!(files[0][&id], d.name, "{id}");
        assert!(files[1][&id].is_string(), "{id}");
    }
}

#[test]
fn adding_and_removing_an_indicator_can_be_undone() {
    let mut app = App::new_for_test();
    let names = |app: &App| app.shown_indicators().into_iter().map(|i| i.1).collect::<Vec<_>>();
    let undo = Message::Drawing(DrawingMsg::Undo);
    let redo = Message::Drawing(DrawingMsg::Redo);
    let start = names(&app);

    send(&mut app, Message::AddIndicator("aroon".into()));
    let added = names(&app);
    assert_eq!(added.len(), start.len() + 1);
    send(&mut app, undo.clone());
    assert_eq!(names(&app), start);
    send(&mut app, redo.clone());
    assert_eq!(names(&app), added);

    let settings = app.indicator_list();
    let first = app.shown_indicators()[0].0.clone();
    send(&mut app, Message::RemoveIndicator(first));
    assert_eq!(names(&app).len(), added.len() - 1);
    send(&mut app, undo);
    assert_eq!(app.indicator_list(), settings);
    assert_eq!(app.workspace().active().rest.get("indicators"), Some(&settings));
}

#[test]
fn the_agents_screen_opens_the_advanced_page() {
    let mut app = App::new_for_test();
    app.open_screen("settings-agents");
    assert!(app.dialog.is_some());
}

#[test]
fn another_market_gets_its_own_price_range() {
    let mut app = App::new_for_test();
    let _ = app.update(Message::StartDemoMode);
    let _ = app.update(Message::SelectSymbol("EURUSD".into()));
    let scale = app.engine.price_scale_mut("main");
    scale.auto_scale = false;
    let _ = app.update(Message::SelectSymbol("BTCUSD".into()));
    let close = app.engine.visible_bars().last().unwrap().close;
    let scale = &app.engine.price_scales["main"];
    assert!(scale.auto_scale);
    let y = scale.price_to_y(close, 0.0, 600.0);
    assert!((0.0..=600.0).contains(&y), "the last price {close} is off the chart, at {y}");
}

#[test]
fn every_drawing_tool_has_an_icon() {
    let missing: Vec<_> = zentra_drawings::TOOLS.iter().map(|t| t.id).filter(|id| crate::icons::glyphs::tool(id).is_none()).collect();
    assert!(missing.is_empty(), "{missing:?}");
}
