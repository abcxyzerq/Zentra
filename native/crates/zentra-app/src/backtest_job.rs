//! What a backtest does off the UI thread: load the bars, run every strategy on every market.
//! One thread lives as long as the app and keeps the worker pool.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use iced::futures::channel::mpsc::UnboundedSender;
use serde_json::Value;
use super::i18n::msg;
use zentra_algo::properties::strategy_props;
use zentra_algo::live_simulation::LiveBatch;
use zentra_algo::oos::split_time;
use zentra_algo::pool::{BacktestPool, RunDetail, SweepError, SweepRequest, run_detail, script_schema};
use zentra_algo::properties::StrategyProps;
use zentra_algo::run_backtest::{BarCache, LoadRequest, fallback_spec, load_strategy_bars};
use zentra_algo::script::{Compile, InputSpec, Inputs, PreparedBars};
use zentra_algo::sweep::{RankBy, RunFigures, SweepAxis, TOP_K_PER_METRIC, rank_runs, retain_top_runs, sweep_count};
use zentra_algo::sweep_filter::FilterableRun;
use zentra_core::{Ohlcv, timeframe_to_ms};
use zentra_indicators::symbols::paired_symbol;
use zentra_journal::time::Zone;
use zentra_trading::paper::PaperSpec;

use super::backtest_settings::Settings;
use crate::feed::FeedCommand;

const CURVE_POINTS: usize = 1500;
/// Bar sets kept between runs.
const MAX_BARS_CACHE: usize = 4;
/// Progress reaches the screen at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(34);
/// A terminal that says nothing for this long has failed the market.
const BARS_TIMEOUT: Duration = Duration::from_secs(60);
pub const NOT_CONNECTED: &str = "MetaTrader 5 is not connected.";

/// One market's bars as the terminal answered, and the symbol's details.
#[derive(Debug, Clone)]
pub struct TerminalBars {
    pub bars: Vec<Ohlcv>,
    pub spec: Option<Value>,
}

pub type BarsReply = (u64, Result<TerminalBars, String>);

/// Where the bars come from.
pub enum Data {
    /// The reference pictures' bars and symbol details.
    Reference,
    /// Made-up bars ending at the range's end.
    Demo,
    Terminal { commands: tokio::sync::mpsc::UnboundedSender<FeedCommand>, replies: Receiver<BarsReply> },
}

pub struct Script {
    pub id: String,
    pub name: String,
    pub source: String,
}

pub struct RunJob {
    /// The setup as it was when Run was pressed.
    pub settings: Settings,
    pub scripts: Vec<Script>,
    pub symbols: Vec<String>,
    pub timeframes: Vec<String>,
    pub from: i64,
    pub to: i64,
    /// The wall clock, for the bar cache.
    pub now: i64,
    pub zone: Zone,
    pub data: Data,
}

#[derive(Clone)]
pub struct MarketRun {
    pub symbol: String,
    pub timeframe: String,
    pub index: u64,
    pub inputs: Inputs,
    pub figures: RunFigures,
    pub from: i64,
    pub to: i64,
    pub first: i64,
    pub spec: PaperSpec,
    pub bars: Arc<PreparedBars>,
}

impl MarketRun {
    pub fn market(&self) -> String {
        format!("{}|{}", self.symbol, self.timeframe)
    }

    pub fn key(&self) -> String {
        format!("{}|{}", self.market(), self.index)
    }
}

impl FilterableRun for MarketRun {
    fn symbol(&self) -> &str {
        &self.symbol
    }
    fn timeframe(&self) -> &str {
        &self.timeframe
    }
    fn figures(&self) -> &RunFigures {
        &self.figures
    }
}

/// One strategy's part of a run.
#[derive(Clone)]
pub struct StrategyResult {
    pub id: String,
    pub name: String,
    pub source: String,
    pub prop_values: Inputs,
    pub props: StrategyProps,
    pub symbols: Vec<String>,
    pub timeframes: Vec<String>,
    pub total: u64,
    pub from: i64,
    pub to: i64,
    pub split: Option<i64>,
    /// Best first.
    pub runs: Vec<MarketRun>,
    /// By [`MarketRun::key`].
    pub details: HashMap<String, Arc<RunDetail>>,
    pub axes: Vec<SweepAxis>,
    pub schema: Vec<InputSpec>,
    /// Each market's per-combination split figures.
    pub split_stats: HashMap<String, Arc<Vec<f64>>>,
    /// Markets that failed while the others ran, and markets whose history starts late.
    pub notes: Vec<String>,
    pub short_history: bool,
}

#[derive(Clone)]
pub struct Outcome {
    pub results: Vec<StrategyResult>,
    /// Strategies that failed while the others ran.
    pub failed: Vec<String>,
    pub took_ms: u64,
}

#[derive(Debug, Clone)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub label: String,
    /// Runs of a sweep in flight, for the live simulation, and the capital they trade with.
    pub live: LiveBatch,
    pub capital: f64,
}

#[derive(Clone)]
pub enum Event {
    Progress(u64, Progress),
    Done(u64, Result<Arc<Outcome>, String>),
    /// The report of one run of a sweep: strategy, run key.
    Detail(u64, String, String, Result<Arc<RunDetail>, String>),
    /// The run's channel closed: its thread let go of it, whatever it sent before.
    Closed(u64),
}

impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Event::Progress(n, p) => write!(f, "Progress({n}, {p:?})"),
            Event::Done(n, _) => write!(f, "Done({n})"),
            Event::Detail(n, ..) => write!(f, "Detail({n})"),
            Event::Closed(n) => write!(f, "Closed({n})"),
        }
    }
}

pub enum Job {
    Run(Box<RunJob>),
    Detail { strategy: String, key: String, request: Box<SweepRequest> },
}

struct Order {
    number: u64,
    job: Job,
    cancel: Arc<AtomicBool>,
    events: UnboundedSender<Event>,
}

/// The job thread. It starts with the first job and dies with the app; nothing waits for it.
#[derive(Default)]
pub struct Runner(Option<Sender<Order>>);

impl Runner {
    pub fn start(&mut self, number: u64, job: Job, cancel: Arc<AtomicBool>, events: UnboundedSender<Event>) {
        self.run_order(Order { number, job, cancel, events }, false);
    }

    fn run_order(&mut self, order: Order, retried: bool) {
        let sender = self.0.get_or_insert_with(|| {
            let (tx, rx) = channel::<Order>();
            std::thread::spawn(move || {
                let mut worker = Worker::new(BacktestPool::default().with_power_saving(zentra_backend::power::set_power_saving));
                for order in rx {
                    worker.take(order);
                }
            });
            tx
        });
        // A thread that died is replaced once; dropping the order ends its event stream.
        if let Err(dead) = sender.send(order) {
            self.0 = None;
            if !retried {
                self.run_order(dead.0, true);
            }
        }
    }
}

pub struct Worker {
    pool: BacktestPool,
    cache: Vec<(String, Option<BarCache>)>,
}

impl Worker {
    pub fn new(pool: BacktestPool) -> Self {
        Worker { pool, cache: Vec::new() }
    }

    fn take(&mut self, order: Order) {
        let Order { number, job, cancel, events } = order;
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let event = match job {
            Job::Run(job) => {
                let mut sent: Option<Instant> = None;
                let mut pending = LiveBatch::default();
                let out = self.run(*job, &cancel, &mut |mut p| {
                    pending.outcomes.append(&mut p.live.outcomes);
                    pending.curves.append(&mut p.live.curves);
                    if sent.is_none_or(|t| t.elapsed() >= PROGRESS_EVERY) {
                        sent = Some(Instant::now());
                        p.live = std::mem::take(&mut pending);
                        let _ = events.unbounded_send(Event::Progress(number, p));
                    }
                });
                match out {
                    Some(out) => Event::Done(number, out.map(Arc::new)),
                    None => return,
                }
            }
            Job::Detail { strategy, key, request } => Event::Detail(number, strategy, key, run_detail(&request).map(|d| Arc::new(d.0))),
        };
        let _ = events.unbounded_send(event);
    }

    /// Every strategy on every market. `None` when it was cancelled.
    pub fn run(&mut self, job: RunJob, cancel: &AtomicBool, progress: &mut dyn FnMut(Progress)) -> Option<Result<Outcome, String>> {
        let started = Instant::now();
        let split = job.settings.oos_on.then(|| split_time(job.from, job.to, job.settings.oos_pct));
        let schemas: Vec<(Compile, Vec<InputSpec>)> = job
            .scripts
            .iter()
            .map(|s| {
                let compile = zentra_script::compiler(s.source.as_str());
                let schema = compile().map(|c| script_schema(c.as_ref())).unwrap_or_default();
                (compile, schema)
            })
            .collect();
        let markets = (job.symbols.len() * job.timeframes.len()) as u64;
        let total: u64 = job.scripts.iter().zip(&schemas).map(|(s, (_, schema))| markets * sweep_count(&job.settings.axes(&s.id, schema)) as u64).sum();
        let mut done = 0u64;
        let mut results = Vec::new();
        let mut failed = Vec::new();
        let capital = strategy_props(&job.settings.props, 0.1).capital;
        for (script, (compile, schema)) in job.scripts.iter().zip(schemas) {
            let prefix = if job.scripts.len() > 1 { format!("{} · ", script.name) } else { String::new() };
            match self.strategy(&job, script, compile, schema, split, cancel, &mut done, &mut |done, label, live| progress(Progress { done, total, label: format!("{prefix}{label}"), live, capital })) {
                Some(Ok(r)) => results.push(r),
                Some(Err(e)) if job.scripts.len() == 1 => return Some(Err(e)),
                Some(Err(e)) => failed.push(format!("{}: {e}", script.name)),
                None => return None,
            }
        }
        if results.is_empty() {
            return Some(Err(failed.into_iter().next().unwrap_or_else(no_runs)));
        }
        Some(Ok(Outcome { results, failed, took_ms: started.elapsed().as_millis() as u64 }))
    }

    #[allow(clippy::too_many_arguments)]
    fn strategy(
        &mut self,
        job: &RunJob,
        script: &Script,
        compile: Compile,
        schema: Vec<InputSpec>,
        split: Option<i64>,
        cancel: &AtomicBool,
        done: &mut u64,
        progress: &mut dyn FnMut(u64, String, LiveBatch),
    ) -> Option<Result<StrategyResult, String>> {
        let axes = job.settings.axes(&script.id, &schema);
        let mut base: Inputs = schema.iter().map(|i| (i.key.clone(), i.defval.clone())).collect();
        base.extend(job.settings.inputs_of(&script.id));
        let prop_values = job.settings.props.clone();
        let markets = job.symbols.len() * job.timeframes.len();
        let per_market = sweep_count(&axes) as u64;

        let mut out = StrategyResult {
            id: script.id.clone(),
            name: script.name.clone(),
            source: script.source.clone(),
            prop_values: prop_values.clone(),
            props: StrategyProps::default(),
            symbols: job.symbols.clone(),
            timeframes: job.timeframes.clone(),
            total: 0,
            from: job.from,
            to: job.to,
            split,
            runs: Vec::new(),
            details: HashMap::new(),
            axes: axes.clone(),
            schema: schema.clone(),
            split_stats: HashMap::new(),
            notes: Vec::new(),
            short_history: false,
        };
        let mut first_error = None;
        for symbol in &job.symbols {
            let label = display_symbol(symbol);
            for tf in &job.timeframes {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let start = *done;
                let name = format!("{label} {}", tf_label(tf));
                progress(start, msg("backtest.loading", "loading {} bars").replace("{}", &name), LiveBatch::default());
                let failed = match self.load(job, script, &schema, &base, symbol, tf, cancel) {
                    Ok((bars, spec)) => {
                        if let Some(first) = bars.bars.first().map(|b| b.time_ms)
                            && first > job.from
                        {
                            out.short_history = true;
                            let text = msg("backtest.history", "history starts {}, after {}.").replacen("{}", &short_date(first, job.zone), 1).replacen("{}", &short_date(job.from, job.zone), 1);
                            out.notes.push(format!("{name}: {text}"));
                        }
                        let first = bars.bars.first().map_or(job.from, |b| b.time_ms.max(job.from));
                        let mut req = SweepRequest::new(compile.clone(), bars.clone(), spec.clone());
                        req.name = script.name.clone();
                        req.base = base.clone();
                        req.axes = axes.clone();
                        req.prop_values = prop_values.clone();
                        req.start = Some(job.from);
                        req.symbol = label.into();
                        req.rank_by = job.settings.rank_by;
                        req.curve_points = CURVE_POINTS;
                        req.split = split;
                        req.zone = job.zone;
                        req.top_k = TOP_K_PER_METRIC;
                        progress(start, name.clone(), LiveBatch::default());
                        match self.pool.sweep(req, cancel, &mut |n, _, _, live| progress(start + n, name.clone(), live)) {
                            Ok(res) => {
                                let run = |index: u64, inputs: Inputs, figures: RunFigures| MarketRun {
                                    symbol: symbol.clone(),
                                    timeframe: tf.clone(),
                                    index,
                                    inputs,
                                    figures,
                                    from: job.from,
                                    to: job.to,
                                    first,
                                    spec: spec.clone(),
                                    bars: bars.clone(),
                                };
                                let runs: Vec<MarketRun> = res.runs.into_iter().map(|r| run(r.index, r.inputs, r.figures)).collect();
                                out.runs.extend(retain_top_runs(&runs, |r| &r.figures, TOP_K_PER_METRIC));
                                out.total += res.total_tested;
                                out.props = res.props;
                                if let Some(stats) = res.split_stats {
                                    out.split_stats.insert(format!("{symbol}|{tf}"), Arc::new(stats));
                                }
                                if let Some((index, detail)) = res.detail {
                                    out.details.insert(format!("{symbol}|{tf}|{index}"), Arc::new(detail));
                                }
                                None
                            }
                            Err(SweepError::Cancelled) => return None,
                            Err(SweepError::Failed(e)) => Some(told(&e)),
                        }
                    }
                    Err(e) => Some(told(&e)),
                };
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                *done = start + per_market;
                if let Some(e) = failed {
                    if markets == 1 {
                        return Some(Err(e));
                    }
                    first_error.get_or_insert_with(|| e.clone());
                    out.notes.push(format!("{name}: {e}"));
                }
            }
        }
        if out.runs.is_empty() {
            return Some(Err(first_error.unwrap_or_else(no_runs)));
        }
        out.runs = rank_runs(&out.runs, |r| &r.figures, job.settings.rank_by);
        Some(Ok(out))
    }

    /// The bars of one market, warm-up and comparison symbols included, and its details.
    #[allow(clippy::too_many_arguments)]
    fn load(&mut self, job: &RunJob, script: &Script, schema: &[InputSpec], inputs: &Inputs, symbol: &str, tf: &str, cancel: &AtomicBool) -> Result<(Arc<PreparedBars>, PaperSpec), String> {
        let request = LoadRequest { source: &script.source, symbol, timeframe: tf, from: job.from, to: job.to, inputs, now: job.now };
        let source = match job.data {
            Data::Reference => "reference",
            Data::Demo => "demo",
            Data::Terminal { .. } => "terminal",
        };
        let key = format!("{source}|{symbol}|{tf}");
        let at = self.cache.iter().position(|c| c.0 == key);
        let mut cache = at.and_then(|i| self.cache.remove(i).1);
        let mut spec = None;
        let loaded = load_strategy_bars(
            &request,
            &mut cache,
            |wanted, from, to| {
                let got = fetch(&job.data, wanted, tf, from, to, cancel)?;
                if wanted == symbol {
                    spec = got.spec.clone();
                }
                Ok(got.bars)
            },
            paired_symbol,
            || Ok(schema.to_vec()),
        );
        self.cache.push((key, cache));
        if self.cache.len() > MAX_BARS_CACHE {
            self.cache.remove(0);
        }
        let loaded = loaded?;
        // Cached bars come without their symbol's details.
        if spec.is_none() {
            spec = match &job.data {
                Data::Terminal { .. } => fetch(&job.data, symbol, tf, job.to, job.to, cancel).ok().and_then(|g| g.spec),
                Data::Reference => reference_spec(symbol),
                Data::Demo => None,
            };
        }
        let spec = spec.as_ref().and_then(paper_spec).unwrap_or_else(|| fallback_spec(display_symbol(symbol), &loaded.loaded));
        Ok((Arc::new(PreparedBars::new(loaded.loaded, &loaded.comparisons)), spec))
    }
}

/// The terminal's symbol details as a test reads them: the spread is what is quoted now.
fn paper_spec(v: &Value) -> Option<PaperSpec> {
    let mut v = v.clone();
    let spread = (v["ask"].as_f64()? - v["bid"].as_f64()?).max(0.0);
    v.as_object_mut()?.insert("spread".into(), spread.into());
    serde_json::from_value(v).ok()
}

fn reference_spec(symbol: &str) -> Option<Value> {
    super::reference::fixture()["spec"].get(display_symbol(symbol)).cloned()
}

fn fetch(data: &Data, symbol: &str, tf: &str, from: i64, to: i64, cancel: &AtomicBool) -> Result<TerminalBars, String> {
    let none = || msg("backtest.no_symbol", "{} is not on this account. Pick its symbol under Markets.").replace("{}", display_symbol(symbol));
    match data {
        Data::Reference => {
            let bars: Vec<Ohlcv> = super::reference::backtest_bars(display_symbol(symbol), tf).into_iter().filter(|b| b.time_ms >= from && b.time_ms <= to).collect();
            if bars.is_empty() { Err(none()) } else { Ok(TerminalBars { bars, spec: reference_spec(symbol) }) }
        }
        Data::Demo => {
            let step = timeframe_to_ms(tf).max(60_000);
            let mut bars = crate::demo_data::generate_demo_bars(display_symbol(symbol), tf, ((to - from) / step).clamp(1, 40_000) as usize);
            let shift = bars.last().map_or(0, |b| to - to.rem_euclid(step) - b.time_ms);
            bars.iter_mut().for_each(|b| b.time_ms += shift);
            Ok(TerminalBars { bars, spec: None })
        }
        Data::Terminal { commands, replies } => {
            static NUMBER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let number = NUMBER.fetch_add(1, Ordering::Relaxed);
            let command = FeedCommand::BacktestBars { number, symbol: symbol.into(), tf: tf.into(), from_ms: from, to_ms: to };
            commands.send(command).map_err(|_| NOT_CONNECTED)?;
            let asked = Instant::now();
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(msg("backtest.stopped", "Stopped.").into());
                }
                match replies.recv_timeout(Duration::from_millis(50)) {
                    // An answer to a question a stopped wait asked.
                    Ok((n, _)) if n != number && n != u64::MAX => {}
                    Ok((_, reply)) => return reply,
                    Err(RecvTimeoutError::Timeout) if asked.elapsed() < BARS_TIMEOUT => {}
                    Err(RecvTimeoutError::Timeout) => return Err(msg("backtest.timeout", "The terminal did not answer in time.").into()),
                    Err(RecvTimeoutError::Disconnected) => return Err(NOT_CONNECTED.into()),
                }
            }
        }
    }
}

fn no_runs() -> String {
    msg("backtest.no_runs", "No backtest runs completed.").into()
}

/// What the logic crates refuse in English, in the user's language. A script's own errors stay.
fn told(e: &str) -> String {
    let between = |head: &str, tail: &str| e.strip_prefix(head).and_then(|r| r.strip_suffix(tail));
    if e == "Backtest worker crashed." {
        msg("backtest.crashed", "Backtest worker crashed.").into()
    } else if let Some(secs) = between("The script ran longer than ", " s and was stopped. Look for an endless loop.") {
        msg("backtest.too_long", "The script ran longer than {} s and was stopped. Look for an endless loop.").replace("{}", secs)
    } else if let Some(name) = e.strip_suffix(" is not a strategy: it never calls target().") {
        msg("backtest.not_strategy", "{} is not a strategy: it never calls target().").replace("{}", name)
    } else if let Some(symbol) = between("No data provider serves ", ".") {
        msg("backtest.no_provider", "No data provider serves {}.").replace("{}", symbol)
    } else if let Some((symbol, range)) = e.strip_prefix("No ").and_then(|r| r.strip_suffix('.')).and_then(|r| r.split_once(" bars between ")) {
        let (from, to) = range.split_once(" and ").unwrap_or((range, ""));
        msg("backtest.no_bars", "No {} bars between {} and {}.").replacen("{}", symbol, 1).replacen("{}", from, 1).replacen("{}", to, 1)
    } else {
        e.to_string()
    }
}

/// The request that reports one run of a sweep again.
pub fn detail_request(result: &StrategyResult, run: &MarketRun, rank_by: RankBy, zone: Zone) -> SweepRequest {
    let mut req = SweepRequest::new(zentra_script::compiler(result.source.as_str()), run.bars.clone(), run.spec.clone());
    req.name = result.name.clone();
    req.base = run.inputs.clone();
    req.prop_values = result.prop_values.clone();
    req.start = Some(run.from);
    req.symbol = display_symbol(&run.symbol).into();
    req.rank_by = rank_by;
    req.curve_points = CURVE_POINTS;
    req.split = result.split;
    req.zone = zone;
    req
}

pub fn display_symbol(symbol: &str) -> &str {
    symbol.split_once(':').map_or(symbol, |s| s.1)
}

pub fn tf_label(tf: &str) -> String {
    match tf.parse::<u32>() {
        Ok(n) if n % 60 == 0 => format!("{}h", n / 60),
        Ok(n) => format!("{n}m"),
        Err(_) => tf.into(),
    }
}

/// `23 Dec 2026` in the computer's time.
pub fn short_date(t: i64, zone: Zone) -> String {
    let (y, m, d) = zentra_journal::time::civil_from_days(zentra_journal::time::local_day(t, zone));
    format!("{d} {} {y}", zentra_journal::time::short_month(m))
}
