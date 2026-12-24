//! Runs backtests, and sweeps over a pool of threads that stays alive. A sweep decodes its
//! combinations from their index, keeps only the best runs, and gives the same result for any
//! number of threads.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::time::{Duration, Instant};

use zentra_journal::time::Zone;
use zentra_trading::paper::PaperSpec;

use crate::backtest::{BacktestOptions, Refused, run_backtest, run_backtest_sweep_run};
use crate::live_simulation::{LIVE_CURVE_STEPS, LiveBatch, LiveCurve, LiveOutcome};
use crate::oos::{IS_NET, IS_TRADES, OOS_NET, OOS_PF, SPLIT_STRIDE, profit_factor_of};
use crate::properties::{StrategyProps, strategy_props};
use crate::report::{BacktestReport, backtest_report};
use crate::script::{Compile, InputSpec, Inputs, PreparedBars, RunOptions, Script, ScriptTarget, run_prepared};
use crate::sweep::{RankBy, RunFigures, Split, SweepAxis, TOP_K_PER_METRIC, TopK, combination_at, rank_runs, retain_top_runs, sweep_count};

/// A single run silent for longer than this is assumed to loop forever.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(10);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(60);
const MAX_POOL_WORKERS: usize = 16;
/// A sweep uses a quarter of the threads, each at [`WORKER_DUTY`], to keep the machine cool.
const POOL_THREAD_DIVISOR: usize = 4;
const DUTY_SLICE: Duration = Duration::from_millis(45);
pub const WORKER_DUTY: f64 = 0.5;
/// How long after a sweep the efficiency mode stays on, waiting for the next market's sweep.
const POWER_RELEASE: Duration = Duration::from_millis(1000);
/// Above this many combinations a sweep keeps no per-combination split figures.
pub const MAX_SPLIT_STATS: u64 = 250_000;
const MAX_INDEX: f64 = 9_007_199_254_740_991.0;

#[derive(Clone)]
pub struct SweepRequest {
    pub compile: Compile,
    pub name: String,
    pub bars: Arc<PreparedBars>,
    /// Explicit combinations, or `base` and `axes`.
    pub combos: Option<Vec<Inputs>>,
    pub base: Inputs,
    pub axes: Vec<SweepAxis>,
    pub top_k: usize,
    pub spec: PaperSpec,
    pub prop_values: Inputs,
    pub start: Option<i64>,
    pub symbol: String,
    pub rank_by: RankBy,
    pub curve_points: usize,
    pub split: Option<i64>,
    /// The local time zone of the report's day statistics.
    pub zone: Zone,
}

impl SweepRequest {
    pub fn new(compile: Compile, bars: Arc<PreparedBars>, spec: PaperSpec) -> Self {
        Self {
            compile,
            name: String::new(),
            symbol: spec.symbol.clone(),
            bars,
            combos: None,
            base: Inputs::new(),
            axes: Vec::new(),
            top_k: TOP_K_PER_METRIC,
            spec,
            prop_values: Inputs::new(),
            start: None,
            rank_by: RankBy::Net,
            curve_points: 400,
            split: None,
            zone: zentra_journal::time::utc,
        }
    }

    fn total(&self) -> Result<u64, String> {
        let total = self.combos.as_ref().map_or_else(|| sweep_count(&self.axes), |c| c.len() as f64);
        if total.is_finite() && total <= MAX_INDEX { Ok(total as u64) } else { Err("Sweep range produces too many combinations.".into()) }
    }

    fn combo(&self, index: u64) -> Inputs {
        match &self.combos {
            Some(c) => c[index as usize].clone(),
            None => combination_at(&self.base, &self.axes, index),
        }
    }

    fn options(&self, props: StrategyProps) -> BacktestOptions {
        BacktestOptions { spec: self.spec.clone(), props: Some(props), start: self.start, split: self.split }
    }

    fn not_a_strategy(&self) -> String {
        let name = if self.name.is_empty() { "This script" } else { &self.name };
        format!("{name} is not a strategy: it never calls target().")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SweepRunSummary {
    /// Combination index within the sweep.
    pub index: u64,
    pub inputs: Inputs,
    pub figures: RunFigures,
}

#[derive(Debug, Clone)]
pub struct RunDetail {
    pub report: BacktestReport,
    pub costs: f64,
    pub refused: Vec<Refused>,
    /// (trade key, exit reason).
    pub exit_reasons: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct SweepResult {
    pub inputs_schema: Vec<InputSpec>,
    pub props: StrategyProps,
    pub total_tested: u64,
    pub runs: Vec<SweepRunSummary>,
    /// The report of the top run under `rank_by`, with its combination index.
    pub detail: Option<(u64, RunDetail)>,
    /// [`SPLIT_STRIDE`] numbers per combination (NaN: no run), when the sweep has a split.
    pub split_stats: Option<Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SweepError {
    Cancelled,
    Failed(String),
}

impl std::fmt::Display for SweepError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Backtest stopped."),
            Self::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for SweepError {}

impl From<String> for SweepError {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

/// How many threads a sweep uses: cores are left free, tiny sweeps use one, and large bar sets
/// are held back to protect memory.
pub fn choose_worker_count(total: u64, bars: usize, cores: usize) -> usize {
    if total < 8 {
        return 1;
    }
    let memory = if bars > 150_000 { 1 } else if bars > 60_000 { 2 } else { MAX_POOL_WORKERS };
    let cores = (cores / POOL_THREAD_DIVISOR).clamp(1, MAX_POOL_WORKERS);
    let shards = (total / 4).min(MAX_POOL_WORKERS as u64) as usize;
    memory.min(cores).min(shards).max(1)
}

/// The inputs a script declares.
pub fn script_schema(script: &dyn Script) -> Vec<InputSpec> {
    let empty = PreparedBars::default();
    run_prepared(script, &empty, &Inputs::new(), RunOptions { tolerant: true, headless: false }).map(|r| r.inputs).unwrap_or_default()
}

fn run_headless(script: &dyn Script, bars: &PreparedBars, inputs: &Inputs) -> Result<crate::script::ScriptResult, String> {
    run_prepared(script, bars, inputs, RunOptions { tolerant: false, headless: true }).map_err(|e| e.to_string())
}

fn build_detail(req: &SweepRequest, target: &ScriptTarget, props: &StrategyProps) -> (RunDetail, RunFigures) {
    let bt = run_backtest(&req.bars.bars, target, &req.options(props.clone()));
    let report = backtest_report(&bt, props.capital, &req.symbol, Some(req.curve_points), req.zone);
    let exit_reasons = bt.trades.iter().filter(|t| t.exit.is_some()).map(|t| (format!("backtest#{}", t.id), t.comment.clone())).collect();
    let figures = RunFigures {
        net: report.stats.net,
        profit_factor: report.stats.profit_factor,
        win_rate: report.stats.win_rate,
        max_drawdown: report.max_drawdown,
        trades: report.stats.trades as u32,
        split: bt.split,
    };
    (RunDetail { report, costs: bt.costs, refused: bt.refused, exit_reasons }, figures)
}

/// The report of one set of inputs (`base`).
pub fn run_detail(req: &SweepRequest) -> Result<(RunDetail, RunFigures), String> {
    let script = (req.compile)().map_err(|e| e.to_string())?;
    let out = run_headless(script.as_ref(), &req.bars, &req.base)?;
    let (Some(target), Some(volume)) = (out.target, out.strategy) else { return Err(req.not_a_strategy()) };
    Ok(build_detail(req, &target, &strategy_props(&req.prop_values, volume)))
}

struct Shard {
    schema: Vec<InputSpec>,
    props: Option<StrategyProps>,
    tested: u64,
    runs: Vec<SweepRunSummary>,
    split_stats: Option<Vec<f64>>,
}

enum Message {
    Progress { shard: usize, done: u64, batch: LiveBatch },
    Done { shard: usize, result: Result<Shard, String> },
}

struct Job {
    req: Arc<SweepRequest>,
    shard: usize,
    start: u64,
    end: u64,
    total: u64,
    stop: Arc<AtomicBool>,
    reply: SyncSender<Message>,
}

fn write_split(out: &mut [f64], split: &Split) {
    out[IS_NET] = split.is.net;
    out[IS_TRADES] = f64::from(split.is.trades);
    out[OOS_NET] = split.oos.net;
    out[OOS_PF] = profit_factor_of(&split.oos);
}

fn run_shard(job: &Job) -> Result<Shard, String> {
    let req = &job.req;
    let script = (req.compile)().map_err(|e| e.to_string())?;
    let len = job.end - job.start;
    let mut top = TopK::new(req.top_k);
    let mut shard = Shard {
        schema: Vec::new(),
        props: None,
        tested: 0,
        runs: Vec::new(),
        split_stats: (req.split.is_some() && job.total <= MAX_SPLIT_STATS).then(|| vec![f64::NAN; len as usize * SPLIT_STRIDE]),
    };
    let mut batch = LiveBatch::default();
    let mut posted: Option<Instant> = None;
    let mut slice = Instant::now();
    for index in job.start..job.end {
        if job.stop.load(Ordering::Relaxed) {
            break;
        }
        let worked = slice.elapsed();
        if worked >= DUTY_SLICE {
            let mut rest = worked.mul_f64((1.0 - WORKER_DUTY) / WORKER_DUTY);
            while !rest.is_zero() && !job.stop.load(Ordering::Relaxed) {
                let nap = rest.min(Duration::from_millis(10));
                std::thread::sleep(nap);
                rest -= nap;
            }
            slice = Instant::now();
        }
        let inputs = req.combo(index);
        let out = run_headless(script.as_ref(), &req.bars, &inputs)?;
        if index == job.start {
            let volume = out.strategy.ok_or_else(|| req.not_a_strategy())?;
            shard.props = Some(strategy_props(&req.prop_values, volume));
            shard.schema = out.inputs;
        }
        if let (Some(target), Some(props)) = (&out.target, &shard.props) {
            let run = run_backtest_sweep_run(&req.bars.bars, target, &req.options(props.clone()), LIVE_CURVE_STEPS);
            let f = run.figures;
            if let (Some(stats), Some(split)) = (&mut shard.split_stats, &f.split) {
                let at = (index - job.start) as usize * SPLIT_STRIDE;
                write_split(&mut stats[at..at + SPLIT_STRIDE], split);
            }
            shard.tested += 1;
            batch.outcomes.push(LiveOutcome { net: f.net, max_drawdown: f.max_drawdown, trades: f.trades, win_rate: f.win_rate });
            batch.curves.push(LiveCurve {
                net: f.net,
                max_drawdown: f.max_drawdown,
                win_rate: f.win_rate.unwrap_or(0.0) * 100.0,
                points: run.curve,
                max_loss_streak: run.max_loss_streak,
            });
            top.add(SweepRunSummary { index, inputs, figures: f.clone() }, &f);
        }
        let done = index - job.start + 1;
        if done == 1 || done == len || posted.is_none_or(|t| t.elapsed() >= PROGRESS_INTERVAL) {
            posted = Some(Instant::now());
            let batch = std::mem::take(&mut batch);
            if job.reply.send(Message::Progress { shard: job.shard, done, batch }).is_err() {
                break;
            }
        }
    }
    shard.runs = top.results();
    Ok(shard)
}

fn worker(jobs: Receiver<Job>) {
    for job in jobs {
        let result = catch_unwind(AssertUnwindSafe(|| run_shard(&job))).unwrap_or_else(|_| Err("Backtest worker crashed.".into()));
        let _ = job.reply.send(Message::Done { shard: job.shard, result });
    }
}

/// Turns the efficiency mode on at each sweep and off a moment after the last one.
fn power_thread(set: impl Fn(bool) + Send + 'static) -> Sender<bool> {
    let (tx, rx) = channel::<bool>();
    std::thread::spawn(move || {
        let mut release = false;
        loop {
            let next = if release { rx.recv_timeout(POWER_RELEASE) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            match next {
                Ok(true) => {
                    release = false;
                    set(true);
                }
                Ok(false) => release = true,
                Err(RecvTimeoutError::Timeout) => {
                    release = false;
                    set(false);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    set(false);
                    break;
                }
            }
        }
    });
    tx
}

pub struct BacktestPool {
    cores: usize,
    timeout: Duration,
    workers: Vec<Sender<Job>>,
    power: Option<Sender<bool>>,
}

impl Default for BacktestPool {
    fn default() -> Self {
        Self::new(std::thread::available_parallelism().map_or(4, |n| n.get()))
    }
}

impl BacktestPool {
    /// A pool for a machine of `cores` threads. Its threads start with the first sweep.
    pub fn new(cores: usize) -> Self {
        Self { cores, timeout: RUN_TIMEOUT, workers: Vec::new(), power: None }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// `set` is told to turn the app's efficiency mode on and off around sweeps.
    pub fn with_power_saving(mut self, set: impl Fn(bool) + Send + 'static) -> Self {
        self.power = Some(power_thread(set));
        self
    }

    pub fn threads(&self) -> usize {
        self.workers.len()
    }

    /// Run every combination. Blocks: call it off the interface thread. Setting `cancel` returns
    /// within a few milliseconds; `progress` gets `(done, total, threads, batch)`.
    pub fn sweep(&mut self, req: SweepRequest, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64, usize, LiveBatch)) -> Result<SweepResult, SweepError> {
        let total = req.total()?;
        if total == 0 {
            return Ok(SweepResult {
                inputs_schema: Vec::new(),
                props: strategy_props(&req.prop_values, 0.1),
                total_tested: 0,
                runs: Vec::new(),
                detail: None,
                split_stats: req.split.map(|_| Vec::new()),
            });
        }
        let power = self.power.clone();
        if let Some(p) = &power {
            let _ = p.send(true);
        }
        let result = self.run(Arc::new(req), total, cancel, progress);
        if let Some(p) = &power {
            let _ = p.send(false);
        }
        result
    }

    fn run(&mut self, req: Arc<SweepRequest>, total: u64, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64, usize, LiveBatch)) -> Result<SweepResult, SweepError> {
        let count = choose_worker_count(total, req.bars.bars.len(), self.cores);
        while self.workers.len() < count {
            let (tx, rx) = channel();
            std::thread::spawn(move || worker(rx));
            self.workers.push(tx);
        }
        let stop = Arc::new(AtomicBool::new(false));
        let (reply, messages) = sync_channel(64);
        let bound = |w: usize| (w as u128 * u128::from(total) / count as u128) as u64;
        for (w, tx) in self.workers.iter().take(count).enumerate() {
            let job = Job { req: req.clone(), shard: w, start: bound(w), end: bound(w + 1), total, stop: stop.clone(), reply: reply.clone() };
            tx.send(job).map_err(|_| "Backtest worker crashed.".to_string())?;
        }
        drop(reply);
        let outcome = self.collect(&messages, count, total, cancel, progress);
        stop.store(true, Ordering::Relaxed);
        let parts = outcome?;

        let first = parts.iter().find(|p| !p.runs.is_empty());
        let (Some(first), Some(props)) = (first, parts.iter().find_map(|p| p.props.clone())) else { return Err(req.not_a_strategy().into()) };
        let schema = first.schema.clone();
        let total_tested = parts.iter().map(|p| p.tested).sum();
        let all: Vec<SweepRunSummary> = parts.iter().flat_map(|p| p.runs.iter().cloned()).collect();
        let runs = retain_top_runs(&all, |r| &r.figures, req.top_k);
        let winner = rank_runs(&runs, |r| &r.figures, req.rank_by).into_iter().next().ok_or_else(|| req.not_a_strategy())?;
        let script = (req.compile)().map_err(|e| e.to_string())?;
        let detail = run_headless(script.as_ref(), &req.bars, &winner.inputs)?.target.map(|t| (winner.index, build_detail(&req, &t, &props).0));
        if cancel.load(Ordering::Relaxed) {
            return Err(SweepError::Cancelled);
        }
        let split_stats = parts.iter().all(|p| p.split_stats.is_some()).then(|| parts.iter().flat_map(|p| p.split_stats.iter().flatten().copied()).collect());
        Ok(SweepResult { inputs_schema: schema, props, total_tested, runs, detail, split_stats })
    }

    fn collect(
        &mut self,
        messages: &Receiver<Message>,
        count: usize,
        total: u64,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64, u64, usize, LiveBatch),
    ) -> Result<Vec<Shard>, SweepError> {
        let mut done = vec![0u64; count];
        let mut seen = vec![Instant::now(); count];
        let mut parts: Vec<Option<Shard>> = (0..count).map(|_| None).collect();
        while parts.iter().any(Option::is_none) {
            if cancel.load(Ordering::Relaxed) {
                return Err(SweepError::Cancelled);
            }
            match messages.recv_timeout(Duration::from_millis(10)) {
                Ok(Message::Progress { shard, done: n, batch }) => {
                    seen[shard] = Instant::now();
                    done[shard] = n;
                    progress(done.iter().sum(), total, count, batch);
                }
                Ok(Message::Done { shard, result }) => parts[shard] = Some(result?),
                Err(RecvTimeoutError::Disconnected) => return Err(SweepError::Failed("Backtest worker crashed.".into())),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if seen.iter().zip(&parts).any(|(t, p)| p.is_none() && t.elapsed() > self.timeout) {
                // A thread cannot be killed: the stuck pool is left behind and a new one starts.
                self.workers.clear();
                return Err(SweepError::Failed(format!("The script ran longer than {} s and was stopped. Look for an endless loop.", self.timeout.as_secs_f64())));
            }
        }
        Ok(parts.into_iter().flatten().collect())
    }
}
