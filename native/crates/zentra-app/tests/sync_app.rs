//! The rail's "Share drawings between all charts" switch.
#![allow(dead_code, unused_imports)]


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
#[path = "../src/feed.rs"]
mod feed;
#[path = "../src/mt5_sub.rs"]
mod mt5_sub;
#[path = "../src/state.rs"]
mod state;
#[path = "../src/theme.rs"]
mod theme;

use state::i18n;
use state::{App, Message};
use zentra_drawings::{Anchor, Drawing};
use zentra_workspace::grid::LayoutId;

fn counts(app: &App) -> Vec<usize> {
    let mut all: Vec<_> = app.cells.iter().map(|(key, c)| (*key == app.active, c.view_state.drawings.manager.all().len())).collect();
    all.sort_by_key(|(active, _)| !active);
    all.into_iter().map(|(_, n)| n).collect()
}

fn draw(app: &mut App, price: f64) {
    let anchors = vec![Anchor { time_ms: 1_700_000_000_000, price }, Anchor { time_ms: 1_700_003_600_000, price }];
    assert!(app.view_state.drawings.manager.add(Drawing::new("trendline", anchors), None).is_some());
    let _ = app.update(Message::CloseMenu);
}

fn on(app: &App, symbol: &str) -> Vec<f64> {
    let cell = app.cells.values().find(|c| c.engine.symbol.ticker == symbol).unwrap();
    cell.view_state.drawings.manager.all().iter().map(|d| d.anchors[0].price).collect()
}

#[test]
fn charts_of_one_symbol_always_share_and_sync_copies_to_the_others() {
    let mut app = App::new_for_test();
    let _ = app.update(Message::SetLayout(LayoutId::TwoH));
    assert!(!app.sync_drawings());
    draw(&mut app, 1.1);
    assert_eq!(counts(&app), [1, 1]);

    // Another symbol has its own drawings.
    let first = app.engine.symbol.ticker.clone();
    let other = if first == "XAUUSD" { "EURUSD" } else { "XAUUSD" };
    let _ = app.update(Message::SelectSymbol(other.into()));
    assert_eq!((on(&app, &first), on(&app, other)), (vec![1.1], vec![]));
    draw(&mut app, 1.2);
    assert_eq!((on(&app, &first), on(&app, other)), (vec![1.1], vec![1.2]));

    // On: a new drawing goes to both, and an edit or a removal follows it.
    let _ = app.update(Message::ToggleDrawingSync);
    draw(&mut app, 1.3);
    assert_eq!((on(&app, &first), on(&app, other)), (vec![1.1, 1.3], vec![1.2, 1.3]));
    let id = app.view_state.drawings.manager.all().iter().find(|d| d.anchors[0].price == 1.3).unwrap().id.clone();
    app.view_state.drawings.manager.edit(&id, |d| d.anchors[0].price = 1.4);
    let _ = app.update(Message::CloseMenu);
    assert_eq!((on(&app, &first), on(&app, other)), (vec![1.1, 1.4], vec![1.2, 1.4]));

    // Off: linked drawings part.
    let _ = app.update(Message::ToggleDrawingSync);
    app.view_state.drawings.manager.edit(&id, |d| d.anchors[0].price = 1.5);
    let _ = app.update(Message::CloseMenu);
    assert_eq!((on(&app, &first), on(&app, other)), (vec![1.1, 1.4], vec![1.2, 1.5]));

    let _ = app.update(Message::ToggleDrawingSync);
    app.view_state.drawings.manager.remove(&id);
    let _ = app.update(Message::CloseMenu);
    assert_eq!((on(&app, &first), on(&app, other)), (vec![1.1], vec![1.2]));
}

#[test]
fn a_drawing_being_placed_shows_on_the_other_charts_while_synced() {
    use zentra_chart::ChartInteraction as I;
    use zentra_drawings::Input;
    for synced in [false, true] {
        let mut app = App::new_for_test();
        let _ = app.update(Message::SetLayout(LayoutId::TwoH));
        if synced {
            let _ = app.update(Message::ToggleDrawingSync);
        }
        let key = app.active.clone();
        let size = iced::Size::new(700.0, 500.0);
        let _ = app.update(Message::Cell(key.clone(), I::Resized { plot_width: 640.0, plot_height: 470.0 }));
        app.view_state.drawings.manager.set_tool(Some("trendline"));
        let mut act = |input| {
            let _ = app.update(Message::Cell(key.clone(), I::Drawing { input, size, crosshair: None }));
        };
        let at = |x, y| zentra_drawings::Pt { x, y };
        act(Input::Down { pos: at(200.0, 200.0), mods: Default::default(), at_ms: 0 });
        act(Input::Up { pos: at(200.0, 200.0), mods: Default::default() });
        act(Input::Move { pos: at(300.0, 260.0), mods: Default::default(), pressed: false });
        let seen: Vec<_> = app.cells.iter().filter(|(k, _)| **k != key).filter_map(|(_, c)| c.view_state.visitor.clone()).collect();
        assert_eq!(seen.iter().map(|d| d.anchors.len()).collect::<Vec<_>>(), if synced { vec![2] } else { vec![] });
        // Placed: the copy takes the preview's place.
        let mut act = |input| {
            let _ = app.update(Message::Cell(key.clone(), I::Drawing { input, size, crosshair: None }));
        };
        act(Input::Down { pos: at(300.0, 260.0), mods: Default::default(), at_ms: 900 });
        act(Input::Up { pos: at(300.0, 260.0), mods: Default::default() });
        assert!(app.cells.values().all(|c| c.view_state.visitor.is_none()));
        assert_eq!(counts(&app), [1, 1]);
    }
}
