//! The indicator rows and the window's own buttons, pressed through the whole layout.

use iced::Color;
use serde_json::json;
use zentra_chart::ChartPalette;

use crate::state::dialogs::{Dialog, DialogMsg};
use crate::ui::indicator_dialog::layout;
use crate::state::cell::Place;
use crate::state::drawing_app::DrawingMsg;
use crate::state::legend_app::{LegendMsg, VOLUME};
use crate::state::window_frame::FrameMsg;
use crate::state::{App, Menu, Message};
use crate::ui::legend::{HEIGHT, entries, fold_top};
use iced::advanced::{Shell, clipboard, layout::{Layout, Limits}, widget::Tree};
use iced::{Point, Size, mouse};

/// Sends mouse events to the main window, each at its place, and lets the app act on every
/// message, as the runtime does.
fn feed(app: &mut App, events: impl IntoIterator<Item = (Point, mouse::Event)>) {
    send(app, events.into_iter().map(|(at, e)| (at, iced::Event::Mouse(e))));
}

fn send(app: &mut App, events: impl IntoIterator<Item = (Point, iced::Event)>) {
    let id = *app.windows.values().next().expect("a window");
    let (renderer, size) = (crate::layout_test::renderer(), Size::new(1440.0, 900.0));
    let mut tree = Tree::empty();
    for (at, event) in events {
        let mut element = crate::ui::view(app, id);
        tree.diff(&element);
        let node = element.as_widget_mut().layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
        let (mut sent, viewport) = (Vec::new(), iced::Rectangle::with_size(size));
        let mut shell = Shell::new(&mut sent);
        let cursor = mouse::Cursor::Available(at);
        element.as_widget_mut().update(&mut tree, &event, Layout::new(&node), cursor, &renderer, &mut clipboard::Null, &mut shell, &viewport);
        drop(element);
        for m in sent {
            let _ = app.update(m);
        }
    }
}

fn moved(at: Point) -> (Point, mouse::Event) {
    (at, mouse::Event::CursorMoved { position: at })
}

/// Moves the pointer to `at` and presses `button` `clicks` times.
fn press_at(app: &mut App, at: Point, button: mouse::Button, clicks: usize) {
    let press = [(at, mouse::Event::ButtonPressed(button)), (at, mouse::Event::ButtonReleased(button))];
    feed(app, std::iter::once(moved(at)).chain(press.into_iter().cycle().take(clicks * 2)));
}

fn pointer(app: &mut App, at: Point, clicks: usize) {
    press_at(app, at, mouse::Button::Left, clicks);
}

fn drag(app: &mut App, from: Point, to: Point) {
    let left = mouse::Button::Left;
    feed(app, [moved(from), (from, mouse::Event::ButtonPressed(left)), moved(Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0)), moved(to), (to, mouse::Event::ButtonReleased(left))]);
}

fn wheel(app: &mut App, at: Point, y: f32) {
    feed(app, [moved(at), (at, mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y } })]);
    settle(app);
}

/// Lets every glide run to its end.
fn settle(app: &mut App) {
    let start = std::time::Instant::now();
    let mut ms = 0;
    while app.cells.values().any(|c| c.view_state.animating()) {
        let _ = app.update(Message::Animate(start + std::time::Duration::from_millis(ms)));
        ms += 8;
        assert!(ms < 5_000, "never stops");
    }
}

/// The rows of the chart: instance, whether it shows, and the middle of its line in the window.
fn shown(app: &App) -> Vec<(String, bool, f32)> {
    entries(app).into_iter().map(|(top, e)| (e.instance, e.visible, 37.0 + top + HEIGHT / 2.0)).collect()
}

fn demo() -> App {
    let mut app = App::new_for_test();
    let _ = app.update(Message::StartDemoMode);
    for id in ["ema", "rsi", "smt-divergence"] {
        let _ = app.update(Message::AddIndicator(id.into()));
    }
    // The chart learns its size from its first frame.
    let frame = iced::window::Event::RedrawRequested(std::time::Instant::now());
    send(&mut app, [(Point::new(-1.0, -1.0), iced::Event::Window(frame))]);
    app
}

#[derive(Clone, Copy)]
enum Button {
    Hide,
    Settings,
    Move,
    Remove,
}

/// Goes onto a row's name, then presses one of its buttons.
fn press(app: &mut App, instance: &str, button: Button) {
    let y = shown(app).into_iter().find(|r| r.0 == instance).expect("a row").2;
    pointer(app, Point::new(58.0, y), 0);
    assert_eq!(app.legend_hover.as_ref().map(|h| h.1.as_str()), Some(instance));
    let e = entries(app).into_iter().find(|r| r.1.instance == instance).unwrap().1;
    let name = zentra_chart::text_width_semibold(&e.name, 12.0);
    // The move button is there only for what has somewhere to go.
    let movable = !app.move_targets(instance).is_empty();
    let at = match button {
        Button::Hide => 0,
        Button::Settings => 1,
        Button::Move => 2,
        Button::Remove => 2 + usize::from(movable),
    };
    let x = 44.0 + 4.0 + 6.0 + name + 6.0 + at as f32 * 24.0 + 9.0;
    pointer(app, Point::new(x, y), 1);
}

#[test]
fn every_row_hides_sets_up_and_removes_its_indicator() {
    let mut app = demo();
    let all: Vec<String> = shown(&app).into_iter().map(|r| r.0).collect();
    assert!(all.len() >= 4 && all[0] == VOLUME, "{all:?}");
    for instance in &all {
        press(&mut app, instance, Button::Hide);
        assert!(!shown(&app).iter().find(|r| r.0 == *instance).unwrap().1, "{instance} is hidden, its row stays");
        press(&mut app, instance, Button::Hide);
        assert!(shown(&app).iter().find(|r| r.0 == *instance).unwrap().1, "{instance} shows again");
        press(&mut app, instance, Button::Settings);
        assert!(app.dialog.is_some(), "{instance} has settings");
        let _ = app.update(Message::Dialog(DialogMsg::Cancel));
        assert!(app.dialog.is_none());
    }
    for (i, instance) in all.iter().enumerate() {
        press(&mut app, instance, Button::Remove);
        let left: Vec<String> = shown(&app).into_iter().map(|r| r.0).collect();
        assert_eq!(left, all[i + 1..], "only {instance} went");
        assert!(app.legend_hover.is_none());
    }
}

#[test]
fn a_double_press_on_a_name_opens_the_settings() {
    let mut app = demo();
    let y = shown(&app)[1].2;
    pointer(&mut app, Point::new(58.0, y), 2);
    assert!(app.dialog.is_some());
}

#[test]
fn the_fold_button_stays_while_the_pointer_is_on_it() {
    let mut app = demo();
    pointer(&mut app, Point::new(600.0, 400.0), 0);
    assert!(app.view_state.crosshair.visible);
    let at = Point::new(44.0 + 10.0 + 14.0, 37.0 + fold_top(&app) + 11.0);
    pointer(&mut app, at, 0);
    assert!(!app.view_state.crosshair.visible);
    assert_eq!(app.legend_hover.as_ref().map(|h| h.1.as_str()), Some("fold"));
    pointer(&mut app, at, 1);
    assert!(app.view_state.folded);
}

#[test]
fn the_volume_takes_its_colours_and_height() {
    let mut app = demo();
    let dialog = |m| Message::Dialog(m);
    let _ = app.update(dialog(DialogMsg::OpenVolume));
    let _ = app.update(dialog(DialogMsg::Set("upColor".into(), json!("#ff0000"))));
    let _ = app.update(dialog(DialogMsg::Typed("height".into(), "40".into())));
    let p = app.view_state.palette;
    assert_eq!((p.volume_up, p.volume_height), (Color { a: 0.5, ..Color::from_rgb8(255, 0, 0) }, 0.4));
    assert_eq!(p.volume_down, ChartPalette::of("quiet-dark").volume_down);
    let _ = app.update(dialog(DialogMsg::Cancel));
    assert_eq!(app.view_state.palette.volume_height, 0.2, "Cancel takes it back");
}

/// Reset gives the volume back to the style, whichever it is; so do an earlier version's defaults.
#[test]
fn a_reset_volume_follows_the_style() {
    let mut app = demo();
    let theme = |app: &mut App, id: &str| {
        let _ = app.update(Message::Dialog(DialogMsg::OpenChart));
        let _ = app.update(Message::Dialog(DialogMsg::Pref(crate::state::prefs::PrefMsg::Set("theme", json!(id)))));
    };
    let volume = |app: &App| (app.view_state.palette.volume_up, app.view_state.palette.volume_down, app.view_state.palette.volume_height);
    let own = |id: &str| (ChartPalette::of(id).volume_up, ChartPalette::of(id).volume_down, ChartPalette::of(id).volume_height);
    theme(&mut app, "halo-dark");
    app.set_volume([("hidden".to_string(), json!(false))]);
    let _ = app.update(Message::Dialog(DialogMsg::OpenVolume));
    let _ = app.update(Message::Dialog(DialogMsg::Set("upColor".into(), json!("#ff0000"))));
    let _ = app.update(Message::Dialog(DialogMsg::Typed("height".into(), "40".into())));
    let _ = app.update(Message::Dialog(DialogMsg::Reset));
    assert_eq!(volume(&app), own("halo-dark"));
    theme(&mut app, "quiet-dark");
    assert_eq!(volume(&app), own("quiet-dark"));
    app.set_volume([("upColor".to_string(), json!("#089981")), ("downColor".to_string(), json!("#f23645")), ("height".to_string(), json!(20))]);
    theme(&mut app, "halo-dark");
    assert_eq!(volume(&app), own("halo-dark"), "defaults an earlier version stored");
}

/// The Volume dialog starts from the look's own colours, so a new height leaves them.
#[test]
fn a_new_volume_height_keeps_halos_colours() {
    let mut app = demo();
    let _ = app.update(Message::Dialog(DialogMsg::OpenChart));
    let _ = app.update(Message::Dialog(DialogMsg::Pref(crate::state::prefs::PrefMsg::Set("theme", json!("halo-dark")))));
    let before = app.view_state.palette;
    assert_eq!(before.volume_height, 0.1);
    let _ = app.update(Message::Dialog(DialogMsg::OpenVolume));
    let _ = app.update(Message::Dialog(DialogMsg::Typed("height".into(), "40".into())));
    let p = app.view_state.palette;
    assert_eq!(p.volume_height, 0.4);
    for (a, b) in [(p.volume_up, before.volume_up), (p.volume_down, before.volume_down)] {
        assert!((a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs() + (a.a - b.a).abs() < 0.01, "{a:?} for {b:?}");
    }
}

/// What a press and release at `at` sends through the whole window.
fn click(app: &App, id: iced::window::Id, at: iced::Point) -> Vec<String> {
    let (renderer, size) = (crate::layout_test::renderer(), iced::Size::new(1440.0, 900.0));
    let mut element = crate::ui::view(app, id);
    let mut tree = Tree::new(&element);
    let node = element.as_widget_mut().layout(&mut tree, &renderer, &Limits::new(iced::Size::ZERO, size));
    let mut sent = Vec::new();
    let button = mouse::Button::Left;
    for event in [mouse::Event::CursorMoved { position: at }, mouse::Event::ButtonPressed(button), mouse::Event::ButtonReleased(button)] {
        let mut shell = Shell::new(&mut sent);
        let viewport = iced::Rectangle::with_size(size);
        let cursor = mouse::Cursor::Available(at);
        element.as_widget_mut().update(&mut tree, &iced::Event::Mouse(event), Layout::new(&node), cursor, &renderer, &mut clipboard::Null, &mut shell, &viewport);
    }
    sent.iter().filter_map(|m| match m {
        Message::In(_, inner) => match &**inner {
            Message::Frame(_, m) => Some(format!("{m:?}")),
            _ => None,
        },
        _ => None,
    }).collect()
}

#[test]
fn the_header_and_the_edges_work_the_window() {
    let mut app = App::new_for_test();
    let _ = app.update(Message::StartDemoMode);
    let id = *app.windows.values().next().expect("a window");
    let at = |x: f32, y: f32| click(&app, id, iced::Point::new(x, y));
    assert_eq!(at(1440.0 - 115.0, 18.0), ["Minimize"]);
    assert_eq!(at(1440.0 - 69.0, 18.0), ["Maximize"]);
    assert_eq!(at(1440.0 - 23.0, 18.0), ["Close"]);
    assert_eq!(at(700.0, 18.0), ["Grab"]);
    assert_eq!(at(700.0, 2.0), ["Resize(North)"]);
    assert_eq!(at(1.0, 899.0), ["Resize(SouthWest)"]);
    assert!(at(87.0, 18.0).is_empty(), "a press on a tab does not move the window");
    assert!(at(700.0, 400.0).is_empty());
    let _ = app.update(Message::Frame(id, FrameMsg::Maximized(true)));
    assert_eq!(click(&app, id, iced::Point::new(700.0, 2.0)), ["Grab"], "no edges on a maximized window");
}

fn panes(app: &App) -> Vec<(String, String)> {
    app.built_in().map(|i| (i.indicator_id.clone(), i.pane_id.clone())).collect()
}

fn instance(app: &App, id: &str) -> String {
    app.built_in().find(|i| i.indicator_id == id).expect(id).instance_id.clone()
}

fn move_to(app: &mut App, id: &str, to: Place) {
    let instance = instance(app, id);
    let _ = app.update(Message::Legend(app.active.clone(), LegendMsg::Move(instance, to)));
}

#[test]
fn the_move_button_opens_the_menu_of_the_other_panels() {
    let mut app = demo();
    let ema = instance(&app, "ema");
    press(&mut app, &ema, Button::Move);
    assert_eq!(app.legend_move.as_ref().map(|m| m.1.as_str()), Some(ema.as_str()));
    let rsi = Some("Relative Strength Index".to_string());
    let names: Vec<Option<String>> = app.move_targets(&ema).into_iter().map(|t| t.1).collect();
    assert_eq!(names, [rsi, None], "the RSI's panel and a new one");
    // Shapes on the price pane have nowhere to go.
    let other = shown(&app).into_iter().map(|r| r.0).find(|i| i != VOLUME && app.built_in().all(|b| b.instance_id != *i)).unwrap();
    assert!(app.move_targets(&other).is_empty());
}

#[test]
fn a_move_takes_the_empty_panel_away_and_undo_brings_it_back() {
    let mut app = demo();
    let rsi_pane = panes(&app)[1].1.clone();
    let before = panes(&app);
    move_to(&mut app, "rsi", Place::Main);
    assert_eq!(panes(&app)[1].1, "main");
    assert!(!app.engine.panes.has_pane(&rsi_pane), "nothing is left in it");
    let _ = app.update(Message::Drawing(DrawingMsg::Undo));
    assert_eq!(panes(&app), before);
    assert!(app.engine.panes.has_pane(&rsi_pane));
}

#[test]
fn the_place_of_an_indicator_comes_back_from_the_saved_list() {
    let mut app = demo();
    let rsi = panes(&app)[1].1.clone();
    move_to(&mut app, "ema", Place::Pane(rsi));
    let shared = app.indicator_list();
    move_to(&mut app, "ema", Place::New);
    let alone = app.indicator_list();
    move_to(&mut app, "rsi", Place::Main);
    let main = app.indicator_list();
    for saved in [shared, alone, main] {
        // A restart: a new app reads the saved list.
        let mut next = App::new_for_test();
        let _ = next.update(Message::StartDemoMode);
        next.indicators = None;
        next.apply_indicators(Some(&saved));
        assert_eq!(next.indicator_list(), saved);
    }
}

fn settings(app: &App) -> &crate::state::dialogs::SettingsDialog {
    match &app.dialog {
        Some(Dialog::Settings(d)) => d,
        _ => panic!("no settings dialog"),
    }
}

fn open(app: &mut App, id: &str) {
    let instance = shown(app).into_iter().map(|r| r.0).find(|i| i.starts_with(id)).unwrap_or_else(|| app.shown_indicators().pop().unwrap().0);
    let _ = app.update(Message::Dialog(DialogMsg::OpenIndicator(instance)));
}

#[test]
fn the_dialog_groups_its_inputs_and_shares_rows() {
    let mut app = demo();
    open(&mut app, "ema");
    let groups: Vec<(&str, usize)> = layout(&settings(&app).form.schema).iter().map(|g| (g.0, g.1.len())).collect();
    assert_eq!(groups, [("Settings", 3), ("Style", 1)]);
    let _ = app.update(Message::Dialog(DialogMsg::Cancel));
    let _ = app.update(Message::AddIndicator("desktop.session-volume-profile".into()));
    open(&mut app, "desktop.session-volume-profile");
    let rows = layout(&settings(&app).form.schema);
    assert!(rows[2].1.iter().any(|r| r.iter().map(|i| i.key.as_str()).eq(["show_poc", "poc_color"])), "a switch and its colour are one row");
}

#[test]
fn a_typed_session_end_and_a_typed_colour_are_taken() {
    let mut app = demo();
    let _ = app.update(Message::AddIndicator("desktop.session-volume-profile".into()));
    open(&mut app, "desktop.session-volume-profile");
    let _ = app.update(Message::Dialog(DialogMsg::Typed("asia#1".into(), "02:30".into())));
    assert_eq!(settings(&app).form.get("asia"), Some(&json!("1800-0230")));
    let _ = app.update(Message::Dialog(DialogMsg::Popover("up_color".into())));
    let _ = app.update(Message::Dialog(DialogMsg::Typed("hex".into(), "#123456".into())));
    assert_eq!(settings(&app).form.get("up_color"), Some(&json!("#123456")));
}

#[test]
fn the_offset_moves_the_plotted_line_and_reset_takes_it_back() {
    let mut app = demo();
    open(&mut app, "ema");
    let empty = |app: &App| app.built_in().next().unwrap().output.plots[0].values.iter().take_while(|v| v.is_none()).count();
    let start = empty(&app);
    let _ = app.update(Message::Dialog(DialogMsg::Typed("offset".into(), "3".into())));
    assert_eq!(empty(&app), start + 3);
    let _ = app.update(Message::Dialog(DialogMsg::Reset));
    assert_eq!(empty(&app), start);
}

/// The middle of tab `at` of the main window, and of its close button.
fn tab_at(app: &App, at: usize) -> (Point, Point) {
    use crate::state::tabs_app::{GAP, left, tab_width};
    let tabs = &app.doc.windows[0].tabs;
    let left = left(app) + tabs.iter().take(at).map(|t| tab_width(app, t, tabs.len()) + GAP).sum::<f32>();
    let width = tab_width(app, &tabs[at], tabs.len());
    (Point::new(left + width / 3.0, 18.0), Point::new(left + width - 14.0, 18.0))
}

fn plus(app: &App) -> Point {
    let (_, last) = tab_at(app, app.doc.windows[0].tabs.len() - 1);
    Point::new(last.x + 14.0 + 9.0, 18.0)
}

fn kinds(app: &App) -> Vec<&str> {
    app.doc.windows[0].tabs.iter().map(|t| if t.home { "home" } else { t.tool.as_deref().unwrap_or("chart") }).collect()
}

#[test]
fn every_press_of_the_plus_opens_a_tab_and_every_tab_has_its_cross() {
    let mut app = App::new_for_test();
    // The only tab stays, so it has no cross and is narrower.
    let at = tab_at(&app, 0).1;
    pointer(&mut app, at, 1);
    assert_eq!(kinds(&app), ["chart"]);
    app.right_panel = crate::state::RightPanel::None;
    for n in 2..=3 {
        let at = Point::new(plus(&app).x, 18.0);
        pointer(&mut app, at, 1);
        assert_eq!(app.doc.windows[0].tabs.len(), n);
        assert!(app.home());
    }
    assert_eq!(kinds(&app), ["chart", "home", "home"]);
    // "New chart" fills the page's own tab.
    pointer(&mut app, Point::new(300.0, 190.0), 1);
    assert_eq!(kinds(&app), ["chart", "home", "chart"]);
    let (_, cross) = tab_at(&app, 1);
    pointer(&mut app, cross, 1);
    assert_eq!(kinds(&app), ["chart", "chart"]);
    let (_, cross) = tab_at(&app, 0);
    pointer(&mut app, cross, 1);
    assert_eq!((kinds(&app), app.doc.windows[0].active), (vec!["chart"], 0));
}

#[test]
fn a_tool_picked_on_the_new_tab_page_fills_that_tab_and_leaves_the_charts_alone() {
    use crate::state::RightPanel;
    let mut app = App::new_for_test();
    app.right_panel = RightPanel::Trade;
    let _ = app.update(Message::Home);
    let _ = app.update(Message::HomeTool(RightPanel::Journal));
    assert_eq!(kinds(&app), ["chart", "journal"]);
    assert!(app.journal_covers() && app.rail_width() == 0.0);
    // Again from another page: the same tab, and the page is gone.
    let _ = app.update(Message::Home);
    let _ = app.update(Message::HomeTool(RightPanel::Journal));
    assert_eq!((kinds(&app), app.doc.windows[0].active), (vec!["chart", "journal"], 1));
    let chart = app.doc.windows[0].tabs[0].id.clone();
    let _ = app.update(Message::SelectTab(chart));
    assert_eq!(app.right_panel, RightPanel::Trade);
    // Saved with its tool; a page that picked nothing is not.
    let _ = app.update(Message::Home);
    let saved = zentra_workspace::app::App::load(Some(&app.doc.save()), &["journal"]).app;
    assert_eq!(saved.windows[0].tabs.iter().map(|t| t.tool.as_deref()).collect::<Vec<_>>(), [None, Some("journal")]);
    assert_eq!(saved.windows[0].active, 0);
}

#[test]
fn a_tab_is_dragged_past_another_and_a_click_on_the_one_in_front_searches() {
    use crate::state::RightPanel;
    let mut app = App::new_for_test();
    let _ = app.update(Message::AddTab);
    let ids = |app: &App| app.doc.windows[0].tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
    let before = ids(&app);
    let window = *app.windows.values().next().unwrap();
    let (first, second) = (tab_at(&app, 0).0, tab_at(&app, 1).1);
    let _ = app.update(Message::PressTab(before[0].clone()));
    let _ = app.update(Message::Pointer(window, first));
    let _ = app.update(Message::Pointer(window, second));
    let _ = app.update(Message::PointerReleased);
    assert_eq!(ids(&app), [before[1].clone(), before[0].clone()]);
    assert_eq!(app.right_panel, RightPanel::None);
    let _ = app.update(Message::PressTab(before[0].clone()));
    let _ = app.update(Message::PointerReleased);
    assert_eq!(app.typing.picker, Some(crate::state::typing::Picker::Symbols));
}

/// A pane's middle in the window.
fn middle(app: &App, pane: &str) -> Point {
    let geom = crate::ui::legend::geometry(app);
    let b = geom.pane_by_id(pane).expect("a pane on screen");
    Point::new(700.0, 37.0 + b.top + b.height / 2.0)
}

fn time_axis(app: &App) -> Point {
    Point::new(700.0, 37.0 + crate::ui::legend::geometry(app).time_axis_y + 10.0)
}

#[test]
fn the_wheel_and_the_axes_zoom_and_a_double_click_goes_back() {
    let mut app = demo();
    let _ = app.update(Message::FitView);
    let width = |app: &App| app.engine.time_scale.bar_spacing;
    let (start, main) = (width(&app), middle(&app, "main"));
    wheel(&mut app, main, 1.0);
    assert!(width(&app) > start, "a notch up comes closer");
    let offset = app.engine.time_scale.right_offset;
    wheel(&mut app, main, -1.0);
    assert!((width(&app) - start).abs() < 1e-6, "and back by as much");
    assert!((app.engine.time_scale.right_offset - offset).abs() < 1e-6, "the newest bar stays where it is");

    pointer(&mut app, main, 1);
    press_at(&mut app, Point::new(1410.0, main.y), mouse::Button::Right, 1);
    app.menu = None;
    assert!(app.engine.price_scales["main"].auto_scale, "clicks leave the scale alone");

    let time_axis = time_axis(&app);
    drag(&mut app, time_axis, Point::new(500.0, time_axis.y));
    assert!(width(&app) > start);
    pointer(&mut app, time_axis, 2);
    settle(&mut app);
    assert!((width(&app) - start).abs() < 1e-6, "a double click on the time axis is the way back");

    drag(&mut app, Point::new(1410.0, main.y), Point::new(1410.0, main.y + 100.0));
    assert!(!app.engine.price_scales["main"].auto_scale, "the price axis was stretched by hand");
}

#[test]
fn a_double_click_on_a_pane_gives_it_the_whole_chart() {
    let mut app = demo();
    let rsi = panes(&app)[1].1.clone();
    let at = middle(&app, &rsi);
    pointer(&mut app, at, 2);
    assert_eq!(app.engine.panes.maximized(), Some(rsi.as_str()));
    // Only its own rows are left.
    assert!(entries(&app).iter().all(|r| app.engine.indicators.get(&r.1.instance).is_some_and(|i| i.pane_id == rsi)));
    let at = middle(&app, &rsi);
    pointer(&mut app, at, 2);
    assert_eq!(app.engine.panes.maximized(), None);
}

#[test]
fn the_right_button_opens_the_menu_of_what_is_under_it() {
    let mut app = demo();
    let right = |app: &mut App, at: Point| {
        app.menu = None;
        press_at(app, at, mouse::Button::Right, 1);
        app.menu.clone()
    };
    let rsi = panes(&app)[1].1.clone();
    let (main, sub) = (middle(&app, "main"), middle(&app, &rsi));
    assert!(matches!(right(&mut app, main), Some(Menu::Price(Some(_)))));
    assert_eq!(right(&mut app, sub), Some(Menu::Price(None)), "no price alert on an oscillator");
    assert_eq!(right(&mut app, Point::new(1410.0, main.y)), Some(Menu::Axis("main".into())));
    assert_eq!(right(&mut app, Point::new(1410.0, sub.y)), Some(Menu::Axis(rsi)));
    let time = time_axis(&app);
    assert_eq!(right(&mut app, time), Some(Menu::Time));

    let ema = instance(&app, "ema");
    let row = shown(&app).into_iter().find(|r| r.0 == ema).unwrap();
    assert_eq!(right(&mut app, Point::new(24.0 + 44.0, row.2)), Some(Menu::Legend(ema.clone())));
    let _ = app.update(Message::Legend(app.active.clone(), LegendMsg::Stack(ema.clone(), true)));
    assert!(app.view_state.z_of(&ema) > app.view_state.z_of(VOLUME), "one step passes the volume, not the candles");
    assert_eq!(app.neighbour(&ema, true), Some(None), "the candles are next");
    let _ = app.update(Message::Legend(app.active.clone(), LegendMsg::Stack(ema.clone(), true)));
    assert!(app.view_state.z_of(&ema) > 0.0 && app.neighbour(&ema, true).is_none());
    let saved = app.indicator_list();
    let mut next = App::new_for_test();
    let _ = next.update(Message::StartDemoMode);
    next.indicators = None;
    next.apply_indicators(Some(&saved));
    assert!(next.view_state.z_of(&instance(&next, "ema")) > 0.0, "kept in the layout");
}

/// The dialogs' own box, wherever it was dragged to.
#[test]
fn a_dragged_dialog_keeps_its_size() {
    let sizes = [Point::new(20.0, 20.0), Point::new(1200.0, 700.0)].map(|at| {
        let inside = iced::widget::container(iced::widget::Space::new()).width(380).height(600);
        let mut dialog: iced::Element<'_, Message> = crate::icons::controls::placed(inside, at);
        let mut tree = Tree::new(&dialog);
        let node = dialog.as_widget_mut().layout(&mut tree, &crate::layout_test::renderer(), &Limits::new(Size::ZERO, Size::new(1440.0, 900.0)));
        node.children()[0].bounds()
    });
    assert_eq!(sizes[0].size(), sizes[1].size());
    assert_eq!(sizes[1].position(), Point::new(1200.0, 700.0));
}

#[test]
fn the_ruler_and_the_eraser_are_modes_of_the_pointer() {
    use zentra_drawings::{Anchor, Drawing, Mode};
    let mut app = demo();
    let _ = app.update(Message::Drawing(DrawingMsg::Mode(Mode::Measure)));
    let at = middle(&app, "main");
    drag(&mut app, at, Point::new(at.x + 150.0, at.y + 60.0));
    assert!(app.view_state.drawings.ruler().is_some());
    assert!(app.view_state.drawings.manager.all().is_empty(), "a measure is not a drawing");

    let bars = app.engine.display_bars_ref();
    let bar = &bars[bars.len() - 30];
    let line = Drawing::new("hline", vec![Anchor { time_ms: bar.time_ms, price: bar.close }]);
    app.view_state.drawings.manager.paste(&[line]);
    let _ = app.update(Message::Drawing(DrawingMsg::Mode(Mode::Eraser)));
    let geom = crate::ui::legend::geometry(&app);
    let pane = geom.pane_by_id("main").unwrap();
    let y = 37.0 + app.engine.price_scales["main"].price_to_y(app.view_state.drawings.manager.all()[0].anchors[0].price, pane.top, pane.height);
    drag(&mut app, Point::new(400.0, y - 40.0), Point::new(400.0, y + 40.0));
    assert!(app.view_state.drawings.manager.all().is_empty(), "swept over, it is gone");
    let _ = app.update(Message::Drawing(DrawingMsg::Undo));
    assert_eq!(app.view_state.drawings.manager.all().len(), 1);
}

#[test]
fn the_rails_arrows_open_lists_whose_stars_keep_them_open() {
    use zentra_drawings::Group;
    let mut app = demo();
    // The icon arms its tool; the arrow beside it opens the list.
    pointer(&mut app, Point::new(38.0, 101.0), 1);
    assert_eq!(app.drawing_ui.open_group, Some(Group::Lines));
    assert_eq!(app.view_state.drawings.manager.tool(), None);
    let starred = |app: &App| app.view_state.drawings.manager.settings.favourites.iter().any(|id| id == "ray");
    let was = starred(&app);
    pointer(&mut app, Point::new(295.0, 205.0), 1);
    assert_ne!(starred(&app), was);
    assert_eq!(app.drawing_ui.open_group, Some(Group::Lines));
    pointer(&mut app, Point::new(38.0, 101.0), 1);
    assert_eq!(app.drawing_ui.open_group, None);
    pointer(&mut app, Point::new(18.0, 101.0), 1);
    assert!(app.view_state.drawings.manager.tool().is_some());
}

#[test]
fn the_magnets_icon_switches_it_and_its_list_sets_how_strong() {
    use zentra_drawings::Magnet;
    let mut app = demo();
    let magnet = |app: &App| app.view_state.drawings.manager.settings.magnet;
    let (icon, arrow) = (Point::new(18.0, 416.0), Point::new(38.0, 416.0));
    let was_on = magnet(&app) != Magnet::Off;
    pointer(&mut app, icon, 1);
    assert_eq!(magnet(&app) != Magnet::Off, !was_on);
    pointer(&mut app, arrow, 1);
    assert!(app.drawing_ui.open_magnet);
    pointer(&mut app, Point::new(90.0, 500.0), 1);
    assert_eq!(magnet(&app), Magnet::Strong);
    // Off and on again comes back to the strength it had.
    pointer(&mut app, icon, 2);
    assert_eq!(magnet(&app), Magnet::Strong);
}

/// The pointer's shape at `at`, after it moved there.
fn shape(app: &mut App, at: Point) -> mouse::Interaction {
    feed(app, [moved(at)]);
    let id = *app.windows.values().next().expect("a window");
    let (renderer, size) = (crate::layout_test::renderer(), Size::new(1440.0, 900.0));
    let mut element = crate::ui::view(app, id);
    let mut tree = Tree::new(&element);
    let node = element.as_widget_mut().layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
    element.as_widget().mouse_interaction(&tree, Layout::new(&node), mouse::Cursor::Available(at), &iced::Rectangle::with_size(size), &renderer)
}

#[test]
fn the_pointer_keeps_its_shape_while_a_bar_is_dragged() {
    use mouse::Interaction as Shape;
    let mut app = demo();
    app.doc.rest.insert("favoritesMode".into(), "bar".into());
    app.view_state.drawings.manager.settings.favourites = ["trendline", "rect"].map(String::from).to_vec();
    let _ = app.update(Message::DismissError);
    // The toolbar of a drawing, dropped over another drawing.
    let bars = app.engine.visible_bars();
    let at = |i: usize| zentra_drawings::Anchor { time_ms: bars[bars.len() - i].time_ms, price: bars[bars.len() - i].close };
    let rect = zentra_drawings::Drawing::new("rect", vec![at(80), at(10)]);
    let manager = &mut app.view_state.drawings.manager;
    let id = manager.add(rect, None).unwrap();
    manager.select(Some(&id));
    manager.settings.toolbar = Some((300.0, 300.0));
    let _ = app.update(Message::DismissError);
    assert_eq!(shape(&mut app, Point::new(318.0, 320.0)), Shape::Grab);
    app.view_state.drawings.manager.select(None);
    let start = app.favorites_place().unwrap();
    let start = (start.x, start.y);
    // Centred over the charts until it is dragged.
    assert!((start.0 + 45.0 - app.rail_width() - app.grid_width.get() / 2.0).abs() < 1.0 && app.grid_width.get() > 900.0);
    let grip = Point::new(start.0 + 12.0, start.1 + 18.0);
    assert_eq!(shape(&mut app, grip), Shape::Grab);
    assert_eq!(shape(&mut app, Point::new(start.0 + 40.0, start.1 + 18.0)), Shape::Pointer, "a tool");

    feed(&mut app, [moved(grip), (grip, mouse::Event::ButtonPressed(mouse::Button::Left))]);
    // The bar follows a frame later: the pointer is over a tool, then over the chart.
    for x in [40.0, 400.0] {
        assert_eq!(shape(&mut app, Point::new(start.0 + x, start.1 + 18.0)), Shape::Grabbing);
    }
    let _ = app.update(Message::PointerReleased);

    // It stops at the window's edges and comes back with the pointer.
    let bar = app.favorites_place().unwrap();
    let hold = Point::new(bar.x + 12.0, bar.y + 18.0);
    let window = *app.windows.values().next().unwrap();
    let follow = |app: &mut App, at: Point| drop(app.update(Message::Pointer(window, at)));
    feed(&mut app, [moved(hold), (hold, mouse::Event::ButtonPressed(mouse::Button::Left))]);
    for (at, place) in [(hold, bar), (Point::new(1439.0, 899.0), Point::new(1440.0 - 90.0, 900.0 - 38.0)), (hold, bar)] {
        follow(&mut app, at);
        assert_eq!(app.favorites_place(), Some(place));
    }
    let _ = app.update(Message::PointerReleased);

    // A tool dragged past its neighbour changes places with it and is not taken up; a click is.
    let first = Point::new(bar.x + 40.0, bar.y + 18.0);
    let last = Point::new(first.x + 36.0, first.y);
    feed(&mut app, [moved(first), (first, mouse::Event::ButtonPressed(mouse::Button::Left))]);
    follow(&mut app, first);
    follow(&mut app, last);
    assert_eq!(shape(&mut app, last), Shape::Grabbing);
    let _ = app.update(Message::FavTool("rect"));
    let _ = app.update(Message::PointerReleased);
    assert_eq!(app.view_state.drawings.manager.settings.favourites, ["rect", "trendline"]);
    assert_eq!(app.view_state.drawings.manager.tool(), None);
    pointer(&mut app, first, 1);
    assert_eq!(app.view_state.drawings.manager.tool(), Some("rect"));
    pointer(&mut app, first, 1);
    assert_eq!(app.view_state.drawings.manager.tool(), None);
    let main = middle(&app, "main");
    assert_eq!(shape(&mut app, main), Shape::Crosshair);
}

#[test]
fn only_cancel_takes_indicator_settings_back() {
    let mut app = demo();
    let length = |app: &App| app.indicator_list()[0]["inputs"]["length"].clone();
    open(&mut app, "ema");
    let _ = app.update(Message::Dialog(DialogMsg::Typed("length".into(), "33".into())));
    // Beside the dialog.
    pointer(&mut app, Point::new(1200.0, 860.0), 1);
    assert!(app.dialog.is_none());
    assert_eq!(length(&app), json!(33), "a press beside the dialog keeps the change");
    open(&mut app, "ema");
    let _ = app.update(Message::Dialog(DialogMsg::Typed("length".into(), "34".into())));
    let window = *app.windows.values().next().expect("a window");
    let _ = app.update(Message::KeyPress { window, chord: None, key: Some(zentra_drawings::Key::Escape) });
    assert!(app.dialog.is_none());
    assert_eq!(length(&app), json!(34), "Escape keeps the change");
    open(&mut app, "ema");
    let _ = app.update(Message::Dialog(DialogMsg::Typed("length".into(), "35".into())));
    let _ = app.update(Message::Dialog(DialogMsg::Cancel));
    assert_eq!(length(&app), json!(34));
}

/// Ctrl+Backspace takes the word before the caret, Ctrl+Delete the one after it, in a field of
/// one line and in a text box.
#[test]
fn ctrl_backspace_and_ctrl_delete_take_a_whole_word() {
    use iced::keyboard::{Event as KeyEvent, Key, Location, Modifiers, key};
    use iced::widget::text_editor::{Action, Content, Motion, TextEditor};
    let press = |named, code, modifiers, text: Option<&str>| {
        let key = Key::Named(named);
        iced::Event::Keyboard(KeyEvent::KeyPressed { key: key.clone(), modified_key: key, physical_key: key::Physical::Code(code), location: Location::Standard, modifiers, text: text.map(Into::into), repeat: false })
    };
    // As Windows sends them.
    let back = |m| press(key::Named::Backspace, key::Code::Backspace, m, Some(if m == Modifiers::CTRL { "\u{7f}" } else { "\u{8}" }));
    let delete = press(key::Named::Delete, key::Code::Delete, Modifiers::CTRL, None);
    let home = press(key::Named::Home, key::Code::Home, Modifiers::empty(), None);
    let held = |m| iced::Event::Keyboard(KeyEvent::ModifiersChanged(m));
    let click = || [mouse::Event::ButtonPressed(mouse::Button::Left), mouse::Event::ButtonReleased(mouse::Button::Left)].map(iced::Event::Mouse);
    let (renderer, size, at) = (crate::layout_test::renderer(), Size::new(400.0, 60.0), Point::new(390.0, 12.0));

    #[derive(Clone, Debug)]
    enum Typed {
        Line(String),
        Box(Action),
    }
    let (mut line, mut content) = (String::from("london open sweep"), Content::<iced::Renderer>::with_text("london open sweep"));
    content.perform(Action::Move(Motion::DocumentEnd));
    let run = |events: Vec<iced::Event>, one: bool, line: &mut String, content: &mut Content| {
        let mut tree = Tree::empty();
        for event in events {
            let mut element: iced::Element<'_, Typed> = if one {
                iced::widget::text_input("", line).on_input(Typed::Line).width(400).into()
            } else {
                TextEditor::new(content).on_action(Typed::Box).key_binding(|p| crate::icons::controls::editor_keys(p, content)).height(60).into()
            };
            tree.diff(&element);
            let node = element.as_widget_mut().layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
            let mut sent = Vec::new();
            element.as_widget_mut().update(&mut tree, &event, Layout::new(&node), mouse::Cursor::Available(at), &renderer, &mut clipboard::Null, &mut Shell::new(&mut sent), &iced::Rectangle::with_size(size));
            drop(element);
            for m in sent {
                match m {
                    Typed::Line(s) => *line = s,
                    Typed::Box(a) => content.perform(a),
                }
            }
        }
    };
    for one in [true, false] {
        let events = click().into_iter().chain([held(Modifiers::CTRL), back(Modifiers::CTRL), held(Modifiers::empty()), home.clone(), held(Modifiers::CTRL), delete.clone()]).collect();
        run(events, one, &mut line, &mut content);
    }
    assert_eq!(line.trim(), "open");
    assert_eq!(content.text().trim(), "open");
}

#[test]
fn starring_a_timeframe_leaves_its_open_list_in_place() {
    let mut app = demo();
    let left = |app: &App| crate::ui::menus::layer(app, "main", &Menu::Timeframe, ChartPalette::dark())[0].0;
    for tf in ["5", "15", "60"] {
        let _ = app.update(Message::FavoriteTimeframe(tf.into()));
    }
    let _ = app.update(Message::OpenMenu(Menu::Timeframe));
    let before = left(&app);
    for tf in ["1", "240", "15"] {
        let _ = app.update(Message::FavoriteTimeframe(tf.into()));
        assert_eq!(left(&app), before, "{tf}");
    }
    let _ = app.update(Message::CloseMenu);
    let _ = app.update(Message::OpenMenu(Menu::Timeframe));
    assert_ne!(left(&app), before, "it opens under its button");
    // A timeframe that is not starred stands beside the arrow.
    let _ = app.update(Message::SelectTimeframe("1".into()));
    let _ = app.update(Message::FavoriteTimeframe("1".into()));
    let chips = crate::ui::chart_bar::timeframes_of(app.favorite_timeframes(), &app, &app).0;
    assert_eq!(chips.last().map(|c| c.0.as_str()), Some("1"));
}

#[test]
fn the_platform_menu_opens_from_the_title_bar() {
    let mut app = App::new_for_test();
    pointer(&mut app, Point::new(70.0, 18.0), 1);
    assert_eq!(app.menu, Some(Menu::Platform));
    // Futures cannot be chosen yet: the press does nothing.
    pointer(&mut app, Point::new(150.0, 38.0 + 6.0 + 54.0 * 1.5), 1);
    assert_eq!(app.menu, Some(Menu::Platform));
    pointer(&mut app, Point::new(150.0, 38.0 + 6.0 + 54.0 * 2.5), 1);
    assert_eq!(app.menu, None);
}
