//! Trading lines over the main pane: price lines with tags that can be pressed and dragged,
//! and closed trades. The app says what each one is; here it is laid out, painted and hit.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{Frame, LineDash, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Size};
use zentra_core::{ChartEngine, LineStyle};
use zentra_indicators::XLoc;
use zentra_trading::lines::{Row, stack_tags};

use crate::layout::ChartGeometry;
use crate::palette::{ChartPalette, with_alpha};
use crate::study::{Map, line};

/// One cell of a tag. An empty `id` is the line's own body: pressing it drags the line.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    pub id: &'static str,
    pub text: String,
    pub filled: bool,
    /// A button that waits for the press that confirms it.
    pub armed: bool,
    /// Colours of its own: the ground and the words.
    pub solid: Option<(Color, Color)>,
}

impl Part {
    /// Pulled out to add a level that is missing: a dashed chip before the tag.
    fn is_chip(&self) -> bool {
        matches!(self.id, "tp+" | "sl+")
    }

    fn is_button(&self) -> bool {
        matches!(self.id, "x" | "be")
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MarkLine {
    pub key: String,
    pub price: f64,
    pub color: Color,
    pub style: LineStyle,
    pub parts: Vec<Part>,
    /// Which tag keeps the right edge when tags stack: the lowest.
    pub rank: u8,
    /// The tag sits at the left edge (alerts).
    pub at_left: bool,
    /// The whole line can be taken hold of, not only its tag.
    pub grab_line: bool,
    /// The tag can be taken hold of.
    pub drag: bool,
    /// The words' colour on the tags of the order being set up, which are taller.
    pub ticket: Option<Color>,
    /// Over the tag while it is dragged.
    pub tip: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arrow {
    pub time: i64,
    pub price: f64,
    pub buy: bool,
    pub text: String,
}

/// A strategy test's fill: a triangle at the price, and an arrow with its name and size stacked
/// away from the bar.
#[derive(Debug, Clone, PartialEq)]
pub struct TradeMark {
    pub time: i64,
    pub price: f64,
    /// The bar's low for a buy, its high for a sell: the stack starts there.
    pub edge: f64,
    pub buy: bool,
    pub exit: bool,
    pub name: String,
    pub size: String,
}

/// Two points as (time, price), and whether the trade between them won.
pub type Link = ((i64, f64), (i64, f64), bool);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Marks {
    pub lines: Vec<MarkLine>,
    pub arrows: Vec<Arrow>,
    /// In time order; the marks of one bar and side stack in this order.
    pub trades: Vec<TradeMark>,
    /// Entry to exit: two points and whether it made money.
    pub links: Vec<Link>,
}

/// Pointer input on a line. `price` is the price under the pointer.
#[derive(Debug, Clone, PartialEq)]
pub enum MarkInput {
    Down { key: String, part: &'static str, price: f64 },
    /// `dy` is how far the pointer is from where it went down, `per_px` the price of one pixel.
    Move { price: f64, dy: f32, per_px: f64 },
    Up,
}

const HEIGHT: f32 = 18.0;
const CHIP_GAP: f32 = 3.0;

fn height(l: &MarkLine) -> f32 {
    if l.ticket.is_some() { 20.0 } else { HEIGHT }
}

/// A cell's text size, bold and padding: the size or name first, then what it is worth, then
/// its buttons.
fn cell_look(l: &MarkLine, p: &Part) -> (f32, bool, f32) {
    let bold = p.filled || p.solid.is_some();
    match p.id {
        _ if l.ticket.is_some() => (11.0, bold, 7.0),
        "x" if p.armed => (11.0, true, 5.0),
        "x" => (13.0, false, if l.at_left { 4.0 } else { 5.0 }),
        "be" => (10.0, true, 5.0),
        "tp+" | "sl+" => (11.0, true, 6.0),
        _ => (11.0, bold, if l.at_left { 5.0 } else { 6.0 }),
    }
}

/// Only the words are divided from what stands before them, not the buttons.
fn divided(l: &MarkLine, i: usize) -> bool {
    i > 0 && !l.parts[i].is_button() && !l.parts[i - 1].is_chip()
}

/// The mono font's advance is 0.6 of its size.
fn part_width(l: &MarkLine, i: usize) -> f32 {
    let p = &l.parts[i];
    let (size, _, pad) = cell_look(l, p);
    let spacing = if size < 11.0 { 0.2 } else { 0.0 };
    p.text.chars().count() as f32 * (size * 0.6 + spacing) + pad * 2.0 + if divided(l, i) { 1.0 } else { 0.0 }
}

/// With the gaps after the chips and the tag's border.
fn tag_width(l: &MarkLine) -> f32 {
    (0..l.parts.len()).map(|i| part_width(l, i) + if l.parts[i].is_chip() { CHIP_GAP } else { 0.0 }).sum::<f32>() + 2.0
}

/// Every tag cell's rectangle, per line, and each line's y.
fn layout(map: &Map, marks: &Marks) -> Vec<(f32, Vec<Rectangle>)> {
    let plot = map.plot();
    let ys: Vec<f32> = marks.lines.iter().map(|l| map.y(l.price)).collect();
    // Alerts, the account's lines and those of the order being set up stack among themselves.
    let rows: Vec<Row> = marks
        .lines
        .iter()
        .zip(&ys)
        .map(|(l, y)| Row { y: f64::from(*y) + if l.at_left { 2e6 } else if l.ticket.is_some() { 1e6 } else { 0.0 }, rank: l.rank, width: f64::from(tag_width(l)) })
        .collect();
    let stacked = stack_tags(&rows, 12.0);
    marks
        .lines
        .iter()
        .zip(&ys)
        .zip(stacked)
        .map(|((l, &y), right)| {
            let mut x = if l.at_left { plot.x + 8.0 } else { plot.x + plot.width - right.unwrap_or(12.0) as f32 - tag_width(l) };
            let rects = (0..l.parts.len())
                .map(|i| {
                    let r = Rectangle { x, y: y - height(l) / 2.0, width: part_width(l, i), height: height(l) };
                    x += r.width + if l.parts[i].is_chip() { CHIP_GAP } else { 0.0 };
                    r
                })
                .collect();
            (y, rects)
        })
        .collect()
}

/// The wash of the button under the pointer.
pub(crate) fn hover(frame: &mut Frame, engine: &ChartEngine, geom: &ChartGeometry, marks: &Marks, at: Point) {
    let Some(map) = Map::new(engine, geom).filter(|m| m.plot().contains(at)) else { return };
    for (l, (_, rects)) in marks.lines.iter().zip(layout(&map, marks)).rev() {
        let Some(i) = rects.iter().position(|r| r.contains(at)) else { continue };
        let wash = match l.parts[i].id {
            "x" | "be" if !l.parts[i].armed => with_alpha(l.color, 0.22),
            "send" => with_alpha(Color::WHITE, 0.08),
            _ => return,
        };
        let r = rects[i];
        return frame.fill_rectangle(Point::new(r.x + 1.0, r.y + 1.0), Size::new(r.width, r.height - 2.0), wash);
    }
}

/// The line and cell under `at`. Tags win over lines.
pub(crate) fn hit(engine: &ChartEngine, geom: &ChartGeometry, marks: &Marks, at: Point) -> Option<(usize, &'static str)> {
    let map = Map::new(engine, geom)?;
    if !map.plot().contains(at) {
        return None;
    }
    let laid = layout(&map, marks);
    for (i, (_, rects)) in laid.iter().enumerate().rev() {
        if let Some(j) = rects.iter().position(|r| r.contains(at)) {
            return Some((i, marks.lines[i].parts[j].id));
        }
    }
    laid.iter().enumerate().rev().find(|(i, (y, _))| marks.lines[*i].grab_line && (at.y - y).abs() <= 4.0).map(|(i, _)| (i, ""))
}

/// The main pane's price at a height, and the price of one pixel there.
pub(crate) fn price_at(engine: &ChartEngine, geom: &ChartGeometry, y: f32) -> (f64, f64) {
    let (Some(pane), Some(scale)) = (geom.pane_by_id("main"), engine.price_scales.get("main")) else { return (0.0, 0.0) };
    let price = scale.y_to_price(y, pane.top, pane.height);
    (price, (scale.y_to_price(y + 1.0, pane.top, pane.height) - price).abs())
}

pub(crate) fn draw(frame: &mut Frame, engine: &ChartEngine, geom: &ChartGeometry, palette: &ChartPalette, marks: &Marks) {
    let Some(map) = Map::new(engine, geom) else { return };
    let plot = map.plot();
    let text = |frame: &mut Frame, content: &str, at: Point, color: Color, align: Horizontal| {
        frame.fill_text(Text { content: content.to_string(), position: at, color, size: 11.0.into(), align_x: align.into(), align_y: Vertical::Center, font: crate::TABULAR, ..Text::default() });
    };
    frame.with_clip(plot, |frame| {
        // On the bar the time falls in.
        let point = |(t, p): (i64, f64)| Point::new(map.x_of_index(map.index(t as f64).floor()), map.y(p));
        for (from, to, win) in &marks.links {
            let color = if *win { LINK_WIN } else { TRADE_SELL };
            line(frame, point(*from), point(*to), color, 1.0, LineStyle::Dashed);
        }
        for a in &marks.arrows {
            let at = point((a.time, a.price));
            if at.x < plot.x || at.x > plot.x + plot.width {
                continue;
            }
            let (color, dir) = if a.buy { (TRADE_BUY, 1.0) } else { (TRADE_SELL, -1.0) };
            // A block arrow with its tip at the price.
            let head = Path::new(|p| {
                let to = |x: f32, y: f32| Point::new(at.x + x, at.y + y * dir);
                p.move_to(to(0.0, 2.0));
                for (x, y) in [(-5.0, 8.0), (-2.0, 8.0), (-2.0, 16.0), (2.0, 16.0), (2.0, 8.0), (5.0, 8.0)] {
                    p.line_to(to(x, y));
                }
                p.close();
            });
            frame.fill(&head, with_alpha(color, 0.45));
            text(frame, &a.text, Point::new(at.x, at.y + 26.0 * dir), palette.text_muted, Horizontal::Center);
        }
        draw_trades(frame, &map, palette, &marks.trades);
        let laid = layout(&map, marks);
        for (mark, (y, _)) in marks.lines.iter().zip(&laid) {
            let y = y.round() + 0.5;
            let dash: &[f32] = match mark.style {
                LineStyle::Solid => &[],
                LineStyle::Dashed => &[3.0, 2.0],
                LineStyle::Dotted => &[1.0, 1.0],
            };
            let stroke = Stroke { line_dash: LineDash { segments: dash, offset: 0 }, ..Stroke::default().with_color(mark.color).with_width(1.0) };
            frame.stroke(&Path::line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y)), stroke);
        }
        for (mark, (_, rects)) in marks.lines.iter().zip(&laid) {
            let chips = mark.parts.iter().take_while(|p| p.is_chip()).count();
            let Some(first) = rects.get(chips).copied() else { continue };
            // A line out of the plot has no tag, not half of one.
            let price_y = first.y + first.height / 2.0;
            if price_y < plot.y || price_y > plot.y + plot.height {
                continue;
            }
            let words = |frame: &mut Frame, part: &Part, at: Point, color: Color| {
                let (size, bold, _) = cell_look(mark, part);
                let font = if bold { crate::weight(crate::MONO, iced::font::Weight::Medium) } else { crate::MONO };
                // The mono face stops at 500: the heavier weight is the same text drawn twice.
                for dx in if bold { &[0.0, 0.4][..] } else { &[0.0] } {
                    frame.fill_text(Text {
                        content: part.text.clone(),
                        position: Point::new(at.x + dx, at.y),
                        color,
                        size: size.into(),
                        align_x: Horizontal::Center.into(),
                        align_y: Vertical::Center,
                        font,
                        ..Text::default()
                    });
                }
            };
            for (part, r) in mark.parts.iter().zip(rects).take(chips) {
                let color = with_alpha(part.solid.map_or(mark.color, |c| c.1), 0.85);
                let edge = Path::rounded_rectangle(Point::new(r.x + 0.5, r.y + 0.5), Size::new(r.width - 1.0, r.height - 1.0), 3.0.into());
                frame.fill(&edge, with_alpha(palette.tag, 0.85));
                frame.stroke(&edge, Stroke { line_dash: LineDash { segments: &[3.0, 2.0], offset: 0 }, ..Stroke::default().with_color(color).with_width(1.0) });
                words(frame, part, r.center(), color);
            }
            // A one pixel border around the cells.
            let at = Point::new(first.x, first.y);
            let whole = Size::new(rects[chips..].iter().map(|r| r.width).sum::<f32>() + 2.0, first.height);
            let outline = Path::rounded_rectangle(at, whole, 3.0.into());
            frame.fill(&outline, palette.tag);
            for (i, (part, r)) in mark.parts.iter().zip(rects).enumerate().skip(chips) {
                let r = Rectangle { x: r.x + 1.0, y: r.y + 1.0, height: r.height - 2.0, ..*r };
                let mut ink = mark.ticket.unwrap_or(mark.color);
                if let Some((ground, own)) = part.solid {
                    frame.fill_rectangle(r.position(), r.size(), ground);
                    ink = own;
                } else if part.armed {
                    frame.fill_rectangle(r.position(), r.size(), mark.color);
                    ink = Color::WHITE;
                } else if part.filled {
                    frame.fill_rectangle(r.position(), r.size(), with_alpha(mark.color, 0.16));
                }
                if divided(mark, i) {
                    frame.fill_rectangle(r.position(), Size::new(1.0, r.height), mark.color);
                }
                words(frame, part, r.center(), ink);
            }
            frame.stroke(&Path::rounded_rectangle(Point::new(at.x + 0.5, at.y + 0.5), Size::new(whole.width - 1.0, whole.height - 1.0), 3.0.into()), Stroke::default().with_color(mark.color).with_width(1.0));
            if let Some(tip) = &mark.tip {
                let size = Size::new(tip.chars().count() as f32 * 6.6 + 14.0, 19.0);
                let corner = Point::new(at.x + whole.width - size.width, at.y - 6.0 - size.height);
                frame.fill(&Path::rounded_rectangle(corner, size, 3.0.into()), palette.bright);
                words(frame, &Part { text: tip.clone(), ..Part::default() }, Point::new(corner.x + size.width / 2.0, corner.y + size.height / 2.0), palette.tag);
            }
        }
    });
}

const TRADE_BUY: Color = Color::from_rgb8(0x29, 0x62, 0xff);
const TRADE_SELL: Color = Color::from_rgb8(0xf2, 0x36, 0x45);
const LINK_WIN: Color = Color::from_rgb8(0x08, 0x99, 0x81);
const TRADE_EXIT: Color = Color::from_rgb8(0xd5, 0x00, 0xf9);
/// Between the bar and its first arrow.
const TRADE_GAP: f32 = 6.0;

/// Where each mark's arrow starts and its name and size stand, as distances from the bar's edge.
fn stack(trades: &[TradeMark]) -> Vec<(f32, f32, f32)> {
    let mut used: std::collections::BTreeMap<(i64, bool), f32> = std::collections::BTreeMap::new();
    trades
        .iter()
        .map(|t| {
            let next = used.entry((t.time, t.buy)).or_insert(TRADE_GAP);
            // An exit's arrow has a bar across its tip.
            let arrow = *next + if t.exit { 5.0 } else { 0.0 };
            // Text sits a little farther from an arrow that points down at its bar.
            let first = arrow + 13.0 + if t.buy { 10.0 } else { 12.0 };
            let second = first + 15.0;
            // The next mark of this bar and side starts past the text.
            *next = second + 14.0;
            (arrow, first, second)
        })
        .collect()
}

fn draw_trades(frame: &mut Frame, map: &Map, palette: &ChartPalette, trades: &[TradeMark]) {
    let plot = map.plot();
    for (t, (arrow, first, second)) in trades.iter().zip(stack(trades)) {
        let x = map.x(XLoc::Time, t.time as f64);
        if x < plot.x || x > plot.x + plot.width {
            continue;
        }
        // Down the screen for a buy, up for a sell.
        let dir = if t.buy { 1.0 } else { -1.0 };
        let color = if t.exit { TRADE_EXIT } else if t.buy { TRADE_BUY } else { TRADE_SELL };
        let edge = map.y(t.edge);
        let at = |dx: f32, away: f32| Point::new(x + dx, edge + away * dir);
        let price = map.y(t.price);
        let fill = Path::new(|p| {
            p.move_to(Point::new(x - 2.0 * dir, price));
            p.line_to(Point::new(x - 7.0 * dir, price - 3.5));
            p.line_to(Point::new(x - 7.0 * dir, price + 3.5));
            p.close();
        });
        frame.fill(&fill, color);
        let shape = Path::new(|p| {
            p.move_to(at(0.0, arrow));
            for (dx, away) in [(4.0, 5.5), (1.75, 5.5), (1.75, 13.0), (-1.75, 13.0), (-1.75, 5.5), (-4.0, 5.5)] {
                p.line_to(at(dx, arrow + away));
            }
            p.close();
        });
        frame.fill(&shape, color);
        if t.exit {
            let top = at(-4.75, arrow - 5.0).y.min(at(-4.75, arrow - 2.5).y);
            frame.fill_rectangle(Point::new(x - 4.75, top), Size::new(9.5, 2.5), color);
        }
        for (words, away) in [(&t.name, first), (&t.size, second)] {
            frame.fill_text(Text {
                content: words.clone(),
                position: at(0.0, away),
                color: palette.text_muted,
                size: 11.0.into(),
                align_x: Horizontal::Center.into(),
                align_y: Vertical::Center,
                font: crate::TABULAR,
                ..Text::default()
            });
        }
    }
}

#[cfg(test)]
mod trade_tests {
    use super::*;

    #[test]
    fn marks_of_one_bar_and_side_stack_without_touching() {
        let mark = |buy, exit| TradeMark { time: 1, price: 1.0, edge: 1.0, buy, exit, name: "n".into(), size: "+1".into() };
        let at = stack(&[mark(true, true), mark(true, false), mark(false, false)]);
        // The second mark of a side starts past the first one's last line of text.
        assert!(at[1].0 >= at[0].2 + 7.0, "{at:?}");
        assert!(at[0].1 >= at[0].0 + 13.0 + 5.0 && at[0].2 >= at[0].1 + 13.0, "{at:?}");
        // The other side of the bar starts at the bar again.
        assert_eq!(at[2].0, TRADE_GAP);
    }
}
