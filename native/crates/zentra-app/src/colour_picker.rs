//! The app's one colour picker: the settings, the drawings' toolbar and the dialogs.

use iced::widget::canvas::{self, Canvas, Event, Frame, Geometry, Path, Stroke, gradient};
use iced::widget::{Column, Row, Space, column, container, row, stack, text};
use iced::{Alignment, Color, Element, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, mouse};
use zentra_chart::{ChartPalette, parse_hex_color};

use crate::icons::button::{self, button};
use crate::i18n::msg;
use crate::icons::controls;
use crate::state::Message;
use crate::state::colour_app::{ColourMsg, Colours, Hsv, from_hsv, hex6, typed_colour};

const PALETTE: &str = "ffffff e6e6e6 cccccc adadad 8f8f8f 737373 595959 404040 242424 000000 eb3f33 eb8933 ebcc33 7ceb33 33eb70 33ebd8 33adeb 3364eb 8f33eb eb33a7 eec2bf eed5bf eee6bf d1eebf bfeece bfeee9 bfdeee bfcbee d6bfee eebfdd e69994 e6ba94 e6d894 b4e694 94e6af 94e6de 94cae6 94aae6 bd94e6 e694c8 de675e de9a5e dec95e 91de5e 5ede89 5eded1 5eb3de 5e80de 9e5ede de5eaf d93226 d97a26 d9bb26 6ed926 26d962 26d9c7 269dd9 2656d9 8026d9 d92697 a32c24 a35f24 a38e24 57a324 24a34e 24a396 2479a3 2446a3 6324a3 a32474 722722 724722 726522 427222 22723d 22726a 225772 223772 4a2272 722255";

fn hex(c: Color) -> String {
    let [.., a] = c.into_rgba8();
    if a == 255 { hex6(c) } else { format!("{}{a:02x}", hex6(c)) }
}

/// The picker in a frame of its own.
pub fn color_picker<'a>(
    current: Color,
    colours: &Colours,
    typed: String,
    on: impl Fn(String) -> Message + Clone + 'a,
    on_typed: impl Fn(String) -> Message + 'a,
    p: ChartPalette,
) -> Element<'a, Message> {
    let body = color_picker_body(current, colours, typed, on, on_typed, p);
    iced::widget::opaque(container(body).id("picker").padding(10).style(controls::popup(p, p.strong, 6.0)))
}

/// The picker without a frame, 236 wide.
pub fn color_picker_body<'a>(
    current: Color,
    colours: &Colours,
    typed: String,
    on: impl Fn(String) -> Message + Clone + 'a,
    on_typed: impl Fn(String) -> Message + 'a,
    p: ChartPalette,
) -> Element<'a, Message> {
    // A picked colour keeps the opacity.
    let tint = on.clone();
    let paint = move |c: Color| Box::new(tint(hex(Color { a: current.a, ..c })));
    if let Some(custom) = &colours.custom {
        return chooser(custom.hsv, custom.typed.clone(), paint, p);
    }
    let square = |code: String, side: f32, edge: f32| {
        let colour = parse_hex_color(&code, current);
        let message = Message::Colour(ColourMsg::Pick(code, paint(colour)));
        button(Space::new())
            .width(side)
            .height(side)
            .padding(0)
            .style(move |_, _| button::Style {
                background: Some(colour.into()),
                border: iced::Border { radius: 4.0.into(), color: p.border, width: edge },
                ..button::Style::default()
            })
            .on_press(message)
    };
    let mut grid = Column::new().spacing(4);
    let mut chosen = None;
    let own = hex6(current);
    for (y, line) in PALETTE.split(' ').collect::<Vec<_>>().chunks(10).enumerate() {
        grid = grid.push(line.iter().enumerate().fold(Row::new().spacing(4), |r, (x, h)| {
            if own[1..] == **h {
                chosen = Some(Point::new(x as f32 * 24.0, y as f32 * 24.0));
            }
            r.push(square(format!("#{h}"), 20.0, 0.0))
        }));
    }
    let grid: Element<'a, Message> = match chosen {
        Some(at) => stack![grid, Canvas::new(Ring(at, p.text)).width(Length::Fill).height(Length::Fill)].into(),
        None => grid.into(),
    };
    let recent = colours.shown.iter().fold(Row::new().spacing(5), |r, code| r.push(square(code.clone(), 17.0, 1.0)));
    let plus = button(container(text("+").size(14).line_height(Pixels(15.0)).color(p.text_muted)).center(Length::Fill))
        .width(17)
        .height(17)
        .padding(0)
        .style(controls::face(p, None, p.text_muted, Color::TRANSPARENT, 4.0))
        .on_press(Message::Colour(ColourMsg::Custom(current)));
    let add = controls::tip(stack![plus, controls::dashed(p.strong, 4.0)].width(17).height(17), msg("colour.custom", "Custom color"), iced::widget::tooltip::Position::Top, p);
    let rule = container(Space::new().width(Length::Fill).height(1)).style(move |_| container::Style { background: Some(p.border.into()), ..Default::default() });
    let slide = on.clone();
    let opacity = Surface {
        kind: Kind::Opacity(current),
        knob: p.selected,
        on: Box::new(move |x, _| Message::Colour(ColourMsg::Slide(Box::new(slide(hex(Color { a: (x * 100.0).round() / 100.0, ..current })))))),
    };
    let shown = colours.percent.clone().unwrap_or_else(|| format!("{:.0}%", current.a * 100.0));
    let percent = controls::field("", &shown, move |t| {
        let value = t.trim().trim_end_matches('%').parse::<f32>().ok().filter(|v| (0.0..=100.0).contains(v));
        Message::Colour(ColourMsg::Percent(t, value.map(|v| Box::new(on(hex(Color { a: v / 100.0, ..current }))))))
    }, p);
    column![
        grid,
        column![rule, recent.push(add).wrap()].spacing(9),
        controls::field("#rrggbb", &typed, on_typed, p).size(12).line_height(Pixels(15.0)).padding([5, 8]),
        text(msg("settings.opacity", "Opacity")).size(11).line_height(Pixels(14.0)).color(p.text_muted),
        row![
            Canvas::new(opacity).width(Length::Fill).height(23),
            percent.size(12).line_height(Pixels(15.0)).padding([4, 5]).align_x(Alignment::Center).width(46),
        ]
        .spacing(10),
    ]
    .spacing(9)
    .width(236)
    .into()
}

/// What the "+" opens in the palette's place.
fn chooser<'a>(hsv: Hsv, typed: Option<String>, paint: impl Fn(Color) -> Box<Message> + Clone + 'a, p: ChartPalette) -> Element<'a, Message> {
    let colour = from_hsv(hsv);
    let shown = typed.clone().unwrap_or_else(|| hex6(colour));
    let fin = typed.as_deref().and_then(typed_colour).unwrap_or(colour);
    let add = Message::Colour(ColourMsg::Add(hex6(fin), paint(fin)));
    let swatch = container(Space::new().width(32).height(32))
        .style(move |_| container::Style { background: Some(colour.into()), border: iced::Border { radius: 6.0.into(), color: p.strong, width: 1.0 }, ..Default::default() });
    let field = controls::field("#rrggbb", &shown, |t| Message::Colour(ColourMsg::Typed(t)), p).size(12).line_height(Pixels(15.0)).padding([6, 9]).width(96).on_submit(add.clone());
    let button = button(container(text(msg("colour.add", "Add")).size(13)).center_y(Length::Fill))
        .height(30)
        .padding([0, 12])
        .style(controls::face(p, Some(p.surface), p.text, p.border, 6.0))
        .on_press(add);
    let drag = move |hsv: Hsv| Message::Colour(ColourMsg::Drag(hsv, paint(from_hsv(hsv))));
    let turn = drag.clone();
    let [h, s, v] = hsv;
    let area = Surface { kind: Kind::Area(hsv), knob: colour, on: Box::new(move |x, y| drag([h, x, 1.0 - y])) };
    let hue = Surface { kind: Kind::Hue(h), knob: from_hsv([h, 1.0, 1.0]), on: Box::new(move |_, y| turn([(y * 360.0).min(359.9), s, v])) };
    column![
        row![swatch, field, Space::new().width(Length::Fill), button].spacing(8).align_y(Alignment::Center),
        row![Canvas::new(area).width(Length::Fill).height(184), Canvas::new(hue).width(14).height(184)].spacing(10),
    ]
    .width(236)
    .into()
}

/// Room a knob may take past its track.
const OVER: f32 = 10.0;

fn wide(renderer: &Renderer, size: Size) -> Frame {
    Frame::with_bounds(renderer, Rectangle::new(Point::new(-OVER, -OVER), Size::new(size.width + 2.0 * OVER, size.height + 2.0 * OVER)))
}

/// The ring of the grid's chosen square.
struct Ring(Point, Color);

impl canvas::Program<Message> for Ring {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut f = wide(renderer, bounds.size());
        let path = Path::rounded_rectangle(Point::new(self.0.x - 3.0, self.0.y - 3.0), Size::new(26.0, 26.0), 7.0.into());
        f.stroke(&path, Stroke::default().with_color(self.1).with_width(2.0));
        vec![f.into_geometry()]
    }
}

enum Kind {
    Area(Hsv),
    Hue(f32),
    Opacity(Color),
}

/// A track with a knob, dragged anywhere on it; `on` takes the place as shares of its size.
struct Surface<'a> {
    kind: Kind,
    knob: Color,
    on: Box<dyn Fn(f32, f32) -> Message + 'a>,
}

impl canvas::Program<Message> for Surface<'_> {
    type State = bool;

    fn update(&self, held: &mut bool, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(bounds) => *held = true,
            Event::Mouse(mouse::Event::CursorMoved { .. }) if *held => {}
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if *held => {
                *held = false;
                return Some(canvas::Action::capture());
            }
            _ => return None,
        }
        let at = cursor.position()?;
        let share = |v: f32, size: f32| (v / size.max(1.0)).clamp(0.0, 1.0);
        Some(canvas::Action::publish((self.on)(share(at.x - bounds.x, bounds.width), share(at.y - bounds.y, bounds.height))).and_capture())
    }

    fn mouse_interaction(&self, held: &bool, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        match self.kind {
            _ if !*held && !cursor.is_over(bounds) => mouse::Interaction::default(),
            Kind::Area(_) => mouse::Interaction::Crosshair,
            _ => mouse::Interaction::Pointer,
        }
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let Size { width: w, height: h } = bounds.size();
        let mut f = wide(renderer, bounds.size());
        let across = |from: Color, to: Color| gradient::Linear::new(Point::ORIGIN, Point::new(w, 0.0)).add_stop(0.0, from).add_stop(1.0, to);
        let shade = Color { a: 0.35, ..Color::BLACK };
        match self.kind {
            Kind::Area([hue, s, v]) => {
                let all = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 4.0.into());
                f.fill(&all, across(Color::WHITE, from_hsv([hue, 1.0, 1.0])));
                f.fill(&all, gradient::Linear::new(Point::ORIGIN, Point::new(0.0, h)).add_stop(0.0, Color::TRANSPARENT).add_stop(1.0, Color::BLACK));
                let at = Point::new(s * w, (1.0 - v) * h);
                f.fill(&Path::circle(at, 8.0), shade);
                f.fill(&Path::circle(at, 7.0), Color::WHITE);
                f.fill(&Path::circle(at, 5.0), self.knob);
            }
            Kind::Hue(hue) => {
                let mut colours = gradient::Linear::new(Point::ORIGIN, Point::new(0.0, h));
                for i in 0..=6u8 {
                    colours = colours.add_stop(f32::from(i) / 6.0, from_hsv([f32::from(i) * 60.0, 1.0, 1.0]));
                }
                f.fill(&Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 3.0.into()), colours);
                let y = hue / 360.0 * h;
                let mut bar = |grow: f32, radius: f32, c: Color| {
                    f.fill(&Path::rounded_rectangle(Point::new(-2.0 - grow, y - 4.5 - grow), Size::new(w + 4.0 + 2.0 * grow, 9.0 + 2.0 * grow), radius.into()), c);
                };
                bar(1.0, 4.0, shade);
                bar(0.0, 3.0, Color::WHITE);
                bar(-2.0, 1.0, self.knob);
            }
            Kind::Opacity(c) => {
                const R: f32 = 6.5;
                let mid = h / 2.0;
                // The checkerboard, a pixel column at a time where the ends are round.
                let mut x = 0.0;
                while x < w {
                    let near = (x + 0.5).min(w - x - 0.5);
                    let (step, half) = if near < R { (1.0, (R * R - (R - near).powi(2)).sqrt()) } else { ((5.0 - x % 5.0).min(w - R - x).max(1.0), R) };
                    let mut y = mid - half;
                    while y < mid + half - 0.01 {
                        let line = ((y - mid + R) / 5.0 + 0.001).floor();
                        let end = (mid - R + (line + 1.0) * 5.0).min(mid + half);
                        let light = ((x / 5.0) as i32 + line as i32) % 2 == 0;
                        f.fill_rectangle(Point::new(x, y), Size::new(step, end - y), if light { Color::from_rgb8(0xd3, 0xd6, 0xda) } else { Color::from_rgb8(0x9a, 0xa0, 0xa6) });
                        y = end;
                    }
                    x += step;
                }
                let full = Color { a: 1.0, ..c };
                f.fill(&Path::rounded_rectangle(Point::new(0.0, mid - R), Size::new(w, 2.0 * R), R.into()), across(Color { a: 0.0, ..full }, full));
                let at = Point::new(c.a * w, mid);
                f.fill(&Path::circle(Point::new(at.x, at.y + 1.0), 8.5), Color { a: 0.3, ..Color::BLACK });
                f.fill(&Path::circle(at, 7.5), self.knob);
            }
        }
        vec![f.into_geometry()]
    }
}
