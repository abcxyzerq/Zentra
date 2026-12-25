//! The dialogs, the side panels that are not the Trade panel, and the new tab page.

use crate::icons::button::button;
use crate::state::typing::{self, Picker, TypingMsg};
use iced::widget::{Column, Row, Space, column, container, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Padding, Point};
use zentra_chart::{ChartPalette, with_alpha};
use zentra_drawings::tool;

use crate::icons::controls::{self, close_button, icon_button, semibold};
use crate::i18n::msg;
use crate::icons::badges::symbol_icon;
use crate::icons::glyphs::{self, Shape, glyph};
use crate::icons::{pictures, tool_icon};
use crate::state::dialogs::{Dialog, DialogMsg};
use crate::state::drawing_app::DrawingMsg;
use crate::state::study_app;
use crate::state::wheel_app::tool_label;
use crate::state::{App, Cell, Message, RightPanel};

pub const PANEL_WIDTH: f32 = 280.0;

/// Where a dialog `width` wide goes: centred, `top` of the window's height down, plus its drag.
fn spot(app: &App, window: &str, width: f32, top: f32) -> Point {
    let size = app.window_size(window);
    reachable(Point::new((size.width - width) / 2.0, size.height * top) + app.dialog_offset, size)
}

/// Kept where the header can still be taken hold of.
pub fn reachable(at: Point, window: iced::Size) -> Point {
    Point::new(at.x.min(window.width - 80.0).max(0.0), at.y.min(window.height - 48.0).max(0.0))
}

#[allow(clippy::too_many_arguments)]
fn frame<'a>(app: &'a App, window: &str, title: String, body: impl Into<Element<'a, Message>>, size: (f32, Option<f32>), top: f32, close: Message, p: ChartPalette) -> Element<'a, Message> {
    controls::dialog(title, "", body, size, spot(app, window, size.0, top), close, Message::DialogGrab, p)
}

/// The dialog in front, if any.
pub fn dialog<'a>(app: &'a App, window: &str, p: ChartPalette) -> Option<Element<'a, Message>> {
    if let Some(dialog) = &app.dialog {
        if let Dialog::Prefs(prefs) = dialog {
            let title = msg("settings.heading", "Settings").into();
            let body = super::prefs_view::view(prefs, app, p);
            return Some(controls::dialog(title, "", body, (super::prefs_view::width(prefs), None), spot(app, window, super::prefs_view::width(prefs), 0.08), Message::Dialog(DialogMsg::Ok), Message::DialogGrab, p));
        }
        if let Dialog::Settings(d) = dialog {
            let size = app.window_size(window);
            return Some(super::indicator_dialog::view(app, d, size, app.dialog_offset, p));
        }
        let (title, body, close): (String, Element<'a, Message>, Message) = match dialog {
            Dialog::Prefs(_) | Dialog::Settings(_) => return None,
            Dialog::Layouts(d) => (msg("layouts.title", "Saved layouts").into(), crate::overlays::layouts(d, p), Message::Dialog(DialogMsg::Ok)),
            Dialog::Import(d) => (msg("import.title", "Import from the old Zentra").into(), crate::overlays::import(d, p), Message::Import(crate::state::import_app::ImportMsg::Close)),
        };
        return Some(frame(app, window, title, container(body).padding(16), (560.0, None), 0.08, close, p));
    }
    if let Some(typed) = &app.goto_input {
        return Some(super::replay_view::goto_dialog(app, typed, spot(app, window, super::replay_view::GOTO_WIDTH, 0.1), p));
    }
    if let Some(name) = &app.template_name {
        let body = row![
            controls::field(msg("templates.name", "Template name"), name, Message::TemplateNameInput, p).on_submit(Message::SaveTemplate),
            controls::outline_button(msg("layouts.save", "Save"), Some(Message::SaveTemplate), p),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding(16);
        let title = msg("templates.title", "Indicator template").into();
        return Some(frame(app, window, title, body, (440.0, None), 0.1, Message::CloseTemplate, p));
    }
    if let Some(entry) = &app.typing.timeframe {
        return Some(timeframe_entry(app, entry, window, p));
    }
    app.typing.picker.map(|picker| match picker {
        Picker::Symbols => symbols(app, window, p),
        Picker::Indicators => indicators(app, window, p),
    })
}

/// The tabs of the symbol search, and the kind each symbol belongs to.
fn kinds() -> [&'static str; 7] {
    [
        msg("search.all", "All"),
        msg("search.stocks", "Stocks"),
        msg("search.etfs", "ETFs"),
        msg("search.crypto", "Crypto"),
        msg("search.futures", "Futures"),
        msg("search.forex", "Forex"),
        msg("search.commodities", "Commodities"),
    ]
}

fn symbols<'a>(app: &'a App, window: &str, p: ChartPalette) -> Element<'a, Message> {
    let search = controls::search_submit(msg("search.symbol", "Search symbol…"), &app.symbol_search, Message::SymbolSearchChanged, Some(Message::Typing(TypingMsg::Pick)), p);
    let tabs = kinds().into_iter().enumerate().fold(Row::new().spacing(14), |r, (i, label)| {
        r.push(controls::tab(label, app.symbol_tab == i, Message::SymbolTab(i), p))
    });
    let favorites = app.favorite_symbols();
    let rows = app.symbol_rows();
    let height = (rows.len().max(1) as f32 * typing::ROW).min(typing::LIST);
    let mut list = Column::new();
    if rows.is_empty() {
        let none = if app.symbol_search.is_empty() { msg("search.empty", "The symbol list is still empty.") } else { msg("search.no_match", "No symbols match.") };
        list = list.push(container(text(none).size(13).color(p.text_muted)).center_x(Length::Fill).padding(12));
    }
    for (i, (ticker, about)) in rows.into_iter().enumerate() {
        let on = app.typing.row == i;
        let starred = favorites.contains(&ticker);
        let key = format!("symbol:{ticker}");
        let names = column![text(ticker.clone()).size(14).font(controls::bold()).color(p.bright), text(about).size(11).color(p.text_muted)]
            .width(Length::Fill);
        let mut line = row![symbol_icon(&ticker, app.about(&ticker), p.elevated, 28.0), names].spacing(12).align_y(Alignment::Center);
        if on || starred || app.picker_hover.as_ref() == Some(&key) {
            let ink = if starred { p.accent } else { p.text_muted };
            line = line.push(icon_button(&glyphs::STAR, 26.0, 14.0, ink, false, Some(Message::FavoriteSymbol(ticker.clone())), p));
        }
        let row = button(container(line).center_y(Length::Fill))
            .width(Length::Fill)
            .height(typing::ROW)
            .padding([0, 10])
            .style(controls::face(p, on.then_some(with_alpha(p.bright, 0.06)), p.text, Color::TRANSPARENT, 8.0))
            .on_press(Message::PickSymbol(ticker));
        list = list.push(iced::widget::mouse_area(row).on_enter(Message::PickerHover(key.clone(), true)).on_exit(Message::PickerHover(key, false)));
    }
    let line = container(Space::new().width(Length::Fill).height(1))
        .style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() });
    let list = scrollable(list)
        .id(typing::LIST_ID)
        .on_scroll(|v| Message::Typing(TypingMsg::Scrolled(v.absolute_offset().y)))
        .height(height)
        .direction(controls::scrollbar())
        .style(controls::scroll_style(p));
    let body = column![
        container(search).padding(Padding { top: 16.0, left: 16.0, right: 16.0, bottom: 12.0 }),
        container(column![tabs, line].spacing(8)).padding([0, 18]),
        container(list).padding(Padding { top: 8.0, left: 16.0, right: 16.0, bottom: 16.0 }),
    ];
    frame(app, window, msg("search.title", "Symbol Search").into(), body, (560.0, None), 0.1, Message::Typing(TypingMsg::Toggle(Picker::Symbols)), p)
}

/// The timeframe typed on a chart, and what it means.
fn timeframe_entry<'a>(app: &'a App, entry: &str, window: &str, p: ChartPalette) -> Element<'a, Message> {
    let field = controls::field("", entry, |s| Message::Typing(TypingMsg::Timeframe(s)), p)
        .id(typing::ENTRY)
        .on_submit(Message::Typing(TypingMsg::Apply))
        .size(18)
        .width(220)
        .align_x(Alignment::Center)
        .padding([8, 12])
        .style(move |t: &iced::Theme, s| {
            let mut style = controls::input_style(p)(t, s);
            style.border = controls::border(p.strong, 1.0, 8.0);
            style
        });
    let (hint, ink) = match typing::parse_timeframe(entry) {
        _ if entry.trim().is_empty() => (msg("tf.example", "e.g. 15, 4H, D, 3M").to_string(), p.text_muted),
        Some((_, words)) => (words, p.text_muted),
        None => (msg("tf.invalid", "Not a timeframe").to_string(), p.bear),
    };
    let body = column![container(field).height(40), text(hint).size(13).line_height(iced::Pixels(15.6)).color(ink)]
        .spacing(8)
        .width(Length::Fill)
        .align_x(Alignment::Center)
        .padding(16);
    frame(app, window, msg("tf.title", "Change timeframe").into(), body, (300.0, None), 0.1, Message::Typing(TypingMsg::Close), p)
}

fn section<'a>(title: &str, p: ChartPalette) -> Element<'a, Message> {
    container(controls::caption(title, 10.0, controls::bold(), p.text_muted, 0.8)).padding([2, 10]).into()
}

fn indicators<'a>(app: &'a App, window: &str, p: ChartPalette) -> Element<'a, Message> {
    let cell: &Cell = app;
    let search = controls::search(msg("search.indicator", "Search…"), &app.indicator_search, Message::IndicatorSearchChanged, p);
    let entry = |shape: &'static Shape, label: &'static str, on: bool, builtin: bool| {
        let ink = if on { p.bright } else { p.text };
        let font = if on { semibold() } else { zentra_chart::TABULAR };
        button(container(row![glyph(shape, 16.0, ink), text(label).size(13).font(font)].spacing(8).align_y(Alignment::Center)).center_y(Length::Fill))
            .width(Length::Fill)
            .height(32)
            .padding([0, 10])
            .style(controls::face(p, on.then_some(p.surface), ink, Color::TRANSPARENT, 6.0))
            .on_press(Message::IndicatorTab(builtin))
    };
    let nav = column![
        container(section(msg("indicators.personal", "Personal"), p)).height(18),
        entry(&glyphs::PERSON, msg("indicators.mine", "My scripts"), !app.indicator_builtin, false),
        container(section(msg("indicators.builtin", "Built-in"), p)).height(26).align_y(Alignment::End),
        entry(&glyphs::INDICATORS, msg("toolbar.indicators", "Indicators"), app.indicator_builtin, true),
    ]
    .spacing(2)
    .width(190);
    // A heading over a line, as wide as the list.
    let group = |name: &'static str| {
        let line = container(Space::new()).width(Length::Fill).height(1).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() });
        column![container(controls::caption(name, 10.0, controls::bold(), p.text_muted, 0.8)).padding(Padding { left: 4.0, bottom: 4.0, ..Padding::ZERO }).height(26).align_y(Alignment::End), line, Space::new().height(2)]
    };

    let q = app.indicator_search.trim().to_lowercase();
    let found = |names: &[&str]| q.is_empty() || names.iter().any(|n| n.to_lowercase().contains(&q));
    let mut content = Column::new().spacing(0);
    if app.indicator_builtin {
        let on_chart: Vec<_> = cell.shown_indicators().into_iter().filter(|i| found(&[&i.1])).collect();
        let volume = cell.view_state.volume && found(&[msg("data.volume", "Volume"), "Volume"]);
        let count = on_chart.len() + usize::from(volume);
        if count > 0 {
            let title = format!("{} · {count}", msg("indicators.on_chart", "On chart"));
            let heading = controls::caption(&title, 10.0, controls::bold(), p.text_muted, 0.8);
            let mut rows = column![container(heading).padding(Padding { left: 4.0, bottom: 3.0, ..Padding::ZERO }).height(18).align_y(Alignment::End), Space::new().height(2)];
            let shown = |name: String, remove: Message| {
                let badge = container(controls::caption("zentra", 9.0, controls::bold(), p.accent, 0.54))
                    .padding([1, 7])
                    .style(move |_| container::Style { border: iced::Border { color: p.border, width: 1.0, radius: 4.0.into() }, ..Default::default() });
                row![
                    text(name).size(13).font(semibold()).color(p.bright).width(Length::Fill),
                    badge,
                    icon_button(&glyphs::TRASH, 20.0, 12.0, p.text_muted, false, Some(remove), p),
                ]
                .spacing(8)
                .height(33)
                .align_y(Alignment::Center)
                .padding([0, 6])
            };
            if volume {
                rows = rows.push(shown(msg("data.volume", "Volume").to_string(), Message::ToggleVolume));
            }
            for (instance, name, _) in on_chart {
                rows = rows.push(shown(name, Message::RemoveIndicator(instance)));
            }
            content = content.push(
                container(rows)
                    .padding([7, 9])
                    .width(Length::Fill)
                    .style(move |_| container::Style { border: iced::Border { color: p.border, width: 1.0, radius: 8.0.into() }, ..Default::default() }),
            );
            content = content.push(Space::new().height(8));
        }
        let mut catalog: Vec<(String, String)> = study_app::descriptors()
            .iter()
            .filter(|d| !study_app::is_local(d.type_id) && found(&[study_app::title(d.type_id), d.title, d.type_id]))
            .map(|d| (study_app::title(d.type_id).to_string(), d.type_id.to_string()))
            .collect();
        catalog.extend(
            cell.engine
                .indicators
                .registry()
                .list()
                .iter()
                .filter(|d| found(&[study_app::core_name(d.id, d.name), d.name, d.short_name, d.id]))
                .map(|d| (study_app::core_name(d.id, d.name).to_string(), d.id.to_string())),
        );
        catalog.sort_by_key(|e| e.0.to_lowercase());
        let starred = app.favorite_indicators();
        let entry = |name: &str, id: &str, place: &'static str| -> Element<'a, Message> {
            let on = starred.iter().any(|s| s == id);
            let key = format!("{place}{id}");
            controls::picker_card(name.to_string(), pictures::indicator(id, !app.is_dark), None, on, app.picker_hover.as_deref() == Some(&key), Message::FavoriteIndicator(id.to_string()), Vec::new(), Message::AddIndicator(id.to_string()), move |over| Message::PickerHover(key.clone(), over), p)
        };
        // The starred ones first, in the order they were starred; they stay in the list too.
        let first: Vec<_> = starred.iter().filter_map(|id| catalog.iter().find(|c| c.1 == *id)).collect();
        if !first.is_empty() {
            content = content.push(group(msg("indicators.favorites", "Favorites")));
            content = content.push(controls::cards(first.into_iter().map(|(name, id)| entry(name, id, "star:"))));
        }
        if catalog.is_empty() {
            if count == 0 {
                content = content.push(container(text(msg("indicators.none", "No indicators match.")).size(13).color(p.text_muted)).center_x(Length::Fill).padding(12));
            }
        } else {
            content = content.push(group(msg("indicators.builtin", "Built-in")));
            content = content.push(controls::cards(catalog.iter().map(|(name, id)| entry(name, id, ""))));
        }
    } else {
        content = content.push(crate::ui::script_view::library(app, &q, p));
    }
    let content = scrollable(content).height(Length::Fill).width(Length::Fill).direction(controls::scrollbar()).style(controls::scroll_style(p));
    let body = column![
        container(search).padding(Padding { top: 16.0, left: 16.0, right: 16.0, bottom: 8.0 }),
        row![nav, content].spacing(12).padding(Padding { left: 16.0, right: 16.0, bottom: 2.0, ..Padding::ZERO }),
    ];
    frame(app, window, msg("panel.indicators", "Indicators").into(), body, (820.0, Some(630.0)), 0.1, Message::Typing(TypingMsg::Toggle(Picker::Indicators)), p)
}

/// A panel right of the chart: header with a close cross, then its content.
fn side_panel<'a>(title: &'static str, which: RightPanel, body: impl Into<Element<'a, Message>>, p: ChartPalette) -> Element<'a, Message> {
    let header = row![
        text(title).size(14).font(semibold()).color(p.bright).width(Length::Fill),
        close_button(26.0, Message::ToggleRightPanel(which), p),
    ]
    .height(46)
    .align_y(Alignment::Center)
    .padding(Padding { left: 14.0, right: 8.0, ..Padding::ZERO });
    let line = |w: Length, h: Length| {
        container(Space::new().width(w).height(h)).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() })
    };
    let inner = column![header, line(Length::Fill, 1.0.into()), body.into()].width(PANEL_WIDTH - 1.0).height(Length::Fill);
    container(row![line(1.0.into(), Length::Fill), inner])
        .height(Length::Fill)
        .style(move |_| container::Style { background: Some(p.over(p.surface).into()), text_color: Some(p.text), ..Default::default() })
        .into()
}

pub fn object_tree<'a>(app: &'a App, cell: &'a Cell) -> Element<'a, Message> {
    let p = cell.view_state.ui;
    let manager = &cell.view_state.drawings.manager;
    let selected = manager.selected_id().map(str::to_string);
    let tools = row![
        icon_button(&glyphs::EYE_OFF, 24.0, 16.0, p.text_muted, false, (!manager.all().is_empty()).then_some(Message::Drawing(DrawingMsg::HideAll)), p),
        icon_button(&glyphs::TRASH, 24.0, 14.0, p.text_muted, false, selected.clone().map(|id| Message::Drawing(DrawingMsg::Remove(id))), p),
    ]
    .spacing(2)
    .height(34)
    .align_y(Alignment::Center)
    .padding([0, 8]);
    let line = container(Space::new().width(Length::Fill).height(1))
        .style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() });
    let leaf = |icon: Element<'a, Message>, name: String| {
        row![container(icon).center_x(14), text(name).size(13).width(Length::Fill)].spacing(9).height(32).align_y(Alignment::Center).padding([0, 7])
    };
    let mut list = column![
        container(section(msg("objects.main_chart", "Main chart"), p)).height(29).align_y(Alignment::Center),
        leaf(symbol_icon(&cell.engine.symbol.ticker, app.about(&cell.engine.symbol.ticker), p.surface, 14.0), cell.engine.symbol.ticker.clone()),
    ];
    if cell.view_state.volume {
        list = list.push(leaf(glyph(&glyphs::INDICATORS, 14.0, p.text_muted), msg("data.volume", "Volume").into()));
    }
    for (instance, name, visible) in cell.shown_indicators() {
        let eye = if visible { &glyphs::EYE } else { &glyphs::EYE_OFF };
        list = list.push(
            row![
                leaf(glyph(&glyphs::INDICATORS, 14.0, p.text_muted), name),
                icon_button(eye, 22.0, 13.0, p.text_muted, false, Some(Message::ToggleIndicatorVisible(instance.clone())), p),
                close_button(22.0, Message::RemoveIndicator(instance), p),
            ]
            .align_y(Alignment::Center),
        );
    }
    for d in manager.all().iter().rev() {
        let known = tool(&d.tool);
        let name = known.map_or_else(|| d.tool.clone(), |t| tool_label(t).to_string());
        let icon: Element<'a, Message> = match known {
            Some(t) => tool_icon(t.id, 14.0, p.text_muted),
            None => Space::new().into(),
        };
        let on = selected.as_deref() == Some(d.id.as_str());
        let pick = button(leaf(icon, name))
            .width(Length::Fill)
            .padding(0)
            .style(controls::face(p, on.then_some(p.selected), p.text, Color::TRANSPARENT, 4.0))
            .on_press(Message::Drawing(DrawingMsg::Select(d.id.clone())));
        let eye = if d.visible { &glyphs::EYE } else { &glyphs::EYE_OFF };
        let lock = if d.locked { &glyphs::LOCK } else { &glyphs::UNLOCK };
        list = list.push(
            row![
                pick,
                icon_button(eye, 22.0, 13.0, p.text_muted, false, Some(Message::Drawing(DrawingMsg::ToggleHidden(d.id.clone()))), p),
                icon_button(lock, 22.0, 13.0, p.text_muted, d.locked, Some(Message::Drawing(DrawingMsg::ToggleLocked(d.id.clone()))), p),
                close_button(22.0, Message::Drawing(DrawingMsg::Remove(d.id.clone())), p),
            ]
            .align_y(Alignment::Center),
        );
    }
    let body = column![tools, line, scrollable(container(list).padding([6, 8])).height(Length::Fill).direction(controls::scrollbar()).style(controls::scroll_style(p))];
    side_panel(msg("objects.title.menu", "Object tree"), RightPanel::Objects, body, p)
}

/// The values of the bar under the crosshair, or of the last one.
pub fn data_window<'a>(cell: &'a Cell) -> Element<'a, Message> {
    let p = cell.view_state.ui;
    let bars = cell.engine.display_bars_ref();
    let cross = &cell.view_state.crosshair;
    let bar = cross.bar_index.filter(|_| cross.visible).and_then(|i| bars.get(i)).or_else(|| bars.last());
    let mut list = Column::new();
    if let Some(bar) = bar {
        let zone = cell.engine.options.timezone.as_str();
        let at = zentra_workspace::time::to_local_input(bar.time_ms, zone);
        let (date, time) = at.split_once('T').unwrap_or((&at, ""));
        let ink = if bar.close >= bar.open { p.bull } else { p.bear };
        let price = |v: f64| cell.engine.symbol.format_price(v);
        let volume = match bar.volume {
            v if v >= 1e6 => format!("{:.2}M", v / 1e6),
            v if v >= 1e3 => format!("{:.2}K", v / 1e3),
            v => format!("{v:.0}"),
        };
        let line = |label: &'static str, value: String, color: Color| {
            row![text(label).size(13).color(p.text).width(Length::Fill), text(value).size(13).color(color)]
                .height(24)
                .align_y(Alignment::Center)
                .padding([0, 8])
        };
        // Groups after the first have a line above.
        let head = |label: &'static str| {
            let rule = container(Space::new().width(Length::Fill).height(1))
                .style(move |_| container::Style { background: (label != msg("data.time", "Time")).then(|| p.border.into()), ..Default::default() });
            column![container(rule).padding([0, 8]), container(section(label, p)).height(26).align_y(Alignment::End)]
        };
        list = list
            .push(head(msg("data.time", "Time")))
            .push(line(msg("data.date", "Date"), date.to_string(), p.text))
            .push(line(msg("data.clock", "Time"), time.to_string(), p.text))
            .push(head(msg("data.price", "Price")))
            .push(line(msg("data.open", "Open"), price(bar.open), ink))
            .push(line(msg("data.high", "High"), price(bar.high), ink))
            .push(line(msg("data.low", "Low"), price(bar.low), ink))
            .push(line(msg("data.close", "Close"), price(bar.close), ink))
            .push(line(msg("data.volume", "Volume"), volume.clone(), ink))
            .push(head(msg("data.volume", "Volume")))
            .push(line(msg("data.volume", "Volume"), volume, p.volume_text));
    }
    side_panel(msg("menu.data_window", "Data window"), RightPanel::DataWindow, scrollable(container(list).padding([2, 8])).direction(controls::scrollbar()).style(controls::scroll_style(p)), p)
}

/// What "+" opens: new charts, saved presets and the tools.
pub fn home<'a>(app: &'a App, p: ChartPalette) -> Element<'a, Message> {
    let card = |edge: Color| {
        move |t: &iced::Theme, status| {
            let mut s = controls::face(p, None, p.text, edge, 6.0)(t, status);
            s.background = s.background.or(Some(p.bg.into()));
            s
        }
    };
    let new_chart_face = button(
        container(row![glyph(&glyphs::PLUS, 18.0, p.bright), text(msg("home.new_chart", "New chart")).size(15).font(semibold()).color(p.bright)].spacing(10).align_y(Alignment::Center))
            .center(Length::Fill),
    )
    .width(269.5)
    .height(96)
    .style(card(Color::TRANSPARENT))
    .on_press(Message::AddTab);
    let new_chart = iced::widget::stack![new_chart_face, controls::dashed(p.strong, 6.0)].width(269.5).height(96);
    let library = app.library();
    let mut charts = row![new_chart].spacing(14);
    for preset in library.presets.iter().take(2) {
        charts = charts.push(
            button(container(text(preset.name.clone()).size(15).font(semibold()).color(p.bright)).center(Length::Fill))
                .width(269.5)
                .height(96)
                .style(card(p.border))
                .on_press(Message::LoadPreset(preset.name.clone())),
        );
    }
    if library.presets.is_empty() {
        charts = charts.push(
            container(text(msg("home.no_presets", "Presets you save from the Presets menu show here.")).size(12).color(p.text_muted))
                .height(96)
                .width(269.5)
                .align_y(Alignment::Center),
        );
    }
    let tool_card = |shape: &'static Shape, label: &'static str, panel: RightPanel| {
        let icon = container(glyph(shape, 22.0, p.bright))
            .center_x(44)
            .center_y(44)
            .style(move |_| container::Style { background: Some(p.surface.into()), border: iced::Border { radius: 6.0.into(), ..Default::default() }, ..Default::default() });
        button(container(row![icon, text(label).size(15).font(semibold()).color(p.bright)].spacing(14).align_y(Alignment::Center)).center_y(Length::Fill))
            .width(269.5)
            .height(96)
            .padding([0, 18])
            .style(card(p.border))
            .on_press(Message::HomeTool(panel))
    };
    let tools = row![
        tool_card(&glyphs::BACKTEST, msg("toolbar.backtest", "Backtest"), RightPanel::Backtest),
        tool_card(&glyphs::JOURNAL, msg("toolbar.journal", "Journal"), RightPanel::Journal),
        tool_card(&glyphs::SCRIPT, msg("toolbar.script", "Script"), RightPanel::Script),
        tool_card(&glyphs::STRATEGIES, msg("toolbar.strategies", "Strategies"), RightPanel::Strategies),
    ]
    .spacing(14);
    let heading = |s: &'static str| text(s).size(13).font(semibold()).color(p.text_muted);
    let page = column![
        text(msg("home.title", "New tab")).size(18).font(semibold()).color(p.bright),
        Space::new().height(30),
        heading(msg("home.charts", "Charts")),
        Space::new().height(12),
        charts,
        Space::new().height(29),
        heading(msg("home.tools", "Tools")),
        Space::new().height(12),
        tools,
    ]
    .width(1120);
    container(scrollable(container(page).center_x(Length::Fill)))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .padding(Padding { top: 36.0, ..Padding::ZERO })
        .style(move |_| container::Style { background: Some(p.over(p.bg).into()), text_color: Some(p.text), ..Default::default() })
        .into()
}

