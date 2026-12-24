//! The message at the bottom right.

use iced::widget::{Space, column, container, row, text};
use iced::{Alignment, Color, Element, Length, Padding};
use zentra_chart::{ChartPalette, weight};

use crate::icons::button::button;
use crate::icons::glyphs::{self, glyph};
use crate::icons::controls;
use crate::state::Message;
use crate::theme::{MEDIUM, elevated_container, ghost_button};

/// An error or a notice, until it is dismissed, with at most one thing to do about it.
pub fn toast<'a>(message: &'a str, bad: bool, action: Option<(&'a str, Message)>, p: ChartPalette) -> Element<'a, Message> {
    let tone = if bad { p.down_text } else { p.up_text };
    let mark = container(glyph(if bad { &glyphs::CROSS } else { &glyphs::CHECK }, 14.0, p.surface)).width(22).height(22).center(22).style(
        move |_| container::Style {
            background: Some(tone.into()),
            border: iced::Border { radius: 11.0.into(), ..Default::default() },
            ..Default::default()
        },
    );
    let side = container(mark).width(44).height(Length::Fill).center_x(44).center_y(Length::Fill).style(|_| container::Style {
        background: Some(Color { a: 0.12, ..Color::BLACK }.into()),
        ..Default::default()
    });
    let mut words = column![text(message).size(14).font(weight(zentra_chart::TABULAR, MEDIUM)).color(p.bright)].spacing(6);
    if let Some((label, message)) = action {
        words = words.push(controls::outline_button(label, Some(message), p));
    }
    let body = container(words)
        .width(Length::Fill)
        .padding([8, 12]);
    let dismiss = button(container(glyph(&glyphs::CROSS, 14.0, p.text)).center(Length::Fill))
        .width(26)
        .height(26)
        .padding(0)
        .style(ghost_button(p, false))
        .on_press(Message::DismissError);
    // The strut keeps the usual height; a long message or an action makes the card taller.
    let card = container(row![side, Space::new().height(68), body, dismiss].height(Length::Shrink).align_y(Alignment::Center).padding(Padding { right: 8.0, ..Padding::ZERO }))
        .width(340)
        .padding(Padding { top: 1.0, left: 1.0, ..Padding::ZERO })
        .style(elevated_container(p));
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(Padding { right: 12.0, bottom: 34.0, ..Padding::ZERO })
        .into()
}
