//! Every Settings row and shortcut has its effect. Modules are included by path, as the app has
//! no library target.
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
use state::i18n;
#[path = "../src/feed.rs"]
mod feed;
#[path = "../src/mt5_sub.rs"]
mod mt5_sub;
#[path = "../src/state.rs"]
mod state;
#[path = "../src/theme.rs"]
mod theme;

use iced::{Event, event, keyboard, window};
use feed::{FeedCommand, FeedEvent};
use serde_json::{Value, json};
use state::dialogs::{Dialog, DialogMsg};
use state::drawing_app::key_event;
use state::prefs::PrefMsg;
use state::trade_app::DisplayKey;
use state::{App, Message};
use zentra_backend::mt5_client::Mt5Status;
use zentra_chart::CrosshairState;
use zentra_core::PriceScaleMode;
use zentra_workspace::shortcuts::COMMANDS;

fn send(app: &mut App, m: Message) {
    let _ = app.update(m);
}

fn pref(app: &mut App, m: PrefMsg) {
    send(app, Message::Dialog(DialogMsg::Pref(m)));
}

fn set(app: &mut App, key: &'static str, value: Value) {
    pref(app, PrefMsg::Set(key, value));
}

fn open() -> App {
    let mut app = App::new_for_test();
    send(&mut app, Message::Dialog(DialogMsg::OpenChart));
    app
}

fn press(chord: &str, status: event::Status) -> Option<Message> {
    use keyboard::key::{Code, Named, Physical};
    let mut parts: Vec<&str> = chord.split('+').collect();
    let name = parts.pop().unwrap();
    let mut modifiers = keyboard::Modifiers::empty();
    for part in parts {
        modifiers |= match part {
            "ctrl" | "mod" => keyboard::Modifiers::CTRL,
            "alt" => keyboard::Modifiers::ALT,
            "shift" => keyboard::Modifiers::SHIFT,
            other => panic!("modifier {other}"),
        };
    }
    let key = match name {
        "arrowup" => keyboard::Key::Named(Named::ArrowUp),
        "arrowdown" => keyboard::Key::Named(Named::ArrowDown),
        "arrowleft" => keyboard::Key::Named(Named::ArrowLeft),
        "arrowright" => keyboard::Key::Named(Named::ArrowRight),
        "delete" => keyboard::Key::Named(Named::Delete),
        "backspace" => keyboard::Key::Named(Named::Backspace),
        "tab" => keyboard::Key::Named(Named::Tab),
        "space" => keyboard::Key::Named(Named::Space),
        "enter" => keyboard::Key::Named(Named::Enter),
        c => keyboard::Key::Character(c.into()),
    };
    // `?` is typed with Shift held.
    if name == "?" {
        modifiers |= keyboard::Modifiers::SHIFT;
    }
    let event = Event::Keyboard(keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: Physical::Code(Code::F35),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    });
    key_event(event, status, window::Id::unique())
}

#[test]
fn the_shortcut_changes_the_shade_and_keeps_the_style() {
    let mut app = open();
    for (from, to) in [("quiet-dark", "quiet-light"), ("halo-dark", "halo-light"), ("dark", "light"), ("pastel-dark", "pastel")] {
        set(&mut app, "theme", json!(from));
        send(&mut app, Message::ToggleTheme);
        assert_eq!((app.theme_id(), app.is_dark), (to, false));
        send(&mut app, Message::ToggleTheme);
        assert_eq!((app.theme_id(), app.is_dark), (from, true));
    }
}

#[test]
fn a_change_of_look_keeps_the_users_colours() {
    let mut app = open();
    set(&mut app, "candles.up", json!("#112233"));
    set(&mut app, "background", json!("#223344"));
    for id in zentra_chart::LOOKS {
        set(&mut app, "theme", json!(id));
        let p = app.view_state.palette;
        assert_eq!((p.bull, p.ground), (iced::Color::from_rgb8(0x11, 0x22, 0x33), iced::Color::from_rgb8(0x22, 0x33, 0x44)), "{id}");
    }
}

/// The workspace crate does not know the chart's looks, so it lists them again.
#[test]
fn a_saved_theme_may_be_any_look() {
    let theme = zentra_workspace::settings::app_schema().into_iter().find(|i| i.key == "theme").expect("a theme");
    for id in zentra_chart::LOOKS {
        assert_eq!(theme.accept(&json!(id)), Some(json!(id)));
    }
}

#[test]
fn appearance_rows_reach_the_chart() {
    let mut app = open();
    set(&mut app, "priceStyle", json!("line"));
    assert_eq!(app.workspace().active().rest["priceStyle"], "line");
    set(&mut app, "priceStyle", json!("candlestick"));

    let before = app.view_state.palette;
    for (key, value) in [("borders", json!(true)), ("wick", json!(false)), ("down", json!("#111111")), ("borderUp", json!("#222222")), ("wickDown", json!("#333333"))] {
        let key: &'static str = Box::leak(format!("candles.{key}").into_boxed_str());
        set(&mut app, key, value);
    }
    let after = app.view_state.palette;
    assert!(after.edge_up.a > 0.0 && after.wick_up.a == 0.0);
    assert_ne!((after.bear, after.edge_up), (before.bear, before.edge_up));

    for key in ["background", "textColor", "scaleBorderColor", "gridColor", "crosshairColor", "separatorColor"] {
        set(&mut app, key, json!("#123456"));
    }
    let p = app.view_state.palette;
    let want = iced::Color::from_rgb8(0x12, 0x34, 0x56);
    assert_eq!([p.bg, p.text_muted, p.border, p.grid, p.crosshair, p.separator], [want; 6]);
    set(&mut app, "gridHorizontal", json!(false));
    assert!(!app.engine.options.grid_horz && app.engine.options.grid_vert);
    pref(&mut app, PrefMsg::Typed("crosshairWidth", "3".into()));
    pref(&mut app, PrefMsg::Typed("textSize", "15".into()));
    pref(&mut app, PrefMsg::Typed("indicatorTextSize", "150".into()));
    pref(&mut app, PrefMsg::Typed("candleSpacing", "4".into()));
    let p = app.view_state.palette;
    assert_eq!((p.crosshair_width, p.text_size, p.indicator_scale, p.candle_spacing), (3.0, 15.0, 2.0, 4.0));

    set(&mut app, "theme", json!("light"));
    assert!(!app.is_dark);

    // The picker: a typed hex, and a colour of one's own that is kept.
    pref(&mut app, PrefMsg::Open("background"));
    pref(&mut app, PrefMsg::Typed("hex", "#ff000080".into()));
    assert!((app.view_state.palette.bg.a - 0.5).abs() < 0.01);
    // Its "+" mixes one: Add paints with it, keeps the opacity and puts it first in the row.
    use state::colour_app::ColourMsg;
    let paint = |c: &str| Box::new(Message::Dialog(DialogMsg::Pref(PrefMsg::Set("background", json!(c)))));
    let _ = app.update(Message::Colour(ColourMsg::Custom(app.view_state.palette.bg)));
    let _ = app.update(Message::Colour(ColourMsg::Drag([120.0, 1.0, 1.0], paint("#00ff0080"))));
    assert_eq!(app.view_state.palette.bg.g, 1.0);
    assert!(app.colours.custom.is_some());
    let _ = app.update(Message::Colour(ColourMsg::Add("#00ff00".into(), paint("#00ff0080"))));
    assert_eq!(app.colours.custom, None);
    let _ = app.update(Message::Colour(ColourMsg::Custom(app.view_state.palette.bg)));
    pref(&mut app, PrefMsg::Close);
    assert_eq!((app.colours.custom.clone(), app.colours.shown[0].as_str(), app.colours.shown.len()), (None, "#00ff00", 6));
    assert!(matches!(&app.dialog, Some(Dialog::Prefs(p)) if p.open.is_none()));
}

#[test]
fn animation_rows_start_with_the_hand_and_stop_when_they_end() {
    let mut app = open();
    let m = app.view_state.motion;
    assert!(m.zoom && m.momentum && m.price_scale && !m.price_changes && !m.reveal);
    set(&mut app, "animateZoom", json!(false));
    assert!(!app.view_state.motion.zoom);
    for key in ["animateZoom", "panMomentum", "animatePriceScale", "animatePrice", "revealOnLoad"] {
        set(&mut app, key, json!(true));
    }
    let m = app.view_state.motion;
    assert!(m.zoom && m.momentum && m.price_scale && m.price_changes && m.reveal);
    assert!(!app.view_state.animating());
    assert!(app.view_state.fling(100.0));
    assert!(app.view_state.animating());
    let start = std::time::Instant::now();
    for i in 0..200 {
        send(&mut app, Message::Animate(start + std::time::Duration::from_millis(8 * i)));
    }
    assert!(!app.view_state.animating());
}

#[test]
fn advanced_rows_reach_the_chart_and_the_terminal() {
    let mut app = open();
    pref(&mut app, PrefMsg::Typed("marginTop", "20".into()));
    pref(&mut app, PrefMsg::Typed("marginBottom", "5".into()));
    let scale = app.engine.price_scale_mut("main");
    assert_eq!((scale.margin_top, scale.margin_bottom), (0.2, 0.05));
    pref(&mut app, PrefMsg::Choose("timezone", json!("Asia/Ho_Chi_Minh")));
    assert_eq!(app.zone(), "Asia/Ho_Chi_Minh");
    pref(&mut app, PrefMsg::Choose("language", json!("vi")));
    assert_eq!(app.language(), "vi");
    for key in ["sessionBreaks", "watermark"] {
        set(&mut app, key, json!(true));
    }
    assert!(app.engine.options.session_breaks && app.view_state.watermark);

    assert_eq!(app.bars_to_fetch(), 500);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    send(&mut app, Message::Feed(FeedEvent::Connected(tx)));
    send(&mut app, Message::Feed(FeedEvent::Status(Mt5Status { terminal_connected: true, hello: None, ops: Vec::new() })));
    let mut limits = || std::iter::from_fn(|| rx.try_recv().ok()).filter_map(|c| match c {
        FeedCommand::LoadBars { limit, .. } => Some(limit),
        _ => None,
    }).collect::<Vec<_>>();
    assert_eq!(limits(), [500]);
    pref(&mut app, PrefMsg::Choose("barsToFetch", json!(5000)));
    assert_eq!(limits(), [5000]);
}

#[test]
fn the_favourites_bar_takes_over_from_the_wheel_and_keeps_its_place() {
    let mut app = open();
    assert!(!app.favorites_bar());
    pref(&mut app, PrefMsg::Choose("favoritesMode", json!("bar")));
    assert!(app.favorites_bar());
    send(&mut app, Message::Dialog(DialogMsg::Ok));
    app.view_state.drawings.manager.settings.favourites = vec!["rect".into()];
    let at = app.favorites_place().unwrap();
    let window = window::Id::unique();
    send(&mut app, Message::FavBarGrab);
    for x in [100.0, 140.0] {
        send(&mut app, Message::Pointer(window, iced::Point::new(x, 200.0)));
    }
    send(&mut app, Message::PointerReleased);
    assert_eq!(app.favorites_place().unwrap(), iced::Point::new(at.x + 40.0, at.y));
    send(&mut app, Message::Pointer(window, iced::Point::new(500.0, 500.0)));
    assert_eq!(app.favorites_place().unwrap(), iced::Point::new(at.x + 40.0, at.y));
}

#[test]
fn trading_rows_are_kept() {
    let mut app = open();
    for (key, value) in [
        (DisplayKey::OrderBar, json!(false)),
        (DisplayKey::LineValues, json!("r")),
        (DisplayKey::Sound, json!(false)),
        (DisplayKey::Volume, json!(30)),
        (DisplayKey::EntrySound, json!("punch")),
        (DisplayKey::TpSound, json!("punch")),
        (DisplayKey::SlSound, json!("punch")),
        (DisplayKey::Notify, json!(true)),
        (DisplayKey::Telegram, json!(true)),
        (DisplayKey::TelegramChat, json!("42")),
    ] {
        pref(&mut app, PrefMsg::Display(key, value));
    }
    pref(&mut app, PrefMsg::Closed(0));
    let t = &app.trading.display;
    assert!(!t.one_click && !t.sound && t.notify && t.telegram && !t.closed_trades);
    assert_eq!((t.volume, t.entry_sound.as_str(), t.tp_sound.as_str(), t.sl_sound.as_str()), (30.0, "punch", "punch", "punch"));
    assert_eq!((t.telegram_chat.as_str(), t.line_values), ("42", zentra_trading::settings::LineValues::R));
}

/// The price axis menu and the rows that hold what has no place in today's dialog.
#[test]
fn price_line_overlays_titles_and_values_are_switched_from_the_axis_menu() {
    let mut app = App::new_for_test();
    send(&mut app, Message::ToggleChartSetting("showLastPriceLine"));
    assert!(!app.engine.options.show_last_price_line);
    let fit = app.engine.options.include_overlays_in_autoscale;
    send(&mut app, Message::ToggleChartSetting("includeOverlaysInAutoScale"));
    assert_eq!(app.engine.options.include_overlays_in_autoscale, !fit);
    for key in ["axisLabels", "lastPriceLabel", "countdown", "bidAskLines"] {
        send(&mut app, Message::ToggleChartSetting(key));
    }
    let o = &app.engine.options;
    assert_eq!((o.axis_labels, o.last_price_label, o.countdown, app.bid_ask), (false, false, false, true));
    send(&mut app, Message::ToggleInvertScale);
    assert!(app.engine.price_scales["main"].inverted);
    send(&mut app, Message::ToggleChartSetting("indicatorTitles"));
    send(&mut app, Message::ToggleChartSetting("indicatorValues"));
    assert_eq!(app.view_state.legend, (false, false));
    send(&mut app, Message::ToggleChartSetting("indicatorValues"));
    assert_eq!(app.view_state.legend, (false, true));
    send(&mut app, Message::SelectScaleMode(PriceScaleMode::Percentage));
    assert_eq!(app.engine.options.price_scale_mode, PriceScaleMode::Percentage);
}

#[test]
fn every_shortcut_works_from_its_keys_and_not_from_a_text_field() {
    for command in &COMMANDS {
        for chord in command.keys {
            let chord = chord.replace("mod+", "ctrl+");
            assert!(press(&chord, event::Status::Captured).is_none(), "{chord} in a field");
            let message = press(&chord, event::Status::Ignored);
            assert!(matches!(&message, Some(Message::KeyPress { chord: Some(_), .. })), "{chord}: {message:?}");
        }
    }
    let mut app = App::new_for_test();
    app.view_state.last_plot_size = (1000.0, 500.0);
    app.view_state.crosshair = CrosshairState { visible: true, x: 500.0, y: 250.0, ..CrosshairState::default() };
    let hit = |app: &mut App, chord: &str| send(app, press(chord, event::Status::Ignored).unwrap());
    let drawings = |app: &App| app.view_state.drawings.manager.all().len();
    let tool = |app: &App| app.view_state.drawings.manager.tool();

    for (chord, want) in [("alt+t", "trendline"), ("alt+f", "fib-retracement"), ("alt+b", "rect")] {
        hit(&mut app, chord);
        assert_eq!(tool(&app), Some(want), "{chord}");
    }
    send(&mut app, press("alt+t", event::Status::Ignored).unwrap());
    app.view_state.drawings.manager.set_tool(None);
    let none = drawings(&app);
    hit(&mut app, "alt+h");
    hit(&mut app, "alt+v");
    assert_eq!(drawings(&app), none + 2, "lines at the cursor");
    hit(&mut app, "ctrl+d");
    assert_eq!(drawings(&app), none + 3);
    hit(&mut app, "delete");
    assert_eq!(drawings(&app), none + 2);
    hit(&mut app, "ctrl+z");
    assert_eq!(drawings(&app), none + 3);
    hit(&mut app, "ctrl+y");
    assert_eq!(drawings(&app), none + 2);
    hit(&mut app, "ctrl+z");
    hit(&mut app, "ctrl+shift+z");
    assert_eq!(drawings(&app), none + 2);

    hit(&mut app, "alt+l");
    assert_eq!(app.engine.options.price_scale_mode, PriceScaleMode::Logarithmic);
    hit(&mut app, "alt+p");
    assert_eq!(app.engine.options.price_scale_mode, PriceScaleMode::Percentage);
    hit(&mut app, "alt+p");
    assert_eq!(app.engine.options.price_scale_mode, PriceScaleMode::Linear);

    let start = app.engine.time_scale.bar_spacing;
    hit(&mut app, "ctrl+arrowup");
    settle(&mut app);
    assert!(app.engine.time_scale.bar_spacing > start);
    hit(&mut app, "ctrl+arrowdown");
    hit(&mut app, "ctrl+arrowdown");
    settle(&mut app);
    assert!(app.engine.time_scale.bar_spacing < start);
    let here = app.engine.time_scale.right_offset;
    hit(&mut app, "ctrl+arrowleft");
    settle(&mut app);
    let back = app.engine.time_scale.right_offset;
    assert!(back < here, "toward history");
    hit(&mut app, "ctrl+arrowright");
    settle(&mut app);
    assert!(app.engine.time_scale.right_offset > back);
    hit(&mut app, "alt+r");
    assert_ne!(app.engine.time_scale.bar_spacing, 0.0);

    hit(&mut app, "/");
    assert!(app.typing.picker == Some(state::typing::Picker::Indicators));
    hit(&mut app, "?");
    assert!(app.dialog.is_none(), "a dialog keeps the shortcuts to itself");
    send(&mut app, Message::Typing(state::typing::TypingMsg::Escape));
    hit(&mut app, "?");
    assert!(matches!(&app.dialog, Some(Dialog::Prefs(p)) if p.tab == 3));
    send(&mut app, Message::Dialog(DialogMsg::Ok));

    let tabs = app.doc.windows[0].tabs.len();
    hit(&mut app, "ctrl+t");
    assert_eq!(app.doc.windows[0].tabs.len(), tabs + 1);
}

/// "Every tab and window": no setting stays behind on the chart it was changed on.
#[test]
fn every_setting_reaches_the_other_charts() {
    let mut app = open();
    send(&mut app, Message::SetLayout(zentra_workspace::grid::LayoutId::TwoH));
    let colour = json!("#e6e6e6");
    for key in ["background", "textColor", "gridColor", "crosshairColor", "separatorColor", "scaleBorderColor"] {
        set(&mut app, key, colour.clone());
    }
    for key in ["animatePrice", "bidAskLines", "invertScale"] {
        set(&mut app, key, json!(true));
    }
    for key in ["statusline.ohlc", "statusline.market", "countdown"] {
        set(&mut app, key, json!(false));
    }
    for (key, value) in [("textSize", "14"), ("marginTop", "20"), ("crosshairWidth", "3"), ("candleSpacing", "4")] {
        pref(&mut app, PrefMsg::Typed(key, value.into()));
    }
    send(&mut app, Message::SelectScaleMode(PriceScaleMode::Percentage));
    app.set_volume([("height".to_string(), json!(40))]);
    let _ = app.update(Message::CloseMenu);
    let looks: Vec<_> = app.doc.windows[0].tabs[0].workspace.charts().iter().map(|c| (c.rest["rendererConfig"].clone(), c.rest["statuslineParts"].clone())).collect();
    assert_eq!(looks.len(), 2);
    assert_eq!(looks[0], looks[1]);
    assert_eq!(looks[1].0["textColor"], colour);
    for cell in app.cells.values() {
        assert_eq!((cell.view_state.status.prices, cell.view_state.status.market, cell.view_state.status.change), (false, false, true));
        assert_eq!(cell.view_state.palette.text_size, 14.0);
        // The interface keeps the theme's own ground whatever the chart wears.
        assert_eq!(cell.view_state.ui.bg, zentra_chart::ChartPalette::dark().bg);
    }
    pref(&mut app, PrefMsg::Reset);
    assert!(app.cells.values().all(|c| c.view_state.status.prices && c.view_state.palette == c.view_state.ui));
}

#[test]
fn a_starred_timeframe_is_listed_by_length_and_can_lose_its_star() {
    let mut app = App::new_for_test();
    for tf in ["D", "15S", "5"] {
        send(&mut app, Message::FavoriteTimeframe(tf.into()));
    }
    assert_eq!(app.favorite_timeframes(), ["15S", "5", "D"]);
    send(&mut app, Message::FavoriteTimeframe("5".into()));
    assert_eq!(app.favorite_timeframes(), ["15S", "D"]);
}

/// The top left chart has the bar, whichever is in use; every other one names its market above its
/// legend.
#[test]
fn the_bar_stays_on_the_top_left_chart() {
    let mut app = App::new_for_test();
    assert!(app.cells.values().all(|c| !c.view_state.titled));
    send(&mut app, Message::SetLayout(zentra_workspace::grid::LayoutId::TwoH));
    let bars = |app: &App| app.cells.iter().filter(|c| !c.1.view_state.titled).map(|c| c.0.clone()).collect::<Vec<_>>();
    let first = app.active.clone();
    let other = app.cells.keys().find(|k| **k != first).cloned().unwrap();
    assert_eq!(bars(&app), [first.clone()]);
    // The search opened from a chart's name is for that chart.
    send(&mut app, Message::SearchSymbol(other.clone()));
    assert_eq!(app.active, other);
    assert_eq!(bars(&app), [first.clone()], "another chart in use leaves the bar where it is");
    send(&mut app, Message::SwapCell(first));
    assert_eq!(bars(&app), [other], "it is on whichever chart takes the corner");
}

#[test]
fn a_template_brings_its_indicators_and_volume() {
    let mut app = open();
    assert!(app.view_state.volume && app.indicator_list() == json!([]), "a new chart has volume alone");
    let save = |app: &mut App, name: &str| {
        send(app, Message::NameTemplate);
        send(app, Message::TemplateNameInput(name.into()));
        send(app, Message::SaveTemplate);
    };
    save(&mut app, "plain");
    send(&mut app, Message::ToggleVolume);
    send(&mut app, Message::AddIndicator("rsi".into()));
    save(&mut app, "rsi only");
    let rsi = app.indicator_list();

    send(&mut app, Message::ApplyTemplate("plain".into()));
    assert!(app.view_state.volume && app.indicator_list() == json!([]));
    send(&mut app, Message::ApplyTemplate("rsi only".into()));
    assert!(!app.view_state.volume);
    assert_eq!(app.indicator_list(), rsi);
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

/// Each row of Settings changes what both charts of a grid are drawn with.
#[test]
fn every_chart_row_changes_every_chart() {
    let mut app = open();
    send(&mut app, Message::SetLayout(zentra_workspace::grid::LayoutId::TwoH));
    if app.dialog.is_none() {
        send(&mut app, Message::Dialog(DialogMsg::OpenChart));
    }
    assert_eq!(app.cells.len(), 2);
    let look = |app: &App| -> Vec<String> {
        app.cells
            .values()
            .map(|c| {
                let (e, v) = (&c.engine, &c.view_state);
                let s = &e.price_scales["main"];
                format!("{:?}{:?}{:?}{:?}{:?}{:?}{}{}{}{}{:?}{}{:?}", e.chart_type, e.options, v.palette, v.motion, v.status, v.legend, v.watermark, c.bid_ask, s.inverted, s.margin_top, s.margin_bottom, e.time_scale.right_offset, s.mode)
            })
            .collect()
    };
    let rows = [
        ("priceStyle", json!("line")), ("candles.up", json!("#123456")), ("candles.down", json!("#123457")), ("candles.borders", json!(true)), ("candles.borderUp", json!("#223456")),
        ("candles.borderDown", json!("#123456")), ("candles.wickUp", json!("#223456")), ("candles.wickDown", json!("#123456")), ("candles.wick", json!(false)), ("candles.body", json!(false)),
        ("candleSpacing", json!(5)), ("theme", json!("light")), ("background", json!("#223344")), ("textColor", json!("#99aabb")), ("textSize", json!(16)), ("indicatorTextSize", json!(140)),
        ("separatorColor", json!("#445566")), ("scaleBorderColor", json!("#445566")), ("gridColor", json!("#445566")), ("gridVertical", json!(false)), ("gridHorizontal", json!(false)),
        ("crosshairColor", json!("#ff0000")), ("crosshairWidth", json!(3)), ("crosshairStyle", json!("solid")), ("animateZoom", json!(false)), ("panMomentum", json!(false)),
        ("animatePriceScale", json!(false)), ("animatePrice", json!(true)), ("revealOnLoad", json!(true)), ("priceScale", json!("logarithmic")), ("invertScale", json!(true)),
        ("includeOverlaysInAutoScale", json!(false)), ("axisLabels", json!(false)), ("showLastPriceLine", json!(false)), ("lastPriceLabel", json!(false)), ("countdown", json!(false)),
        ("bidAskLines", json!(true)), ("statusline.market", json!(false)), ("statusline.ohlc", json!(false)), ("statusline.change", json!(false)), ("indicatorTitles", json!(false)),
        ("indicatorValues", json!(false)), ("timezone", json!("Asia/Tokyo")), ("marginTop", json!(30)), ("marginBottom", json!(30)), ("rightOffset", json!(25)), ("sessionBreaks", json!(true)),
        ("watermark", json!(true)),
    ];
    let mut dead = Vec::new();
    for (key, value) in rows {
        let before = look(&app);
        set(&mut app, key, value);
        let after = look(&app);
        let still = before.iter().zip(&after).filter(|(b, a)| a == b).count();
        if still > 0 {
            dead.push(format!("{key}: {still} of 2"));
        }
    }
    assert!(dead.is_empty(), "{dead:#?}");
}

/// The two side buttons of a mouse take a command like a key does, alone or with Ctrl, Alt or Shift.
#[test]
fn a_mouse_side_button_can_be_a_shortcut() {
    use iced::{Event, mouse};
    let window = window::Id::unique();
    let click = |button| state::drawing_app::key_event(Event::Mouse(mouse::Event::ButtonPressed(button)), event::Status::Captured, window);
    for button in [mouse::Button::Left, mouse::Button::Right, mouse::Button::Middle] {
        assert!(click(button).is_none());
    }
    let mut app = open();
    pref(&mut app, PrefMsg::Capture("desktop.view.log"));
    send(&mut app, click(mouse::Button::Back).unwrap());
    assert_eq!(app.shortcuts.keys("desktop.view.log"), ["mouse4"]);
    let held = |now| state::drawing_app::key_event(Event::Keyboard(keyboard::Event::ModifiersChanged(now)), event::Status::Ignored, window);
    held(keyboard::Modifiers::CTRL);
    pref(&mut app, PrefMsg::Capture("desktop.view.percent"));
    send(&mut app, click(mouse::Button::Back).unwrap());
    held(keyboard::Modifiers::empty());
    assert_eq!(app.shortcuts.keys("desktop.view.percent"), ["ctrl+mouse4"]);
    let kept = zentra_workspace::shortcuts::Shortcuts::from_json(Some(&app.shortcuts.to_json()));
    assert_eq!(kept.keys("desktop.view.log"), ["mouse4"]);
    // Nothing runs while Settings is open.
    send(&mut app, click(mouse::Button::Back).unwrap());
    assert_eq!(app.engine.options.price_scale_mode, PriceScaleMode::Linear);
    app.dialog = None;
    send(&mut app, click(mouse::Button::Back).unwrap());
    assert_eq!(app.engine.options.price_scale_mode, PriceScaleMode::Logarithmic);
    // A button without a command does nothing, and types nothing on the chart either.
    send(&mut app, click(mouse::Button::Forward).unwrap());
    assert_eq!(app.engine.options.price_scale_mode, PriceScaleMode::Logarithmic);
    assert!(app.menu.is_none() && app.dialog.is_none());
}
