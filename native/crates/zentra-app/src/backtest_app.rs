//! The Backtest panel: its setup, the run on the job thread, the results on view and the files
//! it writes.

use std::any::Any;
use iced::futures::{Stream, StreamExt};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::Task;
use iced::futures::channel::mpsc::{UnboundedReceiver, unbounded};
use serde_json::{Value, json};
use zentra_algo::live_simulation::LiveBatch;
use zentra_algo::compare::MAX_COMPARED;
use zentra_algo::export::{self, CompareRow, ComparisonPayload, ExportPayload, SweepRow};
use zentra_algo::oos::{Cut, OverfitRules, SPLIT_STRIDE, Spans, SplitCheck, check_run, neighbor_median};
use zentra_algo::pool::{BacktestPool, RunDetail, script_schema};
use zentra_algo::script::{InputSpec, Inputs};
use zentra_algo::sweep::{MAX_SWEEP_COMBINATIONS, RankBy, rank_runs, sweep_count};
use zentra_algo::sweep_filter::{SweepFilter, best_per_symbol, filter_and_rank};
use zentra_core::timeframe_to_ms;
use zentra_indicators::symbols::served_symbol;
use zentra_journal::time::{self, Zone};

use super::backtest_job::{Worker, Data, Event, Job, MarketRun, NOT_CONNECTED, Outcome, Progress, RunJob, Runner, Script, StrategyResult, TerminalBars, detail_request, display_symbol, tf_label};
use super::backtest_settings::{PRESETS, PRESETS_KEY, Preset, Saved, SETTINGS_KEY, Settings, Tab, delete_preset, presets_of, save_preset};
use super::script_store::{SavedScript, is_strategy};
use super::{App, Message, RightPanel};
use super::i18n::msg;

/// Runs above this many are warned about.
pub use zentra_algo::sweep::WARN_RUNS;

/// The strategy of the reference pictures.
pub const REFERENCE_STRATEGY: &str = include_str!("backtest_reference.js");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Strategies,
    Markets,
    Props,
    Optimize,
    Oos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    Symbols,
    Timeframes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SweepView {
    #[default]
    All,
    Best,
    Matrix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Xlsx,
    Html,
    Xml,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::Xlsx, Format::Html, Format::Xml];

    pub fn ext(self) -> &'static str {
        match self {
            Format::Xlsx => "xlsx",
            Format::Html => "html",
            Format::Xml => "xml",
        }
    }
}

/// A field typed as text; it is saved whenever the text reads as a value.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Field {
    Input(String, String),
    Prop(String),
    /// Strategy, input, `from` / `to` / `step`.
    Range(String, String, &'static str),
    From,
    To,
    /// A sweep table filter.
    Filter(&'static str),
}

/// `20000` as `20,000`.
pub fn grouped(n: f64) -> String {
    let digits = format!("{n:.0}");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 && c.is_ascii_digit() {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub const TIMEFRAMES: [&str; 12] = ["1", "3", "5", "15", "30", "45", "60", "120", "180", "240", "D", "W"];

#[derive(Debug, Clone)]
pub enum BacktestMsg {
    OpenSetup(Section),
    /// Keep the edits, then run.
    CloseSetup(bool, bool),
    Section(Section),
    Pick(String, bool),
    Expand(String),
    Edit(String),
    Typed(Field, String),
    /// An input of a strategy (`Some`) or a property.
    Value(Option<String>, String, Value),
    ResetInputs(String),
    Range(&'static str),
    SweepOn(String, bool),
    Choice(String, String, Value),
    OwnSize(bool),
    OosOn(bool),
    OosShare(f32),
    Picker(Option<Picker>),
    Search(String),
    Symbol(Option<String>),
    Timeframe(Option<String>),
    ApplyPreset(String, String),
    Presets(Option<String>),
    DeletePreset(String, String),
    /// Strategy and the run whose inputs are saved (`None`: the current inputs).
    SaveAs(String, Option<String>),
    PresetName(String),
    PresetSave,
    PresetCancel,
    Run,
    Stop,
    Job(Event),
    Schema(String, Vec<InputSpec>),
    Tab(Tab),
    Full,
    View(String),
    ViewMenu(bool),
    SweepView(SweepView),
    Rank(RankBy),
    Limit(usize),
    Filters(bool),
    FilterSymbol(Option<String>),
    FilterTimeframe(Option<String>),
    ProfitableOnly(bool),
    ResetFilters,
    Select(String),
    /// Which select of the panel lies open.
    OpenSelect(Option<String>),
    ExportMenu(bool),
    Export(bool, Format),
    Exported(Result<String, String>),
    /// An input of the result views.
    Results(Action),
    /// A frame of the result views' animation.
    Tick,
}

/// What a result view's input does. The views belong to the interface, which this module does
/// not name, so their message carries its own handling.
#[derive(Clone)]
pub struct Action(pub Arc<Handler>);

type Handler = dyn Fn(&mut App) -> Task<Message> + Send + Sync;

impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Action")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub text: String,
    pub kind: Kind,
}

pub struct Setup {
    pub section: Section,
    /// The settings as they were, put back on cancel.
    snapshot: Settings,
    pub picker: Option<Picker>,
    pub search: String,
}

pub struct SavePreset {
    pub strategy: String,
    pub run: Option<String>,
    pub name: String,
}

#[derive(Default)]
pub struct BacktestUi {
    pub settings: Settings,
    saved: Saved,
    presets_file: Saved,
    pub presets: Value,
    pub full: bool,
    pub setup: Option<Setup>,
    /// The strategy whose inputs are open in Setup.
    pub expanded: Option<String>,
    pub drafts: HashMap<Field, String>,
    pub preset_list: Option<String>,
    pub save_preset: Option<SavePreset>,
    /// Input lists by script source.
    pub schemas: HashMap<String, Vec<InputSpec>>,
    asked: Vec<String>,

    runner: Runner,
    pub(crate) number: u64,
    cancel: Arc<AtomicBool>,
    replies: Option<std::sync::mpsc::Sender<super::backtest_job::BarsReply>>,
    pub running: Option<Progress>,
    /// The setup the running job took.
    running_key: String,
    started_ms: i64,

    pub results: Vec<StrategyResult>,
    /// The strategy on view and its run on view.
    pub view: Option<String>,
    pub active: Option<String>,
    /// Counts finished runs.
    pub serial: u64,
    /// What the result views borrow, built by the interface from the fields above and dropped
    /// whenever they change.
    pub views: OnceCell<Box<dyn Any>>,
    /// What the result views remember.
    pub views_state: OnceCell<Box<dyn Any>>,
    /// The next frame of the result views, while one of them moves.
    pub ticking: Option<Action>,
    pub open_select: Option<String>,
    /// Where a reference picture has its page scrolled to.
    pub scroll: f32,
    /// The sweep batch the live simulation has not taken yet, with its capital.
    pub live: Option<(f64, LiveBatch)>,
    /// Hands `live` to the result views; the interface sets it.
    pub live_hook: OnceCell<fn(&mut App)>,
    pub status: Status,
    done: Status,
    tested: String,
    pub view_menu: bool,
    pub export_menu: bool,
    pub sweep_view: SweepView,
    pub filter: Option<SweepFilter>,
    pub filters_open: bool,
}

impl BacktestUi {
    pub fn new(dir: Option<PathBuf>) -> Self {
        let (saved, value, error) = Saved::open(dir.clone(), SETTINGS_KEY);
        let (presets_file, presets, preset_error) = Saved::open(dir, PRESETS_KEY);
        let status = error.or(preset_error).map(|text| Status { text, kind: Kind::Error }).unwrap_or_default();
        BacktestUi { settings: Settings::read(&value), saved, presets_file, presets, status, ..Default::default() }
    }

    pub fn save(&mut self) {
        if let Err(e) = self.saved.write(&self.settings.write()) {
            self.status = Status { text: e, kind: Kind::Error };
        }
    }

    fn save_presets(&mut self) {
        if let Err(e) = self.presets_file.write(&self.presets) {
            self.status = Status { text: e, kind: Kind::Error };
        }
    }

    pub fn result(&self) -> Option<&StrategyResult> {
        self.results.iter().find(|r| Some(&r.id) == self.view.as_ref())
    }

    pub fn run(&self) -> Option<&MarketRun> {
        self.result()?.runs.iter().find(|r| Some(r.key()) == self.active)
    }

    pub fn filter(&self) -> SweepFilter {
        self.filter.clone().unwrap_or_else(|| SweepFilter::new(self.settings.rank_by))
    }

    /// Whether the last run tried more than one set of inputs or market.
    pub fn swept(&self) -> bool {
        self.result().is_some_and(|r| r.total > 1 || r.runs.len() > 1)
    }

    /// A run's out-of-sample check, when the run had one.
    pub fn check(&self, result: &StrategyResult, run: &MarketRun) -> Option<SplitCheck> {
        let split = result.split?;
        let figures = run.figures.split.as_ref()?;
        let neighbors = result.split_stats.get(&run.market()).and_then(|s| neighbor_median(s, &result.axes, run.index as usize, SPLIT_STRIDE));
        Some(check_run(figures, Spans { is: (split - result.from) as f64, oos: (result.to - split) as f64 }, neighbors, &self.settings.rules))
    }

    /// The sweep table's rows, and how many runs match the filters.
    pub fn sweep_rows(&self) -> (Vec<MarketRun>, usize) {
        let Some(result) = self.result() else { return Default::default() };
        let filter = self.filter();
        let (mut matched, _) = filter_and_rank(&result.runs, &filter);
        let count = matched.len();
        if self.sweep_view == SweepView::Best {
            matched = best_per_symbol(&matched);
        }
        if result.split.is_some() && self.settings.hide_overfit {
            matched.retain(|r| self.check(result, r).is_none_or(|c| c.cut.is_none()));
        }
        if self.sweep_view == SweepView::All && filter.limit > 0 {
            matched.truncate(filter.limit);
        }
        (matched, count)
    }

    /// Drops what the result views borrow.
    fn refresh(&mut self) {
        self.views = OnceCell::new();
    }

    /// The report of the run on view.
    pub fn detail(&self) -> Option<&Arc<RunDetail>> {
        let run = self.run()?;
        self.result()?.details.get(&run.key())
    }

    /// Puts a strategy's results on view: its best run.
    fn show(&mut self, id: &str) {
        let Some(result) = self.results.iter().find(|r| r.id == id) else { return };
        self.view = Some(id.to_string());
        self.active = result.runs.first().map(MarketRun::key);
        self.refresh();
    }
}

/// The scroll position shared by the pages under the setup row.
pub const PAGE: &str = "backtest-page";

/// What a job sends, then that its channel closed.
pub(crate) fn job_events(number: u64, rx: UnboundedReceiver<Event>) -> impl Stream<Item = Event> {
    rx.chain(iced::futures::stream::once(async move { Event::Closed(number) }))
}

fn job_task(number: u64, rx: UnboundedReceiver<Event>) -> Task<Message> {
    Task::run(job_events(number, rx), |e| Message::Backtest(BacktestMsg::Job(e)))
}

/// The best run of each market, in market order.
pub fn best_of_markets(result: &StrategyResult) -> impl Iterator<Item = &MarketRun> {
    result.symbols.iter().flat_map(move |s| result.timeframes.iter().filter_map(move |t| result.runs.iter().find(|r| &r.symbol == s && &r.timeframe == t)))
}

pub fn cut_label(cut: Cut, rules: &OverfitRules) -> String {
    match cut {
        Cut::Few => msg("backtest.cut.few", "Too few trades").into(),
        Cut::IsLoss => msg("backtest.cut.is_loss", "Loses in sample").into(),
        Cut::OosLoss => msg("backtest.cut.oos_loss", "OOS PF < {}").replace("{}", &rules.min_oos_pf.to_string()),
        Cut::Fades => msg("backtest.cut.fades", "OOS keeps < {}%").replace("{}", &(rules.min_keep * 100.0).round().to_string()),
        Cut::Peak => msg("backtest.cut.peak", "Lone peak").into(),
    }
}

pub fn value_text(v: &Value) -> String {
    match v {
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), |f| f.to_string()),
        other => other.to_string(),
    }
}

/// `from`..`to` of the setup at `now`, in the computer's days.
pub fn range_of(s: &Settings, now: i64, zone: Zone) -> (i64, i64) {
    const DAY: i64 = time::DAY;
    let offset = zone(now);
    let local = now + offset;
    let (y, m, d) = time::civil_from_days(local.div_euclid(DAY));
    let months = PRESETS.iter().find(|p| p.0 == s.preset).map_or(3, |p| p.1);
    if months > 0 {
        let m = y * 12 + m - 1 - months;
        // A day past the month's end rolls into the next, as dates do.
        let day = time::days_from_civil(m.div_euclid(12), m.rem_euclid(12) + 1, 1) + d - 1;
        return (day * DAY + local.rem_euclid(DAY) - offset, now);
    }
    if months < 0 {
        return (time::days_from_civil(y, 1, 1) * DAY - offset, now);
    }
    let day = |text: &Option<String>| text.as_deref().and_then(parse_day).map(|d| d * DAY - offset);
    let from = day(&s.from).unwrap_or(now - 90 * DAY);
    let to = day(&s.to).map_or(now, |d| d + DAY - 1);
    (from.min(to), from.max(to))
}

/// Days since 1970 of a `YYYY-MM-DD`.
fn parse_day(text: &str) -> Option<i64> {
    let mut parts = text.trim().split('-');
    let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || (y.len(), m.len(), d.len()) != (4, 2, 2) {
        return None;
    }
    let (y, m, d) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    let days = time::days_from_civil(y, m, d);
    ((1..=12).contains(&m) && time::civil_from_days(days) == (y, m, d)).then_some(days)
}

pub fn iso_day(t: i64, zone: Zone) -> String {
    let (y, m, d) = time::civil_from_days(time::local_day(t, zone));
    format!("{y:04}-{m:02}-{d:02}")
}

/// A file to write: where, and what makes its bytes.
type Export = (PathBuf, Box<dyn FnOnce() -> Vec<u8> + Send>);

/// The written file's name.
fn write_file((path, bytes): Export) -> Result<String, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    std::fs::write(&path, bytes()).map(|()| name).map_err(|e| format!("{}: {e}", path.display()))
}

impl App {
    pub(crate) fn backtest_strategies(&self) -> Vec<&SavedScript> {
        self.scripts.list().into_iter().filter(|s| is_strategy(&s.source)).collect()
    }

    /// The picked strategies that still exist, in pick order.
    pub fn backtest_picked(&self) -> Vec<String> {
        self.backtest.settings.strategies.iter().filter(|id| self.scripts.get(id).is_some_and(|s| is_strategy(&s.source))).cloned().collect()
    }

    pub fn backtest_symbols(&self) -> Vec<String> {
        let saved = &self.backtest.settings.symbols;
        if saved.is_empty() {
            return vec![self.engine.symbol.ticker.clone()];
        }
        let listed: Vec<&str> = self.feed_symbols.iter().map(|s| s.name.as_str()).collect();
        let mut out: Vec<String> = Vec::new();
        for s in saved {
            // A name saved on another account runs as this account names it.
            let served = served_symbol(s, &listed, |x| listed.iter().find(|l| l.eq_ignore_ascii_case(x)).map(|l| l.to_string())).unwrap_or_else(|| s.clone());
            if !out.contains(&served) {
                out.push(served);
            }
        }
        out
    }

    pub fn backtest_timeframes(&self) -> Vec<String> {
        let saved = &self.backtest.settings.timeframes;
        if saved.is_empty() { vec![self.engine.timeframe.clone()] } else { saved.clone() }
    }

    pub fn backtest_range(&self) -> (i64, i64) {
        range_of(&self.backtest.settings, self.trading.now(), self.journal_zone())
    }

    fn schema_of(&self, id: &str) -> &[InputSpec] {
        self.scripts.get(id).and_then(|s| self.backtest.schemas.get(&s.source)).map_or(&[], |v| v)
    }

    /// Combinations of one strategy on one market.
    pub fn backtest_combos(&self, id: &str) -> f64 {
        sweep_count(&self.backtest.settings.axes(id, self.schema_of(id)))
    }

    pub fn backtest_total(&self) -> f64 {
        let markets = (self.backtest_symbols().len() * self.backtest_timeframes().len()) as f64;
        markets * self.backtest_picked().iter().map(|id| self.backtest_combos(id)).sum::<f64>()
    }

    /// What the last run's results answer to.
    fn backtest_key(&self) -> String {
        let s = &self.backtest.settings;
        let ids = self.backtest_picked();
        let scripts: Vec<Value> = ids.iter().map(|id| json!([id, self.scripts.get(id).map(|s| &s.source), s.inputs_of(id), s.sweep.get(id)])).collect();
        let dates = (s.preset == "custom").then(|| (s.from.clone(), s.to.clone()));
        json!([scripts, s.props, s.oos_on, s.oos_pct, self.backtest_symbols(), self.backtest_timeframes(), s.preset, dates]).to_string()
    }

    /// Point the panel at one strategy on one market with these inputs.
    #[allow(dead_code)] // for the agent tools and the strategy canvas
    pub fn queue_backtest(&mut self, strategy_id: &str, symbol: &str, timeframe: &str, inputs: Inputs) {
        let s = &mut self.backtest.settings;
        s.strategy = Some(strategy_id.into());
        s.strategies = vec![strategy_id.into()];
        s.recolor();
        s.symbols = vec![symbol.into()];
        s.timeframes = vec![timeframe.into()];
        s.set_inputs(strategy_id, inputs);
        self.backtest.save();
    }

    /// What an agent may read of the panel.
    #[allow(dead_code)] // for the agent tools
    pub fn backtest_state(&self) -> Value {
        let ui = &self.backtest;
        let results: Vec<Value> = ui
            .results
            .iter()
            .map(|r| {
                let best = r.runs.first().map(|b| {
                    let f = &b.figures;
                    json!({"symbol": b.symbol, "timeframe": b.timeframe, "inputs": b.inputs, "net": f.net, "profitFactor": f.profit_factor, "winRate": f.win_rate, "maxDrawdown": f.max_drawdown, "trades": f.trades})
                });
                json!({"strategyId": r.id, "name": r.name, "totalTested": r.total, "from": r.from, "to": r.to, "best": best, "notes": r.notes})
            })
            .collect();
        json!({
            "running": ui.running.as_ref().map(|p| json!({"done": p.done, "total": p.total, "label": p.label})),
            "status": ui.status.text,
            "strategies": self.backtest_picked(),
            "symbols": self.backtest_symbols(),
            "timeframes": self.backtest_timeframes(),
            "results": results,
        })
    }

    /// The script a Backtest button asked for, and the input lists the panel still lacks.
    pub(crate) fn backtest_after(&mut self) -> Task<Message> {
        if self.right_panel != RightPanel::Backtest {
            return Task::none();
        }
        if let Some(id) = self.backtest_request.take() {
            self.backtest_pick(&id, true);
            self.backtest.show(&id);
        }
        if self.backtest_picked().is_empty()
            && let Some(first) = self.backtest_strategies().first().map(|s| s.id.clone())
        {
            self.backtest_pick(&first, true);
        }
        let wanted: Vec<String> = self.backtest_picked().iter().chain(self.backtest.expanded.iter()).filter_map(|id| self.scripts.get(id)).map(|s| s.source.clone()).collect();
        let mut tasks = Vec::new();
        for source in wanted {
            if self.backtest.schemas.contains_key(&source) || self.backtest.asked.contains(&source) {
                continue;
            }
            self.backtest.asked.push(source.clone());
            let work = move || {
                let schema = zentra_script::compiler(source.as_str())().map(|c| script_schema(c.as_ref())).unwrap_or_default();
                (source, schema)
            };
            tasks.push(Task::perform(async move { tokio::task::spawn_blocking(work).await.unwrap_or_default() }, |(s, i)| Message::Backtest(BacktestMsg::Schema(s, i))));
        }
        Task::batch(tasks)
    }

    fn backtest_pick(&mut self, id: &str, on: bool) {
        if !self.scripts.get(id).is_some_and(|s| is_strategy(&s.source)) {
            return;
        }
        let mut ids = self.backtest_picked();
        if on {
            if !ids.iter().any(|x| x == id) {
                if ids.len() >= MAX_COMPARED {
                    return;
                }
                ids.push(id.into());
            }
            self.backtest.settings.strategy = Some(id.into());
        } else {
            ids.retain(|x| x != id);
            if self.backtest.settings.strategy.as_deref() == Some(id) {
                self.backtest.settings.strategy = ids.first().cloned();
            }
        }
        self.backtest.settings.strategies = ids;
        self.backtest.settings.recolor();
        self.backtest.save();
    }

    /// Stops the run; what it still sends is dropped.
    fn backtest_cancel(&mut self) {
        self.backtest.cancel.store(true, Ordering::Relaxed);
        self.backtest.number += 1;
        self.backtest.replies = None;
        self.backtest.running = None;
        self.backtest_live();
    }

    /// Feeds the live simulation, or ends it when no run is on.
    fn backtest_live(&mut self) {
        if let Some(hook) = self.backtest.live_hook.get() {
            hook(self);
        }
    }

    /// What Run would test now; a refused run says why in the status line.
    pub(crate) fn backtest_job(&mut self, data: Option<Data>) -> Option<RunJob> {
        let ids = self.backtest_picked();
        if ids.is_empty() {
            return None;
        }
        let symbols = self.backtest_symbols();
        let timeframes = self.backtest_timeframes();
        if !self.backtest.settings.symbols.is_empty() {
            self.backtest.settings.symbols = symbols.clone();
        }
        if let Some(over) = ids.iter().map(|id| self.backtest_combos(id)).find(|&n| n > MAX_SWEEP_COMBINATIONS as f64 || n.is_nan()) {
            let text = msg("backtest.too_many", "{} combinations; at most 100,000. Narrow the sweep.").replace("{}", &grouped(over));
            self.backtest.status = Status { text, kind: Kind::Error };
            return None;
        }
        self.backtest_cancel();
        let mut replies = None;
        let data = match data {
            Some(data) => data,
            None if self.trading.fixed_clock() => Data::Reference,
            None if self.demo || self.offline => Data::Demo,
            None => match self.feed_tx.clone().filter(|_| self.feed_connected) {
                Some(commands) => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    replies = Some(tx);
                    Data::Terminal { commands, replies: rx }
                }
                None => {
                    self.backtest.status = Status { text: NOT_CONNECTED.into(), kind: Kind::Error };
                    return None;
                }
            },
        };
        let (from, to) = self.backtest_range();
        let now = self.trading.now();
        let zone = self.journal_zone();
        let scripts = ids.iter().filter_map(|id| self.scripts.get(id)).map(|s| Script { id: s.id.clone(), name: s.name.clone(), source: s.source.clone() }).collect();
        let job = RunJob { settings: self.backtest.settings.clone(), scripts, symbols, timeframes, from, to, now, zone, data };
        let key = self.backtest_key();
        let ui = &mut self.backtest;
        ui.cancel = Arc::new(AtomicBool::new(false));
        ui.replies = replies;
        ui.running = Some(Progress { done: 0, total: 0, label: String::new(), live: LiveBatch::default(), capital: 0.0 });
        ui.running_key = key;
        ui.started_ms = now;
        ui.save();
        Some(job)
    }

    /// Starts a run and gives what it sends.
    pub(crate) fn backtest_start(&mut self, data: Option<Data>) -> Option<UnboundedReceiver<Event>> {
        let job = self.backtest_job(data)?;
        let (tx, rx) = unbounded();
        let ui = &mut self.backtest;
        ui.runner.start(ui.number, Job::Run(Box::new(job)), ui.cancel.clone(), tx);
        // Its charts grow while the sweep runs.
        ui.settings.tab = Tab::Simulation;
        Some(rx)
    }

    /// Runs on this thread, for the reference pictures and tests.
    pub(crate) fn backtest_run_here(&mut self) {
        let Some(job) = self.backtest_job(None) else { return };
        let cancel = self.backtest.cancel.clone();
        let out = Worker::new(BacktestPool::default()).run(job, &cancel, &mut |_| {});
        if let Some(out) = out {
            self.backtest_event(Event::Done(self.backtest.number, out.map(Arc::new)));
        }
    }

    /// The screens of the reference pictures, over two made-up strategies.
    pub(crate) fn backtest_screen(&mut self, name: &str) {
        self.right_panel = RightPanel::Backtest;
        if name == "60-backtest" {
            return;
        }
        for (id, title, source) in [("ema", "EMA cross", REFERENCE_STRATEGY.to_string()), ("slow", "EMA cross slow", REFERENCE_STRATEGY.replace("'slow', 30", "'slow', 60"))] {
            let mut script = SavedScript::new(title, &source);
            script.id = id.into();
            self.scripts.save(script, if id == "ema" { 2 } else { 1 });
        }
        self.backtest_pick("ema", true);
        let source = self.scripts.get("ema").map(|s| s.source.clone()).unwrap_or_default();
        let schema = zentra_script::compiler(source.as_str())().map(|c| script_schema(c.as_ref())).unwrap_or_default();
        self.backtest.schemas.insert(source, schema);
        let compare = name.starts_with("60-compare");
        if compare {
            self.backtest_pick("slow", true);
        }
        let checked = name.starts_with("60-sweep") || name.starts_with("60-oos-performance");
        if checked || matches!(name, "60-setup-optimize-on" | "60-setup-oos" | "60-setup-oos-on") {
            let cfg = self.backtest.settings.sweep_mut("ema");
            cfg["on"] = true.into();
            cfg["ranges"] = json!({"fast": {"from": 6, "to": 18, "step": 4}, "slow": {"from": 20, "to": 60, "step": 10}});
        }
        self.backtest.settings.oos_on = checked || name == "60-setup-oos-on";
        let section = match name {
            "60-setup-empty" | "60-setup-inputs" => Some(Section::Strategies),
            "60-setup-markets" => Some(Section::Markets),
            "60-setup-properties" => Some(Section::Props),
            "60-setup-optimize" | "60-setup-optimize-on" => Some(Section::Optimize),
            "60-setup-oos" | "60-setup-oos-on" => Some(Section::Oos),
            _ => None,
        };
        if let Some(section) = section {
            let _ = self.update_backtest(BacktestMsg::OpenSetup(section));
            if name == "60-setup-empty" {
                self.backtest.expanded = None;
            }
            return;
        }
        self.backtest_run_here();
        self.backtest.settings.tab = match name {
            _ if compare => Tab::Compare,
            _ if name.starts_with("60-sweep") => Tab::Sweep,
            _ if name.starts_with("60-trades") => Tab::Trades,
            _ if name.starts_with("60-report") || name.starts_with("60-simulation") => Tab::Simulation,
            _ => Tab::Performance,
        };
        self.backtest.full = name.contains("-full") || name == "60-export-menu";
        self.backtest.export_menu = name == "60-export-menu";
        // How far down the pictures that show the rest of a page are.
        self.backtest.scroll = match name {
            "60-compare-full-2" => 178.0,
            "60-performance-full-2" => 650.0,
            "60-performance-full-3" => 1322.0,
            "60-performance-full-4" | "60-export-menu" => 1348.0,
            "60-oos-performance-full-2" => 702.0,
            "60-sweep-docked" => 430.0,
            "60-sweep-full-2" => 407.0,
            "60-sweep-full-3" => 498.0,
            "60-simulation-full-end" => 70.0,
            _ => 0.0,
        };
    }

    fn backtest_run(&mut self) -> Task<Message> {
        match self.backtest_start(None) {
            Some(rx) => job_task(self.backtest.number, rx),
            None => Task::none(),
        }
    }

    /// A terminal's answer, or `u64::MAX` when it went away.
    pub(crate) fn backtest_bars(&mut self, number: u64, reply: Result<TerminalBars, String>) {
        if let Some(tx) = &self.backtest.replies {
            // A closed channel means the run is over.
            let _ = tx.send((number, reply));
        }
    }

    pub(crate) fn backtest_event(&mut self, event: Event) {
        self.backtest_apply(event);
        self.backtest_live();
    }

    fn backtest_apply(&mut self, event: Event) {
        let zone = self.journal_zone();
        let now = self.trading.now();
        let number = self.backtest.number;
        match event {
            Event::Progress(n, mut p) if n == number && self.backtest.running.is_some() => {
                let batch = std::mem::take(&mut p.live);
                if !batch.outcomes.is_empty() || !batch.curves.is_empty() {
                    self.backtest.live = Some((p.capital, batch));
                }
                self.backtest.running = Some(p);
            }
            Event::Done(n, out) if n == number => {
                let ui = &mut self.backtest;
                ui.running = None;
                ui.replies = None;
                match out {
                    Ok(out) => {
                        let took = (now - ui.started_ms).max(out.took_ms as i64);
                        ui.done = done_status(&out, took, now, zone);
                        ui.status = ui.done.clone();
                        ui.tested = std::mem::take(&mut ui.running_key);
                        let out = Arc::unwrap_or_clone(out);
                        ui.results = out.results;
                        let ids: Vec<String> = ui.results.iter().map(|r| r.id.clone()).collect();
                        let show = [ui.view.clone(), ui.settings.strategy.clone()].into_iter().flatten().find(|id| ids.contains(id)).or_else(|| ids.first().cloned());
                        let symbols: Vec<String> = ui.results.first().map(|r| r.symbols.clone()).unwrap_or_default();
                        let timeframes: Vec<String> = ui.results.first().map(|r| r.timeframes.clone()).unwrap_or_default();
                        if let Some(f) = &mut ui.filter {
                            f.symbols.retain(|s| symbols.contains(s));
                            f.timeframes.retain(|t| timeframes.contains(t));
                        }
                        ui.serial += 1;
                        ui.refresh();
                        if ids.len() >= 2 {
                            ui.settings.tab = Tab::Compare;
                        }
                        if let Some(id) = show {
                            ui.show(&id);
                        }
                        if ids.len() < 2 && ui.settings.tab == Tab::Compare || !ui.swept() && ui.settings.tab == Tab::Sweep {
                            ui.settings.tab = Tab::Performance;
                        }
                        ui.save();
                    }
                    Err(text) => ui.status = Status { text, kind: Kind::Error },
                }
            }
            // The job thread let go without an answer: it panicked.
            Event::Closed(n) if n == number && self.backtest.running.is_some() => {
                self.backtest.running = None;
                self.backtest.replies = None;
                self.backtest.status = Status { text: msg("backtest.job_died", "The backtest stopped unexpectedly. Run it again.").into(), kind: Kind::Error };
            }
            Event::Detail(n, strategy, key, detail) if n == number => match detail {
                Ok(detail) => {
                    let ui = &mut self.backtest;
                    if let Some(r) = ui.results.iter_mut().find(|r| r.id == strategy) {
                        keep_detail(r, key.clone(), detail);
                    }
                    if ui.view.as_deref() == Some(&strategy) {
                        ui.active = Some(key);
                        ui.refresh();
                    }
                }
                Err(text) => self.backtest.status = Status { text, kind: Kind::Error },
            },
            // From a stopped or replaced run.
            _ => {}
        }
    }

    /// Opens one run of the sweep; its report is worked out if the sweep did not keep it.
    fn backtest_select(&mut self, key: String) -> Task<Message> {
        let zone = self.journal_zone();
        let ui = &mut self.backtest;
        let Some(result) = ui.result() else { return Task::none() };
        if result.details.contains_key(&key) {
            ui.active = Some(key);
            ui.refresh();
            return Task::none();
        }
        let Some(run) = result.runs.iter().find(|r| r.key() == key) else { return Task::none() };
        if ui.running.is_some() {
            return Task::none();
        }
        let request = detail_request(result, run, ui.settings.rank_by, zone);
        let strategy = result.id.clone();
        let (tx, rx) = unbounded();
        ui.cancel = Arc::new(AtomicBool::new(false));
        ui.runner.start(ui.number, Job::Detail { strategy, key, request: Box::new(request) }, ui.cancel.clone(), tx);
        job_task(self.backtest.number, rx)
    }

    fn preset_score(&self, strategy: &str, key: &str) -> Option<(Inputs, Value)> {
        let result = self.backtest.results.iter().find(|r| r.id == strategy)?;
        let run = result.runs.iter().find(|r| r.key() == key)?;
        let cap = result.props.capital;
        let f = &run.figures;
        let pct = |v: f64| v / cap * 100.0;
        let mut score = json!({"symbol": run.symbol, "timeframe": run.timeframe, "netPct": pct(f.net), "profitFactor": f.profit_factor, "drawdownPct": pct(f.max_drawdown), "trades": f.trades});
        if let Some(split) = &f.split {
            score["isPct"] = pct(split.is.net).into();
            score["oosPct"] = pct(split.oos.net).into();
        }
        if let Some(check) = self.backtest.check(result, run) {
            score["holds"] = check.cut.is_none().into();
        }
        Some((run.inputs.clone(), score))
    }

    fn backtest_save_as(&mut self, strategy: String, run: Option<String>) {
        let Some(script) = self.scripts.get(&strategy) else { return };
        let name = match run.as_ref().and_then(|k| self.backtest.results.iter().find(|r| r.id == strategy)?.runs.iter().find(|r| &r.key() == k).map(|run| (run, k))) {
            Some((r, _)) => {
                let result = self.backtest.results.iter().find(|x| x.id == strategy);
                let swept: Vec<String> = result
                    .into_iter()
                    .flat_map(|x| x.axes.iter().take(3).filter_map(|a| r.inputs.get(a.key()).map(|v| format!("{} {}", title_of(&x.schema, a.key()), value_text(v)))))
                    .collect();
                let mut name = format!("{} {}", display_symbol(&r.symbol), tf_label(&r.timeframe));
                if !swept.is_empty() {
                    name = format!("{name} · {}", swept.join(", "));
                }
                name
            }
            None => {
                let (_, m, d) = time::civil_from_days(time::local_day(self.trading.now(), self.journal_zone()));
                format!("{} · {} {d}", script.name, time::short_month(m))
            }
        };
        self.backtest.save_preset = Some(SavePreset { strategy, run, name: name.chars().take(80).collect() });
    }

    fn backtest_preset_save(&mut self) {
        let Some(form) = &self.backtest.save_preset else { return };
        if form.name.trim().is_empty() {
            return;
        }
        let (strategy, run, name) = (form.strategy.clone(), form.run.clone(), form.name.trim().to_string());
        let (inputs, score) = match run.and_then(|k| self.preset_score(&strategy, &k)) {
            Some((inputs, score)) => (inputs, Some(score)),
            None => (self.backtest.settings.inputs_of(&strategy), None),
        };
        let now = self.trading.now();
        save_preset(&mut self.backtest.presets, &strategy, &name, &inputs, score, now);
        self.backtest.save_preset = None;
        self.backtest.save_presets();
        self.backtest.status = Status { text: msg("backtest.preset.saved", "Saved preset “{}”.").replace("{}", &name), kind: Kind::Info };
    }

    pub fn backtest_presets(&self, strategy: &str) -> Vec<Preset> {
        presets_of(&self.backtest.presets, strategy)
    }

    fn payload_of(&self, result: &StrategyResult, run: &MarketRun, detail: &RunDetail, sweep_runs: Vec<SweepRow>) -> ExportPayload {
        let inputs = result.schema.iter().filter_map(|i| run.inputs.get(&i.key).map(|v| (i.key.clone(), v.clone()))).collect();
        ExportPayload {
            strategy_name: result.name.clone(),
            symbol: display_symbol(&run.symbol).into(),
            timeframe: tf_label(&run.timeframe),
            from: run.first,
            to: run.to,
            report: detail.report.clone(),
            props: result.props.clone(),
            costs: detail.costs,
            inputs,
            swept_keys: result.axes.iter().map(|a| a.key().to_string()).collect(),
            sweep_runs,
        }
    }

    fn export_payload(&self) -> Option<ExportPayload> {
        let ui = &self.backtest;
        let result = ui.result()?;
        let run = ui.run()?;
        let detail = result.details.get(&run.key())?;
        let rows = if ui.swept() {
            filter_and_rank(&result.runs, &ui.filter())
                .0
                .iter()
                .map(|r| SweepRow { symbol: display_symbol(&r.symbol).into(), timeframe: tf_label(&r.timeframe), inputs: r.inputs.clone(), figures: r.figures.clone() })
                .collect()
        } else {
            Vec::new()
        };
        Some(self.payload_of(result, run, detail, rows))
    }

    /// Each strategy's best run on every market, and the full report of its best run overall.
    fn comparison_payload(&self) -> Option<ComparisonPayload> {
        let ui = &self.backtest;
        if ui.results.len() < 2 {
            return None;
        }
        let first = ui.results.first()?;
        let mut out = ComparisonPayload { from: first.from, to: first.to, rows: Vec::new(), reports: Vec::new() };
        for result in &ui.results {
            for run in best_of_markets(result) {
                out.rows.push(CompareRow {
                    strategy: result.name.clone(),
                    symbol: display_symbol(&run.symbol).into(),
                    timeframe: tf_label(&run.timeframe),
                    figures: run.figures.clone(),
                    capital: result.props.capital,
                    check: ui.check(result, run).map(|c| c.cut.map_or_else(|| msg("backtest.holds", "Holds up").into(), |cut| cut_label(cut, &ui.settings.rules))),
                });
            }
            if let Some(top) = result.runs.first()
                && let Some(detail) = result.details.get(&top.key())
            {
                out.reports.push(self.payload_of(result, top, detail, Vec::new()));
            }
        }
        Some(out)
    }

    /// Where files a user asks for go: Downloads, or the temporary folder in a demo.
    pub(crate) fn downloads_dir(&self) -> PathBuf {
        std::env::var_os("USERPROFILE").filter(|_| !self.demo).map(|home| PathBuf::from(home).join("Downloads")).unwrap_or_else(std::env::temp_dir)
    }

    fn export_of(&self, comparison: bool, format: Format) -> Option<Export> {
        let dir = self.downloads_dir();
        let created = self.trading.now();
        if comparison {
            let c = self.comparison_payload()?;
            let path = dir.join(export::comparison_filename(&c, format.ext()));
            return Some((
                path,
                Box::new(move || match format {
                    Format::Xlsx => export::comparison_xlsx(&c),
                    Format::Html => export::comparison_html(&c).into_bytes(),
                    Format::Xml => export::comparison_xml(&c, created).into_bytes(),
                }),
            ));
        }
        let p = self.export_payload()?;
        let path = dir.join(export::export_filename(&p, format.ext()));
        Some((
            path,
            Box::new(move || match format {
                Format::Xlsx => export::backtest_xlsx(&p),
                Format::Html => export::backtest_html(&p).into_bytes(),
                Format::Xml => export::backtest_xml(&p, created).into_bytes(),
            }),
        ))
    }

    /// Writes off the UI thread.
    fn backtest_export(&mut self, comparison: bool, format: Format) -> Task<Message> {
        self.backtest.export_menu = false;
        let Some(job) = self.export_of(comparison, format) else { return Task::none() };
        Task::perform(async move { tokio::task::spawn_blocking(move || write_file(job)).await.unwrap_or_else(|e| Err(e.to_string())) }, |r| Message::Backtest(BacktestMsg::Exported(r)))
    }

    pub(crate) fn update_backtest(&mut self, m: BacktestMsg) -> Task<Message> {
        if !matches!(m, BacktestMsg::OpenSelect(_) | BacktestMsg::Job(_) | BacktestMsg::Results(_) | BacktestMsg::Tick | BacktestMsg::Schema(..)) {
            self.backtest.open_select = None;
        }
        use BacktestMsg as M;
        match m {
            M::OpenSetup(section) => {
                let snapshot = self.backtest.settings.clone();
                self.backtest.drafts.clear();
                self.backtest.expanded = self.backtest.settings.strategy.clone();
                self.backtest.setup = Some(Setup { section, snapshot, picker: None, search: String::new() });
            }
            M::CloseSetup(keep, run) => {
                if let Some(setup) = self.backtest.setup.take()
                    && !keep
                {
                    self.backtest.settings = setup.snapshot;
                }
                self.backtest.drafts.clear();
                self.backtest.preset_list = None;
                self.backtest.save();
                if run {
                    return self.backtest_run();
                }
            }
            M::Section(section) => {
                if let Some(s) = &mut self.backtest.setup {
                    s.section = section;
                    s.picker = None;
                }
            }
            M::Pick(id, on) => {
                self.backtest_pick(&id, on);
                self.backtest.refresh();
            }
            M::Expand(id) => self.backtest.expanded = (self.backtest.expanded.as_ref() != Some(&id)).then_some(id),
            M::Edit(id) => {
                self.backtest.settings.strategy = Some(id);
                self.backtest.drafts.clear();
                self.backtest.save();
            }
            M::Typed(field, text) => self.backtest_typed(field, text),
            M::Value(scope, key, value) => {
                match scope {
                    Some(id) => {
                        let mut inputs = self.backtest.settings.inputs_of(&id);
                        inputs.insert(key, value);
                        self.backtest.settings.set_inputs(&id, inputs);
                    }
                    None => drop(self.backtest.settings.props.insert(key, value)),
                }
                self.backtest.save();
            }
            M::ResetInputs(id) => {
                self.backtest.drafts.clear();
                self.backtest.settings.set_inputs(&id, Inputs::new());
                self.backtest.save();
            }
            M::Range(preset) => {
                if preset == "custom" {
                    let (from, to) = self.backtest_range();
                    let zone = self.journal_zone();
                    let s = &mut self.backtest.settings;
                    s.from.get_or_insert_with(|| iso_day(from, zone));
                    s.to.get_or_insert_with(|| iso_day(to, zone));
                }
                self.backtest.drafts.remove(&Field::From);
                self.backtest.drafts.remove(&Field::To);
                self.backtest.settings.preset = preset.into();
                self.backtest.save();
            }
            M::SweepOn(id, on) => {
                self.backtest.settings.sweep_mut(&id)["on"] = on.into();
                self.backtest.save();
            }
            M::Choice(id, key, value) => {
                let cfg = self.backtest.settings.sweep_mut(&id);
                let mut picked = cfg["choices"][&key].as_array().cloned().unwrap_or_default();
                match picked.iter().position(|v| *v == value) {
                    Some(at) => drop(picked.remove(at)),
                    None => picked.push(value),
                }
                if let Some(choices) = cfg["choices"].as_object_mut() {
                    if picked.is_empty() {
                        choices.remove(&key);
                    } else {
                        choices.insert(key, picked.into());
                    }
                }
                self.backtest.save();
            }
            M::OwnSize(own) => {
                let props = &mut self.backtest.settings.props;
                if own {
                    props.remove("order_size");
                    props.remove("order_size_type");
                } else {
                    props.insert("order_size".into(), 0.1.into());
                    props.insert("order_size_type".into(), "Lots".into());
                }
                self.backtest.drafts.clear();
                self.backtest.save();
            }
            M::OosOn(on) => {
                self.backtest.settings.oos_on = on;
                self.backtest.save();
            }
            M::OosShare(pct) => {
                self.backtest.settings.oos_pct = (pct.round() as f64 / 100.0).clamp(0.1, 0.5);
                self.backtest.save();
            }
            M::Picker(picker) => {
                if let Some(s) = &mut self.backtest.setup {
                    s.picker = picker;
                    s.search.clear();
                }
            }
            M::Search(text) => {
                if let Some(s) = &mut self.backtest.setup {
                    s.search = text;
                }
            }
            M::Symbol(symbol) => {
                let list = &mut self.backtest.settings.symbols;
                match symbol {
                    None => list.clear(),
                    Some(s) => match list.iter().position(|x| display_symbol(x).eq_ignore_ascii_case(display_symbol(&s))) {
                        Some(at) => drop(list.remove(at)),
                        None => list.push(s),
                    },
                }
                self.backtest.save();
            }
            M::Timeframe(tf) => {
                let list = &mut self.backtest.settings.timeframes;
                match tf {
                    None => list.clear(),
                    Some(t) => match list.iter().position(|x| *x == t) {
                        Some(at) => drop(list.remove(at)),
                        None => {
                            list.push(t);
                            list.sort_by_key(|t| timeframe_to_ms(t));
                        }
                    },
                }
                self.backtest.save();
            }
            M::ApplyPreset(strategy, id) => {
                if let Some(p) = self.backtest_presets(&strategy).into_iter().find(|p| p.id == id) {
                    self.backtest.drafts.clear();
                    self.backtest.settings.set_inputs(&strategy, p.inputs);
                    self.backtest.preset_list = None;
                    self.backtest.save();
                    let name = self.scripts.get(&strategy).map(|s| s.name.clone()).unwrap_or_default();
                    let text = msg("backtest.preset.applied", "Applied preset “{}” to {}.").replacen("{}", &p.name, 1).replacen("{}", &name, 1);
                    self.backtest.status = Status { text, kind: Kind::Info };
                }
            }
            M::Presets(id) => self.backtest.preset_list = id,
            M::DeletePreset(strategy, id) => {
                delete_preset(&mut self.backtest.presets, &strategy, &id);
                self.backtest.save_presets();
            }
            M::SaveAs(strategy, run) => self.backtest_save_as(strategy, run),
            M::PresetName(name) => {
                if let Some(f) = &mut self.backtest.save_preset {
                    f.name = name;
                }
            }
            M::PresetSave => self.backtest_preset_save(),
            M::PresetCancel => self.backtest.save_preset = None,
            M::Run => return self.backtest_run(),
            M::Stop => {
                self.backtest_cancel();
                self.backtest.status = Status { text: msg("backtest.stopped", "Stopped.").into(), kind: Kind::Info };
            }
            M::Job(event) => self.backtest_event(event),
            M::Schema(source, schema) => drop(self.backtest.schemas.insert(source, schema)),
            M::Tab(tab) => {
                self.backtest.settings.tab = tab;
                self.backtest.save();
            }
            M::Full => self.backtest.full = !self.backtest.full,
            M::View(id) => {
                self.backtest.view_menu = false;
                self.backtest.show(&id);
            }
            M::ViewMenu(open) => self.backtest.view_menu = open,
            M::SweepView(view) => self.backtest.sweep_view = view,
            M::Rank(rank) => {
                self.backtest.settings.rank_by = rank;
                if let Some(f) = &mut self.backtest.filter {
                    f.rank_by = rank;
                }
                for r in &mut self.backtest.results {
                    r.runs = rank_runs(&r.runs, |x| &x.figures, rank);
                }
                self.backtest.save();
            }
            M::Limit(limit) => self.backtest_filter(|f| f.limit = limit),
            M::Filters(open) => self.backtest.filters_open = open,
            M::FilterSymbol(s) => self.backtest_filter(|f| toggle(&mut f.symbols, s)),
            M::FilterTimeframe(t) => self.backtest_filter(|f| toggle(&mut f.timeframes, t)),
            M::ProfitableOnly(on) => self.backtest_filter(|f| f.profitable_only = on),
            M::ResetFilters => {
                self.backtest.filter = None;
                self.backtest.drafts.retain(|f, _| !matches!(f, Field::Filter(_)));
            }
            M::Select(key) => return self.backtest_select(key),
            M::OpenSelect(id) => self.backtest.open_select = id,
            M::ExportMenu(open) => self.backtest.export_menu = open,
            M::Export(comparison, format) => return self.backtest_export(comparison, format),
            M::Exported(result) => {
                self.backtest.status = match result {
                    Ok(name) => Status { text: msg("backtest.exported", "Exported {}").replace("{}", &name), kind: Kind::Info },
                    Err(text) => Status { text, kind: Kind::Error },
                };
            }
            M::Results(action) => return (action.0)(self),
            M::Tick => {
                if let Some(action) = self.backtest.ticking.clone() {
                    return (action.0)(self);
                }
            }
        }
        Task::none()
    }

    /// The prop-firm levels of the Simulation tab are saved with the settings.
    pub(crate) fn backtest_prop(&mut self, on: bool, max_loss: f64, target1: f64, target2: f64) {
        let prop = &mut self.backtest.settings.prop;
        if (prop.on, prop.max_loss, prop.target1, prop.target2) != (on, max_loss, target1, target2) {
            (prop.on, prop.max_loss, prop.target1, prop.target2) = (on, max_loss, target1, target2);
            self.backtest.save();
        }
    }

    pub(crate) fn backtest_rules(&mut self, rules: OverfitRules) {
        self.backtest.settings.rules = rules;
        self.backtest.save();
        self.backtest.refresh();
    }

    pub(crate) fn backtest_hide_overfit(&mut self, on: bool) {
        self.backtest.settings.hide_overfit = on;
        self.backtest.save();
        self.backtest.refresh();
    }

    /// Opens one strategy's own report.
    pub(crate) fn backtest_focus(&mut self, id: &str) {
        self.backtest.show(id);
        self.backtest.settings.tab = Tab::Performance;
        self.backtest.save();
    }

    fn backtest_filter(&mut self, edit: impl FnOnce(&mut SweepFilter)) {
        let mut f = self.backtest.filter();
        edit(&mut f);
        self.backtest.filter = Some(f);
    }

    fn backtest_typed(&mut self, field: Field, text: String) {
        let number: Option<f64> = text.trim().parse().ok().filter(|n: &f64| n.is_finite());
        match &field {
            Field::Input(id, key) => {
                let spec = self.schema_of(id).iter().find(|i| &i.key == key);
                let value = match spec.map(|s| s.kind) {
                    Some(zentra_algo::script::InputType::Int) => number.map(|n| json!(n.round() as i64)),
                    Some(zentra_algo::script::InputType::Float) => number.map(|n| json!(n)),
                    _ => Some(json!(text)),
                };
                let within = spec.is_none_or(|s| number.is_none_or(|n| s.min.is_none_or(|m| n >= m) && s.max.is_none_or(|m| n <= m)));
                if let Some(value) = value.filter(|_| within) {
                    let mut inputs = self.backtest.settings.inputs_of(id);
                    inputs.insert(key.clone(), value);
                    self.backtest.settings.set_inputs(id, inputs);
                }
            }
            Field::Prop(key) => {
                if let Some(n) = number {
                    // A whole number stays whole in the saved file.
                    let value = if n.fract() == 0.0 && n.abs() < 1e15 { json!(n as i64) } else { json!(n) };
                    self.backtest.settings.props.insert(key.clone(), value);
                }
            }
            Field::Range(id, key, end) => {
                let cfg = self.backtest.settings.sweep_mut(id);
                if let Some(ranges) = cfg["ranges"].as_object_mut() {
                    let mut range = ranges.get(key).cloned().unwrap_or_else(|| json!({}));
                    match number {
                        Some(n) => range[*end] = n.into(),
                        None => drop(range.as_object_mut().map(|r| r.remove(*end))),
                    }
                    if range.as_object().is_some_and(|r| !r.is_empty()) {
                        ranges.insert(key.clone(), range);
                    } else {
                        ranges.remove(key);
                    }
                }
            }
            Field::From | Field::To => {
                if parse_day(&text).is_some() {
                    let s = &mut self.backtest.settings;
                    let day = Some(text.trim().to_string());
                    s.preset = "custom".into();
                    if field == Field::From { s.from = day } else { s.to = day }
                }
            }
            Field::Filter(name) => {
                let name = *name;
                self.backtest_filter(|f| match name {
                    "minTrades" => f.min_trades = number.map(|n| n.max(0.0) as u32),
                    "maxTrades" => f.max_trades = number.map(|n| n.max(0.0) as u32),
                    "minPf" => f.min_profit_factor = number,
                    "minWin" => f.min_win_rate_pct = number,
                    _ => f.max_drawdown = number,
                });
            }
        }
        self.backtest.drafts.insert(field, text);
        self.backtest.save();
    }

    /// The chart shows a trade, when it has the run's symbol.
    pub(crate) fn backtest_show_trade(&mut self, opened: i64, closed: i64) {
        let Some(symbol) = self.backtest.run().map(|r| display_symbol(&r.symbol).to_string()) else { return };
        if !self.engine.symbol.ticker.eq_ignore_ascii_case(&symbol) {
            return;
        }
        let bar = timeframe_to_ms(&self.engine.timeframe).max(60_000);
        let pad = (30 * bar).max((closed - opened) / 2);
        // The same request the Journal makes of the chart.
        self.journal_range = Some((self.engine.symbol.ticker.clone(), opened - pad, closed + pad));
    }
}

fn toggle(list: &mut Vec<String>, item: Option<String>) {
    match item {
        None => list.clear(),
        Some(x) => match list.iter().position(|y| *y == x) {
            Some(at) => drop(list.remove(at)),
            None => list.push(x),
        },
    }
}

/// A sweep's best reports stay; of the others opened, only the last few.
fn keep_detail(result: &mut StrategyResult, key: String, detail: Arc<RunDetail>) {
    const MOST_EXTRA: usize = 4;
    let markets = result.symbols.len() * result.timeframes.len();
    if result.details.len() >= markets + MOST_EXTRA {
        let best: Vec<String> = best_of_markets(result).map(MarketRun::key).collect();
        result.details.retain(|k, _| best.contains(k));
    }
    result.details.insert(key, detail);
}

pub fn title_of<'a>(schema: &'a [InputSpec], key: &'a str) -> &'a str {
    schema.iter().find(|i| i.key == key).map(|i| i.title.as_str()).filter(|t| !t.is_empty()).unwrap_or(key)
}

fn done_status(out: &Outcome, took_ms: i64, now: i64, zone: Zone) -> Status {
    let total: u64 = out.results.iter().map(|r| r.total).sum();
    let notes: usize = out.results.iter().map(|r| r.notes.len()).sum::<usize>() + usize::from(out.results.iter().any(|r| r.short_history));
    let refused = out.results.first().and_then(|r| r.details.get(&r.runs.first()?.key())).map_or(0, |d| d.refused.len());
    let mut text = msg("backtest.done", "Done").to_string();
    if out.results.len() > 1 {
        text += &format!(" · {}", msg("backtest.n_strategies", "{} strategies").replace("{}", &out.results.len().to_string()));
    }
    if total > 1 {
        text += &format!(" · {}", msg("backtest.n_runs", "{} runs").replace("{}", &grouped(total as f64)));
    }
    let took = if took_ms < 60_000 { format!("{} s", ((took_ms as f64 / 1000.0).round() as i64).max(1)) } else { format!("{} min", (took_ms as f64 / 60_000.0).round()) };
    let local = now + zone(now);
    text += &format!(" {} · {:02}:{:02}", msg("backtest.in_time", "in {}").replace("{}", &took), local.rem_euclid(time::DAY) / time::HOUR, local.rem_euclid(time::HOUR) / 60_000);
    if refused > 0 {
        text += &format!(" · {}", msg("backtest.n_refused", "{} orders refused").replace("{}", &refused.to_string()));
    }
    if !out.failed.is_empty() {
        text += &format!(" · {}", msg("backtest.n_failed", "{} failed").replace("{}", &out.failed.len().to_string()));
    }
    if notes > 0 {
        text += &format!(" · {}", msg("backtest.n_notes", "{} notes").replace("{}", &notes.to_string()));
    }
    let kind = if refused > 0 || !out.failed.is_empty() { Kind::Error } else if notes > 0 { Kind::Warn } else { Kind::Info };
    Status { text, kind }
}

/// Failures and notes of the last run, for the status line's tooltip.
pub fn notes_of(results: &[StrategyResult]) -> Vec<String> {
    let mut out: Vec<String> = results.iter().flat_map(|r| r.notes.iter().cloned()).collect();
    if results.iter().any(|r| r.short_history) {
        out.push(msg("backtest.max_bars", "MetaTrader 5 keeps at most \"Max bars in chart\" bars of each timeframe: raise it under Tools > Options > Charts, then restart the terminal, for longer history.").into());
    }
    out
}

impl BacktestUi {
    /// The line under the setup row: what the last run did, or that it no longer fits the setup.
    pub fn status_line(&self, changed: bool, total: f64) -> Status {
        let ready = |changed: bool| {
            let mut text = msg("backtest.ready", "{} runs ready").replace("{}", &grouped(total));
            if changed {
                text = format!("{text} · {}", msg("backtest.changed_short", "settings changed"));
            }
            Status { text, kind: if total > WARN_RUNS as f64 { Kind::Warn } else { Kind::Info } }
        };
        if self.results.is_empty() {
            return if self.status.text.is_empty() && total > 1.0 { ready(false) } else { self.status.clone() };
        }
        if changed && self.status.text == self.done.text {
            return if total > WARN_RUNS as f64 { ready(true) } else { Status { text: msg("backtest.changed", "Settings changed · run again to update").into(), kind: Kind::Info } };
        }
        self.status.clone()
    }

    pub fn tested_differs(&self, key: &str) -> bool {
        !self.tested.is_empty() && self.tested != key
    }
}

impl App {
    pub fn backtest_status(&self) -> Status {
        let changed = self.backtest.tested_differs(&self.backtest_key());
        let status = self.backtest.status_line(changed, self.backtest_total());
        if !status.text.is_empty() || !self.backtest.results.is_empty() {
            return status;
        }
        let text = if self.backtest_strategies().is_empty() {
            msg("backtest.none_yet", "No strategies yet.")
        } else if self.backtest_picked().is_empty() {
            msg("backtest.pick_one", "Pick a strategy.")
        } else {
            return status;
        };
        Status { text: text.into(), kind: Kind::Info }
    }
}

#[cfg(test)]
#[path = "backtest_test.rs"]
mod tests;
