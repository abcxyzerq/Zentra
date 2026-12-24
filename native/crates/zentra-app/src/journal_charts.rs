//! The Journal's canvases: the net P&L curve, the days, the hours, the activity calendar and
//! picture thumbnails. Each drawing is kept until its data changes; only the hover is redrawn.

use iced::widget::canvas::{self, Action, Cache, Canvas, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};
use zentra_chart::{ChartPalette, with_alpha};
use zentra_journal::format as fmt;
use zentra_journal::pages::{Activity, DayBar};
use zentra_journal::time::{self, Zone};
use zentra_journal::BreakdownRow;

use crate::state::Message;

fn label(frame: &mut Frame, content: String, at: Point, size: f32, color: Color, align: iced::alignment::Horizontal) {
    frame.fill_text(Text {
        content,
        position: at,
        size: size.into(),
        color,
        font: zentra_chart::TABULAR,
        align_x: align.into(),
        align_y: iced::alignment::Vertical::Center,
        shaping: iced::widget::text::Shaping::Advanced,
        ..Text::default()
    });
}

/// A hover text near `at`, kept inside the canvas.
fn bubble(frame: &mut Frame, content: String, at: Point, p: ChartPalette) {
    let size = frame.size();
    let width = content.chars().count() as f32 * 6.6 + 14.0;
    let x = (at.x - width / 2.0).clamp(0.0, (size.width - width).max(0.0));
    let y = if at.y > 34.0 { at.y - 30.0 } else { at.y + 10.0 };
    frame.fill(&Path::rounded_rectangle(Point::new(x, y), Size::new(width, 22.0), 6.0.into()), p.elevated);
    frame.stroke(&Path::rounded_rectangle(Point::new(x, y), Size::new(width, 22.0), 6.0.into()), Stroke::default().with_color(p.border));
    label(frame, content, Point::new(x + width / 2.0, y + 11.0), 12.0, p.text, iced::alignment::Horizontal::Center);
}

/// Redraw while the pointer is over it, and once more when it leaves.
fn follow(inside: &mut bool, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<Message>> {
    let now = cursor.is_over(bounds);
    let was = std::mem::replace(inside, now);
    (matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft)) && (now || was)).then(Action::request_redraw)
}

/// What the curve's x axis writes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Axis {
    Day,
    Clock,
}

/// A step of 1, 2, 2.5 or 5 times a power of ten that gives about `ticks` lines over `range`.
pub fn nice_step(range: f64, ticks: f64) -> f64 {
    let raw = range / ticks;
    if raw <= 0.0 || !raw.is_finite() {
        return 1.0;
    }
    let power = 10f64.powf(raw.log10().floor());
    let unit = raw / power;
    let nice = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().min_by(|a, b| (a / unit).ln().abs().total_cmp(&(b / unit).ln().abs())).unwrap_or(1.0);
    nice * power
}

const CURVE_TOP: f32 = 32.0;
const CURVE_BOTTOM: f32 = 54.0;
const CURVE_AXIS: f32 = 62.0;

/// Where the curve's points go in a canvas of `size`.
pub fn curve_points(points: &[(i64, f64)], size: Size) -> Vec<Point> {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return Vec::new() };
    let low = points.iter().fold(0.0f64, |m, p| m.min(p.1));
    let high = points.iter().fold(0.0f64, |m, p| m.max(p.1));
    let range = if high > low { high - low } else { 1.0 };
    let span = (last.0 - first.0).max(1) as f64;
    let (w, h) = (size.width - CURVE_AXIS, size.height - CURVE_TOP - CURVE_BOTTOM);
    let (top, h) = if h > 20.0 { (CURVE_TOP, h) } else { (4.0, size.height - 24.0) };
    points
        .iter()
        .map(|&(x, y)| Point::new(((x - first.0) as f64 / span) as f32 * w, top + ((high - y) / range) as f32 * h))
        .collect()
}

struct Curve<'a> {
    points: &'a [(i64, f64)],
    axis: Axis,
    zone: Zone,
    cache: Option<&'a Cache>,
    p: ChartPalette,
}

impl Curve<'_> {
    fn stamp(&self, t: i64) -> String {
        match self.axis {
            Axis::Clock => fmt::clock(t, self.zone),
            Axis::Day => {
                let (_, m, d) = time::civil_from_days(time::local_day(t, self.zone));
                format!("{d:02} {}", time::short_month(m))
            }
        }
    }

    fn paint(&self, frame: &mut Frame) {
        let size = frame.size();
        let (Some(first), Some(last)) = (self.points.first(), self.points.last()) else { return };
        let at = curve_points(self.points, size);
        // Many points on one pixel column draw as their extremes.
        let mut path: Vec<Point> = Vec::new();
        if at.len() > 2 * size.width as usize {
            for column in at.chunk_by(|a, b| a.x as u32 == b.x as u32) {
                let low = column.iter().copied().min_by(|a, b| a.y.total_cmp(&b.y));
                let high = column.iter().copied().max_by(|a, b| a.y.total_cmp(&b.y));
                path.extend(low.into_iter().chain(high));
            }
        } else {
            path = at;
        }
        let line = Path::new(|b| {
            for (i, point) in path.iter().enumerate() {
                if i == 0 { b.move_to(*point) } else { b.line_to(*point) }
            }
        });
        frame.stroke(&line, Stroke::default().with_color(self.p.accent).with_width(1.6));
        if self.points.len() == 1 {
            frame.fill(&Path::circle(path[0], 3.0), self.p.accent);
        }
        let low = self.points.iter().fold(0.0f64, |m, p| m.min(p.1));
        let high = self.points.iter().fold(0.0f64, |m, p| m.max(p.1));
        let step = nice_step(high - low, if size.height > 200.0 { 4.0 } else { 2.0 });
        let probe = [(first.0, low), (first.0, high)];
        let ends = curve_points(&probe, size);
        let mut value = (low / step).ceil() * step;
        while value <= high + step * 1e-6 {
            let share = if high > low { ((high - value) / (high - low)) as f32 } else { 0.0 };
            let y = ends[1].y + (ends[0].y - ends[1].y) * share;
            // Adding zero turns a negative zero into zero.
            label(frame, fmt::money(value + 0.0), Point::new(size.width - CURVE_AXIS + 8.0, y), 12.0, self.p.text_muted, iced::alignment::Horizontal::Left);
            value += step;
        }
        let w = size.width - CURVE_AXIS;
        let ticks = ((w / 100.0) as usize).clamp(2, 10);
        for i in 0..ticks {
            let share = i as f64 / (ticks - 1) as f64;
            let t = first.0 + ((last.0 - first.0) as f64 * share) as i64;
            let x = w * share as f32;
            let (x, align) = match i {
                0 => (1.0, iced::alignment::Horizontal::Left),
                i if i == ticks - 1 => (w, iced::alignment::Horizontal::Right),
                _ => (x, iced::alignment::Horizontal::Center),
            };
            label(frame, self.stamp(t), Point::new(x, size.height - 10.0), 12.0, self.p.text_muted, align);
        }
    }
}

impl canvas::Program<Message> for Curve<'_> {
    type State = bool;

    fn update(&self, inside: &mut bool, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<Message>> {
        follow(inside, event, bounds, cursor)
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _: &Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let base = match self.cache {
            Some(cache) => cache.draw(renderer, bounds.size(), |frame| self.paint(frame)),
            None => {
                let mut frame = Frame::new(renderer, bounds.size());
                self.paint(&mut frame);
                frame.into_geometry()
            }
        };
        let mut over = Frame::new(renderer, bounds.size());
        if let Some(pointer) = cursor.position_in(bounds) {
            let at = curve_points(self.points, bounds.size());
            let near = at.iter().enumerate().min_by(|a, b| (a.1.x - pointer.x).abs().total_cmp(&(b.1.x - pointer.x).abs()));
            if let Some((i, point)) = near {
                over.fill(&Path::circle(*point, 3.5), self.p.accent);
                let (t, v) = self.points[i];
                let stamp = if self.axis == Axis::Day { fmt::when(t, self.zone) } else { fmt::clock(t, self.zone) };
                bubble(&mut over, format!("{stamp} · {}", fmt::signed(v)), *point, self.p);
            }
        }
        vec![base, over.into_geometry()]
    }
}

pub fn curve<'a>(points: &'a [(i64, f64)], size: Size, axis: Axis, zone: Zone, cache: &'a Cache, p: ChartPalette) -> Element<'a, Message> {
    Canvas::new(Curve { points, axis, zone, cache: Some(cache), p }).width(size.width).height(size.height).into()
}

/// The chosen day's curve: its data changes with the day, so it keeps no drawing.
pub fn day_curve<'a>(points: &'a [(i64, f64)], size: Size, zone: Zone, p: ChartPalette) -> Element<'a, Message> {
    Canvas::new(Curve { points, axis: Axis::Clock, zone, cache: None, p }).width(size.width).height(size.height).into()
}

/// The bars of the days in a canvas of `size`: one column each, the bar in its middle.
pub fn day_rects(bars: &[DayBar], size: Size) -> Vec<Rectangle> {
    let column = size.width / bars.len().max(1) as f32;
    let under = if bars.iter().any(|b| b.value.is_some()) { 38.0 } else { 21.0 };
    let plot = (size.height - under).max(1.0);
    bars.iter()
        .enumerate()
        .map(|(i, b)| Rectangle {
            x: (i as f32 + 0.32) * column,
            y: b.top as f32 / 100.0 * plot,
            width: column * 0.36,
            height: (b.height as f32 / 100.0 * plot).max(1.0),
        })
        .collect()
}

struct Days<'a> {
    bars: &'a [DayBar],
    cache: &'a Cache,
    p: ChartPalette,
}

impl canvas::Program<Message> for Days<'_> {
    type State = bool;

    fn update(&self, inside: &mut bool, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<Message>> {
        follow(inside, event, bounds, cursor)
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _: &Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let p = self.p;
        let column = bounds.width / self.bars.len().max(1) as f32;
        let base = self.cache.draw(renderer, bounds.size(), |frame| {
            let centre = iced::alignment::Horizontal::Center;
            for (i, (bar, r)) in self.bars.iter().zip(day_rects(self.bars, bounds.size())).enumerate() {
                let color = if bar.net > 0.0 { p.bull } else if bar.net < 0.0 { p.bear } else { p.text_muted };
                frame.fill(&Path::rounded_rectangle(r.position(), r.size(), 2.0.into()), color);
                let x = (i as f32 + 0.5) * column;
                if let Some(value) = &bar.value {
                    let ink = if bar.net > 0.0 { p.up_text } else if bar.net < 0.0 { p.down_text } else { p.text };
                    label(frame, value.clone(), Point::new(x, bounds.height - 26.0), 12.0, ink, centre);
                }
                if let Some(date) = &bar.date {
                    // The first column's date starts at the edge instead of being cut.
                    let (x, align) = if i == 0 { (0.0, iced::alignment::Horizontal::Left) } else { (x, centre) };
                    label(frame, date.clone(), Point::new(x, bounds.height - 8.5), 12.0, p.text_muted, align);
                }
            }
        });
        let mut over = Frame::new(renderer, bounds.size());
        if let Some(pointer) = cursor.position_in(bounds)
            && let Some(bar) = self.bars.get((pointer.x / column) as usize)
        {
            bubble(&mut over, format!("{} · {}", fmt::short_day(&bar.day), fmt::signed(bar.net)), pointer, p);
        }
        vec![base, over.into_geometry()]
    }
}

pub fn day_bars<'a>(bars: &'a [DayBar], size: Size, cache: &'a Cache, p: ChartPalette) -> Element<'a, Message> {
    Canvas::new(Days { bars, cache, p }).width(size.width).height(size.height).into()
}

struct Hours<'a> {
    rows: &'a [BreakdownRow],
    cache: &'a Cache,
    p: ChartPalette,
}

impl Hours<'_> {
    const AXIS: f32 = 56.0;
}

impl canvas::Program<Message> for Hours<'_> {
    type State = bool;

    fn update(&self, inside: &mut bool, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<Message>> {
        follow(inside, event, bounds, cursor)
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _: &Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let p = self.p;
        let column = (bounds.width - Self::AXIS) / self.rows.len().max(1) as f32;
        let base = self.cache.draw(renderer, bounds.size(), |frame| {
            let low = self.rows.iter().fold(0.0f64, |m, r| m.min(r.net));
            let high = self.rows.iter().fold(0.0f64, |m, r| m.max(r.net));
            let range = if high > low { high - low } else { 1.0 };
            let plot = bounds.height - 24.0;
            let y = |v: f64| 6.0 + ((high - v) / range) as f32 * (plot - 6.0);
            let step = nice_step(range, 3.0);
            let mut value = (low / step).ceil() * step;
            while value <= high + step * 1e-6 {
                frame.fill_rectangle(Point::new(Self::AXIS, y(value)), Size::new(bounds.width - Self::AXIS, 1.0), with_alpha(p.border, 0.5));
                label(frame, fmt::money(value + 0.0), Point::new(0.0, y(value)), 12.0, p.text_muted, iced::alignment::Horizontal::Left);
                value += step;
            }
            for (i, r) in self.rows.iter().enumerate() {
                let color = if r.net >= 0.0 { p.bull } else { p.bear };
                let (top, bottom) = (y(r.net.max(0.0)), y(r.net.min(0.0)));
                let x = Self::AXIS + (i as f32 + 0.2) * column;
                frame.fill(&Path::rounded_rectangle(Point::new(x, top), Size::new(column * 0.6, (bottom - top).max(1.0)), 2.0.into()), color);
                let hour = r.key.get(..2).unwrap_or(&r.key).to_string();
                label(frame, hour, Point::new(x + column * 0.3, bounds.height - 8.0), 12.0, p.text_muted, iced::alignment::Horizontal::Center);
            }
        });
        let mut over = Frame::new(renderer, bounds.size());
        if let Some(pointer) = cursor.position_in(bounds).filter(|at| at.x >= Self::AXIS)
            && let Some(r) = self.rows.get(((pointer.x - Self::AXIS) / column) as usize)
        {
            bubble(&mut over, format!("{} · {}", r.key, fmt::signed(r.net)), pointer, p);
        }
        vec![base, over.into_geometry()]
    }
}

pub fn hourly<'a>(rows: &'a [BreakdownRow], size: Size, cache: &'a Cache, p: ChartPalette) -> Element<'a, Message> {
    Canvas::new(Hours { rows, cache, p }).width(size.width).height(size.height).into()
}

/// The fill of an activity level, 0..=4.
pub fn level(level: u8, p: ChartPalette) -> Color {
    let share = match level {
        0 => return with_alpha(p.text, 0.08),
        1 => 0.30,
        2 => 0.54,
        3 => 0.78,
        _ => 1.0,
    };
    let mix = |a: f32, b: f32| a + (b - a) * share;
    Color { r: mix(p.bg.r, p.accent.r), g: mix(p.bg.g, p.accent.g), b: mix(p.bg.b, p.accent.b), a: 1.0 }
}

const DAYS_COLUMN: f32 = 32.0;
const MONTHS_ROW: f32 = 19.0;

/// The side of one day's square in a board `width` wide.
fn square(width: f32, weeks: usize) -> f32 {
    ((width - DAYS_COLUMN - 3.0 * (weeks.saturating_sub(1)) as f32) / weeks.max(1) as f32).max(1.0)
}

struct Board<'a> {
    activity: &'a Activity,
    cache: &'a Cache,
    p: ChartPalette,
}

impl canvas::Program<Message> for Board<'_> {
    type State = bool;

    fn update(&self, inside: &mut bool, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<Message>> {
        follow(inside, event, bounds, cursor)
    }

    fn draw(&self, _: &bool, renderer: &Renderer, _: &Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let p = self.p;
        let side = square(bounds.width, self.activity.weeks);
        let at = |col: usize, row: usize| Point::new(DAYS_COLUMN + col as f32 * (side + 3.0), MONTHS_ROW + row as f32 * (side + 3.0));
        let base = self.cache.draw(renderer, bounds.size(), |frame| {
            let left = iced::alignment::Horizontal::Left;
            for month in &self.activity.months {
                label(frame, month.label.to_string(), Point::new(at(month.col, 0).x, 7.0), 11.0, p.text_muted, left);
            }
            for (row, name) in [(0, "Mon"), (2, "Wed"), (4, "Fri")] {
                label(frame, name.to_string(), Point::new(0.0, at(0, row).y + side / 2.0), 11.0, p.text_muted, left);
            }
            for c in &self.activity.cells {
                frame.fill(&Path::rounded_rectangle(at(c.col, c.row), Size::new(side, side), 3.0.into()), level(c.level, p));
            }
        });
        let mut over = Frame::new(renderer, bounds.size());
        if let Some(pointer) = cursor.position_in(bounds) {
            let hit = self.activity.cells.iter().find(|c| Rectangle::new(at(c.col, c.row), Size::new(side, side)).contains(pointer));
            if let Some(c) = hit {
                let day = fmt::short_day(&c.day);
                let text = if c.trades > 0 {
                    format!("{day} · {} · {}", fmt::plural(c.trades.into(), "trade", "trades"), fmt::signed(c.net))
                } else {
                    format!("{day} · No trades")
                };
                bubble(&mut over, text, at(c.col, c.row), p);
            }
        }
        vec![base, over.into_geometry()]
    }
}

pub fn activity<'a>(activity: &'a Activity, width: f32, cache: &'a Cache, p: ChartPalette) -> Element<'a, Message> {
    let height = MONTHS_ROW + 7.0 * (square(width, activity.weeks) + 3.0);
    Canvas::new(Board { activity, cache, p }).width(width).height(height).into()
}

struct Thumb<'a> {
    rgb: &'a [u8],
    cache: &'a Cache,
}

impl canvas::Program<Message> for Thumb<'_> {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        vec![self.cache.draw(renderer, bounds.size(), |frame| {
            for (i, c) in self.rgb.as_chunks::<3>().0.iter().enumerate() {
                let at = Point::new((i % 96) as f32, (i / 96) as f32);
                frame.fill_rectangle(at, Size::new(1.0, 1.0), Color::from_rgb8(c[0], c[1], c[2]));
            }
        })]
    }
}

/// `rgb` holds 96 x 64 pixels.
pub fn thumbnail<'a>(rgb: &'a [u8], cache: &'a Cache) -> Element<'a, Message> {
    Canvas::new(Thumb { rgb, cache }).width(Length::Fixed(96.0)).height(Length::Fixed(64.0)).into()
}
