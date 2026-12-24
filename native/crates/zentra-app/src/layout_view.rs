//! The layout's own pictures: its icon, the grid to pick one from, and the lines between charts.

use iced::widget::canvas::{self, Action, Canvas, Event, Frame, Geometry, Path, Stroke};
use iced::advanced::mouse::click;
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};
use zentra_chart::ChartPalette;
use zentra_workspace::grid::{Axis, LayoutId, MAX_TRACKS, Rect, Tracks};

use crate::state::Message;

struct Icon(LayoutId, Color);

impl canvas::Program<Message> for Icon {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.scale(bounds.width / 16.0);
        frame.translate(Vector::new(1.5, 1.5));
        const SIDE: f32 = 13.0;
        let line = Path::new(|b| {
            b.rounded_rectangle(Point::ORIGIN, Size::new(SIDE, SIDE), 1.5.into());
            for s in Tracks::even(self.0).splitters(self.0, SIDE, SIDE, 0.0) {
                b.move_to(Point::new(s.rect.x, s.rect.y));
                b.line_to(Point::new(s.rect.x + s.rect.w, s.rect.y + s.rect.h));
            }
        });
        frame.stroke(&line, Stroke::default().with_color(self.1).with_width(1.2));
        vec![frame.into_geometry()]
    }
}

pub fn icon<'a>(layout: LayoutId, size: f32, color: Color) -> Element<'a, Message> {
    Canvas::new(Icon(layout, color)).width(size).height(size).into()
}

const SQUARE: f32 = 24.0;
const STEP: f32 = SQUARE + 4.0;

/// Four by four squares: the ones up to the pointer light up, else those of the layout in use.
struct Picker {
    now: Option<LayoutId>,
    p: ChartPalette,
}

/// Column and row of the square under the pointer, from 1.
fn square(bounds: Rectangle, cursor: mouse::Cursor) -> Option<(usize, usize)> {
    let at = cursor.position_in(bounds)?;
    (at.x % STEP < SQUARE && at.y % STEP < SQUARE).then_some(((at.x / STEP) as usize + 1, (at.y / STEP) as usize + 1))
}

impl canvas::Program<Message> for Picker {
    /// The square the pointer was last on; a gap between squares keeps it.
    type State = Option<(usize, usize)>;

    fn update(&self, hover: &mut Self::State, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let (cols, rows) = square(bounds, cursor)?;
                Some(Action::publish(Message::SetLayout(LayoutId::grid(cols, rows))).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let next = if cursor.is_over(bounds) { square(bounds, cursor).or(*hover) } else { None };
                (std::mem::replace(hover, next) != next).then(Action::request_redraw)
            }
            _ => None,
        }
    }

    fn draw(&self, hover: &Self::State, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let shape = hover.or_else(|| self.now?.even()).unwrap_or((0, 0));
        for (col, row) in (0..MAX_TRACKS).flat_map(|c| (0..MAX_TRACKS).map(move |r| (c, r))) {
            let at = Point::new(col as f32 * STEP, row as f32 * STEP);
            if col < shape.0 && row < shape.1 {
                frame.fill(&Path::rounded_rectangle(at, Size::new(SQUARE, SQUARE), 4.0.into()), self.p.selected);
                continue;
            }
            frame.fill(&Path::rounded_rectangle(at, Size::new(SQUARE, SQUARE), 4.0.into()), Color { a: 0.06, ..self.p.bright });
            let edge = Path::rounded_rectangle(at + Vector::new(0.5, 0.5), Size::new(SQUARE - 1.0, SQUARE - 1.0), 3.5.into());
            frame.stroke(&edge, Stroke::default().with_color(Color { a: 0.08, ..self.p.text_muted }));
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _: &Self::State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if square(bounds, cursor).is_some() { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

pub fn picker<'a>(now: Option<LayoutId>, p: ChartPalette) -> Element<'a, Message> {
    let side = STEP * MAX_TRACKS as f32 - (STEP - SQUARE);
    Canvas::new(Picker { now, p }).width(side).height(side).into()
}

/// How wide the strip is that takes hold of the line between two charts.
const GRIP: f32 = 8.0;

struct Seam {
    axis: Axis,
    index: usize,
    /// The grid's length across the line, for the drag.
    length: f32,
    ink: Color,
}

#[derive(Default)]
pub struct Hold {
    over: bool,
    click: Option<click::Click>,
}

impl canvas::Program<Message> for Seam {
    type State = Hold;

    fn update(&self, hold: &mut Hold, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(bounds) => {
                let click = click::Click::new(cursor.position()?, mouse::Button::Left, hold.click);
                hold.click = Some(click);
                let message = match click.kind() {
                    click::Kind::Double => Message::SplitReset(self.axis),
                    _ => Message::SplitStart(self.axis, self.index, self.length),
                };
                Some(Action::publish(message).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let over = cursor.is_over(bounds);
                (std::mem::replace(&mut hold.over, over) != over).then(Action::request_redraw)
            }
            _ => None,
        }
    }

    fn draw(&self, hold: &Hold, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        if !hold.over {
            return Vec::new();
        }
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color { a: 0.1, ..self.ink });
        let middle = GRIP / 2.0 - 1.0;
        let (at, size) = match self.axis {
            Axis::Columns => (Point::new(middle, 0.0), Size::new(2.0, bounds.height)),
            Axis::Rows => (Point::new(0.0, middle), Size::new(bounds.width, 2.0)),
        };
        frame.fill_rectangle(at, size, Color { a: 0.55, ..self.ink });
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _: &Hold, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        match self.axis {
            _ if !cursor.is_over(bounds) => mouse::Interaction::default(),
            Axis::Columns => mouse::Interaction::ResizingColumn,
            Axis::Rows => mouse::Interaction::ResizingRow,
        }
    }
}

/// The strip over the gap `r` between charts, and its corner.
pub fn seam<'a>(axis: Axis, index: usize, r: Rect, length: f32, ink: Color) -> (Element<'a, Message>, Point) {
    let strip = Canvas::new(Seam { axis, index, length, ink });
    match axis {
        Axis::Columns => (strip.width(GRIP).height(r.h).into(), Point::new(r.x + (r.w - GRIP) / 2.0, r.y)),
        Axis::Rows => (strip.width(Length::Fixed(r.w)).height(GRIP).into(), Point::new(r.x, r.y + (r.h - GRIP) / 2.0)),
    }
}
