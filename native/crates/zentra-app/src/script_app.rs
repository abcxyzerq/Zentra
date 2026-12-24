//! Script indicators on the charts: the chart's entries, when to run them, and what a run draws.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use zentra_algo::script::{ComparisonBars, InputSpec, InputType, Inputs, ScriptError, ScriptResult, comparison_keys, load_comparisons};
use zentra_core::{ChartType, IndicatorOutput, LineStyle, Ohlcv, PlotSeries, PlotStyle, timeframe_to_ms};
use zentra_indicators::{BoxShape, Label, LabelStyle, Output, Request, TextSize, XLoc, symbols};
use zentra_workspace::settings::{Input, Kind};

use super::cell::{Cell, ChartKey};
use super::i18n::msg;
use super::script_run::{Done, Job, Runner};
use super::study_app::{cut_at, demo_answer};
use super::{App, DataSource};
use crate::mt5_sub::Mt5Command;

/// Before the script's own colour: the plot colours in order.
const COLOURS: [&str; 6] = ["#2962ff", "#f0b90b", "#ab47bc", "#26a69a", "#ef5350", "#ff7043"];

static NEXT: AtomicU64 = AtomicU64::new(1);

fn next() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// What the bars looked like when a run was asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    market: (String, String),
    first: i64,
    len: usize,
    last: Ohlcv,
    /// The replay position; `None` when live.
    cut: Option<i64>,
}

impl Seen {
    fn of(cell: &Cell) -> Option<Seen> {
        let bars = bars_of(cell);
        Some(Seen {
            market: (cell.engine.symbol.ticker.clone(), cell.engine.timeframe.clone()),
            first: bars.first()?.time_ms,
            len: bars.len(),
            last: *bars.last()?,
            cut: cell.full.as_ref().map(|_| cell.cut.as_ref().map_or(i64::MIN, |c| c.0)),
        })
    }

    /// True when what was computed for `self` may still be drawn on `now`: a live chart only
    /// gained ticks or bars, a replay did not move.
    fn holds(&self, now: &Seen) -> bool {
        if now.cut.is_some() {
            return self == now;
        }
        self.cut.is_none() && self.market == now.market && self.first == now.first && self.len <= now.len
    }

    /// True when drawing what was computed for `self` on `now` would be wrong: other bars, or a
    /// replay that went back and must not show the future.
    fn stale_on(&self, now: &Seen) -> bool {
        let back = match (self.cut, now.cut) {
            (None, None) => false,
            (Some(a), Some(b)) => b < a,
            _ => true,
        };
        back || self.market != now.market || self.first != now.first || self.len > now.len
    }

    /// The same bars, whatever the forming one did since.
    fn same_shape(&self, now: &Seen) -> bool {
        self.market == now.market && self.first == now.first && self.len == now.len && self.cut == now.cut
    }
}

struct Fetching {
    id: u64,
    tag: String,
    /// Input value and the symbol asked for, in the order of the requests.
    wanted: Vec<(String, String)>,
}

/// One script on one chart. The chart keeps the code it runs.
pub struct ScriptStudy {
    /// The engine's indicator of the same name draws the plots.
    pub instance: String,
    /// `script:<uuid>`.
    pub id: String,
    pub name: String,
    pub source: Arc<str>,
    pub inputs: Inputs,
    pub visible: bool,
    /// Where the user moved it: over the price, or to a panel of its own.
    pub over_price: Option<bool>,
    /// The declared inputs and whether it draws over the price; `None` until first read.
    pub meta: Option<(Vec<InputSpec>, bool)>,
    title: String,
    seen: Option<Seen>,
    pending: Option<(u64, Seen)>,
    drawn: Option<Seen>,
    comparisons: Option<(String, ComparisonBars)>,
    fetching: Option<Fetching>,
    pub error: Option<String>,
    shapes: Arc<Output>,
}

impl ScriptStudy {
    fn new(entry: &Value) -> Option<ScriptStudy> {
        let id = entry["id"].as_str().filter(|id| id.starts_with("script:"))?;
        let name = entry["name"].as_str().unwrap_or("Script");
        Some(ScriptStudy {
            instance: format!("script-{}", next()),
            id: id.into(),
            name: name.into(),
            source: entry["script"].as_str()?.into(),
            inputs: entry["inputs"].as_object().cloned().unwrap_or_default(),
            visible: entry["visible"].as_bool().unwrap_or(true),
            over_price: entry["overPrice"].as_bool(),
            meta: None,
            title: name.into(),
            seen: None,
            pending: None,
            drawn: None,
            comparisons: None,
            fetching: None,
            error: None,
            shapes: Arc::default(),
        })
    }

    pub fn entry(&self) -> Value {
        let mut entry = json!({ "id": self.id, "name": self.name, "script": &*self.source, "inputs": self.inputs, "visible": self.visible });
        if let Some(over) = self.over_price {
            entry["overPrice"] = json!(over);
        }
        entry
    }

    fn overlay(&self) -> bool {
        self.over_price.unwrap_or_else(|| self.meta.as_ref().is_none_or(|m| m.1))
    }

    /// The legend's name; a failed run says so.
    pub fn label(&self) -> String {
        match &self.error {
            Some(_) => format!("{} ({})", self.title, msg("script.failed", "error")),
            None => self.title.clone(),
        }
    }

    /// The next look at the bars runs it again, and a run under way is dropped.
    pub fn restart(&mut self) {
        (self.seen, self.pending, self.fetching, self.comparisons, self.error) = (None, None, None, None, None);
    }

    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.fetching.is_some()
    }

    /// The dialog's rows: the script's own inputs.
    pub fn dialog_schema(&self) -> Vec<Input> {
        let Some((specs, _)) = &self.meta else { return Vec::new() };
        specs
            .iter()
            .map(|i| {
                let kind = match i.kind {
                    InputType::Int => Kind::Integer { min: i.min.map_or(i64::MIN, |v| v as i64), max: i.max.map_or(i64::MAX, |v| v as i64) },
                    InputType::Float => Kind::Number { min: i.min.unwrap_or(f64::MIN), max: i.max.unwrap_or(f64::MAX), step: i.step.unwrap_or(1.0) },
                    InputType::Bool => Kind::Bool,
                    InputType::String => i.options.clone().map_or(Kind::Text, Kind::Choice),
                    InputType::Color => Kind::Colour,
                    InputType::Symbol => Kind::Text,
                };
                let title = i.group.as_ref().map_or_else(|| i.title.clone(), |g| format!("{g}\u{1}{}", i.title));
                let mut out = Input::new(&i.key, &title, kind, i.defval.clone());
                out.hint = i.tooltip.clone().unwrap_or_default();
                out.inline = i.inline.clone().unwrap_or_default();
                out
            })
            .collect()
    }

    /// The saved values over the declared defaults.
    pub fn values(&self) -> Inputs {
        let mut out: Inputs = self.meta.iter().flat_map(|m| &m.0).map(|i| (i.key.clone(), i.defval.clone())).collect();
        out.extend(self.inputs.clone());
        out
    }
}

/// The bars the engine draws indicators over.
fn bars_of(cell: &Cell) -> &[Ohlcv] {
    if cell.engine.chart_type == ChartType::Renko { cell.engine.display_bars_ref() } else { cell.engine.visible_bars() }
}

/// Brings the chart's scripts to the saved entries, keeping those that stay.
pub fn apply(cell: &mut Cell, wanted: &[Value]) {
    let mut old = std::mem::take(&mut cell.script_studies);
    for entry in wanted {
        let Some(mut new) = ScriptStudy::new(entry) else { continue };
        if cell.script_studies.iter().any(|s| s.id == new.id) {
            continue;
        }
        match old.iter().position(|s| s.id == new.id) {
            Some(at) => {
                let mut kept = old.remove(at);
                if kept.source != new.source || kept.inputs != new.inputs {
                    if kept.source != new.source {
                        kept.meta = None;
                        kept.title = new.name.clone();
                    }
                    kept.restart();
                }
                (kept.name, kept.source, kept.inputs, kept.visible) = (new.name, new.source, new.inputs, new.visible);
                kept.over_price = new.over_price;
                put(cell, &kept);
                cell.engine.indicators.set_visible(&kept.instance, kept.visible);
                cell.script_studies.push(kept);
            }
            None => {
                cell.engine.indicators.add_external(&new.instance, &new.name);
                cell.engine.indicators.set_visible(&new.instance, new.visible);
                new.title = new.name.clone();
                cell.script_studies.push(new);
            }
        }
    }
    for gone in old {
        cell.remove_indicator(&gone.instance);
    }
    shapes(cell);
}

/// What the chart draws besides the plots.
pub fn shapes(cell: &mut Cell) {
    let pane = |instance: &str| cell.engine.indicators.get(instance).map_or_else(|| "main".to_string(), |i| i.pane_id.clone());
    let next: Vec<(String, String, Arc<Output>)> = cell.script_studies.iter().filter(|s| s.visible).map(|s| (pane(&s.instance), s.instance.clone(), s.shapes.clone())).collect();
    let now = &cell.view_state.script_shapes;
    if next.len() != now.len() || !next.iter().zip(now).all(|(a, b)| a.0 == b.0 && a.1 == b.1 && Arc::ptr_eq(&a.2, &b.2)) {
        cell.view_state.script_shapes = next;
        cell.view_state.invalidate_base();
    }
}

/// Moves a script's plots to the pane they belong in, which it returns.
fn put(cell: &mut Cell, s: &ScriptStudy) -> String {
    let (instance, overlay) = (&s.instance, s.overlay());
    let pane = if overlay { "main".to_string() } else { instance.clone() };
    if !overlay && !cell.engine.panes.has_pane(instance) {
        cell.engine.panes.add_pane(instance, 0.333);
    } else if overlay && cell.engine.indicators.get(instance).is_some_and(|a| a.pane_id == *instance) {
        cell.engine.remove_indicator_pane(instance);
    }
    cell.engine.indicators.set_pane(instance, &pane);
    pane
}

/// Moves a script over the price, or to a panel of its own.
pub fn move_script(cell: &mut Cell, i: usize, over_price: bool) {
    cell.script_studies[i].over_price = Some(over_price);
    let s = std::mem::take(&mut cell.script_studies);
    put(cell, &s[i]);
    cell.script_studies = s;
    shapes(cell);
}

/// Puts plots on the chart; none clears what was there.
fn show(cell: &mut Cell, i: usize, output: IndicatorOutput, shapes: Output) {
    let s = &mut cell.script_studies[i];
    s.shapes = Arc::new(shapes);
    let (instance, label) = (s.instance.clone(), s.label());
    let s = std::mem::take(&mut cell.script_studies);
    let pane = put(cell, &s[i]);
    cell.script_studies = s;
    cell.engine.indicators.set_external(&instance, &label, &pane, output);
    cell.refit();
}

fn colour(css: Option<&str>, ordinal: usize) -> String {
    let fallback = || COLOURS[ordinal % COLOURS.len()].to_string();
    let Some(css) = css.map(str::trim) else { return fallback() };
    if css.starts_with('#') {
        return css.into();
    }
    let body = css.strip_prefix("rgba(").or_else(|| css.strip_prefix("rgb(")).and_then(|b| b.strip_suffix(')'));
    let n: Vec<f64> = body.into_iter().flat_map(|b| b.split(',')).filter_map(|v| v.trim().parse().ok()).collect();
    let byte = |v: f64| v.clamp(0.0, 255.0).round() as u8;
    match n[..] {
        [r, g, b] => format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b)),
        [r, g, b, a] => format!("#{:02x}{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b), byte(a * 255.0)),
        _ => fallback(),
    }
}

pub(super) fn plots(instance: &str, out: &ScriptResult) -> IndicatorOutput {
    let plots = out
        .plots
        .iter()
        .enumerate()
        .map(|(n, p)| PlotSeries {
            id: format!("{instance}.{n}"),
            title: p.title.clone(),
            style: match p.kind.as_str() {
                "area" => PlotStyle::Area,
                "step" => PlotStyle::StepLine,
                "histogram" => PlotStyle::Histogram,
                "columns" => PlotStyle::Columns,
                "circles" => PlotStyle::Circles,
                "cross" => PlotStyle::Cross,
                _ => PlotStyle::Line,
            },
            color: colour(p.color.as_deref(), n),
            line_width: p.width as f32,
            line_style: match p.line_style.as_str() {
                "dashed" => LineStyle::Dashed,
                "dotted" => LineStyle::Dotted,
                _ => LineStyle::Solid,
            },
            values: p.values.clone(),
            colors: None,
            offset: 0,
            pane: true,
            legend: true,
        })
        .collect();
    IndicatorOutput { plots, ..IndicatorOutput::default() }
}

/// The script's boxes and labels, anchored to bar times so they stay on their candles.
pub(super) fn drawings(instance: &str, bars: &[Ohlcv], out: &ScriptResult, ink: &str) -> Output {
    let time = |i: i64| bars.get((i.max(0) as usize).min(bars.len().saturating_sub(1))).map_or(0.0, |b| b.time_ms as f64);
    let boxes = out
        .boxes
        .iter()
        .enumerate()
        .map(|(n, b)| BoxShape {
            id: format!("{instance}.box{n}"),
            xloc: XLoc::Time,
            left: time(b.left),
            right: time(b.right),
            top: b.top,
            bottom: b.bottom,
            bg: Some(b.color.clone()),
            border: b.border.clone(),
            text: b.text.clone(),
            text_color: b.text_color.clone(),
        })
        .collect();
    let labels = out
        .labels
        .iter()
        .enumerate()
        .map(|(n, l)| Label {
            id: format!("{instance}.label{n}"),
            xloc: XLoc::Time,
            x: time(l.bar),
            y: l.price,
            text: l.text.clone(),
            style: match l.style.as_str() {
                "up" => LabelStyle::Up,
                "down" => LabelStyle::Down,
                "left" => LabelStyle::Left,
                _ => LabelStyle::None,
            },
            text_color: l.text_color.clone().unwrap_or_else(|| ink.to_string()),
            bg: l.color.clone(),
            size: match l.size.as_str() {
                "tiny" => TextSize::Tiny,
                "normal" => TextSize::Normal,
                "large" => TextSize::Large,
                _ => TextSize::Small,
            },
            ..Label::default()
        })
        .collect();
    Output { boxes, labels, ..Output::default() }
}

impl App {
    /// A run is under way: its result is looked for.
    pub(super) fn scripts_running(&self) -> bool {
        self.cells.values().any(|c| c.script_studies.iter().any(|s| s.pending.is_some()))
    }

    /// Asks for the runs the charts on screen need.
    pub(super) fn run_scripts(&mut self) {
        for key in self.visible_charts() {
            let Some(cell) = self.cells.get(&key) else { continue };
            for i in 0..cell.script_studies.len() {
                self.run_script(&key, i);
            }
            if let Some(cell) = self.cells.get_mut(&key) {
                shapes(cell);
            }
        }
    }

    fn run_script(&mut self, key: &ChartKey, i: usize) -> Option<()> {
        let cell = self.cells.get_mut(key)?;
        let now = Seen::of(cell);
        if cell.script_studies[i].drawn.as_ref().is_some_and(|d| now.as_ref().is_none_or(|n| d.stale_on(n))) {
            cell.script_studies[i].drawn = None;
            show(cell, i, IndicatorOutput::default(), Output::default());
        }
        let now = now?;
        // Live bars wait for the frame that draws them: never a run per tick.
        if cell.live_dirty || !cell.script_studies[i].visible {
            return None;
        }
        let s = &cell.script_studies[i];
        let waiting = s.pending.as_ref().is_some_and(|p| p.1.holds(&now));
        // A script that failed is not tried again for each price.
        let failed = s.error.is_some() && s.seen.as_ref().is_some_and(|p| p.same_shape(&now));
        if waiting || failed || s.seen.as_ref() == Some(&now) {
            return None;
        }
        let prepare = s.meta.is_none();
        let inputs = s.values();
        let keys = s.meta.as_ref().map(|m| comparison_keys(&m.0, &inputs)).unwrap_or_default();
        let mut comparisons = ComparisonBars::new();
        if !keys.is_empty() {
            let tag = format!("{keys:?}|{:?}|{}|{}|{:?}", now.market, now.first, now.last.time_ms, now.cut);
            match (&s.comparisons, &s.fetching) {
                (Some((t, bars)), _) if *t == tag => comparisons = bars.clone(),
                (_, Some(f)) if f.tag == tag => return Some(()),
                _ => {
                    self.fetch_comparisons(key, i, keys, tag, &now);
                    // Demo data answers at once: run with it now.
                    return match self.cells.get(key)?.script_studies[i].fetching {
                        Some(_) => Some(()),
                        None => self.run_script(key, i),
                    };
                }
            }
        }
        let cell = self.cells.get_mut(key)?;
        let bars = if prepare { Vec::new() } else { bars_of(cell).to_vec() };
        let s = &mut cell.script_studies[i];
        let run = next();
        let job = Job { key: key.clone(), instance: s.instance.clone(), run, source: s.source.clone(), bars, inputs, comparisons, prepare };
        s.pending = Some((run, now.clone()));
        s.seen = (!prepare).then_some(now);
        if !self.script_runner.get_or_insert_with(Runner::start).submit(job) {
            // The thread is gone: a new one is started next time, and nothing waits for this run.
            self.script_runner = None;
            self.cells.get_mut(key)?.script_studies.get_mut(i)?.pending = None;
        }
        Some(())
    }

    fn fetch_comparisons(&mut self, key: &ChartKey, i: usize, keys: Vec<String>, tag: String, now: &Seen) {
        let chart = now.market.0.clone();
        let Some(cell) = self.cells.get(key) else { return };
        let demo = cell.data_source != DataSource::Live;
        let wanted: Vec<(String, String)> = keys
            .into_iter()
            .filter_map(|k| {
                let symbol = if k.is_empty() { symbols::paired_symbol(&chart)? } else { k.clone() };
                Some((k, symbol))
            })
            .collect();
        let requests: Vec<Request> = wanted
            .iter()
            .map(|w| Request { symbol: self.served(&chart, &w.1), timeframe: now.market.1.clone(), limit: now.len, from: Some(now.first), to: Some(now.last.time_ms) })
            .collect();
        let id = next();
        let Some(s) = self.cells.get_mut(key).and_then(|c| c.script_studies.get_mut(i)) else { return };
        let instance = s.instance.clone();
        s.fetching = Some(Fetching { id, tag, wanted });
        if demo {
            let bars = requests.iter().map(demo_answer).collect();
            self.script_bars(key.clone(), instance, id, bars);
        } else if self.mt5_tx.is_some() {
            self.send(Mt5Command::Fetch { key: key.clone(), instance, id, requests });
        } else {
            self.script_bars(key.clone(), instance, id, Vec::new());
        }
    }

    /// The bars of other symbols have arrived.
    pub(super) fn script_bars(&mut self, key: ChartKey, instance: String, id: u64, mut answers: Vec<Vec<Ohlcv>>) {
        let Some(cell) = self.cells.get_mut(&key) else { return };
        // In replay nothing after the position: these bars are cut like the chart's own.
        if let Some(end) = cell.cut.as_ref().filter(|_| cell.full.is_some()).map(|c| c.0) {
            let span = timeframe_to_ms(&cell.engine.timeframe);
            for bars in &mut answers {
                let step = bars.windows(2).map(|w| w[1].time_ms - w[0].time_ms).min().unwrap_or(span);
                *bars = cut_at(bars, step, end);
            }
        }
        let chart = cell.engine.symbol.ticker.clone();
        let Some(s) = cell.script_studies.iter_mut().find(|s| s.instance == instance && s.fetching.as_ref().is_some_and(|f| f.id == id)) else { return };
        let Some(f) = s.fetching.take() else { return };
        let keys: Vec<String> = f.wanted.iter().map(|w| w.0.clone()).collect();
        let mut answers = answers.into_iter();
        let symbol_of = |k: &str| f.wanted.iter().find(|w| w.0 == k).map(|w| w.1.clone());
        let loaded = load_comparisons(&keys, &chart, |_| symbol_of(""), |_| Ok(answers.next().unwrap_or_default()));
        s.comparisons = Some((f.tag, loaded.unwrap_or_default()));
        s.seen = None;
    }

    /// Takes the finished runs; one whose bars, inputs or code are no longer the chart's is dropped.
    pub(super) fn script_results(&mut self) {
        let Some(done) = self.script_runner.as_ref().map(Runner::take_done) else { return };
        for done in done {
            self.script_result(done);
        }
    }

    fn script_result(&mut self, done: Done) {
        let ink = hex(self.view_state.palette.text);
        let Some(cell) = self.cells.get_mut(&done.key) else { return };
        let Some(i) = cell.script_studies.iter().position(|s| s.instance == done.instance && s.pending.as_ref().is_some_and(|p| p.0 == done.run)) else { return };
        let Some((_, asked)) = cell.script_studies[i].pending.take() else { return };
        if !done.prepare {
            *self.agent.script_runs.entry(cell.script_studies[i].name.clone()).or_default() += 1;
        }
        if !Seen::of(cell).is_some_and(|now| asked.holds(&now)) {
            cell.script_studies[i].seen = None;
            return;
        }
        match done.result {
            Ok(out) if done.prepare => {
                let s = &mut cell.script_studies[i];
                s.meta = Some((out.inputs, out.overlay));
                if out.title != "Script" {
                    s.title = out.title;
                }
                show(cell, i, IndicatorOutput::default(), Output::default());
            }
            Ok(out) => {
                let bars = bars_of(cell).to_vec();
                let s = &mut cell.script_studies[i];
                s.error = None;
                s.drawn = Some(asked);
                let (plots, shapes) = (plots(&s.instance, &out), drawings(&s.instance, &bars, &out, &ink));
                let instance = s.instance.clone();
                show(cell, i, plots, shapes);
                self.script_ran(&done.key, &instance, None);
            }
            Err(e) => {
                let s = &mut cell.script_studies[i];
                s.error = Some(e.to_string());
                s.seen = Some(asked);
                s.drawn = None;
                let (instance, name) = (s.instance.clone(), s.name.clone());
                show(cell, i, IndicatorOutput::default(), Output::default());
                self.last_error = Some(format!("{name}: {e}"));
                self.script_ran(&done.key, &instance, Some(&e));
            }
        }
    }

    /// The panel's "Add to chart" learns how its first run went.
    fn script_ran(&mut self, key: &ChartKey, instance: &str, error: Option<&ScriptError>) {
        let Some((_, _, updated)) = self.script_ui.waiting.take_if(|w| w.0 == *key && w.1 == instance) else { return };
        match error {
            Some(e) => {
                self.script_ui.status = Some((e.to_string(), true));
                self.script_ui.error_line = e.line.map(|l| l.saturating_sub(1) as usize);
                self.last_error = None;
            }
            None => {
                let text = if updated { msg("script.updated", "Updated on the chart.") } else { msg("script.added", "Added to the chart.") };
                self.script_ui.status = Some((text.into(), false));
            }
        }
    }

    /// Puts a saved script on the active chart, or runs its new code where it already is.
    pub(super) fn script_to_chart(&mut self, script_id: &str) -> Option<(String, bool)> {
        let saved = self.scripts.get(script_id)?;
        let entry = json!({ "id": format!("script:{script_id}"), "name": saved.name, "script": saved.source });
        let new = ScriptStudy::new(&entry)?;
        let key = self.active.clone();
        let cell = self.cells.get_mut(&key)?;
        let (instance, updated) = match cell.script_studies.iter_mut().find(|s| s.id == new.id) {
            Some(s) => {
                if s.source != new.source {
                    s.meta = None;
                    s.title = new.name.clone();
                }
                (s.name, s.source, s.visible) = (new.name, new.source, true);
                s.restart();
                cell.engine.indicators.set_visible(&s.instance, true);
                (s.instance.clone(), true)
            }
            None => {
                cell.engine.indicators.add_external(&new.instance, &new.name);
                let instance = new.instance.clone();
                cell.stack(&instance, false);
                cell.script_studies.push(new);
                (instance, false)
            }
        };
        self.store_indicators();
        Some((instance, updated))
    }
}

pub fn hex(c: iced::Color) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b))
}
