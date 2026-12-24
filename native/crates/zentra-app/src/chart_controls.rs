//! The buttons that come out on the chart under the pointer: zoom and reset at the bottom, the
//! way back to the newest bar, the panes' own and the price axis's.

use iced::widget::{Stack, container, mouse_area, pin, row, text, tooltip};
use iced::{Color, Element, Length};
use zentra_chart::{ChartPalette, TIME_AXIS_HEIGHT, with_alpha};
use zentra_core::PriceScaleMode;

use super::legend::{geometry, hold};
use crate::icons::button::{self, button};
use crate::i18n::msg;
use crate::icons::controls::{face, semibold, tip};
use crate::icons::glyphs::{self, Shape, glyph};
use crate::state::chart_acts::{ChartAct, PaneAct};
use crate::state::{App, Cell, ChartKey, Message};

/// The ground of the buttons, on any chart colour, and their ink.
const GROUND: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.65 };
const INK: Color = Color { r: 0.608, g: 0.608, b: 0.608, a: 1.0 };
/// How near the middle of the bottom edge the pointer brings the zoom buttons out.
const NEAR: (f32, f32) = (130.0, 116.0);

fn square<'a>(shape: &'static Shape, label: &'static str, message: Option<Message>, p: ChartPalette) -> Element<'a, Message> {
    lit(shape, label, message, false, p)
}

fn lit<'a>(shape: &'static Shape, label: &'static str, message: Option<Message>, on: bool, p: ChartPalette) -> Element<'a, Message> {
    let ink = match (on, message.is_some()) {
        (true, _) => p.accent_text,
        (_, true) => INK,
        _ => with_alpha(INK, 0.3),
    };
    let button = button(container(glyph(shape, 14.0, ink)).center(Length::Fill)).width(20).height(20).padding(0);
    let hover = ChartPalette { bright: Color::WHITE, ..p };
    tip(button.style(face(hover, on.then_some(p.selected), ink, Color::TRANSPARENT, 4.0)).on_press_maybe(message), label, tooltip::Position::Top, p)
}

fn group<'a>(buttons: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    container(row(buttons).spacing(2)).padding(2).style(|_| container::Style {
        background: Some(GROUND.into()),
        border: iced::Border { radius: 6.0.into(), ..Default::default() },
        ..Default::default()
    }).into()
}

fn width(buttons: usize) -> f32 {
    buttons as f32 * 22.0 + 2.0
}

pub fn layers<'a>(mut out: Stack<'a, Message>, app: &'a App, cell: &'a Cell, key: &ChartKey, many: bool) -> Stack<'a, Message> {
    let (view, p) = (&cell.view_state, cell.view_state.ui);
    let geom = geometry(cell);
    let act = |a: ChartAct| Message::OnChart(key.clone(), a);
    let held = |name: &str| app.legend_hover.as_ref().is_some_and(|h| h.0 == *key && h.1 == name);
    let cross = Some(&view.crosshair).filter(|c| c.visible);
    let right = geom.plot_x + geom.plot_width;
    let mut put = |content: Element<'a, Message>, name: &str, x: f32, y: f32| {
        let layer = pin(hold(content, key, name)).x(x).y(y).width(Length::Fill).height(Length::Fill);
        out = std::mem::replace(&mut out, Stack::new()).push(layer);
    };

    let middle = geom.plot_x + geom.plot_width / 2.0;
    let low = |c: &&zentra_chart::CrosshairState| c.y > geom.plot_height - NEAR.1;
    if held("zoom") || cross.filter(low).is_some_and(|c| (c.x - middle).abs() < NEAR.0) {
        let mut all = Vec::new();
        if many && app.doc.tab(&key.0).is_some_and(|t| t.workspace.maximized().is_none()) {
            // Pressed, not clicked: dragging it onto another chart swaps the two.
            let grip = container(glyph(&glyphs::GRIP, 14.0, INK)).center(20);
            let grab = Message::Swap(crate::state::swap::SwapMsg::Grab(key.clone()));
            all.push(mouse_area(grip).interaction(iced::mouse::Interaction::Grab).on_press(grab).into());
        }
        all.push(square(&glyphs::MINUS, msg("controls.zoom_out", "Zoom out"), Some(act(ChartAct::Zoom(false))), p));
        all.push(square(&glyphs::PLUS, msg("controls.zoom_in", "Zoom in"), Some(act(ChartAct::Zoom(true))), p));
        if many {
            all.push(square(&glyphs::COVER, msg("controls.maximize_chart", "Maximize chart"), Some(Message::ToggleMaximize(key.clone())), p));
        }
        all.push(square(&glyphs::RESET, msg("controls.reset", "Reset chart"), Some(act(ChartAct::Reset)), p));
        let wide = width(all.len());
        put(group(all), "zoom", middle - wide / 2.0, geom.plot_height - 36.0);
    }

    if cell.behind() && (held("latest") || cross.is_some_and(|c| c.x > right - NEAR.0 && low(&c))) {
        let q = view.on_chart();
        let face = container(glyph(&glyphs::LATEST, 14.0, q.text)).center(Length::Fill);
        let back = button(face).width(26).height(26).padding(0).style(move |_, status| button::Style {
            background: Some(with_alpha(q.bg, if status == button::Status::Active { 0.5 } else { 0.9 }).into()),
            border: iced::Border { color: q.border, width: 1.0, radius: 5.0.into() },
            ..Default::default()
        });
        let label = msg("controls.latest", "Scroll to most recent bar");
        put(tip(back.on_press(act(ChartAct::Latest)), label, tooltip::Position::Top, p), "latest", right - 38.0, geom.plot_height - 40.0);
    }

    let last = geom.panes.len() - 1;
    let full = cell.engine.panes.maximized();
    for (i, pane) in geom.panes.iter().enumerate().filter(|(_, pane)| last > 0 && pane.top >= 0.0) {
        let name = format!("pane:{}", pane.id);
        let ask = |a: PaneAct| Some(act(ChartAct::Pane(pane.id.clone(), a)));
        if cell.engine.panes.is_collapsed(&pane.id) {
            put(group(vec![square(&glyphs::EXPAND, msg("controls.expand", "Expand panel"), ask(PaneAct::Collapse), p)]), &name, right - 53.0, pane.top + 2.0);
            continue;
        }
        let maximized = full == Some(pane.id.as_str());
        if !(maximized || held(&name) || cross.is_some_and(|c| c.pane_id == pane.id)) {
            continue;
        }
        let mut all = Vec::new();
        if pane.id != "main" && full.is_none() {
            all.push(square(&glyphs::UP, msg("controls.move_up", "Move panel up"), ask(PaneAct::Up).filter(|_| i > 0), p));
            all.push(square(&glyphs::CHEVRON, msg("controls.move_down", "Move panel down"), ask(PaneAct::Down).filter(|_| i < last), p));
            all.push(square(&glyphs::COLLAPSE_PANE, msg("controls.collapse", "Collapse panel"), ask(PaneAct::Collapse), p));
        }
        let (shape, label) = match maximized {
            true => (&glyphs::DOCK, msg("controls.restore", "Restore panel")),
            false => (&glyphs::COVER, msg("controls.maximize", "Maximize panel")),
        };
        all.push(lit(shape, label, ask(PaneAct::Maximize), maximized, p));
        let wide = width(all.len());
        // Clear of the chart's bar, whose menus open there.
        put(group(all), &name, right - 6.0 - wide, pane.top + if pane.top == 0.0 { 5.0 } else { 2.0 });
    }

    if (view.axis_hover || held("axis"))
        && let Some(main) = geom.pane_by_id("main").filter(|m| m.top >= 0.0)
    {
        let q = view.on_chart();
        let auto = cell.engine.price_scales.get("main").is_none_or(|s| s.auto_scale);
        let log = cell.engine.options.price_scale_mode == PriceScaleMode::Logarithmic;
        let letter = |label: &'static str, name: &'static str, on: bool, message: Message| {
            let ink = if on { p.accent_text } else { q.text };
            let button = button(container(text(label).size(10).font(semibold()).color(ink)).center(Length::Fill)).width(18).height(18).padding(0);
            tip(button.style(face(q, on.then_some(p.selected), ink, Color::TRANSPARENT, 6.0)).on_press(message), name, tooltip::Position::Top, p)
        };
        let pair = row![
            letter("A", msg("axis.auto", "Auto (fit the visible bars)"), auto, Message::ToggleAutoScale),
            letter("L", msg("controls.log", "Logarithmic scale"), log, act(ChartAct::Log)),
        ]
        .spacing(4);
        let ground = container(pair).center(Length::Fill).width(geom.price_axis_width - 1.0).height(32);
        let ground = ground.style(move |_| container::Style { background: Some(q.bg.into()), ..Default::default() });
        put(ground.into(), "axis", geom.price_axis_x + 1.0, (main.top + main.height - 32.0).min(geom.height - TIME_AXIS_HEIGHT - 32.0));
    }
    out
}
