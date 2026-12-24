//! Where a dragged chart would land.

use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};

/// Over a chart while another is dragged: a wash and a dashed ring where it would land.
struct Drop(Option<(Color, Color)>);

impl<M> canvas::Program<M> for Drop {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let Some((wash, ring)) = self.0 else { return Vec::new() };
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color { a: 0.1, ..wash });
        let edge = Path::rectangle(Point::new(1.0, 1.0), Size::new(bounds.width - 2.0, bounds.height - 2.0));
        let dash = canvas::LineDash { segments: &[4.0, 4.0], offset: 0 };
        frame.stroke(&edge, Stroke { line_dash: dash, ..Stroke::default().with_color(ring).with_width(2.0) });
        vec![frame.into_geometry()]
    }
}

pub fn drop_mark<'a, M: 'a>(inks: Option<(Color, Color)>) -> Element<'a, M> {
    Canvas::new(Drop(inks)).width(Length::Fill).height(Length::Fill).into()
}
