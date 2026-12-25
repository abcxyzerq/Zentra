//! Positions of the Settings dialog against the numbers measured on today's app, `reference/ui/*.txt`.

use iced::advanced::layout::{Layout, Limits};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::{Id, Operation, Tree};
use iced::{Rectangle, Renderer, Size, Vector};

use zentra_chart::ChartPalette;

use crate::state::dialogs::DialogMsg;
use crate::state::prefs::PrefMsg;
use crate::state::{App, Message};
use crate::ui::settings_dialog;

#[derive(Default)]
struct Found {
    boxes: Vec<(Id, Rectangle)>,
    texts: Vec<(String, Rectangle)>,
}

impl Operation for Found {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if let Some(id) = id {
            self.boxes.push((id.clone(), bounds));
        }
    }
    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
        self.texts.push((text.to_string(), bounds));
    }
}

impl Found {
    fn at(&self, name: &str) -> Rectangle {
        let id = Id::from(name.to_string());
        self.boxes.iter().find(|b| b.0 == id).unwrap_or_else(|| panic!("no element {name}")).1
    }
}

/// The dialog on screen, and its open popover.
pub(crate) fn renderer() -> Renderer {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let renderer = runtime
        .block_on(<Renderer as Headless>::new(zentra_chart::TABULAR, iced::Pixels(16.0), Some("tiny-skia")))
        .expect("a software renderer");
    for font in crate::fonts::all() {
        iced::advanced::graphics::text::font_system().write().unwrap().load_font(font);
    }
    renderer
}

fn overlay_event(app: &App, event: &iced::Event, at: iced::Point) -> (Vec<Message>, bool) {
    let renderer = renderer();
    let size = Size::new(1440.0, 900.0);
    let mut element = settings_dialog(app, ChartPalette::dark());
    let mut tree = Tree::new(&element);
    let node = element.as_widget_mut().layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
    let viewport = Rectangle::with_size(size);
    let mut overlay = element.as_widget_mut().overlay(&mut tree, Layout::new(&node), &renderer, &viewport, Vector::ZERO).expect("a popover");
    let node = overlay.as_overlay_mut().layout(&renderer, size);
    let mut sent = Vec::new();
    let mut shell = iced::advanced::Shell::new(&mut sent);
    let cursor = iced::mouse::Cursor::Available(at);
    overlay.as_overlay_mut().update(event, Layout::new(&node), cursor, &renderer, &mut iced::advanced::clipboard::Null, &mut shell);
    let captured = shell.is_event_captured();
    (sent, captured)
}

fn lay_out(app: &App) -> (Found, Found) {
    let renderer = renderer();
    let size = Size::new(1440.0, 900.0);
    let mut element = settings_dialog(app, ChartPalette::dark());
    let mut tree = Tree::new(&element);
    let node = element.as_widget_mut().layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
    let mut found = Found::default();
    element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut found);
    let mut floating = Found::default();
    let viewport = Rectangle::with_size(size);
    if let Some(mut overlay) = element.as_widget_mut().overlay(&mut tree, Layout::new(&node), &renderer, &viewport, Vector::ZERO) {
        let node = overlay.as_overlay_mut().layout(&renderer, size);
        overlay.as_overlay_mut().operate(Layout::new(&node), &renderer, &mut floating);
    }
    (found, floating)
}

fn open(messages: &[PrefMsg]) -> App {
    let mut app = App::new_for_test();
    let _ = app.update(Message::Dialog(DialogMsg::OpenChart));
    for m in messages {
        let _ = app.update(Message::Dialog(DialogMsg::Pref(m.clone())));
    }
    app
}

/// `x y w h` of the reference lines of one kind, with their text.
fn reference(file: &str, kinds: &[&str]) -> Vec<(String, Rectangle)> {
    file.lines()
        .filter_map(|line| {
            let mut cells = line.split('|').map(str::trim);
            let mut n = cells.next()?.split(' ').map(|v| v.parse::<f32>().ok());
            let rect = Rectangle { x: n.next()??, y: n.next()??, width: n.next()??, height: n.next()?? };
            let (kind, text) = (cells.next()?, cells.next()?);
            kinds.contains(&kind).then(|| (text.to_string(), rect))
        })
        .collect()
}

fn near(what: &str, got: f32, want: f32, wrong: &mut Vec<String>) {
    if (got - want).abs() > 2.0 {
        wrong.push(format!("{what}: {got:.1} for {want:.1}"));
    }
}

/// Labels and headings of a page stand at the reference's left edge and middle line.
fn labels_match(found: &Found, file: &str, names: &[&str], scrolled: f32, wrong: &mut Vec<String>) {
    let lines = reference(file, &["span", "div"]);
    for name in names {
        let (_, want) = lines.iter().rfind(|l| l.0 == *name && l.1.x > 450.0 && l.1.x < 1000.0).unwrap_or_else(|| panic!("{name} not measured"));
        // A heading is measured with the 8 px under it.
        let is_heading = want.height > 18.0;
        let near_y = want.y + scrolled;
        // A heading stands letter by letter.
        let got = if is_heading {
            Rectangle { height: 14.0, ..found.at(&format!("h:{name}")) }
        } else {
            let lines = found.texts.iter().filter(|t| t.0 == *name);
            lines.min_by(|a, b| (a.1.y - near_y).abs().total_cmp(&(b.1.y - near_y).abs())).unwrap_or_else(|| panic!("{name} not laid out")).1
        };
        near(&format!("{name} x"), got.x, want.x, wrong);
        let height = if is_heading { 14.0 } else { want.height };
        near(&format!("{name} y"), got.y + got.height / 2.0 - scrolled, want.y + height / 2.0, wrong);
    }
}

fn rect(found: &Found, name: &str, want: (f32, f32, f32, f32), wrong: &mut Vec<String>) {
    let got = found.at(name);
    near(&format!("{name} x"), got.x, want.0, wrong);
    near(&format!("{name} y"), got.y, want.1, wrong);
    near(&format!("{name} w"), got.width, want.2, wrong);
    near(&format!("{name} h"), got.height, want.3, wrong);
}

macro_rules! ui {
    ($name:literal) => {
        include_str!(concat!("../../../../reference/ui/", $name, ".txt"))
    };
}

#[test]
fn only_regions_let_the_smoke_through() {
    use iced::{Background, Color, Theme};
    let fill = |s: iced::widget::container::Style| match s.background {
        Some(Background::Color(c)) => c,
        other => panic!("{other:?}"),
    };
    for id in zentra_chart::LOOKS {
        let (p, t) = (ChartPalette::of(id), Theme::Dark);
        let whole = iced::border::radius(8.0);
        for floating in [
            fill(crate::icons::controls::popup(p, p.border, 6.0)(&t)),
            fill(crate::icons::controls::popup_light(p)(&t)),
            fill(crate::theme::elevated_container(p)(&t)),
        ] {
            assert_eq!(floating.a, 1.0, "{id}");
        }
        let sheet = crate::theme::sheet(p, whole, false)(&t);
        assert_eq!(crate::theme::sheet(p, whole, true)(&t), Default::default(), "a chart's picture is plain");
        if p.halo {
            assert_eq!(fill(crate::theme::chrome(p)(&t)), Color::TRANSPARENT);
            assert!(fill(sheet).a > 0.5 && fill(sheet).a < 1.0 && sheet.border.radius == whole);
        } else {
            assert_eq!(fill(crate::theme::chrome(p)(&t)), p.surface);
            assert_eq!(sheet, Default::default());
        }
    }
}

#[test]
fn theme_and_style_stand_first_in_appearance() {
    let (page, _) = lay_out(&open(&[]));
    let at = |style: &str| page.at(&format!("style:{style}"));
    let (quiet, halo, classic, pastel) = (at("quiet"), at("halo"), at("classic"), at("pastel"));
    assert!(page.at("seg:theme").y + page.at("seg:theme").height < quiet.y);
    assert!(quiet.width > 150.0 && quiet.height > 90.0, "{quiet:?}");
    for card in [halo, classic, pastel] {
        assert_eq!(card.size(), quiet.size());
    }
    assert!(quiet.y == halo.y && classic.y == pastel.y && quiet.x == classic.x && halo.x == pastel.x);
    assert!(quiet.x + quiet.width < halo.x && quiet.y + quiet.height < classic.y);
    // The page is 560 wide in the middle of a window of 1440.
    assert!(halo.x + halo.width < 1000.0 - 18.0, "{halo:?}");
    assert!(page.at("h:Chart type").y > pastel.y + pastel.height);
    let old = Id::from("sel:theme".to_string());
    assert!(page.boxes.iter().all(|b| b.0 != old));
}

#[test]
fn settings_rows_stand_where_today_has_them() {
    let mut wrong = Vec::new();
    let (page, _) = lay_out(&open(&[]));
    for (i, y) in [132.0, 168.0, 204.0, 240.0].into_iter().enumerate() {
        rect(&page, &format!("tab:{i}"), (449.0, y, 153.0, 34.0), &mut wrong);
    }
    rect(&page, "reset", (455.0, 661.0, 110.8, 30.0), &mut wrong);
    // Theme and Style are ours and stand first; today's rows follow them, less its one row for both.
    let first = reference(ui!("30-settings-appearance"), &["div"]).into_iter().find(|l| l.0 == "Chart type").unwrap().1.y;
    let moved = page.at("h:Chart type").y - first;
    let gone = 24.0 + 22.0 + 16.0 + 34.0 + 16.0;
    labels_match(&page, ui!("30-settings-appearance"), &["Chart type", "Type", "Candles", "Body", "Borders", "Wick", "Spacing"], moved, &mut wrong);
    rect(&page, "sel:priceStyle", (771.9, 190.0 + moved, 124.0, 34.0), &mut wrong);
    for (name, x, y) in [("candles.up", 771.9, 302.0), ("candles.down", 805.9, 302.0), ("candles.borderUp", 771.9, 344.0), ("candles.wickDown", 805.9, 386.0)] {
        rect(&page, &format!("sw:{name}"), (x, y + moved, 26.0, 26.0), &mut wrong);
    }
    rect(&page, "num:candleSpacing", (771.9, 428.0 + moved, 100.0, 34.0), &mut wrong);

    // The second and third pictures are the same page, scrolled.
    labels_match(&page, ui!("30-settings-appearance-2"), &["Background", "Text color", "Text size", "Indicator text size", "Panel separator color", "Scale border color", "Grid", "Vertical", "Horizontal", "Crosshair", "Color", "Width"], 480.0 + moved - gone, &mut wrong);
    let third = reference(ui!("30-settings-appearance-3"), &["div"]).into_iter().find(|l| l.0 == "Grid").unwrap().1.y;
    let second = reference(ui!("30-settings-appearance-2"), &["div"]).into_iter().find(|l| l.0 == "Grid").unwrap().1.y;
    labels_match(&page, ui!("30-settings-appearance-3"), &["Style", "Animation", "Animate zoom", "Pan momentum", "Animate price scale", "Animate price changes", "Reveal on load"], 480.0 + second - third + moved - gone, &mut wrong);

    let (page, _) = lay_out(&open(&[PrefMsg::Tab(1)]));
    labels_match(&page, ui!("31-settings-advanced"), &["Time zone", "Margins", "Top", "Bottom", "Right", "Data", "Bars to fetch", "Favorite drawing tools", "Show favorites as"], 777.0, &mut wrong);
    // Above the picture's rows: today's page measured, without its row for the symbol's name.
    for (name, y) in [("sel:priceScale", 190.0), ("chk:invertScale", 241.0), ("chk:axisLabels", 317.0), ("chk:showLastPriceLine", 417.0), ("chk:bidAskLines", 531.0), ("chk:statusline.market", 631.0), ("chk:indicatorTitles", 807.0)] {
        near(name, page.at(name).y, y, &mut wrong);
    }
    for (name, y, w) in [("sel:timezone", 167.0, 124.0), ("num:marginTop", 279.0, 100.0), ("num:marginBottom", 329.0, 100.0), ("num:rightOffset", 379.0, 100.0), ("sel:barsToFetch", 491.0, 124.0), ("sel:favoritesMode", 603.0, 124.0)] {
        rect(&page, name, (749.7, y + 777.0, w, 34.0), &mut wrong);
    }

    let (page, _) = lay_out(&open(&[PrefMsg::Tab(2)]));
    for (name, y) in [("sel:lineValues", 166.0), ("sel:entrySound", 252.0), ("sel:tpSound", 302.0), ("sel:slSound", 352.0), ("sel:closedDays", 528.0)] {
        rect(&page, name, (800.2, y, 124.0, 34.0), &mut wrong);
    }
    rect(&page, "num:token", (800.2, 478.0, 100.0, 34.0), &mut wrong);
    rect(&page, "speaker", (800.2, 218.0, 16.0, 16.0), &mut wrong);
    rect(&page, "reset", (452.0, 586.0, 110.8, 30.0), &mut wrong);

    let (page, _) = lay_out(&open(&[PrefMsg::Tab(3)]));
    rect(&page, "key:desktop.screenshot", (795.2, 190.0, 120.0, 30.0), &mut wrong);
    rect(&page, "reset:desktop.screenshot", (923.2, 190.0, 61.8, 30.0), &mut wrong);
    let pan = page.at("key:desktop.view.pan_right");
    near("last chart row", pan.y, 512.0, &mut wrong);
    near("first drawing row", page.at("key:desktop.drawing.trendline").y, 620.0, &mut wrong);
    labels_match(&page, ui!("31-settings-shortcuts"), &["Chart", "Reset view (all history)", "Drawings"], 0.0, &mut wrong);

    // 33: the picker ends under its swatch.
    let (_, picker) = lay_out(&open(&[PrefMsg::Open("candles.up")]));
    let shown = picker.at("picker");
    near("picker x", shown.x, 540.0, &mut wrong);
    near("picker w", shown.width, 256.0, &mut wrong);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Escape and a press outside close a popover and go no further; the dialog stays.
#[test]
fn a_popover_closes_on_escape_and_on_a_press_outside() {
    use iced::keyboard::{self, key};
    use iced::{Event, Point, mouse};
    let app = open(&[PrefMsg::Open("candles.up")]);
    let escape = Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(key::Named::Escape),
        modified_key: keyboard::Key::Named(key::Named::Escape),
        physical_key: key::Physical::Code(key::Code::Escape),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    });
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    for (event, at) in [(escape, Point::new(600.0, 400.0)), (press.clone(), Point::new(1200.0, 100.0))] {
        let (sent, captured) = overlay_event(&app, &event, at);
        assert!(captured && matches!(sent.as_slice(), [Message::Dialog(DialogMsg::Pref(PrefMsg::Close))]), "{sent:?}");
    }
    // A press inside stays with the picker.
    let picker = lay_out(&app).1.at("picker");
    let (sent, _) = overlay_event(&app, &press, Point::new(picker.x + 5.0, picker.center_y()));
    assert!(sent.is_empty(), "{sent:?}");
}

/// The whole window of a `--demo-reference` screen, as texts with their places.
fn screen(name: &str) -> (App, Found) {
    screen_with(name, |_| {})
}

fn screen_with(name: &str, change: impl FnOnce(&mut App)) -> (App, Found) {
    let renderer = renderer();
    let size = Size::new(1440.0, 900.0);
    let mut app = App::new_for_test();
    app.setup_reference();
    app.open_screen(name);
    change(&mut app);
    let window = *app.windows.values().next().expect("a window");
    let mut found = Found::default();
    {
        let mut element = crate::ui::view(&app, window);
        let mut tree = Tree::new(&element);
        let node = element.as_widget_mut().layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
        element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut found);
    }
    (app, found)
}

/// Each `(text, x, middle)` is written there; `x` is the left edge of the words.
fn words_stand(found: &Found, wants: &[(&str, f32, f32)], wrong: &mut Vec<String>) {
    for &(shown, x, y) in wants {
        let gap = |r: &Rectangle| (r.x - x).abs() + (r.y + r.height / 2.0 - y).abs();
        match found.texts.iter().filter(|t| t.0 == shown).min_by(|a, b| gap(&a.1).total_cmp(&gap(&b.1))) {
            Some((_, got)) => {
                near(&format!("{shown} x"), got.x, x, wrong);
                near(&format!("{shown} y"), got.y + got.height / 2.0, y, wrong);
            }
            None => wrong.push(format!("{shown} not laid out")),
        }
    }
}

#[test]
fn the_trade_panel_and_replay_bar_stand_where_today_has_them() {
    let mut wrong = Vec::new();
    // 40: the panel, 44: the order bar under it.
    let (_, panel) = screen("40");
    words_stand(
        &panel,
        &[("Sell", 834.0, 122.7), ("1.08000", 834.0, 139.5), ("1.08012", 1353.0, 139.5), ("0.00012", 1098.7, 131.8), ("Risk %", 834.0, 225.8), ("SL", 834.0, 330.8), ("TP", 1134.5, 330.8), ("Guards", 839.0, 647.7)],
        &mut wrong,
    );
    let (_, running) = screen("46");
    words_stand(&running, &[("1x", 459.6, 880.5), ("Sat, Dec 19, 2026, 09:00", 1043.6, 880.5), ("97 bars left", 1220.5, 880.5)], &mut wrong);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_dragged_panel_edge_keeps_its_width() {
    let mut app = App::new_for_test();
    let _ = app.update(Message::ToggleRightPanel(crate::state::RightPanel::Trade));
    let window = *app.windows.values().next().expect("a window");
    assert_eq!(app.panel_width(crate::state::RightPanel::Trade), 640.0);
    let _ = app.update(Message::PanelGrab(window));
    let width = app.window_size(&app.focus.clone()).width;
    let _ = app.update(Message::Pointer(window, iced::Point::new(width - 500.0, 300.0)));
    let _ = app.update(Message::PointerReleased);
    assert_eq!(app.panel_width(crate::state::RightPanel::Trade), 500.0);
    assert_eq!(app.doc.rest["panelWidths"]["trade"], 500.0);
}

#[test]
fn the_platform_button_leaves_room_for_the_account() {
    struct Strip(Found, Option<Rectangle>);
    impl Operation for Strip {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn text(&mut self, id: Option<&Id>, bounds: Rectangle, text: &str) {
            self.0.text(id, bounds, text);
        }
        fn scrollable(&mut self, id: Option<&Id>, bounds: Rectangle, _: Rectangle, _: Vector, _: &mut dyn iced::advanced::widget::operation::Scrollable) {
            if id == Some(&Id::from(crate::state::tabs_app::STRIP)) {
                self.1 = Some(bounds);
            }
        }
    }
    let renderer = renderer();
    let mut app = App::new_for_test();
    app.setup_reference();
    while app.doc.windows[0].tabs.len() < 12 {
        let _ = app.update(Message::AddTab);
    }
    let window = *app.windows.values().next().expect("a window");
    let mut widths = Vec::new();
    for wide in [2400.0, 960.0] {
        let size = Size::new(wide, 600.0);
        app.sizes.insert(window, size);
        let mut found = Strip(Found::default(), None);
        let mut element = crate::ui::view(&app, window);
        let mut tree = Tree::new(&element);
        let node = element.as_widget_mut().layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
        element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut found);
        let header: Vec<_> = found.0.texts.iter().filter(|t| t.1.y < 36.0).collect();
        let button = header.iter().find(|t| t.0 == "Forex/CFD").expect("the platform button").1;
        let strip = found.1.expect("the tab strip");
        assert!(button.x > 42.0 && button.x + button.width < strip.x, "{button:?} {strip:?}");
        assert!((strip.x - crate::state::tabs_app::left(&app)).abs() < 0.5, "dragging a tab counts from {strip:?}");
        // Tabs scrolled out of the strip still have a place, so the account is what ends the header.
        let account = &header[header.len() - 3..];
        let end = account.iter().map(|t| t.1.x + t.1.width).fold(0.0, f32::max);
        assert!(account[0].1.x > strip.x + strip.width && end <= wide - crate::state::window_frame::BUTTONS, "{account:?} {strip:?}");
        widths.push(account.iter().map(|t| (t.0.clone(), t.1.width.round())).collect::<Vec<_>>());
    }
    assert!(widths[0][2].0.ends_with("today"), "{widths:?}");
    assert_eq!(widths[0], widths[1], "the account is not squeezed");
}

#[test]
fn an_error_shows_on_every_page() {
    type Change = fn(&mut App);
    let pages: [(&str, Change); 6] = [
        ("35", |_| {}),
        ("36", |a| assert!(a.home())),
        ("50", |a| assert!(a.journal_covers())),
        ("60-report-full", |a| assert!(crate::ui::backtest_view::covers(a))),
        ("62-orders", |a| {
            a.strategies.maximized = true;
            assert!(a.strategies_cover());
        }),
        ("61-script", |a| a.script_ui.cover = true),
    ];
    for (name, change) in pages {
        let (_, found) = screen_with(name, |app| {
            // Gives a new page its cell.
            let _ = app.update(Message::CloseMenu);
            change(app);
            app.last_error = Some("Wait for the order to finish.".into());
        });
        let shown: Vec<_> = found.texts.iter().filter(|t| t.0 == "Wait for the order to finish.").collect();
        assert_eq!(shown.len(), 1, "{name}");
    }
}
