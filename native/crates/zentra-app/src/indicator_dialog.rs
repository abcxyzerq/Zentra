//! An indicator's settings (also the volume's and a canvas chart's): one "Inputs" tab, groups
//! under their headings, inputs that share a row, and the footer of the drawing dialog.

use iced::widget::{Column, Row, Space, column, container, mouse_area, opaque, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Padding, Point, Size, Vector};
use serde_json::Value;
use zentra_chart::{ChartPalette, parse_hex_color};
use zentra_workspace::settings::{Input, Kind, SOURCES};

use crate::icons::button::{self, button};
use crate::drawing_view::drawing_dialog::{hex, ok_button, rule, swatch, tab_button};
use crate::i18n::{LANGUAGES, msg, translated};
use crate::icons::controls;
use crate::state::dialogs::{DialogMsg as D, SettingsDialog};
use crate::state::{App, ChartTypeOption, Message};
use crate::ui::colour_picker::color_picker;

const WIDE: f32 = 380.0;
/// Border, header, tab strip, their rules and the footer.
const CHROME: f32 = 166.0;
const TIMEFRAMES: [&str; 10] = ["1", "5", "15", "30", "45", "60", "120", "240", "D", "W"];

fn send(m: D) -> Message {
    Message::Dialog(m)
}

fn set(key: &str, value: impl Into<Value>) -> Message {
    send(D::Set(key.into(), value.into()))
}

/// A title is `group\u{1}title` for an indicator; a chart setting's is translated by its key.
fn title(input: &Input) -> String {
    if let Some((_, title)) = input.title.split_once('\u{1}') {
        return translated(&format!("study.input.{title}")).unwrap_or(title).to_string();
    }
    translated(&format!("setting.{}", input.key)).map_or_else(|| input.title.clone(), str::to_string)
}

fn group(input: &Input) -> &str {
    input.title.split_once('\u{1}').map_or("", |g| g.0)
}

fn timeframe_label(tf: &str) -> String {
    match tf.parse::<u32>() {
        Ok(1) => msg("indicator.timeframe.minute", "1 minute").into(),
        Ok(n) if n < 60 => format!("{n} {}", msg("indicator.timeframe.minutes", "minutes")),
        Ok(60) => msg("indicator.timeframe.hour", "1 hour").into(),
        Ok(n) => format!("{} {}", n / 60, msg("indicator.timeframe.hours", "hours")),
        Err(_) if tf == "D" || tf == "1D" => msg("indicator.timeframe.day", "1 day").into(),
        Err(_) if tf == "W" || tf == "1W" => msg("indicator.timeframe.week", "1 week").into(),
        Err(_) => tf.into(),
    }
}

fn choice_label(key: &str, value: &str) -> String {
    match (key, value) {
        ("language", id) => LANGUAGES.iter().find(|l| l.0 == id).map_or(id, |l| l.1).to_string(),
        ("theme", "dark") => msg("setting.theme.dark", "Dark").into(),
        ("theme", "light") => msg("setting.theme.light", "Light").into(),
        ("priceScale", "linear") => msg("toolbar.scale.linear", "Linear").into(),
        ("priceScale", "logarithmic") => msg("toolbar.scale.log", "Log").into(),
        ("priceScale", "percentage") => msg("toolbar.scale.percent", "%").into(),
        ("priceScale", "indexed") => msg("toolbar.scale.indexed", "Idx").into(),
        ("priceStyle", id) => match zentra_core::ChartType::from_id(id) {
            Some(t) => ChartTypeOption(t).to_string(),
            None => id.into(),
        },
        _ => translated(&format!("study.option.{value}")).map_or_else(
            || {
                let mut c = value.chars();
                // Sources are stored in lower case: "close" reads "Close".
                match c.next() {
                    Some(first) if SOURCES.contains(&value) => first.to_uppercase().chain(c).collect(),
                    _ => value.into(),
                }
            },
            str::to_string,
        ),
    }
}

/// The inputs of each row, under the heading of each group.
pub fn layout(schema: &[Input]) -> Vec<(&str, Vec<Vec<&Input>>)> {
    let mut out: Vec<(&str, Vec<Vec<&Input>>)> = Vec::new();
    for input in schema {
        let name = group(input);
        if out.last().is_none_or(|g| g.0 != name) {
            out.push((name, Vec::new()));
        }
        let Some((_, rows)) = out.last_mut() else { continue };
        match rows.last_mut() {
            Some(row) if !input.inline.is_empty() && row[0].inline == input.inline => row.push(input),
            _ => rows.push(vec![input]),
        }
    }
    out
}

struct Build<'a> {
    app: &'a App,
    d: &'a SettingsDialog,
    p: ChartPalette,
    /// The width of the label column.
    labels: f32,
}

impl<'a> Build<'a> {
    fn text(&self, content: String) -> iced::widget::Text<'a> {
        text(content).size(14).color(self.p.text.scale_alpha(0.9)).wrapping(text::Wrapping::None)
    }

    fn pop(&self, key: &str, face: Element<'a, Message>, body: impl FnOnce() -> Element<'a, Message>) -> Element<'a, Message> {
        let body = (self.d.open.as_deref() == Some(key)).then(body);
        controls::popover(face, body, send(D::Popover(key.into())))
    }

    fn select(&self, key: &str, chosen: &str, options: Vec<(String, String)>) -> Element<'a, Message> {
        let shown = options.iter().find(|o| o.1 == chosen).map_or(chosen, |o| o.0.as_str());
        let open = self.d.open.as_deref() == Some(key);
        let face = controls::select_face(shown, 100.0, open, send(D::Popover(key.into())), self.p);
        let p = self.p;
        self.pop(key, face, || {
            let list = options.into_iter().map(|(label, value)| {
                let on = value == chosen;
                (label, on, set(key, value))
            });
            controls::select_list(list.collect(), 100.0, p)
        })
    }

    fn swatch(&self, key: &str, current: &str) -> Element<'a, Message> {
        let color = parse_hex_color(current, self.p.accent);
        let inside = swatch(color, 18.0, 3.0);
        let face: Element<'a, Message> = button(container(inside).center(Length::Fill))
            .width(26)
            .height(26)
            .padding(0)
            .style(controls::face(self.p, None, self.p.text, self.p.strong, 6.0))
            .on_press(send(D::Popover(key.into())))
            .into();
        let typed = self.d.typed.get("hex").cloned().unwrap_or_else(|| hex(color));
        let (app, p) = (self.app, self.p);
        let key_owned = key.to_string();
        self.pop(key, face, move || {
            let picker = color_picker(color, &app.colours, typed, move |v| set(&key_owned, v), |v| send(D::Typed("hex".into(), v)), p);
            opaque(container(picker).padding(10).style(controls::popup(p, p.border, 6.0)))
        })
    }

    fn field(&self, key: String, shown: &str, width: f32) -> Element<'a, Message> {
        let typed = self.d.typed.get(&key).map_or(shown, String::as_str);
        controls::field("", typed, move |v| send(D::Typed(key.clone(), v)), self.p).width(width).into()
    }

    /// One end of a session: the time typed, or picked from every half hour.
    fn time(&self, key: &str, ends: [String; 2], half: usize) -> Element<'a, Message> {
        let name = format!("{key}#{half}");
        let clock = |t: &str| if t.len() == 4 && t.is_ascii() { format!("{}:{}", &t[..2], &t[2..]) } else { t.to_string() };
        let face = button(container(text("◷").size(14).color(self.p.text.scale_alpha(0.55))).center(Length::Fill))
            .width(22)
            .height(34)
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(send(D::Popover(name.clone())));
        let p = self.p;
        let key = key.to_string();
        let shown = clock(&ends[half]);
        let list = self.pop(&name, face.into(), move || {
            let times = (0..48).map(|i| {
                let t = format!("{:02}{:02}", i / 2, (i % 2) * 30);
                let mut next = ends.clone();
                let on = next[half] == t;
                let label = clock(&t);
                next[half] = t;
                (label, on, set(&key, next.join("-")))
            });
            controls::select_list(times.collect(), 86.0, p)
        });
        row![self.field(name, &shown, 64.0), list].align_y(Alignment::Center).into()
    }

    fn control(&self, input: &'a Input) -> Element<'a, Message> {
        let key = input.key.as_str();
        let value = self.d.form.get(key);
        let word = value.and_then(Value::as_str).unwrap_or_default();
        let pick = |options: &[&str]| {
            self.select(key, word, options.iter().map(|&v| (choice_label(key, v), v.to_string())).collect())
        };
        match &input.kind {
            Kind::Choice(options) => pick(&options.iter().map(String::as_str).collect::<Vec<_>>()),
            Kind::Source => pick(&SOURCES),
            Kind::Timeframe => {
                let mut list: Vec<&str> = TIMEFRAMES.to_vec();
                if !list.contains(&word) {
                    list.push(word);
                }
                self.select(key, word, list.into_iter().map(|v| (timeframe_label(v), v.to_string())).collect())
            }
            Kind::Colour => self.swatch(key, word),
            Kind::Session => {
                let (a, b) = word.split_once('-').unwrap_or((word, ""));
                let ends = [a.to_string(), b.to_string()];
                row![self.time(key, ends.clone(), 0), self.time(key, ends, 1)].spacing(6).into()
            }
            _ => {
                let shown = self.d.typed.get(key).cloned().unwrap_or_default();
                self.field(input.key.clone(), &shown, 100.0)
            }
        }
    }

    /// A row's controls and how wide they come out.
    fn line(&self, inputs: &[&'a Input]) -> (Element<'a, Message>, f32) {
        let mut line = Row::new().spacing(12).align_y(Alignment::Center);
        let mut width = -12.0;
        for (i, &input) in inputs.iter().enumerate() {
            let name = title(input);
            if input.kind == Kind::Bool {
                let on = self.d.form.get(&input.key).and_then(Value::as_bool).unwrap_or(false);
                let tick = controls::checkbox(on, "", Some(set(&input.key, !on)), self.p);
                let mut boxed = row![tick].spacing(8).align_y(Alignment::Center);
                width += 20.0 + 12.0;
                if !name.is_empty() {
                    width += 8.0 + controls::text_width(&name, 14.0);
                    boxed = boxed.push(self.text(name));
                }
                line = line.push(boxed);
                continue;
            }
            let mut named = Row::new().spacing(8).align_y(Alignment::Center);
            if !name.is_empty() {
                if i == 0 {
                    width += self.labels + 16.0;
                    line = line.push(container(self.text(name)).width(self.labels + 4.0));
                } else {
                    width += controls::text_width(&name, 14.0) + 8.0;
                    named = named.push(self.text(name));
                }
            }
            width += 12.0
                + match input.kind {
                    Kind::Colour => 26.0,
                    Kind::Session => 178.0,
                    _ => 100.0,
                };
            line = line.push(named.push(self.control(input)));
        }
        if let Some(hint) = inputs.iter().map(|i| &i.hint).find(|h| !h.is_empty()) {
            let shown = translated(&format!("study.hint.{hint}")).unwrap_or(hint);
            let mark = container(text("i").size(12).font(controls::semibold()).color(self.p.text_muted))
                .center_x(18)
                .center_y(18)
                .style(|_| container::Style { background: Some(Color { a: 0.06, ..Color::WHITE }.into()), border: iced::Border { radius: 9.0.into(), ..Default::default() }, ..Default::default() });
            line = line.push(controls::tip(mark, shown, iced::widget::tooltip::Position::Top, self.p));
            width += 12.0 + 18.0;
        }
        (line.into(), width)
    }
}

pub fn view<'a>(app: &'a App, d: &'a SettingsDialog, window: Size, drag: Vector, p: ChartPalette) -> Element<'a, Message> {
    let groups = layout(&d.form.schema);
    let labels = groups
        .iter()
        .flat_map(|g| &g.1)
        .filter(|r| r[0].kind != Kind::Bool)
        .map(|r| controls::text_width(&title(r[0]), 14.0))
        .fold(0.0, f32::max);
    let b = Build { app, d, p, labels };
    let mut body = Column::new().spacing(16);
    let mut wide = WIDE - 42.0;
    let mut tall = 16.0;
    for (n, (name, rows)) in groups.into_iter().enumerate() {
        if !name.is_empty() {
            let shown = translated(&format!("study.group.{name}")).unwrap_or(name);
            let top = if n == 0 { 4.0 } else { 20.0 };
            body = body.push(container(controls::caption(shown, 11.0, controls::semibold(), p.text_muted, 0.55)).padding(Padding { top, bottom: 8.0, ..Padding::ZERO }));
            tall += top + 38.0;
        }
        for inputs in rows {
            tall += if inputs.iter().all(|i| matches!(i.kind, Kind::Colour | Kind::Bool)) { 42.0 } else { 50.0 };
            let (line, width) = b.line(&inputs);
            wide = f32::max(wide, width);
            body = body.push(line);
        }
    }
    let width = (wide + 42.0).min(window.width - 8.0);
    // The dialog never takes more than 82 % of the window's height; the rows scroll.
    let most_body = (window.height * 0.82 - CHROME).max(80.0);
    let height = CHROME + tall.min(most_body);
    let at = crate::ui::views::reachable(Point::new((window.width - width) / 2.0, (window.height - height) / 2.0) + drag, window);
    let heading = container(text(d.title.as_str()).size(20).font(controls::semibold()).color(p.bright)).width(Length::Fill).center_y(66).padding([0, 20]);
    let header = row![
        mouse_area(heading).interaction(iced::mouse::Interaction::Move).on_press(Message::DialogGrab),
        controls::close_button(30.0, send(D::Ok), p),
        Space::new().width(20),
    ]
    .align_y(Alignment::Center);
    let footer = row![
        controls::outline_button(msg("dialog.resetDefaults", "Reset defaults"), Some(send(D::Reset)), p),
        Space::new().width(Length::Fill),
        controls::outline_button(msg("drawing.settings.cancel", "Cancel"), Some(send(D::Cancel)), p),
        ok_button(34.0, 14.0, send(D::Ok), p),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let scroll = scrollable(container(body).padding([16, 20]).width(Length::Fill)).direction(controls::scrollbar()).style(controls::scroll_style(p));
    let content = column![
        header,
        container(tab_button(msg("drawing.settings.inputs", "Inputs"), true, Message::Dialog(D::Popover(String::new())), p)).padding([0, 20]),
        rule(p),
        container(scroll).max_height(most_body),
        rule(p),
        container(footer).padding([16, 20]),
    ];
    let panel = container(content).width(width).padding(1).style(controls::popup(p, p.strong, 10.0));
    let outside = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill)).on_press(send(D::Ok));
    iced::widget::stack![opaque(outside), controls::placed(opaque(panel), at)].width(Length::Fill).height(Length::Fill).into()
}
