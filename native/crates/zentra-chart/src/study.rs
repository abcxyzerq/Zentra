//! Paints what Zentra's indicators return: shapes placed by time or bar index and price.

use std::sync::Arc;

use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{Frame, LineDash, Path, Stroke, Text};
use iced::{Color, Font, Point, Rectangle, Size};
use zentra_core::{ChartEngine, LineStyle, timeframe_to_ms};
use zentra_indicators::visible_profile::VisibleProfile;
use zentra_indicators::volume_profile::{ProfileLayer, build_profile};
use zentra_indicators::{LabelStyle, Output, TextSize, XLoc, YLoc};

use crate::layout::ChartGeometry;
use crate::palette::{ChartPalette, ink_on, parse_hex_color, with_alpha};

/// Where times, bar indexes and prices of the main pane fall on the canvas.
pub(crate) struct Map<'a> {
    engine: &'a ChartEngine,
    geom: &'a ChartGeometry,
    pane: &'a str,
    top: f32,
    height: f32,
}

impl<'a> Map<'a> {
    pub(crate) fn new(engine: &'a ChartEngine, geom: &'a ChartGeometry) -> Option<Self> {
        Self::on(engine, geom, "main")
    }

    pub(crate) fn on(engine: &'a ChartEngine, geom: &'a ChartGeometry, pane_id: &'a str) -> Option<Self> {
        let pane = geom.pane_by_id(pane_id)?;
        (!engine.display_bars_ref().is_empty()).then_some(Map { engine, geom, pane: pane_id, top: pane.top, height: pane.height })
    }

    /// The bar index of a time, between bars and past both ends.
    pub(crate) fn index(&self, t: f64) -> f64 {
        let bars = self.engine.display_bars_ref();
        let step = timeframe_to_ms(&self.engine.timeframe) as f64;
        let (first, last) = (bars[0].time_ms as f64, bars[bars.len() - 1].time_ms as f64);
        if t >= last {
            return (bars.len() - 1) as f64 + (t - last) / step;
        }
        if t <= first {
            return (t - first) / step;
        }
        let i = bars.partition_point(|b| (b.time_ms as f64) <= t) - 1;
        let (a, b) = (bars[i].time_ms as f64, bars[i + 1].time_ms as f64);
        i as f64 + (t - a) / (b - a)
    }

    pub(crate) fn x_of_index(&self, i: f64) -> f32 {
        self.geom.plot_x + self.engine.time_scale.index_to_x(i, self.engine.display_bars_ref().len(), self.geom.plot_width)
    }

    pub(crate) fn x(&self, xloc: XLoc, v: f64) -> f32 {
        self.x_of_index(if xloc == XLoc::Bar { v } else { self.index(v) })
    }

    pub(crate) fn y(&self, price: f64) -> f32 {
        self.engine.price_scales.get(self.pane).map_or(0.0, |s| s.price_to_y(price, self.top, self.height))
    }

    pub(crate) fn plot(&self) -> Rectangle {
        Rectangle { x: self.geom.plot_x, y: self.top, width: self.geom.plot_width, height: self.height }
    }
}

/// `#rrggbb[aa]` or `rgb[a](r,g,b[,a])`; anything else draws nothing.
pub(crate) fn hex(s: &str) -> Color {
    let s = s.trim();
    let Some(body) = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb(")).and_then(|b| b.strip_suffix(')')) else {
        return parse_hex_color(s, Color::TRANSPARENT);
    };
    let n: Vec<f32> = body.split(',').filter_map(|v| v.trim().parse().ok()).collect();
    match n[..] {
        [r, g, b] => Color::from_rgb(r / 255.0, g / 255.0, b / 255.0),
        [r, g, b, a] => Color::from_rgba(r / 255.0, g / 255.0, b / 255.0, a),
        _ => Color::TRANSPARENT,
    }
}

/// Pixels of a named size, "auto" being `auto`, at the chart's indicator text size.
fn px(size: TextSize, [tiny, small, normal, large, huge, auto]: [f32; 6], palette: &ChartPalette) -> f32 {
    let px = match size {
        TextSize::Tiny => tiny,
        TextSize::Small => small,
        TextSize::Normal => normal,
        TextSize::Large => large,
        TextSize::Huge => huge,
        TextSize::Auto => auto,
    };
    scaled(px, palette)
}

/// `indicator_scale` is 1 at the default of 75 %.
fn scaled(px: f32, palette: &ChartPalette) -> f32 {
    match palette.indicator_scale * 0.75 {
        1.0 => px,
        scale => (px * scale).round().max(6.0),
    }
}

const LABEL_SIZES: [f32; 6] = [10.0, 12.0, 14.0, 18.0, 28.0, 12.0];
const CELL_SIZES: [f32; 6] = [10.0, 11.0, 13.0, 16.0, 20.0, 13.0];
const FIXED: Font = Font::with_name("Consolas");

/// Lines of text one under the other, centred on `x` with the first one's middle at `y`.
fn stacked(frame: &mut Frame, text: &str, x: f32, y: f32, pitch: f32, color: Color, size: f32, font: Font) {
    for (i, one) in text.split('\n').enumerate().filter(|l| !l.1.is_empty()) {
        label(frame, one, Point::new(x, y + i as f32 * pitch), color, size, CENTER, font);
    }
}

fn widest(text: &str, size: f32, font: Font) -> f32 {
    text.split('\n').map(|l| crate::measure::width_in(l, size, font)).fold(1.0, f32::max)
}

fn label(frame: &mut Frame, content: &str, at: Point, color: Color, size: f32, align: (Horizontal, Vertical), font: Font) {
    frame.fill_text(Text {
        content: content.to_string(),
        position: at,
        color,
        size: size.into(),
        align_x: align.0.into(),
        align_y: align.1,
        font,
        ..Text::default()
    });
}

const CENTER: (Horizontal, Vertical) = (Horizontal::Center, Vertical::Center);

pub(crate) fn line(frame: &mut Frame, from: Point, to: Point, color: Color, width: f32, style: LineStyle) {
    let dash: &[f32] = match style {
        LineStyle::Solid => &[],
        LineStyle::Dashed => &[6.0, 4.0],
        LineStyle::Dotted => &[2.0, 3.0],
    };
    let stroke = Stroke { line_dash: LineDash { segments: dash, offset: 0 }, ..Stroke::default().with_color(color).with_width(width) };
    frame.stroke(&Path::line(from, to), stroke);
}

fn visible(plot: &Rectangle, x1: f32, x2: f32) -> bool {
    x1.max(x2) >= plot.x && x1.min(x2) <= plot.x + plot.width
}

/// What lies behind the candles: boxes, the bands between lines and the volume profiles.
pub(crate) fn draw_under(frame: &mut Frame, engine: &ChartEngine, geom: &ChartGeometry, pane: &str, palette: &ChartPalette, outputs: &[Arc<Output>]) {
    let Some(map) = Map::on(engine, geom, pane) else { return };
    let plot = map.plot();
    frame.with_clip(plot, |frame| {
        for out in outputs {
            for b in &out.boxes {
                let (x1, x2) = (map.x(b.xloc, b.left), map.x(b.xloc, b.right));
                if !visible(&plot, x1, x2) {
                    continue;
                }
                let (y1, y2) = (map.y(b.top), map.y(b.bottom));
                let at = Point::new(x1.min(x2), y1.min(y2));
                let size = Size::new((x2 - x1).abs().max(1.0), (y2 - y1).abs().max(1.0));
                if let Some(bg) = &b.bg {
                    frame.fill_rectangle(at, size, hex(bg));
                }
                if let Some(border) = &b.border {
                    frame.stroke(&Path::rectangle(at, size), Stroke::default().with_color(hex(border)).with_width(1.0));
                }
                if let Some(t) = &b.text {
                    let color = b.text_color.as_deref().map_or_else(|| box_ink(b.bg.as_deref(), palette.bg), hex);
                    let count = t.split('\n').count() as f32;
                    // The size that fits the box; the text scale takes its place when it is not 100 %.
                    let px = match scaled(0.0, palette) {
                        0.0 => {
                            let most = t.split('\n').map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f32;
                            (size.width * 0.9 / (most * 0.55)).min(size.height * 0.85 / (count * 1.3)).clamp(6.0, 48.0)
                        }
                        px => px,
                    };
                    let first = at.y + (size.height - px * 1.3 * (count - 1.0)) / 2.0;
                    let shown = Rectangle::new(at, size).intersection(&plot);
                    if let Some(shown) = shown {
                        frame.with_clip(shown, |frame| stacked(frame, t, at.x + size.width / 2.0, first, px * 1.3, color, px, crate::SANS));
                    }
                }
            }
            for fill in &out.fills {
                let find = |id: &str| out.lines.iter().find(|l| l.id == id);
                let (Some(a), Some(b)) = (find(&fill.line1), find(&fill.line2)) else { continue };
                let point = |l: &zentra_indicators::Line, first: bool| {
                    let (x, y) = if first { (l.x1, l.y1) } else { (l.x2, l.y2) };
                    Point::new(map.x(l.xloc, x), map.y(y))
                };
                let path = Path::new(|p| {
                    p.move_to(point(a, true));
                    p.line_to(point(a, false));
                    p.line_to(point(b, false));
                    p.line_to(point(b, true));
                    p.close();
                });
                frame.fill(&path, hex(&fill.color));
            }
            if let Some(layer) = &out.profiles {
                profiles(frame, &map, layer);
            }
            if let Some(v) = &out.visible {
                visible_profile(frame, &map, v, palette);
            }
        }
    });
}

/// Text on a box that names no colour: read against the box as it looks on the chart.
fn box_ink(fill: Option<&str>, bg: Color) -> Color {
    let fill = fill.map_or(Color::TRANSPARENT, hex);
    let over = |f: f32, b: f32| f * fill.a + b * (1.0 - fill.a);
    ink_on(Color::from_rgb(over(fill.r, bg.r), over(fill.g, bg.g), over(fill.b, bg.b)))
}

/// Rows from the right edge of the pane, counted from the bars on screen.
fn visible_profile(frame: &mut Frame, map: &Map, v: &VisibleProfile, palette: &ChartPalette) {
    let bars = map.engine.display_bars_ref();
    let plot = map.plot();
    let (from, to) = map.engine.time_scale.visible_range(bars.len(), plot.width);
    let Some(p) = bars.get(from..=to).and_then(|b| build_profile(b, v.rows, v.value_area)) else { return };
    let (up, down) = (hex(&v.up_color), hex(&v.down_color));
    let right = plot.x + plot.width;
    for (k, row) in p.rows.iter().enumerate() {
        let total = row.up + row.down;
        if total <= 0.0 {
            continue;
        }
        // An inverted scale has the row's upper price at the bottom.
        let (a, b) = (map.y(row.price), map.y(row.price + p.row_height));
        let (top, h) = (a.min(b), (a - b).abs());
        // A gap between rows, unless they are too thin to have one.
        let h = if h > 3.0 { h - 1.0 } else { h.max(1.0) };
        let w = (total / p.max_total * v.width) as f32 * plot.width;
        let up_w = (row.up / total) as f32 * w;
        let strong = if (p.va_from..=p.va_to).contains(&k) { 0.65 } else { 0.28 };
        frame.fill_rectangle(Point::new(right - w, top), Size::new(up_w, h), up.scale_alpha(strong));
        frame.fill_rectangle(Point::new(right - w + up_w, top), Size::new(w - up_w, h), down.scale_alpha(strong));
        if v.poc && k == p.poc {
            let edge = Path::rectangle(Point::new(right - w + 0.5, top + 0.5), Size::new((w - 1.0).max(1.0), (h - 1.0).max(1.0)));
            frame.stroke(&edge, Stroke::default().with_color(with_alpha(palette.bright, 0.8)).with_width(1.0));
        }
    }
}

fn profiles(frame: &mut Frame, map: &Map, layer: &ProfileLayer) {
    let (up, down) = (hex(&layer.up_color), hex(&layer.down_color));
    for period in &layer.profiles {
        let (x1, x2) = (map.x(XLoc::Time, period.start as f64), map.x(XLoc::Time, period.end as f64));
        let max = (x2 - x1) * layer.width as f32;
        if max <= 0.0 || !visible(&map.plot(), x1, x2) {
            continue;
        }
        let p = &period.profile;
        for (k, row) in p.rows.iter().enumerate() {
            let total = row.up + row.down;
            if total <= 0.0 {
                continue;
            }
            let top = map.y(row.price + p.row_height);
            let h = (map.y(row.price) - top - 1.0).max(1.0);
            let w = (total / p.max_total) as f32 * max;
            let up_w = (row.up / total) as f32 * w;
            let alpha = if k >= p.va_from && k <= p.va_to { 0.5 } else { 0.22 };
            frame.fill_rectangle(Point::new(x1, top), Size::new(up_w, h), with_alpha(up, alpha));
            frame.fill_rectangle(Point::new(x1 + up_w, top), Size::new(w - up_w, h), with_alpha(down, alpha));
        }
        let mut level = |price: f64, color: &str, style| {
            let y = map.y(price).round() + 0.5;
            line(frame, Point::new(x1, y), Point::new(x2, y), hex(color), 1.0, style);
        };
        if let Some(c) = &layer.va_color {
            level(p.min + (p.va_to + 1) as f64 * p.row_height, c, LineStyle::Dashed);
            level(p.min + p.va_from as f64 * p.row_height, c, LineStyle::Dashed);
        }
        if let Some(c) = &layer.poc_color {
            level(p.min + (p.poc as f64 + 0.5) * p.row_height, c, LineStyle::Solid);
        }
    }
}

/// What lies over the candles: lines, labels, macro windows and tables.
pub(crate) fn draw_over(frame: &mut Frame, engine: &ChartEngine, geom: &ChartGeometry, pane: &str, palette: &ChartPalette, outputs: &[Arc<Output>]) {
    let Some(map) = Map::on(engine, geom, pane) else { return };
    let plot = map.plot();
    frame.with_clip(plot, |frame| {
        for out in outputs {
            for l in &out.lines {
                let mut a = Point::new(map.x(l.xloc, l.x1), map.y(l.y1));
                let mut b = Point::new(map.x(l.xloc, l.x2), map.y(l.y2));
                if l.extend_both && (b.x - a.x).abs() > 0.01 {
                    let slope = (b.y - a.y) / (b.x - a.x);
                    let at = |x: f32| Point::new(x, a.y + slope * (x - a.x));
                    (a, b) = (at(plot.x), at(plot.x + plot.width));
                }
                if visible(&plot, a.x, b.x) {
                    let w = (l.width as f32).max(1.0);
                    let dash = match l.style {
                        LineStyle::Solid => vec![],
                        LineStyle::Dashed => vec![4.0 * w, 3.0 * w],
                        LineStyle::Dotted => vec![w, 2.0 * w],
                    };
                    let stroke = Stroke { line_dash: LineDash { segments: &dash, offset: 0 }, ..Stroke::default().with_color(hex(&l.color)).with_width(l.width as f32) };
                    frame.stroke(&Path::line(a, b), stroke);
                }
            }
            for l in &out.labels {
                let x = map.x(l.xloc, l.x);
                if x < plot.x - 50.0 || x > plot.x + plot.width + 50.0 {
                    continue;
                }
                let size = px(l.size, LABEL_SIZES, palette);
                let font = if l.monospace { FIXED } else { crate::SANS };
                let font = if l.italic { Font { style: iced::font::Style::Italic, ..font } } else { font };
                let y = match l.yloc {
                    YLoc::Price => map.y(l.y),
                    YLoc::Top => plot.y + 14.0,
                    YLoc::Bottom => plot.y + plot.height - 14.0,
                };
                let pitch = size * 1.25;
                let lines = l.text.split('\n').count() as f32;
                let (w, h) = (widest(&l.text, size, font) + 12.0, pitch * lines + 8.0);
                // The bubble's corner, and which way it points at the place it names.
                let (corner, side) = match l.style {
                    LabelStyle::None => (Point::new(x - w / 2.0, y - h / 2.0), None),
                    LabelStyle::Up => (Point::new(x - w / 2.0, y + 7.0), Some([Point::new(x - 7.0, y + 7.0), Point::new(x + 7.0, y + 7.0)])),
                    LabelStyle::Down => (Point::new(x - w / 2.0, y - h - 7.0), Some([Point::new(x - 7.0, y - 7.0), Point::new(x + 7.0, y - 7.0)])),
                    LabelStyle::Left => (Point::new(x + 7.0, y - h / 2.0), Some([Point::new(x + 7.0, y - 7.0), Point::new(x + 7.0, y + 7.0)])),
                };
                if let (Some(bg), Some([a, b])) = (&l.bg, side) {
                    frame.fill(&Path::rounded_rectangle(corner, Size::new(w, h), 4.0.into()), hex(bg));
                    let tip = Path::new(|p| {
                        p.move_to(a);
                        p.line_to(b);
                        p.line_to(Point::new(x, y));
                        p.close();
                    });
                    frame.fill(&tip, hex(bg));
                }
                stacked(frame, &l.text, corner.x + w / 2.0, corner.y + 4.0 + pitch / 2.0, pitch, hex(&l.text_color), size, font);
            }
            if let Some(m) = &out.macros {
                for w in &m.windows {
                    let (x1, x2) = (map.x(XLoc::Time, w.start as f64), map.x(XLoc::Time, w.end as f64));
                    if !visible(&plot, x1, x2) {
                        continue;
                    }
                    // An inverted scale puts the high at the bottom: the gap still opens away from the range.
                    let (high, low) = (map.y(w.high), map.y(w.low));
                    let up = if high <= low { 1.0 } else { -1.0 };
                    let gap = m.gap as f32;
                    let (top, bottom) = ((high - up * gap).round() + 0.5, (low + up * gap).round() + 0.5);
                    for y in [top, bottom] {
                        line(frame, Point::new(x1, y), Point::new(x2, y), hex(&m.color), m.width as f32, m.style);
                    }
                    if let Some(t) = &m.label {
                        let size = m.label_px as f32;
                        label(frame, t, Point::new((x1 + x2) / 2.0, top - up * (6.0 + size / 2.0)), hex(&m.text_color), size, CENTER, crate::TABULAR);
                    }
                }
            }
        }
    });
    for out in outputs {
        for table in &out.tables {
            draw_table(frame, plot, palette, table);
        }
    }
}

fn draw_table(frame: &mut Frame, plot: Rectangle, palette: &ChartPalette, table: &zentra_indicators::Table) {
    let face = |cell: &zentra_indicators::Cell| {
        let font = if cell.monospace { FIXED } else { crate::SANS };
        let font = if cell.bold { crate::weight(font, iced::font::Weight::Bold) } else { font };
        (px(cell.size, CELL_SIZES, palette), font)
    };
    let extent = |cell: &zentra_indicators::Cell| {
        let (size, font) = face(cell);
        Size::new(widest(&cell.text, size, font).ceil() + 12.0, (cell.text.split('\n').count() as f32 * size * 1.2).ceil() + 4.0)
    };
    let columns = table.cells.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<f32> = (0..columns).map(|c| table.cells.iter().filter_map(|r| r.get(c)).map(|cell| extent(cell).width).fold(0.0, f32::max)).collect();
    let heights: Vec<f32> = table.cells.iter().map(|r| r.iter().map(|cell| extent(cell).height).fold(0.0, f32::max)).collect();
    let (w, h) = (widths.iter().sum::<f32>(), heights.iter().sum::<f32>());
    let around = table.frame_width.max(0.0) as f32;
    let (v, side) = table.position.split_once('_').unwrap_or(("top", "right"));
    let place = |start: f32, room: f32, taken: f32, at: &str| match at {
        "top" | "left" => start + 6.0 + around,
        "bottom" | "right" => start + room - 6.0 - around - taken,
        _ => start + (room - taken) / 2.0,
    };
    let (x, y) = (place(plot.x, plot.width, w, side), place(plot.y, plot.height, h, v));
    let mut top = y;
    let mut grid = Vec::new();
    for (row, height) in table.cells.iter().zip(&heights) {
        let mut left = x;
        for (cell, width) in row.iter().zip(&widths) {
            let at = Point::new(left, top);
            let size = Size::new(*width, *height);
            if let Some(bg) = &cell.bg {
                frame.fill_rectangle(at, size, hex(bg));
            }
            let color = cell.text_color.as_deref().map_or(palette.text, hex);
            let (px, font) = face(cell);
            let pitch = px * 1.2;
            let first = top + (height - pitch * (cell.text.split('\n').count() as f32 - 1.0)) / 2.0;
            stacked(frame, &cell.text, left + width / 2.0, first, pitch, color, px, font);
            grid.push(Rectangle::new(at, size));
            left += width;
        }
        top += height;
    }
    // Neighbours share an edge: each one is drawn once, on whole pixels.
    let mut edges = Vec::new();
    for cell in &grid {
        let (l, t, r, b) = (cell.x.round(), cell.y.round(), (cell.x + cell.width).round(), (cell.y + cell.height).round());
        for edge in [[l, t, r, t], [l, b, r, b], [l, t, l, b], [r, t, r, b]] {
            if !edges.contains(&edge) {
                edges.push(edge);
            }
        }
    }
    let edge = Stroke::default().with_color(hex(&table.border_color)).with_width(1.0);
    edges.iter().for_each(|[a, b, c, d]| frame.stroke(&Path::line(Point::new(*a, *b), Point::new(*c, *d)), edge));
    if around > 0.0 {
        frame.stroke(&Path::rectangle(Point::new(x - around / 2.0, y - around / 2.0), Size::new(w + around, h + around)), Stroke::default().with_color(hex(&table.frame_color)).with_width(table.frame_width as f32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_colour_forms_are_read() {
        assert_eq!(hex("rgba(255,0,0,0.5)"), Color::from_rgba(1.0, 0.0, 0.0, 0.5));
        assert_eq!(hex("#ff0000"), Color::from_rgb(1.0, 0.0, 0.0));
        assert_eq!(hex("nonsense"), Color::TRANSPARENT);
    }
}
