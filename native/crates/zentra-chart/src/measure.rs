//! Text measured as it is laid out, for labels drawn on a canvas.

/// How wide `label` is when written on one line.
pub fn text_width(label: &str, size: f32) -> f32 {
    width_in(label, size, crate::TABULAR)
}

/// How wide `label` is when written on one line in `font`.
pub fn width_in(label: &str, size: f32, font: iced::Font) -> f32 {
    use iced::advanced::text::{Paragraph as _, Text};
    let paragraph = iced::advanced::graphics::text::Paragraph::with_text(Text {
        content: label,
        bounds: iced::Size::INFINITE,
        size: size.into(),
        line_height: Default::default(),
        font,
        align_x: Default::default(),
        align_y: iced::alignment::Vertical::Top,
        shaping: iced::widget::text::Shaping::Advanced,
        wrapping: iced::widget::text::Wrapping::None,
    });
    paragraph.min_width()
}

/// `label`, cut with an ellipsis to fit `most` pixels.
pub fn fit(label: &str, size: f32, most: f32) -> String {
    if text_width(label, size) <= most {
        return label.to_string();
    }
    let mut cut: String = label.to_string();
    while !cut.is_empty() && text_width(&format!("{cut}..."), size) > most {
        cut.pop();
    }
    format!("{}...", cut.trim_end())
}

/// How wide `label` is when written on one line in the semibold weight.
pub fn text_width_semibold(label: &str, size: f32) -> f32 {
    width_in(label, size, crate::weight(crate::TABULAR, iced::font::Weight::Semibold))
}

pub fn text_width_bold(label: &str, size: f32) -> f32 {
    width_in(label, size, crate::weight(crate::TABULAR, iced::font::Weight::Bold))
}
