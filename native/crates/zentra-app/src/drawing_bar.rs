//! The floating toolbar of the selected drawings: a grip that drags it, templates, the tool's
//! own controls, settings, alert, lock, delete and more.

use iced::widget::{Row, Space, Stack, column, container, mouse_area, opaque, pin, row, text, text_input, tooltip};
use iced::{Alignment, Color, Element, Length};
use zentra_chart::{ChartPalette, parse_hex_color};
use zentra_drawings::tools::{COLOR, DASH, FILL, TEXT, WIDTH, choices};
use zentra_drawings::{Drawing, DrawingStyle, Group, Tool, tool};

use super::drawing_dialog;
use crate::icons::button::button;
use crate::state::drawing_app::{Tab, rows};
use crate::i18n::msg;
use crate::icons::controls;
use crate::icons::glyphs::{self, Shape};
use crate::state::drawing_app::{DrawingMsg as M, Grab, Popover};
use crate::state::{App, Message};
use crate::ui::colour_picker::color_picker;

pub const BAR_HEIGHT: f32 = 40.0;

fn send(m: M) -> Message {
    Message::Drawing(m)
}

/// The first selected drawing, keeping only the style that all selected ones share.
pub fn common(list: &[&Drawing]) -> Drawing {
    let mut out = list[0].clone();
    let json = |s: &DrawingStyle| serde_json::to_value(s).unwrap_or_default();
    let mut style = json(&out.style);
    for other in &list[1..] {
        let theirs = json(&other.style);
        if let Some(o) = style.as_object_mut() {
            o.retain(|k, v| theirs.get(k) == Some(v));
        }
    }
    out.style = serde_json::from_value(style).unwrap_or_default();
    out.locked = list.iter().all(|d| d.locked);
    out
}

/// Where the toolbar shows: where it was dropped, else above the drawings, else below them.
pub fn place(saved: Option<(f32, f32)>, around: Option<(f32, f32, f32)>, width: f32, area: (f32, f32)) -> (f32, f32) {
    let most = ((area.0 - width - 4.0).max(4.0), (area.1 - BAR_HEIGHT - 4.0).max(4.0));
    let at = saved.unwrap_or_else(|| match around {
        Some((centre, top, bottom)) => {
            let above = top - 10.0 - BAR_HEIGHT;
            (centre - width / 2.0, if above < 4.0 { bottom + 10.0 } else { above })
        }
        None => (area.0 / 2.0 - width / 2.0, 12.0),
    });
    (at.0.clamp(4.0, most.0), at.1.clamp(4.0, most.1))
}

/// The toolbar, the settings dialog and the template name over the window. `origin` is the
/// active chart's place in it.
pub fn floating<'a>(app: &'a App, mut layers: Stack<'a, Message>, origin: (f32, f32), area: (f32, f32)) -> Stack<'a, Message> {
    let drawings = &app.view_state.drawings;
    let dragged = drawings.dragged_id().is_some();
    if (dragged && app.drawing_ui.settings.is_none()) || drawings.manager.tool().is_some() {
        return layers;
    }
    let ids = drawings.manager.selected_ids();
    let list: Vec<&Drawing> = ids.iter().filter_map(|id| drawings.manager.get(id)).collect();
    let Some(first) = list.first() else { return layers };
    let Some(t) = tool(&first.tool) else { return layers };
    let geom = app.chart_geometry();
    let chart = zentra_chart::drawing_chart(&app.engine, &geom);
    let boxes = list.iter().filter_map(|d| drawings.bounds(&chart, d)).map(|b| (b.x, b.y, b.right(), b.bottom()));
    let around = boxes.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
    let around = around.map(|(x0, y0, x1, y1)| (origin.0 + ((x0 + x1) / 2.0) as f32, origin.1 + y0 as f32, origin.1 + y1 as f32));
    let fields = list.iter().filter_map(|d| tool(&d.tool)).fold(u8::MAX, |f, t| f & t.fields);
    let (bar, width) = toolbar(app, common(&list), t, fields, list.len() > 1);
    let (x, y) = place(drawings.manager.settings.toolbar, around, width, area);
    let grip = mouse_area(container(glyphs::glyph(&glyphs::GRIP, 21.0, app.view_state.ui.text_muted.scale_alpha(0.35))).center_x(30).center_y(30))
        .interaction(iced::mouse::Interaction::Grab)
        .on_press(send(M::Grip(Grab::Bar { at: (x, y), most: (area.0 - width - 4.0, area.1 - BAR_HEIGHT - 4.0) })));
    let p = app.view_state.ui;
    let mut content = column![container(row![grip, bar].spacing(2).align_y(Alignment::Center)).height(BAR_HEIGHT - 2.0).padding(4)];
    let mut y = y;
    if let Some((panel, height)) = text_panel(app, first).filter(|_| list.len() == 1) {
        content = content.push(panel);
        // It grows in place, and moves up only to stay in the window.
        y = y.min(area.1 - BAR_HEIGHT - height - 4.0).max(4.0);
    }
    let frame = container(content.width(Length::Shrink)).width(Length::Shrink).padding(1).style(move |theme| {
        let mut s = controls::popup(p, p.border, 6.0)(theme);
        s.background = Some(p.bg.into());
        s
    });
    // The dialog stays while its drawing is dragged; the bar is out of the way.
    layers = layers.push(if dragged { Element::from(iced::widget::Space::new()) } else { pin(opaque(frame)).x(x).y(y).into() });
    if app.drawing_ui.settings.is_some() {
        let bar = iced::Rectangle { x, y, width, height: BAR_HEIGHT };
        let above = around.is_some_and(|(_, top, bottom)| (top + bottom) / 2.0 > bar.center_y());
        layers = layers.push(drawing_dialog::dialog(app, first, t, bar, above));
    }
    if app.drawing_ui.template_name.is_some() {
        layers = layers.push(name_dialog(app, t));
    }
    layers
}

/// The field for a drawing's words under its toolbar, with what styles them, and its height.
fn text_panel<'a>(app: &'a App, d: &Drawing) -> Option<(Element<'a, Message>, f32)> {
    use iced::widget::text_editor;
    const SCALE: f32 = 0.8;
    let (_, content) = app.drawing_ui.text_panel.as_ref().filter(|panel| panel.0 == d.id)?;
    let p = app.view_state.ui;
    let s = &d.style;
    let tall = (content.line_count().clamp(1, 4) as f32 * 18.0 + 14.0).max(46.0);
    let field = text_editor::TextEditor::new(content)
        .id(crate::state::drawing_app::PANEL_ID)
        .placeholder(msg("drawing.bar.label", "Label…"))
        .on_action(|a| send(M::PanelText(a)))
        .key_binding(|press| match press.key.as_ref() {
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => Some(text_editor::Binding::Custom(send(M::PanelDone))),
            _ => controls::editor_keys(press, content),
        })
        .size(13)
        .line_height(iced::Pixels(18.0))
        .padding([7, 10])
        .height(tall)
        .style(move |_, status| text_editor::Style {
            background: p.bg.into(),
            border: iced::Border { color: if matches!(status, text_editor::Status::Focused { .. }) { p.accent } else { p.strong }, width: 1.0, radius: 6.0.into() },
            placeholder: p.bright.scale_alpha(0.4),
            value: p.bright,
            selection: p.selected,
        });
    let open = app.drawing_ui.popover;
    let toggle = |which| send(M::Popover(which));
    let mut tools = Row::new().align_y(Alignment::Center);
    // Tools whose words are all they are style them on the bar itself.
    if !matches!(d.tool.as_str(), "note" | "signpost" | "price-note" | "callout" | "comment" | "price-label" | "text" | "date-price-range") {
        let ink = s.text_color.as_deref().map_or(app.view_state.ui.text_muted, |c| parse_hex_color(c, p.text_muted));
        let typed = app.drawing_ui.settings_typed("hex").unwrap_or_else(|| drawing_dialog::hex(ink));
        let colours = (open == Some(Popover::TextColor)).then(|| {
            color_picker(ink, &app.colours, typed, |v| send(M::Set("textColor", serde_json::json!(v))), |v| send(M::Typed("hex", v)), p)
        });
        let button = inked_at(SCALE, 14.0, &glyphs::TYPE, ink, open == Some(Popover::TextColor), toggle(Popover::TextColor), p);
        tools = tools.push(controls::popover(tip(button, msg("drawing.bar.textColor", "Text color"), p), colours, toggle(Popover::TextColor)));
        let sizes = [("Small", msg("drawing.option.small", "Small"), 12.0), ("Normal", msg("drawing.option.normal", "Normal"), 14.0), ("Large", msg("drawing.option.large", "Large"), 18.0), ("Huge", msg("drawing.option.huge", "Huge"), 24.0)];
        let at = sizes.iter().position(|v| v.2 >= s.font_size.unwrap_or(14.0)).unwrap_or(3);
        let letter = |i: usize| Some(Face::Letters(sizes[i].0[..1].into(), 15.0, false));
        let list = (open == Some(Popover::TextSize)).then(|| choices_of(sizes.iter().enumerate().map(|(i, v)| Choice { face: letter(i), label: v.1.into(), on: i == at, message: send(M::TextSize(v.2)) }).collect(), p));
        let button = picker_at(SCALE, letter(at), None, picker_width(true, None) * SCALE, open == Some(Popover::TextSize), toggle(Popover::TextSize), p);
        tools = tools.push(controls::popover(tip(button, msg("drawing.bar.textSize", "Text size"), p), list, toggle(Popover::TextSize)));
    }
    for (shape, label, on, message) in [(&glyphs::BOLD, msg("drawing.bar.bold", "Bold"), s.bold, M::Bold), (&glyphs::ITALIC, msg("drawing.bar.italic", "Italic"), s.italic, M::Italic)] {
        let face = button(container(glyphs::glyph(shape, 21.0 * SCALE, p.text_muted)).center(Length::Fill))
            .width(30.0 * SCALE)
            .height(30.0 * SCALE)
            .padding(0)
            .style(controls::face(p, (on == Some(true)).then_some(pressed(p)), p.text, Color::TRANSPARENT, 5.0 * SCALE))
            .on_press(send(message));
        tools = tools.push(tip(face, label, p));
    }
    let rule = container(Space::new().width(Length::Fill).height(1)).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() });
    // The field opens with the keyboard on it: the ring of a focused field is always there.
    let ring = move |_: &_| container::Style { background: Some(p.bright.scale_alpha(0.08).into()), border: iced::Border { radius: 9.0.into(), ..Default::default() }, ..Default::default() };
    let field = container(field).padding(3).style(ring);
    let body = column![field, container(tools).height(30).padding([0, 3]).align_y(Alignment::Center)].spacing(1);
    Some((column![rule, container(body).padding(iced::Padding { top: 3.0, bottom: 6.0, left: 3.0, right: 3.0 })].into(), tall + 47.0))
}

/// The bar's own label: the chart's colours the other way round, over the control.
fn tip<'a>(content: impl Into<Element<'a, Message>>, label: &'a str, p: ChartPalette) -> Element<'a, Message> {
    let note = container(text(label).size(12).color(p.bg)).padding([3, 7]).style(move |_| container::Style {
        background: Some(p.text.into()),
        border: iced::Border { radius: 5.0.into(), ..Default::default() },
        ..Default::default()
    });
    tooltip(content, note, tooltip::Position::Top).gap(6).into()
}

/// What a control shows: an icon, a sample of the line, or letters in a 24-unit box.
#[derive(Clone)]
enum Face {
    Shape(&'static Shape),
    Line(f32, String),
    Letters(String, f32, bool),
}

impl Face {
    fn draw<'a>(&self, size: f32, color: Color) -> Element<'a, Message> {
        match self {
            Self::Shape(shape) => glyphs::glyph(shape, size, color),
            Self::Line(width, style) => glyphs::dash(*width, style, size, color),
            Self::Letters(word, tall, bold) => {
                let font = if *bold { controls::semibold() } else { iced::Font { family: zentra_chart::TABULAR.family, ..zentra_chart::TABULAR } };
                let letters = text(word.clone()).size(tall * size / 24.0).font(font).color(color).wrapping(text::Wrapping::None).shaping(text::Shaping::Advanced);
                container(letters).center(size).into()
            }
        }
    }
}

/// How large a named or a point size draws its sample.
fn sample_size(points: f64) -> f32 {
    (10.0 + ((points - 8.0) / 32.0).clamp(0.0, 1.0) * 10.0) as f32
}

const NAMED_SIZES: [f32; 4] = [10.0, 13.0, 16.0, 20.0];

/// One value of a dropdown.
struct Choice {
    face: Option<Face>,
    label: String,
    on: bool,
    message: Message,
}

fn icon<'a>(glyph: &'static Shape, label: &'a str, active: bool, message: Message, p: ChartPalette) -> Element<'a, Message> {
    let face = button(container(glyphs::glyph(glyph, 21.0, p.text_muted)).center(Length::Fill))
        .width(30)
        .height(30)
        .padding(0)
        .style(controls::face(p, active.then_some(pressed(p)), p.text, Color::TRANSPARENT, 5.0))
        .on_press(message);
    tip(face, label, p)
}

/// The grey of an open button.
fn pressed(p: ChartPalette) -> Color {
    Color { a: 0.1, ..p.bright }
}

/// A button with the bar of the colour it sets under its icon.
fn inked<'a>(shape: &'static Shape, color: Color, on: bool, message: Message, p: ChartPalette) -> Element<'a, Message> {
    inked_at(1.0, 17.0, shape, color, on, message, p)
}

fn inked_at<'a>(k: f32, tall: f32, shape: &'static Shape, color: Color, on: bool, message: Message, p: ChartPalette) -> Element<'a, Message> {
    let swatch = container(Space::new().width(14.0 * k).height(3.0 * k))
        .style(move |_| container::Style { background: Some(color.into()), border: iced::Border { radius: 2.0.into(), ..Default::default() }, ..Default::default() });
    button(container(column![glyphs::glyph(shape, tall * k, p.text_muted), swatch].spacing(2.0 * k).align_x(Alignment::Center)).center(Length::Fill))
        .width(30.0 * k)
        .height(30.0 * k)
        .padding(0)
        .style(controls::face(p, on.then_some(pressed(p)), p.text, Color::TRANSPARENT, 5.0))
        .on_press(message)
        .into()
}

/// The value on a dropdown's button keeps the system's own button font, as in today's app.
const VALUE: iced::Font = iced::Font::with_name("Arial");

/// The width of a dropdown's button.
fn picker_width(face: bool, label: Option<&str>) -> f32 {
    20.0 + if face { 23.0 } else { 0.0 } + label.map_or(0.0, |l| zentra_chart::width_in(l, 11.0, VALUE) + 2.0)
}

/// An icon, a value and a chevron.
fn picker<'a>(face: Option<Face>, label: Option<String>, width: f32, on: bool, message: Message, p: ChartPalette) -> Element<'a, Message> {
    picker_at(1.0, face, label, width, on, message, p)
}

fn picker_at<'a>(k: f32, face: Option<Face>, label: Option<String>, width: f32, on: bool, message: Message, p: ChartPalette) -> Element<'a, Message> {
    let mut line = Row::new().spacing(2.0 * k).align_y(Alignment::Center);
    if let Some(face) = face {
        line = line.push(face.draw(21.0 * k, p.text_muted));
    }
    if let Some(label) = label {
        line = line.push(text(label).size(11).font(VALUE).color(p.text_muted.scale_alpha(0.85)).wrapping(text::Wrapping::None));
    }
    line = line.push(glyphs::glyph(&glyphs::CHEVRON, 12.0 * k, p.text_muted.scale_alpha(0.55)));
    button(container(line).center(Length::Fill))
        .width(width)
        .height(30.0 * k)
        .padding([0.0, 4.0 * k])
        .style(controls::face(p, on.then_some(pressed(p)), p.text, Color::TRANSPARENT, 5.0))
        .on_press(message)
        .into()
}

/// The list a dropdown opens: every value with its sample, the current one marked.
fn choices_of<'a>(list: Vec<Choice>, p: ChartPalette) -> Element<'a, Message> {
    let widest = list.iter().map(|c| controls::text_width(&c.label, 13.0) + if c.face.is_some() { 30.0 } else { 0.0 }).fold(102.0, f32::max);
    let rows = list.into_iter().fold(column![].spacing(1), |col, c| {
        let mut line = Row::new().spacing(8).align_y(Alignment::Center);
        if let Some(face) = &c.face {
            line = line.push(container(face.draw(18.0, p.text)).center_x(22));
        }
        line = line.push(text(c.label).size(13).font(zentra_chart::TABULAR).wrapping(text::Wrapping::None).shaping(text::Shaping::Advanced));
        col.push(
            button(line)
                .width(widest + 16.0)
                .padding([5, 8])
                .style(controls::face(p, c.on.then_some(pressed(p)), p.text, Color::TRANSPARENT, 5.0))
                .on_press(c.message),
        )
    });
    popover_panel(rows, 4.0, p)
}

fn popover_panel<'a>(body: impl Into<Element<'a, Message>>, padding: f32, p: ChartPalette) -> Element<'a, Message> {
    opaque(container(body).padding(padding).style(move |theme| {
        let mut s = controls::popup(p, p.border, 6.0)(theme);
        s.background = Some(p.bg.into());
        s
    }))
}

fn menu_row<'a>(label: String, message: Message, p: ChartPalette) -> crate::icons::button::Button<'a, Message> {
    button(text(label).size(13).wrapping(text::Wrapping::None))
        .width(Length::Fill)
        .padding([6, 10])
        .style(controls::face(p, None, p.text, Color::TRANSPARENT, 4.0))
        .on_press(message)
}

/// The ready-made styles of a tool, as `(name, style)`.
fn ready_made(tool_id: &str) -> Vec<(&'static str, DrawingStyle)> {
    let (up, down, flat) = ("#089981", "#f23645", "#787b86");
    let line = |color: &str, width: f64, dash: &str| DrawingStyle {
        color: Some(color.into()),
        line_width: Some(width),
        line_style: Some(dash.into()),
        ..Default::default()
    };
    let zone = |color: &str| DrawingStyle {
        color: Some(color.into()),
        fill_color: Some(color.into()),
        fill_opacity: Some(f64::from(0x26) / 255.0),
        ..Default::default()
    };
    match tool_id {
        "trendline" | "ray" | "extended-line" | "hline" | "hray" => vec![
            (msg("drawing.template.support", "Support"), line(up, 2.0, "solid")),
            (msg("drawing.template.resistance", "Resistance"), line(down, 2.0, "solid")),
            (msg("drawing.template.projection", "Projection"), line(flat, 1.0, "dashed")),
        ],
        "rect" => vec![(msg("drawing.template.demand", "Demand"), zone(up)), (msg("drawing.template.supply", "Supply"), zone(down))],
        _ => Vec::new(),
    }
}

/// The menu of the templates button and of the dialog's Template button.
pub fn templates<'a>(app: &'a App, t: &Tool, p: ChartPalette) -> Element<'a, Message> {
    let rule = || {
        container(Space::new().width(Length::Fill).height(1)).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() })
    };
    let item = |label: String, message: Message| {
        button(container(text(label).size(13).wrapping(text::Wrapping::None)).center_y(Length::Fill))
            .width(Length::Fill)
            .height(30)
            .padding([0, 8])
            .style(controls::face(p, None, p.text_muted, Color::TRANSPARENT, 5.0))
            .on_press(message)
    };
    let mut list = column![
        item(msg("drawing.template.save", "Save drawing template as…").into(), send(M::TemplateAsk)),
        item(msg("drawing.template.applyDefault", "Apply default drawing template").into(), send(M::ApplyDefault)),
    ]
    .spacing(1);
    let ready = ready_made(t.id);
    let saved = app.view_state.drawings.manager.settings.named.get(t.id);
    if !ready.is_empty() || saved.is_some_and(|s| !s.is_empty()) {
        list = list.push(container(rule()).padding([4, 0]));
    }
    let hover = |style: &DrawingStyle, row: Element<'a, Message>| {
        mouse_area(row).on_enter(send(M::Preview(Some(Box::new(style.clone()))))).on_exit(send(M::Preview(None)))
    };
    for (name, style) in ready {
        let row = item(name.into(), send(M::ApplyStyle(Box::new(style.clone()))));
        list = list.push(hover(&style, row.into()));
    }
    for (name, style) in saved.into_iter().flatten() {
        let row = item(name.clone(), send(M::ApplyStyle(Box::new(style.clone()))));
        // The cross shows only while the pointer is on the row.
        let cross = controls::close_button(24.0, send(M::TemplateDelete(name.clone())), p);
        let over = container(cross).align_right(Length::Fill).center_y(Length::Fill);
        list = list.push(iced::widget::hover(hover(style, row.into()), over));
    }
    opaque(container(list.width(210)).padding(5).style(controls::popup_light(p)))
}

/// The tool's own controls, in the pictures' order, with their widths.
pub(crate) fn items<'a>(app: &'a App, d: &Drawing, t: &'static Tool, fields: u8, multi: bool) -> Vec<(Element<'a, Message>, f32)> {
    let p = app.view_state.ui;
    let s = &d.style;
    let open = app.drawing_ui.popover.filter(|_| app.drawing_ui.settings.is_none());
    let has = |f: u8| fields & f != 0;
    let drop = |trigger: Element<'a, Message>, which: Popover, body: Element<'a, Message>| {
        controls::popover(trigger, (open == Some(which)).then_some(body), send(M::Popover(which)))
    };
    let toggle = |which| send(M::Popover(which));
    // `named` puts the current value's name on the button.
    let pick = |face: Option<Face>, named: Option<String>, which: Popover, tip_text: &'static str, list: Vec<Choice>| {
        let width = picker_width(face.is_some(), named.as_deref());
        (drop(tip(picker(face, named, width, open == Some(which), toggle(which), p), tip_text, p), which, choices_of(list, p)), width)
    };
    let color_of = |hex: &Option<String>, fallback: Color| hex.as_deref().map_or(fallback, |c| parse_hex_color(c, fallback));
    // A colour button opening the app's colour picker on the style field `key`.
    let ink = |shape, current: Color, which: Popover, key: &'static str, tip_text: &'static str| {
        let typed = app.drawing_ui.settings_typed("hex").unwrap_or_else(|| drawing_dialog::hex(current));
        let body = (open == Some(which)).then(|| {
            color_picker(
                current,
                &app.colours,
                typed,
                move |v| send(M::Set(key, serde_json::json!(v))),
                |v| send(M::Typed("hex", v)),
                p,
            )
        });
        let trigger = tip(inked(shape, current, open == Some(which), toggle(which), p), tip_text, p);
        (controls::popover(trigger, body, toggle(which)), 30.0)
    };
    let square = |shape, label: &'static str, active, message| (icon(shape, label, active, message, p), 30.0);
    let numbers = |list: &[f64], current: Option<f64>, face: &dyn Fn(f64) -> Option<Face>, label: fn(f64) -> String, message: fn(f64) -> M| -> Vec<Choice> {
        let same = |v: f64| current.is_some_and(|c| (c - v).abs() < 0.01);
        list.iter().map(|&v| Choice { face: face(v), label: label(v), on: same(v), message: send(message(v)) }).collect()
    };
    let interval = zentra_core::timeframe_to_ms(&app.engine.timeframe) as f64;
    let (options, current) = choices(d, interval);
    let chips = |shape: Option<&'static Shape>| -> Vec<Choice> {
        let named = |l: &str| if t.id == "dedekind" { format!("n={l}") } else { l.to_string() };
        options.iter().map(|&(v, l)| Choice { face: shape.map(Face::Shape), label: named(l), on: s.choice.as_deref() == Some(v) || named(l) == current, message: send(M::Choice(v)) }).collect()
    };
    let size_names = [msg("drawing.option.small", "Small"), msg("drawing.option.normal", "Normal"), msg("drawing.option.large", "Large"), msg("drawing.option.huge", "Huge")];
    let marker = matches!(t.id, "icon" | "flag-mark") && !multi;
    let position = matches!(t.id, "position" | "shortposition");
    let line_color = msg("drawing.bar.lineColor", "Line color");
    let mut out = Vec::new();
    if !multi {
        let trigger = icon(&glyphs::TEMPLATE_ADD, msg("drawing.bar.templates", "Templates"), open == Some(Popover::Templates), toggle(Popover::Templates), p);
        let body = (open == Some(Popover::Templates)).then(|| templates(app, t, p));
        out.push((controls::popover(trigger, body, toggle(Popover::Templates)), 30.0));
    }
    if marker {
        let stamp = |g: &str| Face::Letters(g.to_string(), 15.0, false);
        let list = options.iter().map(|&(v, l)| Choice { face: Some(stamp(l)), label: String::new(), on: l == current, message: send(M::Choice(v)) }).collect();
        out.push(pick(Some(stamp(&current)), None, Popover::Choice, msg("drawing.bar.icon", "Icon"), list));
        let now = s.marker_size.unwrap_or(1.0);
        let steps = [16.0 / 22.0, 1.0, 32.0 / 22.0, 2.0];
        let dot = |i: usize| Face::Letters("●".into(), NAMED_SIZES[i] + 4.0, false);
        let at = steps.iter().position(|v| (v - now).abs() < 0.05).unwrap_or(1);
        let list = steps.iter().enumerate().map(|(i, &v)| Choice { face: Some(dot(i)), label: size_names[i].into(), on: i == at, message: send(M::MarkerSize(v)) }).collect();
        out.push(pick(Some(dot(at)), None, Popover::Size, msg("drawing.bar.iconSize", "Icon size"), list));
    }
    if t.id == "magnifier" && !multi {
        out.push(pick(None, Some(current.clone()), Popover::Choice, msg("drawing.bar.lowerTimeframe", "Lower timeframe"), chips(None)));
        out.push(ink(&glyphs::FILL, color_of(&s.profit_color, app.view_state.palette.body_up), Popover::FillUp, "profitColor", msg("drawing.bar.upCandles", "Up candles")));
        out.push(ink(&glyphs::FILL, color_of(&s.stop_color, app.view_state.palette.body_down), Popover::FillDown, "stopColor", msg("drawing.bar.downCandles", "Down candles")));
    }
    // Free text and the price label take a point size, the other labels one of four names.
    let text_size = || {
        let now = s.font_size.unwrap_or(14.0);
        let letter = |size: f32| Some(Face::Letters("T".into(), size + 2.0, false));
        let (face, list) = if matches!(t.id, "text" | "price-label") {
            (letter(sample_size(now)), numbers(&drawing_dialog::TEXT_SIZES, Some(now), &|v| letter(sample_size(v)), |v| format!("{v}"), M::TextSize))
        } else {
            let steps = [12.0, 14.0, 18.0, 24.0];
            let at = steps.iter().position(|v| *v >= now).unwrap_or(3);
            let list = steps.iter().enumerate().map(|(i, &v)| Choice { face: letter(NAMED_SIZES[i]), label: size_names[i].into(), on: i == at, message: send(M::TextSize(v)) }).collect();
            (letter(NAMED_SIZES[at]), list)
        };
        pick(face, None, Popover::TextSize, msg("drawing.bar.textSize", "Text size"), list)
    };
    let styles = [("solid", msg("drawing.option.solid", "Solid")), ("dashed", msg("drawing.option.dashed", "Dashed")), ("dotted", msg("drawing.option.dotted", "Dotted"))];
    let line = |style: &str| Some(Face::Line(2.0, style.to_string()));
    if position && !multi {
        out.push(ink(&glyphs::TYPE, color_of(&s.text_color, Color::WHITE), Popover::TextColor, "textColor", msg("drawing.bar.textColor", "Text color")));
        out.push(ink(&glyphs::FILL, color_of(&s.profit_color, p.bull), Popover::FillUp, "profitColor", msg("drawing.bar.profitZone", "Profit zone")));
        out.push(ink(&glyphs::FILL, color_of(&s.stop_color, p.bear), Popover::FillDown, "stopColor", msg("drawing.bar.lossZone", "Loss zone")));
        out.push(square(&glyphs::ORDER, msg("drawing.bar.limitOrder", "Create limit order"), false, send(M::LimitOrder)));
        out.push(text_size());
    }
    let toggled = |key: &'static str, on: bool| send(M::Set(key, serde_json::json!(!on)));
    // A picker of the dash of the line a key styles.
    let dash = |key: &'static str, which: Popover| {
        let current = s.word(key, "solid").to_string();
        let list = styles.iter().map(|&(v, l)| Choice { face: line(v), label: l.into(), on: v == current, message: send(M::Set(key, v.into())) }).collect();
        pick(line(&current), None, which, msg("drawing.bar.lineStyle", "Line style"), list)
    };
    // The colour of a key held beside the drawing's own.
    let own = |key: &str, fallback: Color| color_of(&rows::value_of(s, key).and_then(|v| v.as_str().map(str::to_string)), fallback);
    if t.id == "regression-trend" && !multi {
        let lines = [("midColor", "midStyle", Popover::Color, Popover::Line), ("upperColor", "upperStyle", Popover::TextColor, Popover::Size), ("lowerColor", "lowerStyle", Popover::Fill, Popover::Count)];
        for (color, style, at, line) in lines {
            out.push(ink(&glyphs::BRUSH_INK, own(color, p.text_muted), at, color, line_color));
            out.push(dash(style, line));
        }
        out.push(ink(&glyphs::FILL, own("upperFill", p.bull), Popover::FillUp, "upperFill", msg("drawing.regression.upperFill", "Upper fill")));
        out.push(ink(&glyphs::FILL, own("lowerFill", p.bear), Popover::FillDown, "lowerFill", msg("drawing.regression.lowerFill", "Lower fill")));
        let on = s.flag("showR2", true);
        let r2: Element<'a, Message> = button(container(text("R²").size(12).color(p.text_muted)).center(Length::Fill))
            .width(30)
            .height(30)
            .padding(0)
            .style(controls::face(p, on.then_some(pressed(p)), p.text, Color::TRANSPARENT, 5.0))
            .on_press(toggled("showR2", on))
            .into();
        out.push((tip(r2, msg("drawing.regression.showR2", "Show R²"), p), 30.0));
        return out;
    }
    if t.id == "anchored-vwap" && !multi {
        out.push(ink(&glyphs::BRUSH_INK, color_of(&s.color, p.accent), Popover::Color, "color", line_color));
        out.push(dash("lineStyle", Popover::Line));
        let now = s.number("multiplier", 1.0);
        let bands = || Some(Face::Shape(&glyphs::BANDS));
        let list = numbers(&[1.0, 2.0, 3.0], Some(now), &|_| bands(), |v| format!("{v}σ"), |v| M::Set("multiplier", serde_json::json!(v)));
        out.push(pick(bands(), Some(format!("{now}σ")), Popover::Count, msg("drawing.vwap.multiplier", "Band multiplier"), list));
        out.push(ink(&glyphs::BRUSH_INK, own("upperColor", p.text_muted), Popover::FillUp, "upperColor", msg("drawing.vwap.upper", "Upper band color")));
        out.push(ink(&glyphs::BRUSH_INK, own("lowerColor", p.text_muted), Popover::FillDown, "lowerColor", msg("drawing.vwap.lower", "Lower band color")));
        out.push(ink(&glyphs::FILL, own("bandFill", p.text_muted), Popover::Fill, "bandFill", msg("drawing.vwap.fill", "Band fill")));
        return out;
    }
    // Levels carry their own colours; these tools set the widths and the text sizes instead.
    let levelled = (t.id.starts_with("fib-") && t.id != "fib-spiral") || matches!(t.id, "gann-fan" | "gann-box" | "gann-square");
    let bare = levelled || matches!(t.id, "date-price-range" | "fvg" | "fixed-range-vp" | "text");
    // Tools coloured by what they find have no line colour of their own.
    let no_brush = matches!(t.id, "order-block" | "anchored-vp");
    if has(COLOR) && !no_brush && !bare && !position {
        out.push(ink(&glyphs::BRUSH_INK, color_of(&s.color, if t.id == "magnifier" { zentra_chart::ink_on(p.bg) } else { p.accent }), Popover::Color, "color", line_color));
    }
    if (has(FILL) && !bare && !t.id.ends_with("pitchfork")) || matches!(t.id, "arc" | "curve" | "price-label") {
        // Harmonics are shaded red whatever their line's colour.
        let shade = if t.group == Group::Harmonics { parse_hex_color("#f23645", p.bear) } else { color_of(&s.color, p.accent) };
        let fill = color_of(&s.fill_color, shade);
        let fill = Color { a: fill.a * if fill.a == 1.0 { s.fill_opacity.unwrap_or(1.0) as f32 } else { 1.0 }, ..fill };
        out.push(ink(&glyphs::FILL, fill, Popover::Fill, "fillColor", msg("drawing.bar.fill", "Fill")));
    }
    let lettered = rows::tabs(t.id).contains(&Tab::Text) && !position && !matches!(t.id, "price-label" | "price-note" | "date-price-range") && !levelled;
    if (t.id == "text" || (has(TEXT) && !matches!(t.id, "price-label" | "price-note")) || lettered) && !multi {
        out.push(square(&glyphs::TYPE, msg("drawing.bar.text", "Text"), app.drawing_ui.text_panel.is_some(), send(M::EditText)));
    }
    let framed = levelled || matches!(t.id, "callout" | "comment" | "price-label" | "date-price-range");
    if t.id == "highlighter" && !multi {
        let typed = app.drawing_ui.settings_typed("markerWidth").unwrap_or_else(|| format!("{}", s.line_width.unwrap_or(14.0)));
        let field = controls::field("", &typed, |v| send(M::Typed("markerWidth", v)), p).size(13).padding([5, 8]).width(56);
        out.push((tip(field, msg("drawing.bar.lineWidth", "Line width"), p), 56.0));
    } else if has(WIDTH) || framed {
        let widths = [1.0, 2.0, 3.0, 4.0];
        let sample = |v: f64| Some(Face::Line(v as f32, String::new()));
        let list = numbers(&widths, s.line_width, &|v| sample(v), |v| format!("{v}px"), M::Width);
        // Several drawings that disagree show a dash.
        let face = s.line_width.map_or_else(|| Some(Face::Letters("—".into(), 15.0, false)), sample);
        out.push(pick(face, s.line_width.map(|w| format!("{w}px")), Popover::Width, msg("drawing.bar.lineWidth", "Line width"), list));
    }
    if (has(DASH) || framed) && t.id != "highlighter" {
        let list = styles.iter().map(|&(v, l)| Choice { face: line(v), label: l.into(), on: s.line_style.as_deref() == Some(v), message: send(M::LineStyle(v)) }).collect();
        let face = s.line_style.as_deref().map_or_else(|| Some(Face::Letters("—".into(), 15.0, false)), line);
        out.push(pick(face, None, Popover::Line, msg("drawing.bar.lineStyle", "Line style"), list));
    }
    if multi {
        return out;
    }
    if levelled {
        let names = ["small", "normal", "large", "huge"];
        let mut sizes = |key: &'static str, word: &'static str, grow: f32, bold: bool, usual: &'static str, which, label| {
            let sample = |i: usize| Some(Face::Letters(word.into(), NAMED_SIZES[i] + grow, bold));
            let at = names.iter().position(|n| *n == s.word(key, usual)).unwrap_or(1);
            let list = names.iter().enumerate().map(|(i, &v)| Choice { face: sample(i), label: size_names[i].into(), on: i == at, message: send(M::Set(key, v.into())) }).collect();
            out.push(pick(sample(at), None, which, label, list));
        };
        sizes("numbersSize", "12", -1.0, true, "small", Popover::Count, msg("drawing.fib.numbers", "Numbers"));
        sizes("labelsSize", "T", 2.0, false, "normal", Popover::TextSize, msg("drawing.fib.labels", "Labels"));
    }
    if t.id == "date-price-range" {
        for (key, shape, name) in [("showPrice", &glyphs::UPDOWN, msg("drawing.settings.showPrice", "Show price")), ("showDate", &glyphs::LEFTRIGHT, msg("drawing.settings.showDate", "Show date"))] {
            let on = s.flag(key, true);
            out.push(square(shape, name, on, toggled(key, on)));
        }
    }
    if matches!(t.id, "note" | "signpost" | "price-note" | "callout" | "comment" | "price-label" | "text" | "date-price-range") {
        out.push(ink(&glyphs::TYPE, color_of(&s.text_color, p.text_muted), Popover::TextColor, "textColor", msg("drawing.bar.textColor", "Text color")));
        out.push(text_size());
    }
    if matches!(t.id, "price-note" | "price-label") {
        out.push(square(&glyphs::BOLD, msg("drawing.bar.bold", "Bold"), s.bold == Some(true), send(M::Bold)));
        out.push(square(&glyphs::ITALIC, msg("drawing.bar.italic", "Italic"), s.italic == Some(true), send(M::Italic)));
    }
    if t.id == "dedekind" {
        out.push(pick(Some(Face::Shape(&glyphs::TILES)), Some(current.clone()), Popover::Choice, msg("drawing.bar.maxCurvature", "Max curvature"), chips(Some(&glyphs::TILES))));
    }
    if matches!(t.id, "supersonic" | "golden-supersonic") {
        let cone = || Some(Face::Shape(&glyphs::MACH));
        let body = numbers(&[1.5, 2.0, 3.0, 4.0], s.mach.or(Some(2.0)), &|_| cone(), |v| format!("M={v}"), M::Mach);
        out.push(pick(cone(), Some(format!("M={}", s.mach.unwrap_or(2.0))), Popover::Mach, msg("drawing.bar.machNumber", "Mach number"), body));
    }
    if matches!(t.id, "sonic" | "supersonic") {
        let waves = || Some(Face::Shape(&glyphs::RINGS));
        let count = crate::state::drawing_app::rows::waves_of(d);
        let body = numbers(&[3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0], Some(count as f64), &|_| waves(), |v| format!("{v}"), |v| M::Count(v as u32));
        out.push(pick(waves(), Some(count.to_string()), Popover::Count, msg("drawing.bar.waves", "Waves"), body));
    }
    out
}

fn toolbar<'a>(app: &'a App, d: Drawing, t: &'static Tool, fields: u8, multi: bool) -> (Element<'a, Message>, f32) {
    let p = app.view_state.ui;
    let open = app.drawing_ui.popover.filter(|_| app.drawing_ui.settings.is_none());
    let mut bar = Row::new().spacing(2).align_y(Alignment::Center);
    // Padding, the grip, the separator, and lock, delete and more.
    let mut width = 10.0 + 30.0 + 2.0 + 9.0 + 3.0 * 32.0;
    for (item, w) in items(app, &d, t, fields, multi) {
        width += w + 2.0;
        bar = bar.push(item);
    }
    let line = container(Space::new().width(1).height(18)).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() });
    bar = bar.push(container(line).padding([0, 3]));
    let position = matches!(t.id, "position" | "shortposition");
    if !multi {
        bar = bar.push(icon(&glyphs::SETTINGS, msg("drawing.bar.settings", "Settings"), false, send(M::OpenSettings), p));
        width += 32.0;
        if position {
            bar = bar.push(icon(&glyphs::ALERT, msg("drawing.bar.createAlert", "Create alert"), false, send(M::CreateAlert), p));
            width += 32.0;
        }
    }
    let lock = if d.locked { &glyphs::LOCK } else { &glyphs::UNLOCK };
    let trash = controls::icon_button(&glyphs::TRASH, 30.0, 21.0, p.down_text, false, Some(send(M::Remove(d.id.clone()))), p);
    let more = icon(&glyphs::MORE, msg("drawing.bar.more", "More"), open == Some(Popover::More), send(M::Popover(Popover::More)), p);
    let body = (open == Some(Popover::More)).then(|| {
        let rows = [
            (&glyphs::CLONE, msg("drawing.bar.duplicate", "Duplicate"), M::Duplicate),
            (&glyphs::FRONT, msg("drawing.bar.bringToFront", "Bring to front"), M::Front),
            (&glyphs::BACK, msg("drawing.bar.sendToBack", "Send to back"), M::Back),
            (&glyphs::RESET, msg("drawing.bar.resetSettings", "Reset settings"), M::ResetDefault),
        ];
        let width = rows.iter().map(|r| controls::text_width(r.1, 13.0) + 47.0).fold(150.0, f32::max).ceil();
        let list = rows.into_iter().fold(column![].spacing(1), |c, (shape, label, m)| {
            let line = row![container(glyphs::glyph(shape, 18.0, p.text)).center_x(20), text(label).size(13).wrapping(text::Wrapping::None)].spacing(9).align_y(Alignment::Center);
            c.push(button(line).width(width).padding([6, 9]).style(controls::face(p, None, p.text, Color::TRANSPARENT, 5.0)).on_press(send(m)))
        });
        popover_panel(list, 4.0, p)
    });
    bar = bar
        .push(icon(lock, msg("drawing.bar.lock", "Lock"), d.locked, send(M::ToggleLocked(d.id.clone())), p))
        .push(tip(trash, msg("drawing.bar.delete", "Delete"), p))
        .push(controls::popover(more, body, send(M::Popover(Popover::More))));
    (bar.into(), width)
}

fn name_dialog<'a>(app: &'a App, t: &Tool) -> Element<'a, Message> {
    let p = app.view_state.ui;
    let Some(state) = &app.drawing_ui.template_name else { return Space::new().into() };
    let button_of = |label: &'static str, message: Option<M>| controls::outline_button(label, message.map(send), p);
    let body = if state.replace {
        let question = msg("drawing.template.replace", "A template named {name} already exists. Replace it?").replace("{name}", state.name.trim());
        column![
            text(msg("drawing.template.confirmation", "Confirmation")).size(15),
            text(question).size(13),
            row![
                Space::new().width(Length::Fill),
                button_of(msg("drawing.template.no", "No"), Some(M::TemplateAnswer(false))),
                button_of(msg("drawing.template.yes", "Yes"), Some(M::TemplateAnswer(true))),
            ]
            .spacing(8),
        ]
    } else {
        let typed = state.name.trim().to_lowercase();
        let saved = app.view_state.drawings.manager.settings.named.get(t.id);
        let matches = saved.into_iter().flatten().filter(|(n, _)| typed.is_empty() || n.to_lowercase().contains(&typed)).take(6);
        let names = matches.fold(column![], |c, (name, _)| c.push(menu_row(name.clone(), send(M::TemplateNamed(name.clone())), p)));
        column![
            text(msg("drawing.template.saveTitle", "Save drawing template")).size(15),
            text(msg("drawing.template.newName", "New template name")).size(12).color(p.text_muted),
            text_input("", &state.name).on_input(|v| send(M::TemplateNamed(v))).on_submit(send(M::TemplateSubmit)).size(13),
            names,
            row![
                Space::new().width(Length::Fill),
                button_of(msg("drawing.settings.cancel", "Cancel"), Some(M::TemplateCancel)),
                button_of(msg("drawing.template.saveButton", "Save"), (!typed.is_empty()).then_some(M::TemplateSubmit)),
            ]
            .spacing(8),
        ]
    };
    let boxed = container(body.spacing(10)).width(320).padding(14).style(controls::popup(p, p.strong, 6.0));
    let outside = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(send(M::TemplateCancel));
    iced::widget::stack![opaque(outside), container(opaque(boxed)).center(Length::Fill)].into()
}

/// The test of the toolbar's place.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::drawing_app::with_field;

    #[test]
    fn the_bar_opens_over_the_handles_and_stays_inside() {
        assert_eq!(place(None, Some((200.0, 300.0, 400.0)), 100.0, (800.0, 600.0)), (150.0, 250.0));
        assert_eq!(place(None, Some((200.0, 20.0, 90.0)), 100.0, (800.0, 600.0)), (150.0, 100.0));
        assert_eq!(place(Some((900.0, -5.0)), None, 100.0, (800.0, 600.0)), (696.0, 4.0));
    }

    #[test]
    fn several_drawings_share_only_what_is_equal() {
        let mut a = Drawing::new("trendline", Vec::new());
        a.style = with_field(&a.style, "color", &serde_json::json!("#ff0000"));
        a.style.line_width = Some(2.0);
        let mut b = a.clone();
        b.style.line_width = Some(3.0);
        let out = common(&[&a, &b]);
        assert_eq!(out.style.color.as_deref(), Some("#ff0000"));
        assert_eq!(out.style.line_width, None);
    }
}
