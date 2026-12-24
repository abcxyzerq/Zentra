//! Left toolbar, floating toolbar, levels and text editors, Object Tree.

use iced::keyboard::{self, key::Named};
use iced::widget::text_editor::{self, Binding, KeyPress};
use iced::widget::{Space, container, mouse_area, opaque, stack, text};
use iced::{Element, Length};
use zentra_drawings::{Group, Tool};

use crate::i18n::msg;
use crate::state::drawing_app::{DrawingMsg as M, EDITOR_ID, rail_key};
use crate::state::{App, Message};

#[path = "drawing_bar.rs"]
pub mod drawing_bar;
#[path = "drawing_dialog.rs"]
pub mod drawing_dialog;

/// A button of the left toolbar and the tools behind it.
#[derive(Clone, Copy)]
pub struct RailGroup {
    /// The group the open list and the last used tool are kept under.
    pub key: Group,
    pub first: &'static str,
}

impl RailGroup {
    /// Whether `t` is listed under this button.
    pub fn has(&self, t: &Tool) -> bool {
        rail_key(t) == self.key
    }

    pub fn name(&self) -> &'static str {
        group_name(self.key)
    }
}

const fn rail(key: Group, first: &'static str) -> RailGroup {
    RailGroup { key, first }
}

pub const GROUPS: [RailGroup; 7] = [
    rail(Group::Lines, "trendline"),
    rail(Group::Fibonacci, "fib-retracement"),
    rail(Group::Patterns, "xabcd"),
    rail(Group::Trading, "position"),
    rail(Group::Shapes, "brush"),
    rail(Group::Annotations, "text"),
    rail(Group::Icons, "flag-mark"),
];

fn group_name(group: Group) -> &'static str {
    match group {
        Group::Lines | Group::Channels | Group::Pitchforks => msg("drawing.group.lines", "Lines"),
        Group::Fibonacci | Group::PriceAction | Group::Gann | Group::Geometry => msg("drawing.group.fibonacci", "Fibonacci"),
        Group::Patterns | Group::Elliott | Group::Harmonics => msg("drawing.group.patterns", "Patterns"),
        Group::Brushes | Group::Arrows | Group::Shapes => msg("drawing.group.shapes", "Shapes"),
        Group::Annotations => msg("drawing.group.text", "Text"),
        Group::Trading | Group::Volume => msg("drawing.group.measurements", "Measurements"),
        Group::Icons => msg("drawing.group.icons", "Icons"),
    }
}

pub fn send(m: M) -> Message {
    Message::Drawing(m)
}


fn editor_keys(press: KeyPress, content: &text_editor::Content) -> Option<Binding<Message>> {
    match press.key.as_ref() {
        keyboard::Key::Named(Named::Escape) => Some(Binding::Custom(send(M::TextCancel))),
        keyboard::Key::Named(Named::Enter) if press.modifiers.control() => Some(Binding::Custom(send(M::TextSave))),
        _ => crate::icons::controls::editor_keys(press, content),
    }
}

/// Where the magnet's button starts, under the seven groups, the ruler and the eraser.
const MAGNET_TOP: f32 = 365.0;

/// The open list of a rail button, over every chart of the window.
pub fn tool_list(app: &App) -> Option<Element<'_, Message>> {
    if app.drawing_ui.open_magnet {
        let outside = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(send(M::OpenMagnet));
        return Some(stack![opaque(outside), iced::widget::pin(crate::ui::menus::magnet_list(app, app.view_state.ui)).x(3.0).y(MAGNET_TOP)].width(Length::Fill).height(Length::Fill).into());
    }
    let group = app.drawing_ui.open_group?;
    let index = GROUPS.iter().position(|g| g.key == group).unwrap_or(0);
    Some(
        iced::widget::responsive(move |size| {
            // A click anywhere else closes the list.
            let outside = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(send(M::OpenGroup(group)));
            // Beside its button; a list longer than the space below scrolls.
            let button = 50.0 + index as f32 * 34.0;
            let (list, _) = crate::ui::menus::flyout(app, group, (size.height - button - 8.0).max(120.0), app.view_state.ui);
            stack![opaque(outside), iced::widget::pin(list).x(3.0).y(button)].width(Length::Fill).height(Length::Fill).into()
        })
        .into(),
    )
}

/// The words of a text or a callout, typed where the chart shows them.
pub fn text_box(app: &App) -> Option<Element<'_, Message>> {
    let (request, content) = app.drawing_ui.editor.as_ref()?;
    let drawings = &app.view_state.drawings;
    let d = drawings.manager.get(&request.id)?;
    let palette = app.view_state.palette;
    let empty = msg("drawing.inlineEditor.placeholder", "Enter Text");
    let chart = zentra_chart::drawing_chart(&app.engine, &app.chart_geometry());
    let area = drawings.typing_area(&chart, d, empty)?;
    let size = d.style.font_size.unwrap_or(14.0).clamp(6.0, 60.0) as f32;
    let color = |code: &Option<String>, or: iced::Color| code.as_deref().map_or(or, |c| zentra_chart::parse_hex_color(c, or));
    let (x, y, w, h) = (area.x.round() as f32, area.y.round() as f32, area.w.ceil() as f32, area.h.round() as f32);
    let plate = zentra_drawings::tools::on_plate(&d.tool);
    let label = !plate && d.tool != "text";
    // The frame of a text stands 5 and 3 px off its letters, with room for the caret.
    let (x, y, w, h) = if plate { (x, y, w, h) } else { (x - 5.0, y - 3.0, w + 18.0, h + 6.0) };
    let (padding, line, edge, radius) = if plate {
        let round = if d.tool == "comment" { h / 2.0 } else { 5.0 };
        // A callout's box is counted at a little less a line.
        let line = if d.tool == "callout" { 1.21 } else { 1.4 };
        (if d.tool == "note" { [5, 8] } else { [6, 9] }, (size * line).round(), color(&d.style.color, palette.text_muted), round)
    } else { ([3, 5], (size * 1.4).round(), palette.text_muted.scale_alpha(0.3), 4.0) };
    let back = if plate { color(&d.style.fill_color, palette.bg) } else { iced::Color::TRANSPARENT };
    let ink = color(&d.style.text_color, palette.text_muted);
    let font = iced::Font {
        weight: if d.style.bold == Some(true) { iced::font::Weight::Bold } else { iced::font::Weight::Normal },
        style: if d.style.italic == Some(true) { iced::font::Style::Italic } else { iced::font::Style::Normal },
        ..iced::Font::with_name("Zentra Sans")
    };
    let editor = text_editor::TextEditor::new(content)
        .id(EDITOR_ID)
        .placeholder(empty)
        .on_action(|a| send(M::TextAction(a)))
        .key_binding(|press| editor_keys(press, content))
        .font(font)
        .size(size)
        .line_height(iced::Pixels(line))
        .wrapping(text::Wrapping::None)
        .padding(padding)
        .width(w)
        .height(h)
        .style(move |_, _| text_editor::Style {
            background: back.into(),
            border: iced::Border { color: edge, width: 1.0, radius: radius.into() },
            placeholder: ink.scale_alpha(0.5),
            value: ink,
            selection: palette.text_muted.scale_alpha(0.25),
        });
    // The colour under a see-through callout is the chart's.
    let under = container(editor).style(move |_| container::Style {
        background: (plate || label).then(|| palette.bg.into()),
        border: iced::Border { radius: radius.into(), ..Default::default() },
        ..Default::default()
    });
    Some(iced::widget::pin(under).x(x).y(y).into())
}
