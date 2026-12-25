//! The platforms on screen: the page of the first start, the title bar's button with its menu, and
//! the question before live strategies stop.

use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineDash, LineJoin, Path, Stroke, path};
use iced::widget::{Space, column, container, mouse_area, opaque, row, stack, text};
use iced::{Alignment, Color, Element, Length, Padding, Point, Rectangle, Renderer, Theme, Vector, mouse, window};
use zentra_chart::{ChartPalette, weight, with_alpha};
use zentra_workspace::platform::Platform;

use crate::i18n::msg;
use crate::icons::button::{Status, Style, button as pressable};
use crate::icons::controls::{self, border, semibold};
use crate::icons::glyphs::{self, Part, Shape, glyph};
use crate::state::platform_app::{PickMsg, PlatformMsg, name, source};
use crate::state::tabs_app::{SEAM, platform_width};
use crate::state::window_frame::{self, FrameMsg};
use crate::state::{App, Menu, Message};
use crate::theme::{RADIUS, SEMIBOLD, rule};

static EXCHANGE: Shape = Shape {
    size: (24.0, 24.0),
    parts: &[Part {
        width: 1.8,
        alpha: 1.0,
        lines: &[
            (false, &[(4.0, 8.0), (19.0, 8.0)]),
            (false, &[(15.0, 4.0), (19.0, 8.0), (15.0, 12.0)]),
            (false, &[(20.0, 16.0), (5.0, 16.0)]),
            (false, &[(9.0, 12.0), (5.0, 16.0), (9.0, 20.0)]),
        ],
    }],
};
static CALENDAR: Shape = Shape {
    size: (24.0, 24.0),
    parts: &[Part {
        width: 1.8,
        alpha: 1.0,
        lines: &[
            (true, &[(5.0, 6.0), (19.0, 6.0), (19.0, 20.0), (5.0, 20.0)]),
            (false, &[(5.0, 10.0), (19.0, 10.0)]),
            (false, &[(9.0, 3.0), (9.0, 8.0)]),
            (false, &[(15.0, 3.0), (15.0, 8.0)]),
        ],
    }],
};
static BLOCK: Shape = Shape {
    size: (24.0, 24.0),
    parts: &[Part {
        width: 1.8,
        alpha: 1.0,
        lines: &[
            (true, &[(12.0, 3.0), (20.0, 7.5), (20.0, 16.5), (12.0, 21.0), (4.0, 16.5), (4.0, 7.5)]),
            (false, &[(4.0, 7.5), (12.0, 12.0), (20.0, 7.5)]),
            (false, &[(12.0, 12.0), (12.0, 21.0)]),
        ],
    }],
};

fn icon(platform: Platform) -> &'static Shape {
    match platform {
        Platform::Forex => &EXCHANGE,
        Platform::Futures => &CALENDAR,
        Platform::Crypto => &BLOCK,
    }
}

/// The platform's name after the brand mark, and the line that parts it from the tabs.
pub fn button<'a>(app: &App, p: ChartPalette) -> Element<'a, Message> {
    let open = app.menu == Some(Menu::Platform);
    let label = text(name(app.platform)).size(12).font(weight(zentra_chart::TABULAR, SEMIBOLD)).wrapping(text::Wrapping::None);
    let content = row![glyph(icon(app.platform), 15.0, p.frame_bright), container(label).width(Length::Fill), glyph(&glyphs::CHEVRON, 9.0, p.frame_bright)]
        .spacing(7)
        .align_y(Alignment::Center);
    let face = pressable(container(content).center_y(Length::Fill))
        .width(platform_width(app))
        .height(28)
        .padding([0, 9])
        .style(controls::face(ChartPalette { bright: p.frame_bright, ..p }, open.then_some(with_alpha(p.frame_bright, 0.12)), p.frame_bright, Color::TRANSPARENT, RADIUS))
        .on_press(Message::OpenMenu(Menu::Platform));
    let line = container(Space::new().width(1).height(16)).style(move |_| container::Style { background: Some(with_alpha(p.frame_muted, 0.4).into()), ..Default::default() });
    row![face, container(line).center_x(SEAM)].align_y(Alignment::Center).into()
}

pub fn menu<'a>(app: &App, p: ChartPalette) -> Element<'a, Message> {
    let rows = Platform::ALL.map(|platform| {
        let here = platform == app.platform;
        let ink = |c: Color| if platform.available() { c } else { c.scale_alpha(0.5) };
        let words = column![text(name(platform)).size(13).font(semibold()).color(ink(p.bright)), text(source(platform)).size(12).color(ink(p.text_muted))].spacing(1);
        let tick: Element<'a, Message> = if here { glyph(&glyphs::CHECK, 14.0, p.accent) } else { Space::new().into() };
        pressable(container(row![glyph(icon(platform), 20.0, ink(p.bright)), container(words).width(Length::Fill), tick].spacing(12).align_y(Alignment::Center)).center_y(Length::Fill))
            .width(Length::Fill)
            .height(54)
            .padding([0, 11])
            .style(controls::face(p, here.then_some(p.selected), p.bright, Color::TRANSPARENT, RADIUS))
            .on_press_maybe(platform.available().then_some(Message::Platform(PlatformMsg::Ask(platform))))
            .into()
    });
    container(column(rows)).width(306).padding(6).style(controls::popup(p, p.border, RADIUS)).into()
}

/// Asked before the switch stops `live` strategies.
pub fn question<'a>(to: Platform, live: usize, p: ChartPalette) -> Element<'a, Message> {
    let line = if live == 1 {
        msg("platform.ask.one", "1 live strategy will stop. Your open positions stay at the broker with their SL and TP.").to_string()
    } else {
        msg("platform.ask.many", "{n} live strategies will stop. Your open positions stay at the broker with their SL and TP.").replace("{n}", &live.to_string())
    };
    let choice = |label: &'static str, fill: Option<Color>, ink: Color, edge: Color, message: PlatformMsg| {
        pressable(container(text(label).size(13).font(semibold())).center_y(Length::Fill)).height(44).padding([0, 18]).style(move |theme, status| {
            let mut look = controls::face(p, None, ink, edge, RADIUS)(theme, status);
            if let Some(fill) = fill {
                look.background = Some(if status == Status::Active { fill } else { fill.scale_alpha(0.88) }.into());
            }
            look
        })
        .on_press(Message::Platform(message))
    };
    let foot = row![
        Space::new().width(Length::Fill),
        choice(msg("drawing.settings.cancel", "Cancel"), None, p.text, p.strong, PlatformMsg::Cancel),
        choice(msg("platform.stop", "Stop and switch"), Some(p.accent), p.on_fill, Color::TRANSPARENT, PlatformMsg::Confirm),
    ]
    .spacing(8);
    let body = column![
        text(msg("platform.ask", "Switch to {name}?").replace("{name}", name(to))).size(16).font(semibold()).color(p.bright),
        text(line).size(14).line_height(iced::Pixels(20.0)).color(p.text),
        Space::new().height(2),
        foot,
    ]
    .spacing(10);
    let panel = container(body).width(400).padding(22).style(controls::popup(p, p.border, RADIUS));
    let veil = container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style { background: Some(Color { a: 0.5, ..Color::BLACK }.into()), ..Default::default() });
    stack![opaque(mouse_area(veil).on_press(Message::Platform(PlatformMsg::Cancel))), container(opaque(panel)).center(Length::Fill)].into()
}

/// The page of the first start. `focus` is the card the keyboard is on.
pub fn picker<'a>(focus: Option<Platform>, id: window::Id, maximized: bool, p: ChartPalette) -> Element<'a, Message> {
    let bar = row![container(glyph(&glyphs::BRAND, 20.0, p.frame_muted)).width(Length::Fill).padding(Padding { left: 10.0, ..Padding::ZERO }), window_frame::buttons(id, maximized, p)]
        .align_y(Alignment::Center)
        .height(window_frame::HEADER);
    let bar = container(mouse_area(bar).on_press(Message::Frame(id, FrameMsg::Grab))).style(move |_| container::Style { background: Some(p.frame.into()), ..Default::default() });
    let head = column![
        text(msg("platform.title", "What do you trade?")).size(24).line_height(iced::Pixels(30.0)).font(semibold()).color(p.bright),
        text(msg("platform.hint", "You can switch any time from the title bar.")).size(14).line_height(iced::Pixels(20.0)).color(p.text_muted),
    ]
    .spacing(8);
    let cards = row(Platform::ALL.map(|platform| card(platform, focus == Some(platform), p))).spacing(18);
    let page = container(column![head, cards].spacing(28).max_width(936)).center(Length::Fill).padding(Padding { top: 32.0, right: 24.0, bottom: 68.0, left: 24.0 });
    let root = container(column![bar, rule(p), page]).style(move |_| container::Style { background: Some(p.bg.into()), text_color: Some(p.text), ..Default::default() });
    let mut layers = stack![root].width(Length::Fill).height(Length::Fill);
    if !maximized {
        layers = layers.push(window_frame::edges(id));
    }
    layers.into()
}

fn card<'a>(platform: Platform, focused: bool, p: ChartPalette) -> Element<'a, Message> {
    let open = platform.available();
    let ink = move |c: Color| if open { c } else { c.scale_alpha(0.5) };
    let words = column![
        text(name(platform)).size(16).line_height(iced::Pixels(20.0)).font(semibold()).color(ink(p.bright)),
        text(source(platform)).size(13).line_height(iced::Pixels(19.0)).color(ink(p.text_muted)),
    ]
    .spacing(6)
    .padding(Padding { top: 18.0, right: 20.0, bottom: 22.0, left: 20.0 });
    let picture = Canvas::new(Picture { platform, p, open }).width(Length::Fill).height(188);
    pressable(column![picture, rule(p), words])
        .width(Length::Fill)
        .padding(1)
        .style(move |_, status| {
            let lit = open && (focused || matches!(status, Status::Hovered | Status::Pressed));
            Style {
                background: Some(if lit { p.surface } else { p.bg }.into()),
                text_color: p.text,
                border: border(if lit { p.accent } else { p.border }, 1.0, RADIUS),
                ..Default::default()
            }
        })
        .on_press_maybe(open.then_some(Message::Pick(PickMsg::Choose(platform))))
        .into()
}

/// A card's drawing, in a box of 260 by 150.
struct Picture {
    platform: Platform,
    p: ChartPalette,
    /// Paler when the platform cannot be chosen.
    open: bool,
}

struct Pen {
    frame: Frame,
    pale: f32,
}

impl Pen {
    fn line(&mut self, color: Color, width: f32, dash: &[f32], build: impl FnOnce(&mut path::Builder)) {
        let stroke = Stroke { line_cap: LineCap::Round, line_join: LineJoin::Round, line_dash: LineDash { segments: dash, offset: 0 }, ..Stroke::default() };
        self.frame.stroke(&Path::new(build), stroke.with_color(color.scale_alpha(self.pale)).with_width(width));
    }

    fn lines(&mut self, color: Color, width: f32, lines: &[&[(f32, f32)]]) {
        self.line(color, width, &[], |b| {
            for line in lines {
                b.move_to(line[0].into());
                line[1..].iter().for_each(|p| b.line_to((*p).into()));
            }
        });
    }

    /// Filled, then outlined.
    fn shape(&mut self, path: &Path, fill: Color, edge: Color, width: f32) {
        self.frame.fill(path, fill);
        self.frame.stroke(path, Stroke { line_join: LineJoin::Round, ..Stroke::default() }.with_color(edge.scale_alpha(self.pale)).with_width(width));
    }
}

impl canvas::Program<Message> for Picture {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut pen = Pen { frame: Frame::new(renderer, bounds.size()), pale: if self.open { 1.0 } else { 0.5 } };
        let scale = (bounds.width / 260.0).min((bounds.height - 32.0) / 150.0);
        pen.frame.translate(Vector::new((bounds.width - 260.0 * scale) / 2.0, (bounds.height - 150.0 * scale) / 2.0));
        pen.frame.scale(scale);
        match self.platform {
            Platform::Forex => coins(&mut pen, self.p),
            Platform::Futures => calendars(&mut pen, self.p),
            Platform::Crypto => blocks(&mut pen, self.p),
        }
        vec![pen.frame.into_geometry()]
    }
}

fn arc(center: (f32, f32), radii: (f32, f32), from: f32, to: f32) -> path::arc::Elliptical {
    let angle = |degrees: f32| iced::Radians(degrees.to_radians());
    path::arc::Elliptical { center: center.into(), radii: Vector::new(radii.0, radii.1), rotation: iced::Radians(0.0), start_angle: angle(from), end_angle: angle(to) }
}

/// Two currencies before a globe.
fn coins(pen: &mut Pen, p: ChartPalette) {
    pen.line(p.border, 1.0, &[], |b| {
        b.circle(Point::new(130.0, 75.0), 66.0);
        b.ellipse(arc((130.0, 75.0), (28.0, 66.0), 0.0, 360.0));
    });
    pen.lines(p.border, 1.0, &[&[(64.0, 75.0), (196.0, 75.0)], &[(74.0, 40.0), (186.0, 40.0)], &[(74.0, 110.0), (186.0, 110.0)]]);
    for at in [Point::new(99.0, 68.0), Point::new(161.0, 84.0)] {
        pen.shape(&Path::circle(at, 37.0), p.surface, p.accent, 2.0);
        pen.line(p.strong, 1.0, &[], |b| b.circle(at, 30.0));
        if at.x < 130.0 {
            pen.line(p.bright, 2.6, &[], |b| b.ellipse(arc((100.8, 68.0), (15.0, 15.0), 47.2, 312.8)));
            pen.lines(p.bright, 2.6, &[&[(81.0, 64.0), (101.0, 64.0)], &[(81.0, 72.0), (99.0, 72.0)]]);
        } else {
            pen.line(p.bright, 2.6, &[], |b| {
                b.move_to(Point::new(171.0, 75.0));
                let mut curve = |a: (f32, f32), c: (f32, f32), to: (f32, f32)| b.bezier_curve_to(a.into(), c.into(), to.into());
                curve((170.0, 70.0), (166.0, 68.0), (161.0, 68.0));
                curve((155.0, 68.0), (151.0, 71.0), (151.0, 76.0));
                curve((151.0, 87.0), (171.0, 81.0), (171.0, 92.0));
                curve((171.0, 97.0), (167.0, 100.0), (161.0, 100.0));
                curve((155.0, 100.0), (151.0, 97.0), (150.0, 92.0));
            });
            pen.lines(p.bright, 2.6, &[&[(161.0, 63.0), (161.0, 105.0)]]);
        }
    }
}

/// One contract month behind another, the first with its candles.
fn calendars(pen: &mut Pen, p: ChartPalette) {
    for (x, y, fill) in [(106.0, 14.0, p.bg), (82.0, 24.0, p.bg), (58.0, 34.0, p.surface)] {
        pen.shape(&Path::rounded_rectangle(Point::new(x, y), iced::Size::new(112.0, 104.0), 6.0.into()), fill, p.strong, 1.5);
    }
    pen.lines(p.accent, 2.0, &[&[(58.0, 56.0), (170.0, 56.0)]]);
    pen.lines(p.accent, 3.0, &[&[(82.0, 29.0), (82.0, 39.0)], &[(146.0, 29.0), (146.0, 39.0)]]);
    // x, high, low, top, height, up
    for (x, high, low, top, height, up) in [
        (74.0, 88.0, 120.0, 96.0, 18.0, false),
        (90.0, 82.0, 114.0, 88.0, 20.0, true),
        (106.0, 76.0, 104.0, 80.0, 17.0, true),
        (122.0, 80.0, 108.0, 84.0, 14.0, false),
        (138.0, 64.0, 98.0, 69.0, 23.0, true),
        (154.0, 56.0, 84.0, 60.0, 17.0, true),
    ] {
        let color = if up { p.bull } else { p.bear };
        pen.lines(color, 1.5, &[&[(x, high), (x, low)]]);
        pen.frame.fill_rectangle(Point::new(x - 4.0, top), iced::Size::new(8.0, height), color.scale_alpha(pen.pale));
    }
    pen.lines(p.strong, 3.0, &[&[(178.0, 45.0), (186.0, 45.0)], &[(202.0, 35.0), (210.0, 35.0)]]);
}

/// Three blocks on a chain.
fn blocks(pen: &mut Pen, p: ChartPalette) {
    pen.line(p.accent, 2.0, &[4.0, 6.0], |b| {
        b.move_to(Point::new(48.0, 98.0));
        b.line_to(Point::new(130.0, 54.0));
        b.line_to(Point::new(212.0, 98.0));
    });
    pen.line(p.strong, 2.0, &[4.0, 6.0], |b| {
        b.move_to(Point::new(48.0, 98.0));
        b.line_to(Point::new(212.0, 98.0));
    });
    for (x, y, fill, edge) in [(48.0, 70.0, p.surface, p.strong), (212.0, 70.0, p.surface, p.strong), (130.0, 30.0, p.selected, p.accent)] {
        let hexagon = Path::new(|b| {
            b.move_to(Point::new(x, y));
            for (dx, dy) in [(25.0, 14.0), (25.0, 42.0), (0.0, 56.0), (-25.0, 42.0), (-25.0, 14.0)] {
                b.line_to(Point::new(x + dx, y + dy));
            }
            b.close();
        });
        pen.shape(&hexagon, fill, edge, 2.0);
        pen.lines(edge, 2.0, &[&[(x - 25.0, y + 14.0), (x, y + 28.0), (x + 25.0, y + 14.0)], &[(x, y + 28.0), (x, y + 56.0)]]);
    }
    for x in [89.0, 171.0] {
        pen.frame.fill(&Path::circle(Point::new(x, 76.0), 4.0), p.bull.scale_alpha(pen.pale));
    }
}
