//! Paints drawing commands, the draft, the dragged drawing and handles.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{Frame, LineCap, LineDash, LineJoin, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Size};
use zentra_core::ChartEngine;
use zentra_drawings::geometry::pt;
use zentra_drawings::tools::{commands, overlay, preview};
use zentra_drawings::shape::Face;
use zentra_drawings::{Align, Chart, Cmd, Controller, Dash, Drawing, Kind, Mark, PaneRect, Pt, Rect};

use crate::layout::ChartGeometry;
use crate::palette::ChartPalette;

/// The chart as drawings see it, for a laid-out canvas.
pub fn drawing_chart<'a>(engine: &'a ChartEngine, geom: &ChartGeometry) -> Chart<'a> {
    // Drawings measure and date their texts as this layer writes them.
    zentra_drawings::shape::set_measure(|text, size, face| f64::from(crate::measure::width_in(text, size as f32, font(face))));
    zentra_drawings::set_time_text(|ms, zone, _| crate::format::format_crosshair_time(crate::format::local_ms(ms, zone)));
    Chart {
        engine,
        panes: geom
            .shown()
            .map(|p| PaneRect {
                id: p.id.clone(),
                rect: Rect {
                    x: f64::from(geom.plot_x),
                    y: f64::from(p.top),
                    w: f64::from(geom.plot_width),
                    h: f64::from(p.height),
                },
            })
            .collect(),
    }
}

/// A drawing's colour; a few stand for what the theme or the chart uses.
pub(crate) fn color(c: zentra_drawings::Color, palette: &ChartPalette) -> Color {
    use zentra_drawings::shape::{BACK, CONTRAST, DOWN, INK, UP};
    let alpha = f32::from(c.3) / 255.0;
    let own = match c.opaque() {
        INK => palette.text_muted,
        BACK => palette.bg,
        CONTRAST => ink_on(palette.bg),
        UP => palette.bull,
        DOWN => palette.bear,
        _ => Color::from_rgb8(c.0, c.1, c.2),
    };
    Color { a: alpha, ..own }
}

/// Black or white, by how light `back` is.
fn ink_on(back: Color) -> Color {
    let [r, g, b, _] = back.into_rgba8();
    let c = zentra_drawings::shape::contrast(zentra_drawings::Color(r, g, b, 255));
    Color::from_rgb8(c.0, c.1, c.2)
}

/// The same, as a drawing stores it.
pub fn ink_name(back: Color) -> &'static str {
    if ink_on(back) == Color::BLACK { "#000000" } else { "#ffffff" }
}

fn point(p: Pt) -> Point {
    Point::new(p.x as f32, p.y as f32)
}

fn font(face: Face) -> iced::Font {
    // The system's own fixed-width face, as a page gets it.
    let family = match face {
        Face { mono: true, .. } => iced::Font::with_name("Consolas"),
        Face { tabular: true, .. } => crate::TABULAR,
        _ => crate::SANS,
    };
    iced::Font {
        style: if face.italic { iced::font::Style::Italic } else { iced::font::Style::Normal },
        ..crate::weight(family, if face.bold { iced::font::Weight::Bold } else { iced::font::Weight::Normal })
    }
}

/// The dashes of a polyline as lines of their own: the canvas's own pattern leaves out a dash the
/// end cuts short. None for a line too long to be worth it.
fn dashes(points: &[Pt], closed: bool, [on, off]: [f32; 2]) -> Option<Path> {
    let runs = dash_runs(points, closed, on, off)?;
    Some(Path::new(|b| {
        for run in runs {
            b.move_to(run[0]);
            run[1..].iter().for_each(|p| b.line_to(*p));
        }
    }))
}

fn dash_runs(points: &[Pt], closed: bool, on: f32, off: f32) -> Option<Vec<Vec<Point>>> {
    let mut line: Vec<Point> = points.iter().map(|p| point(*p)).collect();
    if closed {
        line.extend(line.first().copied());
    }
    let whole: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    if !(on > 0.0 && off > 0.0 && whole < 20_000.0) {
        return None;
    }
    let mut runs: Vec<Vec<Point>> = Vec::new();
    let (mut drawing, mut left) = (true, on);
    runs.extend(line.first().map(|p| vec![*p]));
    for w in line.windows(2) {
        let length = w[0].distance(w[1]);
        let at = |d: f32| w[0] + (w[1] - w[0]) * (d / length);
        let mut done = 0.0;
        while length - done > left {
            done += left;
            if drawing {
                runs.last_mut()?.push(at(done));
            } else {
                runs.push(vec![at(done)]);
            }
            drawing = !drawing;
            left = if drawing { on } else { off };
        }
        left -= length - done;
        if drawing && length > 0.0 {
            runs.last_mut()?.push(w[1]);
        }
    }
    runs.retain(|r| r.len() > 1);
    Some(runs)
}

/// `outlined` writes the texts as shapes: other text would lie over whatever is drawn later.
fn paint_on(frame: &mut Frame, cmds: &[Cmd], palette: &ChartPalette, outlined: bool) {
    for cmd in cmds {
        match &cmd.kind {
            Kind::Path { points, closed, stroke, fill } => {
                // A ring that names its first point again is closed, or its first corner has a notch.
                let ring = points.len() > 3 && points.first() == points.last();
                let points = if ring { &points[..points.len() - 1] } else { &points[..] };
                let closed = *closed || ring;
                let path = Path::new(|b| {
                    if let Some(first) = points.first() {
                        b.move_to(point(*first));
                        for p in &points[1..] {
                            b.line_to(point(*p));
                        }
                        if closed {
                            b.close();
                        }
                    }
                });
                if let Some(f) = fill {
                    frame.fill(&path, color(*f, palette));
                }
                if let Some(s) = stroke {
                    let segments = s.dash.pattern(s.width).map(|v| v as f32);
                    let mut out = Stroke::default().with_color(color(s.color, palette)).with_width(s.width as f32);
                    if s.dash != Dash::Solid {
                        if let Some(parts) = dashes(points, closed, segments) {
                            frame.stroke(&parts, out);
                            continue;
                        }
                        out.line_dash = LineDash { segments: &segments, offset: 0 };
                    } else if s.width > 4.0 {
                        // A marker's stroke.
                        out = out.with_line_cap(LineCap::Round).with_line_join(LineJoin::Round);
                    }
                    frame.stroke(&path, out);
                }
            }
            Kind::Text { pos, content, color: ink, size, h, v, face } => {
                // Letters sit on the baseline a browser's canvas gives each vertical alignment.
                let baseline = match v {
                    Align::Start => 0.8006,
                    Align::Center => 0.3006,
                    Align::End => -0.1994,
                    Align::Base => 0.0,
                };
                let text = Text {
                    font: font(Face { tabular: !outlined, ..*face }),
                    content: content.clone(),
                    position: point(pt(pos.x, pos.y + (baseline - 0.36375) * size)),
                    color: color(*ink, palette),
                    size: (*size as f32).into(),
                    align_x: match h {
                        Align::Center => Horizontal::Center,
                        Align::End => Horizontal::Right,
                        _ => Horizontal::Left,
                    }
                    .into(),
                    align_y: Vertical::Center,
                    shaping: iced::widget::text::Shaping::Advanced,
                    ..Text::default()
                };
                let write = |frame: &mut Frame, text: Text| {
                    if face.halo > 0.0 {
                        let line = Stroke::default().with_color(palette.bg).with_width(face.halo as f32).with_line_join(LineJoin::Round);
                        text.draw_with(|glyph, _| frame.stroke(&glyph, line));
                    }
                    if outlined {
                        let ink = text.color;
                        // Outlines come in the regular weight: a rim makes them bold.
                        let rim = Stroke::default().with_color(ink).with_width(*size as f32 * 0.045);
                        text.draw_with(|glyph, _| {
                            frame.fill(&glyph, ink);
                            if face.bold {
                                frame.stroke(&glyph, rim);
                            }
                        });
                    } else {
                        frame.fill_text(text);
                    }
                };
                match face.turn {
                    Some((angle, origin)) => frame.with_save(|frame| {
                        frame.translate(iced::Vector::new(origin.x as f32, origin.y as f32));
                        frame.rotate(angle as f32);
                        write(frame, text);
                    }),
                    None => write(frame, text),
                }
            }
        }
    }
}

fn bounds(r: Rect) -> Rectangle {
    Rectangle::new(Point::new(r.x as f32, r.y as f32), Size::new(r.w as f32, r.h as f32))
}

fn clipped(frame: &mut Frame, pane: &PaneRect, cmds: &[Cmd], palette: &ChartPalette, outlined: bool) {
    if !cmds.is_empty() {
        frame.with_clip(bounds(pane.rect), |frame| paint_on(frame, cmds, palette, outlined));
    }
}

/// The visible drawings over the candles, or those behind them, bottom to top, without the one
/// being dragged.
pub fn draw_finished(frame: &mut Frame, chart: &Chart, controller: &Controller, palette: &ChartPalette, over: bool) {
    let dragged = controller.dragged_id();
    for pane in &chart.panes {
        let Some(view) = chart.view(&pane.id) else { continue };
        let here = |d: &&Drawing| d.visible && d.over() == over && d.pane_id == pane.id && Some(d.id.as_str()) != dragged && !controller.typed_over(d);
        let all: Vec<&Drawing> = controller.manager.all().iter().filter(here).collect();
        let bodies: Vec<Cmd> = all.iter().flat_map(|d| commands(controller.without_typed(d).as_ref().unwrap_or(d), &view, &controller.cache)).collect();
        clipped(frame, pane, &bodies, palette, !over);
        let stats: Vec<Cmd> = all.iter().flat_map(|d| overlay(d, &view, &controller.cache, Mark::No)).collect();
        clipped(frame, pane, &stats, palette, !over);
    }
}

/// The drafts, here and on a linked chart, and the dragged drawing: what changes with the pointer.
pub fn draw_moving(frame: &mut Frame, chart: &Chart, controller: &Controller, visitor: Option<&Drawing>, palette: &ChartPalette) {
    let dragged = controller.dragged_id().and_then(|id| controller.manager.get(id));
    let draft = controller.draft();
    for pane in &chart.panes {
        let Some(view) = chart.view(&pane.id) else { continue };
        if let Some(d) = dragged.filter(|d| d.pane_id == pane.id) {
            clipped(frame, pane, &commands(d, &view, &controller.cache), palette, false);
        }
        for d in draft.as_ref().into_iter().chain(visitor).filter(|d| d.pane_id == pane.id) {
            clipped(frame, pane, &preview(d, &view, &controller.cache), palette, false);
        }
    }
}

/// A handle: a dot, or a small square for the middle of an edge.
fn draw_handle(frame: &mut Frame, at: Pt, square: bool, ring: Color, fill: Color) {
    let shape = if square {
        Path::rounded_rectangle(Point::new(at.x as f32 - 4.5, at.y as f32 - 4.5), Size::new(9.0, 9.0), 2.5.into())
    } else {
        Path::circle(point(at), 4.5)
    };
    frame.fill(&shape, fill);
    frame.stroke(&shape, Stroke::default().with_color(ring).with_width(1.5));
}

/// Over every drawing: handles and readouts of what is selected or pointed at, the ruler and the
/// selection box.
pub fn draw_live(frame: &mut Frame, chart: &Chart, controller: &Controller, palette: &ChartPalette) {
    let dragged = controller.dragged_id();
    let selected = controller.manager.selected_ids();
    let hovered = controller.hovered_id().filter(|id| dragged.is_none() && !selected.iter().any(|s| s == id));
    let marked = selected.iter().map(|id| (id.as_str(), Mark::Selected)).chain(hovered.map(|id| (id, Mark::Hovered)));
    let marked: Vec<(&Drawing, Mark)> = marked.filter_map(|(id, m)| Some((controller.manager.get(id)?, m))).filter(|d| d.0.visible).collect();
    let blue = Color::from_rgb8(0x38, 0xc0, 0xfd);
    for pane in &chart.panes {
        let Some(view) = chart.view(&pane.id) else { continue };
        for (d, mark) in marked.iter().filter(|d| d.0.pane_id == pane.id) {
            // A position draws its handles itself, under its figures.
            if !matches!(d.tool.as_str(), "position" | "shortposition") {
                let own = d.style.color.as_deref().and_then(zentra_drawings::Color::hex).filter(|c| c.3 > 0);
                let ring = match d.tool.as_str() {
                    _ if own.is_some() => own.map_or(blue, |c| Color { a: 1.0, ..color(c, palette) }),
                    "magnifier" => crate::palette::ink_on(palette.bg),
                    "anchored-vp" | "fixed-range-vp" | "fvg" | "order-block" => palette.bull,
                    _ => blue,
                };
                for (i, at) in controller.handles(chart, d).into_iter().enumerate().filter(|h| pane.rect.contains(h.1)) {
                    draw_handle(frame, at, d.tool == "rect" && i > 3, ring, palette.bg);
                }
            }
            if !controller.typed_over(d) {
                clipped(frame, pane, &overlay(d, &view, &controller.cache, *mark), palette, false);
            }
        }
        if let Some((_, points)) = controller.placed().filter(|p| p.0 == pane.id) {
            // The points of a draft are filled dots, and a span of time also shows its open end.
            let gray = Color::from_rgba8(0x78, 0x7b, 0x86, 0.55);
            if let Some(d) = controller.draft().filter(|d| matches!(d.tool.as_str(), "regression-trend" | "fixed-range-vp")) {
                for a in &d.anchors {
                    draw_handle(frame, view.point(*a), false, blue.scale_alpha(0.7), gray.scale_alpha(0.7));
                }
            }
            for a in points {
                draw_handle(frame, view.point(*a), false, blue, gray);
            }
        }
    }
    if let Some((pane, at)) = controller.snapped()
        && let Some(view) = chart.view(pane)
    {
        let ring = Stroke::default().with_color(Color { a: 0.9, ..palette.text_muted }).with_width(1.5);
        frame.stroke(&Path::circle(point(view.point(at)), 5.5), ring);
    }
    let hint = controller.manager.tool().filter(|_| controller.placed().is_none()).and_then(zentra_drawings::tools::placement_hint);
    if let (Some(hint), Some(first), Some(last)) = (hint, chart.panes.first(), chart.panes.last()) {
        let width = crate::measure::text_width(hint, 11.0) + 24.0;
        let middle = (first.rect.x + first.rect.w / 2.0) as f32;
        let top = last.rect.bottom() as f32 - 38.0;
        let pill = Path::rounded_rectangle(Point::new(middle - width / 2.0, top), Size::new(width, 24.0), 12.0.into());
        frame.fill(&pill, palette.bg);
        frame.stroke(&pill, Stroke::default().with_color(Color { a: 0.28, ..palette.text_muted }).with_width(1.0));
        frame.fill_text(Text {
            content: hint.to_owned(),
            position: Point::new(middle, top + 12.5),
            color: palette.text_muted,
            size: 11.0.into(),
            align_x: Horizontal::Center.into(),
            align_y: Vertical::Center,
            font: crate::TABULAR,
            ..Text::default()
        });
    }
    if let Some((pane, from, to)) = controller.ruler()
        && let (Some(view), Some(pane)) = (chart.view(pane), chart.panes.iter().find(|p| p.id == pane))
    {
        let bounds = bounds(pane.rect);
        let text = zentra_drawings::tools::ruler_text(&view, from, to);
        frame.with_clip(bounds, |frame| draw_ruler(frame, point(view.point(from)), point(view.point(to)), text, palette));
    }
    if let Some(area) = controller.sweep() {
        let face = Path::rectangle(Point::new(area.x as f32, area.y as f32), Size::new(area.w as f32, area.h as f32));
        frame.fill(&face, Color { a: 0.08, ..blue });
        frame.stroke(&face, Stroke { line_dash: LineDash { segments: &[4.0, 3.0], offset: 0 }, ..Stroke::default().with_color(blue).with_width(1.0) });
    }
}

/// A tinted box with a dashed arrow each way, and what it measures under it.
fn draw_ruler(frame: &mut Frame, from: Point, to: Point, text: [String; 2], palette: &ChartPalette) {
    let ink = if to.y <= from.y { Color::from_rgb8(8, 153, 129) } else { Color::from_rgb8(242, 54, 69) };
    let (left, right) = (from.x.min(to.x), from.x.max(to.x));
    let (top, bottom) = (from.y.min(to.y), from.y.max(to.y));
    frame.fill_rectangle(Point::new(left, top), Size::new(right - left, bottom - top), Color { a: 0.15, ..ink });
    let middle = Point::new((left + right) / 2.0, (top + bottom) / 2.0);
    let dashed = Stroke { line_dash: LineDash { segments: &[4.0, 3.0], offset: 0 }, ..Stroke::default().with_color(ink).with_width(1.0) };
    frame.stroke(&Path::line(Point::new(left, middle.y), Point::new(right, middle.y)), dashed);
    frame.stroke(&Path::line(Point::new(middle.x, from.y), Point::new(middle.x, to.y)), dashed);
    if bottom - top > 12.0 {
        let back = if to.y <= from.y { 7.0 } else { -7.0 };
        let head = Path::new(|p| {
            p.move_to(Point::new(middle.x, to.y));
            p.line_to(Point::new(middle.x - 4.5, to.y + back));
            p.line_to(Point::new(middle.x + 4.5, to.y + back));
            p.close();
        });
        frame.fill(&head, ink);
    }
    let width = text.iter().map(|t| crate::measure::text_width(t, 12.0)).fold(0.0, f32::max) + 20.0;
    let corner = Point::new(middle.x - width / 2.0, bottom + 8.0);
    let face = Path::rounded_rectangle(corner, Size::new(width, 40.0), 4.0.into());
    frame.fill(&face, palette.bg);
    frame.stroke(&face, Stroke::default().with_color(ink).with_width(1.0));
    for (row, content) in text.into_iter().enumerate() {
        frame.fill_text(Text {
            content,
            position: Point::new(middle.x, corner.y + 12.0 + 16.0 * row as f32),
            color: palette.text,
            size: 12.0.into(),
            align_x: Horizontal::Center.into(),
            align_y: Vertical::Center,
            font: crate::TABULAR,
            ..Text::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dash_the_end_cuts_short_is_drawn() {
        let runs = dash_runs(&[pt(0.0, 0.0), pt(16.0, 0.0)], false, 4.0, 3.0).unwrap();
        let spans: Vec<_> = runs.iter().map(|r| (r[0].x, r[r.len() - 1].x)).collect();
        assert_eq!(spans, [(0.0, 4.0), (7.0, 11.0), (14.0, 16.0)]);
    }

    #[test]
    fn a_dash_goes_round_a_corner() {
        let runs = dash_runs(&[pt(0.0, 0.0), pt(2.0, 0.0), pt(2.0, 9.0)], false, 4.0, 3.0).unwrap();
        assert_eq!(runs[0], [Point::new(0.0, 0.0), Point::new(2.0, 0.0), Point::new(2.0, 2.0)]);
        assert_eq!(runs.len(), 2);
    }
}
