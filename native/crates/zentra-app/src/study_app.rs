//! Zentra's own indicators on the charts: one instance per chart, fed with the bars the engine
//! holds (the cut ones in replay), run only for charts on screen.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use serde_json::{Map, Value, json};
use zentra_core::{Ohlcv, timeframe_to_ms};
use zentra_indicators::{Context, Descriptor, Indicator, Inputs, Output, Request, catalogue, default_inputs, symbols};
use zentra_workspace::settings::{Input, Kind};

use super::cell::{Cell, ChartKey, cut_bars, input_to_value, value_to_input};
use super::i18n::msg;
use crate::demo_data::{DEMO_SYMBOLS, generate_demo_bars};
use super::App;
use crate::feed::FeedCommand;

pub fn descriptors() -> &'static [Descriptor] {
    static LIST: OnceLock<Vec<Descriptor>> = OnceLock::new();
    LIST.get_or_init(catalogue)
}

/// Whether this indicator is one of this computer alone, listed under "My scripts".
pub fn is_local(type_id: &str) -> bool {
    static LOCAL: OnceLock<Vec<&'static str>> = OnceLock::new();
    LOCAL.get_or_init(|| zentra_indicators::local_indicators().iter().map(|d| d.type_id).collect()).contains(&type_id)
}

/// A built-in indicator's full name in the current language.
pub fn core_name(id: &str, english: &'static str) -> &'static str {
    msg(&format!("indicator.{id}.name"), english)
}

/// The indicator's name in the current language.
pub fn title(type_id: &str) -> &'static str {
    msg(&format!("study.{type_id}"), descriptor(type_id).map_or("", |d| d.short_title))
}

pub fn descriptor(type_id: &str) -> Option<&'static Descriptor> {
    descriptors().iter().find(|d| d.type_id == type_id)
}

/// What the bars looked like at the last run.
#[derive(Debug, Clone, PartialEq, Default)]
struct Seen {
    first: i64,
    len: usize,
    last: Option<Ohlcv>,
    live: bool,
}

/// Instance ids, unique in this run.
static NEXT: AtomicU64 = AtomicU64::new(0);

fn instance_id() -> String {
    format!("study-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

pub struct Study {
    pub instance: String,
    pub type_id: &'static str,
    pub inputs: Inputs,
    pub visible: bool,
    /// Its boxes too are drawn over the candles.
    ind: Box<dyn Indicator>,
    pub out: Arc<Output>,
    pub(super) market: (String, String),
    seen: Option<Seen>,
    /// Live bars it asked for, of another market.
    pub stream: Option<Request>,
    /// The newest comparison bar it was given.
    pub supplied_to: Option<i64>,
}

impl Study {
    pub fn new(instance: String, desc: &'static Descriptor, inputs: Inputs, visible: bool, timeframe: &str) -> Study {
        let ind = desc.create(&inputs, timeframe);
        Study { instance, type_id: desc.type_id, inputs, visible, ind, out: Arc::default(), market: Default::default(), seen: None, stream: None, supplied_to: None }
    }

    pub fn set_inputs(&mut self, inputs: Inputs) {
        if self.inputs != inputs {
            self.inputs = inputs;
            self.rebuild(&self.market.1.clone());
        }
    }

    fn rebuild(&mut self, timeframe: &str) {
        if let Some(d) = descriptor(self.type_id) {
            self.ind = d.create(&self.inputs, timeframe);
        }
        self.seen = None;
        self.stream = None;
        self.supplied_to = None;
        self.out = Arc::default();
    }

    pub fn entry(&self) -> Value {
        let inputs: Map<String, Value> = self.inputs.iter().map(|(k, v)| (k.clone(), input_to_value(v))).collect();
        json!({ "id": self.type_id, "visible": self.visible, "inputs": inputs })
    }
}

/// The saved inputs over the defaults; a value of the wrong kind keeps the default.
pub fn inputs_from(desc: &Descriptor, saved: &Value) -> Inputs {
    let mut inputs = default_inputs(&(desc.inputs)());
    for (key, value) in &mut inputs {
        if let Some(new) = value_to_input(&saved[key.as_str()], value) {
            *value = new;
        }
    }
    inputs
}

/// The dialog's schema. A title is `group\u{1}title`; an input without one takes the one before.
pub fn dialog_schema(desc: &Descriptor) -> Vec<Input> {
    use zentra_indicators::InputType as T;
    // An input without a title belongs to the row above: it is not named a second time.
    (desc.inputs)()
        .into_iter()
        .map(|i| {
            let title = i.title;
            let kind = match i.kind {
                T::Int => Kind::Integer { min: i.min.map_or(i64::MIN, |v| v as i64), max: i.max.map_or(i64::MAX, |v| v as i64) },
                T::Float => Kind::Number { min: i.min.unwrap_or(f64::MIN), max: i.max.unwrap_or(f64::MAX), step: i.step.unwrap_or(1.0) },
                T::Bool => Kind::Bool,
                T::String if !i.options.is_empty() => Kind::Choice(i.options.iter().map(|s| s.to_string()).collect()),
                T::Color => Kind::Colour,
                T::Session => Kind::Session,
                // Empty means "the usual one": a text field can be cleared again.
                T::Timeframe if i.default != zentra_indicators::InputValue::Str(Default::default()) => Kind::Timeframe,
                T::String | T::Symbol | T::Timeframe => Kind::Text,
            };
            let mut out = Input::new(&i.key, &format!("{}\u{1}{title}", i.group), kind, input_to_value(&i.default));
            out.hint = i.tooltip.into();
            out.inline = i.inline;
            out
        })
        .collect()
}

/// What one run asks of the app.
#[derive(Default)]
struct Asked {
    alerts: Vec<String>,
    fetch: Vec<zentra_indicators::Fetch>,
}

fn context(cell: &Cell, live: bool, now_ms: i64) -> Context<'_> {
    Context { bars: cell.engine.series.bars(), symbol: &cell.engine.symbol.ticker, timeframe: &cell.engine.timeframe, live, now_ms }
}

/// Runs study `i` when its bars changed, or when `force` says something else did.
fn run(cell: &mut Cell, i: usize, live: bool, now_ms: i64, force: bool) -> Option<Asked> {
    let market = (cell.engine.symbol.ticker.clone(), cell.engine.timeframe.clone());
    let bars = cell.engine.series.bars();
    let seen = Seen { first: bars.first().map_or(0, |b| b.time_ms), len: bars.len(), last: bars.last().copied(), live };
    let study = &mut cell.studies[i];
    if study.market != market {
        study.market = market.clone();
        study.rebuild(&market.1);
    }
    if study.seen.as_ref() == Some(&seen) && !force {
        return None;
    }
    // A replay that went back must not keep what was fetched for later bars.
    let back = |p: &Seen| !live && (seen.len < p.len || seen.first != p.first);
    if study.seen.as_ref().is_some_and(back) {
        study.rebuild(&market.1);
    }
    let whole = study.seen.as_ref().is_none_or(|p| p.first != seen.first || seen.len < p.len || p.live != live);
    study.seen = Some(seen);
    let ctx = Context { bars: cell.engine.series.bars(), symbol: &market.0, timeframe: &market.1, live, now_ms };
    let mut out = if whole { study.ind.compute(&ctx) } else { study.ind.update(&ctx) };
    study.stream = out.stream.take();
    let asked = Asked { alerts: std::mem::take(&mut out.alerts), fetch: std::mem::take(&mut out.fetch) };
    study.out = Arc::new(out);
    Some(asked)
}

/// Hands the chart what the shown studies drew, when it is not what it has or `changed`.
fn show_studies(cell: &mut Cell, changed: bool) {
    let next: Vec<(String, Arc<Output>)> = cell.studies.iter().filter(|s| s.visible).map(|s| (s.instance.clone(), s.out.clone())).collect();
    let now = &cell.view_state.studies;
    if changed || next.len() != now.len() || !next.iter().zip(now).all(|(a, b)| a.0 == b.0 && Arc::ptr_eq(&a.1, &b.1)) {
        cell.view_state.studies = next;
        cell.view_state.invalidate_base();
    }
}

impl App {
    /// Brings the studies of the charts on screen up to date. Hidden charts do nothing.
    pub(super) fn run_studies(&mut self, force_clock: bool) {
        let now = self.trading.now();
        for key in self.visible_charts() {
            let Some(cell) = self.cells.get_mut(&key) else { continue };
            // Waits for the frame that draws the new bars.
            if cell.live_dirty {
                continue;
            }
            // A comparison symbol can only be found among all the account has.
            if self.feed_connected && !self.symbols_listed && cell.data_source == super::DataSource::Live {
                continue;
            }
            let live = cell.full.is_none();
            let mut changed = false;
            for i in 0..cell.studies.len() {
                let Some(cell) = self.cells.get_mut(&key) else { break };
                if !cell.studies[i].visible || cell.engine.series.bars().is_empty() {
                    continue;
                }
                let clock = force_clock && live && descriptor(cell.studies[i].type_id).is_some_and(|d| d.clock);
                if let Some(asked) = run(cell, i, live, now, clock) {
                    changed = true;
                    self.answer(&key, i, asked);
                }
            }
            let Some(cell) = self.cells.get_mut(&key) else { continue };
            show_studies(cell, changed);
        }
    }

    /// Alerts are told; comparison bars come from the demo data at once or from the terminal.
    fn answer(&mut self, key: &ChartKey, i: usize, mut asked: Asked) {
        // A supplied answer can ask once more (the higher timeframe); never without end.
        for _ in 0..4 {
            for text in std::mem::take(&mut asked.alerts) {
                self.study_alert(text);
            }
            let fetches = std::mem::take(&mut asked.fetch);
            if fetches.is_empty() {
                return;
            }
            for fetch in fetches {
                let requests: Vec<Request> = fetch.requests.iter().map(|r| Request { symbol: self.served(&self.cells[key].engine.symbol.ticker, &r.symbol), ..r.clone() }).collect();
                let cell = &self.cells[key];
                if cell.data_source == super::DataSource::Demo || super::reference::is_custom() {
                    let bars = requests.iter().map(demo_answer).collect();
                    let instance = cell.studies[i].instance.clone();
                    if let Some(more) = self.supply(key, &instance, fetch.id, bars) {
                        asked.alerts.extend(more.alerts);
                        asked.fetch.extend(more.fetch);
                    }
                } else {
                    let instance = cell.studies[i].instance.clone();
                    self.send(FeedCommand::Fetch { key: key.clone(), instance, id: fetch.id, requests });
                }
            }
        }
    }

    /// The symbol as this account names it; empty when nothing serves it, which answers no bars.
    pub(super) fn served(&self, chart: &str, wanted: &str) -> String {
        if wanted.is_empty() {
            return chart.to_string();
        }
        let listed: Vec<&str> = if super::reference::is_custom() {
            super::reference::fixture()["symbols"].as_array().into_iter().flatten().filter_map(|s| s["ticker"].as_str()).collect()
        } else if self.feed_symbols.is_empty() && self.feed_connected {
            return wanted[symbols::prefix(wanted).len()..].to_string();
        } else if self.feed_symbols.is_empty() {
            DEMO_SYMBOLS.iter().map(|s| s.ticker).collect()
        } else {
            self.feed_symbols.iter().map(|s| s.name.as_str()).collect()
        };
        let ticker = &wanted[symbols::prefix(wanted).len()..];
        symbols::equivalent_ticker(ticker, &listed).map_or_else(String::new, str::to_string)
    }

    fn supply(&mut self, key: &ChartKey, instance: &str, id: u64, mut answers: Vec<Vec<Ohlcv>>) -> Option<Asked> {
        let now = self.trading.now();
        let cell = self.cells.get_mut(key)?;
        let i = cell.studies.iter().position(|s| s.instance == instance)?;
        let live = cell.full.is_none();
        // In replay nothing after the position: comparison bars are cut like the chart's own.
        if let Some(end) = cell.cut.as_ref().filter(|_| !live).map(|c| c.0) {
            let span = timeframe_to_ms(&cell.engine.timeframe);
            for bars in &mut answers {
                let step = bars.windows(2).map(|w| w[1].time_ms - w[0].time_ms).min().unwrap_or(span);
                *bars = cut_at(bars, step, end);
            }
        }
        let newest = answers.iter().filter_map(|b| b.last()).map(|b| b.time_ms).max();
        let ctx = context(cell, live, now);
        // The borrow of the bars ends before the study changes.
        let (bars, symbol, timeframe) = (ctx.bars.to_vec(), ctx.symbol.to_string(), ctx.timeframe.to_string());
        let study = &mut cell.studies[i];
        study.supplied_to = study.supplied_to.max(newest);
        study.ind.supply(&Context { bars: &bars, symbol: &symbol, timeframe: &timeframe, live, now_ms: now }, id, answers);
        run(cell, i, live, now, true)
    }

    /// The terminal's answer to a fetch.
    pub(super) fn study_bars(&mut self, key: ChartKey, instance: String, id: u64, bars: Vec<Vec<Ohlcv>>) {
        let Some(asked) = self.supply(&key, &instance, id, bars) else { return };
        let Some(cell) = self.cells.get_mut(&key) else { return };
        show_studies(cell, true);
        if let Some(i) = self.cells[&key].studies.iter().position(|s| s.instance == instance) {
            self.answer(&key, i, asked);
        }
    }

    /// A live bar of a market some study follows. True when one took it.
    pub(super) fn stream_to_studies(&mut self, symbol: &str, tf: &str, bar: Ohlcv) -> bool {
        let mut taken = false;
        for cell in self.cells.values_mut() {
            if cell.full.is_some() {
                continue;
            }
            for study in &mut cell.studies {
                if study.stream.as_ref().is_some_and(|r| r.symbol == symbol && zentra_core::normalize_timeframe(&r.timeframe) == tf) {
                    study.ind.stream_bar(bar);
                    // Draws with the next run.
                    study.seen = study.seen.take().map(|s| Seen { last: None, ..s });
                    taken = true;
                }
            }
        }
        taken
    }

    fn study_alert(&mut self, text: String) {
        if self.trading.display.notify && !self.demo {
            super::sound::notify("Zentra", &text);
        }
        self.notice = Some(text);
    }

    /// Whether a study on screen wants an update every second.
    pub(super) fn studies_need_clock(&self) -> bool {
        self.visible_charts().iter().filter_map(|k| self.cells.get(k)).any(|c| c.full.is_none() && c.studies.iter().any(|s| s.visible && descriptor(s.type_id).is_some_and(|d| d.clock)))
    }

    pub(super) fn add_study(&mut self, type_id: &str) -> bool {
        let Some(desc) = descriptor(type_id) else { return false };
        let cell: &mut Cell = self;
        if !desc.multi_instance && cell.studies.iter().any(|s| s.type_id == desc.type_id) {
            return false;
        }
        let study = Study::new(instance_id(), desc, default_inputs(&(desc.inputs)()), true, &cell.engine.timeframe);
        cell.stack(&study.instance.clone(), over_candles(desc.type_id));
        cell.studies.push(study);
        true
    }
}

/// Two studies paint on a sheet of their own, over the candles.
pub(super) fn over_candles(type_id: &str) -> bool {
    matches!(type_id, "macros" | "desktop.session-volume-profile")
}

/// The bars that had happened before `end`; the one still forming shows its open.
pub fn cut_at(bars: &[Ohlcv], step: i64, end: i64) -> Vec<Ohlcv> {
    let tf = format!("{}", (step / 60_000).max(1));
    cut_bars(bars, &tf, end, &[])
}

pub fn demo_answer(r: &Request) -> Vec<Ohlcv> {
    if r.symbol.is_empty() {
        return Vec::new();
    }
    let tf = zentra_core::normalize_timeframe(&r.timeframe);
    let mut bars = if super::reference::is_custom() { super::reference::bars(&r.symbol, &tf) } else { generate_demo_bars(&r.symbol, &tf, r.limit.clamp(300, 5000)) };
    bars.retain(|b| r.to.is_none_or(|to| b.time_ms <= to) && r.from.is_none_or(|from| b.time_ms >= from));
    // As the terminal: the newest `limit`.
    if r.limit > 0 && r.from.is_none() {
        bars.drain(..bars.len().saturating_sub(r.limit));
    }
    bars
}

/// Study instances by saved entry, keeping those that stay.
pub fn apply(cell: &mut Cell, wanted: &[Value]) {
    let mut old: HashMap<&'static str, Vec<Study>> = HashMap::new();
    for s in cell.studies.drain(..).rev() {
        old.entry(s.type_id).or_default().push(s);
    }
    for entry in wanted {
        let Some(desc) = entry["id"].as_str().and_then(descriptor) else { continue };
        let inputs = inputs_from(desc, &entry["inputs"]);
        let visible = entry["visible"].as_bool().unwrap_or(true);
        let study = match old.get_mut(desc.type_id).and_then(Vec::pop) {
            Some(mut s) => {
                s.set_inputs(inputs);
                s.visible = visible;
                s
            }
            None => Study::new(instance_id(), desc, inputs, visible, &cell.engine.timeframe),
        };
        cell.studies.push(study);
    }
}

