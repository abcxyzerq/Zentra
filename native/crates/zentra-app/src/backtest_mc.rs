//! The simulation page: Monte Carlo settings, the run off the UI thread, its paths and
//! distributions, prop-firm levels and the short animation after a change.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::alignment::Horizontal;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{column, container, row, rule, sensor};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};
use zentra_algo::live_simulation::{LiveBatch, LiveSimulation};
use zentra_algo::monte_carlo::{Bin, Distribution, Method, MonteCarloOptions, MonteCarloResult, Percentiles, SimulatedPath, run_monte_carlo};
use zentra_algo::pool::RunDetail;
use zentra_chart::{ChartPalette, with_alpha};
use zentra_journal::format as fmt;

use super::charts::{self, Plot, bubble, compact, label, line, polyline};
use super::{ResultMsg, ResultsUi, Shown, card, figures, head, page, table, text, toggle};
use crate::icons::button::button;
use crate::icons::controls;
use crate::i18n::msg;

const GROW_MS: f32 = 1600.0;
const BLEND_MS: f32 = 450.0;
const STAGGER: f32 = 0.45;
const RUNS: f64 = 1000.0;
/// A live run's line takes this long to grow across the range.
const LIVE_GROW: Duration = Duration::from_millis(700);
/// Lines arriving together start at most this far apart in total, in milliseconds.
const LIVE_STAGGER_MS: f32 = 350.0;
/// Lines still growing past this many are laid down at once, so a fast sweep never backs up.
const LIVE_MAX_GROWING: usize = 300;
/// Batches arrive faster than frames: the live chart changes at most this often.
const LIVE_FRAME: Duration = Duration::from_millis(33);
const LIVE_FIGURES: Duration = Duration::from_millis(500);
/// Settled lines per cached drawing, so new ones leave the older drawings alone.
const LIVE_CHUNK: usize = 250;
/// shortcut: distinct lines past this are counted, not drawn; raise if the chart looks thin.
const LIVE_MAX_LINES: usize = 3000;
/// A path that breached the loss level continues this much fainter than its grey.
const BREACH_TAIL_ALPHA: f32 = 0.35;

/// What a simulation was run for: the run, the method and the drawdown multiple.
pub type Key = (u64, bool, u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PathStyle {
    #[default]
    Both,
    Paths,
    Bands,
}

#[derive(Debug, Clone)]
pub enum McMsg {
    /// The page came on screen for a run.
    Seen { id: u64, detail: Arc<RunDetail>, capital: f64 },
    Done(Key, Arc<MonteCarloResult>),
    Tick,
    Shuffle(bool),
    Mult(f64),
    MultText(String),
    Pct(bool),
    Prop(bool),
    Level(usize, String),
    Style(PathStyle),
    Pin(Option<usize>),
    OutCumulative(bool),
    DdCumulative(bool),
}

struct Anim {
    started: Instant,
    ms: f32,
    /// Linear, 0 to 1.
    t: f32,
    /// The simulation it moves from; `None` grows the paths from the first trade.
    from: Option<Arc<MonteCarloResult>>,
}

pub struct McState {
    pub shuffle: bool,
    pub mult: f64,
    mult_text: Option<String>,
    pub pct: bool,
    pub prop: bool,
    /// Max loss, target 1, target 2, in percent of the capital.
    pub levels: [f64; 3],
    level_text: [Option<String>; 3],
    pub style: PathStyle,
    pub pinned: Option<usize>,
    out_cumulative: bool,
    dd_cumulative: bool,
    wanted: Option<(u64, Arc<RunDetail>, f64)>,
    pub result: Option<(Key, Arc<MonteCarloResult>)>,
    running: Option<Key>,
    anim: Option<Anim>,
    live: Option<Live>,
}

impl Default for McState {
    fn default() -> Self {
        Self {
            shuffle: false,
            mult: 2.0,
            mult_text: None,
            pct: false,
            prop: false,
            levels: [10.0, 5.0, 10.0],
            level_text: [None, None, None],
            style: PathStyle::Both,
            pinned: None,
            out_cumulative: false,
            dd_cumulative: false,
            wanted: None,
            result: None,
            running: None,
            anim: None,
            live: None,
        }
    }
}

fn positive(s: &str) -> Option<f64> {
    s.trim().parse().ok().filter(|v: &f64| v.is_finite() && *v > 0.0)
}

impl McState {
    fn key(&self, id: u64) -> Key {
        (id, self.shuffle, self.mult.to_bits())
    }

    pub fn update(&mut self, m: McMsg) {
        match m {
            McMsg::Seen { id, detail, capital } => {
                if self.wanted.as_ref().is_none_or(|w| w.0 != id) {
                    self.pinned = None;
                    self.anim = None;
                }
                self.wanted = Some((id, detail, capital));
            }
            McMsg::Done(key, result) => {
                if self.running == Some(key) {
                    self.running = None;
                }
                if self.wanted.as_ref().is_some_and(|w| self.key(w.0) == key) {
                    let from = self.result.take().filter(|(k, r)| k.0 == key.0 && r.trade_count == result.trade_count).map(|r| r.1);
                    let ms = if from.is_some() { BLEND_MS } else { GROW_MS };
                    self.anim = (result.trade_count > 0).then(|| Anim { started: Instant::now(), ms, t: 0.0, from });
                    self.pinned = self.pinned.filter(|&i| i < result.sampled_paths.len());
                    self.result = Some((key, result));
                }
            }
            McMsg::Tick => {
                if let Some(live) = &mut self.live {
                    live.step(Instant::now(), self.mult);
                }
                if let Some(a) = &mut self.anim {
                    a.t = a.started.elapsed().as_secs_f32() * 1000.0 / a.ms;
                    if a.t >= 1.0 {
                        self.anim = None;
                    }
                }
            }
            McMsg::Shuffle(on) => self.shuffle = on,
            McMsg::Mult(v) => {
                self.mult = v;
                self.mult_text = None;
            }
            McMsg::MultText(s) => {
                if let Some(v) = positive(&s) {
                    self.mult = v.max(0.25);
                }
                self.mult_text = Some(s);
            }
            McMsg::Pct(on) => self.pct = on,
            McMsg::Prop(on) => self.prop = on,
            McMsg::Level(i, s) => {
                if let (Some(level), Some(text)) = (self.levels.get_mut(i), self.level_text.get_mut(i)) {
                    if let Some(v) = positive(&s) {
                        *level = v;
                    }
                    *text = Some(s);
                }
            }
            McMsg::Style(style) => self.style = style,
            McMsg::Pin(i) => {
                self.pinned = if i == self.pinned { None } else { i };
                if self.pinned.is_some() && self.style == PathStyle::Bands {
                    self.style = PathStyle::Both;
                }
            }
            McMsg::OutCumulative(on) => self.out_cumulative = on,
            McMsg::DdCumulative(on) => self.dd_cumulative = on,
        }
        let levels = self.money_levels(self.live.as_ref().map_or(0.0, |l| l.capital));
        if let Some(live) = &mut self.live {
            live.widen(levels.into_iter().flat_map(|l| [l.loss, l.target2]));
            if live.multiple != self.mult {
                live.snapshot(Instant::now(), self.mult);
            }
        }
    }

    pub fn take_job(&mut self) -> Option<Box<dyn FnOnce() -> ResultMsg + Send>> {
        let (id, detail, capital) = self.wanted.as_ref().filter(|_| self.live.is_none())?;
        let key = self.key(*id);
        if self.running == Some(key) || self.result.as_ref().is_some_and(|r| r.0 == key) {
            return None;
        }
        let (detail, capital, mult) = (detail.clone(), *capital, self.mult);
        let method = if self.shuffle { Method::Shuffle } else { Method::Resample };
        self.running = Some(key);
        Some(Box::new(move || {
            let trades: Vec<_> = detail.report.analytics.trade_details.iter().map(|t| t.mc()).collect();
            let options = MonteCarloOptions { runs: RUNS, dd_multiplier: mult, ..MonteCarloOptions::new(capital, method) };
            ResultMsg::Mc(McMsg::Done(key, Arc::new(run_monte_carlo(&trades, &options))))
        }))
    }

    pub fn animating(&self) -> bool {
        self.anim.is_some() || self.live.as_ref().is_some_and(Live::busy)
    }

    /// Loss and target levels in money.
    pub fn money_levels(&self, capital: f64) -> Option<Levels> {
        let [loss, target1, target2] = self.levels.map(|v| v / 100.0 * capital);
        self.prop.then_some(Levels { loss: -loss, target1, target2 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    pub loss: f64,
    pub target1: f64,
    pub target2: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outcome {
    /// Where the path ends, in points; part way between two when it breached.
    pub end: f64,
    pub breached: bool,
    pub tier: u8,
}

/// Where a path first reaches the loss level and which targets it met before that.
pub fn prop_outcome(points: &[f64], levels: Option<Levels>) -> Outcome {
    let last = points.len().saturating_sub(1) as f64;
    let mut tier = 0;
    let Some(l) = levels else { return Outcome { end: last, breached: false, tier } };
    for (i, &v) in points.iter().enumerate() {
        if v <= l.loss {
            let prev = if i > 0 { points[i - 1] } else { 0.0 };
            let part = if i > 0 && prev != v { (prev - l.loss) / (prev - v) } else { 1.0 };
            return Outcome { end: if i > 0 { (i - 1) as f64 + part } else { 0.0 }, breached: true, tier };
        }
        if v >= l.target2 {
            tier = 2;
        } else if v >= l.target1 && tier < 1 {
            tier = 1;
        }
    }
    Outcome { end: last, breached: false, tier }
}

/// How far path `index` of `count` has grown at time `grow` (0 to 1).
pub fn path_growth(grow: f32, index: usize, count: usize) -> f32 {
    let delay = if count > 1 { index as f32 / (count - 1) as f32 * STAGGER } else { 0.0 };
    let t = ((grow - delay) / (1.0 - STAGGER)).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(2)
}

fn resample(values: &[f64], n: usize) -> Vec<f64> {
    let m = values.len();
    if m == 0 {
        return vec![0.0; n];
    }
    if m == n {
        return values.to_vec();
    }
    (0..n)
        .map(|i| {
            let at = if n == 1 { 0.0 } else { i as f64 / (n - 1) as f64 * (m - 1) as f64 };
            let lo = at.floor() as usize;
            let hi = (lo + 1).min(m - 1);
            values[lo] + (values[hi] - values[lo]) * (at - lo as f64)
        })
        .collect()
}

pub fn blend_simulation(from: &MonteCarloResult, to: &MonteCarloResult, t: f64) -> MonteCarloResult {
    if t >= 1.0 {
        return to.clone();
    }
    let n = to.trade_count;
    let mix = |a: &[f64], b: &[f64]| -> Vec<f64> { resample(a, n).iter().zip(b).map(|(a, b)| a + (b - a) * t).collect() };
    let (p, q) = (&from.percentiles, &to.percentiles);
    MonteCarloResult {
        actual_curve: mix(&from.actual_curve, &to.actual_curve),
        percentiles: Percentiles { p5: mix(&p.p5, &q.p5), p25: mix(&p.p25, &q.p25), p50: mix(&p.p50, &q.p50), p75: mix(&p.p75, &q.p75), p95: mix(&p.p95, &q.p95) },
        sampled_paths: to
            .sampled_paths
            .iter()
            .enumerate()
            .map(|(i, run)| SimulatedPath { curve: mix(from.sampled_paths.get(i).map_or(&p.p50, |r| &r.curve), &run.curve), ..run.clone() })
            .collect(),
        ..to.clone()
    }
}

pub fn blend_distribution(from: &Distribution, to: &Distribution, t: f64) -> Distribution {
    if t >= 1.0 {
        return to.clone();
    }
    let n = to.bins.len();
    let counts = resample(&from.bins.iter().map(|b| b.count as f64).collect::<Vec<_>>(), n);
    let shares = resample(&from.bins.iter().map(|b| b.cumulative_pct).collect::<Vec<_>>(), n);
    let lerp = |a: f64, b: f64| if from.bins.is_empty() { b } else { a + (b - a) * t };
    Distribution {
        bins: to
            .bins
            .iter()
            .enumerate()
            .map(|(i, b)| Bin {
                count: (counts[i] + (b.count as f64 - counts[i]) * t).round() as usize,
                cumulative_pct: shares[i] + (b.cumulative_pct - shares[i]) * t,
                ..*b
            })
            .collect(),
        p5: lerp(from.p5, to.p5),
        actual: lerp(from.actual, to.actual),
        p95: lerp(from.p95, to.p95),
    }
}

// ---- paths ----

struct Paths {
    key: u64,
    sim: Arc<MonteCarloResult>,
    /// 1 once the paths stand whole.
    grow: f32,
    levels: Option<Levels>,
    style: PathStyle,
    pinned: Option<usize>,
    p: ChartPalette,
}

struct Axes {
    width: f32,
    height: f32,
    n: usize,
    min: f64,
    max: f64,
}

impl Axes {
    fn x(&self, i: f64) -> f32 {
        46.0 + if self.n > 1 { (i / (self.n - 1) as f64) as f32 * self.width } else { self.width / 2.0 }
    }
    fn y(&self, v: f64) -> f32 {
        14.0 + self.height - ((v - self.min) / (self.max - self.min)) as f32 * self.height
    }
    /// The curve up to `end` points, part of a step included.
    fn trace(&self, values: &[f64], end: f64) -> Vec<Point> {
        let last = (end.max(0.0).floor() as usize).min(values.len().saturating_sub(1));
        let mut out: Vec<Point> = values.iter().take(last + 1).enumerate().map(|(i, &v)| Point::new(self.x(i as f64), self.y(v))).collect();
        if end > last as f64 && last + 1 < values.len() {
            out.push(Point::new(self.x(end), self.y(values[last] + (values[last + 1] - values[last]) * (end - last as f64))));
        }
        out
    }
}

impl Paths {
    fn axes(&self, size: Size) -> Axes {
        let (mut min, mut max) = self
            .sim
            .sampled_paths
            .iter()
            .flat_map(|r| &r.curve)
            .chain(&self.sim.actual_curve)
            .fold((0.0f64, 0.0f64), |(a, b), &v| (a.min(v), b.max(v)));
        if let Some(l) = self.levels {
            (min, max) = (min.min(l.loss), max.max(l.target2));
        }
        let span = (max - min).max(50.0);
        Axes { width: (size.width - 60.0).max(10.0), height: (size.height - 38.0).max(10.0), n: self.sim.trade_count, min: min - span * 0.08, max: max + span * 0.08 }
    }

    /// The trade under the pointer and the path nearest to it there.
    fn under(&self, at: Point, size: Size) -> (usize, Option<usize>) {
        let a = self.axes(size);
        let i = (((at.x - 46.0) / a.width).clamp(0.0, 1.0) * (a.n.max(1) - 1) as f32).round() as usize;
        let away = |r: &SimulatedPath| r.curve.get(i).map_or(f32::MAX, |&v| (a.y(v) - at.y).abs());
        let path = (self.style != PathStyle::Bands)
            .then(|| self.sim.sampled_paths.iter().enumerate().min_by(|a, b| away(a.1).total_cmp(&away(b.1))))
            .flatten()
            .filter(|r| away(r.1) < 18.0)
            .map(|r| r.0);
        (i, path)
    }

}

/// The prop levels as dashed lines, each labelled at its right end.
fn level_lines(frame: &mut Frame, a: &Axes, levels: Option<Levels>, p: ChartPalette) {
    let Some(l) = levels else { return };
    let mut below = f32::MAX;
    // From the lowest line up, so each label stays clear of the one under it.
    for (v, color, name) in [
        (l.loss, p.down_text, msg("bt.res.max_loss", "Max loss")),
        (l.target1, p.up_text, msg("bt.res.target1", "Target 1")),
        (l.target2, p.up_text, msg("bt.res.target2", "Target 2")),
    ] {
        let y = a.y(v);
        line(frame, Point::new(46.0, y), Point::new(46.0 + a.width, y), with_alpha(color, 0.75), 1.0, &[5.0, 4.0]);
        below = (y - 7.0).min(below - 12.0);
        label(frame, format!("{name} {}", compact(v)), Point::new(44.0 + a.width, below), 10.0, color, Horizontal::Right);
    }
}

impl Plot for Paths {
fn key(&self) -> u64 {
    self.key
}

fn paint(&self, frame: &mut Frame) {
    let p = self.p;
    let size = frame.size();
    let sim = &self.sim;
    if sim.trade_count == 0 {
        return label(frame, msg("bt.res.no_trades", "No closed trades"), frame.center(), 12.0, p.text_muted, Horizontal::Center);
    }
    let a = self.axes(size);
    for t in 0..=4 {
        let v = a.min + (a.max - a.min) * f64::from(t) / 4.0;
        line(frame, Point::new(46.0, a.y(v)), Point::new(46.0 + a.width, a.y(v)), p.grid, 1.0, &[]);
        label(frame, compact(v), Point::new(40.0, a.y(v)), 10.5, p.text_muted, Horizontal::Right);
    }
    line(frame, Point::new(46.0, a.y(0.0)), Point::new(46.0 + a.width, a.y(0.0)), with_alpha(p.text_muted, 0.28), 1.0, &[2.0, 3.0]);
    let last = (a.n - 1) as f64;
    let lead = f64::from(path_growth(self.grow, 0, 1)) * last;
    if self.style != PathStyle::Paths {
        for (high, low, alpha) in [(&sim.percentiles.p95, &sim.percentiles.p5, 0.06), (&sim.percentiles.p75, &sim.percentiles.p25, 0.12)] {
            let top = a.trace(high, lead);
            let bottom = a.trace(low, lead);
            let area = Path::new(|b| {
                for (i, at) in top.iter().chain(bottom.iter().rev()).enumerate() {
                    if i == 0 { b.move_to(*at) } else { b.line_to(*at) }
                }
                b.close();
            });
            frame.fill(&area, with_alpha(p.text, alpha));
        }
    }
    if self.style != PathStyle::Bands {
        let base = if self.style == PathStyle::Paths { 0.34 } else { 0.2 };
        let alpha = if self.pinned.is_some() { base * 0.45 } else { base };
        for (i, run) in sim.sampled_paths.iter().enumerate() {
            let grown = f64::from(path_growth(self.grow, i, sim.sampled_paths.len()));
            if grown == 0.0 || self.pinned == Some(i) {
                continue;
            }
            let out = prop_outcome(&run.curve, self.levels);
            let (strength, width) = [(1.0, 1.0), (2.0, 1.4), (3.2, 1.9)][usize::from(out.tier.min(2))];
            let color = if out.breached {
                with_alpha(p.text_muted, alpha * 0.9)
            } else {
                with_alpha(if run.final_net >= 0.0 { p.up_text } else { p.down_text }, (alpha * strength).min(1.0))
            };
            let end = grown * last;
            frame.stroke(&polyline(&a.trace(&run.curve, end.min(out.end))), Stroke::default().with_color(color).with_width(if out.breached { 1.0 } else { width }));
            if out.breached {
                frame.stroke(&polyline(&a.trace(&run.curve, end)), Stroke::default().with_color(with_alpha(p.text_muted, alpha * 0.3)));
            }
        }
    }
    level_lines(frame, &a, self.levels, p);
    frame.stroke(
        &polyline(&a.trace(&sim.percentiles.p50, lead)),
        Stroke { line_dash: canvas::LineDash { segments: &[4.0, 4.0], offset: 0 }, ..Stroke::default().with_color(p.accent).with_width(1.4) },
    );
    frame.stroke(&polyline(&a.trace(&sim.actual_curve, lead)), Stroke::default().with_color(p.up_text).with_width(2.1));
    if let Some(run) = self.pinned.and_then(|i| sim.sampled_paths.get(i)) {
        frame.stroke(&polyline(&a.trace(&run.curve, last)), Stroke::default().with_color(p.warning).with_width(2.2));
    }
    let ticks = ((a.width / 65.0) as usize).max(2).min(a.n);
    for t in 0..ticks {
        let i = if ticks == 1 { 0 } else { (t as f64 / (ticks - 1) as f64 * last).round() as usize };
        label(frame, (i + 1).to_string(), Point::new(a.x(i as f64), size.height - 9.0), 10.5, p.text_muted, Horizontal::Center);
    }
}

fn hover(&self, frame: &mut Frame, at: Point) {
    if self.sim.trade_count == 0 {
        return;
    }
    let p = self.p;
    let a = self.axes(frame.size());
    let (i, path) = self.under(at, frame.size());
    let x = a.x(i as f64);
    line(frame, Point::new(x, 14.0), Point::new(x, 14.0 + a.height), p.text_muted, 1.0, &[3.0, 3.0]);
    if let Some(run) = path.and_then(|j| self.sim.sampled_paths.get(j)) {
        frame.stroke(&polyline(&a.trace(&run.curve, a.n as f64)), Stroke::default().with_color(p.bright).with_width(2.0));
    }
    let value = |curve: &[f64]| curve.get(i).copied().unwrap_or(0.0);
    let mut lines = vec![
        (msg("bt.res.trade_n", "Trade #{n}").replace("{n}", &(i + 1).to_string()), p.text_muted),
        (format!("{} {}", msg("bt.res.actual", "Actual"), fmt::signed(value(&self.sim.actual_curve))), p.up_text),
        (format!("{} {}", msg("bt.res.median", "Median"), fmt::signed(value(&self.sim.percentiles.p50))), p.text),
    ];
    match path.or(self.pinned).and_then(|j| self.sim.sampled_paths.get(j)) {
        Some(run) => {
            lines.push((format!("Sim #{} ({} · #{}/{})", run.run_no, tag(&run.tag), run.rank_from_top, run.total_runs), p.accent));
            lines.push((format!("{} · DD −{}", fmt::signed(value(&run.curve)), fmt::money(run.max_dd)), p.text_muted));
        }
        None => lines.push((format!("P5–P95 {} … {}", fmt::signed(value(&self.sim.percentiles.p5)), fmt::signed(value(&self.sim.percentiles.p95))), p.text_muted)),
    }
    bubble(frame, &lines, at, p);
}

fn click(&self, at: Point, size: Size) -> Option<ResultMsg> {
    (self.sim.trade_count > 0).then(|| self.under(at, size).1).flatten().map(|i| ResultMsg::Mc(McMsg::Pin(Some(i))))
}
}

/// The path's place among the runs, in the interface language.
fn tag(tag: &str) -> &str {
    match tag {
        "Best" => msg("bt.res.best", "Best"),
        "Worst" => msg("bt.res.worst", "Worst"),
        other => other,
    }
}

// ---- the sweep in progress ----

/// The live chart's value range once `values` are in: `current` while they fit, otherwise widened
/// with a quarter of the new span to spare, so a growing sweep rescales rarely. Zero always shows.
pub fn live_range(current: Option<(f64, f64)>, values: impl IntoIterator<Item = f64>) -> (f64, f64) {
    let (mut lo, mut hi) = current.unwrap_or((0.0, 0.0));
    let mut fits = current.is_some();
    for v in values {
        if v < lo {
            (lo, fits) = (v, false);
        }
        if v > hi {
            (hi, fits) = (v, false);
        }
    }
    if let (true, Some(current)) = (fits, current) {
        return current;
    }
    let span = (hi - lo).max(50.0);
    (lo.min(0.0) - span * 0.25, hi.max(0.0) + span * 0.25)
}

/// A key for a line's shape and side: runs that trade alike draw the same line once.
pub fn line_key(points: &[f64], up: bool) -> u32 {
    points.iter().fold(if up { 0x811c_9dc5 } else { 0x050c_5d1f }, |h: u32, v| (h ^ (v * 100.0 + 0.5).floor() as i64 as u32).wrapping_mul(16_777_619))
}

/// How many times the distinct lines have doubled past the point where they start fading.
pub fn fade_level(lines: usize) -> u32 {
    if lines <= 250 { 0 } else { (lines as f64 / 250.0).log2().floor() as u32 + 1 }
}

struct LiveLine {
    points: Vec<f64>,
    up: bool,
    /// When it starts to grow.
    at: Instant,
}

struct Live {
    sim: LiveSimulation,
    capital: f64,
    runs: usize,
    lines: Vec<LiveLine>,
    seen: HashSet<u32>,
    /// Lines before this one stand whole.
    settled: usize,
    range: Option<(f64, f64)>,
    frame: u64,
    frame_at: Option<Instant>,
    /// Something arrived since the last frame.
    waiting: bool,
    figures: Option<Arc<MonteCarloResult>>,
    figures_no: u64,
    figures_at: Option<Instant>,
    multiple: f64,
}

impl Live {
    fn new(capital: f64) -> Self {
        Self {
            sim: LiveSimulation::default(),
            capital,
            runs: 0,
            lines: Vec::new(),
            seen: HashSet::new(),
            settled: 0,
            range: None,
            frame: 0,
            frame_at: None,
            waiting: false,
            figures: None,
            figures_no: 0,
            figures_at: None,
            multiple: 0.0,
        }
    }

    fn widen(&mut self, values: impl IntoIterator<Item = f64>) {
        if self.range.is_some() {
            self.range = Some(live_range(self.range, values));
        }
    }

    fn add(&mut self, batch: LiveBatch, levels: Option<Levels>, now: Instant) {
        self.runs += batch.curves.len();
        let fresh: Vec<_> = batch.curves.iter().filter(|c| !c.points.is_empty() && self.seen.insert(line_key(&c.points, c.net >= 0.0))).collect();
        if !fresh.is_empty() {
            let gap = (LIVE_STAGGER_MS / fresh.len() as f32).min(40.0);
            let marks = levels.into_iter().flat_map(|l| [l.loss, l.target2]);
            self.range = Some(live_range(self.range, fresh.iter().flat_map(|c| c.points.iter().copied()).chain(marks)));
            let room = LIVE_MAX_LINES.saturating_sub(self.lines.len());
            for (i, c) in fresh.iter().take(room).enumerate() {
                self.lines.push(LiveLine { points: c.points.clone(), up: c.net >= 0.0, at: now + Duration::from_secs_f32(i as f32 * gap / 1000.0) });
            }
        }
        self.waiting = true;
        self.sim.add(batch);
    }

    /// Moves to a new frame, unless the last one is under 33 ms old.
    fn step(&mut self, now: Instant, multiple: f64) {
        if self.frame_at.is_some_and(|at| now.saturating_duration_since(at) < LIVE_FRAME) {
            return;
        }
        self.frame += 1;
        self.frame_at = Some(now);
        self.waiting = false;
        while self.lines.get(self.settled).is_some_and(|l| now >= l.at + LIVE_GROW) {
            self.settled += 1;
        }
        self.settled = self.settled.max(self.lines.len().saturating_sub(LIVE_MAX_GROWING));
        if self.sim.dirty && self.figures_at.is_none_or(|at| now.saturating_duration_since(at) >= LIVE_FIGURES) {
            self.snapshot(now, multiple);
        }
    }

    fn snapshot(&mut self, now: Instant, multiple: f64) {
        self.figures = Some(Arc::new(self.sim.snapshot(self.capital, multiple)));
        self.figures_no += 1;
        self.figures_at = Some(now);
        self.multiple = multiple;
    }

    fn busy(&self) -> bool {
        self.waiting || self.sim.dirty || self.settled < self.lines.len()
    }
}

/// Lines of one colour and width.
type Group = ((Color, f32), Vec<Vec<Point>>);

struct LiveChart<'a> {
    live: &'a Live,
    levels: Option<Levels>,
    p: ChartPalette,
}

/// The grid, one drawing per chunk of settled lines, and the moving lines over them.
#[derive(Default)]
struct LiveCache(RefCell<Vec<(u64, canvas::Cache)>>);

impl LiveChart<'_> {
    fn axes(&self, size: Size, (min, max): (f64, f64)) -> Axes {
        let n = self.live.lines.first().map_or(0, |l| l.points.len());
        Axes { width: (size.width - 60.0).max(10.0), height: (size.height - 38.0).max(10.0), n, min, max }
    }

    /// How strong a settled line is; many laid over each other would saturate into a band.
    fn alpha(&self) -> f32 {
        let dark = self.p.bg.r + self.p.bg.g + self.p.bg.b < 1.5;
        ((if dark { 0.16 } else { 0.2 }) * 0.75f32.powi(fade_level(self.live.lines.len()) as i32)).max(0.035)
    }

    /// Colour and width of a line that stands whole.
    fn face(&self, out: &Outcome, up: bool) -> (Color, f32) {
        let base = self.alpha();
        if out.breached {
            return (with_alpha(self.p.text_muted, base * 0.9), 1.0);
        }
        let (strength, width) = [(1.0, 1.0), (2.0, 1.4), (3.2, 1.9)][usize::from(out.tier.min(2))];
        (with_alpha(if up { self.p.up_text } else { self.p.down_text }, (base * strength).min(1.0)), width)
    }

    fn grid(&self, frame: &mut Frame, a: &Axes) {
        let p = self.p;
        for t in 0..=4 {
            let v = a.min + (a.max - a.min) * f64::from(t) / 4.0;
            line(frame, Point::new(46.0, a.y(v)), Point::new(46.0 + a.width, a.y(v)), p.grid, 1.0, &[]);
            label(frame, compact(v), Point::new(40.0, a.y(v)), 10.5, p.text_muted, Horizontal::Right);
        }
        line(frame, Point::new(46.0, a.y(0.0)), Point::new(46.0 + a.width, a.y(0.0)), with_alpha(p.text_muted, 0.28), 1.0, &[2.0, 3.0]);
    }

    fn settled(&self, frame: &mut Frame, a: &Axes, lines: &[LiveLine]) {
        let outs: Vec<Outcome> = lines.iter().map(|l| prop_outcome(&l.points, self.levels)).collect();
        // One path per colour: breached tails, breached, then each side and tier.
        let mut groups: Vec<Group> = Vec::new();
        let mut put = |face: (Color, f32), points: Vec<Point>| match groups.iter_mut().find(|g| g.0 == face) {
            Some(g) => g.1.push(points),
            None => groups.push((face, vec![points])),
        };
        for (l, out) in lines.iter().zip(&outs) {
            if out.breached {
                put((with_alpha(self.p.text_muted, self.alpha() * 0.9 * BREACH_TAIL_ALPHA), 1.0), a.trace(&l.points, l.points.len() as f64));
            }
            put(self.face(out, l.up), a.trace(&l.points, out.end));
        }
        for ((color, width), traces) in groups {
            let path = Path::new(|b| {
                for trace in &traces {
                    for (i, at) in trace.iter().enumerate() {
                        if i == 0 { b.move_to(*at) } else { b.line_to(*at) }
                    }
                }
            });
            frame.stroke(&path, Stroke::default().with_color(color).with_width(width));
        }
    }

    fn moving(&self, frame: &mut Frame, a: &Axes) {
        let p = self.p;
        let Some(now) = self.live.frame_at else { return };
        for l in &self.live.lines[self.live.settled..] {
            let t = now.saturating_duration_since(l.at).as_secs_f32() / LIVE_GROW.as_secs_f32();
            if t <= 0.0 {
                continue;
            }
            let t = t.min(1.0);
            let e = 1.0 - (1.0 - t) * (1.0 - t);
            let out = prop_outcome(&l.points, self.levels);
            let (mut color, width) = self.face(&out, l.up);
            if !out.breached {
                color = with_alpha(if l.up { p.up_text } else { p.down_text }, 0.7 - (0.7 - self.alpha()) * e);
            }
            let end = (f64::from(e) * (l.points.len() - 1) as f64).min(out.end);
            frame.stroke(&polyline(&a.trace(&l.points, end)), Stroke::default().with_color(color).with_width(width));
        }
        level_lines(frame, a, self.levels, p);
        let y = frame.height() - 9.0;
        label(frame, msg("bt.res.live_start", "Start"), Point::new(46.0, y), 10.5, p.text_muted, Horizontal::Left);
        label(frame, msg("bt.res.live_end", "End"), Point::new(46.0 + a.width, y), 10.5, p.text_muted, Horizontal::Right);
        let runs = msg("bt.res.live_runs", "{n} runs").replace("{n}", &fmt::format_price(self.live.runs as f64, 0));
        label(frame, runs, Point::new(46.0 + a.width / 2.0, y), 10.5, p.text_muted, Horizontal::Center);
    }
}

impl canvas::Program<ResultMsg> for LiveChart<'_> {
    type State = LiveCache;

    fn draw(&self, state: &LiveCache, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let size = bounds.size();
        let live = self.live;
        let Some(range) = live.range else {
            let mut frame = Frame::new(renderer, size);
            let center = frame.center();
            label(&mut frame, msg("bt.res.gathering", "Gathering runs…"), center, 12.0, self.p.text_muted, Horizontal::Center);
            return vec![frame.into_geometry()];
        };
        let a = self.axes(size, range);
        let chunks = live.lines[..live.settled].chunks(LIVE_CHUNK);
        let levels = self.levels.map(|l| (l.loss.to_bits(), l.target1.to_bits(), l.target2.to_bits()));
        let look = (range.0.to_bits(), range.1.to_bits(), levels, fade_level(live.lines.len()));
        let key = |part: usize, extra: u64| charts::key((part, extra, look), self.p);
        let mut caches = state.0.borrow_mut();
        caches.resize_with(chunks.len() + 2, Default::default);
        let mut layer = |slot: usize, key: u64, paint: &dyn Fn(&mut Frame)| {
            let (old, cache) = &mut caches[slot];
            if *old != key {
                cache.clear();
                *old = key;
            }
            cache.draw(renderer, size, |frame| paint(frame))
        };
        let mut out = vec![layer(0, key(0, 0), &|f| self.grid(f, &a))];
        for (i, lines) in chunks.enumerate() {
            out.push(layer(i + 1, key(i + 1, lines.len() as u64), &|f| self.settled(f, &a, lines)));
        }
        let over = out.len();
        out.push(layer(over, key(usize::MAX, live.frame), &|f| self.moving(f, &a)));
        out
    }
}

// ---- distributions ----

struct Dist {
    key: u64,
    series: Distribution,
    cumulative: bool,
    drawdown: bool,
    /// Amounts in percent of this capital.
    of: Option<f64>,
    p: ChartPalette,
}

impl Dist {
    fn amount(&self, v: f64) -> String {
        self.of.map_or_else(|| compact(v), |capital| format!("{:.1}%", v / capital.max(1.0) * 100.0))
    }
}

impl Plot for Dist {
    fn key(&self) -> u64 {
        self.key
    }

    fn paint(&self, frame: &mut Frame) {
        let p = self.p;
        let size = frame.size();
        let bins = &self.series.bins;
        let (Some(first), Some(last)) = (bins.first(), bins.last()) else {
            return label(frame, msg("bt.res.no_trades", "No closed trades"), frame.center(), 12.0, p.text_muted, Horizontal::Center);
        };
        let (left, top, width, height) = (36.0, 18.0, (size.width - 46.0).max(10.0), (size.height - 42.0).max(10.0));
        let most = if self.cumulative { 100.0 } else { bins.iter().map(|b| b.count).max().unwrap_or(0).max(1) as f64 * 1.15 };
        let y = |v: f64| top + height - (v / most) as f32 * height;
        for i in 0..=2 {
            let v = most * f64::from(i) / 2.0;
            line(frame, Point::new(left, y(v)), Point::new(left + width, y(v)), p.grid, 1.0, &[]);
            let unit = if self.cumulative { "%" } else { "" };
            label(frame, format!("{}{unit}", v.round()), Point::new(left - 5.0, y(v)), 10.0, p.text_muted, Horizontal::Right);
        }
        let slot = width / bins.len() as f32;
        let span = if last.max > first.min { last.max - first.min } else { 1.0 };
        for (i, b) in bins.iter().enumerate() {
            let at = y(if self.cumulative { b.cumulative_pct } else { b.count as f64 });
            let color = match self.drawdown {
                true if b.min >= self.series.p95 => p.down_text,
                true => with_alpha(p.down_text, 0.55),
                false if b.max <= 0.0 => p.down_text,
                false if b.min >= 0.0 => p.up_text,
                false => with_alpha(p.up_text, 0.7),
            };
            frame.fill_rectangle(Point::new(left + i as f32 * slot + 1.0, at), Size::new((slot - 2.0).max(2.0), (top + height - at).max(0.0)), color);
        }
        let actual = if self.drawdown { p.down_text } else { p.up_text };
        for (v, name, color, dash, row) in [
            (self.series.p5, "P5", p.text_muted, [2.0, 3.0], top + 2.0),
            (self.series.p95, "P95", p.text_muted, [2.0, 3.0], top + 2.0),
            (self.series.actual, msg("bt.res.actual", "Actual"), actual, [4.0, 3.0], top + 10.0),
        ] {
            let x = (left + ((v - first.min) / span) as f32 * width).clamp(left, left + width);
            line(frame, Point::new(x, top), Point::new(x, top + height), color, 1.0, &dash);
            let near_end = x > left + width - 36.0;
            label(frame, name, Point::new(if near_end { x - 3.0 } else { x + 3.0 }, row), 10.0, color, if near_end { Horizontal::Right } else { Horizontal::Left });
        }
        for i in 0..=4 {
            let v = first.min + span * f64::from(i) / 4.0;
            label(frame, self.amount(v), Point::new(left + i as f32 / 4.0 * width, size.height - 9.0), 10.0, p.text_muted, Horizontal::Center);
        }
    }

    fn hover(&self, frame: &mut Frame, at: Point) {
        let width = (frame.size().width - 46.0).max(10.0);
        let i = ((at.x - 36.0) / width * self.series.bins.len() as f32).floor();
        let Some(b) = (i >= 0.0).then(|| self.series.bins.get(i as usize)).flatten() else { return };
        let p = self.p;
        let runs = msg("bt.res.bin_runs", "{n} runs ({share}% cumulative)").replace("{n}", &b.count.to_string()).replace("{share}", &format!("{:.1}", b.cumulative_pct));
        bubble(frame, &[(format!("{} – {}", self.amount(b.min), self.amount(b.max)), p.bright), (runs, p.text_muted)], at, p);
    }
}

// ---- page ----

fn waiting<'a>(what: &'a str, p: ChartPalette) -> Element<'a, ResultMsg> {
    page(column![container(small(what, p.text_muted)).padding(20)], p)
}

enum Mark {
    Dot,
    Line,
    Dashed,
    Square,
}

fn legend_mark<'a>(mark: Mark, color: Color) -> Element<'a, ResultMsg> {
    let block = |w: f32, h: f32, radius: f32| container(iced::widget::Space::new()).width(w).height(h).style(move |_| super::filled(color, radius)).into();
    match mark {
        Mark::Dot => block(8.0, 8.0, 4.0),
        Mark::Line => block(12.0, 1.0, 0.0),
        Mark::Dashed => row![block(5.0, 2.0, 0.0), block(5.0, 2.0, 0.0)].spacing(2).into(),
        Mark::Square => block(9.0, 9.0, 2.0),
    }
}

fn small(content: impl Into<String>, color: Color) -> iced::widget::Text<'static> {
    text(content.into()).size(12).color(color)
}

fn trades_count(v: f64) -> String {
    let one = if v == 1.0 { msg("bt.res.one_trade", "{n} trade") } else { msg("bt.res.n_trades", "{n} trades") };
    one.replace("{n}", &v.to_string())
}

impl ResultsUi {
    pub(super) fn simulation_page<'a>(&'a self, run: &'a Shown, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        let body = self.simulation_body(run, width, p);
        let (id, detail, capital) = (run.id, run.detail.clone(), run.props.capital);
        sensor(body).key(id).on_show(move |_| ResultMsg::Mc(McMsg::Seen { id, detail: detail.clone(), capital })).into()
    }

    fn simulation_body<'a>(&'a self, run: &'a Shown, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        let Some((key, result)) = self.mc.result.as_ref().filter(|r| r.0.0 == run.id) else {
            return waiting(msg("bt.res.simulating", "Running the simulation…"), p);
        };
        self.simulation_views(run.props.capital, *key, result, None, width, p)
    }

    /// One batch of a running sweep; `capital` is the one the sweep trades with.
    pub fn live(&mut self, batch: LiveBatch, capital: f64) {
        let levels = self.mc.money_levels(capital);
        if self.mc.live.is_none() {
            (self.mc.pinned, self.mc.anim) = (None, None);
        }
        let live = self.mc.live.get_or_insert_with(|| Live::new(capital));
        let now = Instant::now();
        live.add(batch, levels, now);
        live.step(now, self.mc.mult);
    }

    #[cfg(test)]
    pub(crate) fn live_frame(&self) -> u64 {
        self.mc.live.as_ref().map_or(0, |l| l.frame)
    }

    /// The sweep is over; the page goes back to simulating a finished run.
    pub fn live_end(&mut self) {
        self.mc.live = None;
    }

    /// The simulation page while a sweep runs.
    pub fn live_simulation<'a>(&'a self, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        match self.mc.live.as_ref().and_then(|l| l.figures.as_ref().map(|f| (l, f))) {
            Some((live, figures)) => self.simulation_views(live.capital, (u64::MAX, false, live.figures_no), figures, Some(live), width, p),
            None => waiting(msg("bt.res.gathering", "Gathering runs…"), p),
        }
    }

    fn simulation_views<'a>(&'a self, capital: f64, key: Key, result: &'a Arc<MonteCarloResult>, live: Option<&'a Live>, width: f32, p: ChartPalette) -> Element<'a, ResultMsg> {
        let s = &self.mc;
        let wide = width >= super::FULL;
        let amount = |v: f64, pct: f64| if s.pct { format!("{pct:.2}%") } else { fmt::money(v) };
        let tone = |v: f64| if v > 0.0 { p.up_text } else if v < 0.0 { p.down_text } else { p.bright };
        let r = result.as_ref();
        let none = r.trade_count == 0;
        let fig = |name: &str, value: String, color: Color| (name.to_string(), if none { "—".to_string() } else { value }, color);
        let top = figures(
            vec![
                fig(
                    msg("bt.res.median_net", "Median net"),
                    if s.pct { super::signed_pct(r.median_outcome_pct, 2) } else { fmt::signed(r.median_outcome) },
                    tone(r.median_outcome),
                ),
                fig("P95–P99 DD", format!("{} – {}", amount(r.p95_drawdown, r.p95_drawdown_pct), amount(r.p99_drawdown, r.p99_drawdown_pct)), p.bright),
                fig(msg("bt.res.profitable", "Profitable"), format!("{:.1}%", r.prob_of_profit), p.bright),
                fig(msg("bt.res.ruin", "Risk of ruin"), format!("{:.1}%", r.risk_of_ruin), if r.risk_of_ruin > 0.0 { p.down_text } else { p.bright }),
                fig(&format!("DD ≥ {}×", r.dd_multiplier), format!("{:.1}%", r.prob_drawdown_exceeds), if r.prob_drawdown_exceeds > 10.0 { p.down_text } else { p.bright }),
                fig(msg("bt.res.loss_streak95", "P95 loss streak"), r.p95_max_loss_streak.to_string(), p.bright),
                fig(msg("bt.res.actual_dd", "Actual DD"), amount(r.actual_open_max_dd, r.actual_open_max_dd_pct), p.bright),
            ],
            width,
            p,
        );

        let group = |name: &str, control: Element<'a, ResultMsg>| row![small(name, p.text_muted), control].spacing(6).align_y(Alignment::Center);
        let mc = ResultMsg::Mc;
        let multiple = s.mult_text.clone().unwrap_or_else(|| s.mult.to_string());
        let mut controls_row: Vec<Element<'a, ResultMsg>> = vec![
            group(msg("bt.res.method", "Method"), toggle(&[(false, msg("bt.res.resample", "Resample")), (true, msg("bt.res.shuffle", "Shuffle"))], s.shuffle, move |v| mc(McMsg::Shuffle(v)), p)).into(),
            row![
                small(msg("bt.res.drawdown_at_least", "Drawdown ≥"), p.text_muted),
                toggle(&[(15u8, "1.5× DD"), (20, "2× DD"), (30, "3× DD")], (s.mult * 10.0) as u8, move |v| mc(McMsg::Mult(f64::from(v) / 10.0)), p),
                controls::field("", &multiple, move |v| mc(McMsg::MultText(v)), p).size(12).padding([4.6, 6.0]).width(52).align_x(iced::alignment::Horizontal::Center),
                small("×", p.text_muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            group(msg("bt.res.unit", "Unit"), toggle(&[(false, "USD"), (true, "%")], s.pct, move |v| mc(McMsg::Pct(v)), p)).into(),
            row![controls::small_switch(s.prop, Some(mc(McMsg::Prop(!s.prop))), p), small(msg("bt.res.prop_firm", "Prop firm"), p.text_muted)].spacing(6).align_y(Alignment::Center).into(),
        ];
        if s.prop {
            for (i, name) in [msg("bt.res.max_loss", "Max loss"), msg("bt.res.target1", "Target 1"), msg("bt.res.target2", "Target 2")].into_iter().enumerate() {
                let value = s.level_text[i].clone().unwrap_or_else(|| s.levels[i].to_string());
                controls_row.push(
                    row![small(name, p.text_muted), controls::field("", &value, move |v| mc(McMsg::Level(i, v)), p).size(12).padding([4.6, 6.0]).width(52).align_x(iced::alignment::Horizontal::Center), small("%", p.text_muted)]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .into(),
                );
            }
        }
        let bar = container(iced::widget::Row::from_vec(controls_row).spacing(14).align_y(Alignment::Center).wrap().vertical_spacing(8)).padding(if wide { [10, 20] } else { [8, 14] });

        let anim = s.anim.as_ref().filter(|_| live.is_none());
        let t = anim.map_or(1.0, |a| a.t.clamp(0.0, 1.0));
        let from = anim.and_then(|a| a.from.as_ref());
        let ease = f64::from(1.0 - (1.0 - t).powi(3));
        let shown = from.map_or_else(|| result.clone(), |f| Arc::new(blend_simulation(f, r, ease)));
        let grow = if from.is_some() { 1.0 } else { t };
        let levels = s.money_levels(capital);
        let stamp = |kind: u8| charts::key((kind, key, t.to_bits(), s.style as u8, s.pinned, levels.map(|l| (l.loss.to_bits(), l.target1.to_bits(), l.target2.to_bits())), s.pct), p);

        let total = r.sampled_paths.len();
        let at = |q: f64| ((q * total.saturating_sub(1) as f64).round()) as usize;
        let quick = [(msg("bt.res.best", "Best"), at(1.0)), ("P95", at(0.95)), ("P5", at(0.05)), (msg("bt.res.worst", "Worst"), 0)]
            .into_iter()
            .fold(row![].spacing(4), |row, (name, i)| {
                let on = s.pinned == Some(i);
                row.push(
                    button(text(name).size(11.5))
                        .padding([4, 8])
                        .style(controls::face(p, Some(if on { p.selected } else { p.surface }), if on { p.accent_text } else { p.text_muted }, p.border, 6.0))
                        .on_press(mc(McMsg::Pin(Some(i)))),
                )
            });
        let style = toggle(
            &[(0u8, msg("bt.res.paths_bands", "Paths + Bands")), (1, msg("bt.res.paths", "Paths")), (2, msg("bt.res.bands", "Bands"))],
            s.style as u8,
            move |v| mc(McMsg::Style([PathStyle::Both, PathStyle::Paths, PathStyle::Bands][usize::from(v.min(2))])),
            p,
        );
        let legend = [
            (Mark::Dot, msg("bt.res.actual_backtest", "Actual backtest"), p.up_text),
            (Mark::Dashed, msg("bt.res.median_sim", "Median simulation"), p.accent),
            (Mark::Line, msg("bt.res.simulated_runs", "Simulated runs"), p.text_muted),
            (Mark::Square, msg("bt.res.band_legend", "25–75% / 5–95% bands"), with_alpha(p.text, 0.12)),
        ]
        .into_iter()
        .fold(row![].spacing(14), |line, (mark, name, color)| line.push(row![legend_mark(mark, color), text(name).size(11.5).color(p.text_muted)].spacing(5).align_y(Alignment::Center)))
        .wrap()
        .vertical_spacing(6);
        let mut title = row![head(msg("bt.res.paths_title", "Simulated Net Profit Paths"), p)].spacing(8).align_y(Alignment::Center);
        title = match live {
            Some(_) => title.push(text(msg("bt.res.live", "Live")).size(11).font(controls::semibold()).color(p.accent)),
            None => title.push(quick),
        };
        let paths_head: Element<'a, ResultMsg> = if width >= 560.0 {
            row![title, iced::widget::space::horizontal(), style].align_y(Alignment::Center).into()
        } else {
            column![title, style].spacing(8).into()
        };
        let mut paths = column![
            paths_head,
            match live {
                Some(live) => Canvas::new(LiveChart { live, levels, p }).width(Length::Fill).height(220.0).into(),
                None => charts::plot(Paths { key: stamp(10), sim: shown.clone(), grow, levels, style: s.style, pinned: s.pinned, p }, 220.0),
            },
        ]
        .spacing(10);
        if let Some(run) = s.pinned.and_then(|i| r.sampled_paths.get(i)) {
            let facts = format!(
                "Sim #{} · {} · #{}/{}   {} {}   {} {}   Max DD −{}   {} {:.1}%   {} {}",
                run.run_no,
                tag(&run.tag),
                run.rank_from_top,
                run.total_runs,
                msg("bt.res.final", "Final P&L"),
                fmt::signed(run.final_net),
                msg("bt.res.peak", "Peak"),
                fmt::signed(run.peak),
                fmt::money(run.max_dd),
                msg("bt.res.win_rate", "Win Rate"),
                run.win_rate,
                msg("bt.res.max_loss_streak", "Max Loss Streak"),
                trades_count(f64::from(run.max_loss_streak)),
            );
            paths = paths.push(
                row![container(small(facts, p.text_muted)).width(Length::Fill), controls::tab(msg("bt.res.clear", "Clear"), false, mc(McMsg::Pin(None)), p)].align_y(Alignment::Center),
            );
        }
        paths = paths.push(legend);

        let dist = |title: &'static str, series: &Distribution, previous: Option<&Distribution>, cumulative: bool, drawdown: bool, on: fn(bool) -> McMsg| {
            let series = previous.map_or_else(|| series.clone(), |from| blend_distribution(from, series, ease));
            let choose = toggle(&[(false, msg("bt.res.histogram", "Histogram")), (true, msg("bt.res.cumulative", "Cumulative"))], cumulative, move |v| ResultMsg::Mc(on(v)), p);
            column![
                row![head(title, p), iced::widget::space::horizontal(), choose].align_y(Alignment::Center),
                charts::plot(Dist { key: stamp(11 + u8::from(drawdown) + 2 * u8::from(cumulative)), series, cumulative, drawdown, of: s.pct.then_some(capital), p }, 185.0),
            ]
            .spacing(10)
        };
        let (outcome, drawdown) = (
            dist(msg("bt.res.outcome_dist", "Outcome Distribution"), &r.outcome_dist, from.map(|f| &f.outcome_dist), s.out_cumulative, false, McMsg::OutCumulative).into(),
            dist(msg("bt.res.dd_dist", "Open Max Drawdown Distribution"), &r.drawdown_dist, from.map(|f| &f.drawdown_dist), s.dd_cumulative, true, McMsg::DdCumulative).into(),
        );
        // Side by side, the two distributions have a line between them.
        let dists: Element<'a, ResultMsg> = if wide {
            let half = |e: Element<'a, ResultMsg>| container(e).width(Length::FillPortion(1)).padding(super::inset(true));
            let split = rule::vertical(1).style(super::line_style(p));
            column![rule::horizontal(1).style(super::line_style(p)), row![half(outcome), split, half(drawdown)].height(Length::Shrink)].into()
        } else {
            column![card(outcome, false, p), card(drawdown, false, p)].into()
        };
        let streaks = [
            (msg("bt.res.streak_row", "Longest losing streak"), r.longest_loss_streak),
            (msg("bt.res.dd_duration", "Max DD duration"), r.max_dd_duration),
            (msg("bt.res.recovery", "Recovery duration"), r.recovery_duration),
        ]
        .map(|(name, m)| super::Row::plain(name, [m.actual, m.median, m.p95].map(trades_count), p));
        let streaks = column![
            head(msg("bt.res.streaks", "Streaks & Recovery"), p),
            table([msg("bt.res.metric", "Metric"), msg("bt.res.actual", "Actual"), msg("bt.res.median", "Median"), "P95"], streaks.into(), p),
        ]
        .spacing(10);

        page(column![top, bar, card(paths, wide, p), dists, card(streaks, wide, p)], p)
    }
}
