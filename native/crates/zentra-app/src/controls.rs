//! The shared controls: every menu, dialog and panel is built from these. Colours come from
//! [`ChartPalette`]; hover, pressed, focused, disabled and selected looks live here only.

use iced::keyboard::{Key, key::Named};
use iced::widget::text_editor::{Binding, Content, KeyPress, Motion, Status as EditorStatus};
use iced::widget::{Column, Space, column, container, mouse_area, opaque, row, slider, text, text_input, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Point, Shadow, Theme, Vector};
use zentra_chart::{ChartPalette, weight, with_alpha};

use crate::icons::button::{self, button};
use crate::icons::glyphs::{self, Shape, glyph};

pub const DIALOG_HEADER: f32 = 49.0;

// In the chart crate, where the app state can measure too.
pub use zentra_chart::{fit, text_width};

pub fn strong(w: iced::font::Weight) -> iced::Font {
    weight(zentra_chart::TABULAR, w)
}

/// A heading in capitals with `gap` more between its letters.
pub fn caption<'a, M: 'a>(name: &str, size: f32, font: iced::Font, color: Color, gap: f32) -> iced::widget::Row<'a, M> {
    let letters = name.to_uppercase().chars().map(|c| text(c.to_string()).size(size).font(font).color(color).into()).collect::<Vec<_>>();
    iced::widget::Row::with_children(letters).spacing(gap)
}

pub fn semibold() -> iced::Font {
    strong(iced::font::Weight::Semibold)
}

pub fn medium() -> iced::Font {
    strong(iced::font::Weight::Medium)
}

pub fn bold() -> iced::Font {
    strong(iced::font::Weight::Bold)
}

pub fn border(color: Color, width: f32, radius: f32) -> Border {
    Border { color, width, radius: radius.into() }
}

/// The face of a button that shows nothing until pointed at, `selected` or pressed.
pub fn face(
    p: ChartPalette,
    selected: Option<Color>,
    ink: Color,
    edge: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let fill = match status {
            button::Status::Hovered => Some(selected.unwrap_or(with_alpha(p.bright, 0.06))),
            button::Status::Pressed => Some(selected.unwrap_or(with_alpha(p.bright, 0.12))),
            _ => selected,
        };
        let ink = if status == button::Status::Disabled { ink.scale_alpha(0.4) } else { ink };
        button::Style {
            background: fill.map(Background::Color),
            text_color: ink,
            border: border(edge, if edge.a > 0.0 { 1.0 } else { 0.0 }, radius),
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// An icon on a square button.
pub fn icon_button<'a, M: Clone + 'a>(
    shape: &'static Shape,
    side: f32,
    size: f32,
    ink: Color,
    selected: bool,
    message: Option<M>,
    p: ChartPalette,
) -> Element<'a, M> {
    let ink = match (selected, message.is_some()) {
        (_, false) => ink.scale_alpha(0.35),
        (true, _) => p.accent_text,
        _ => ink,
    };
    button(container(glyph(shape, size, ink)).center(Length::Fill))
        .width(side)
        .height(side)
        .padding(0)
        .style(face(p, selected.then_some(p.selected), ink, Color::TRANSPARENT, 5.0))
        .on_press_maybe(message)
        .into()
}

/// A card of the Indicators dialog: its picture, or a script's glyph, with a badge on it, over the
/// name. The star and the buttons show on the card under the pointer; a set star stays.
#[allow(clippy::too_many_arguments)]
pub fn picker_card<'a, M: Clone + 'a>(
    name: String,
    picture: Option<iced::widget::image::Handle>,
    tag: Option<&'static str>,
    starred: bool,
    over: bool,
    star: M,
    actions: Vec<(&'static Shape, &'static str, M)>,
    press: M,
    hover: impl Fn(bool) -> M + 'a,
    p: ChartPalette,
) -> Element<'a, M> {
    let picture: Element<'a, M> = match picture {
        Some(picture) => iced::widget::image(picture).width(Length::Fill).height(Length::Fill).content_fit(iced::ContentFit::Cover).border_radius(5).into(),
        None => container(glyph(&glyphs::SCRIPT, 28.0, p.text_muted)).center(Length::Fill).into(),
    };
    // On a ground of their own: they lie over the picture.
    let ground = move |_: &Theme| container::Style { background: Some(p.elevated.into()), border: border(p.border, 1.0, 6.0), ..Default::default() };
    let mut tools = row![].spacing(4);
    if over {
        tools = actions.into_iter().fold(tools, |line, (shape, title, m)| line.push(container(tip(icon_button(shape, 24.0, 12.0, p.text_muted, false, Some(m), p), title, tooltip::Position::Bottom, p)).style(ground)));
    }
    if starred || over {
        let (shape, ink) = if starred { (&glyphs::STAR_FILLED, p.warning) } else { (&glyphs::STAR, p.text_muted) };
        tools = tools.push(container(icon_button(shape, 24.0, 12.0, ink, false, Some(star), p)).style(ground));
    }
    let mut top = iced::widget::stack![container(picture).padding(4), container(tools).align_right(Length::Fill).padding(8)].height(CARD_PICTURE);
    if let Some(tag) = tag {
        top = top.push(container(container(caption(tag, 9.0, bold(), p.accent, 0.54)).padding([3, 6]).style(ground)).padding(8));
    }
    // Room for a name of two lines.
    let foot = container(text(name).size(12).line_height(1.25).font(semibold()).color(p.bright)).center_y(CARD_NAME).width(Length::Fill).padding([0, 10]).clip(true);
    let edge = if over { p.strong } else { p.border };
    let body = button(column![top, foot]).width(Length::Fill).height(CARD_PICTURE + CARD_NAME + 2.0).padding(1).style(face(p, None, p.text, edge, 8.0)).on_press(press);
    mouse_area(body).on_enter(hover(true)).on_exit(hover(false)).into()
}

const CARD_PICTURE: f32 = 110.0;
const CARD_NAME: f32 = 38.0;

/// The cards of the Indicators dialog, three in a row, clear of the scroll bar.
pub fn cards<'a, M: 'a>(all: impl IntoIterator<Item = Element<'a, M>>) -> Element<'a, M> {
    let grid = iced::widget::grid(all).columns(3).spacing(8).height(Length::Shrink);
    container(grid).padding(Padding { top: 6.0, right: 10.0, bottom: 8.0, left: 0.0 }).into()
}

/// The close cross of dialogs, panels and toasts.
pub fn close_button<'a, M: Clone + 'a>(side: f32, message: M, p: ChartPalette) -> Element<'a, M> {
    icon_button(&glyphs::CROSS, side, if side < 26.0 { 14.0 } else { 16.0 }, p.text_muted, false, Some(message), p)
}

pub fn outline_button<'a, M: Clone + 'a>(label: impl text::IntoFragment<'a>, message: Option<M>, p: ChartPalette) -> Element<'a, M> {
    button(text(label).size(12))
        .height(30)
        .padding([8, 14])
        .style(move |t: &Theme, status| {
            let mut s = face(p, None, p.text, p.border, 6.0)(t, status);
            s.background = s.background.or(Some(p.bg.into()));
            s
        })
        .on_press_maybe(message)
        .into()
}

/// Halo's chosen choice, `height` tall: a light upper edge in dark, a white card in light.
pub fn raised(p: ChartPalette, height: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    let dark = zentra_chart::ink_on(p.bg) == Color::WHITE;
    let fill = with_alpha(p.bright, 0.12);
    // A border has one colour all round, so the edge is the first pixel of the fill.
    let edge = with_alpha(p.bright, 0.26);
    let lit = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
        .add_stop(0.0, edge)
        .add_stop(1.0 / height, edge)
        .add_stop(1.0 / height + 0.001, fill)
        .add_stop(1.0, fill);
    move |_, _| button::Style {
        background: Some(if dark { lit.into() } else { Color::WHITE.into() }),
        text_color: p.bright,
        border: border(if dark { Color::TRANSPARENT } else { p.border }, if dark { 0.0 } else { 1.0 }, 4.0),
        ..button::Style::default()
    }
}

/// A row of choices, the chosen one raised.
pub fn segmented<'a, M: Clone + 'a, T: PartialEq + Copy>(options: &[(T, &'a str)], chosen: T, on: impl Fn(T) -> M, p: ChartPalette) -> Element<'a, M> {
    let cells = options.iter().fold(row![].spacing(2), |line, &(value, label)| {
        let active = value == chosen;
        line.push(
            button(container(text(label).size(12).line_height(1.4).font(medium())).center_y(Length::Fill))
                .height(24)
                .padding([0, 8])
                .style(move |t, s| match p.halo {
                    true if active => raised(p, 24.0)(t, s),
                    halo => face(p, active.then(|| with_alpha(p.bright, 0.12)), if active { p.bright } else { p.text_muted }, Color::TRANSPARENT, if halo { 4.0 } else { 5.0 })(t, s),
                })
                .on_press(on(value)),
        )
    });
    container(cells)
        .padding(2)
        .style(move |_| container::Style { background: Some(with_alpha(p.bright, 0.06).into()), border: border(Color::TRANSPARENT, 0.0, if p.halo { 6.0 } else { 7.0 }), ..Default::default() })
        .into()
}

/// An underlined or filled tab; `filled` is the pill of the symbol search.
pub fn tab<'a, M: Clone + 'a>(label: &'a str, selected: bool, message: M, p: ChartPalette) -> Element<'a, M> {
    button(text(label).size(13).font(semibold()))
        .height(22)
        .padding([3, 10])
        .style(face(p, selected.then_some(p.selected), if selected { p.accent_text } else { p.text_muted }, Color::TRANSPARENT, 5.0))
        .on_press(message)
        .into()
}

#[allow(dead_code)] // for the Settings and Trade screens
pub fn badge<'a, M: 'a>(label: impl text::IntoFragment<'a>, ink: Color, p: ChartPalette) -> Element<'a, M> {
    container(text(label).size(9).font(bold()).color(ink))
        .padding([1, 7])
        .style(move |_| container::Style { background: Some(p.surface.into()), border: border(p.border, 1.0, 4.0), ..Default::default() })
        .into()
}

pub fn tip<'a, M: 'a>(content: impl Into<Element<'a, M>>, label: impl text::IntoFragment<'a>, at: tooltip::Position, p: ChartPalette) -> Element<'a, M> {
    tooltip(content, container(text(label).size(11)).padding([3, 7]).style(popup(p, p.border, 6.0)), at).into()
}

/// The ground of menus, popovers, tooltips and dialogs.
pub fn popup(p: ChartPalette, edge: Color, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(p.elevated.into()),
        border: border(edge, 1.0, radius),
        shadow: Shadow { color: p.shadow, offset: Vector::new(0.0, 6.0), blur_radius: 20.0 },
        text_color: Some(p.text),
        snap: true,
    }
}

/// The usual keys of a text box, and Ctrl+Backspace and Ctrl+Delete for a whole word.
pub fn editor_keys<M>(press: KeyPress, content: &Content) -> Option<Binding<M>> {
    let word = press.modifiers.jump() && matches!(press.status, EditorStatus::Focused { .. }) && content.selection().is_none();
    let (motion, cut) = match press.key {
        Key::Named(Named::Backspace) if word => (Motion::WordLeft, Binding::Backspace),
        Key::Named(Named::Delete) if word => (Motion::WordRight, Binding::Delete),
        _ => return Binding::from_key_press(press),
    };
    Some(Binding::Sequence(vec![Binding::Select(motion), cut]))
}

pub fn input_style(p: ChartPalette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let edge = match status {
            text_input::Status::Focused { .. } => p.accent,
            text_input::Status::Hovered => p.text_muted,
            _ => p.strong,
        };
        let value = if status == text_input::Status::Disabled { p.text.scale_alpha(0.4) } else { p.bright };
        text_input::Style {
            background: Color::TRANSPARENT.into(),
            border: border(edge, 1.0, 6.0),
            icon: p.text_muted,
            placeholder: p.text_muted.scale_alpha(0.7),
            value,
            selection: p.selected,
        }
    }
}

/// A text or number field 34 high.
pub fn field<'a, M: Clone + 'a>(placeholder: &str, value: &str, on: impl Fn(String) -> M + 'a, p: ChartPalette) -> iced::widget::TextInput<'a, M> {
    // A field's digits keep their own widths, unlike the rest of the interface.
    text_input(placeholder, value).font(iced::Font::with_name("Zentra Sans")).on_input(on).size(14).padding([8, 9]).style(input_style(p))
}

/// The search box of the dialogs: a magnifier and a bare input in a 40 px frame.
pub fn search<'a, M: Clone + 'a>(placeholder: &str, value: &str, on: impl Fn(String) -> M + 'a, p: ChartPalette) -> Element<'a, M> {
    search_submit(placeholder, value, on, None, p)
}

/// The same with what Enter does. Its field has the keyboard as long as the dialog is open.
pub fn search_submit<'a, M: Clone + 'a>(placeholder: &str, value: &str, on: impl Fn(String) -> M + 'a, submit: Option<M>, p: ChartPalette) -> Element<'a, M> {
    let input = text_input(placeholder, value).font(iced::Font::with_name("Zentra Sans")).id("dialog-search").on_input(on).on_submit_maybe(submit).size(14).padding([2, 2]).style(move |t: &Theme, s| {
        let mut style = input_style(p)(t, s);
        style.border = Border::default();
        style
    });
    container(row![glyph(&glyphs::SEARCH, 15.0, p.text_muted), input].spacing(8).align_y(Alignment::Center))
        .width(Length::Fill)
        .height(40)
        .align_y(Alignment::Center)
        .padding([0, 12])
        .style(move |_| container::Style { border: border(p.strong, 1.0, 8.0), ..Default::default() })
        .into()
}

pub fn checkbox<'a, M: Clone + 'a>(checked: bool, label: &'a str, on: Option<M>, p: ChartPalette) -> Element<'a, M> {
    checkbox_ink(checked, label, on, p.text.scale_alpha(0.85), p)
}

/// The same with the label in a colour of its own.
pub fn checkbox_ink<'a, M: Clone + 'a>(checked: bool, label: &'a str, on: Option<M>, ink: Color, p: ChartPalette) -> Element<'a, M> {
    let mark = if checked { p.bg } else { Color::TRANSPARENT };
    let box_ = container(glyph(&glyphs::CHECK, 12.0, mark)).center_x(20).center_y(20).style(move |_| container::Style {
        background: checked.then(|| p.bright.into()),
        border: border(if checked { p.bright } else { p.border }, 1.0, 5.0),
        ..Default::default()
    });
    let label = (!label.is_empty()).then(|| text(label).size(13));
    button(row![box_].push(label).spacing(8).align_y(Alignment::Center))
        .padding(0)
        .style(move |_, status| button::Style {
            text_color: if status == button::Status::Disabled { p.text.scale_alpha(0.4) } else { ink },
            ..button::Style::default()
        })
        .on_press_maybe(on)
        .into()
}

/// An on/off switch, 34 x 18.
pub fn switch<'a, M: Clone + 'a>(on: bool, message: Option<M>, p: ChartPalette) -> Element<'a, M> {
    let knob = container(Space::new().width(12).height(12)).style(move |_| container::Style {
        background: Some(if on { p.bg } else { p.text_muted }.into()),
        border: border(Color::TRANSPARENT, 0.0, 6.0),
        ..Default::default()
    });
    let track = container(knob)
        .width(34)
        .height(18)
        .padding([0, 3])
        .align_y(Alignment::Center)
        .align_x(if on { Alignment::End } else { Alignment::Start });
    button(track)
        .padding(0)
        .style(move |_, status| button::Style {
            background: Some(if on { p.accent } else { with_alpha(p.bright, if status == button::Status::Hovered { 0.12 } else { 0.06 }) }.into()),
            border: border(if on { p.accent } else { p.border }, 1.0, 9.0),
            ..button::Style::default()
        })
        .on_press_maybe(message)
        .into()
}

/// The 24 by 14 switch of the dense forms.
pub fn small_switch<'a, M: Clone + 'a>(on: bool, message: Option<M>, p: ChartPalette) -> Element<'a, M> {
    let knob = container(Space::new().width(10).height(10)).style(move |_| container::Style {
        background: Some(if on { p.accent_text } else { p.bg }.into()),
        border: border(Color::TRANSPARENT, 0.0, 5.0),
        ..Default::default()
    });
    let track = container(knob).width(24).height(14).padding([0, 2]).align_y(Alignment::Center).align_x(if on { Alignment::End } else { Alignment::Start });
    button(track)
        .padding(0)
        .style(move |_, _| button::Style {
            background: Some(if on { p.selected } else { with_alpha(p.bright, 0.15) }.into()),
            border: border(Color::TRANSPARENT, 0.0, 7.0),
            ..button::Style::default()
        })
        .on_press_maybe(message)
        .into()
}

pub fn slider_bar<'a, M: Clone + 'a>(range: std::ops::RangeInclusive<f32>, value: f32, on: impl Fn(f32) -> M + 'a, p: ChartPalette) -> iced::widget::Slider<'a, f32, M> {
    slider(range, value, on)
        .height(20)
        .style(move |_, _| slider::Style {
            rail: slider::Rail { backgrounds: (p.selected.into(), p.border.into()), width: 4.0, border: border(Color::TRANSPARENT, 0.0, 2.0) },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle { radius: 7.0 },
                background: p.knob().into(),
                border_width: 2.0,
                border_color: p.bg,
            },
        })
}

/// One line of a menu.
pub enum Entry<'a, M> {
    Item(Item<'a, M>),
    Separator,
    Section(&'a str),
    Note(String),
}

pub struct Item<'a, M> {
    pub icon: Option<Element<'a, M>>,
    pub label: String,
    pub shortcut: String,
    pub checked: bool,
    pub submenu: bool,
    pub open: bool,
    pub message: Option<M>,
    /// A control of its own at the row's end.
    pub tail: Option<Element<'a, M>>,
    /// Whether it is starred, and what a press on its star does.
    pub star: Option<(bool, M)>,
}

impl<'a, M> Item<'a, M> {
    pub fn new(label: impl Into<String>, message: Option<M>) -> Self {
        Item { icon: None, label: label.into(), shortcut: String::new(), checked: false, submenu: false, open: false, message, tail: None, star: None }
    }
}

/// How rows look: the More menu, the context menus and flyouts, and the short value lists.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Look {
    /// 28 px rows, muted 16 px icons.
    Plain,
    /// 34 px rows, icons in 24 px boxes.
    Boxed,
    /// A drawing flyout: plain icons, muted labels, rows 2 apart.
    Tools,
    /// 30 px rows, no icons; the chosen one is filled.
    Values,
}

impl Look {
    fn section(self) -> f32 {
        if self == Look::Tools { 22.0 } else { 24.0 }
    }
    fn row(self) -> f32 {
        match self {
            Look::Plain => 28.0,
            Look::Boxed | Look::Tools => 34.0,
            Look::Values => 30.0,
        }
    }

    fn gap(self) -> f32 {
        if self == Look::Tools { 2.0 } else { 0.0 }
    }

    pub fn pad(self) -> f32 {
        if self == Look::Plain { 4.0 } else { 6.0 }
    }
}

/// The height of [`menu`], to place it and to know when it must scroll.
pub fn menu_height<M>(entries: &[Entry<'_, M>], look: Look) -> f32 {
    2.0 * look.pad() + look.gap() * (entries.len().max(1) - 1) as f32
        + entries
            .iter()
            .map(|e| match e {
                Entry::Item(_) => look.row(),
                Entry::Separator => 9.0,
                Entry::Section(_) => look.section(),
                Entry::Note(_) => look.row(),
            })
            .sum::<f32>()
}

/// A menu `width` wide, no higher than `most`; it scrolls past that.
pub fn menu<'a, M: Clone + 'a>(entries: Vec<Entry<'a, M>>, look: Look, width: f32, most: f32, p: ChartPalette) -> Element<'a, M> {
    let height = menu_height(&entries, look).min(most);
    // The lines of a list that scrolls give up their pixel, as they shrink in the original.
    let line = if menu_height(&entries, look) > most { 0.0 } else { 1.0 };
    let mut list = Column::new().spacing(look.gap());
    for entry in entries {
        list = list.push(match entry {
            Entry::Separator => Element::from(
                container(container(Space::new().width(Length::Fill).height(line)).style(move |_| container::Style {
                    background: Some(p.border.into()),
                    ..Default::default()
                }))
                .padding([4, if look == Look::Tools { 8 } else { 6 }]),
            ),
            Entry::Section(name) => container(caption(&name, 11.0, semibold(), p.text_muted, 0.44))
                .height(look.section())
                .padding(Padding { top: 6.0, left: 8.0, ..Padding::ZERO })
                .into(),
            Entry::Note(note) => container(text(note).size(13)).height(look.row()).align_y(Alignment::Center).padding([0, 10]).into(),
            Entry::Item(item) => menu_row(item, look, p),
        });
    }
    let body = iced::widget::scrollable(list).direction(iced::widget::scrollable::Direction::Vertical(
        iced::widget::scrollable::Scrollbar::new().width(0).scroller_width(0),
    ));
    let edge = if look == Look::Plain { p.border } else { p.strong };
    opaque(container(body).width(width).height(height).padding(look.pad()).style(popup(p, edge, 6.0)))
}

fn menu_row<'a, M: Clone + 'a>(item: Item<'a, M>, look: Look, p: ChartPalette) -> Element<'a, M> {
    let enabled = item.message.is_some();
    let ink = match look {
        Look::Boxed if item.icon.is_some() && !item.checked => p.text,
        Look::Tools => p.text_muted,
        _ if item.checked => p.bright,
        _ => p.text,
    };
    let mut line = iced::widget::Row::new().align_y(Alignment::Center);
    let left = match look {
        Look::Plain => 8.0,
        Look::Boxed | Look::Tools => 6.0,
        Look::Values => 10.0,
    };
    if let Some(icon) = item.icon {
        let boxed: Element<'a, M> = match look {
            Look::Boxed => container(icon)
                .center_x(24)
                .center_y(24)
                .style(move |_| container::Style {
                    background: Some(if item.checked { p.bright } else { with_alpha(p.bright, 0.06) }.into()),
                    border: border(p.border, 1.0, 6.0),
                    ..Default::default()
                })
                .into(),
            Look::Tools => container(icon)
                .center_x(28)
                .center_y(28)
                .style(move |_| container::Style {
                    background: item.checked.then(|| mixed(p.surface, p.bright, 0.83).into()),
                    border: border(if item.checked { p.bright.scale_alpha(0.4) } else { Color::TRANSPARENT }, 1.0, 6.0),
                    ..Default::default()
                })
                .into(),
            _ => container(icon).center_x(16).center_y(16).into(),
        };
        line = line.push(boxed).push(Space::new().width(if matches!(look, Look::Boxed | Look::Tools) { 10.0 } else { 8.0 }));
    }
    line = line.push(text(item.label).size(13).wrapping(text::Wrapping::None).width(Length::Fill));
    if !item.shortcut.is_empty() {
        line = line.push(text(item.shortcut).size(12).color(p.text_muted));
    }
    if let Some(tail) = item.tail {
        line = line.push(tail);
    }
    if item.submenu {
        line = line.push(glyph(&glyphs::RIGHT, 11.0, p.text_muted));
    }
    if look == Look::Tools {
        let tick: Element<'a, M> = if item.checked { glyph(&glyphs::CHECK, 14.0, p.text_muted) } else { Space::new().into() };
        line = line.push(container(tick).width(14));
        // Room for the star.
        line = line.push(Space::new().width(if item.star.is_some() { 21 } else { 0 }));
    }
    let filled = (item.checked && !matches!(look, Look::Plain | Look::Tools)).then_some(with_alpha(p.bright, 0.16));
    let fill = filled.or(item.open.then_some(with_alpha(p.bright, 0.06)));
    if item.checked && look == Look::Plain {
        line = line.push(glyph(&glyphs::CHECK, 12.0, p.bright));
    }
    let line = button(container(line).center_y(Length::Fill))
        .width(Length::Fill)
        .height(look.row())
        .padding(Padding { left, right: 10.0, ..Padding::ZERO })
        .style(face(p, fill, if enabled { ink } else { p.text }, Color::TRANSPARENT, 4.0))
        .on_press_maybe(item.message);
    let Some((on, toggle)) = item.star else { return line.into() };
    let shape = if on { glyph(&glyphs::STAR_FILLED, 16.0, GOLD.scale_alpha(0.95)) } else { glyph(&glyphs::STAR, 16.0, p.text_muted.scale_alpha(0.55)) };
    let star = button(container(shape).center(Length::Fill)).width(26).height(22).padding(0).style(face(p, None, p.text_muted, Color::TRANSPARENT, 4.0)).on_press(toggle);
    let star = container(star).padding(Padding { right: 5.0, ..Padding::ZERO }).align_right(Length::Fill).center_y(Length::Fill);
    // The star of a favourite always shows, any other under the pointer.
    if on { iced::widget::stack![line, star].into() } else { iced::widget::hover(line, star) }
}

/// The star of a favourite.
pub const GOLD: Color = Color::from_rgb(0.878, 0.706, 0.0);

fn mixed(under: Color, over: Color, part: f32) -> Color {
    let mix = |a: f32, b: f32| a + (b - a) * part;
    Color::from_rgb(mix(under.r, over.r), mix(under.g, over.g), mix(under.b, over.b))
}

/// A dialog: veil, a box `width` wide at `top` moved by `offset`, a header that drags it and a
/// close cross. A press outside closes it.
#[allow(clippy::too_many_arguments)]
pub fn dialog<'a, M: Clone + 'a>(
    title: String,
    subtitle: &'a str,
    body: impl Into<Element<'a, M>>,
    size: (f32, Option<f32>),
    at: Point,
    close: M,
    grab: M,
    p: ChartPalette,
) -> Element<'a, M> {
    let header = row![
        mouse_area(
            container(
                row![text(title).size(17).font(semibold()).color(p.bright), text(subtitle).size(12).color(p.text_muted)]
                    .spacing(10)
                    .align_y(Alignment::End),
            )
                .width(Length::Fill)
                .height(DIALOG_HEADER - 1.0)
                .align_y(Alignment::Center)
                .padding(Padding { left: 16.0, ..Padding::ZERO }),
        )
        .interaction(iced::mouse::Interaction::Move)
        .on_press(grab),
        close_button(30.0, close.clone(), p),
        Space::new().width(9),
    ]
    .align_y(Alignment::Center);
    let line = container(Space::new().width(Length::Fill).height(1))
        .style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() });
    let mut panel = container(column![header, line, body.into()]).width(size.0).padding(1).style(popup(p, p.strong, 10.0));
    if let Some(height) = size.1 {
        panel = panel.height(height);
    }
    let outside = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill)).on_press(close);
    iced::widget::stack![opaque(outside), placed(opaque(panel), at)].width(Length::Fill).height(Length::Fill).into()
}

#[path = "popover.rs"]
mod popover;
// The integration tests include this file without the views that open popovers.
#[allow(unused_imports)]
pub use popover::{Beside, beside, placed, popover, popover_end, popover_far};

/// The shared scrollbar: no rail, and a thin thumb only while the pointer is over the list.
pub fn scrollbar() -> iced::widget::scrollable::Direction {
    use iced::widget::scrollable::{Direction, Scrollbar};
    Direction::Vertical(Scrollbar::new().width(4).scroller_width(4))
}

pub fn scroll_style(p: ChartPalette) -> impl Fn(&Theme, iced::widget::scrollable::Status) -> iced::widget::scrollable::Style {
    use iced::widget::scrollable::{Rail, Scroller, Status, default};
    move |theme, status| {
        let thumb = match status {
            Status::Active { .. } => Color::TRANSPARENT,
            _ => p.strong,
        };
        let rail = Rail {
            background: None,
            border: Border::default(),
            scroller: Scroller { background: thumb.into(), border: border(Color::TRANSPARENT, 0.0, 2.0) },
        };
        iced::widget::scrollable::Style { vertical_rail: rail, horizontal_rail: rail, ..default(theme, status) }
    }
}

/// The closed face of a select: the chosen value and our own arrow. Its list is a popover.
pub fn select_face<'a, M: Clone + 'a>(chosen: &str, width: f32, open: bool, press: M, p: ChartPalette) -> Element<'a, M> {
    sized_select(chosen, width, 34.0, 14.0, open, press, p)
}

/// A closed select of the given height and text size.
pub fn sized_select<'a, M: Clone + 'a>(chosen: &str, width: f32, height: f32, size: f32, open: bool, press: M, p: ChartPalette) -> Element<'a, M> {
    let line = row![
        container(text(fit(chosen, size, width - 35.0)).size(size).line_height(iced::Pixels(18.0)).wrapping(text::Wrapping::None))
            .width(Length::Fill),
        glyph(&glyphs::CHEVRON, 12.0, p.bright.scale_alpha(0.55)),
    ]
    .align_y(Alignment::Center);
    button(container(line).center_y(Length::Fill))
        .width(width)
        .height(height)
        .padding(Padding { left: 9.0, right: 8.0, ..Padding::ZERO })
        .style(move |_, status| button::Style {
            text_color: p.bright,
            border: border(if open || status == button::Status::Hovered { p.text_muted } else { p.strong }, 1.0, 6.0),
            ..button::Style::default()
        })
        .on_press(press)
        .into()
}

/// A popup on the chart's ground, as those of a drawing's toolbar and settings are.
pub fn popup_light(p: ChartPalette) -> impl Fn(&Theme) -> container::Style {
    move |t| container::Style { background: Some(p.bg.into()), ..popup(p, p.border, 6.0)(t) }
}

/// The list of an open select: rows 31 high, the chosen one filled.
pub fn select_list<'a, M: Clone + 'a>(options: Vec<(String, bool, M)>, width: f32, p: ChartPalette) -> Element<'a, M> {
    let widest = options.iter().map(|o| text_width(&o.0, 14.0) + 30.0).fold(width - 3.0, f32::max);
    let height = (options.len() as f32 * 31.0).min(240.0);
    let list = options.into_iter().fold(Column::new(), |list, (label, chosen, pick)| {
        list.push(
            button(container(text(label).size(14).line_height(iced::Pixels(18.0))).center_y(Length::Fill))
                .width(Length::Fill)
                .height(31)
                .padding([0, 10])
                .style(face(p, chosen.then_some(with_alpha(p.bright, 0.16)), if chosen { p.bright } else { p.text }, Color::TRANSPARENT, 4.0))
                .on_press(pick),
        )
    });
    let body = iced::widget::scrollable(list).height(height).direction(scrollbar()).style(scroll_style(p));
    container(body)
        .width(widest)
        .padding(4)
        .style(popup_light(p))
        .into()
}

struct Dashed {
    color: Color,
    radius: f32,
}

impl<M> iced::widget::canvas::Program<M> for Dashed {
    type State = ();
    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &Theme, bounds: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::{Frame, LineDash, Path, Stroke};
        let mut frame = Frame::new(renderer, bounds.size());
        let path = Path::rounded_rectangle(Point::new(0.5, 0.5), iced::Size::new(bounds.width - 1.0, bounds.height - 1.0), self.radius.into());
        let line = Stroke { line_dash: LineDash { segments: &[4.0, 3.0], offset: 0 }, ..Stroke::default() };
        frame.stroke(&path, line.with_color(self.color).with_width(1.0));
        vec![frame.into_geometry()]
    }
}

/// A dashed frame over whatever it is stacked on; iced borders are solid only.
pub fn dashed<'a, M: 'a>(color: Color, radius: f32) -> Element<'a, M> {
    iced::widget::canvas::Canvas::new(Dashed { color, radius }).width(Length::Fill).height(Length::Fill).into()
}

