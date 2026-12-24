//! The Agents button at the foot of the left toolbar and its popover: the connect command,
//! Copy, Reset token and the last calls.

use iced::widget::{Column, Space, column, container, row, scrollable, text};
use iced::{Element, Length};
use zentra_chart::{ChartPalette, MONO};

use crate::icons::button::button;
use crate::i18n::msg;
use crate::icons::controls;
use crate::icons::glyphs::{self, glyph};
use crate::state::agent_app::AgentMsg;
use crate::state::{App, Message};

fn send(m: AgentMsg) -> Message {
    Message::Agent(m)
}

pub fn chip<'a>(app: &'a App, p: ChartPalette) -> Element<'a, Message> {
    let ui = &app.agent;
    let ink = if ui.lit() { p.bull } else { p.text_muted };
    let trigger = button(container(glyph(&glyphs::AGENT, 18.0, ink)).center(Length::Fill))
        .width(32)
        .height(30)
        .padding(0)
        .style(crate::theme::selected_button(p, ui.popover))
        .on_press(send(AgentMsg::Popover(!ui.popover)));
    let trigger = controls::tip(trigger, msg("toolbar.agents", "Agents"), iced::widget::tooltip::Position::Right, p);
    controls::popover(trigger, ui.popover.then(|| panel(app, p)), send(AgentMsg::Popover(false)))
}

fn panel<'a>(app: &'a App, p: ChartPalette) -> Element<'a, Message> {
    let ui = &app.agent;
    let command = container(text(ui.command()).size(11).font(MONO).wrapping(text::Wrapping::Glyph))
        .padding(6)
        .width(Length::Fill)
        .style(move |_| container::Style { background: Some(p.bg.into()), ..Default::default() });
    let zone = app.journal_zone();
    let calls = ui.calls.iter().rev().fold(Column::new().spacing(2), |list, (name, at)| {
        let second = (at + zone(*at)).div_euclid(1000).rem_euclid(86_400);
        let time = format!("{:02}:{:02}:{:02}", second / 3600, second / 60 % 60, second % 60);
        list.push(row![text(name.as_str()).size(12).color(p.text_muted), Space::new().width(Length::Fill), text(time).size(12).color(p.text_muted)])
    });
    let body = column![
        text(msg("agent.note", "Agents can read charts and edit scripts and indicators. They cannot trade.")).size(12),
        command,
        row![
            controls::outline_button(msg("agent.copy", "Copy"), Some(send(AgentMsg::Copy)), p),
            controls::outline_button(msg("agent.reset", "Reset token"), Some(send(AgentMsg::ResetToken)), p),
        ]
        .spacing(8),
        container(scrollable(calls).direction(controls::scrollbar()).style(controls::scroll_style(p))).max_height(180),
    ]
    .spacing(8);
    container(body).width(380).padding(12).style(controls::popup(p, p.border, 6.0)).into()
}
