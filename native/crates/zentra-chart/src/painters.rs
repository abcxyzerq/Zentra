use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Size};
use zentra_core::{
    ActiveIndicator, BandFill, ChartEngine, ChartType, CrosshairMode, HLine, LineStyle, Ohlcv,
    OverlayLine, PaneBounds, PlotSeries, PlotStyle, PriceScale, PriceScalePosition,
};

use crate::format::{format_crosshair_time, format_scale_price, local_ms, time_ticks, BarTimes, TimeTick};
use crate::layout::ChartGeometry;
use crate::palette::{CROSSHAIR_LABEL, ChartPalette, ink_on, parse_hex_color, with_alpha};
use crate::widget::{CrosshairState, StatusLine};

const LABEL_X: f32 = 6.0;
const DASHES: [f32; 2] = [6.0, 4.0];
const DASH_DOTTED: [f32; 2] = [2.0, 3.0];

fn make_stroke(color: Color, width: f32, style: LineStyle) -> Stroke<'static> {
    let mut s = Stroke::default().with_color(color).with_width(width);
    s.line_dash = match style {
        LineStyle::Solid => LineDash::default(),
        LineStyle::Dashed => LineDash {
            segments: &DASHES,
            offset: 0,
        },
        LineStyle::Dotted => LineDash {
            segments: &DASH_DOTTED,
            offset: 0,
        },
    };
    s
}

/// A soft light behind the newest bar. The canvas has no round gradient; more rings than these
/// would not show in 8 bits a colour.
fn glow(frame: &mut Frame, at: Point) {
    const RINGS: u8 = 18;
    for i in 0..RINGS {
        let radius = 110.0 - 104.0 * f32::from(i) / f32::from(RINGS - 1);
        frame.fill(&Path::circle(at, radius), with_alpha(Color::WHITE, 0.004));
    }
}

/// Draws the background fill and vertical/horizontal gridlines (no `with_clip` calls).
pub fn draw_bg_and_grid_layer(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    palette: &ChartPalette,
) {
    let display_bars = engine.display_bars_ref();
    let bar_count = display_bars.len();
    if palette.ground.a > 0.0 {
        frame.fill_rectangle(Point::ORIGIN, Size::new(geom.width, geom.height), palette.ground);
    } else if let (Some(last), Some(pane), Some(scale)) = (display_bars.last(), geom.pane_by_id("main"), engine.price_scales.get("main")) {
        let x = geom.plot_x + engine.time_scale.index_to_x((bar_count - 1) as f64, bar_count, geom.plot_width);
        let y = scale.price_to_y(last.close, pane.top, pane.height);
        if (geom.plot_x..=geom.plot_x + geom.plot_width).contains(&x) {
            let plot = Rectangle::new(Point::new(geom.plot_x, pane.top), Size::new(geom.plot_width, pane.height));
            frame.with_clip(plot, |frame| glow(frame, Point::new(x, y)));
        }
    }

    let (vis_from, vis_to) = if bar_count > 0 {
        engine.time_scale.visible_range(bar_count, geom.plot_width)
    } else {
        (0, 0)
    };

    if engine.options.grid_vert {
        let grid_stroke = Stroke::default().with_color(palette.grid).with_width(geom.pixels.line());
        for tick in axis_ticks(engine, geom, display_bars, 8) {
            let x = geom.plot_x + engine.time_scale.index_to_x(tick.index, bar_count, geom.plot_width);
            if x >= geom.plot_x && x <= geom.plot_x + geom.plot_width {
                let x = geom.pixels.line_x(x);
                let line = Path::line(Point::new(x, 0.0), Point::new(x, geom.plot_height));
                frame.stroke(&line, grid_stroke);
            }
        }
    }

    if engine.options.session_breaks && bar_count > 1 {
        let zone = &engine.options.timezone;
        let stroke = make_stroke(with_alpha(palette.text_muted, 0.22), 1.0, LineStyle::Dashed);
        for idx in vis_from.max(1)..=vis_to.min(bar_count.saturating_sub(1)) {
            let prev_day = local_ms(display_bars[idx - 1].time_ms, zone).div_euclid(86_400_000);
            let cur_day = local_ms(display_bars[idx].time_ms, zone).div_euclid(86_400_000);
            if cur_day != prev_day {
                let x = geom.plot_x
                    + engine.time_scale.index_to_x(idx as f64, bar_count, geom.plot_width);
                if x >= geom.plot_x && x <= geom.plot_x + geom.plot_width {
                    let x = geom.pixels.line_x(x);
                    let line = Path::line(Point::new(x, 0.0), Point::new(x, geom.plot_height));
                    frame.stroke(&line, stroke);
                }
            }
        }
    }

    if engine.options.grid_horz {
        let grid_stroke = Stroke::default().with_color(palette.grid).with_width(geom.pixels.line());
        for pane in geom.shown() {
            let scale = engine
                .price_scales
                .get(&pane.id)
                .cloned()
                .unwrap_or_default();
            let ticks = scale.nice_ticks(pane.height);
            for price in &ticks {
                let y = scale.price_to_y(*price, pane.top, pane.height);
                if y >= pane.top && y <= pane.top + pane.height {
                    let y = geom.pixels.line_y(y);
                    let line = Path::line(
                        Point::new(geom.plot_x, y),
                        Point::new(geom.plot_x + geom.plot_width, y),
                    );
                    frame.stroke(&line, grid_stroke);
                }
            }
        }
    }
}

/// The price series.
pub fn draw_series_layer(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    palette: &ChartPalette,
) {
    let display_bars = engine.display_bars_ref();
    let bar_count = display_bars.len();

    let (vis_from, vis_to) = if bar_count > 0 {
        engine.time_scale.visible_range(bar_count, geom.plot_width)
    } else {
        (0, 0)
    };

    let Some(pane) = geom.shown().find(|p| p.id == "main").filter(|_| bar_count > 0) else { return };
    let scale = engine.price_scales.get("main").cloned().unwrap_or_default();
    frame.with_clip(iced::Rectangle::new(Point::new(geom.plot_x, pane.top), Size::new(geom.plot_width, pane.height)), |frame| {
        draw_chart_series(frame, engine.chart_type, display_bars, vis_from, vis_to, &scale, engine, geom, pane, palette);
    });
}

/// One indicator's plots and levels, in its pane.
pub fn draw_plots(frame: &mut Frame, ind: &zentra_core::ActiveIndicator, engine: &ChartEngine, geom: &ChartGeometry, palette: &ChartPalette) {
    let bars = engine.display_bars_ref();
    let Some(pane) = geom.shown().find(|p| p.id == ind.pane_id) else { return };
    let (from, to) = engine.time_scale.visible_range(bars.len(), geom.plot_width);
    let scale = engine.price_scales.get(&pane.id).cloned().unwrap_or_default();
    frame.with_clip(iced::Rectangle::new(Point::new(geom.plot_x, pane.top), Size::new(geom.plot_width, pane.height)), |frame| {
        draw_indicator(frame, ind, bars, from, to, &scale, engine, geom, pane, palette);
    });
}

/// Draws pane dividers, price axes, last-price badge, and time axis (no `with_clip` calls).
/// The tags of a selected drawing on the axes, whatever its own colour.
pub(crate) const SELECTION: Color = Color::from_rgb8(56, 192, 253);

/// Tags of prices and times on the axes, each as wide as its text.
struct AxisTags<'a> {
    engine: &'a ChartEngine,
    geom: &'a ChartGeometry,
    palette: &'a ChartPalette,
    scale: PriceScale,
}

impl AxisTags<'_> {
    fn chip(&self, frame: &mut Frame, content: String, ink: Color, middle: f32, place: impl Fn(f32) -> Point) {
        let width = crate::measure::text_width(&content, self.palette.text_size) + 8.0;
        let at = place(width);
        frame.fill_rectangle(at, Size::new(width, 16.0), ink);
        frame.fill_text(Text {
            content,
            position: Point::new(at.x + width * 0.5, at.y + middle),
            // Whichever of the two has more contrast.
            color: if crate::palette::luminance(ink) >= 0.179 { Color::BLACK } else { Color::WHITE },
            size: self.palette.text_size.into(),
            align_x: Horizontal::Center.into(),
            align_y: Vertical::Center,
            font: crate::TABULAR,
            ..Text::default()
        });
    }

    fn price(&self, frame: &mut Frame, y: f64, price: f64, ink: Color) {
        let y = y as f32;
        if (0.0..=self.geom.plot_height).contains(&y) {
            let content = format_scale_price(price, true, &self.scale, &self.engine.symbol);
            self.chip(frame, content, ink, 8.0, |_| Point::new(self.geom.price_axis_x + 1.0, y - 8.0));
        }
    }

    fn time(&self, frame: &mut Frame, x: f64, time_ms: i64, ink: Color) {
        let (x, geom) = (x as f32, self.geom);
        if (geom.plot_x..=geom.plot_x + geom.plot_width).contains(&x) {
            let content = format_crosshair_time(local_ms(time_ms, &self.engine.options.timezone));
            self.chip(frame, content, ink, 10.0, |w| Point::new(x - w * 0.5, geom.time_axis_y + 1.0));
        }
    }
}

/// Whether point `i` of a tool is placed in time, and in price.
fn free(tool: &str, i: usize) -> (bool, bool) {
    match (tool, i) {
        ("hline", _) | ("position" | "shortposition", 1 | 2) | ("parallel-channel" | "flat-channel", 2) => (false, true),
        ("vline" | "anchored-vwap" | "regression-trend" | "anchored-vp" | "fixed-range-vp" | "order-block" | "fvg", _) => (true, false),
        _ => (true, true),
    }
}

/// What the drawing covers, on both axes: a band between its outermost points and a tag at each.
pub(crate) fn draw_selection_axes(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    drawing: &zentra_drawings::Drawing,
    palette: &ChartPalette,
    cache: &zentra_drawings::Cache,
) {
    let chart = crate::drawings_layer::drawing_chart(engine, geom);
    let Some(view) = chart.view(&drawing.pane_id) else { return };
    let tags = AxisTags { engine, geom, palette, scale: engine.price_scales.get("main").cloned().unwrap_or_default() };
    let points = || drawing.anchors.iter().enumerate().map(|(i, a)| (free(&drawing.tool, i), *a, view.point(*a)));
    let times: Vec<_> = points().filter(|p| p.0.0).map(|p| (p.1.time_ms, p.2.x)).collect();
    let prices: Vec<_> = points().filter(|p| p.0.1 && drawing.pane_id == "main").map(|p| (p.1.price, p.2.y)).collect();
    let span = |v: &mut dyn Iterator<Item = f64>, most: f32| {
        let (lo, hi) = v.fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
        let (lo, hi) = ((lo as f32).max(0.0), (hi as f32).min(most));
        (hi > lo).then_some((lo, hi - lo))
    };
    let band = with_alpha(SELECTION, 0.2);
    if let Some((x, w)) = span(&mut times.iter().map(|t| t.1), geom.plot_x + geom.plot_width) {
        frame.fill_rectangle(Point::new(x, geom.time_axis_y + 1.0), Size::new(w, geom.time_axis_height - 1.0), band);
    }
    if let Some((y, h)) = span(&mut prices.iter().map(|p| p.1), geom.plot_height) {
        frame.fill_rectangle(Point::new(geom.price_axis_x + 1.0, y), Size::new(geom.price_axis_width - 1.0, h), band);
    }
    // A price the drawing keeps on the axis stays in its own colour.
    let kept = zentra_drawings::tools::price_tags(drawing, &view, cache);
    for (price, y) in prices.into_iter().filter(|p| !kept.iter().any(|k| k.0 == p.0)) {
        tags.price(frame, y, price, SELECTION);
    }
    for (time, x) in times {
        tags.time(frame, x, time, SELECTION);
    }
}

/// The prices drawings keep on the axis, selected or not, in their own colours.
pub(crate) fn draw_kept_marks(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    drawings: &[zentra_drawings::Drawing],
    palette: &ChartPalette,
    cache: &zentra_drawings::Cache,
) {
    let chart = crate::drawings_layer::drawing_chart(engine, geom);
    let tags = AxisTags { engine, geom, palette, scale: engine.price_scales.get("main").cloned().unwrap_or_default() };
    let interval = zentra_core::timeframe_to_ms(&engine.timeframe) as f64;
    for d in drawings.iter().filter(|d| d.visible && d.pane_id == "main" && zentra_drawings::tools::shown_on(&d.style, interval)) {
        let Some(view) = chart.view(&d.pane_id) else { continue };
        for (price, ink) in zentra_drawings::tools::price_tags(d, &view, cache) {
            let ink = Color { a: 1.0, ..crate::drawings_layer::color(ink, palette) };
            tags.price(frame, view.y(price), price, ink);
        }
    }
}

pub fn draw_axes_layer(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    palette: &ChartPalette,
) {
    let display_bars = engine.display_bars_ref();

    // Fewer marks on a narrow chart.
    let time_ticks = axis_ticks(engine, geom, display_bars, ((geom.plot_width / 64.0) as usize).clamp(3, 8));

    for i in 0..geom.panes.len().saturating_sub(1) {
        let p = &geom.panes[i];
        if p.top < 0.0 || geom.panes[i + 1].top < 0.0 {
            continue;
        }
        let y = (p.top + p.height).round() - 1.0;
        frame.fill_rectangle(Point::new(0.0, y), Size::new(geom.width, 3.0), palette.separator);
    }

    draw_price_axes(frame, engine, geom, palette);
    draw_time_axis(frame, engine, geom, display_bars, &time_ticks, palette);
}

/// Bars closer than this have no body, only a line from high to low.
const BODY_SPACING: f32 = 3.0;
/// Bars closer than this share the columns of pixels.
const COLUMN_SPACING: f32 = 1.0;

/// A bar too narrow for a body, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stick {
    x: f32,
    top: f32,
    bottom: f32,
    ink: Color,
}

/// Bars that share a column of pixels, joined: the ones of a colour that touch become one stick,
/// a gap in price stays open, and the newest bar lies on top.
fn columns(bars: impl Iterator<Item = Stick>) -> Vec<Stick> {
    let mut out: Vec<Stick> = Vec::new();
    // Where the column begins in `out`.
    let mut column = 0;
    for bar in bars {
        let mut next = Stick { x: bar.x.round(), top: bar.top.min(bar.bottom), bottom: bar.top.max(bar.bottom), ink: bar.ink };
        if out.last().is_none_or(|s| s.x != next.x) {
            column = out.len();
        }
        let mut i = out.len();
        while i > column {
            i -= 1;
            let s = out[i];
            if s.ink == next.ink && s.top < next.bottom + 1.0 && s.bottom > next.top - 1.0 {
                (next.top, next.bottom) = (next.top.min(s.top), next.bottom.max(s.bottom));
                out.remove(i);
            }
        }
        out.push(next);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_chart_series(
    frame: &mut Frame,
    chart_type: ChartType,
    bars: &[Ohlcv],
    from: usize,
    to: usize,
    scale: &PriceScale,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    pane: &PaneBounds,
    palette: &ChartPalette,
) {
    let count = bars.len();
    let spacing = engine.time_scale.bar_spacing as f32;
    let body_w = ((spacing * 0.7).floor() + 1.0 - palette.candle_spacing).clamp(1.0, spacing.max(1.0));
    let (px, hair) = (geom.pixels, geom.pixels.line());
    let bottom_y = pane.top + pane.height;

    if spacing < BODY_SPACING && matches!(chart_type, ChartType::Candlestick | ChartType::HeikinAshi | ChartType::Renko | ChartType::HollowCandle | ChartType::Bar) {
        let bar_style = chart_type == ChartType::Bar;
        let ink = |bar: &Ohlcv| {
            let (wick, body) = if bar.is_bullish() { (palette.wick_up, palette.bull) } else { (palette.wick_down, palette.bear) };
            if bar_style || wick.a <= 0.0 { body } else { wick }
        };
        let place = |(idx, bar): (usize, &Ohlcv)| Stick {
            x: geom.plot_x + engine.time_scale.index_to_x(idx as f64, count, geom.plot_width),
            top: scale.price_to_y(bar.high, pane.top, pane.height),
            bottom: scale.price_to_y(bar.low, pane.top, pane.height),
            ink: ink(bar),
        };
        let bars = bars.iter().enumerate().take(to + 1).skip(from).filter(|(_, b)| b.high > b.low).map(place);
        let sticks: Vec<Stick> = if spacing < COLUMN_SPACING { columns(bars) } else { bars.collect() };
        for s in sticks {
            let (left, _) = px.bar(s.x, hair);
            // An upside-down scale has the high below the low.
            let (top, bottom) = (px.y(s.top.min(s.bottom)), px.y(s.top.max(s.bottom)));
            frame.fill_rectangle(Point::new(left, top), Size::new(hair, (bottom - top).max(hair)), s.ink);
        }
        return;
    }
    match chart_type {
        ChartType::Candlestick | ChartType::HeikinAshi | ChartType::Renko => {
            for (idx, bar) in bars.iter().enumerate().take(to + 1).skip(from) {
                let x = geom.plot_x + engine.time_scale.index_to_x(idx as f64, count, geom.plot_width);
                let y_open = scale.price_to_y(bar.open, pane.top, pane.height);
                let y_high = scale.price_to_y(bar.high, pane.top, pane.height);
                let y_low = scale.price_to_y(bar.low, pane.top, pane.height);
                let y_close = scale.price_to_y(bar.close, pane.top, pane.height);

                let (body, wick_color, edge) = if bar.is_bullish() {
                    (palette.body_up, palette.wick_up, palette.edge_up)
                } else {
                    (palette.body_down, palette.wick_down, palette.edge_down)
                };
                // Body (minimum 1px height)
                let (left, width) = px.bar(x, body_w);
                let top = px.y(y_open.min(y_close));
                let h = (px.y(y_open.max(y_close)) - top).max(hair);
                if wick_color.a > 0.0 {
                    // Split around the body, so that a hidden body stays empty.
                    let at = left + (width - hair) / 2.0;
                    for (from, to) in [(px.y(y_high), top), (top + h, px.y(y_low))] {
                        if to > from {
                            frame.fill_rectangle(Point::new(at, from), Size::new(hair, to - from), wick_color);
                        }
                    }
                }
                if body.a > 0.0 {
                    frame.fill_rectangle(Point::new(left, top), Size::new(width, h), body);
                }
                if edge.a > 0.0 && h <= hair {
                    frame.fill_rectangle(Point::new(left, top), Size::new(width, hair), edge);
                } else if edge.a > 0.0 {
                    let rect = Path::rectangle(Point::new(left + hair / 2.0, top + hair / 2.0), Size::new((width - hair).max(0.0), h - hair));
                    frame.stroke(&rect, Stroke::default().with_color(edge).with_width(hair));
                }
            }
        }
        ChartType::HollowCandle => {
            for (idx, bar) in bars.iter().enumerate().take(to + 1).skip(from) {
                let x = geom.plot_x + engine.time_scale.index_to_x(idx as f64, count, geom.plot_width);
                let y_open = scale.price_to_y(bar.open, pane.top, pane.height);
                let y_high = scale.price_to_y(bar.high, pane.top, pane.height);
                let y_low = scale.price_to_y(bar.low, pane.top, pane.height);
                let y_close = scale.price_to_y(bar.close, pane.top, pane.height);

                let bull = bar.is_bullish();
                let (color, wick_color, edge) = if bull {
                    (palette.bull, palette.wick_up, palette.edge_up)
                } else {
                    (palette.bear, palette.wick_down, palette.edge_down)
                };
                let (left, width) = px.bar(x, body_w);
                let top = px.y(y_open.min(y_close));
                let h = (px.y(y_open.max(y_close)) - top).max(hair);
                if wick_color.a > 0.0 {
                    let at = left + (width - hair) / 2.0;
                    for (from, to) in [(px.y(y_high), top), (top + h, px.y(y_low))] {
                        if to > from {
                            frame.fill_rectangle(Point::new(at, from), Size::new(hair, to - from), wick_color);
                        }
                    }
                }
                let color = if edge.a > 0.0 { edge } else { color };
                if bull {
                    let rect = Path::rectangle(Point::new(left + hair / 2.0, top + hair / 2.0), Size::new((width - hair).max(0.0), (h - hair).max(0.0)));
                    frame.fill(&rect, palette.bg);
                    frame.stroke(&rect, Stroke::default().with_color(color).with_width(hair));
                } else {
                    let body = palette.body_down;
                    if body.a > 0.0 {
                        frame.fill_rectangle(Point::new(left, top), Size::new(width, h), body);
                    }
                    if edge.a > 0.0 {
                        let rect = Path::rectangle(Point::new(left + hair / 2.0, top + hair / 2.0), Size::new((width - hair).max(0.0), (h - hair).max(0.0)));
                        frame.stroke(&rect, Stroke::default().with_color(edge).with_width(hair));
                    }
                }
            }
        }
        ChartType::Bar => {
            let tick_w = (spacing * 0.35).round().max(1.0);
            for (idx, bar) in bars.iter().enumerate().take(to + 1).skip(from) {
                let x = geom.plot_x + engine.time_scale.index_to_x(idx as f64, count, geom.plot_width);
                let y_open = scale.price_to_y(bar.open, pane.top, pane.height);
                let y_high = scale.price_to_y(bar.high, pane.top, pane.height);
                let y_low = scale.price_to_y(bar.low, pane.top, pane.height);
                let y_close = scale.price_to_y(bar.close, pane.top, pane.height);

                let color = if bar.is_bullish() {
                    palette.bull
                } else {
                    palette.bear
                };
                let x = px.line_x(x);
                let (y_open, y_close) = (px.line_y(y_open), px.line_y(y_close));
                let stroke = Stroke::default().with_color(color).with_width(hair);
                let wick = if bar.is_bullish() { palette.wick_up } else { palette.wick_down };
                if wick.a > 0.0 {
                    frame.stroke(&Path::line(Point::new(x, y_high), Point::new(x, y_low)), stroke.with_color(wick));
                }
                frame.stroke(
                    &Path::line(Point::new(x - tick_w, y_open), Point::new(x, y_open)),
                    stroke,
                );
                frame.stroke(
                    &Path::line(Point::new(x, y_close), Point::new(x + tick_w, y_close)),
                    stroke,
                );
            }
        }
        ChartType::Line => {
            let line = Path::new(|builder| {
                for (i, (idx, bar)) in bars
                    .iter()
                    .enumerate()
                    .take(to + 1)
                    .skip(from)
                    .enumerate()
                {
                    let x = geom.plot_x
                        + engine.time_scale.index_to_x(idx as f64, count, geom.plot_width);
                    let y = scale.price_to_y(bar.close, pane.top, pane.height);
                    let pt = Point::new(x, y);
                    if i == 0 {
                        builder.move_to(pt);
                    } else {
                        builder.line_to(pt);
                    }
                }
            });
            frame.stroke(
                &line,
                Stroke::default().with_color(palette.accent).with_width(2.0),
            );
        }
        ChartType::Area => {
            let mut first_x: Option<f32> = None;
            let mut last_x: f32 = geom.plot_x;
            let line = Path::new(|builder| {
                for (i, (idx, bar)) in bars
                    .iter()
                    .enumerate()
                    .take(to + 1)
                    .skip(from)
                    .enumerate()
                {
                    let x = geom.plot_x
                        + engine.time_scale.index_to_x(idx as f64, count, geom.plot_width);
                    let y = scale.price_to_y(bar.close, pane.top, pane.height);
                    if i == 0 {
                        first_x = Some(x);
                        builder.move_to(Point::new(x, y));
                    } else {
                        builder.line_to(Point::new(x, y));
                    }
                    last_x = x;
                }
            });
            if let Some(fx) = first_x {
                let area = Path::new(|builder| {
                    builder.move_to(Point::new(fx, bottom_y));
                    for (idx, bar) in bars.iter().enumerate().take(to + 1).skip(from) {
                        let x = geom.plot_x
                            + engine.time_scale.index_to_x(idx as f64, count, geom.plot_width);
                        let y = scale.price_to_y(bar.close, pane.top, pane.height);
                        builder.line_to(Point::new(x, y));
                    }
                    builder.line_to(Point::new(last_x, bottom_y));
                    builder.close();
                });
                frame.fill(&area, with_alpha(palette.accent, 0.16));
            }
            frame.stroke(
                &line,
                Stroke::default().with_color(palette.accent).with_width(2.0),
            );
        }
        ChartType::Baseline => {
            let baseline_price = (scale.min + scale.max) * 0.5;
            let baseline_y = scale.price_to_y(baseline_price, pane.top, pane.height);

            // Subtle reference line
            let ref_line = Path::line(
                Point::new(geom.plot_x, baseline_y),
                Point::new(geom.plot_x + geom.plot_width, baseline_y),
            );
            frame.stroke(
                &ref_line,
                make_stroke(with_alpha(palette.text_muted, 0.45), 1.0, LineStyle::Dashed),
            );

            for idx in from..to {
                let (Some(b0), Some(b1)) = (bars.get(idx), bars.get(idx + 1)) else {
                    continue;
                };
                let x0 = geom.plot_x
                    + engine.time_scale.index_to_x(idx as f64, count, geom.plot_width);
                let x1 = geom.plot_x
                    + engine
                        .time_scale
                        .index_to_x((idx + 1) as f64, count, geom.plot_width);
                let y0 = scale.price_to_y(b0.close, pane.top, pane.height);
                let y1 = scale.price_to_y(b1.close, pane.top, pane.height);
                let color = if b1.close >= baseline_price {
                    palette.bull
                } else {
                    palette.bear
                };
                let fill_poly = Path::new(|builder| {
                    builder.move_to(Point::new(x0, baseline_y));
                    builder.line_to(Point::new(x0, y0));
                    builder.line_to(Point::new(x1, y1));
                    builder.line_to(Point::new(x1, baseline_y));
                    builder.close();
                });
                frame.fill(&fill_poly, with_alpha(color, 0.14));
                frame.stroke(
                    &Path::line(Point::new(x0, y0), Point::new(x1, y1)),
                    Stroke::default().with_color(color).with_width(1.8),
                );
            }
        }
        ChartType::Columns => {
            for (idx, bar) in bars.iter().enumerate().take(to + 1).skip(from) {
                let x = geom.plot_x + engine.time_scale.index_to_x(idx as f64, count, geom.plot_width);
                let y = scale.price_to_y(bar.close, pane.top, pane.height);
                let h = (bottom_y - y).max(1.0);
                let color = if bar.is_bullish() {
                    with_alpha(palette.bull, 0.78)
                } else {
                    with_alpha(palette.bear, 0.78)
                };
                let ((left, width), top) = (px.bar(x, body_w), px.y(bottom_y - h));
                frame.fill_rectangle(Point::new(left, top), Size::new(width, bottom_y - top), color);
            }
        }
        ChartType::StepLine => {
            let line = Path::new(|builder| {
                let mut prev_y: Option<f32> = None;
                for (i, (idx, bar)) in bars
                    .iter()
                    .enumerate()
                    .take(to + 1)
                    .skip(from)
                    .enumerate()
                {
                    let x = geom.plot_x
                        + engine.time_scale.index_to_x(idx as f64, count, geom.plot_width);
                    let y = scale.price_to_y(bar.close, pane.top, pane.height);
                    if i == 0 {
                        builder.move_to(Point::new(x, y));
                    } else if let Some(py) = prev_y {
                        builder.line_to(Point::new(x, py));
                        builder.line_to(Point::new(x, y));
                    }
                    prev_y = Some(y);
                }
            });
            frame.stroke(
                &line,
                Stroke::default().with_color(palette.accent).with_width(2.0),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_indicator(
    frame: &mut Frame,
    ind: &ActiveIndicator,
    bars: &[Ohlcv],
    from: usize,
    to: usize,
    scale: &PriceScale,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    pane: &PaneBounds,
    palette: &ChartPalette,
) {
    let bar_count = bars.len();

    for band in &ind.output.bands {
        draw_band(frame, band, &ind.output.plots, bar_count, from, to, scale, engine, geom, pane, palette);
    }
    for plot in ind.output.plots.iter().filter(|p| p.pane) {
        draw_plot_series(frame, plot, bar_count, from, to, scale, engine, geom, pane, palette);
    }
    for ov in &ind.output.lines {
        draw_overlay_line(frame, ov, bars, scale, engine, geom, pane, palette);
    }
    for hl in &ind.output.hlines {
        draw_hline(frame, hl, scale, geom, pane, palette);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_band(
    frame: &mut Frame,
    band: &BandFill,
    plots: &[PlotSeries],
    bar_count: usize,
    from: usize,
    to: usize,
    scale: &PriceScale,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    pane: &PaneBounds,
    palette: &ChartPalette,
) {
    let Some(upper) = plots.iter().find(|p| p.id == band.upper_plot_id) else {
        return;
    };
    let Some(lower) = plots.iter().find(|p| p.id == band.lower_plot_id) else {
        return;
    };
    let flat = parse_hex_color(&band.color, with_alpha(palette.accent, 0.10));
    let x_of = |i: usize| geom.plot_x + engine.time_scale.index_to_x(i as f64 + f64::from(upper.offset), bar_count, geom.plot_width);
    let y_of = |v: f64| scale.price_to_y(v, pane.top, pane.height);
    let pair = |i: usize| Some((x_of(i), y_of((*upper.values.get(i)?)?), y_of((*lower.values.get(i)?)?)));
    // From one bar to the next in the first one's colour. Bars alike make one shape, so that no
    // seam shows between them.
    let first = from.saturating_sub(1 + upper.offset.max(0) as usize);
    let last = (to + 1).min(upper.values.len().min(lower.values.len()).saturating_sub(1));
    let mut run: Vec<(f32, f32, f32)> = Vec::new();
    let mut run_color = flat;
    let flush = |frame: &mut Frame, run: &mut Vec<(f32, f32, f32)>, color: Color| {
        if run.len() >= 2 && color.a > 0.0 {
            frame.fill(&outline(run), color);
        }
        run.clear();
    };
    for i in first..last {
        let (Some(a), Some(b)) = (pair(i), pair(i + 1)) else {
            flush(frame, &mut run, run_color);
            continue;
        };
        if let Some(wash) = band.gradient.as_ref().map(|g| g.get(i).copied().flatten()) {
            let Some(wash) = wash else { continue };
            let (top, bottom) = (y_of(wash.top), y_of(wash.bottom));
            let bottom = if (bottom - top).abs() < 0.01 { top + 1.0 } else { bottom };
            let fade = canvas::gradient::Linear::new(Point::new(0.0, top), Point::new(0.0, bottom))
                .add_stop(0.0, rgba(wash.top_color))
                .add_stop(1.0, rgba(wash.bottom_color));
            frame.fill(&outline(&[a, b]), canvas::Fill { style: canvas::Style::Gradient(canvas::Gradient::Linear(fade)), ..Default::default() });
            continue;
        }
        let color = match &band.colors {
            Some(colors) => colors.get(i).copied().flatten().map_or(Color::TRANSPARENT, rgba),
            None => flat,
        };
        if color != run_color || run.is_empty() {
            flush(frame, &mut run, run_color);
            run_color = color;
            run.push(a);
        }
        run.push(b);
    }
    flush(frame, &mut run, run_color);
}

/// The space between two lines, given as x with the two heights there.
fn outline(run: &[(f32, f32, f32)]) -> Path {
    Path::new(|b| {
        run.iter().enumerate().for_each(|(i, &(x, y, _))| if i == 0 { b.move_to(Point::new(x, y)) } else { b.line_to(Point::new(x, y)) });
        run.iter().rev().for_each(|&(x, _, y)| b.line_to(Point::new(x, y)));
        b.close();
    })
}

fn rgba([r, g, b, a]: zentra_core::Rgba) -> Color {
    Color::from_rgba8(r, g, b, f32::from(a) / 255.0)
}

fn draw_hline(
    frame: &mut Frame,
    hl: &HLine,
    scale: &PriceScale,
    geom: &ChartGeometry,
    pane: &PaneBounds,
    palette: &ChartPalette,
) {
    if !hl.price.is_finite() {
        return;
    }
    let y = scale.price_to_y(hl.price, pane.top, pane.height);
    if y < pane.top || y > pane.top + pane.height {
        return;
    }
    let color = parse_hex_color(&hl.color, palette.text_muted);
    let y = geom.pixels.line_y(y);
    let line = Path::line(
        Point::new(geom.plot_x, y),
        Point::new(geom.plot_x + geom.plot_width, y),
    );
    frame.stroke(&line, make_stroke(color, 1.0, hl.style));
}

#[allow(clippy::too_many_arguments)]
fn draw_plot_series(
    frame: &mut Frame,
    plot: &PlotSeries,
    bar_count: usize,
    from: usize,
    to: usize,
    scale: &PriceScale,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    pane: &PaneBounds,
    palette: &ChartPalette,
) {
    let base_color = parse_hex_color(&plot.color, palette.accent);
    let spacing = engine.time_scale.bar_spacing as f32;
    let y_of = |v: f64| scale.price_to_y(v, pane.top, pane.height);
    let ink = |i: usize| plot.colors.as_ref().and_then(|c| c.get(i).copied().flatten()).map_or(base_color, rgba);
    let at = |i: usize| {
        let v = plot.values.get(i).copied().flatten().filter(|v| v.is_finite())?;
        let x = geom.plot_x + engine.time_scale.index_to_x(i as f64 + f64::from(plot.offset), bar_count, geom.plot_width);
        Some(Point::new(x, y_of(v)))
    };
    // One more at either side, for the lines that leave the picture there.
    let first = from.saturating_sub(1 + plot.offset.max(0) as usize);
    let last = (to + 1).min(plot.values.len().saturating_sub(1));

    match plot.style {
        PlotStyle::Line | PlotStyle::StepLine => {
            let width = plot.line_width.max(1.0);
            let (mut run, mut run_color): (Vec<Point>, Color) = (Vec::new(), base_color);
            let flush = |frame: &mut Frame, run: &mut Vec<Point>, color: Color| {
                if run.len() >= 2 {
                    let path = Path::new(|b| run.iter().enumerate().for_each(|(i, &p)| if i == 0 { b.move_to(p) } else { b.line_to(p) }));
                    frame.stroke(&path, make_stroke(color, width, plot.line_style).with_line_join(canvas::LineJoin::Round));
                }
                run.clear();
            };
            // A piece has the colour of the bar it leads to.
            for i in first..last {
                let (Some(a), Some(b)) = (at(i), at(i + 1)) else {
                    flush(frame, &mut run, run_color);
                    continue;
                };
                let color = ink(i + 1);
                if color != run_color || run.is_empty() {
                    flush(frame, &mut run, run_color);
                    run_color = color;
                    run.push(a);
                }
                if plot.style == PlotStyle::StepLine {
                    run.push(Point::new(b.x, a.y));
                }
                run.push(b);
            }
            flush(frame, &mut run, run_color);
        }
        PlotStyle::Area => {
            let bottom = pane.top + pane.height;
            let points: Vec<Point> = (first..=last).filter_map(at).collect();
            if points.len() >= 2 {
                let top = points.iter().map(|p| p.y).fold(bottom, f32::min);
                let area: Vec<_> = points.iter().map(|p| (p.x, p.y, bottom)).collect();
                let fade = canvas::gradient::Linear::new(Point::new(0.0, top), Point::new(0.0, bottom.max(top + 1.0)))
                    .add_stop(0.0, base_color)
                    .add_stop(1.0, with_alpha(base_color, 0.0));
                frame.fill(&outline(&area), canvas::Fill { style: canvas::Style::Gradient(canvas::Gradient::Linear(fade)), ..Default::default() });
                let line = Path::new(|b| points.iter().enumerate().for_each(|(i, &p)| if i == 0 { b.move_to(p) } else { b.line_to(p) }));
                frame.stroke(&line, make_stroke(base_color, plot.line_width.max(1.0), plot.line_style));
            }
        }
        PlotStyle::Histogram | PlotStyle::Columns => {
            let share = if plot.style == PlotStyle::Columns { 0.7 } else { 0.8 };
            let (width, zero) = ((spacing * share).max(1.0), y_of(0.0));
            for i in first..=last {
                let Some(p) = at(i) else { continue };
                let ((left, width), top) = (geom.pixels.bar(p.x, width), geom.pixels.y(p.y.min(zero)));
                let height = (geom.pixels.y(p.y.max(zero)) - top).max(1.0);
                frame.fill_rectangle(Point::new(left, top), Size::new(width, height), ink(i));
            }
        }
        PlotStyle::Circles | PlotStyle::Cross => {
            let r = plot.line_width.max(1.5);
            for i in first..=last {
                let Some(p) = at(i) else { continue };
                if plot.style == PlotStyle::Circles {
                    frame.fill(&Path::circle(p, r), ink(i));
                } else {
                    frame.fill_rectangle(Point::new(p.x - r, p.y - 0.5), Size::new(2.0 * r, 1.0), ink(i));
                    frame.fill_rectangle(Point::new(p.x - 0.5, p.y - r), Size::new(1.0, 2.0 * r), ink(i));
                }
            }
        }
        PlotStyle::MarkAbove | PlotStyle::MarkBelow => {
            let away = if plot.style == PlotStyle::MarkAbove { -1.0 } else { 1.0 };
            // As wide as a bar, within what can still be seen and told apart.
            let half = (spacing * 0.45).clamp(2.5, 5.0);
            for i in first..=last {
                let Some(p) = at(i) else { continue };
                let base = p.y + away * 4.0;
                let triangle = Path::new(|b| {
                    b.move_to(Point::new(p.x - half, base));
                    b.line_to(Point::new(p.x + half, base));
                    b.line_to(Point::new(p.x, base + away * half * 1.6));
                    b.close();
                });
                frame.fill(&triangle, ink(i));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_overlay_line(
    frame: &mut Frame,
    ov: &OverlayLine,
    bars: &[Ohlcv],
    scale: &PriceScale,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    pane: &PaneBounds,
    palette: &ChartPalette,
) {
    let bar_count = bars.len();
    let idx1 = if ov.x_is_time {
        find_bar_index_by_time(bars, ov.x1 as i64)
    } else {
        ov.x1
    };
    let idx2 = if ov.x_is_time {
        find_bar_index_by_time(bars, ov.x2 as i64)
    } else {
        ov.x2
    };
    let x1 = geom.plot_x + engine.time_scale.index_to_x(idx1, bar_count, geom.plot_width);
    let x2 = geom.plot_x + engine.time_scale.index_to_x(idx2, bar_count, geom.plot_width);
    let y1 = scale.price_to_y(ov.y1, pane.top, pane.height);
    let y2 = scale.price_to_y(ov.y2, pane.top, pane.height);
    let color = parse_hex_color(&ov.color, palette.accent);
    frame.stroke(
        &Path::line(Point::new(x1, y1), Point::new(x2, y2)),
        make_stroke(color, ov.width.max(1.0), ov.style),
    );
}

fn find_bar_index_by_time(bars: &[Ohlcv], time_ms: i64) -> f64 {
    if bars.is_empty() {
        return 0.0;
    }
    match bars.binary_search_by_key(&time_ms, |b| b.time_ms) {
        Ok(i) => i as f64,
        Err(i) => i.min(bars.len().saturating_sub(1)) as f64,
    }
}

fn draw_price_axes(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    palette: &ChartPalette,
) {
    // Axis panel background
    frame.fill_rectangle(
        Point::new(geom.price_axis_x, 0.0),
        Size::new(geom.price_axis_width, geom.height),
        palette.ground,
    );

    // Inner border separating plot and price axis
    let border_x = match engine.options.price_scale_position {
        PriceScalePosition::Right => geom.price_axis_x,
        PriceScalePosition::Left => geom.price_axis_x + geom.price_axis_width,
    };
    let border_x = geom.pixels.line_x(border_x);
    frame.stroke(
        &Path::line(Point::new(border_x, 0.0), Point::new(border_x, geom.height)),
        Stroke::default().with_color(palette.border).with_width(1.0),
    );

    for pane in geom.shown() {
        let scale = engine
            .price_scales
            .get(&pane.id)
            .cloned()
            .unwrap_or_default();
        let is_main = pane.id == "main";
        let ticks = scale.nice_ticks(pane.height);
        for price in if engine.options.axis_labels { ticks } else { Vec::new() } {
            let y = scale.price_to_y(price, pane.top, pane.height);
            if y < pane.top + 6.0 || y > pane.top + pane.height - 4.0 {
                continue;
            }
            let label = format_scale_price(price, is_main, &scale, &engine.symbol);
            frame.fill_text(Text {
                content: label,
                position: Point::new(geom.price_axis_x + LABEL_X, y),
                color: palette.text_muted,
                size: palette.text_size.into(),
                align_x: Horizontal::Left.into(),
                align_y: Vertical::Center,
                font: crate::TABULAR,
                ..Text::default()
            });
        }

    }
}

/// A line across the plot at `y`, one pixel wide.
fn price_line(frame: &mut Frame, geom: &ChartGeometry, y: f32, color: Color, dash: &'static [f32]) {
    let y = y.round() + 0.5;
    let mut stroke = Stroke::default().with_color(color).with_width(1.0);
    stroke.line_dash = LineDash { segments: dash, offset: 0 };
    frame.stroke(&Path::line(Point::new(geom.plot_x, y), Point::new(geom.plot_x + geom.plot_width, y)), stroke);
}

/// Prices on the axis beside `y`, one under the other, on a plate as wide as the widest.
fn price_plate(frame: &mut Frame, geom: &ChartGeometry, y: f32, lines: &[String], fill: Color, ink: Color, palette: &ChartPalette) {
    let size = palette.text_size;
    let width = lines.iter().map(|l| crate::measure::text_width(l, size)).fold(0.0, f32::max) + 8.0;
    let x = geom.price_axis_x + 1.0;
    let (at, plate) = (Point::new(x, y - 8.0), Size::new(width, 16.0 * lines.len() as f32));
    if palette.halo {
        frame.fill(&Path::rounded_rectangle(at, plate, 4.0.into()), fill);
    } else {
        frame.fill_rectangle(at, plate, fill);
    }
    for (i, line) in lines.iter().enumerate() {
        frame.fill_text(Text {
            content: line.clone(),
            position: Point::new(x + 4.0, y + 16.0 * i as f32),
            color: ink,
            size: size.into(),
            align_y: Vertical::Center,
            font: crate::TABULAR,
            ..Text::default()
        });
    }
}

/// The last price: its line, and its tag on the axis with the time left in the bar under it.
/// Drawn apart, so a tick of the clock redraws only it.
pub fn draw_last_price(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    palette: &ChartPalette,
    clock_ms: Option<i64>,
) {
    let display_bars = engine.display_bars_ref();
    let last = if engine.chart_type == ChartType::Renko {
        display_bars.last()
    } else {
        engine.visible_bars().last()
    };
    let (Some(last), Some(pane), Some(scale)) = (last, geom.pane_by_id("main"), engine.price_scales.get("main")) else {
        return;
    };
    let y = scale.price_to_y(last.close, pane.top, pane.height);
    if y < pane.top || y > pane.top + pane.height {
        return;
    }
    let fill = palette.last_price.unwrap_or(if last.is_bullish() { palette.bull } else { palette.bear });
    if engine.options.show_last_price_line {
        price_line(frame, geom, y, if palette.halo { palette.text_muted } else { fill }, &DASH_DOTTED);
    }
    let mut lines = Vec::new();
    if engine.options.last_price_label {
        lines.push(format_scale_price(last.close, true, scale, &engine.symbol));
    }
    let left = clock_ms
        .filter(|_| engine.options.countdown)
        .map(|now| last.time_ms + zentra_core::timeframe_to_ms(&engine.timeframe) - now)
        .filter(|left| *left > 0);
    if let Some(left) = left {
        // Rounded up, as a clock of whole seconds reads.
        let s = (left + 999) / 1000;
        let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
        lines.push(if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") });
    }
    if !lines.is_empty() {
        price_plate(frame, geom, y, &lines, fill, ink_on(fill), palette);
    }
}

const BID: Color = Color::from_rgb8(0x29, 0x62, 0xff);
const ASK: Color = Color::from_rgb8(0xf2, 0x36, 0x45);

/// The last price as the bid and, `spread` above it, the ask: a dashed line and an axis tag
/// each. The last price's own tag already names the bid.
pub fn draw_bid_ask(frame: &mut Frame, engine: &ChartEngine, geom: &ChartGeometry, palette: &ChartPalette, spread: Option<f64>) {
    let (Some(spread), Some(last), Some(pane), Some(scale)) = (spread, engine.visible_bars().last(), geom.pane_by_id("main"), engine.price_scales.get("main")) else {
        return;
    };
    for (price, color, tag) in [(last.close, BID, !engine.options.last_price_label), (last.close + spread, ASK, true)] {
        let y = scale.price_to_y(price, pane.top, pane.height);
        if y < pane.top || y > pane.top + pane.height {
            continue;
        }
        price_line(frame, geom, y, color, &[6.0, 4.0]);
        if tag && engine.options.axis_labels {
            let text = format_scale_price(price, true, scale, &engine.symbol);
            price_plate(frame, geom, y, &[text], color, Color::WHITE, palette);
        }
    }
}

/// The volume of each bar along the bottom of the main pane.
pub fn draw_volume(frame: &mut Frame, engine: &ChartEngine, geom: &ChartGeometry, palette: &ChartPalette) {
    let bars = engine.display_bars_ref();
    let Some(pane) = geom.pane_by_id("main") else { return };
    if bars.is_empty() || palette.volume_height == 0.0 {
        return;
    }
    let (from, to) = engine.time_scale.visible_range(bars.len(), geom.plot_width);
    let most = bars[from..=to].iter().map(|b| b.volume).fold(0.0, f64::max);
    if most <= 0.0 {
        return;
    }
    let width = (engine.time_scale.bar_spacing as f32 * 0.8).floor().max(1.0);
    for (i, bar) in bars.iter().enumerate().take(to + 1).skip(from) {
        let x = geom.plot_x + engine.time_scale.index_to_x(i as f64, bars.len(), geom.plot_width);
        let (x, width) = geom.pixels.bar(x, width);
        let bottom = pane.top + pane.height;
        let h = bottom - geom.pixels.y(bottom - (bar.volume / most) as f32 * pane.height * palette.volume_height);
        let (left, right) = (x.max(geom.plot_x), (x + width).min(geom.plot_x + geom.plot_width));
        if right > left {
            frame.fill_rectangle(
                Point::new(left, pane.top + pane.height - h),
                Size::new(right - left, h),
                if bar.is_bullish() { palette.volume_up } else { palette.volume_down },
            );
        }
    }
}

fn draw_time_axis(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    display_bars: &[Ohlcv],
    time_ticks: &[TimeTick],
    palette: &ChartPalette,
) {
    // Panel background
    frame.fill_rectangle(
        Point::new(0.0, geom.time_axis_y),
        Size::new(geom.width, geom.time_axis_height),
        palette.ground,
    );

    // Top border
    let border_y = geom.pixels.line_y(geom.time_axis_y);
    frame.stroke(
        &Path::line(
            Point::new(geom.plot_x, border_y),
            Point::new(geom.plot_x + geom.plot_width, border_y),
        ),
        Stroke::default().with_color(palette.border).with_width(1.0),
    );

    let bar_count = display_bars.len();
    if bar_count == 0 || !engine.options.axis_labels {
        return;
    }

    // Measured, as gaps in the market crowd the marks; a date beats the hour beside it.
    let size = palette.text_size;
    let mut placed: Vec<(f32, f32)> = Vec::new();
    for major in [true, false] {
        for tick in time_ticks.iter().filter(|t| t.major == major) {
            let x = geom.plot_x + engine.time_scale.index_to_x(tick.index, bar_count, geom.plot_width);
            if x < geom.plot_x + 20.0 || x > geom.plot_x + geom.plot_width - 20.0 {
                continue;
            }
            let half = crate::measure::text_width(&tick.label, size) / 2.0;
            let (l, r) = (x - half, x + half);
            if placed.iter().any(|p| r + 12.0 > p.0 && l - 12.0 < p.1) {
                continue;
            }
            placed.push((l, r));
            frame.fill_text(Text {
                content: tick.label.clone(),
                position: Point::new(x, geom.time_axis_y + geom.time_axis_height * 0.5),
                color: palette.text_muted,
                size: size.into(),
                align_x: Horizontal::Center.into(),
                align_y: Vertical::Center,
                font: crate::TABULAR,
                ..Text::default()
            });
        }
    }
}

fn axis_ticks(engine: &ChartEngine, geom: &ChartGeometry, bars: &[Ohlcv], target: usize) -> Vec<TimeTick> {
    let at = |x: f32| engine.time_scale.x_to_index(x, bars.len(), geom.plot_width);
    let times = BarTimes { count: bars.len(), span: zentra_core::timeframe_to_ms(&engine.timeframe), at: |i| bars[i].time_ms };
    time_ticks(&times, at(0.0), at(geom.plot_width), target, &engine.options.timezone)
}

/// Draws the dynamic crosshair dashed lines (separate layer below HUD badges).
pub fn draw_overlay_lines_layer(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    crosshair: &CrosshairState,
    palette: &ChartPalette,
) {
    if crosshair.visible
        && engine.options.crosshair_mode != CrosshairMode::Hidden
        && crosshair.x >= geom.plot_x
        && crosshair.x <= geom.plot_x + geom.plot_width
        && crosshair.y >= 0.0
        && crosshair.y <= geom.plot_height
    {
        let segments: &[f32] = match palette.crosshair_style {
            0 => &[],
            2 => &DASH_DOTTED,
            _ => &DASHES,
        };
        let stroke = Stroke {
            line_dash: LineDash { segments, offset: 0 },
            ..Stroke::default().with_color(palette.crosshair.scale_alpha(crate::palette::CROSSHAIR_OPACITY)).with_width(palette.crosshair_width)
        };

        let (x, y) = (geom.pixels.line_x(crosshair.x), crosshair.y.round() + 0.5);
        // Vertical line
        frame.stroke(
            &Path::line(
                Point::new(x, 0.0),
                Point::new(x, geom.plot_height),
            ),
            stroke,
        );

        // Horizontal line
        frame.stroke(
            &Path::line(
                Point::new(geom.plot_x, y),
                Point::new(geom.plot_x + geom.plot_width, y),
            ),
            stroke,
        );
    }
}

/// Draws the dynamic crosshair axis badges and the top-left OHLC line.
pub fn draw_overlay_hud_layer(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    crosshair: &CrosshairState,
    palette: &ChartPalette,
) {
    draw_hud(frame, engine, geom, crosshair, palette, StatusLine::default(), false);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_hud(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    crosshair: &CrosshairState,
    palette: &ChartPalette,
    status: StatusLine,
    titled: bool,
) {
    let display_bars = engine.display_bars_ref();

    if crosshair.visible
        && engine.options.crosshair_mode != CrosshairMode::Hidden
        && crosshair.x >= geom.plot_x
        && crosshair.x <= geom.plot_x + geom.plot_width
        && crosshair.y >= 0.0
        && crosshair.y <= geom.plot_height
    {
        let scale = engine.price_scales.get(&crosshair.pane_id).cloned().unwrap_or_default();
        let tags = AxisTags { engine, geom, palette, scale };
        if let Some(price) = crosshair.price {
            let content = format_scale_price(price, crosshair.pane_id == "main", &tags.scale, &engine.symbol);
            tags.chip(frame, content, CROSSHAIR_LABEL, 8.0, |_| Point::new(geom.price_axis_x + 1.0, crosshair.y - 8.0));
        }
        if let Some(time_ms) = crosshair.time_ms {
            tags.time(frame, f64::from(crosshair.x), time_ms, CROSSHAIR_LABEL);
        }
    }

    if status.prices || status.change {
        draw_figures(frame, engine, geom, display_bars, crosshair, palette, status, titled);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_figures(
    frame: &mut Frame,
    engine: &ChartEngine,
    geom: &ChartGeometry,
    display_bars: &[Ohlcv],
    crosshair: &CrosshairState,
    palette: &ChartPalette,
    status: StatusLine,
    titled: bool,
) {
    let idx = if crosshair.visible {
        crosshair
            .bar_index
            .filter(|&i| i < display_bars.len())
            .or_else(|| display_bars.len().checked_sub(1))
    } else {
        display_bars.len().checked_sub(1)
    };

    let Some(bar_idx) = idx else {
        return;
    };
    let Some(bar) = display_bars.get(bar_idx) else {
        return;
    };

    let base_x = geom.plot_x + 10.0;
    let sym = &engine.symbol;
    // The bar under the pointer, after the gear button of the rail's corner.
    if crosshair.visible {
        let digits = sym.price_precision.min(8) as usize;
        let change = bar.close - bar.open;
        let ink = palette.readable(if change >= 0.0 { palette.bull } else { palette.bear });
        // A chart with its title above has the market's mark in that row.
        let (mut x, y) = (base_x + if status.market && !titled { 23.0 } else { 0.0 }, if titled { 39.5 } else { 45.0 });
        let mut put = |content: String, color: Color| {
            // shortcut: an average digit width places the next part; measure the text if a
            // font with other widths is used.
            let width: f32 = content.chars().map(|c| if c.is_ascii_digit() { 7.75 } else if c.is_ascii_uppercase() { 8.5 } else if c == '.' { 3.4 } else { 4.0 }).sum();
            frame.fill_text(Text {
                content,
                position: Point::new(x, y),
                color,
                size: 12.0.into(),
                align_y: Vertical::Center,
                font: crate::TABULAR,
                ..Text::default()
            });
            x += width + 4.0;
        };
        for (label, price) in [("O", bar.open), ("H", bar.high), ("L", bar.low), ("C", bar.close)].into_iter().filter(|_| status.prices) {
            put(label.to_string(), palette.text_muted);
            put(format!("{price:.digits$}"), ink);
        }
        let percent = if bar.open == 0.0 { 0.0 } else { change / bar.open * 100.0 };
        if status.change {
            put(format!("{change:+.digits$} ({percent:+.2}%)"), ink);
        }
    }
}
