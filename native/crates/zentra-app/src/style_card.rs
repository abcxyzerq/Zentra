//! A style in Settings: a small picture of the app in it, its name and a line about it.

use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path};
use iced::widget::{column, container, text};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};
use serde_json::json;
use zentra_chart::{ChartPalette, Style, id_of, with_alpha};

use crate::i18n::msg;
use crate::icons::button::button;
use crate::icons::controls;
use crate::state::Message;
use crate::state::dialogs::DialogMsg;
use crate::state::prefs::PrefMsg;

const PICTURE: f32 = 74.0;

pub fn style_card<'a>(style: Style, light: bool, chosen: bool, p: ChartPalette) -> Element<'a, Message> {
    let (id, name, note) = match style {
        Style::Quiet => ("quiet", msg("settings.look.quiet", "Quiet"), msg("settings.look.quiet_note", "Flat gray, soft lines")),
        Style::Halo => ("halo", msg("settings.look.halo", "Halo"), msg("settings.look.halo_note", "Smoke and thin glass")),
        Style::Classic => ("classic", msg("settings.look.classic", "Classic"), msg("settings.look.classic_note", "High contrast, rounded cards")),
        Style::Pastel => ("pastel", msg("settings.look.pastel", "Pastel"), msg("settings.look.pastel_note", "Soft indigo in a mauve frame")),
    };
    let look = id_of(style, light);
    let words = column![
        text(name).size(12).font(controls::semibold()).color(if chosen { p.bright } else { p.text }),
        text(note).size(11).line_height(1.3).color(p.text_muted),
    ]
    .spacing(2);
    let body = column![Canvas::new(Picture(ChartPalette::of(look))).width(Length::Fill).height(PICTURE), container(words).height(46).padding([0, 4])].spacing(8);
    let edge = if chosen { p.accent } else { p.border };
    let card = button(body)
        .width(Length::Fill)
        .padding(6)
        .style(controls::face(p, chosen.then(|| with_alpha(p.bright, 0.05)), p.text, edge, 8.0))
        .on_press(Message::Dialog(DialogMsg::Pref(PrefMsg::Set("theme", json!(look)))));
    container(card).width(Length::Fill).id(format!("style:{id}")).into()
}

struct Picture(ChartPalette);

impl<M> canvas::Program<M> for Picture {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let (head, foot, rail, side) = (10.0, 9.0, 9.0, 36.0);
        let p = &self.0;
        let mut f = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let mut block = |x: f32, y: f32, w: f32, h: f32, c: Color| f.fill_rectangle(Point::new(x, y), Size::new(w, h), c);
        block(0.0, 0.0, w, h, if p.halo { p.frame } else { p.surface });
        block(0.0, 0.0, w, head, p.frame);
        let (top, bottom, right) = (head, h - foot, w - side);
        block(0.0, top, w, bottom - top, p.bg);
        block(right, top, side, bottom - top, p.surface);
        for (x, y, w, h) in [(0.0, top, w, 1.0), (0.0, bottom, w, 1.0), (rail, top, 1.0, bottom - top), (right, top, 1.0, bottom - top)] {
            block(x, y, w, h, p.border);
        }
        block(5.0, 4.0, 22.0, 3.0, p.frame_text);
        for i in 0..4 {
            block(3.0, top + 6.0 + i as f32 * 8.0, 3.0, 3.0, p.text_muted);
        }
        block(right + 6.0, top + 7.0, 11.0, 8.0, p.sell_bg);
        block(right + 19.0, top + 7.0, 11.0, 8.0, p.buy_bg);
        block(right + 6.0, top + 21.0, 24.0, 3.0, p.text_muted);
        block(right + 6.0, bottom - 13.0, 24.0, 7.0, p.accent);
        // Open and close from the top of the chart, 0 to 1.
        let bars = [(0.78, 0.6), (0.62, 0.7), (0.7, 0.46), (0.46, 0.54), (0.54, 0.32), (0.32, 0.4), (0.4, 0.18)];
        let (room, step) = (bottom - top - 10.0, (right - rail - 14.0) / bars.len() as f32);
        for (i, (open, close)) in bars.into_iter().enumerate() {
            let (x, y) = (rail + 10.0 + i as f32 * step, top + 5.0 + room * f32::min(open, close));
            let (ink, tall) = (if close < open { p.bull } else { p.bear }, room * (open - close).abs());
            block(x + 2.0, y - 4.0, 1.0, tall + 8.0, ink);
            block(x, y, 5.0, tall, ink);
        }
        if p.halo {
            f.with_clip(Rectangle::new(Point::new(rail, top), Size::new(right - rail, bottom - top)), |f| {
                for r in [44.0, 36.0, 28.0, 20.0, 12.0] {
                    f.fill(&Path::circle(Point::new(right - 14.0, top + 14.0), r), with_alpha(Color::WHITE, 0.02));
                }
            });
        }
        vec![f.into_geometry()]
    }
}
