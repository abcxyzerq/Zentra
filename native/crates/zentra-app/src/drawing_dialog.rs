//! A drawing's settings: Inputs, Style, Text, Coordinates and Visibility. Every change shows at
//! once; OK and the cross keep it, Cancel and Escape restore the drawing.

use iced::widget::canvas::{self, Canvas};
use iced::widget::{Column, Space, column, container, mouse_area, opaque, row, scrollable, text, text_editor};
use iced::{Alignment, Color, Element, Length};
use serde_json::{Value, json};
use zentra_chart::{ChartPalette, parse_hex_color};
use zentra_drawings::tools::{POSITION_STATS, SHOW_ON, choices, retracement_set};
use zentra_drawings::{Drawing, Level, Tool};

use super::drawing_bar;
use crate::icons::button::{self, button};
use crate::i18n::msg;
use crate::icons::controls;
use crate::icons::glyphs::{self, glyph};
use crate::state::drawing_app::{DrawingMsg as M, Grab, Popover, SettingsBox, Tab};
use crate::state::{App, Message};
use crate::ui::colour_picker::color_picker_body;

use crate::state::drawing_app::rows;
pub use rows::tabs;
use rows::{Parts, Row, is_position};

const WIDE: f32 = 360.0;
/// A row's width, and what its label leaves for the controls.
const ROW: f32 = 326.0;
const CONTROL: f32 = 222.0;
/// Between the rows of a block.
const GAP: f32 = 6.0;

pub const LEVEL_KEYS: [&str; 24] = ["l0", "l1", "l2", "l3", "l4", "l5", "l6", "l7", "l8", "l9", "l10", "l11", "l12", "l13", "l14", "l15", "l16", "l17", "l18", "l19", "l20", "l21", "l22", "l23"];
pub const LEVEL_COLORS: [&str; 24] = ["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9", "c10", "c11", "c12", "c13", "c14", "c15", "c16", "c17", "c18", "c19", "c20", "c21", "c22", "c23"];
/// The point sizes a text can take.
pub const TEXT_SIZES: [f64; 13] = [8.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 22.0, 24.0, 28.0, 32.0, 40.0];
const TIME_KEYS: [&str; 7] = ["Time level 0", "Time level 0.25", "Time level 0.382", "Time level 0.5", "Time level 0.618", "Time level 0.75", "Time level 1"];

fn send(m: M) -> Message {
    Message::Drawing(m)
}

pub fn hex(c: Color) -> String {
    let [r, g, b, a] = c.into_rgba8();
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

fn set(key: &'static str, value: impl Into<Value>) -> Message {
    send(M::Set(key, value.into()))
}

struct Build<'a, 'd> {
    app: &'a App,
    d: &'d Drawing,
    state: &'a SettingsBox,
    p: ChartPalette,
}

impl<'a> Build<'a, '_> {
    /// A button with a popover under it, keyed for the open state.
    fn pop(&self, key: &'static str, face: Element<'a, Message>, body: impl FnOnce() -> Element<'a, Message>) -> Element<'a, Message> {
        let which = Popover::Dialog(key);
        let body = (self.app.drawing_ui.popover == Some(which)).then(body);
        controls::popover_far(face, body, send(M::Popover(which)), false)
    }

    /// The ground of a chosen switch, chip or segment.
    fn active(&self) -> Color {
        Color { a: 0.12, ..self.p.text_muted }
    }

    /// A button that is on or off: filled without a frame, or framed.
    fn toggle(&self, on: bool, radius: f32) -> impl Fn(&iced::Theme, button::Status) -> button::Style + use<> {
        let p = self.p;
        let edge = if on { Color::TRANSPARENT } else { p.strong };
        controls::face(p, on.then_some(self.active()), self.ink(on), edge, radius)
    }

    fn picker_body(&self, key: &'static str, current: Color) -> Element<'a, Message> {
        let typed = self.state.typed.get("hex").cloned().unwrap_or_else(|| hex(current));
        color_picker_body(current, &self.app.colours, typed, move |v| set(key, v), |v| send(M::Typed("hex", v)), self.p)
    }

    fn picker(&self, key: &'static str, current: Color) -> Element<'a, Message> {
        opaque(container(self.picker_body(key, current)).padding(11).style(controls::popup(self.p, self.p.border, 6.0)))
    }

    /// The colour a key paints with: the field or extra setting, else what the tool paints without it.
    fn colour(&self, key: &str) -> Color {
        let s = &self.d.style;
        let line = s.color.as_deref().map_or(self.p.accent, |c| parse_hex_color(c, self.p.accent));
        let tool = self.d.tool.as_str();
        let own = |hex: &str| parse_hex_color(hex, line);
        let fallback = match (key, tool) {
            ("textColor", _) => self.app.view_state.palette.text_muted,
            ("profitColor", "position" | "shortposition") => own("#0ecb8133"),
            ("stopColor", "position" | "shortposition") => own("#f6465d33"),
            ("profitColor", "anchored-vp" | "fixed-range-vp") => own("#08998166"),
            ("stopColor", "anchored-vp" | "fixed-range-vp") => own("#f2364566"),
            ("profitColor", "order-block") => own("#08998129"),
            ("stopColor", "order-block") => own("#f2364529"),
            ("profitColor", "magnifier") => self.app.view_state.palette.body_up,
            ("stopColor", "magnifier") => self.app.view_state.palette.body_down,
            ("profitColor", _) => own("#08998133"),
            ("stopColor", _) => own("#f2364533"),
            ("upperFill", _) => own("#08998126"),
            ("lowerFill", _) => own("#f2364526"),
            ("upperColor", "regression-trend") => own("#089981"),
            ("lowerColor", "regression-trend") => own("#f23645"),
            ("upperColor" | "lowerColor", _) => own("#5b9cf600"),
            ("bandFill", _) => own("#5b9cf633"),
            ("vaUpColor", _) => own("#089981bf"),
            ("vaDownColor", _) => own("#f23645bf"),
            ("pocColor", _) => self.p.bright,
            ("vahColor" | "valColor", _) => own("#787b86"),
            ("developingPocColor" | "developingVaColor", _) => own("#2962ff"),
            _ => line,
        };
        let shaded = key == "fillColor";
        let value = rows::value_of(s, key);
        let mut c = value.as_ref().and_then(Value::as_str).map_or(fallback, |v| parse_hex_color(v, fallback));
        if shaded && let Some(a) = s.fill_opacity {
            c.a = a as f32;
        }
        c
    }

    fn color_button(&self, key: &'static str) -> Element<'a, Message> {
        self.swatch_button(key, self.colour(key))
    }

    /// A square of a colour that opens its picker.
    fn swatch_button(&self, key: &'static str, color: Color) -> Element<'a, Message> {
        let p = self.p;
        let face = button(swatch(color, 18.0, 2.0))
            .padding(4)
            .style(controls::face(p, None, p.text, p.strong, 6.0))
            .on_press(send(M::Popover(Popover::Dialog(key))));
        let which = Popover::Dialog(key);
        let body = (self.app.drawing_ui.popover == Some(which)).then(|| self.picker(key, color));
        controls::popover_far(face, body, send(M::Popover(which)), true)
    }

    /// A line's colour, width and dash on one button, or those of them the tool has.
    fn line_button(&self, key: &'static str, parts: Parts, [color_key, width_key, style_key]: [&'static str; 3]) -> Element<'a, Message> {
        let s = &self.d.style;
        let inked = parts != Parts::Bare;
        let color = if inked { self.colour(color_key) } else { self.p.text_muted };
        let (width, dash) = match (parts, key) {
            (Parts::Colour, _) => (1.0, "solid"),
            // Developing levels are dotted from the start.
            (Parts::Level, _) => (1.0, rows::value_of(s, style_key).as_ref().and_then(Value::as_str).map_or(if key.starts_with("developing") { "dotted" } else { "solid" }, known_dash)),
            (_, "midline") => (s.mid_width.unwrap_or(1.0), s.mid_style.as_deref().unwrap_or("dashed")),
            (Parts::Marker, _) => (s.line_width.unwrap_or(14.0), "solid"),
            _ => (s.line_width.unwrap_or(1.0), s.line_style.as_deref().unwrap_or("solid")),
        };
        let open = self.app.drawing_ui.popover == Some(Popover::Dialog(key));
        let chip = row![inked.then(|| framed_swatch(color, self.p.strong)), LineIcon::preview(width.min(6.0) as f32, dash, color)].spacing(6).align_y(Alignment::Center);
        let wide = if inked { 64.0 } else { 42.0 };
        let face: Element<'a, Message> = button(container(chip).center_x(wide - 2.0).center_y(28 - 2))
            .padding(1)
            .width(wide)
            .height(28)
            .style(controls::face(self.p, open.then_some(Color { a: 0.08, ..self.p.text_muted }), self.p.text, if open { self.p.text_muted } else { self.p.strong }, 6.0))
            .on_press(send(M::Popover(Popover::Dialog(key))))
            .into();
        let p = self.p;
        self.pop(key, face, || {
            let mut body = Column::new().spacing(8).width(236);
            if inked {
                body = body.push(self.picker_body(color_key, color));
            }
            if parts == Parts::Marker {
                let typed = self.state.typed.get("markerWidth").cloned().unwrap_or_else(|| width.to_string());
                body = body.push(controls::field("", &typed, |v| send(M::Typed("markerWidth", v)), p).size(13).padding([5, 8]).width(Length::Fill));
            }
            let dashes = || {
                let list = ["solid", "dashed", "dotted"].into_iter().map(|d| (LineIcon::dash(d, self.ink(d == dash)), d == dash, set(style_key, d)));
                segments(list.collect(), Some(236.0), p)
            };
            if parts == Parts::Level {
                body = body.push(dashes());
            }
            if matches!(parts, Parts::All | Parts::Bare) {
                let widths = [1.0, 2.0, 3.0, 4.0].into_iter().map(|w| (LineIcon::width(w as f32, self.ink(w == width)), w == width, set(width_key, w)));
                body = body.push(segments(widths.collect(), Some(236.0), p));
                body = body.push(dashes());
            }
            opaque(container(body).padding(11).style(controls::popup_light(p)))
        })
    }

    /// The colour of one of several choices.
    fn ink(&self, on: bool) -> Color {
        if on { self.p.bright } else { self.p.text_muted }
    }

    fn number_text(&self, key: &str, default: f64) -> String {
        let symbol = &self.app.engine.symbol;
        let tick = if symbol.tick_size > 0.0 { symbol.tick_size } else { 0.01 };
        if is_position(&self.d.tool)
            && let [entry, stop, target] = self.d.anchors[..]
        {
            match key {
                "entry" => return plain(entry.price, 8),
                "stop" => return plain(stop.price, 8),
                "target" => return plain(target.price, 8),
                "stopTicks" => return format!("{}", ((stop.price - entry.price).abs() / tick).round()),
                "targetTicks" => return format!("{}", ((target.price - entry.price).abs() / tick).round()),
                _ => {}
            }
        }
        let shown = match key {
            "waves" => Some(rows::waves_of(self.d) as f64),
            "maxCurvature" => self.d.style.choice.as_deref().and_then(|c| c.parse().ok()),
            "riskPercent" => self.d.style.risk_percent,
            _ => rows::value_of(&self.d.style, key).and_then(|v| v.as_f64()),
        };
        shown.unwrap_or(default).to_string()
    }

    /// Small switches side by side; `on` paints the chosen ones.
    fn chips(&self, options: Vec<(String, iced::Font, bool, Message)>) -> Element<'a, Message> {
        let chips = options.into_iter().map(|(label, font, on, m)| {
            button(container(text(label).size(13).font(font)).center_y(Length::Fill)).height(26).padding([0, 11]).style(self.toggle(on, 13.0)).on_press(m).into()
        });
        iced::widget::Row::with_children(chips).spacing(6).wrap().vertical_spacing(6).into()
    }

    /// A select of named values, or for the tool's own lists the choices it offers.
    fn options(&self, key: &'static str, options: &rows::Options) -> (Vec<(String, Value, Message)>, Value) {
        let own = |m: &dyn Fn(&'static str) -> M| {
            let interval = zentra_core::timeframe_to_ms(&self.app.engine.timeframe) as f64;
            let list = choices(self.d, interval).0;
            list.into_iter().map(|(v, l)| (l.to_string(), Value::from(v), send(m(v)))).collect::<Vec<_>>()
        };
        match key {
            "timeframe" | "icon" => {
                let chosen = self.d.style.choice.clone().unwrap_or_else(|| {
                    match () {
                        _ if key == "timeframe" => "auto",
                        _ if self.d.tool == "flag-mark" => "flag",
                        _ => "star",
                    }
                    .into()
                });
                (own(&M::Choice), Value::from(chosen))
            }
            "size" => {
                let steps = [(msg("drawing.option.small", "Small"), 0.75), (msg("drawing.option.normal", "Normal"), 1.0), (msg("drawing.option.large", "Large"), 1.5), (msg("drawing.option.huge", "Huge"), 2.0)];
                let now = self.d.style.marker_size.unwrap_or(1.0);
                (steps.iter().map(|&(l, v)| (l.to_string(), Value::from(v), send(M::MarkerSize(v)))).collect(), Value::from(now))
            }
            _ => {
                let chosen = rows::value_of(&self.d.style, key);
                let list = options.iter().map(|(v, l)| (l.to_string(), v.clone(), send(M::Set(key, v.clone())))).collect();
                (list, chosen.unwrap_or(Value::Null))
            }
        }
    }

    fn dropdown(&self, key: &'static str, shown: &str, options: Vec<(String, bool, Message)>, width: f32) -> Element<'a, Message> {
        let which = Popover::Dialog(key);
        let face = controls::select_face(shown, width, self.app.drawing_ui.popover == Some(which), send(M::Popover(which)), self.p);
        let p = self.p;
        let list = (self.app.drawing_ui.popover == Some(which)).then(|| controls::select_list(options, width, p));
        controls::popover(face, list, send(M::Popover(which)))
    }

    /// The button of a list that takes several choices, saying how many are on.
    fn stats_button(&self, shown: &str, options: Vec<Element<'a, Message>>) -> Element<'a, Message> {
        let p = self.p;
        let which = Popover::Dialog("stats");
        let open = self.app.drawing_ui.popover == Some(which);
        let line = row![text(controls::fit(shown, 13.0, 182.0)).size(13).wrapping(text::Wrapping::None).width(188), glyph(&glyphs::PANEL_CHEVRON, 12.0, p.text)].align_y(Alignment::Center);
        let face = button(container(line).center_y(Length::Fill))
            .width(CONTROL)
            .height(32)
            .padding(iced::Padding { left: 13.0, right: 9.0, ..iced::Padding::ZERO })
            .style(move |_, status| button::Style {
                text_color: p.text,
                border: iced::Border { color: if open || status == button::Status::Hovered { p.text_muted } else { p.strong }, width: 1.0, radius: 6.0.into() },
                ..button::Style::default()
            })
            .on_press(send(M::Popover(which)));
        self.pop("stats", face.into(), move || {
            let list = scrollable(container(Column::with_children(options).spacing(2)).padding(11).width(200)).direction(controls::scrollbar()).style(controls::scroll_style(p));
            opaque(container(list).max_height(320).style(controls::popup_light(p)))
        })
    }


    /// A row 30 high or more with its label on the left, controls from x = 121.
    fn named(&self, label: &'static str, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        let label = text(controls::fit(label, 13.0, 96.0)).size(13).color(self.p.text_muted).wrapping(text::Wrapping::None).width(96);
        row![label, row![control.into(), Space::new().height(30)].align_y(Alignment::Center)].spacing(8).align_y(Alignment::Center).into()
    }

    /// A switch at the right end of a labelled row.
    fn switch_row(&self, label: &'static str, on: bool, message: Message) -> Element<'a, Message> {
        self.named(label, container(self.tick(on, message)).width(CONTROL).align_x(Alignment::End))
    }

    /// A check mark's box alone.
    fn tick(&self, on: bool, message: Message) -> Element<'a, Message> {
        controls::checkbox(on, "", Some(message), self.p)
    }

    /// The name of a choice in `segments`.
    fn word(&self, name: &str, on: bool, size: f32) -> Element<'a, Message> {
        text(name.to_string()).size(size).color(self.ink(on)).wrapping(text::Wrapping::None).into()
    }

    fn check(&self, label: &'static str, on: bool, message: Message) -> Element<'a, Message> {
        container(controls::checkbox_ink(on, label, Some(message), self.p.text, self.p)).center_y(30).into()
    }

    /// A check mark with a control at the right end of its row.
    fn check_with(&self, label: &'static str, on: bool, message: Message, control: Element<'a, Message>) -> Element<'a, Message> {
        row![container(self.check(label, on, message)).width(Length::Fill), control].align_y(Alignment::Center).width(ROW).into()
    }

    fn levels(&self) -> Element<'a, Message> {
        let list = rows::levels_of(self.d);
        let cell = |i: usize, level: &Level| {
            let on = level.visible != Some(false);
            let key: &'static str = LEVEL_KEYS[i.min(LEVEL_KEYS.len() - 1)];
            let typed = self.state.typed.get(key).cloned().unwrap_or_else(|| ((level.value * 1000.0).round() / 1000.0).to_string());
            let mut changed = list.clone();
            changed[i].visible = Some(!on);
            let color = level.color.as_deref().map_or(self.colour("color"), |c| parse_hex_color(c, self.p.accent));
            let swatch: &'static str = LEVEL_COLORS[i.min(LEVEL_COLORS.len() - 1)];
            let p = self.p;
            let value = move |t: &iced::Theme, status| {
                let mut s = controls::input_style(p)(t, status);
                s.value = if on { p.bright } else { p.text_muted };
                s
            };
            row![
                self.tick(on, send(M::Set("levels", json!(changed)))),
                self.stepped(key, &typed, controls::field("", &typed, move |v| send(M::Typed(key, v)), p).padding([5, 9]).width(76).style(value), 28.0),
                self.swatch_button(swatch, color),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .width(156)
        };
        let lines = list.chunks(2).enumerate().map(|(n, pair)| {
            let r = pair.iter().enumerate().fold(iced::widget::Row::new().spacing(14), |r, (i, l)| r.push(cell(n * 2 + i, l)));
            container(r).center_y(28).into()
        });
        Column::with_children(lines).spacing(GAP).into()
    }

    fn style_row(&self, r: &Row) -> Element<'a, Message> {
        let s = &self.d.style;
        let flag = |key: &str, default: bool| rows::flag_of(s, key, default);
        match r {
            Row::Heading(name) => self.heading(name),
            // It ends the block, and has nothing to show in one.
            Row::Divider => Space::new().into(),
            Row::Line { parts, arrows } => {
                let line = self.line_button("line", *parts, ["color", "lineWidth", "lineStyle"]);
                let mut line = iced::widget::Row::new().spacing(if arrows.is_empty() { 0 } else { 4 }).push(container(line).padding(iced::Padding { right: if arrows.is_empty() { 0.0 } else { 4.0 }, ..iced::Padding::ZERO }));
                for &(key, default, tip) in arrows {
                    let on = flag(key, default);
                    let shape = if key == "arrowLeft" { &glyphs::ARROW_START } else { &glyphs::ARROW_END };
                    let arrow = container(glyph(shape, 18.0, self.ink(on))).center_x(28).center_y(28);
                    let face = button(arrow).padding(0).style(self.toggle(on, 6.0)).on_press(set(key, !on));
                    line = line.push(controls::tip(face, tip, iced::widget::tooltip::Position::Top, self.p));
                }
                self.named(msg("drawing.settings.line", "Line"), line)
            }
            Row::Extend => {
                let names = [
                    msg("drawing.settings.dontExtend", "Don't extend"),
                    msg("drawing.settings.extendLeft", "Extend left"),
                    msg("drawing.settings.extendRight", "Extend right"),
                    msg("drawing.settings.extendBothWays", "Extend both ways"),
                ];
                let chosen = usize::from(s.extend_left == Some(true)) + 2 * usize::from(s.extend_right == Some(true));
                let options = names.iter().enumerate().map(|(i, l)| (l.to_string(), i == chosen, set("extend", i as u64))).collect();
                self.named(msg("drawing.settings.extend", "Extend"), self.dropdown("extend", names[chosen], options, CONTROL))
            }
            // The levels' own switches are named like any other setting of theirs.
            Row::Check { label, key: key @ ("ratios" | "logScale"), default } => {
                let on = flag(key, *default);
                self.switch_row(label, on, set(key, !on))
            }
            Row::Check { label, key, default } => {
                let on = flag(key, *default);
                self.check(label, on, set(key, !on))
            }
            Row::CheckColor { label, key, default, color } => {
                let on = flag(key, *default);
                self.check_with(label, on, set(key, !on), self.level_line(color))
            }
            Row::Color { label, keys } => {
                let buttons = keys.iter().fold(iced::widget::Row::new().spacing(8), |r, key| r.push(self.color_button(key)));
                self.named(label, buttons)
            }
            Row::Midline => {
                let on = s.show_midline == Some(true);
                let line = self.line_button("midline", Parts::All, ["midColor", "midWidth", "midStyle"]);
                self.check_with(msg("drawing.settings.middleLine", "Middle line"), on, set("showMidline", !on), line)
            }
            Row::Pick { label, key, options, default, segmented } => {
                let (list, mut now) = self.options(key, options);
                if now.is_null() {
                    now = default.clone();
                }
                let same = |v: &Value| *v == now || v.as_f64().is_some_and(|v| Some(v) == now.as_f64());
                if *segmented {
                    // A choice of dashes is shown as the lines themselves.
                    let dashes = list.iter().all(|o| matches!(o.1.as_str(), Some("solid" | "dashed" | "dotted")));
                    let choices = match dashes {
                        true => segments(list.into_iter().map(|(_, v, m)| (LineIcon::dash(v.as_str().unwrap_or("solid"), self.ink(same(&v))), same(&v), m)).collect(), None, self.p),
                        false => {
                            let wide = (list.len() > 3).then_some(CONTROL);
                            segments(list.into_iter().map(|(l, v, m)| (self.word(&l, same(&v), 13.0), same(&v), m)).collect(), wide, self.p)
                        }
                    };
                    return self.named(label, choices);
                }
                let shown = list.iter().find(|o| same(&o.1)).map_or_else(String::new, |o| o.0.clone());
                let options = list.into_iter().map(|(l, v, m)| (l, same(&v), m)).collect();
                self.named(label, self.dropdown(key, &shown, options, CONTROL))
            }
            Row::Number { label, key, default } => self.named(label, self.input(key, self.number_text(key, *default))),
            Row::Toggles { label, items } => {
                let chips = self.chips(items.iter().map(|&(key, l, default)| {
                    let on = flag(key, default);
                    (l.to_string(), iced::Font::DEFAULT, on, set(key, !on))
                }).collect());
                self.named(label, container(chips).width(222))
            }
            Row::Presets => {
                let sets = [
                    (msg("drawing.fibPreset.classic", "Classic"), "classic"),
                    (msg("drawing.fibPreset.extension", "Extension"), "extension"),
                    (msg("drawing.fibPreset.ote", "OTE"), "ote"),
                ];
                let on = |list: &[Level]| list.iter().filter(|l| l.visible != Some(false)).map(|l| l.value).collect::<Vec<_>>();
                let now = (on(&rows::levels_of(self.d)), flag("reverse", false));
                let cells = sets.iter().map(|&(name, id)| {
                    let (levels, reverse) = retracement_set(id);
                    let chosen = (on(&levels), reverse) == now;
                    (self.word(name, chosen, 13.0), chosen, set("fibSet", id))
                });
                segments(cells.collect(), Some(ROW), self.p)
            }
            Row::Levels => self.levels(),
            Row::TimeLevels => {
                let on = rows::time_levels_of(s);
                let boxes = rows::levels_of(self.d).into_iter().zip(TIME_KEYS).map(|(l, name)| {
                    let now = on.contains(&l.value);
                    let next: Vec<f64> = if now { on.iter().copied().filter(|v| *v != l.value).collect() } else { on.iter().copied().chain([l.value]).collect() };
                    self.check(name, now, set("timeLevels", next))
                });
                Column::with_children(boxes).spacing(GAP).into()
            }
            Row::Text { label, styled, typed } => {
                let line = self.text_line(*styled, if label.is_some() { CONTROL } else { ROW });
                let mut out = Column::new().spacing(GAP);
                out = out.push(match label {
                    Some(label) => self.named(label, line),
                    None => line,
                });
                if *typed {
                    out = out.push(self.editor(msg("drawing.bar.text", "Text")));
                }
                out.into()
            }
            Row::Stats => {
                let on: Vec<&str> = POSITION_STATS
                    .iter()
                    .map(|s| s.0)
                    .filter(|k| s.extra.get("stats").and_then(Value::as_array).is_none_or(|a| a.iter().any(|v| v == k)))
                    .collect();
                let word = |s: &(&'static str, &'static str, &'static str)| zentra_drawings::msg(s.1, s.2);
                let shown = match on.len() {
                    n if n == POSITION_STATS.len() => msg("drawing.settings.all", "All").to_string(),
                    0 => msg("drawing.position.none", "None").to_string(),
                    _ => POSITION_STATS.iter().filter(|s| on.contains(&s.0)).map(word).collect::<Vec<_>>().join(", "),
                };
                let options = POSITION_STATS
                    .iter()
                    .map(|s| {
                        let now = on.contains(&s.0);
                        let next: Vec<&str> = POSITION_STATS.iter().map(|s| s.0).filter(|k| if *k == s.0 { !now } else { on.contains(k) }).collect();
                        self.check(word(s), now, set("stats", next))
                    })
                    .collect();
                self.named(msg("drawing.position.stats", "Stats"), self.stats_button(&shown, options))
            }
        }
    }

    fn heading(&self, name: &str) -> Element<'a, Message> {
        let name = controls::caption(name, 11.0, controls::semibold(), self.p.text_muted, 0.55);
        container(name).center_y(14).into()
    }

    /// The colour and dash of a volume profile's level.
    fn level_line(&self, color: &'static str) -> Element<'a, Message> {
        let style = match color {
            "pocColor" => "pocStyle",
            "vahColor" => "vahStyle",
            "valColor" => "valStyle",
            "developingPocColor" => "developingPocStyle",
            _ => "developingVaStyle",
        };
        self.line_button(color, Parts::Level, [color, "lineWidth", style])
    }

    /// Colour, size and, when `styled`, bold and italic, `room` wide.
    fn text_line(&self, styled: bool, room: f32) -> Element<'a, Message> {
        let s = &self.d.style;
        // Free text and the price label take a point size, the other labels one of four names.
        let now = s.font_size.unwrap_or(14.0);
        let sizes: Vec<(String, f64)> = match self.d.tool.as_str() {
            "text" | "price-label" => TEXT_SIZES.map(|v| (v.to_string(), v)).to_vec(),
            _ => vec![
                (msg("drawing.option.small", "Small").into(), 12.0),
                (msg("drawing.option.normal", "Normal").into(), 14.0),
                (msg("drawing.option.large", "Large").into(), 18.0),
                (msg("drawing.option.huge", "Huge").into(), 24.0),
            ],
        };
        let shown = sizes.iter().find(|o| o.1 == now).map_or_else(|| now.to_string(), |o| o.0.clone());
        let options = sizes.into_iter().map(|(l, v)| (l, v == now, set("fontSize", v))).collect();
        // The colour, then the size over what the two chips leave.
        let width = room - 26.0 - 8.0 - if styled { 62.0 + 8.0 } else { 0.0 };
        let mut line = row![self.color_button("textColor"), self.dropdown("fontSize", &shown, options, width)].spacing(8).align_y(Alignment::Center);
        if styled {
            let regular = iced::Font::DEFAULT;
            let bold = iced::Font { weight: iced::font::Weight::Bold, ..regular };
            let italic = iced::Font { style: iced::font::Style::Italic, ..regular };
            line = line.push(self.chips(vec![
                ("B".into(), bold, s.bold == Some(true), set("bold", s.bold != Some(true))),
                ("I".into(), italic, s.italic == Some(true), set("italic", s.italic != Some(true))),
            ]));
        }
        line.into()
    }

    fn editor(&self, placeholder: &'static str) -> Element<'a, Message> {
        let p = self.p;
        text_editor::TextEditor::new(&self.state.text)
            .placeholder(placeholder)
            .on_action(|a| send(M::DialogText(a)))
            .key_binding(|press| controls::editor_keys(press, &self.state.text))
            .size(13)
            .line_height(iced::Pixels(18.0))
            .padding([7, 10])
            .min_height(32)
            .max_height(108)
            .style(move |_, status| {
                let edge = if matches!(status, text_editor::Status::Focused { .. }) { p.accent } else { p.strong };
                text_editor::Style {
                    background: Color::TRANSPARENT.into(),
                    border: iced::Border { color: edge, width: 1.0, radius: 6.0.into() },
                    placeholder: p.text_muted.scale_alpha(0.7),
                    value: p.bright,
                    selection: p.selected,
                }
            })
            .into()
    }

    fn text_tab(&self) -> Vec<Element<'a, Message>> {
        // A position and a date range write their own labels; price tags show the price.
        let id = self.d.tool.as_str();
        let styled = !is_position(id) && id != "date-price-range";
        let mut out = vec![self.text_line(styled, ROW)];
        if styled && !matches!(id, "price-label" | "price-note") {
            out.push(self.editor(msg("drawing.settings.addALabel", "Add a label")));
        }
        // Without a label there is nothing to place.
        let aligned = matches!(id, "trendline" | "ray" | "extended-line" | "info-line" | "trend-angle" | "rect");
        if aligned && self.d.style.text.as_deref().is_some_and(|t| !t.trim().is_empty()) {
            out.push(self.alignment());
        }
        out
    }

    /// Where a label sits over its line or box, across it and along it.
    fn alignment(&self) -> Element<'a, Message> {
        let s = &self.d.style;
        let middle = match self.d.tool == "rect" {
            true => msg("drawing.settings.alignInside", "Inside"),
            false => msg("drawing.settings.alignMiddle", "Middle"),
        };
        let up = [("top", msg("drawing.settings.alignTop", "Top")), ("center", middle), ("bottom", msg("drawing.settings.alignBottom", "Bottom"))];
        let along = [
            ("left", msg("drawing.settings.alignLeft", "Left")),
            ("center", msg("drawing.settings.alignCenter", "Center")),
            ("right", msg("drawing.settings.alignRight", "Right")),
        ];
        let v = match (s.word("vAlign", ""), s.word("side", "")) {
            ("", "below") => "bottom",
            ("", "above") => "top",
            ("", _) => if self.d.tool == "rect" { "center" } else { "top" },
            (own, _) => own,
        };
        let h = match (s.word("hAlign", ""), s.word("place", "")) {
            ("", "start") => "left",
            ("", "end") => "right",
            ("", _) => "center",
            (own, _) => own,
        };
        let select = |key: &'static str, now: &str, list: [(&str, &'static str); 3]| {
            let shown = list.iter().find(|o| o.0 == now).map_or("", |o| o.1);
            self.dropdown(key, shown, list.iter().map(|&(v, l)| (l.to_string(), v == now, set(key, v))).collect(), 107.0)
        };
        self.named(msg("drawing.settings.alignment", "Alignment"), row![select("vAlign", v, up), select("hAlign", h, along)].spacing(8))
    }

    fn input(&self, key: &'static str, current: String) -> Element<'a, Message> {
        let typed = self.state.typed.get(key).cloned().unwrap_or(current);
        let field = controls::field("", &typed, move |v| send(M::Typed(key, v)), self.p).width(100);
        if key == "riskPercent" {
            let money = self.d.style.word("riskUnit", "percent") == "money";
            let amount = msg("drawing.position.amount", "Amount");
            let options = vec![("%".to_string(), !money, set("riskUnit", "percent")), (amount.to_string(), money, set("riskUnit", "money"))];
            return row![self.stepped(key, &typed, field, 34.0), self.dropdown("riskUnit", if money { amount } else { "%" }, options, 100.0)].spacing(6).align_y(Alignment::Center).into();
        }
        self.stepped(key, &typed, field, 34.0)
    }

    /// A number field that shows two small arrows at its right end under the pointer.
    fn stepped(&self, key: &'static str, typed: &str, field: iced::widget::TextInput<'a, Message>, height: f32) -> Element<'a, Message> {
        let Ok(now) = typed.trim().parse::<f64>() else { return field.into() };
        let p = self.p;
        let step = step_of(key);
        let arrow = |shape: &'static glyphs::Shape, by: f64| {
            let places = decimals(typed).max(decimals(&step.to_string()));
            let next = format!("{:.places$}", now + by);
            let next = if next.contains('.') { next.trim_end_matches('0').trim_end_matches('.').to_string() } else { next };
            button(container(glyph(shape, 12.0, p.text_muted)).center_x(16).center_y(Length::Fill))
                .padding(0)
                .height(height / 2.0 - 2.0)
                .style(controls::face(p, None, p.text_muted, Color::TRANSPARENT, 3.0))
                .on_press(send(M::Typed(key, next)))
        };
        let arrows = container(column![arrow(&glyphs::STEP_UP, step), arrow(&glyphs::CHEVRON, -step)])
            .padding(iced::Padding { top: 1.0, bottom: 1.0, left: 4.0, right: 5.0 })
            .style(move |_| container::Style { background: Some(p.elevated.into()), ..Default::default() });
        // The ground hides the end of a long number, and leaves the field's frame.
        let arrows = container(arrows).padding(1).align_right(Length::Fill).center_y(Length::Fill);
        iced::widget::hover(field, arrows)
    }

    fn coordinates(&self) -> Vec<Element<'a, Message>> {
        const KEYS: [(&str, &str); 12] = [
            ("p0", "A"), ("p1", "B"), ("p2", "C"), ("p3", "D"), ("p4", "E"), ("p5", "F"),
            ("p6", "G"), ("p7", "H"), ("p8", "I"), ("p9", "J"), ("p10", "K"), ("p11", "L"),
        ];
        let places = self.app.engine.symbol.price_precision.min(8) as usize;
        let single = matches!(self.d.tool.as_str(), "hline" | "hray" | "crossline");
        self.d
            .anchors
            .iter()
            .zip(KEYS)
            .map(|(a, (key, letter))| {
                let name = if single { msg("drawing.settings.price", "Price") } else { letter };
                let time = zentra_chart::time_label(&self.app.engine, a.time_ms);
                let price = self.state.typed.get(key).cloned().unwrap_or_else(|| plain(a.price, places));
                row![
                    text(name).size(13).font(controls::semibold()).color(self.p.text_muted).width(34),
                    self.stepped(key, &price, controls::field("", &price, move |v| send(M::Typed(key, v)), self.p).width(120), 34.0),
                    container(text(time).size(12).font(zentra_chart::TABULAR).color(self.p.text_muted)).width(156).align_x(Alignment::End),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            })
            .collect()
    }

    fn visibility(&self) -> Vec<Element<'a, Message>> {
        let all: Vec<&str> = SHOW_ON.iter().map(|s| s.0).collect();
        let presets = [all[..6].to_vec(), all[4..].to_vec()];
        let now: Option<Vec<&str>> = self.d.style.show_on.as_ref().map(|l| l.iter().map(String::as_str).collect());
        let chosen = match &now {
            None => 0,
            Some(l) => presets.iter().position(|p| p == l).map_or(3, |i| i + 1),
        };
        let choices = vec![
            (msg("drawing.settings.all", "All").to_string(), 0, set("showOn", serde_json::Value::Null)),
            (msg("drawing.showOn.intraday", "Intraday").to_string(), 1, set("showOn", presets[0].clone())),
            (msg("drawing.showOn.hourAndUp", "1H and up").to_string(), 2, set("showOn", presets[1].clone())),
            (msg("drawing.showOn.custom", "Custom").to_string(), 3, set("showOn", all.clone())),
        ];
        let choices = choices.into_iter().map(|(name, i, m)| (self.word(&name, i == chosen, 13.0), i == chosen, m)).collect();
        let mut out = vec![segments(choices, Some(ROW), self.p)];
        let interval = zentra_core::timeframe_to_ms(&self.app.engine.timeframe) as f64;
        let here = SHOW_ON.iter().rev().find(|b| interval >= b.1).map_or("s", |b| b.0);
        if chosen == 3 {
            let names = [
                msg("drawing.showOn.seconds", "Sec"),
                msg("drawing.showOn.minute1", "1m"),
                msg("drawing.showOn.minute5", "5m"),
                msg("drawing.showOn.minute15", "15m"),
                msg("drawing.showOn.hour1", "1H"),
                msg("drawing.showOn.hour4", "4H"),
                msg("drawing.showOn.day", "D"),
                msg("drawing.showOn.week", "W"),
                msg("drawing.showOn.month", "M"),
            ];
            let list = now.clone().unwrap_or_default();
            let cells: Vec<Element<'a, Message>> = all
                .iter()
                .zip(names)
                .map(|(key, name)| {
                    let on = list.contains(key);
                    let next: Vec<&str> = all.iter().copied().filter(|k| if k == key { !on } else { list.contains(k) }).collect();
                    let cell = button(container(text(name).size(13)).center_x(Length::Fill).center_y(Length::Fill))
                        .width(62)
                        .height(28)
                        .padding(0)
                        .style(self.toggle(on, 6.0))
                        .on_press(set("showOn", next));
                    if *key != here {
                        return cell.into();
                    }
                    // The chart's own timeframe.
                    let faint = self.p.selected;
                    let dot = container(Space::new().width(5).height(5))
                        .style(move |_| container::Style { background: Some(faint.into()), border: iced::Border { radius: 2.5.into(), ..Default::default() }, ..Default::default() });
                    let corner = container(dot).width(62).align_x(Alignment::End).padding(iced::Padding { top: 4.0, right: 4.0, ..iced::Padding::ZERO });
                    controls::tip(iced::widget::stack![cell, corner], msg("drawing.settings.chartTimeframe", "The chart's timeframe"), iced::widget::tooltip::Position::Top, self.p)
                })
                .collect();
            let mut cells = cells.into_iter();
            let mut grid = Column::new().spacing(4);
            loop {
                let line: Vec<_> = cells.by_ref().take(5).collect();
                if line.is_empty() {
                    break;
                }
                grid = grid.push(iced::widget::Row::with_children(line).spacing(4));
            }
            out.push(grid.into());
        }
        if let Some(list) = now.filter(|l| !l.contains(&here)) {
            let note = match list.is_empty() {
                true => msg("drawing.settings.hiddenOnEveryTimeframe", "No timeframe shows this drawing."),
                false => msg("drawing.settings.hiddenOnThisTimeframe", "This timeframe does not show the drawing."),
            };
            out.push(text(note).size(12).color(self.p.text_muted).into());
        }
        out
    }

    /// The Inputs of a position: labels as wide as the longest, fields 16 px after them.
    fn sizing(&self, list: &[Row]) -> Element<'a, Message> {
        let name = |r: &Row| match r {
            Row::Number { label, .. } | Row::Pick { label, .. } => Some(*label),
            _ => None,
        };
        let wide = list.iter().filter_map(name).map(|l| controls::text_width(l, 14.0)).fold(0.0, f32::max).ceil();
        let line = |label: &'static str, control: Element<'a, Message>| -> Element<'a, Message> {
            row![text(label).size(14).color(self.p.text.scale_alpha(0.9)).wrapping(text::Wrapping::None).width(wide), control].spacing(16).align_y(Alignment::Center).into()
        };
        let rows = list.iter().enumerate().map(|(i, r)| match r {
            Row::Heading(name) => container(self.heading(name)).padding(iced::Padding { top: if i == 0 { 4.0 } else { 20.0 }, bottom: 8.0, ..iced::Padding::ZERO }).into(),
            Row::Number { label, key, default } => line(label, self.input(key, self.number_text(key, *default))),
            Row::Pick { label, key, options, default, .. } => {
                let (list, now) = self.options(key, options);
                let now = if now.is_null() { default.clone() } else { now };
                let shown = list.iter().find(|o| o.1 == now).map_or_else(String::new, |o| o.0.clone());
                let options = list.into_iter().map(|(l, v, m)| (l, v == now, m)).collect();
                line(label, self.dropdown(key, &shown, options, 100.0))
            }
            other => self.style_row(other),
        });
        Column::with_children(rows).spacing(16).into()
    }

    /// The rows in blocks, each after a `Divider`.
    fn blocks(&self, list: &[Row]) -> Vec<Vec<Element<'a, Message>>> {
        list.split(|r| matches!(r, Row::Divider)).filter(|b| !b.is_empty()).map(|b| b.iter().map(|r| self.style_row(r)).collect()).collect()
    }
}

pub fn tab_name(tab: Tab) -> &'static str {
    match tab {
        Tab::Inputs => msg("drawing.settings.inputs", "Inputs"),
        Tab::Style => msg("drawing.settings.style", "Style"),
        Tab::Text => msg("drawing.bar.text", "Text"),
        Tab::Coordinates => msg("drawing.settings.coordinates", "Coordinates"),
        Tab::Visibility => msg("drawing.settings.visibility", "Visibility"),
    }
}

/// A square of a colour; one that lets the ground through stands on a checkerboard.
pub fn swatch<'a>(color: Color, side: f32, radius: f32) -> Element<'a, Message> {
    let square = move |c: Color, side: f32, radius: f32| {
        container(Space::new().width(side).height(side))
            .style(move |_| container::Style { background: Some(c.into()), border: iced::Border { radius: radius.into(), ..Default::default() }, ..Default::default() })
    };
    if color.a > 0.99 {
        return square(color, side, radius).into();
    }
    let cells = (side / 4.0).ceil() as usize;
    let part = |i: usize| (side - 4.0 * i as f32).min(4.0);
    let cell = |x: usize, y: usize| {
        let gray = if (x + y).is_multiple_of(2) { Color::from_rgb8(0xd3, 0xd6, 0xda) } else { Color::from_rgb8(0x9a, 0xa0, 0xa6) };
        container(Space::new().width(part(x)).height(part(y))).style(move |_| container::Style { background: Some(gray.into()), ..Default::default() })
    };
    let board = Column::with_children((0..cells).map(|y| iced::widget::Row::with_children((0..cells).map(|x| cell(x, y).into())).into()));
    iced::widget::stack![board, square(color, side, 0.0)].into()
}

/// How much an arrow of a number field adds.
fn step_of(key: &str) -> f64 {
    match key {
        "targetTicks" | "stopTicks" | "vpRows" | "valueAreaPct" | "widthPct" | "waves" | "markerWidth" => 1.0,
        "maxCurvature" => 4.0,
        "multiplier" | "mach" => 0.5,
        _ if LEVEL_KEYS.contains(&key) => 0.01,
        _ => 0.1,
    }
}

fn decimals(number: &str) -> usize {
    number.trim().split_once('.').map_or(0, |(_, d)| d.len())
}

fn known_dash(v: &str) -> &'static str {
    match v {
        "dashed" => "dashed",
        "dotted" => "dotted",
        _ => "solid",
    }
}

/// The colour on a line's button, in a frame of its own.
fn framed_swatch<'a>(color: Color, edge: Color) -> Element<'a, Message> {
    container(Space::new().width(16).height(16))
        .style(move |_| container::Style { background: Some(color.into()), border: iced::Border { color: edge, width: 1.0, radius: 6.0.into() }, ..Default::default() })
        .into()
}

/// A short line as a button shows it.
struct LineIcon {
    from: f32,
    to: f32,
    width: f32,
    dash: [f32; 2],
    round: bool,
    color: Color,
}

impl LineIcon {
    /// The line as it is set, 28 px wide.
    fn preview<'a>(width: f32, dash: &str, color: Color) -> Element<'a, Message> {
        let dash = match dash {
            "dashed" => [3.0 + width, 2.0 + width],
            "dotted" => [width, width + 1.5],
            _ => [0.0; 2],
        };
        Canvas::new(LineIcon { from: 2.0, to: 26.0, width, dash, round: false, color }).width(28).height(14).into()
    }

    fn width<'a>(width: f32, color: Color) -> Element<'a, Message> {
        let r = width / 2.0;
        Canvas::new(LineIcon { from: 2.0 + r, to: 16.0 - r, width, dash: [0.0; 2], round: true, color }).width(18).height(14).into()
    }

    fn dash<'a>(dash: &str, color: Color) -> Element<'a, Message> {
        let dash = match dash {
            "dashed" => [4.0, 3.0],
            "dotted" => [0.1, 3.5],
            _ => [0.0; 2],
        };
        Canvas::new(LineIcon { from: 2.0, to: 16.0, width: 2.0, dash, round: true, color }).width(18).height(14).into()
    }
}

impl canvas::Program<Message> for LineIcon {
    type State = ();

    fn draw(&self, (): &(), renderer: &iced::Renderer, _: &iced::Theme, bounds: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let cap = if self.round { canvas::LineCap::Round } else { canvas::LineCap::Butt };
        // The renderer's own dashes leave out a last one that does not fit whole.
        let [on, off] = if self.dash[0] > 0.0 { self.dash } else { [self.to - self.from, 1.0] };
        let mut x = self.from;
        while x < self.to {
            let line = canvas::Path::line(iced::Point::new(x, 7.0), iced::Point::new((x + on).min(self.to), 7.0));
            frame.stroke(&line, canvas::Stroke { style: self.color.into(), width: self.width, line_cap: cap, ..Default::default() });
            x += on + off;
        }
        vec![frame.into_geometry()]
    }
}

/// One joined row of choices, each a drawn sample or a word: `width` wide, or as wide as they are.
fn segments<'a>(list: Vec<(Element<'a, Message>, bool, Message)>, width: Option<f32>, p: ChartPalette) -> Element<'a, Message> {
    let last = list.len().saturating_sub(1);
    let mut cells = iced::widget::Row::new();
    for (i, (face, on, message)) in list.into_iter().enumerate() {
        if i > 0 {
            cells = cells.push(container(Space::new().width(1).height(28)).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() }));
        }
        let round = |on: bool| if on { 5.0 } else { 0.0 };
        let radius = iced::border::Radius { top_left: round(i == 0), bottom_left: round(i == 0), top_right: round(i == last), bottom_right: round(i == last) };
        let face = container(face).center_y(Length::Fill);
        let cell = match width {
            Some(_) => button(face.center_x(Length::Fill)).width(Length::Fill).padding(0),
            None => button(face).padding([0, 8]),
        };
        let active = Color { a: 0.12, ..p.text_muted };
        let style = controls::face(p, on.then_some(active), p.text, Color::TRANSPARENT, 0.0);
        let cell = cell.height(28).on_press(message).style(move |t, status| {
            let mut s = style(t, status);
            s.border.radius = radius;
            s
        });
        cells = cells.push(cell);
    }
    container(cells)
        .width(width.map_or(Length::Shrink, Length::Fixed))
        .padding(1)
        .style(move |_| container::Style { border: iced::Border { color: p.strong, width: 1.0, radius: 6.0.into() }, ..Default::default() })
        .into()
}

/// A tab name over its 2 px underline.
pub fn tab_button<'a>(label: &'a str, on: bool, message: Message, p: ChartPalette) -> Element<'a, Message> {
    let under = if on { p.bright } else { Color::TRANSPARENT };
    let label = text(label).size(13).font(controls::semibold()).color(if on { p.bright } else { p.text_muted });
    let line = container(Space::new().width(Length::Fill).height(2)).style(move |_| container::Style { background: Some(under.into()), ..Default::default() });
    // The words stand a little above the middle of what the underline leaves.
    button(column![container(label).padding(iced::Padding { bottom: 6.0, ..iced::Padding::ZERO }).center_y(28), line].width(Length::Shrink))
        .padding(0)
        .style(|_, _| button::Style::default())
        .on_press(message)
        .into()
}

pub fn rule<'a>(p: ChartPalette) -> Element<'a, Message> {
    container(Space::new().width(Length::Fill).height(1)).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() }).into()
}

/// The filled button of a dialog's footer.
pub fn ok_button<'a>(height: f32, size: f32, message: Message, p: ChartPalette) -> Element<'a, Message> {
    button(container(text(msg("drawing.settings.ok", "OK")).size(size).font(controls::semibold())).center_x(Length::Fill).center_y(Length::Fill))
        .width(44)
        .height(height)
        .padding(0)
        .style(move |_, _| button::Style { background: Some(Color { a: 0.22, ..p.accent }.into()), text_color: p.accent, border: iced::Border { radius: 6.0.into(), ..Default::default() }, ..button::Style::default() })
        .on_press(message)
        .into()
}

/// The footer with the line over it.
const FOOTER: f32 = 51.0;

/// A framed button of the footer.
fn foot_button<'a>(label: &'a str, message: Message, p: ChartPalette) -> Element<'a, Message> {
    button(container(text(label).size(13)).center_y(Length::Fill)).height(30).padding([0, 12]).style(controls::face(p, None, p.text, p.strong, 6.0)).on_press(message).into()
}

/// The dialog next to the toolbar `bar`, in the room `above` it first.
pub fn dialog<'a>(app: &'a App, d: &Drawing, t: &'static Tool, bar: iced::Rectangle, above: bool) -> Element<'a, Message> {
    let p = app.view_state.ui;
    let Some(state) = &app.drawing_ui.settings else { return Space::new().into() };
    let b = Build { app, d, state, p };
    let shown = tabs(t.id);
    let current = state.tab.filter(|tab| shown.contains(tab)).unwrap_or(shown[0]);
    let blocks = match current {
        Tab::Inputs if is_position(t.id) => vec![vec![b.sizing(&rows::input_rows(t.id))]],
        Tab::Inputs => b.blocks(&rows::input_rows(t.id)),
        Tab::Style => b.blocks(&rows::style_rows(t)),
        Tab::Text => vec![b.text_tab()],
        Tab::Coordinates => vec![b.coordinates()],
        Tab::Visibility => vec![b.visibility()],
    };
    let title = container(text(t.label()).size(15).line_height(iced::Pixels(22.0)).font(controls::semibold()).color(p.bright))
        .width(Length::Fill)
        .padding(iced::Padding { top: 12.0, bottom: 12.0, left: 16.0, right: 6.0 });
    let header = row![
        mouse_area(title).interaction(iced::mouse::Interaction::Move).on_press(send(M::Grip(Grab::Dialog { at: state.moved }))),
        container(controls::icon_button(&glyphs::CROSS, 30.0, 15.0, p.text_muted, false, Some(send(M::SettingsOk)), p)).padding(iced::Padding { top: 8.0, right: 8.0, ..iced::Padding::ZERO }),
    ]
    .height(46);
    let strip = iced::widget::Row::with_children(shown.iter().map(|&tab| tab_button(tab_name(tab), current == tab, send(M::SettingsTab(tab)), p))).spacing(12);
    // The underline lies over the strip's own line.
    let strip = iced::widget::stack![container(rule(p)).align_bottom(30), container(strip).padding([0, 16])];
    let templates = app.drawing_ui.popover == Some(Popover::Templates);
    let toggle = send(M::Popover(Popover::Templates));
    let template_face = row![text(msg("drawing.settings.template", "Template")).size(12), glyph(&glyphs::PANEL_CHEVRON, 12.0, p.text)].spacing(4).align_y(Alignment::Center);
    let hover = Color { a: 0.08, ..p.text_muted };
    let template: Element<'a, Message> = button(container(template_face).center_y(Length::Fill))
        .height(28)
        .padding(iced::Padding { left: 11.0, right: 7.0, ..iced::Padding::ZERO })
        .style(controls::face(p, templates.then_some(hover), p.text, p.strong, 6.0))
        .on_press(toggle.clone())
        .into();
    let menu = templates.then(|| drawing_bar::templates(app, t, p));
    let footer = row![
        controls::popover_far(template, menu, toggle, true),
        Space::new().width(Length::Fill),
        foot_button(msg("drawing.settings.cancel", "Cancel"), send(M::SettingsCancel), p),
        foot_ok(p),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let footer = column![rule(p), container(footer).padding([10, 12])];
    let mut body = Column::new();
    for (i, block) in blocks.into_iter().enumerate() {
        body = body.push((i > 0).then(|| rule(p)));
        body = body.push(container(Column::with_children(block).spacing(GAP)).padding([10, 16]).width(Length::Fill));
    }
    let scroll = scrollable(body).direction(controls::scrollbar()).style(controls::scroll_style(p));
    // The rows take what the header and the footer leave of the panel's height.
    let under = iced::widget::stack![
        container(scroll).padding(iced::Padding { bottom: FOOTER, ..iced::Padding::ZERO }),
        container(footer).width(Length::Fill).align_bottom(Length::Fill),
    ];
    let content = column![header, rule(p), strip, under];
    let panel = container(content).width(WIDE).padding(1).style(controls::popup(p, p.strong, 10.0));
    controls::beside(opaque(panel), controls::Beside { owner: d.id.clone(), bar, above, moved: iced::Vector::new(state.moved.0, state.moved.1) })
}

/// A number rounded to `places`, without zeros at its end.
fn plain(v: f64, places: usize) -> String {
    let text = format!("{v:.places$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

fn foot_ok<'a>(p: ChartPalette) -> Element<'a, Message> {
    button(container(text(msg("drawing.settings.ok", "OK")).size(13)).center_y(Length::Fill))
        .height(30)
        .padding([0, 12])
        .style(move |_, _| button::Style {
            background: Some(p.selected.into()),
            text_color: p.accent_text,
            border: iced::Border { radius: 6.0.into(), ..Default::default() },
            ..button::Style::default()
        })
        .on_press(send(M::SettingsOk))
        .into()
}

#[cfg(test)]
#[path = "drawing_forms_test.rs"]
mod forms;
