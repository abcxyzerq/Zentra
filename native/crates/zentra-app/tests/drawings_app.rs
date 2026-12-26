//! `zentra-app` has no library target, so the modules are included by path.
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

use std::path::PathBuf;

use state::drawing_app::{DrawingMsg, key_event};
use state::drawing_store::{DrawingStore, file_key};
use state::{App, LaunchOptions, Message};
use zentra_chart::ChartInteraction;
use zentra_drawings::{Anchor, Controller, Drawing, Input, Magnet, Mods, Pt};

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zentra-drawings-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn add(c: &mut Controller) {
    c.manager.add(Drawing::new("hline", vec![Anchor { time_ms: 1, price: 2.0 }]), None).unwrap();
}

fn file(dir: &std::path::Path, symbol: &str) -> PathBuf {
    dir.join("presets").join(format!("{}.json", file_key(symbol)))
}

fn click(app: &mut App, x: f64, y: f64, at_ms: u64) {
    let size = iced::Size::new(1200.0, 700.0);
    let pos = Pt { x, y };
    for input in [Input::Down { pos, mods: Mods::default(), at_ms }, Input::Up { pos, mods: Mods::default() }] {
        let _ = app.update(Message::Chart(ChartInteraction::Drawing { input, size, crosshair: None }));
    }
}

#[test]
fn select_tool_click_twice_undo_redo_and_change_symbol_and_back() {
    let mut app = App::new_for_test();
    let _ = app.update(Message::Drawing(DrawingMsg::Tool("trendline")));
    click(&mut app, 300.0, 200.0, 1000);
    click(&mut app, 600.0, 150.0, 2000);
    let count = |app: &App| app.view_state.drawings.manager.all().len();
    assert_eq!(count(&app), 1);
    let _ = app.update(Message::Drawing(DrawingMsg::Undo));
    assert_eq!(count(&app), 0);
    let _ = app.update(Message::Drawing(DrawingMsg::Redo));
    assert_eq!(count(&app), 1);
    let _ = app.update(Message::SelectSymbol("XAUUSD".into()));
    assert_eq!(count(&app), 0);
    assert!(!app.view_state.drawings.manager.can_undo(), "history belongs to the symbol");
    let _ = app.update(Message::SelectSymbol("EURUSD".into()));
    assert_eq!(count(&app), 1);
}

#[test]
fn one_file_per_symbol_even_when_names_differ_only_in_case() {
    let dir = temp("case");
    let mut store = DrawingStore::new(Some(dir.clone()));
    let mut c = Controller::default();
    for symbol in ["EURUSD", "eurusd", "EUR/USD#"] {
        store.switch(&mut c, symbol, false).unwrap();
        add(&mut c);
    }
    store.save(&c).unwrap();
    for symbol in ["EURUSD", "eurusd", "EUR/USD#"] {
        let text = std::fs::read_to_string(file(&dir, symbol)).unwrap();
        assert!(text.contains(&format!("\"symbol\":\"{symbol}\"")), "{text}");
    }
    let mut again = Controller::default();
    DrawingStore::new(Some(dir.clone())).switch(&mut again, "eurusd", false).unwrap();
    assert_eq!(again.manager.all().len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn unreadable_json_is_kept_as_bad_before_anything_new_is_written() {
    let dir = temp("bad");
    std::fs::create_dir_all(dir.join("presets")).unwrap();
    std::fs::write(file(&dir, "X"), "not json").unwrap();
    let mut store = DrawingStore::new(Some(dir.clone()));
    let mut c = Controller::default();
    assert!(store.switch(&mut c, "X", false).is_err());
    let bad = dir.join("presets").join(format!("{}.json.bad", file_key("X")));
    assert_eq!(std::fs::read_to_string(bad).unwrap(), "not json");
    add(&mut c);
    store.save(&c).unwrap();
    assert!(std::fs::read_to_string(file(&dir, "X")).unwrap().contains("hline"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn nothing_is_written_after_a_failed_read_and_a_failed_write_is_retried() {
    let dir = temp("fail");
    // A directory where the file should be: reading fails.
    std::fs::create_dir_all(file(&dir, "X")).unwrap();
    let mut store = DrawingStore::new(Some(dir.clone()));
    let mut c = Controller::default();
    assert!(store.switch(&mut c, "X", false).is_err());
    add(&mut c);
    store.save(&c).unwrap();
    assert!(file(&dir, "X").is_dir());

    store.switch(&mut c, "Y", false).unwrap();
    add(&mut c);
    std::fs::create_dir_all(file(&dir, "Y")).unwrap();
    assert!(store.save(&c).is_err());
    std::fs::remove_dir_all(file(&dir, "Y")).unwrap();
    add(&mut c);
    store.save(&c).unwrap();
    assert!(file(&dir, "Y").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn demo_symbols_are_not_written_and_settings_are() {
    let dir = temp("demo");
    let mut store = DrawingStore::new(Some(dir.clone()));
    let mut c = Controller::default();
    store.switch(&mut c, "EURUSD", true).unwrap();
    add(&mut c);
    c.manager.settings.magnet = Magnet::Strong;
    store.save(&c).unwrap();
    assert!(!dir.exists());
    store.switch(&mut c, "EURUSD", false).unwrap();
    c.manager.settings.keep_drawing = true;
    c.manager.settings.favourites.push("ray".into());
    store.save(&c).unwrap();
    let mut again = Controller::default();
    DrawingStore::new(Some(dir.clone())).load_settings(&mut again).unwrap();
    assert!(again.manager.settings.keep_drawing);
    assert_eq!(again.manager.settings.magnet, Magnet::Strong);
    assert_eq!(again.manager.settings.favourites, ["ray"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn demo_drawings_put_six_on_the_chart_with_the_trend_line_selected() {
    // Demo mode reads and writes no user files.
    let (app, _) = App::new_with_options(LaunchOptions { demo: true, demo_drawings: true, ..Default::default() });
    let manager = &app.view_state.drawings.manager;
    let tools: Vec<_> = manager.all().iter().map(|d| d.tool.as_str()).collect();
    assert_eq!(tools, ["trendline", "fib-retracement", "position", "rect", "text", "anchored-vwap"]);
    assert_eq!(manager.selected().unwrap().tool, "trendline");
}

#[test]
fn keys_taken_by_a_text_field_do_not_act_on_drawings() {
    use iced::event::Status;
    let press = iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Delete),
        modified_key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Delete),
        physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Delete),
        location: iced::keyboard::Location::Standard,
        modifiers: iced::keyboard::Modifiers::default(),
        text: None,
        repeat: false,
    });
    let id = iced::window::Id::unique();
    assert!(key_event(press.clone(), Status::Captured, id).is_none());
    assert!(key_event(press, Status::Ignored, id).is_some());
}
