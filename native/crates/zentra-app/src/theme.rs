//! The shared controls. Every colour comes from [`ChartPalette`].

use iced::font::Weight;
use iced::theme::Palette;
use iced::widget::container;
use crate::icons::button;
use iced::{Background, Border, Color, Element, Length, Shadow, Theme, Vector};
use zentra_chart::ChartPalette;

pub const MEDIUM: Weight = Weight::Medium;
pub const SEMIBOLD: Weight = Weight::Semibold;
pub const BOLD: Weight = Weight::Bold;
/// The corner of every control, panel and menu.
pub const RADIUS: f32 = 6.0;

/// Builds the application-wide `iced::Theme` matching `ChartPalette`.
pub fn zentra_theme(p: ChartPalette, is_dark: bool) -> Theme {
    let palette = Palette {
        background: p.bg,
        text: p.text,
        primary: p.accent,
        success: p.bull,
        warning: p.warning,
        danger: p.bear,
    };
    let name = if is_dark { "Zentra Dark" } else { "Zentra Light" };
    Theme::custom(name.to_string(), palette)
}

fn border(color: Color, width: f32, radius: f32) -> Border {
    Border { color, width, radius: radius.into() }
}

/// What Halo lays over the smoke, under the charts, the toolbar and the panels.
pub fn veil(p: ChartPalette) -> Color {
    if zentra_chart::ink_on(p.bg) == Color::WHITE { Color::from_rgba8(3, 3, 4, 0.66) } else { Color::from_rgba8(255, 255, 255, 0.86) }
}

/// The veil as one sheet; the regions on it paint nothing. Other styles have no sheet,
/// nor has a picture taken of a chart, which is `plain`.
pub fn sheet(p: ChartPalette, corners: iced::border::Radius, plain: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| match p.halo && !plain {
        true => container::Style { background: Some(veil(p).into()), border: Border { radius: corners, ..Default::default() }, ..Default::default() },
        false => container::Style::default(),
    }
}

/// A region of the frame: header, order bar.
pub fn chrome(p: ChartPalette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(p.over(p.surface).into()),
        text_color: Some(p.text),
        ..Default::default()
    }
}

/// The one pixel line where two regions meet.
pub fn rule<'a, Message: 'a>(p: ChartPalette) -> Element<'a, Message> {
    container(iced::widget::Space::new().width(Length::Fill).height(1))
        .style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() })
        .into()
}

/// Menus, dialogs, tooltips and toasts.
pub fn elevated_container(p: ChartPalette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(p.elevated.into()),
        border: border(p.border, 1.0, RADIUS),
        shadow: Shadow { color: p.shadow, offset: Vector::new(0.0, 6.0), blur_radius: 20.0 },
        text_color: Some(p.text),
        snap: true,
    }
}

fn flat(fill: Option<Color>, ink: Color, edge: Border) -> button::Style {
    button::Style { background: fill.map(Background::Color), text_color: ink, border: edge, shadow: Shadow::default(), snap: true }
}

/// A button's looks: at rest, under the pointer, pressed and disabled.
fn states(
    p: ChartPalette,
    chosen: Option<Color>,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let fill = match status {
            button::Status::Hovered => Some(chosen.unwrap_or(Color { a: 0.07, ..p.bright })),
            button::Status::Pressed => Some(chosen.unwrap_or(Color { a: 0.12, ..p.bright })),
            _ => chosen,
        };
        let ink = if status == button::Status::Disabled { ink.scale_alpha(0.45) } else { ink };
        flat(fill, ink, border(Color::TRANSPARENT, 0.0, RADIUS))
    }
}

/// A button with no face until the pointer is on it.
pub fn ghost_button(p: ChartPalette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    states(p, active.then_some(Color { a: 0.1, ..p.bright }), p.text)
}

/// An armed tool or an open panel.
pub fn selected_button(p: ChartPalette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    states(p, active.then_some(p.selected), p.text)
}

pub fn menu_item(p: ChartPalette, chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    states(p, chosen.then_some(p.selected), if chosen { p.accent_text } else { p.text })
}

/// One of a set of small choices.
pub fn chip_button(p: ChartPalette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    states(p, active.then_some(Color { a: 0.1, ..p.bright }), if active { p.bright } else { p.text_muted })
}

pub fn list_row_button(p: ChartPalette, selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    menu_item(p, selected)
}

pub fn status_pill(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Color { a: 0.14, ..color }.into()),
        border: border(Color { a: 0.45, ..color }, 1.0, RADIUS),
        text_color: Some(color),
        ..Default::default()
    }
}
