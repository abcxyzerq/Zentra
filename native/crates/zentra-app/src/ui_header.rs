//! The header: the mark, the tabs, and the account at the right.

use iced::widget::{Row, Space, column, container, mouse_area, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Length, Padding};
use zentra_chart::{ChartPalette, weight};
use zentra_workspace::app::Tab;

use crate::icons::button::button;
use crate::icons::glyphs::{self, glyph};
use crate::icons::badges::symbol_icon;
use crate::i18n::msg;
use crate::state::window_frame::{self, FrameMsg};
use crate::state::tabs_app::{GAP, NAMING, QUIET, SEAM, STRIP, platform_width, tab_width, words};
use crate::state::{App, DataSource, Menu, Message, RightPanel};
use crate::theme::{BOLD, SEMIBOLD, chrome, ghost_button, rule};

fn tab_face<'a>(app: &'a App, tab: &Tab, active: bool, count: usize, p: ChartPalette) -> Element<'a, Message> {
    if let Some((_, name)) = app.renaming.as_ref().filter(|(id, _)| *id == tab.id) {
        return text_input("", name).id("tab-name").on_input(Message::RenameInput).on_submit(Message::CommitRename).size(12).padding(3).width(NAMING).into();
    }
    let ink = if active { p.frame_bright } else { p.frame_muted };
    let (name, interval, charts) = words(app, tab);
    let icon: Element<'a, Message> = match app.tool_of(&tab.id) {
        _ if tab.home => glyph(&glyphs::GRID, 14.0, ink),
        Some(RightPanel::Backtest) => glyph(&glyphs::BACKTEST, 14.0, ink),
        Some(RightPanel::Journal) => glyph(&glyphs::JOURNAL, 14.0, ink),
        Some(RightPanel::Script) => glyph(&glyphs::SCRIPT, 14.0, ink),
        Some(_) => glyph(&glyphs::STRATEGIES, 14.0, ink),
        None => symbol_icon(&tab.workspace.active().symbol, app.about(&tab.workspace.active().symbol), p.frame, 16.0),
    };
    let quiet = |s: String| text(s).size(12).font(QUIET).color(ink).wrapping(text::Wrapping::None);
    let name = text(name).size(12).font(weight(zentra_chart::TABULAR, BOLD)).color(ink).wrapping(text::Wrapping::None);
    let mut content = row![container(icon).center_x(16), container(name).max_width(150).clip(true)].spacing(7).align_y(Alignment::Center);
    if let Some(interval) = interval {
        content = content.push(quiet(interval));
    }
    if let Some(charts) = charts {
        content = content.push(row![glyph(&glyphs::TAB_CHARTS, 9.0, ink), quiet(charts)].spacing(3).align_y(Alignment::Center));
    }
    let width = tab_width(app, tab, count);
    let ground = move |alpha: f32| {
        move |_: &iced::Theme| container::Style {
            background: (alpha > 0.0).then(|| Color { a: alpha, ..p.frame_bright }.into()),
            border: iced::Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        }
    };
    let dragged = app.tab_drag.as_ref().is_some_and(|d| d.moving && d.id == tab.id);
    let face = container(content).width(width).height(28).align_y(Alignment::Center).padding(Padding { left: 9.0, ..Padding::ZERO }).style(ground(if active { 0.12 } else { 0.0 }));
    let mut over = row![Space::new().width(Length::Fill)].align_y(Alignment::Center);
    if app.doc.closable(&tab.id) && count > 1 && !dragged {
        over = over.push(
            button(container(glyph(&glyphs::TAB_CLOSE, 8.0, p.frame_bright)).center(Length::Fill))
                .width(20)
                .height(20)
                .padding(0)
                .style(ghost_button(p, false))
                .on_press(Message::CloseTab(tab.id.clone())),
        );
    }
    let over = container(over).width(width).height(28).align_y(Alignment::Center).padding(Padding { right: 4.0, ..Padding::ZERO }).style(ground(if active { 0.0 } else { 0.06 }));
    let mut area = mouse_area(iced::widget::hover(face, over))
        .on_press(Message::PressTab(tab.id.clone()))
        .on_right_press(Message::OpenMenu(Menu::Tab(tab.id.clone())));
    if app.doc.closable(&tab.id) {
        area = area.on_middle_press(Message::CloseTab(tab.id.clone()));
    }
    area.into()
}

pub fn header<'a>(app: &'a App, id: iced::window::Id, window: &str, shown: &Tab, p: ChartPalette) -> Element<'a, Message> {
    let mut bar = Row::new().align_y(Alignment::Center).padding(Padding { left: 10.0, ..Padding::ZERO }).height(window_frame::HEADER);
    bar = bar.push(container(glyph(&glyphs::BRAND, 20.0, p.frame_muted)).width(32));
    bar = bar.push(super::platform_view::button(app, p));
    let tabs: Vec<&Tab> = app.doc.windows.iter().find(|w| w.id == window).into_iter().flat_map(|w| w.tabs.iter()).collect();
    let mut strip = Row::new().align_y(Alignment::Center).spacing(GAP);
    for tab in &tabs {
        strip = strip.push(tab_face(app, tab, tab.id == shown.id, tabs.len(), p));
    }
    // Beside the brand mark and the platform, the strip leaves room for the account and the window buttons, and scrolls past that.
    let most = (app.window_size(window).width - 480.0 - platform_width(app) - SEAM).max(120.0);
    let all: f32 = tabs.iter().map(|t| tab_width(app, t, tabs.len()) + GAP).sum::<f32>() - GAP;
    let strip = scrollable(strip)
        .id(STRIP)
        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::hidden()))
        .on_scroll(|v| Message::TabsScrolled(v.absolute_offset().x))
        .width(all.min(most));
    bar = bar.push(mouse_area(strip).on_scroll(|d| {
        Message::WheelTabs(match d {
            iced::mouse::ScrollDelta::Lines { x, y } => -(x + y) * 48.0,
            iced::mouse::ScrollDelta::Pixels { x, y } => -(x + y),
        })
    }));
    // The plus stands four pixels past the last tab; its button reaches as far on both sides.
    bar = bar.push(
        button(container(glyph(&glyphs::TAB_ADD, 10.0, p.frame_muted)).center(Length::Fill)).width(18).height(28).padding(0).style(ghost_button(p, false)).on_press(Message::Home),
    );
    if app.journal_covers() && window == app.focus {
        bar = bar.push(Space::new().width(10)).push(super::journal_view::tabs(app, p));
    }
    if app.strategies_cover() && window == app.focus {
        bar = bar.push(Space::new().width(10)).push(super::strategy_view::head_buttons(app, p));
    }
    if super::backtest_view::covers(app) && window == app.focus {
        bar = bar.push(Space::new().width(10)).push(super::backtest_view::tabs(app, p));
    }
    bar = bar.push(Space::new().width(Length::Fill));
    if let Some(cell) = app.cells.get(&(shown.id.clone(), shown.workspace.active().id.clone())) {
        if cell.data_source == DataSource::Empty && !app.demo {
            bar = bar.push(
                button(text(msg("toolbar.demo_mode", "Demo Mode")).size(12)).padding([5, 9]).style(ghost_button(p, false)).on_press(Message::StartDemoMode),
            );
        }
        if let Some((label, color)) = crate::ui::data_badge(cell) {
            bar = bar.push(text(label).size(12).color(color)).push(Space::new().width(10));
        }
        bar = bar.push(super::trade_view::account_chip(app, &shown.id, p));
    }
    let maximized = app.frames.get(&id).is_some_and(|f| f.maximized);
    bar = bar.push(Space::new().width(6)).push(window_frame::buttons(id, maximized, p));
    let bar = mouse_area(bar).on_press(Message::Frame(id, FrameMsg::Grab));
    column![container(bar).width(Length::Fill).style(move |t| iced::widget::container::Style { background: Some(p.over(p.frame).into()), text_color: Some(p.frame_text), ..chrome(p)(t) }), rule(p)].into()
}

/// The venue, equity and today's result, as the header writes them.
pub fn account_text<'a>(venue: &'static str, venue_color: Color, equity: Option<String>, today: Option<(String, Color)>) -> Row<'a, Message> {
    let mut content = row![text(venue).size(12).color(venue_color)].spacing(7).align_y(Alignment::Center);
    let strong = weight(zentra_chart::TABULAR, SEMIBOLD);
    if let Some(equity) = equity {
        content = content.push(text(equity).size(12).font(strong));
    }
    if let Some((day, color)) = today {
        content = content.push(text(day).size(12).font(strong).color(color));
    }
    content
}
