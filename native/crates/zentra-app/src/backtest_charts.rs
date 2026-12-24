//! The canvases of the finished backtest. Each drawing is kept until its data, size or theme
//! changes; only the hover layer is drawn anew.

use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};

use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{self, Action, Cache, Canvas, Event, Frame, Geometry, LineDash, Path, Stroke, Text};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};
use zentra_algo::compare::Point as Sample;
use zentra_algo::report::{PnlBin, PnlMarkers, TradeDetailRow};
use zentra_chart::{ChartPalette, with_alpha};
use zentra_journal::format as fmt;
use zentra_journal::pages::Activity;
use zentra_journal::time::{self, Zone};

use super::{ResultMsg, signed_pct};
use crate::i18n::msg;
use zentra_algo::reconcile::Direction;

/// A drawing over borrowed data.
pub trait Plot {
    /// Changes when what `paint` draws changes; size is watched by the cache itself.
    fn key(&self) -> u64;
    fn paint(&self, frame: &mut Frame);
    fn hover(&self, _frame: &mut Frame, _at: Point) {}
    fn click(&self, _at: Point, _size: Size) -> Option<ResultMsg> {
        None
    }
}

struct Plotted<T>(T);

#[derive(Default)]
struct State {
    cache: Cache,
    key: Cell<u64>,
    inside: bool,
}

impl<T: Plot> canvas::Program<ResultMsg> for Plotted<T> {
    type State = State;

    fn update(&self, state: &mut State, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<ResultMsg>> {
        if let (Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)), Some(at)) = (event, cursor.position_in(bounds)) {
            return self.0.click(at, bounds.size()).map(|m| Action::publish(m).and_capture());
        }
        let now = cursor.is_over(bounds);
        let was = std::mem::replace(&mut state.inside, now);
        (matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft)) && (now || was)).then(Action::request_redraw)
    }

    fn draw(&self, state: &State, renderer: &Renderer, _: &Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let key = self.0.key();
        if state.key.replace(key) != key {
            state.cache.clear();
        }
        let mut layers = vec![state.cache.draw(renderer, bounds.size(), |frame| self.0.paint(frame))];
        if let Some(at) = cursor.position_in(bounds) {
            let mut frame = Frame::new(renderer, bounds.size());
            self.0.hover(&mut frame, at);
            layers.push(frame.into_geometry());
        }
        layers
    }
}

pub fn plot<'a>(what: impl Plot + 'a, height: impl Into<Length>) -> Element<'a, ResultMsg> {
    Canvas::new(Plotted(what)).width(Length::Fill).height(height).into()
}

/// A cache key of the data's identity and the theme.
pub fn key(of: impl Hash, p: ChartPalette) -> u64 {
    let mut hasher = DefaultHasher::new();
    of.hash(&mut hasher);
    for c in [p.bg, p.text_muted, p.accent, p.up_text, p.down_text] {
        c.into_rgba8().hash(&mut hasher);
    }
    hasher.finish()
}

pub fn label(frame: &mut Frame, content: impl Into<String>, at: Point, size: f32, color: Color, align: Horizontal) {
    frame.fill_text(Text {
        content: content.into(),
        position: at,
        size: size.into(),
        color,
        font: zentra_chart::TABULAR,
        align_x: align.into(),
        align_y: Vertical::Center,
        shaping: iced::widget::text::Shaping::Advanced,
        ..Text::default()
    });
}

/// A hover box of lines near `at`, kept inside the canvas.
pub fn bubble(frame: &mut Frame, lines: &[(String, Color)], at: Point, p: ChartPalette) {
    let size = frame.size();
    let width = lines.iter().map(|l| crate::icons::controls::text_width(&l.0, 12.0)).fold(0.0, f32::max) + 18.0;
    let height = lines.len() as f32 * 17.0 + 10.0;
    let mut x = at.x + 12.0;
    if x + width > size.width {
        x = (at.x - width - 12.0).max(0.0);
    }
    let y = (at.y + 12.0).min(size.height - height).max(0.0);
    let box_ = Path::rounded_rectangle(Point::new(x, y), Size::new(width, height), 6.0.into());
    frame.fill(&box_, p.elevated);
    frame.stroke(&box_, Stroke::default().with_color(p.border));
    for (i, (line, color)) in lines.iter().enumerate() {
        label(frame, line.clone(), Point::new(x + 9.0, y + 13.5 + i as f32 * 17.0), 12.0, *color, Horizontal::Left);
    }
}

pub fn line(frame: &mut Frame, a: Point, b: Point, color: Color, width: f32, dash: &[f32]) {
    frame.stroke(&Path::line(a, b), Stroke { line_dash: LineDash { segments: dash, offset: 0 }, ..Stroke::default().with_color(color).with_width(width) });
}

pub fn polyline(points: &[Point]) -> Path {
    Path::new(|b| {
        for (i, point) in points.iter().enumerate() {
            if i == 0 { b.move_to(*point) } else { b.line_to(*point) }
        }
    })
}

/// Many points on one pixel column draw as their extremes.
pub fn thin(at: Vec<Point>, width: f32) -> Vec<Point> {
    if at.len() <= 2 * width.max(1.0) as usize {
        return at;
    }
    let mut out = Vec::with_capacity(4 * width as usize);
    for column in at.chunk_by(|a, b| a.x as i32 == b.x as i32) {
        let low = column.iter().copied().enumerate().min_by(|a, b| a.1.y.total_cmp(&b.1.y));
        let high = column.iter().copied().enumerate().max_by(|a, b| a.1.y.total_cmp(&b.1.y));
        if let (Some(a), Some(b)) = (low, high) {
            out.push(if a.0 < b.0 { a.1 } else { b.1 });
            out.push(if a.0 < b.0 { b.1 } else { a.1 });
        }
    }
    out
}

/// Round values inside `lo` to `hi`, about `count` of them.
pub fn nice_ticks(lo: f64, hi: f64, count: f64) -> Vec<f64> {
    let span = if hi - lo == 0.0 { 1.0 } else { hi - lo };
    let raw = span / count;
    if !(raw > 0.0 && raw.is_finite() && lo.is_finite()) {
        return Vec::new();
    }
    let mag = 10f64.powf(raw.log10().floor());
    let n = raw / mag;
    let step = if n <= 1.0 { 1.0 } else if n <= 2.0 { 2.0 } else if n <= 5.0 { 5.0 } else { 10.0 } * mag;
    let mut out = Vec::new();
    let mut v = (lo / step).ceil() * step;
    while v <= hi + step * 1e-6 && out.len() < 64 {
        out.push(v + 0.0);
        v += step;
    }
    out
}

pub fn compact(v: f64) -> String {
    let short = |v: f64, unit: &str| format!("{}{unit}", format!("{v:.1}").trim_end_matches(".0"));
    let abs = v.abs();
    if abs >= 1e6 {
        short(v / 1e6, "M")
    } else if abs >= 1e3 {
        short(v / 1e3, "k")
    } else {
        format!("{}", v.round() as i64)
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn month_name(month: i64) -> &'static str {
    MONTHS[(month - 1).rem_euclid(12) as usize]
}

/// `Sep 23`
pub fn day_of(t: f64, zone: Zone) -> String {
    let (_, m, d) = time::civil_from_days(time::local_day(t as i64, zone));
    format!("{} {d}", month_name(m))
}

/// `Sep 23, 26`
pub fn date_of(t: f64, zone: Zone) -> String {
    let (y, ..) = time::civil_from_days(time::local_day(t as i64, zone));
    format!("{}, {:02}", day_of(t, zone), y % 100)
}

fn empty(frame: &mut Frame, content: &str, p: ChartPalette) {
    let size = frame.size();
    label(frame, content, Point::new(size.width / 2.0, size.height / 2.0), 12.0, p.text_muted, Horizontal::Center);
}

fn tone(v: f64, p: ChartPalette) -> Color {
    if v > 0.0 { p.up_text } else if v < 0.0 { p.down_text } else { p.text_muted }
}

// ---- equity over drawdown ----

pub struct Equity<'a> {
    pub id: u64,
    pub equity: &'a [Sample],
    pub drawdown: &'a [Sample],
    pub zone: Zone,
    pub p: ChartPalette,
}

/// Plot areas of the curve: the time axis, the P&L pane and the drawdown pane.
struct Panes {
    left: f32,
    width: f32,
    top: (f32, f32),
    low: (f32, f32),
    min: f64,
    max: f64,
    deepest: f64,
}

impl Equity<'_> {
    fn panes(&self, size: Size) -> Panes {
        let plots = (size.height - 32.0).max(40.0);
        let (mut min, mut max) = self.equity.iter().fold((0.0f64, 0.0f64), |(a, b), s| (a.min(s.y), b.max(s.y)));
        let room = (max - min).max(10.0) * 0.06;
        min -= room;
        max += room;
        let deepest = self.drawdown.iter().fold(0.0f64, |m, s| m.min(s.y));
        Panes {
            left: 10.0,
            width: (size.width - 74.0).max(10.0),
            top: (8.0, plots * 0.75 - 8.0),
            low: (8.0 + plots * 0.75 + 8.0, plots * 0.25 - 8.0),
            min,
            max,
            deepest,
        }
    }

    fn x(&self, g: &Panes, i: usize) -> f32 {
        match self.equity.len() {
            0 | 1 => g.left + g.width / 2.0,
            n => g.left + i as f32 / (n - 1) as f32 * g.width,
        }
    }

    fn y(g: &Panes, v: f64) -> f32 {
        g.top.0 + g.top.1 - ((v - g.min) / (g.max - g.min)) as f32 * g.top.1
    }
}

impl Plot for Equity<'_> {
    fn key(&self) -> u64 {
        key((1, self.id), self.p)
    }

    fn paint(&self, frame: &mut Frame) {
        let p = self.p;
        let size = frame.size();
        let n = self.equity.len();
        if n == 0 {
            return empty(frame, msg("bt.res.no_data", "No data in range"), p);
        }
        let g = self.panes(size);
        let right = g.left + g.width;
        for v in nice_ticks(g.min, g.max, f64::from((g.top.1 / 45.0).floor().clamp(2.0, 5.0))) {
            let y = Self::y(&g, v).round() + 0.5;
            line(frame, Point::new(g.left, y), Point::new(right, y), if v == 0.0 { p.border } else { p.grid }, 1.0, &[]);
            label(frame, compact(v), Point::new(right + 10.0, y), 12.0, p.text_muted, Horizontal::Left);
        }
        let low_y = g.low.0.round() + 0.5;
        line(frame, Point::new(g.left, low_y), Point::new(right, low_y), p.border, 1.0, &[]);
        label(frame, msg("bt.res.dd", "DD"), Point::new(right + 10.0, low_y), 12.0, p.text_muted, Horizontal::Left);
        if g.deepest < 0.0 && g.low.1 > 18.0 {
            label(frame, compact(g.deepest), Point::new(right + 10.0, g.low.0 + g.low.1 - 1.0), 12.0, p.text_muted, Horizontal::Left);
        }
        let fall = thin(
            self.drawdown
                .iter()
                .enumerate()
                .map(|(i, s)| Point::new(self.x(&g, i), g.low.0 + if g.deepest < 0.0 { (s.y / g.deepest) as f32 * g.low.1 } else { 0.0 }))
                .collect(),
            g.width,
        );
        if !fall.is_empty() {
            let area = Path::new(|b| {
                b.move_to(Point::new(self.x(&g, 0), g.low.0));
                fall.iter().for_each(|point| b.line_to(*point));
                b.line_to(Point::new(self.x(&g, self.drawdown.len() - 1), g.low.0));
                b.close();
            });
            frame.fill(&area, with_alpha(p.down_text, 0.22));
            frame.stroke(&polyline(&fall), Stroke::default().with_color(p.down_text));
        }
        let curve = thin(self.equity.iter().enumerate().map(|(i, s)| Point::new(self.x(&g, i), Self::y(&g, s.y))).collect(), g.width);
        frame.stroke(&polyline(&curve), Stroke::default().with_color(p.accent).with_width(1.6));
        let dates = ((g.width / 90.0).floor().clamp(2.0, 7.0) as usize).min(n);
        for t in 0..dates {
            let i = if dates == 1 { 0 } else { (t as f64 / (dates - 1) as f64 * (n - 1) as f64).round() as usize };
            let align = if dates == 1 || (t > 0 && t + 1 < dates) { Horizontal::Center } else if t == 0 { Horizontal::Left } else { Horizontal::Right };
            label(frame, day_of(self.equity[i].x, self.zone), Point::new(self.x(&g, i), size.height - 9.0), 12.0, p.text_muted, align);
        }
    }

    fn hover(&self, frame: &mut Frame, at: Point) {
        let n = self.equity.len();
        if n == 0 {
            return;
        }
        let p = self.p;
        let g = self.panes(frame.size());
        let i = (((at.x - g.left) / g.width).clamp(0.0, 1.0) * (n - 1) as f32).round() as usize;
        let (net, x) = (self.equity[i], self.x(&g, i));
        let fall = self.drawdown.get(i).map_or(0.0, |s| s.y);
        line(frame, Point::new(x, g.top.0), Point::new(x, g.low.0 + g.low.1), p.text_muted, 1.0, &[3.0, 3.0]);
        frame.fill(&Path::circle(Point::new(x, Self::y(&g, net.y)), 3.5), p.accent);
        let (h, m) = time::local_clock(net.x as i64, self.zone);
        bubble(
            frame,
            &[
                (format!("{} {h:02}:{m:02}", date_of(net.x, self.zone)), p.text_muted),
                (format!("{} {}", msg("bt.res.net", "Net"), fmt::signed(net.y)), tone(net.y, p)),
                (format!("{} {}", msg("bt.res.dd", "DD"), fmt::signed(fall)), tone(fall, p)),
            ],
            at,
            p,
        );
    }
}

// ---- signed bars ----

pub struct Bar {
    pub label: String,
    pub value: f64,
    pub trades: u32,
}

pub struct Bars {
    pub key: u64,
    pub items: Vec<Bar>,
    pub p: ChartPalette,
}

fn trades_text(n: u32) -> String {
    let one = if n == 1 { msg("bt.res.one_trade", "{n} trade") } else { msg("bt.res.n_trades", "{n} trades") };
    one.replace("{n}", &fmt::format_price(f64::from(n), 0))
}

impl Plot for Bars {
    fn key(&self) -> u64 {
        self.key
    }

    fn paint(&self, frame: &mut Frame) {
        let p = self.p;
        let size = frame.size();
        if self.items.is_empty() {
            return empty(frame, msg("bt.res.no_trades", "No closed trades"), p);
        }
        let (mut min, mut max) = self.items.iter().fold((0.0f64, 0.0f64), |(a, b), d| (a.min(d.value), b.max(d.value)));
        if max == 0.0 && min == 0.0 {
            max = 100.0;
        }
        let room = ((max - min) * 0.12).max(10.0);
        max += room;
        min = if min < 0.0 { min - room } else { 0.0 };
        let (left, top, width, height) = (42.0, 10.0, (size.width - 52.0).max(10.0), (size.height - 32.0).max(10.0));
        let y = |v: f64| top + height - ((v - min) / (max - min)) as f32 * height;
        for i in 0..=3 {
            let v = min + (max - min) * f64::from(i) / 3.0;
            line(frame, Point::new(left, y(v)), Point::new(left + width, y(v)), p.grid, 1.0, &[]);
            label(frame, compact(v), Point::new(left - 6.0, y(v)), 10.5, p.text_muted, Horizontal::Right);
        }
        let slot = width / self.items.len() as f32;
        let bar = (slot * 0.56).clamp(3.0, 28.0).min(slot.max(1.0));
        let every = (self.items.len() as f32 / (width / 54.0).floor().max(3.0)).ceil().max(1.0) as usize;
        for (i, d) in self.items.iter().enumerate() {
            let centre = left + slot * (i as f32 + 0.5);
            let tall = (y(d.value) - y(0.0)).abs().max(if d.value == 0.0 { 1.0 } else { 2.0 });
            frame.fill_rectangle(Point::new(centre - bar / 2.0, y(d.value).min(y(0.0))), Size::new(bar, tall), if d.value >= 0.0 { p.up_text } else { p.down_text });
            if self.items.len() <= 7 || i % every == 0 {
                label(frame, d.label.clone(), Point::new(centre, size.height - 9.0), 10.5, p.text_muted, Horizontal::Center);
            }
        }
    }

    fn hover(&self, frame: &mut Frame, at: Point) {
        let width = (frame.size().width - 52.0).max(10.0);
        let i = ((at.x - 42.0) / width * self.items.len() as f32).floor();
        let Some(d) = (i >= 0.0).then(|| self.items.get(i as usize)).flatten() else { return };
        let p = self.p;
        bubble(frame, &[(d.label.clone(), p.text_muted), (fmt::signed(d.value), tone(d.value, p)), (trades_text(d.trades), p.text_muted)], at, p);
    }
}

// ---- P&L histogram ----

pub struct Histogram<'a> {
    pub id: u64,
    pub bins: &'a [PnlBin],
    pub markers: &'a PnlMarkers,
    pub p: ChartPalette,
}

impl Plot for Histogram<'_> {
    fn key(&self) -> u64 {
        key((2, self.id), self.p)
    }

    fn paint(&self, frame: &mut Frame) {
        let p = self.p;
        let size = frame.size();
        let (Some(first), Some(last)) = (self.bins.first(), self.bins.last()) else { return empty(frame, msg("bt.res.no_trades", "No closed trades"), p) };
        let (left, top, width, height) = (32.0, 10.0, (size.width - 42.0).max(10.0), (size.height - 34.0).max(10.0));
        let most = f64::from(self.bins.iter().map(|b| b.count).max().unwrap_or(0).max(1)) * 1.15;
        let y = |v: f64| top + height - (v / most) as f32 * height;
        for i in 0..=3 {
            let v = most * f64::from(i) / 3.0;
            line(frame, Point::new(left, y(v)), Point::new(left + width, y(v)), p.grid, 1.0, &[]);
            label(frame, format!("{}", v.round()), Point::new(left - 6.0, y(v)), 10.5, p.text_muted, Horizontal::Right);
        }
        let span = if last.max > first.min { last.max - first.min } else { 1.0 };
        let x = |v: f64| left + ((v - first.min) / span) as f32 * width;
        let mut mark = |v: Option<f64>, color: Color, dash: &[f32]| {
            if let Some(at) = v.map(x).filter(|at| (left..=left + width).contains(at)) {
                line(frame, Point::new(at, top), Point::new(at, top + height), color, 1.2, dash);
            }
        };
        mark(Some(0.0), p.text_muted, &[4.0, 4.0]);
        mark(self.markers.avg_loss, p.down_text, &[3.0, 3.0]);
        mark(self.markers.avg_win, p.up_text, &[3.0, 3.0]);
        mark(self.markers.avg_trade, p.bright, &[3.0, 3.0]);
        let slot = width / self.bins.len() as f32;
        let bar = (slot * 0.62).clamp(4.0, 24.0);
        let every = (self.bins.len() as f32 / (width / 58.0).floor().max(3.0)).ceil().max(1.0) as usize;
        for (i, b) in self.bins.iter().enumerate() {
            let centre = left + slot * (i as f32 + 0.5);
            if b.count > 0 {
                let at = y(f64::from(b.count));
                frame.fill_rectangle(Point::new(centre - bar / 2.0, at), Size::new(bar, top + height - at), if b.neg { p.down_text } else { p.up_text });
            }
            if i % every == 0 {
                label(frame, compact(b.min), Point::new(centre, size.height - 9.0), 10.5, p.text_muted, Horizontal::Center);
            }
        }
    }

    fn hover(&self, frame: &mut Frame, at: Point) {
        let width = (frame.size().width - 42.0).max(10.0);
        let i = ((at.x - 32.0) / width * self.bins.len() as f32).floor();
        let Some(b) = (i >= 0.0).then(|| self.bins.get(i as usize)).flatten() else { return };
        let p = self.p;
        let range = format!("{} – {}", fmt::signed(b.min), fmt::signed(b.max));
        bubble(frame, &[(range, p.text_muted), (trades_text(b.count), if b.neg { p.down_text } else { p.up_text })], at, p);
    }
}

// ---- win rate ----

pub struct Donut {
    pub wins: usize,
    pub losses: usize,
    pub breakeven: usize,
    pub p: ChartPalette,
}

impl Plot for Donut {
    fn key(&self) -> u64 {
        key((3, self.wins, self.losses, self.breakeven), self.p)
    }

    fn paint(&self, frame: &mut Frame) {
        let p = self.p;
        let size = frame.size();
        let centre = frame.center();
        let total = self.wins + self.losses + self.breakeven;
        let radius = (size.width.min(size.height) / 2.0 - 14.0).max(18.0);
        let width = (radius * 0.25).clamp(10.0, 18.0);
        let ring = |frame: &mut Frame, from: f32, to: f32, color: Color| {
            let arc = Path::new(|b| {
                b.arc(canvas::path::Arc { center: centre, radius, start_angle: iced::Radians(from), end_angle: iced::Radians(to) });
            });
            frame.stroke(&arc, Stroke::default().with_color(color).with_width(width));
        };
        let turn = std::f32::consts::TAU;
        let mut from = -turn / 4.0;
        if total == 0 {
            ring(frame, 0.0, turn, p.border);
        }
        for (count, color) in [(self.wins, p.up_text), (self.losses, p.down_text), (self.breakeven, p.text_muted)] {
            if count > 0 {
                let to = from + count as f32 / total as f32 * turn;
                ring(frame, from, to, color);
                from = to;
            }
        }
        let rate = if total == 0 { "—".into() } else { format!("{}%", (self.wins as f64 / total as f64 * 100.0).round()) };
        frame.fill_text(canvas::Text {
            content: rate,
            position: Point::new(centre.x, centre.y - 5.0),
            color: p.bright,
            size: 20.0.into(),
            font: crate::icons::controls::semibold(),
            align_x: Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
        label(frame, msg("bt.res.win_rate_caps", "WIN RATE"), Point::new(centre.x, centre.y + 13.0), 10.0, p.text_muted, Horizontal::Center);
    }
}

// ---- duration against P&L ----

/// shortcut: at most this many dots are drawn (every n-th trade); a heat map if that hides too much.
pub const MAX_DOTS: usize = 3000;

pub struct Scatter<'a> {
    pub id: u64,
    pub trades: &'a [TradeDetailRow],
    pub p: ChartPalette,
}

struct Scale {
    width: f32,
    height: f32,
    bars: f64,
    most: f64,
}

impl Scale {
    fn x(&self, bars: f64) -> f32 {
        46.0 + (bars / self.bars) as f32 * self.width
    }
    fn y(&self, v: f64) -> f32 {
        12.0 + self.height - ((v + self.most) / (2.0 * self.most)) as f32 * self.height
    }
}

impl Scatter<'_> {
    fn scale(&self, size: Size) -> Scale {
        let bars = self.trades.iter().map(|t| t.bars).max().unwrap_or(0).max(5);
        let most = self.trades.iter().fold(10.0f64, |m, t| m.max(t.net.abs()));
        Scale { width: (size.width - 62.0).max(10.0), height: (size.height - 38.0).max(10.0), bars: f64::from(bars) * 1.05, most: most * 1.15 }
    }

    fn shown(&self) -> impl Iterator<Item = &TradeDetailRow> {
        self.trades.iter().step_by(self.trades.len().div_ceil(MAX_DOTS).max(1))
    }
}

impl Plot for Scatter<'_> {
    fn key(&self) -> u64 {
        key((4, self.id), self.p)
    }

    fn paint(&self, frame: &mut Frame) {
        let p = self.p;
        let size = frame.size();
        if self.trades.is_empty() {
            return empty(frame, msg("bt.res.no_trades", "No closed trades"), p);
        }
        let s = self.scale(size);
        for i in 0..=4 {
            let v = -s.most + s.most * f64::from(i) / 2.0;
            line(frame, Point::new(46.0, s.y(v)), Point::new(46.0 + s.width, s.y(v)), p.grid, 1.0, &[]);
            label(frame, compact(v), Point::new(40.0, s.y(v)), 10.5, p.text_muted, Horizontal::Right);
        }
        for i in 0..=5 {
            let b = (s.bars * f64::from(i) / 5.0).round();
            label(frame, format!("{b}"), Point::new(s.x(b), size.height - 9.0), 10.5, p.text_muted, Horizontal::Center);
        }
        let n = self.trades.len() as f64;
        if n >= 2.0 {
            let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
            for t in self.trades {
                let x = f64::from(t.bars);
                (sx, sy, sxx, sxy) = (sx + x, sy + t.net, sxx + x * x, sxy + x * t.net);
            }
            let denom = n * sxx - sx * sx;
            if denom.abs() > 1e-9 {
                let slope = (n * sxy - sx * sy) / denom;
                let intercept = (sy - slope * sx) / n;
                let at = |x: f64, v: f64| Point::new(s.x(x), s.y(v.clamp(-s.most, s.most)));
                line(frame, at(0.0, intercept), at(s.bars, intercept + slope * s.bars), p.text_muted, 1.3, &[5.0, 5.0]);
            }
        }
        for t in self.shown() {
            frame.fill(&Path::circle(Point::new(s.x(f64::from(t.bars)), s.y(t.net)), 3.5), if t.net >= 0.0 { p.up_text } else { p.down_text });
        }
    }

    fn hover(&self, frame: &mut Frame, at: Point) {
        let s = self.scale(frame.size());
        let away = |t: &TradeDetailRow| at.distance(Point::new(s.x(f64::from(t.bars)), s.y(t.net)));
        let Some(t) = self.shown().min_by(|a, b| away(a).total_cmp(&away(b))).filter(|t| away(t) < 14.0) else { return };
        let p = self.p;
        let side = if t.side == Direction::Long { msg("bt.res.long", "Long") } else { msg("bt.res.short", "Short") };
        let held = msg("bt.res.n_bars", "{n} bars").replace("{n}", &t.bars.to_string());
        bubble(frame, &[(format!("#{} · {side}", t.num), p.bright), (format!("P&L {}", fmt::signed(t.net)), tone(t.net, p)), (held, p.text_muted)], at, p);
    }
}

// ---- trading calendar ----

pub struct Calendar<'a> {
    pub key: u64,
    pub activity: &'a Activity,
    pub counts: bool,
    pub p: ChartPalette,
}

impl Calendar<'_> {
    fn cell(&self, size: Size) -> f32 {
        ((size.width - 36.0) / self.activity.weeks.max(1) as f32).clamp(6.0, 25.0)
    }

    fn color(&self, trades: u32, net: f64, level: u8, most: f64) -> Color {
        let p = self.p;
        if trades == 0 {
            return with_alpha(p.text, 0.08);
        }
        if self.counts {
            return with_alpha(p.accent, [0.3, 0.55, 0.78, 1.0][usize::from(level.clamp(1, 4)) - 1]);
        }
        let ratio = if most > 0.0 { net.abs() / most } else { 0.0 };
        let alpha = if ratio < 0.33 { 0.38 } else if ratio < 0.67 { 0.68 } else { 1.0 };
        with_alpha(if net >= 0.0 { p.up_text } else { p.down_text }, alpha)
    }
}

pub const CALENDAR_TOP: f32 = 24.0;

impl Plot for Calendar<'_> {
    fn key(&self) -> u64 {
        self.key
    }

    fn paint(&self, frame: &mut Frame) {
        let p = self.p;
        let side = self.cell(frame.size());
        for m in &self.activity.months {
            let name = if m.label == "Sept" { "Sep" } else { m.label };
            label(frame, name, Point::new(36.0 + m.col as f32 * side, 8.0), 11.0, p.text_muted, Horizontal::Left);
        }
        for (row, name) in [(0, msg("bt.res.mon", "Mon")), (2, msg("bt.res.wed", "Wed")), (4, msg("bt.res.fri", "Fri"))] {
            label(frame, name, Point::new(0.0, CALENDAR_TOP + row as f32 * side + side / 2.0), 11.0, p.text_muted, Horizontal::Left);
        }
        let most = self.activity.cells.iter().fold(0.0f64, |m, c| m.max(c.net.abs()));
        for c in &self.activity.cells {
            let at = Point::new(36.0 + c.col as f32 * side, CALENDAR_TOP + c.row as f32 * side);
            frame.fill(&Path::rounded_rectangle(at, Size::new(side - 3.0, side - 3.0), 2.0.into()), self.color(c.trades, c.net, c.level, most));
        }
    }

    fn hover(&self, frame: &mut Frame, at: Point) {
        let side = self.cell(frame.size());
        let col = ((at.x - 36.0) / side).floor();
        let row = ((at.y - CALENDAR_TOP) / side).floor();
        if col < 0.0 || !(0.0..7.0).contains(&row) {
            return;
        }
        let Some(c) = self.activity.cells.iter().find(|c| c.col == col as usize && c.row == row as usize) else { return };
        let p = self.p;
        let what = if c.trades == 0 {
            (msg("bt.res.day_no_trades", "No trades").to_string(), p.text)
        } else {
            (format!("{} · {}", trades_text(c.trades), fmt::signed(c.net)), tone(c.net, p))
        };
        bubble(frame, &[(fmt::short_day(&c.day), p.text_muted), what], at, p);
    }
}

// ---- strategies compared ----

pub struct Series {
    pub name: String,
    pub color: Color,
    pub dashed: bool,
    pub xs: Vec<f64>,
    /// In percent of the capital.
    pub ys: Vec<f64>,
}

pub struct Lines {
    pub key: u64,
    pub series: std::sync::Arc<Vec<Series>>,
    pub split: Option<f64>,
    pub zone: Zone,
    pub p: ChartPalette,
}

impl Lines {
    fn range(&self) -> Option<(f64, f64, f64, f64)> {
        let xs = || self.series.iter().flat_map(|s| s.xs.first().into_iter().chain(s.xs.last()));
        let x0 = xs().copied().reduce(f64::min)?;
        let x1 = xs().copied().reduce(f64::max)?;
        let (lo, hi) = self.series.iter().flat_map(|s| &s.ys).fold((0.0f64, 0.0f64), |(a, b), &y| (a.min(y), b.max(y)));
        let pad = if hi - lo == 0.0 { 1.0 } else { hi - lo } * 0.06;
        Some((x0, x1, if lo < 0.0 { lo - pad } else { lo }, hi + pad))
    }
}

/// `+5%`
fn tick_pct(v: f64) -> String {
    format!("{}{}%", if v > 0.0 { "+" } else if v < 0.0 { "−" } else { "" }, (v.abs() * 100.0).round() / 100.0)
}

impl Plot for Lines {
    fn key(&self) -> u64 {
        self.key
    }

    fn paint(&self, frame: &mut Frame) {
        let p = self.p;
        let size = frame.size();
        let Some((x0, x1, y0, y1)) = self.range() else { return };
        let (width, height) = ((size.width - 40.0).max(10.0), size.height - 22.0);
        let fx = |x: f64| 40.0 + if x1 > x0 { ((x - x0) / (x1 - x0)) as f32 * width } else { 0.0 };
        let fy = |y: f64| ((y1 - y) / (y1 - y0)) as f32 * height;
        let split = self.split.filter(|&s| s > x0 && s < x1);
        if let Some(split) = split {
            frame.fill_rectangle(Point::new(fx(split), 0.0), Size::new(40.0 + width - fx(split), height), with_alpha(p.text, 0.05));
            line(frame, Point::new(fx(split), 0.0), Point::new(fx(split), height), p.strong, 1.0, &[4.0, 3.0]);
            label(frame, msg("bt.res.out_of_sample_caps", "OUT OF SAMPLE"), Point::new(fx(split) + 6.0, 9.0), 11.0, p.text_muted, Horizontal::Left);
        }
        for t in nice_ticks(y0, y1, 4.0) {
            line(frame, Point::new(40.0, fy(t)), Point::new(40.0 + width, fy(t)), if t == 0.0 { p.strong } else { p.border }, 1.0, &[]);
            label(frame, tick_pct(t), Point::new(34.0, fy(t)), 11.0, p.text_muted, Horizontal::Right);
        }
        for s in self.series.iter() {
            let at = thin(s.xs.iter().zip(&s.ys).map(|(&x, &y)| Point::new(fx(x), fy(y))).collect(), width);
            let dash: &[f32] = if s.dashed { &[6.0, 3.0] } else { &[] };
            frame.stroke(&polyline(&at), Stroke { line_dash: LineDash { segments: dash, offset: 0 }, ..Stroke::default().with_color(s.color).with_width(2.0) });
        }
        for (t, align) in [(Some(x0), Horizontal::Left), (split, Horizontal::Center), (Some(x1), Horizontal::Right)] {
            if let Some(t) = t {
                label(frame, date_of(t, self.zone), Point::new(fx(t), size.height - 10.0), 11.0, p.text_muted, align);
            }
        }
    }

    fn hover(&self, frame: &mut Frame, at: Point) {
        let Some((x0, x1, ..)) = self.range() else { return };
        let p = self.p;
        let width = (frame.size().width - 40.0).max(10.0);
        let share = ((at.x - 40.0) / width).clamp(0.0, 1.0);
        let t = x0 + f64::from(share) * (x1 - x0);
        let x = 40.0 + share * width;
        line(frame, Point::new(x, 0.0), Point::new(x, frame.size().height - 22.0), p.strong, 1.0, &[]);
        let mut rows: Vec<(f64, &str)> = self
            .series
            .iter()
            .map(|s| (s.ys.get(s.xs.partition_point(|&x| x <= t).saturating_sub(1)).copied().unwrap_or(0.0), s.name.as_str()))
            .collect();
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut lines = vec![(date_of(t, self.zone), p.text_muted)];
        lines.extend(rows.into_iter().map(|(v, name)| (format!("{name}  {}", signed_pct(v, 2)), tone(v, p))));
        if self.split.is_some_and(|s| t >= s) {
            lines.push((msg("bt.res.out_of_sample", "Out of sample").into(), p.text_muted));
        }
        bubble(frame, &lines, at, p);
    }
}

/// Bars in groups, one colour a strategy, on a percent scale.
pub struct GroupBar {
    pub value: f64,
    pub color: Color,
    pub hatched: bool,
    pub tip: Vec<(String, Color)>,
}

pub struct Groups {
    pub key: u64,
    pub groups: Vec<(String, Vec<GroupBar>)>,
    pub p: ChartPalette,
}

impl Groups {
    /// Each bar's rectangle, in order.
    fn layout(&self, size: Size) -> (Vec<(Rectangle, &GroupBar)>, f64, f64, f32) {
        let values = || self.groups.iter().flat_map(|g| &g.1).map(|b| b.value);
        let lo = values().fold(0.0f64, f64::min);
        let hi = values().fold(0.0f64, f64::max);
        let span = if hi > lo { hi - lo } else { 1.0 };
        let height = size.height - 22.0;
        let zero = (hi / span) as f32 * height;
        let slot = (size.width - 40.0).max(10.0) / self.groups.len().max(1) as f32;
        let mut out = Vec::new();
        for (i, (_, bars)) in self.groups.iter().enumerate() {
            let each = ((slot - 14.0) / bars.len().max(1) as f32 - 2.0).clamp(3.0, 26.0);
            for (j, bar) in bars.iter().enumerate() {
                let tall = ((bar.value.abs() / span) as f32 * height).max(height * 0.006);
                let at = Point::new(40.0 + i as f32 * slot + j as f32 * (each + 2.0), if bar.value >= 0.0 { zero - tall } else { zero });
                out.push((Rectangle::new(at, Size::new(each, tall)), bar));
            }
        }
        (out, lo, hi, zero)
    }
}

impl Plot for Groups {
    fn key(&self) -> u64 {
        self.key
    }

    fn paint(&self, frame: &mut Frame) {
        let p = self.p;
        let size = frame.size();
        let (bars, lo, hi, zero) = self.layout(size);
        let height = size.height - 22.0;
        for t in nice_ticks(lo, hi, 3.0) {
            let y = ((hi - t) / if hi > lo { hi - lo } else { 1.0 }) as f32 * height;
            label(frame, tick_pct(t), Point::new(34.0, y), 11.0, p.text_muted, Horizontal::Right);
        }
        line(frame, Point::new(40.0, zero), Point::new(size.width, zero), p.strong, 1.0, &[]);
        for (r, bar) in bars {
            frame.fill(&Path::rounded_rectangle(r.position(), r.size(), 3.0.into()), if bar.hatched { with_alpha(bar.color, 0.5) } else { bar.color });
        }
        let slot = (size.width - 40.0).max(10.0) / self.groups.len().max(1) as f32;
        for (i, (name, _)) in self.groups.iter().enumerate() {
            label(frame, crate::icons::controls::fit(name, 11.0, slot), Point::new(40.0 + (i as f32 + 0.5) * slot, size.height - 8.0), 11.0, p.text_muted, Horizontal::Center);
        }
    }

    fn hover(&self, frame: &mut Frame, at: Point) {
        let (bars, ..) = self.layout(frame.size());
        if let Some((_, bar)) = bars.iter().find(|(r, _)| at.x >= r.x && at.x <= r.x + r.width) {
            bubble(frame, &bar.tip, at, self.p);
        }
    }
}

// ---- in sample against out of sample ----

pub struct Dot {
    pub x: f64,
    pub y: f64,
    pub color: Color,
    pub ring: bool,
    pub tip: (usize, usize),
}

pub struct Cloud<'a, F: Fn(usize, usize) -> Vec<(String, Color)>> {
    pub key: u64,
    pub dots: &'a [Dot],
    /// The same pace out of sample as in sample.
    pub pace: f64,
    pub tip: F,
    pub p: ChartPalette,
}

impl<F: Fn(usize, usize) -> Vec<(String, Color)>> Cloud<'_, F> {
    fn range(&self) -> [f64; 4] {
        let pad = |(lo, hi): (f64, f64)| {
            let room = if hi - lo == 0.0 { 1.0 } else { hi - lo } * 0.08;
            (lo - room, hi + room)
        };
        let (x0, x1) = pad(self.dots.iter().fold((0.0, 0.0), |(a, b): (f64, f64), d| (a.min(d.x), b.max(d.x))));
        let (y0, y1) = pad(self.dots.iter().fold((0.0, 0.0), |(a, b): (f64, f64), d| (a.min(d.y), b.max(d.y))));
        [x0, x1, y0, y1]
    }

    fn at(range: [f64; 4], size: Size, x: f64, y: f64) -> Point {
        let [x0, x1, y0, y1] = range;
        Point::new(40.0 + ((x - x0) / (x1 - x0)) as f32 * (size.width - 40.0), ((y1 - y) / (y1 - y0)) as f32 * (size.height - 20.0))
    }
}

impl<F: Fn(usize, usize) -> Vec<(String, Color)>> Plot for Cloud<'_, F> {
    fn key(&self) -> u64 {
        self.key
    }

    fn paint(&self, frame: &mut Frame) {
        let p = self.p;
        let size = frame.size();
        if self.dots.is_empty() {
            return;
        }
        let range = self.range();
        let [x0, x1, y0, y1] = range;
        let at = |x, y| Self::at(range, size, x, y);
        line(frame, at(0.0, y0), at(0.0, y1), p.strong, 1.0, &[]);
        line(frame, at(x0, 0.0), at(x1, 0.0), p.strong, 1.0, &[]);
        let k = self.pace;
        if k.is_finite() && k > 0.0 {
            // Only where it is inside the chart.
            let (from, to) = (x0.max(y0 / k), x1.min(y1 / k));
            line(frame, at(from, from * k), at(to, to * k), p.text_muted, 1.0, &[5.0, 4.0]);
        }
        for d in self.dots {
            let centre = at(d.x, d.y);
            if d.ring {
                frame.stroke(&Path::circle(centre, 5.0), Stroke::default().with_color(p.warning).with_width(1.5));
            }
            frame.fill(&Path::circle(centre, 3.0), with_alpha(d.color, if self.dots.len() > 800 { 0.7 } else { 0.9 }));
        }
        for v in [y0 * 0.9, 0.0, y1 * 0.9] {
            label(frame, signed_pct(v, 1), Point::new(34.0, at(0.0, v).y), 11.0, p.text_muted, Horizontal::Right);
        }
        for v in [x0 * 0.9, 0.0, x1 * 0.9] {
            label(frame, signed_pct(v, 1), Point::new(at(v, 0.0).x, size.height - 8.0), 11.0, p.text_muted, Horizontal::Center);
        }
    }

    fn hover(&self, frame: &mut Frame, at: Point) {
        let range = self.range();
        let size = frame.size();
        let away = |d: &Dot| at.distance(Self::at(range, size, d.x, d.y));
        let Some(d) = self.dots.iter().min_by(|a, b| away(a).total_cmp(&away(b))).filter(|d| away(d) <= 18.0) else { return };
        bubble(frame, &(self.tip)(d.tip.0, d.tip.1), at, self.p);
    }
}
