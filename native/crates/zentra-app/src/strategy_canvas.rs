//! The canvas itself: where every card, dot, wire and button is, how it is drawn, and what the
//! pointer does to it. Positions are canvas units; the view pans and zooms them.

use iced::alignment::Vertical;
use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke, Text};
use iced::{Color, Font, Point, Rectangle, Renderer, Size, Theme, mouse};
use zentra_algo::strategy_links::{CARD_LIMITS, ChartNode, Link, PLOT_LIMITS, Rect, StrategyNode, clear_spot};
use zentra_algo::wire_route::{Port as Side, Pt, midpoint, route_wire};
use zentra_chart::{ChartPalette, TABULAR, fit as fit_text, text_width, weight};

use super::super::{App, Message};
use super::{Drag, LinkState, Overlay, StrategyMsg, bare};
use super::super::i18n::msg;

pub const CHART_W: f64 = 420.0;
pub const PLOT_H: f64 = 220.0;
pub const STRATEGY_W: f64 = 220.0;
const STRATEGY_H: f64 = 110.0;
pub const HEAD: f64 = 42.0;
const CHART_PORT_Y: f64 = 21.0;
const STRATEGY_PORT_Y: f64 = 44.0;
pub const ZOOM: (f64, f64) = (0.25, 2.0);
pub const TOOLBAR: f32 = 48.0;
pub const ORDERS_W: f32 = 320.0;
/// The drawing rail left of the window.

#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Stage,
    /// The body of a node: nothing happens.
    Node,
    ChartHead(String),
    CardHead(String),
    ChartGrip(String),
    CardGrip(String),
    ChartPort(String),
    StrategyPort(String),
    Timeframe(String),
    Preset(String),
    CloseChart(String),
    Gear(String),
    CloseCard(String),
    UpdateCode(String),
    Chip(String),
}

fn chart_w(n: &ChartNode) -> f64 {
    n.w.unwrap_or(CHART_W)
}
fn plot_h(n: &ChartNode) -> f64 {
    n.h.unwrap_or(PLOT_H)
}
fn card_w(s: &StrategyNode) -> f64 {
    s.w.unwrap_or(STRATEGY_W)
}

/// The height of one linked strategy's lines in a chart's footer.
fn foot_block(app: &App, link: &Link) -> f64 {
    let note = app.strategies.running(&link.id).map_or_else(|| link.stopped.is_some(), |r| r.error.is_some());
    57.0 + if note { 18.0 } else { 0.0 }
}

pub fn chart_height(app: &App, n: &ChartNode) -> f64 {
    let links = app.strategies.canvas.links_of_chart(&n.id);
    let foot: f64 = if links.is_empty() { 0.0 } else { 19.0 + links.iter().map(|l| foot_block(app, l)).sum::<f64>() + 13.0 * (links.len() - 1) as f64 };
    HEAD + 1.0 + plot_h(n) + foot
}

/// The runs of a card's strategy whose saved script now has other code.
pub fn stale(app: &App, strategy: &str) -> usize {
    let Some(script) = app.scripts.get(strategy) else { return 0 };
    app.strategies.runner.list().iter().filter(|r| r.strategy.id == strategy && r.strategy.source != script.source).count()
}

pub fn card_height(app: &App, s: &StrategyNode) -> f64 {
    let lines = 1 + usize::from(app.scripts.get(&s.id).is_none()) + usize::from(stale(app, &s.id) > 0);
    (44.0 + 13.0 + 17.0 * lines as f64 + 4.0 * (lines - 1) as f64).max(s.h.unwrap_or(0.0))
}

fn boxes(app: &App) -> Vec<Rect> {
    let c = &app.strategies.canvas;
    let charts = c.charts.iter().map(|n| Rect { x: n.x, y: n.y, w: chart_w(n), h: chart_height(app, n) });
    let cards = c.strategies.iter().map(|s| Rect { x: s.x, y: s.y, w: card_w(s), h: card_height(app, s) });
    charts.chain(cards).collect()
}

/// The canvas's own size on screen.
pub fn stage_size(app: &App) -> Size {
    let window = app.window_size(&app.focus);
    let rail = app.rail_width();
    let room = window.width - rail;
    let mut width = if app.strategies.maximized { room } else { app.panel_width(super::super::RightPanel::Strategies).min(room - 200.0) };
    if app.strategies.orders_shown {
        width -= ORDERS_W;
    }
    let header = if app.strategies.maximized { 0.0 } else { 37.0 };
    Size::new(width.max(100.0), (window.height - 37.0 - TOOLBAR - header).max(100.0))
}

fn screen(app: &App, r: Rect) -> Rectangle {
    let v = app.strategies.canvas.view;
    Rectangle::new(Point::new((r.x * v.zoom + v.x) as f32, (r.y * v.zoom + v.y) as f32), Size::new((r.w * v.zoom) as f32, (r.h * v.zoom) as f32))
}

/// Where the chart of a node is drawn, on the stage.
pub fn plot_rect(app: &App, n: &ChartNode) -> Rectangle {
    screen(app, Rect { x: n.x + 1.0, y: n.y + HEAD + 1.0, w: chart_w(n) - 2.0, h: plot_h(n) - 1.0 })
}

/// The middle of what the canvas shows, or where a new card lands beside it, clear of the rest.
pub fn free_spot(app: &App, card: bool) -> (f64, f64) {
    let size = stage_size(app);
    let v = app.strategies.canvas.view;
    let x = ((f64::from(size.width) / 2.0 - v.x) / v.zoom - CHART_W / 2.0).round();
    let y = ((f64::from(size.height) / 2.0 - v.y) / v.zoom - 100.0).round();
    let taken = boxes(app);
    if card { clear_spot(&taken, x + CHART_W + 80.0, y, STRATEGY_W, STRATEGY_H) } else { clear_spot(&taken, x, y, CHART_W, PLOT_H + 50.0) }
}

pub fn fit(app: &mut App) {
    let all = boxes(app);
    if all.is_empty() {
        return;
    }
    let size = stage_size(app);
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let min_x = all.iter().map(|b| b.x).fold(f64::MAX, f64::min);
    let min_y = all.iter().map(|b| b.y).fold(f64::MAX, f64::min);
    let max_x = all.iter().map(|b| b.x + b.w).fold(f64::MIN, f64::max);
    let max_y = all.iter().map(|b| b.y + b.h).fold(f64::MIN, f64::max);
    let pad = 40.0;
    let zoom = ((width - pad * 2.0) / (max_x - min_x)).min((height - pad * 2.0) / (max_y - min_y)).max(ZOOM.0).min(1.0);
    let v = &mut app.strategies.canvas.view;
    v.zoom = zoom;
    v.x = (width - (max_x - min_x) * zoom) / 2.0 - min_x * zoom;
    v.y = (height - (max_y - min_y) * zoom) / 2.0 - min_y * zoom;
}

/// Zooms keeping the canvas point under `at` where it is.
pub fn zoom_at(app: &mut App, next: f64, at: Point) {
    let v = &mut app.strategies.canvas.view;
    let zoom = next.clamp(ZOOM.0, ZOOM.1);
    let (x, y) = (f64::from(at.x), f64::from(at.y));
    v.x = x - (x - v.x) / v.zoom * zoom;
    v.y = y - (y - v.y) / v.zoom * zoom;
    v.zoom = zoom;
}

/// A link's two port centres: the sides that face each other.
fn ends(app: &App, link: &Link) -> Option<(Pt, Pt, Side)> {
    let c = &app.strategies.canvas;
    let n = c.charts.iter().find(|x| x.id == link.chart_id)?;
    let s = c.strategies.iter().find(|x| x.id == link.strategy_id)?;
    let right = s.x + card_w(s) / 2.0 >= n.x + chart_w(n);
    let a = Pt { x: n.x + chart_w(n), y: n.y + CHART_PORT_Y };
    let b = Pt { x: if right { s.x } else { s.x + card_w(s) }, y: s.y + STRATEGY_PORT_Y };
    Some((a, b, if right { Side::Left } else { Side::Right }))
}

/// Every wire's corners (straight across when no way round exists) and the middle for its chip.
fn wires(app: &App) -> Vec<(&Link, Vec<Pt>, Pt)> {
    let obstacles = boxes(app);
    app.strategies
        .canvas
        .links
        .iter()
        .filter_map(|link| {
            let (a, b, side) = ends(app, link)?;
            let route = route_wire(a, Side::Right, b, side, &obstacles).unwrap_or_else(|| vec![a, b]);
            let mid = midpoint(&route);
            Some((link, route, mid))
        })
        .collect()
}

pub fn state_label(s: LinkState) -> &'static str {
    match s {
        LinkState::Live => msg("strategy.state.live", "Live"),
        LinkState::Paused => msg("strategy.state.paused", "Paused"),
        LinkState::Stopped => msg("strategy.state.stopped", "Stopped"),
    }
}

/// The pieces of a chart's head, in canvas units.
struct Head {
    tf: Rect,
    preset: Rect,
    close: Rect,
}

fn head(n: &ChartNode) -> Head {
    let title = f64::from(text_width(bare(&n.symbol), 13.0)) * 1.04;
    let tf = Rect { x: n.x + 13.0 + title + 6.0, y: n.y + 9.0, w: f64::from(text_width(&tf_label(&n.timeframe), 12.0)) + 18.0, h: 24.0 };
    let preset = Rect { x: tf.x + tf.w + 6.0, y: n.y + 9.0, w: f64::from(text_width(&preset_label(n), 12.0)) + 18.0, h: 24.0 };
    Head { tf, preset, close: Rect { x: n.x + chart_w(n) - 33.0, y: n.y + 8.0, w: 26.0, h: 26.0 } }
}

pub fn tf_label(tf: &str) -> String {
    zentra_core::format_timeframe_label(tf)
}

fn preset_label(n: &ChartNode) -> String {
    match &n.preset {
        Some(name) => msg("strategy.preset_named", "Preset: {name}").replace("{name}", name),
        None => msg("strategy.preset", "Preset").into(),
    }
}

fn card_buttons(s: &StrategyNode) -> (Rect, Rect) {
    let close = Rect { x: s.x + card_w(s) - 33.0, y: s.y + 10.0, w: 26.0, h: 26.0 };
    (Rect { x: close.x - 32.0, ..close }, close)
}

fn dot(x: f64, y: f64) -> Rect {
    Rect { x: x - 8.0, y: y - 8.0, w: 16.0, h: 16.0 }
}

/// Everything the pointer can touch, the topmost last.
pub fn hits(app: &App) -> Vec<(Rectangle, Hit)> {
    let c = &app.strategies.canvas;
    let mut out: Vec<(Rect, Hit)> = Vec::new();
    for n in &c.charts {
        let h = head(n);
        let id = n.id.clone();
        let height = chart_height(app, n);
        out.push((Rect { x: n.x, y: n.y, w: chart_w(n), h: height }, Hit::Node));
        out.push((Rect { x: n.x, y: n.y, w: chart_w(n), h: HEAD }, Hit::ChartHead(id.clone())));
        out.push((h.tf, Hit::Timeframe(id.clone())));
        out.push((h.preset, Hit::Preset(id.clone())));
        out.push((h.close, Hit::CloseChart(id.clone())));
        out.push((Rect { x: n.x + chart_w(n) - 16.0, y: n.y + height - 16.0, w: 16.0, h: 16.0 }, Hit::ChartGrip(id.clone())));
        out.push((dot(n.x + chart_w(n), n.y + CHART_PORT_Y), Hit::ChartPort(id)));
    }
    for s in &c.strategies {
        let id = s.id.clone();
        let height = card_height(app, s);
        let (gear, close) = card_buttons(s);
        out.push((Rect { x: s.x, y: s.y, w: card_w(s), h: height }, Hit::Node));
        out.push((Rect { x: s.x, y: s.y, w: card_w(s), h: 40.0 }, Hit::CardHead(id.clone())));
        if c.links.iter().any(|l| l.strategy_id == s.id) {
            out.push((gear, Hit::Gear(id.clone())));
        }
        out.push((close, Hit::CloseCard(id.clone())));
        if stale(app, &id) > 0 {
            out.push((Rect { x: s.x + 14.0, y: s.y + height - 30.0, w: card_w(s) - 28.0, h: 18.0 }, Hit::UpdateCode(id.clone())));
        }
        out.push((Rect { x: s.x + card_w(s) - 16.0, y: s.y + height - 16.0, w: 16.0, h: 16.0 }, Hit::CardGrip(id.clone())));
        out.push((dot(s.x, s.y + STRATEGY_PORT_Y), Hit::StrategyPort(id.clone())));
        out.push((dot(s.x + card_w(s), s.y + STRATEGY_PORT_Y), Hit::StrategyPort(id)));
    }
    for (link, _, mid) in wires(app) {
        let w = f64::from(text_width(state_label(app.link_state(link)), 12.0)) + 18.0;
        out.push((Rect { x: mid.x - w / 2.0, y: mid.y - 11.0, w, h: 22.0 }, Hit::Chip(link.id.clone())));
    }
    out.into_iter().map(|(r, h)| (screen(app, r), h)).collect()
}

pub fn hit(app: &App, at: Point) -> Hit {
    hits(app).into_iter().rev().find(|(r, _)| r.contains(at)).map_or(Hit::Stage, |h| h.1)
}

pub fn press(app: &mut App, at: Point) {
    if app.strategies.overlay.take().is_some() {
        return;
    }
    let what = hit(app, at);
    let c = &app.strategies.canvas;
    let chart = |id: &str| c.charts.iter().find(|n| n.id == id);
    let card = |id: &str| c.strategies.iter().find(|s| s.id == id);
    let start = match &what {
        Hit::Stage => Some((c.view.x, c.view.y)),
        Hit::ChartHead(id) => chart(id).map(|n| (n.x, n.y)),
        Hit::CardHead(id) => card(id).map(|s| (s.x, s.y)),
        Hit::ChartGrip(id) => chart(id).map(|n| (chart_w(n), plot_h(n))),
        Hit::CardGrip(id) => card(id).map(|s| (card_w(s), card_height(app, s))),
        Hit::ChartPort(_) | Hit::StrategyPort(_) => Some((0.0, 0.0)),
        _ => None,
    };
    if let Some(start) = start {
        app.strategies.drag = Some(Drag { what, from: at, at, start });
        return;
    }
    match what {
        Hit::Timeframe(id) => app.strategies.overlay = Some(Overlay::Timeframes(id, at)),
        Hit::Preset(id) => app.strategies.overlay = Some(Overlay::Presets(id, at)),
        Hit::CloseChart(id) => app.ask_remove(true, &id),
        Hit::CloseCard(id) => app.ask_remove(false, &id),
        Hit::UpdateCode(id) => app.update_code(&id),
        Hit::Chip(id) => app.strategies.overlay = Some(Overlay::LinkMenu(id, at)),
        Hit::Gear(id) => {
            let links: Vec<(String, String)> = c.links.iter().filter(|l| l.strategy_id == id).map(|l| (l.chart_id.clone(), l.id.clone())).collect();
            match links.as_slice() {
                [(chart, link)] => app.open_link(&id, chart, Some(link.clone())),
                _ => app.strategies.overlay = Some(Overlay::Gear(id, at)),
            }
        }
        _ => {}
    }
}

pub fn right(app: &mut App, at: Point) {
    if let Hit::Chip(id) = hit(app, at) {
        app.strategies.overlay = Some(Overlay::LinkMenu(id, at));
    }
}

pub fn dragged(app: &mut App, at: Point) {
    let Some(drag) = &mut app.strategies.drag else { return };
    drag.at = at;
    let Drag { what, from, start, .. } = drag.clone();
    let c = &mut app.strategies.canvas;
    let (dx, dy) = (f64::from(at.x - from.x), f64::from(at.y - from.y));
    let z = c.view.zoom;
    let moved = ((start.0 + dx / z).round(), (start.1 + dy / z).round());
    let sized = |(min_w, max_w, min_h, max_h): (f64, f64, f64, f64)| (moved.0.clamp(min_w, max_w), moved.1.clamp(min_h, max_h));
    match what {
        Hit::Stage => (c.view.x, c.view.y) = (start.0 + dx, start.1 + dy),
        Hit::ChartHead(id) => {
            if let Some(n) = c.charts.iter_mut().find(|n| n.id == id) {
                (n.x, n.y) = moved;
            }
        }
        Hit::CardHead(id) => {
            if let Some(s) = c.strategies.iter_mut().find(|s| s.id == id) {
                (s.x, s.y) = moved;
            }
        }
        Hit::ChartGrip(id) => {
            if let Some(n) = c.charts.iter_mut().find(|n| n.id == id) {
                let (w, h) = sized(PLOT_LIMITS);
                (n.w, n.h) = (Some(w), Some(h));
            }
        }
        Hit::CardGrip(id) => {
            if let Some(s) = c.strategies.iter_mut().find(|s| s.id == id) {
                let (w, h) = sized(CARD_LIMITS);
                (s.w, s.h) = (Some(w), Some(h));
            }
        }
        _ => {}
    }
}

/// A wire let go on a dot of the other kind asks for the link.
pub fn released(app: &mut App, at: Point) {
    let Some(drag) = app.strategies.drag.take() else { return };
    let pair = match (drag.what, hit(app, at)) {
        (Hit::ChartPort(chart), Hit::StrategyPort(strategy)) | (Hit::StrategyPort(strategy), Hit::ChartPort(chart)) => Some((strategy, chart)),
        _ => None,
    };
    if let Some((strategy, chart)) = pair
        && app.strategies.canvas.can_link(&strategy, &chart)
    {
        app.open_link(&strategy, &chart, None);
    }
}

fn semibold() -> Font {
    weight(TABULAR, iced::font::Weight::Semibold)
}

fn medium() -> Font {
    weight(TABULAR, iced::font::Weight::Medium)
}

pub struct Stage<'a> {
    pub app: &'a App,
    pub p: ChartPalette,
}

fn label(frame: &mut Frame, content: &str, at: Point, size: f32, color: Color, font: Font) {
    frame.fill_text(Text { content: content.into(), position: at, color, size: size.into(), font, align_y: Vertical::Center, ..Text::default() });
}

fn cross(frame: &mut Frame, r: Rectangle, z: f32, color: Color) {
    let (cx, cy, s) = (r.center_x(), r.center_y(), 4.0 * z);
    let stroke = Stroke::default().with_color(color).with_width(1.2);
    frame.stroke(&Path::line(Point::new(cx - s, cy - s), Point::new(cx + s, cy + s)), stroke);
    frame.stroke(&Path::line(Point::new(cx - s, cy + s), Point::new(cx + s, cy - s)), stroke);
}

fn gear(frame: &mut Frame, r: Rectangle, z: f32, color: Color) {
    let c = r.center();
    let stroke = Stroke::default().with_color(color).with_width(1.2);
    frame.stroke(&Path::circle(c, 4.0 * z), stroke);
    for i in 0..8 {
        let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        let at = |r: f32| Point::new(c.x + cos * r * z, c.y + sin * r * z);
        frame.stroke(&Path::line(at(4.0), at(6.5)), stroke);
    }
}

fn boxed(frame: &mut Frame, r: Rectangle, radius: f32, fill: Color, edge: Color) {
    let path = Path::rounded_rectangle(r.position(), r.size(), radius.into());
    frame.fill(&path, fill);
    frame.stroke(&path, Stroke::default().with_color(edge).with_width(1.0));
}

impl Stage<'_> {
    fn wire_color(&self, s: LinkState) -> Color {
        match s {
            LinkState::Live => self.p.accent,
            LinkState::Paused => self.p.text_muted.scale_alpha(0.6),
            LinkState::Stopped => self.p.bear,
        }
    }

    fn draw_wires(&self, f: &mut Frame) {
        let v = self.app.strategies.canvas.view;
        let at = |p: Pt| Point::new((p.x * v.zoom + v.x) as f32, (p.y * v.zoom + v.y) as f32);
        let z = v.zoom as f32;
        for (link, route, _) in wires(self.app) {
            let state = self.app.link_state(link);
            let path = Path::new(|b| {
                b.move_to(at(route[0]));
                for w in route.windows(3) {
                    let (a, c, n) = (at(w[0]), at(w[1]), at(w[2]));
                    let radius = (10.0 * z).min(a.distance(c) / 2.0).min(c.distance(n) / 2.0);
                    b.arc_to(c, n, radius);
                }
                if let Some(&last) = route.last() {
                    b.line_to(at(last));
                }
            });
            let segments: &[f32] = match state {
                LinkState::Live => &[],
                LinkState::Paused => &[6.0, 5.0],
                LinkState::Stopped => &[3.0, 5.0],
            };
            let stroke = Stroke { line_dash: LineDash { segments, offset: 0 }, ..Stroke::default() };
            f.stroke(&path, stroke.with_color(self.wire_color(state)).with_width(1.6 * z));
        }
    }

    fn draw_chart(&self, f: &mut Frame, n: &ChartNode) {
        let (app, p) = (self.app, self.p);
        let z = app.strategies.canvas.view.zoom as f32;
        let at = |x: f64, y: f64| screen(app, Rect { x, y, w: 0.0, h: 0.0 }).position();
        let links = app.strategies.canvas.links_of_chart(&n.id);
        let stopped = links.iter().any(|l| app.link_state(l) == LinkState::Stopped);
        let whole = screen(app, Rect { x: n.x, y: n.y, w: chart_w(n), h: chart_height(app, n) });
        boxed(f, whole, 6.0 * z, p.surface, if stopped { p.bear.scale_alpha(0.55) } else { p.border });
        let rule = |f: &mut Frame, y: f64, x: f64, w: f64| {
            f.fill_rectangle(at(x, y), Size::new((w as f32) * z, 1.0), p.border);
        };
        rule(f, n.y + HEAD, n.x, chart_w(n));
        let h = head(n);
        label(f, bare(&n.symbol), at(n.x + 13.0, n.y + 21.0), 13.0 * z, p.bright, semibold());
        for (r, text) in [(h.tf, tf_label(&n.timeframe)), (h.preset, preset_label(n))] {
            boxed(f, screen(app, r), 6.0 * z, Color::TRANSPARENT, p.border);
            label(f, &text, at(r.x + 9.0, r.y + 12.0), 12.0 * z, p.bright, Font::DEFAULT);
        }
        cross(f, screen(app, h.close), z, p.text_muted);
        label(f, &format!("{} {}", bare(&n.symbol), tf_label(&n.timeframe)), at(n.x + chart_w(n) / 2.0 - 30.0, n.y + HEAD + plot_h(n) / 2.0), 12.0 * z, p.text_muted, Font::DEFAULT);

        let mut y = n.y + HEAD + 1.0 + plot_h(n);
        if links.is_empty() {
            return;
        }
        rule(f, y, n.x, chart_w(n));
        y += 8.0;
        for (i, link) in links.iter().enumerate() {
            if i > 0 {
                rule(f, y + 5.0, n.x + 12.0, chart_w(n) - 24.0);
                y += 13.0;
            }
            let run = app.strategies.running(&link.id);
            label(f, &app.script_name(&link.strategy_id), at(n.x + 13.0, y + 10.0), 13.0 * z, p.bright, semibold());
            y += 23.0;
            let note = match (app.link_state(link), run.and_then(|r| r.error.clone()), &link.stopped) {
                (LinkState::Stopped, _, Some(why)) => Some((format!("{why} {}", msg("strategy.stays_open", "Its position stays open.")), p.bear)),
                (_, Some(error), _) => Some((error, p.warning)),
                _ => None,
            };
            if let Some((note, color)) = note {
                label(f, &fit_text(&note, 12.0, chart_w(n) as f32 - 26.0), at(n.x + 13.0, y + 7.0), 12.0 * z, color, Font::DEFAULT);
                y += 18.0;
            }
            let positions: Vec<_> = app.trading.feed.snapshot.iter().flat_map(|s| &s.positions).filter(|q| q.magic == link.magic).collect();
            let lots: f64 = positions.iter().map(|q| q.volume).sum();
            let pnl: f64 = positions.iter().map(|q| q.profit + q.swap).sum();
            let position = match positions.first() {
                None => msg("strategy.flat", "Flat").to_string(),
                Some(first) => {
                    let side = if first.side == "buy" { msg("strategy.long", "Long") } else { msg("strategy.short", "Short") };
                    let count = if positions.len() > 1 { format!(" ×{}", positions.len()) } else { String::new() };
                    format!("{side} {}{count}", (lots * 100.0).round() / 100.0)
                }
            };
            let since = run.map_or_else(|| "—".to_string(), |r| super::date_label(r.strategy.since));
            let pnl_text = if positions.is_empty() { "—".to_string() } else { super::money(pnl) };
            let pnl_color = if positions.is_empty() { p.text } else if pnl >= 0.0 { p.up_text } else { p.down_text };
            let cells = [
                (msg("strategy.since", "Since"), since, p.text),
                (msg("strategy.magic", "Magic"), link.magic.to_string(), p.text),
                (msg("strategy.position", "Position"), position, p.text),
                (msg("strategy.pnl", "P&L"), pnl_text, pnl_color),
            ];
            let column = (chart_w(n) - 24.0 - 12.0) / 4.0;
            for (k, (name, value, color)) in cells.into_iter().enumerate() {
                let x = n.x + 13.0 + k as f64 * (column + 4.0);
                label(f, name, at(x, y + 7.0), 11.0 * z, p.text_muted, Font::DEFAULT);
                label(f, &value, at(x, y + 25.0), 13.0 * z, color, Font::DEFAULT);
            }
            y += 34.0;
        }
    }

    fn draw_card(&self, f: &mut Frame, s: &StrategyNode) {
        let (app, p) = (self.app, self.p);
        let z = app.strategies.canvas.view.zoom as f32;
        let at = |x: f64, y: f64| screen(app, Rect { x, y, w: 0.0, h: 0.0 }).position();
        let whole = screen(app, Rect { x: s.x, y: s.y, w: card_w(s), h: card_height(app, s) });
        boxed(f, whole, 6.0 * z, p.surface, p.border);
        let links: Vec<&Link> = app.strategies.canvas.links.iter().filter(|l| l.strategy_id == s.id).collect();
        let room = card_w(s) as f32 - 84.0;
        label(f, &fit_text(&app.script_name(&s.id), 13.0, room), at(s.x + 13.0, s.y + 24.0), 13.0 * z, p.bright, semibold());
        let (gear_at, close) = card_buttons(s);
        if !links.is_empty() {
            gear(f, screen(app, gear_at), z, p.text_muted);
        }
        cross(f, screen(app, close), z, p.text_muted);
        let mut y = s.y + 52.0;
        let mut line = |f: &mut Frame, text: &str, color: Color| {
            label(f, text, at(s.x + 15.0, y), 12.0 * z, color, Font::DEFAULT);
            y += 21.0;
        };
        if app.scripts.get(&s.id).is_none() {
            line(f, msg("strategy.script_deleted", "The script was deleted. Its runs keep their code."), p.text_muted);
        }
        if links.is_empty() {
            line(f, msg("strategy.not_linked", "Not linked: drag a dot to a chart"), p.text_muted);
        } else {
            let live = links.iter().filter(|l| app.strategies.running(&l.id).is_some()).count();
            let charts = if links.len() == 1 { msg("strategy.one_chart", "1 chart · {live} live") } else { msg("strategy.charts", "{count} charts · {live} live") };
            line(f, &charts.replace("{count}", &links.len().to_string()).replace("{live}", &live.to_string()), p.text_muted);
        }
        let stale = stale(app, &s.id);
        if stale > 0 {
            let text = msg("strategy.code_changed", "Code changed · update {count} live");
            line(f, &text.replace("{count}", &stale.to_string()), p.accent);
        }
    }

    fn draw_dots(&self, f: &mut Frame) {
        let (app, p) = (self.app, self.p);
        let c = &app.strategies.canvas;
        let z = c.view.zoom as f32;
        let mut dot = |x: f64, y: f64, linked: bool, ready: bool| {
            let at = screen(app, Rect { x, y, w: 0.0, h: 0.0 }).position();
            f.fill(&Path::circle(at, 7.5 * z), p.strong);
            f.fill(&Path::circle(at, 6.5 * z), p.surface);
            f.fill(&Path::circle(at, 4.5 * z), if linked { p.accent } else { p.bg });
            if ready {
                f.stroke(&Path::circle(at, 8.0 * z), Stroke::default().with_color(p.accent).with_width(2.0));
            }
        };
        let wire = app.strategies.drag.as_ref().map(|d| &d.what);
        for n in &c.charts {
            let ready = matches!(wire, Some(Hit::StrategyPort(s)) if c.can_link(s, &n.id));
            dot(n.x + chart_w(n), n.y + CHART_PORT_Y, c.links.iter().any(|l| l.chart_id == n.id), ready);
        }
        for s in &c.strategies {
            let ready = matches!(wire, Some(Hit::ChartPort(n)) if c.can_link(&s.id, n));
            let linked = c.links.iter().any(|l| l.strategy_id == s.id);
            dot(s.x, s.y + STRATEGY_PORT_Y, linked, ready);
            dot(s.x + card_w(s), s.y + STRATEGY_PORT_Y, linked, ready);
        }
    }
}

#[derive(Default)]
pub struct Pointer {
    held: bool,
}

impl canvas::Program<Message> for Stage<'_> {
    type State = Pointer;

    fn update(&self, state: &mut Pointer, event: &canvas::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let send = |m: StrategyMsg| Some(canvas::Action::publish(Message::Strategy(m)).and_capture());
        let canvas::Event::Mouse(event) = event else { return None };
        let inside = cursor.position_in(bounds);
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                state.held = inside.is_some();
                send(StrategyMsg::Press(inside?))
            }
            mouse::Event::ButtonPressed(mouse::Button::Right) => send(StrategyMsg::Right(inside?)),
            mouse::Event::CursorMoved { .. } if state.held => {
                let at = cursor.position()?;
                send(StrategyMsg::Move(Point::new(at.x - bounds.x, at.y - bounds.y)))
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if state.held => {
                state.held = false;
                let at = cursor.position()?;
                send(StrategyMsg::Release(Point::new(at.x - bounds.x, at.y - bounds.y)))
            }
            mouse::Event::WheelScrolled { delta } => {
                let lines = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 60.0,
                };
                send(StrategyMsg::Wheel(inside?, lines))
            }
            _ => None,
        }
    }

    fn mouse_interaction(&self, state: &Pointer, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let Some(at) = cursor.position_in(bounds) else { return mouse::Interaction::default() };
        match hit(self.app, at) {
            Hit::Stage if state.held => mouse::Interaction::Grabbing,
            Hit::Stage => mouse::Interaction::Grab,
            Hit::ChartHead(_) | Hit::CardHead(_) => mouse::Interaction::Move,
            Hit::ChartGrip(_) | Hit::CardGrip(_) => mouse::Interaction::ResizingDiagonallyDown,
            Hit::ChartPort(_) | Hit::StrategyPort(_) => mouse::Interaction::Crosshair,
            Hit::Node => mouse::Interaction::default(),
            _ => mouse::Interaction::Pointer,
        }
    }

    fn draw(&self, _: &Pointer, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let (app, p) = (self.app, self.p);
        let mut f = Frame::new(renderer, bounds.size());
        f.fill_rectangle(Point::ORIGIN, bounds.size(), p.over(p.bg));
        let v = app.strategies.canvas.view;
        let z = v.zoom as f32;
        let step = 22.0 * z;
        let mut y = (v.y as f32).rem_euclid(step) + step / 2.0 - step;
        while y < bounds.height {
            let mut x = (v.x as f32).rem_euclid(step) + step / 2.0 - step;
            while x < bounds.width {
                f.fill_rectangle(Point::new(x - 0.75, y - 0.75), Size::new(1.5, 1.5), p.border);
                x += step;
            }
            y += step;
        }
        self.draw_wires(&mut f);
        for n in &app.strategies.canvas.charts {
            self.draw_chart(&mut f, n);
        }
        for s in &app.strategies.canvas.strategies {
            self.draw_card(&mut f, s);
        }
        // The corner grips.
        for (r, h) in hits(app) {
            if matches!(h, Hit::ChartGrip(_) | Hit::CardGrip(_)) {
                let corner = Point::new(r.x + r.width - 1.0, r.y + r.height - 1.0);
                for reach in [15.0, 7.5] {
                    let line = Path::line(Point::new(corner.x - reach * z, corner.y), Point::new(corner.x, corner.y - reach * z));
                    f.stroke(&line, Stroke::default().with_color(p.strong).with_width(2.4 * z));
                }
            }
        }
        for (link, _, mid) in wires(app) {
            let state = app.link_state(link);
            let text = state_label(state);
            let w = f64::from(text_width(text, 12.0)) + 18.0;
            let r = screen(app, Rect { x: mid.x - w / 2.0, y: mid.y - 11.0, w, h: 22.0 });
            boxed(&mut f, r, 4.0 * z, p.surface, p.border);
            let color = match state {
                LinkState::Live => p.accent_text,
                LinkState::Stopped => p.bear,
                LinkState::Paused => p.bright,
            };
            label(&mut f, text, Point::new(r.x + 9.0 * z, r.center_y()), 12.0 * z, color, medium());
        }
        self.draw_dots(&mut f);
        if let Some(d) = &app.strategies.drag
            && matches!(d.what, Hit::ChartPort(_) | Hit::StrategyPort(_))
        {
            let stroke = Stroke { line_dash: LineDash { segments: &[7.0, 5.0], offset: 0 }, ..Stroke::default() };
            f.stroke(&Path::line(d.from, d.at), stroke.with_color(p.accent).with_width(1.6));
        }
        if app.strategies.canvas.charts.is_empty() && app.strategies.canvas.strategies.is_empty() {
            let centre = |f: &mut Frame, content: &str, y: f32, size: f32, color: Color, font: Font| {
                f.fill_text(Text { content: content.into(), position: Point::new(bounds.width / 2.0, y), color, size: size.into(), font, align_x: iced::alignment::Horizontal::Center.into(), align_y: Vertical::Center, ..Text::default() });
            };
            let mid = bounds.height / 2.0;
            centre(&mut f, msg("strategy.empty", "Nothing on the canvas yet"), mid - 12.0, 14.5, p.bright, semibold());
            centre(&mut f, msg("strategy.empty_text", "Add a symbol and a strategy, then drag a line between their dots to trade it."), mid + 13.0, 13.7, p.text_muted, Font::DEFAULT);
        }
        vec![f.into_geometry()]
    }
}
