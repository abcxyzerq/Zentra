//! The interface's own line icons, drawn by us from the flattened paths of `icon_shapes`.

use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Element, Point, Rectangle, Renderer, Theme, Vector, mouse};

pub use shapes::*;

// Generated from the whole icon set, used or not.
#[allow(dead_code)]
#[path = "icon_shapes.rs"]
mod shapes;

/// Whether the line closes, and its points. One point is a dot as wide as the pen.
type Line = (bool, &'static [(f32, f32)]);

#[derive(Debug)]
pub struct Part {
    /// The pen in the units of the box; 0 fills the lines.
    pub width: f32,
    pub alpha: f32,
    pub lines: &'static [Line],
}

#[derive(Debug)]
pub struct Shape {
    /// The box the points are in.
    pub size: (f32, f32),
    pub parts: &'static [Part],
}

struct Glyph {
    shape: &'static Shape,
    color: Color,
    /// A pen in place of the shape's own, in the units of the box.
    pen: Option<f32>,
    /// The ink under the pointer, and how far beside the icon that starts.
    hover: Option<(Color, f32)>,
}

impl<Message> canvas::Program<Message> for Glyph {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let ink = self.hover.filter(|h| cursor.is_over(bounds.expand(h.1))).map_or(self.color, |h| h.0);
        // On a whole pixel, as a browser puts it: between two, every line turns into two dim ones.
        let scale = zentra_chart::pixel_scale();
        let whole = |v: f32| (v * scale + 0.499).floor() / scale - v;
        frame.translate(Vector::new(whole(bounds.x), whole(bounds.y)));
        let k = bounds.width / self.shape.size.0;
        let at = |p: (f32, f32)| Point::new(p.0 * k, p.1 * k);
        for part in self.shape.parts {
            let color = ink.scale_alpha(part.alpha);
            let width = if part.width > 0.0 { self.pen.unwrap_or(part.width) * k } else { 0.0 };
            let line = Path::new(|b| {
                for (closed, points) in part.lines.iter().filter(|l| l.1.len() > 1) {
                    b.move_to(at(points[0]));
                    for p in &points[1..] {
                        b.line_to(at(*p));
                    }
                    if *closed {
                        b.close();
                    }
                }
            });
            if width == 0.0 {
                frame.fill(&line, color);
                continue;
            }
            frame.stroke(&line, Stroke { line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default().with_color(color).with_width(width) });
            for (_, points) in part.lines.iter().filter(|l| l.1.len() == 1) {
                frame.fill(&Path::circle(at(points[0]), width / 2.0), color);
            }
        }
        vec![frame.into_geometry()]
    }
}

pub fn glyph<'a, Message: 'a>(shape: &'static Shape, size: f32, color: Color) -> Element<'a, Message> {
    let height = size * shape.size.1 / shape.size.0;
    Canvas::new(Glyph { shape, color, pen: None, hover: None }).width(size).height(height).into()
}

/// The icon with a thin line, as the drawing rail and its lists show it at 24 px.
pub fn thin<'a, Message: 'a>(shape: &'static Shape, size: f32, color: Color) -> Element<'a, Message> {
    let pen = (shape.size.0 == 24.0).then_some(1.0);
    Canvas::new(Glyph { shape, color, pen, hover: None }).width(size).height(size).into()
}

/// `thin`, in another ink while the pointer is on it or less than `around` beside it.
pub fn lit<'a, Message: 'a>(shape: &'static Shape, size: f32, color: Color, hover: Color, around: f32) -> Element<'a, Message> {
    let pen = (shape.size.0 == 24.0).then_some(1.0);
    Canvas::new(Glyph { shape, color, pen, hover: Some((hover, around)) }).width(size).height(size).into()
}

/// A line as wide and dashed as the style it stands for.
struct Dash {
    width: f32,
    style: String,
    color: Color,
}

impl<Message> canvas::Program<Message> for Dash {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.scale(bounds.width / 24.0);
        let segments: &[f32] = match self.style.as_str() {
            "dashed" => &[5.0, 3.0],
            "dotted" => &[1.5, 3.0],
            _ => &[],
        };
        let pen = Stroke {
            line_cap: LineCap::Round,
            line_dash: canvas::LineDash { segments, offset: 0 },
            ..Stroke::default().with_color(self.color).with_width(self.width)
        };
        frame.stroke(&Path::line(Point::new(3.5, 12.0), Point::new(20.5, 12.0)), pen);
        vec![frame.into_geometry()]
    }
}

pub fn dash<'a, Message: 'a>(width: f32, style: &str, size: f32, color: Color) -> Element<'a, Message> {
    Canvas::new(Dash { width, style: style.into(), color }).width(size).height(size).into()
}
