//! The drawing toolbar and settings dialog, driven by their messages.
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

use serde_json::json;
use state::drawing_app::{DrawingMsg as M, Grab};
use state::{App, Message};
use zentra_drawings::{Anchor, Drawing, DrawingStyle, Key};

fn app() -> App {
    App::new_for_test()
}

fn send(app: &mut App, m: M) {
    let _ = app.update(Message::Drawing(m));
}

fn add(app: &mut App, tool: &str, points: &[(usize, f64)]) -> String {
    let bars = app.engine.visible_bars().to_vec();
    let anchors = points.iter().map(|&(back, up)| Anchor { time_ms: bars[bars.len() - 1 - back].time_ms, price: bars[bars.len() - 1].close + up }).collect();
    let manager = &mut app.view_state.drawings.manager;
    let id = manager.add(Drawing::new(tool, anchors), None).unwrap();
    manager.select(Some(&id));
    id
}

fn style(app: &App, id: &str) -> DrawingStyle {
    app.view_state.drawings.manager.get(id).unwrap().style.clone()
}

/// What the drawing paints, on a chart of a fixed size.
fn painted(app: &App, id: &str) -> String {
    let geom = app.chart_geometry();
    let chart = zentra_chart::drawing_chart(&app.engine, &geom);
    let drawings = &app.view_state.drawings;
    let d = drawings.manager.get(id).unwrap();
    let tags = zentra_drawings::tools::price_tags(d, &chart.view(&d.pane_id).unwrap(), &drawings.cache);
    let over = zentra_drawings::tools::overlay(d, &chart.view(&d.pane_id).unwrap(), &drawings.cache, zentra_drawings::tools::Mark::Selected);
    let hidden = drawings.commands(&chart, d).is_empty() && over.is_empty();
    if hidden { "[]".into() } else { format!("{:?}{over:?}{tags:?}", drawings.commands(&chart, d)) }
}

fn sized() -> App {
    let mut app = app();
    app.view_state.last_plot_size = (1200.0, 700.0);
    app.engine.time_scale.right_offset = 5.0;
    let geom = app.chart_geometry();
    app.engine.auto_fit_scales(geom.plot_width, geom.plot_height);
    app
}

#[test]
fn every_control_of_a_trend_line_changes_what_is_painted() {
    let mut app = sized();
    let id = add(&mut app, "trendline", &[(60, -0.001), (20, 0.001)]);
    send(&mut app, M::Set("text", json!("note")));
    let changes = [
        ("color", json!("#ff000080")),
        ("lineWidth", json!(4.0)),
        ("lineStyle", json!("dashed")),
        ("arrowRight", json!(true)),
        ("extend", json!(3)),
        ("priceLabels", json!(true)),
        ("statPrice", json!(true)),
        ("statPercent", json!(true)),
        ("statBars", json!(true)),
        ("statTime", json!(true)),
        ("statAngle", json!(true)),
        ("statsPosition", json!("left")),
        ("textColor", json!("#00ff00")),
        ("fontSize", json!(24.0)),
        ("bold", json!(true)),
        ("italic", json!(true)),
    ];
    for (key, value) in changes {
        let before = painted(&app, &id);
        send(&mut app, M::Set(key, value));
        assert_ne!(painted(&app, &id), before, "{key}");
    }
    let handles = |app: &App| {
        let geom = app.chart_geometry();
        let chart = zentra_chart::drawing_chart(&app.engine, &geom);
        app.view_state.drawings.handles(&chart, app.view_state.drawings.manager.get(&id).unwrap()).len()
    };
    send(&mut app, M::Set("middlePoint", json!(true)));
    assert_eq!(handles(&app), 3);
    send(&mut app, M::Set("showOn", json!(["D"])));
    assert_eq!(painted(&app, &id), "[]", "hidden on the hourly chart");
}

#[test]
fn a_visit_is_one_undo_step_and_cancel_restores() {
    let mut app = sized();
    let id = add(&mut app, "rect", &[(60, -0.001), (20, 0.001)]);
    let start = style(&app, &id);
    send(&mut app, M::OpenSettings);
    send(&mut app, M::Set("lineWidth", json!(4.0)));
    send(&mut app, M::Set("showMidline", json!(false)));
    send(&mut app, M::SettingsCancel);
    assert_eq!(style(&app, &id), start);

    send(&mut app, M::OpenSettings);
    send(&mut app, M::Set("lineWidth", json!(4.0)));
    send(&mut app, M::Set("fillColor", json!("#ff000040")));
    send(&mut app, M::Key(Key::Enter));
    let after = style(&app, &id);
    assert_eq!((after.line_width, after.fill_color.as_deref()), (Some(4.0), Some("#ff0000")));
    assert!((after.fill_opacity.unwrap() - 64.0 / 255.0).abs() < 1e-9);
    assert!(app.view_state.drawings.manager.undo());
    assert_eq!(style(&app, &id), start);
}

#[test]
fn templates_preview_save_replace_and_delete() {
    let mut app = sized();
    let id = add(&mut app, "trendline", &[(60, -0.001), (20, 0.001)]);
    let start = style(&app, &id);
    let red = DrawingStyle { color: Some("#f23645".into()), ..Default::default() };
    send(&mut app, M::Preview(Some(Box::new(red.clone()))));
    assert_eq!(style(&app, &id).color.as_deref(), Some("#f23645"));
    send(&mut app, M::Preview(None));
    assert_eq!(style(&app, &id), start);
    send(&mut app, M::ApplyStyle(Box::new(red)));
    send(&mut app, M::TemplateAsk);
    send(&mut app, M::TemplateNamed("mine".into()));
    send(&mut app, M::TemplateSubmit);
    let named = |app: &App| app.view_state.drawings.manager.settings.named.get("trendline").and_then(|l| l.get("mine")).cloned();
    assert_eq!(named(&app).unwrap().color.as_deref(), Some("#f23645"));

    send(&mut app, M::Set("color", json!("#089981")));
    send(&mut app, M::TemplateAsk);
    send(&mut app, M::TemplateNamed("mine".into()));
    send(&mut app, M::TemplateSubmit);
    assert_eq!(named(&app).unwrap().color.as_deref(), Some("#f23645"), "asks first");
    send(&mut app, M::TemplateAnswer(true));
    assert_eq!(named(&app).unwrap().color.as_deref(), Some("#089981"));
    let saved = serde_json::to_string(&app.view_state.drawings.manager.settings).unwrap();
    let again: zentra_drawings::Settings = serde_json::from_str(&saved).unwrap();
    assert!(again.named["trendline"].contains_key("mine"));
    send(&mut app, M::TemplateDelete("mine".into()));
    assert!(named(&app).is_none());
    send(&mut app, M::ApplyDefault);
    assert_eq!(style(&app, &id), start);
}

#[test]
fn several_selected_drawings_change_lock_move_and_go_in_one_step() {
    let mut app = sized();
    let a = add(&mut app, "hline", &[(10, 0.0)]);
    let b = add(&mut app, "hline", &[(10, 0.001)]);
    app.view_state.drawings.manager.toggle_select(&a);
    let price = |app: &App, id: &str| app.view_state.drawings.manager.get(id).map(|d| d.anchors[0].price);
    let was = price(&app, &a).unwrap();
    send(&mut app, M::Set("lineWidth", json!(3.0)));
    assert_eq!((style(&app, &a).line_width, style(&app, &b).line_width), (Some(3.0), Some(3.0)));
    send(&mut app, M::Key(Key::Arrow(0, 1)));
    assert!(price(&app, &a).unwrap() > was);
    assert!(app.view_state.drawings.manager.undo());
    assert_eq!(price(&app, &a), Some(was));
    send(&mut app, M::ToggleLocked(a.clone()));
    assert!([&a, &b].iter().all(|id| app.view_state.drawings.manager.get(id).unwrap().locked));
    send(&mut app, M::ToggleLocked(a.clone()));
    send(&mut app, M::Key(Key::Delete));
    assert!(app.view_state.drawings.manager.all().is_empty());
    assert!(app.view_state.drawings.manager.undo());
    assert_eq!(app.view_state.drawings.manager.all().len(), 2);
}

#[test]
fn position_numbers_keep_their_sides_a_tick_apart() {
    let mut app = sized();
    let id = add(&mut app, "position", &[(30, 0.0), (10, -0.002), (10, 0.004)]);
    app.engine.symbol.tick_size = 0.00001;
    let prices = |app: &App| app.view_state.drawings.manager.get(&id).unwrap().anchors.iter().map(|a| a.price).collect::<Vec<_>>();
    send(&mut app, M::OpenSettings);
    let entry = prices(&app)[0];
    send(&mut app, M::Typed("targetTicks", "50".into()));
    assert!((prices(&app)[2] - (entry + 0.0005)).abs() < 1e-9);
    send(&mut app, M::Typed("stopTicks", "20".into()));
    assert!((prices(&app)[1] - (entry - 0.0002)).abs() < 1e-9);
    // A stop above the entry comes back to one tick under it.
    send(&mut app, M::Typed("stop", format!("{}", entry + 1.0)));
    assert!((prices(&app)[0] - prices(&app)[1] - 0.00001).abs() < 1e-9);
}

#[test]
fn a_dragged_toolbar_keeps_its_place_and_stays_inside() {
    let mut app = sized();
    add(&mut app, "hline", &[(10, 0.0)]);
    send(&mut app, M::Grip(Grab::Bar { at: (100.0, 100.0), most: (500.0, 400.0) }));
    let window = iced::window::Id::unique();
    let _ = app.update(Message::Pointer(window, iced::Point::new(0.0, 0.0)));
    let _ = app.update(Message::Pointer(window, iced::Point::new(900.0, 20.0)));
    let _ = app.update(Message::PointerReleased);
    let saved = app.view_state.drawings.manager.settings.clone();
    assert_eq!(saved.toolbar, Some((500.0, 120.0)));
    let again: zentra_drawings::Settings = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
    assert_eq!(again.toolbar, Some((500.0, 120.0)));
}

#[test]
fn a_position_fills_the_ticket_without_sending() {
    let mut app = sized();
    add(&mut app, "position", &[(30, 0.0), (10, -0.002), (10, 0.004)]);
    send(&mut app, M::LimitOrder);
    assert_eq!(app.right_panel, state::RightPanel::Trade);
}

#[test]
fn a_double_click_opens_the_settings() {
    use zentra_drawings::{Input, Mods, Pt};
    let mut app = sized();
    add(&mut app, "hline", &[(10, 0.0)]);
    let size = iced::Size::new(1200.0, 700.0);
    let geom = zentra_chart::ChartGeometry::compute(size, &app.engine.panes, app.engine.options.price_scale_position);
    let chart = zentra_chart::drawing_chart(&app.engine, &geom);
    let y = chart.view("main").unwrap().y(app.view_state.drawings.manager.all()[0].anchors[0].price);
    let pos = Pt { x: 300.0, y };
    for at_ms in [1000, 1100] {
        for input in [Input::Down { pos, mods: Mods::default(), at_ms }, Input::Up { pos, mods: Mods::default() }] {
            let _ = app.update(Message::Chart(zentra_chart::ChartInteraction::Drawing { input, size, crosshair: None }));
        }
    }
    assert!(app.drawing_ui.settings.is_some());
}

fn typed(app: &mut App, to: fn(iced::widget::text_editor::Action) -> M, text: &str) {
    for c in text.chars() {
        send(app, to(iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert(c))));
    }
}

fn words(app: &App, id: &str) -> Option<String> {
    app.view_state.drawings.manager.get(id).map(|d| d.style.text.clone().unwrap_or_default())
}

#[test]
fn the_text_button_shows_a_field_that_writes_at_once() {
    let mut app = sized();
    let id = add(&mut app, "trendline", &[(60, 0.0), (20, 1.0)]);
    send(&mut app, M::EditText);
    typed(&mut app, M::PanelText, "Hi");
    assert_eq!(words(&app, &id).as_deref(), Some("Hi"));
    send(&mut app, M::EditText);
    assert!(app.drawing_ui.text_panel.is_none());
    // Leaving with Escape lets go of the drawing.
    send(&mut app, M::EditText);
    send(&mut app, M::PanelDone);
    assert!(app.view_state.drawings.manager.selected().is_none() && app.drawing_ui.text_panel.is_none());
}

#[test]
fn words_typed_on_the_chart_show_at_once_and_are_one_step() {
    use zentra_drawings::controller::EditRequest;
    let mut app = sized();
    let edit = |app: &mut App, id: &str, new| app.open_editor(EditRequest { id: id.into(), new });
    let id = add(&mut app, "callout", &[(60, 0.0), (20, 1.0)]);
    edit(&mut app, &id, false);
    typed(&mut app, M::TextAction, "!");
    assert_eq!(words(&app, &id).as_deref(), Some("Callout!"));
    // The toolbar styles what is being typed.
    send(&mut app, M::Bold);
    assert!(app.drawing_ui.editor.is_some());
    // Escape gives a callout its old words back, and keeps those of a text.
    send(&mut app, M::TextCancel);
    assert_eq!(words(&app, &id).as_deref(), Some("Callout"));
    edit(&mut app, &id, false);
    typed(&mut app, M::TextAction, "?!");
    send(&mut app, M::TextSave);
    assert_eq!(words(&app, &id).as_deref(), Some("Callout?!"));
    send(&mut app, M::Undo);
    assert_eq!(words(&app, &id).as_deref(), Some("Callout"));

    let id = add(&mut app, "text", &[(30, 0.0)]);
    edit(&mut app, &id, true);
    assert_eq!(words(&app, &id).as_deref(), Some(""));
    typed(&mut app, M::TextAction, "a\nb");
    send(&mut app, M::TextCancel);
    assert_eq!(words(&app, &id).as_deref(), Some("a\nb"));
    // A text without letters is gone.
    edit(&mut app, &id, false);
    for _ in 0..3 {
        send(&mut app, M::TextAction(iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Backspace)));
    }
    send(&mut app, M::TextSave);
    assert_eq!(words(&app, &id), None);
}
