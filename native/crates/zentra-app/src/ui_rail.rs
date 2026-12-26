//! The left toolbar: drawing tools above, the panels and settings below.

use iced::widget::{Column, Space, column, container, row, tooltip};
use iced::{Alignment, Color, Element, Length, Padding};
use zentra_chart::ChartPalette;
use zentra_drawings::{Magnet, Mode, tool};

use crate::icons::button::{self, button};
use crate::drawing_view::{GROUPS, send};
use crate::icons::glyphs::{self, Shape};
use crate::icons::controls;
use crate::i18n::msg;
use crate::state::dialogs::DialogMsg;
use crate::state::drawing_app::DrawingMsg as M;
use crate::state::{App, Cell, Message, RightPanel};
use crate::theme::{chrome, rule, selected_button, sheet};

pub const WIDTH: f32 = 44.0;
/// The rail is an odd number of pixels wide: its buttons stand on whole ones, left of the middle.
const HALF: Padding = Padding { right: 1.0, ..Padding::ZERO };

fn tip<'a>(content: impl Into<Element<'a, Message>>, label: &'a str, p: ChartPalette) -> Element<'a, Message> {
    controls::tip(content, label, tooltip::Position::Right, p)
}

/// The face of a square of the rail: the accent on a wash of it while on.
fn square(p: ChartPalette, active: bool, panel: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut s = selected_button(p, active)(theme, status);
        if active {
            s.background = Some(if panel { p.bright.scale_alpha(0.06) } else { p.accent.scale_alpha(0.16) }.into());
        }
        s
    }
}

/// One square of the rail; `side` is the button, `icon` the drawing in it.
#[allow(clippy::too_many_arguments)]
fn item<'a>(shape: &'static Shape, side: f32, icon: f32, ink: Color, label: &'a str, active: bool, message: Option<Message>, p: ChartPalette) -> Element<'a, Message> {
    let color = match (active, message.is_some()) {
        // A panel's button is only brighter while its panel is open.
        (true, _) => if side > 30.0 { p.bright } else { p.accent },
        (false, true) => ink,
        _ => ink.scale_alpha(0.5),
    };
    let height = if side > 28.0 { 30.0 } else { side };
    tip(button(container(glyphs::thin(shape, icon, color)).center(Length::Fill)).width(side).height(height).padding(0).style(square(p, active, side > 30.0)).on_press_maybe(message), label, p)
}

/// A square whose list opens by a chevron beside it, which shows while the pointer is on the row.
fn listed<'a>(icon: Element<'a, Message>, label: &'a str, active: bool, open: bool, press: Message, list: Message, p: ChartPalette) -> Element<'a, Message> {
    let side = button(container(icon).center(Length::Fill)).width(28).height(28).padding(0).style(square(p, active, false)).on_press(press);
    let row = container(side).center_x(WIDTH - 1.0).center_y(30).padding(HALF);
    let arrow = button(container(glyphs::glyph(&glyphs::RIGHT, 11.0, p.text)).center(Length::Fill))
        .width(11)
        .height(28)
        .padding(0)
        .style(controls::face(p, open.then_some(p.bright.scale_alpha(0.1)), p.text, Color::TRANSPARENT, 6.0))
        .on_press(list);
    let arrow = container(arrow).padding(Padding { right: 1.0, ..Padding::ZERO }).align_right(Length::Fill).center_y(Length::Fill);
    let both: Element<'a, Message> = if open { iced::widget::stack![row, arrow].into() } else { iced::widget::hover(row, arrow) };
    container(tip(both, label, p)).height(34).into()
}

fn separator<'a>(height: f32, p: ChartPalette) -> Element<'a, Message> {
    container(container(rule(p)).width(24)).width(Length::Fill).center_x(Length::Fill).center_y(height).into()
}

pub fn rail<'a>(app: &'a App, cell: &'a Cell) -> Element<'a, Message> {
    let p = cell.view_state.ui;
    let manager = &cell.view_state.drawings.manager;
    let current = manager.tool();
    let mode = cell.view_state.drawings.mode();

    let mut top = Column::new().align_x(Alignment::Center);
    // Disarming returns to the cursor.
    top = top.push(item(&glyphs::CURSOR, 28.0, 24.0, p.text, msg("drawing.cursor", "Cursor"), current.is_none() && mode == Mode::Pointer, current.map(|t| send(M::Tool(t))).or((mode != Mode::Pointer).then(|| send(M::Mode(mode)))), p));
    top = top.push(separator(14.0, p));
    for group in GROUPS {
        let shown = app.drawing_ui.last_tool.get(&(group.key as u8)).copied().unwrap_or(group.first);
        let active = current.and_then(tool).is_some_and(|t| group.has(t));
        let color = if active { p.accent } else { p.text };
        let label = tool(shown).map_or(group.name(), crate::state::wheel_app::tool_label);
        let icon = crate::icons::tool_icon(shown, 24.0, color);
        top = top.push(listed(icon, label, active, app.drawing_ui.open_group == Some(group.key), send(M::Tool(shown)), send(M::OpenGroup(group.key)), p));
    }
    top = top.push(separator(7.0, p));

    let magnet_label = match manager.settings.magnet {
        Magnet::Off => msg("drawing.magnet.off", "Magnet: off"),
        Magnet::Weak => msg("drawing.magnet.weak", "Magnet: weak"),
        Magnet::Strong => msg("drawing.magnet.strong", "Magnet: strong"),
    };
    let off = |on: bool| if on { p.text } else { p.text.scale_alpha(0.5) };
    let magnet = manager.settings.magnet != Magnet::Off;
    let keep = manager.settings.keep_drawing;
    let slot = |content: Element<'a, Message>| -> Element<'a, Message> { container(content).height(34).center_y(34).into() };
    top = top
        .push(slot(item(&glyphs::RULER, 28.0, 24.0, p.text, msg("drawing.measure", "Measure"), mode == Mode::Measure, Some(send(M::Mode(Mode::Measure))), p)))
        .push(slot(item(&glyphs::ERASER, 28.0, 24.0, p.text, msg("drawing.erase", "Eraser (click or drag to delete)"), mode == Mode::Eraser, Some(send(M::Mode(Mode::Eraser))), p)))
        .push(listed(glyphs::thin(&glyphs::MAGNET, 24.0, if magnet { p.accent } else { off(false) }), magnet_label, magnet, app.drawing_ui.open_magnet, send(M::ToggleMagnet), send(M::OpenMagnet), p))
        .push(slot(item(&glyphs::KEEP, 28.0, 24.0, off(keep), msg("drawing.keep", "Keep drawing"), keep, Some(send(M::ToggleKeep)), p)))
        .push(slot(item(&glyphs::SYNC, 28.0, 24.0, off(app.sync_drawings()), msg("drawing.sync", "Share drawings between all charts"), app.sync_drawings(), Some(Message::ToggleDrawingSync), p)));
    let panel = |shape: &'static Shape, label: &'static str, which: RightPanel| {
        item(shape, 32.0, 18.0, p.text_muted, label, app.right_panel == which, Some(Message::ToggleRightPanel(which)), p)
    };
    let replaying = app.doc.tab(&app.active.0).is_some_and(|t| t.replay.is_some());
    let mut bottom = column![].align_x(Alignment::Center);
    if app.platform.trades() {
        bottom = bottom.push(panel(&glyphs::TRADE, msg("toolbar.trade", "Trade"), RightPanel::Trade));
    }
    // The demo account only follows a replay.
    if replaying {
        bottom = bottom.push(panel(&glyphs::ACCOUNT, msg("account.title", "Account"), RightPanel::Account));
    }
    for button in [
        panel(&glyphs::BACKTEST, msg("toolbar.backtest", "Backtest"), RightPanel::Backtest),
        panel(&glyphs::SCRIPT, msg("toolbar.script", "Script"), RightPanel::Script),
        panel(&glyphs::JOURNAL, msg("toolbar.journal", "Journal"), RightPanel::Journal),
        panel(&glyphs::STRATEGIES, msg("toolbar.strategies", "Strategies"), RightPanel::Strategies),
        // Only while agents are allowed.
        if app.agent.enabled { super::agent_view::chip(app, p) } else { Space::new().into() },
        item(&glyphs::SETTINGS, 32.0, 18.0, p.text_muted, msg("toolbar.settings", "Settings"), false, Some(Message::Dialog(DialogMsg::OpenChart)), p),
        item(&glyphs::COLLAPSE, 32.0, 18.0, p.text_muted, msg("toolbar.collapse", "Collapse toolbar"), false, Some(Message::ToggleRail), p),
    ] {
        bottom = bottom.push(button);
    }

    let body = column![
        container(top).width(Length::Fill).center_x(Length::Fill).height(Length::Fill).padding(Padding { top: 7.0, ..HALF }),
        rule(p),
        container(bottom).width(Length::Fill).center_x(Length::Fill).padding(Padding { top: 4.0, bottom: 4.0, ..HALF }),
    ];
    let page = move |t: &iced::Theme| match p.halo {
        true => iced::widget::container::Style { text_color: Some(p.text), ..sheet(p, iced::border::left(8.0), false)(t) },
        false => iced::widget::container::Style { background: Some(p.bg.into()), ..chrome(p)(t) },
    };
    let edge = container(Space::new().width(1).height(Length::Fill)).style(move |_| iced::widget::container::Style {
        background: Some(p.border.into()),
        ..Default::default()
    });
    row![container(body).width(WIDTH - 1.0).height(Length::Fill).style(page), edge].into()
}

/// The strip that brings a collapsed toolbar back.
pub fn collapsed<'a>(p: ChartPalette) -> Element<'a, Message> {
    let open = button(container(glyphs::thin(&glyphs::UNFOLD, 18.0, p.text_muted)).center(Length::Fill)).width(14).height(30).padding(0).style(selected_button(p, false)).on_press(Message::ToggleRail);
    container(open).height(Length::Fill).align_y(Alignment::End).padding(Padding { bottom: 6.0, ..Padding::ZERO }).into()
}
