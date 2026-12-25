//! The layouts form, and the quick wheel.

use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke, Text, path::Arc};
use iced::widget::{Column, Space, column, mouse_area, row, scrollable, text, text_input};
use iced::{Alignment, Color, Element, Length, Point, Radians, Rectangle, Renderer, Theme, mouse};
use zentra_chart::ChartPalette;
use zentra_workspace::wheel::{Mode, Open, R_CENTER, R_OUT, R_RING};

use crate::icons::button::button;
use crate::i18n::msg;
use crate::state::dialogs::{DialogMsg as D, LayoutDialog, Question};
use crate::state::wheel_app::WheelMsg;
use crate::state::import_app::{self, ImportDialog, ImportMsg};
use crate::state::old_data::Report;
use crate::state::Message;
use crate::theme::list_row_button;
use crate::ui::chip;

fn send(m: D) -> Message {
    Message::Dialog(m)
}

pub fn layouts<'a>(d: &'a LayoutDialog, p: ChartPalette) -> Element<'a, Message> {
    let mut list = Column::new().spacing(3);
    for preset in &d.library.presets {
        let name = preset.name.clone();
        list = list.push(
            row![
                button(text(preset.name.as_str()).size(12))
                    .width(Length::Fill)
                    .padding([4, 8])
                    .style(list_row_button(p, preset.name == d.name))
                    .on_press(send(D::LayoutLoad(name.clone()))),
                chip(msg("layouts.rename", "Rename"), d.renaming.as_ref() == Some(&name), Some(send(D::LayoutRename(name.clone()))), p),
                chip(msg("layouts.delete", "Delete"), false, Some(send(D::LayoutDelete(name))), p),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }
    if d.library.presets.is_empty() {
        list = list.push(text(msg("layouts.empty", "No saved layouts yet.")).size(12).color(p.text_muted));
    }
    let save = if d.renaming.is_some() { msg("layouts.rename", "Rename") } else { msg("layouts.save", "Save") };
    let mut out = column![
        row![
            text_input(msg("layouts.name", "Layout name"), &d.name)
                .on_input(|s| send(D::LayoutName(s)))
                .on_submit(send(D::LayoutSave))
                .size(12)
                .padding(5),
            chip(save, true, Some(send(D::LayoutSave)), p),
        ]
        .spacing(6),
        scrollable(list).height((d.library.presets.len().max(1) as f32 * 30.0).min(300.0)).direction(crate::icons::controls::scrollbar()).style(crate::icons::controls::scroll_style(p)),
    ]
    .spacing(10);
    if let Some(question) = &d.question {
        let ask = match question {
            Question::Replace(n) | Question::Rename(_, n) => format!("{} \"{n}\"?", msg("layouts.ask_replace", "Replace the saved layout")),
            Question::Delete(n) => format!("{} \"{n}\"?", msg("layouts.ask_delete", "Delete the saved layout")),
        };
        out = out.push(
            row![
                text(ask).size(12).width(Length::Fill),
                chip(msg("dialog.no", "No"), false, Some(send(D::Deny)), p),
                chip(msg("dialog.yes", "Yes"), true, Some(send(D::Confirm)), p),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    if let Some(error) = &d.error {
        out = out.push(text(error.clone()).size(12).color(p.bear));
    }
    mouse_area(out).into()
}

struct Ring<'a> {
    open: &'a Open,
    palette: ChartPalette,
}

/// Slice `i` of `n`, clockwise from the top, the first centred on it.
fn sector(center: Point, i: usize, n: usize) -> Path {
    let step = std::f32::consts::TAU / n as f32;
    let start = i as f32 * step - step / 2.0 - std::f32::consts::FRAC_PI_2;
    let end = start + step;
    Path::new(|b| {
        b.arc(Arc { center, radius: R_OUT, start_angle: Radians(start), end_angle: Radians(end) });
        b.line_to(Point::new(center.x + R_RING * end.cos(), center.y + R_RING * end.sin()));
        // Back along the inner edge.
        for k in (0..12).rev() {
            let a = start + step * k as f32 / 12.0;
            b.line_to(Point::new(center.x + R_RING * a.cos(), center.y + R_RING * a.sin()));
        }
        b.close();
    })
}

impl canvas::Program<Message> for Ring<'_> {
    type State = ();

    fn update(&self, _: &mut (), event: &canvas::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                let at = cursor.position_in(bounds)?;
                let message = match button {
                    mouse::Button::Left => WheelMsg::Click(at.x, at.y),
                    _ => WheelMsg::Close,
                };
                Some(canvas::Action::publish(Message::Wheel(message)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (p, o) = (self.palette, self.open);
        let center = Point::new(o.cx, o.cy);
        let n = o.items.len().max(1);
        let label = |content: String, position: Point, color: Color, size: f32| Text {
            content,
            position,
            color,
            size: size.into(),
            align_x: text::Alignment::Center,
            align_y: iced::alignment::Vertical::Center,
            ..Text::default()
        };
        for (i, item) in o.items.iter().enumerate() {
            let path = sector(center, i, n);
            let hot = o.hot == i as isize;
            let fill = if hot { Color { a: 0.95, ..p.accent } } else { Color { a: 0.96, ..p.elevated } };
            frame.fill(&path, fill);
            let edge = if item.current { p.accent } else { p.border };
            frame.stroke(&path, Stroke::default().with_color(edge).with_width(if item.current { 2.0 } else { 1.0 }));
            let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let r = (R_RING + R_OUT) / 2.0;
            let at = Point::new(center.x + r * a.cos(), center.y + r * a.sin());
            // Long names break in two lines inside their slice.
            let name = match item.label.split_once(' ') {
                Some((first, rest)) if item.label.len() > 11 => format!("{first}\n{rest}"),
                _ => item.label.clone(),
            };
            frame.fill_text(label(name, at, if hot { if p.halo { p.on_fill } else { Color::WHITE } } else { p.text }, 11.0));
        }
        frame.fill(&Path::circle(center, R_CENTER), Color { a: 0.97, ..p.surface });
        let (mode, other) = match o.mode {
            Mode::Tools => (msg("wheel.tools", "Tools"), msg("wheel.to_timeframes", "click: timeframes")),
            Mode::Timeframes => (msg("wheel.timeframes", "Timeframes"), msg("wheel.to_tools", "click: tools")),
        };
        frame.fill_text(label(mode.into(), Point::new(center.x, center.y - 8.0), p.text, 12.0));
        frame.fill_text(label(other.into(), Point::new(center.x, center.y + 10.0), p.text_muted, 9.0));
        vec![frame.into_geometry()]
    }
}

pub fn wheel<'a>(open: &'a Open, p: ChartPalette) -> Element<'a, Message> {
    Canvas::new(Ring { open, palette: p }).width(Length::Fill).height(Length::Fill).into()
}

pub fn import<'a>(d: &'a ImportDialog, p: ChartPalette) -> Element<'a, Message> {
    let words = |t: String| text(t).size(13).color(p.text);
    let button = |label: &'static str, m: ImportMsg| chip(label, true, Some(Message::Import(m)), p);
    let report = |r: &Report| -> Element<'a, Message> {
        let mut list = Column::new().spacing(2);
        list = list.push(words(format!(
            "{} {} · {} {} · {} {}",
            msg("import.charts", "Charts"),
            r.charts,
            msg("import.drawings", "Drawings"),
            r.drawings,
            msg("import.journal", "Journal"),
            if r.journal { msg("import.yes", "yes") } else { msg("import.no", "no") },
        )));
        let section = |mut list: Column<'a, Message>, title: &'static str, lines: Vec<String>| {
            if !lines.is_empty() {
                list = list.push(Space::new().height(6)).push(words(title.to_string()));
                for line in lines {
                    list = list.push(text(line).size(12).color(p.text_muted));
                }
            }
            list
        };
        list = section(list, msg("import.lost", "Without a place in this app:"), import_app::lines(r));
        list = section(list, msg("import.broken", "Damaged and not imported:"), r.broken.clone());
        list = section(list, msg("import.web", "Kept inside today's web view, which cannot be read:"), r.web.clone());
        if !r.lost.is_empty() || !r.broken.is_empty() {
            list = list.push(Space::new().height(6)).push(words(msg("import.kept", "Every old text is kept in old-data-kept.json, the list in import-report.json.").to_string()));
        }
        scrollable(list.width(Length::Fill)).height(360).direction(crate::icons::controls::scrollbar()).style(crate::icons::controls::scroll_style(p)).into()
    };
    match d {
        ImportDialog::Ask => column![
            words(msg("import.ask", "This replaces this app's charts, drawings, settings and journal with those of the old Zentra. A dated backup is made first. The old Zentra is not changed.").to_string()),
            row![button(msg("import.start", "Import"), ImportMsg::Confirm), button(msg("import.cancel", "Cancel"), ImportMsg::Close)].spacing(8),
        ]
        .spacing(12)
        .into(),
        ImportDialog::Ready(r) => column![
            words(msg("import.ready", "The import is ready and takes effect when Zentra starts again. Changes made until then are replaced.").to_string()),
            report(r),
            row![chip(msg("import.quit", "Close Zentra now"), true, Some(Message::Quit), p), button(msg("import.later", "Later"), ImportMsg::Close)].spacing(8),
        ]
        .spacing(12)
        .into(),
        ImportDialog::Done(r) => column![
            words(msg("import.done", "Your data from the old Zentra was imported.").to_string()),
            report(r),
            button(msg("import.ok", "OK"), ImportMsg::Close),
        ]
        .spacing(12)
        .into(),
        ImportDialog::Failed(e) => column![
            words(format!("{} {e}", msg("import.failed", "The import failed and nothing was changed:"))),
            button(msg("import.ok", "OK"), ImportMsg::Close),
        ]
        .spacing(12)
        .into(),
    }
}
