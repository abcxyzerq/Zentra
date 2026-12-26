//! What agent calls do off the UI thread: compile and run scripts, backtests, and pictures.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use iced::window;
use serde_json::{Map, Value, json};
use zentra_algo::pool::{BacktestPool, SweepRequest, script_schema};
use zentra_algo::run_backtest::{BarCache, LoadRequest, backtest_strategy, fallback_spec, load_strategy_bars};
use zentra_algo::script::{ComparisonBars, InputSpec, Inputs, PreparedBars, RunOptions, run_prepared};
use zentra_algo::sweep::{MAX_SWEEP_COMBINATIONS, RankBy, SweepAxis, TOP_K_PER_METRIC, rank_runs, sweep_count};
use zentra_core::{Ohlcv, timeframe_to_ms};
use zentra_indicators::symbols::paired_symbol;
use zentra_journal::time::Zone;
use zentra_script::JsScript;
use zentra_trading::paper::PaperSpec;

use super::super::backtest_job::{BarsReply, TerminalBars};
use super::{BARS_NUMBER, Done, Inbox};
use crate::feed::FeedCommand;

const MAX_TRADES: usize = 1000;
const SWEEP_CURVE_POINTS: usize = 200;
/// A terminal that says nothing for this long has failed the call.
const BARS_TIMEOUT: Duration = Duration::from_secs(60);

fn put(inbox: &Inbox, id: u64, done: Done) {
    if let Ok(mut d) = inbox.lock() {
        d.push((id, done));
    }
}

/// Runs `work` on its own thread; a script has the engine's time limit.
pub fn spawn(inbox: &Inbox, id: u64, work: impl FnOnce() -> Done + Send + 'static) {
    let to = inbox.clone();
    if std::thread::Builder::new().name("zentra-agent".into()).spawn(move || put(&to, id, work())).is_err() {
        put(inbox, id, Done::Content(Err("no thread for the call".into())));
    }
}

/// `{ok}` or the message and line of the first problem.
pub fn syntax(source: &str) -> Value {
    match JsScript::compile(source) {
        Ok(_) => json!({"ok": true}),
        Err(e) => {
            let mut out = json!({"ok": false, "message": e.message});
            if let Some(line) = e.line {
                out["line"] = line.into();
            }
            out
        }
    }
}

pub fn schema_of(source: &str) -> Result<Vec<InputSpec>, String> {
    let script = JsScript::compile(source).map_err(|e| e.to_string())?;
    Ok(script_schema(&script))
}

/// Runs a chart script once over `bars`: the error, the time and what it drew.
pub fn run_once(source: &str, bars: Vec<Ohlcv>, inputs: &Inputs) -> (Value, u128, Value) {
    let started = Instant::now();
    let data = PreparedBars::new(bars, &ComparisonBars::new());
    let out = JsScript::compile(source).and_then(|s| run_prepared(&s, &data, inputs, RunOptions::default()));
    let ms = started.elapsed().as_millis();
    match out {
        Ok(out) => {
            let plots: Vec<Value> = out.plots.iter().map(|p| json!({"title": p.title, "kind": p.kind})).collect();
            (Value::Null, ms, json!({"name": out.title, "overlay": out.overlay, "plots": plots, "boxes": out.boxes.len(), "labels": out.labels.len()}))
        }
        Err(e) => {
            let mut error = json!({"message": e.message});
            if let Some(line) = e.line {
                error["line"] = line.into();
            }
            (error, ms, Value::Null)
        }
    }
}

/// The window picture's cut-out as a PNG content block. It runs on a thread of its own.
pub fn encode_shot(inbox: &Inbox, id: u64, target: Value, shot: window::Screenshot) {
    spawn(inbox, id, move || {
        Done::Content(png(&shot).map(|data| {
            json!({"content": [{"type": "text", "text": target.to_string()}, {"type": "image", "data": data, "mimeType": "image/png"}]})
        }))
    });
}

fn png(shot: &window::Screenshot) -> Result<String, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, shot.size.width, shot.size.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&shot.rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(base64(&out))
}

pub fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| n << 8 | u32::from(*chunk.get(i).unwrap_or(&0)));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

type Work = Box<dyn FnOnce(&mut BacktestPool, &mut Option<BarCache>) + Send>;

/// The agents' backtest thread: one call at a time, with a pool and a bar cache of its own.
#[derive(Default)]
pub struct Backtests(Option<Sender<Work>>);

impl Backtests {
    pub fn submit(&mut self, inbox: &Inbox, id: u64, call: Call) {
        let sender = self.0.get_or_insert_with(|| {
            let (tx, rx) = channel::<Work>();
            let _ = std::thread::Builder::new().name("zentra-agent-backtest".into()).spawn(move || {
                let mut pool = BacktestPool::default().with_power_saving(zentra_backend::power::set_power_saving);
                let mut cache = None;
                for work in rx {
                    work(&mut pool, &mut cache);
                }
            });
            tx
        });
        let to = inbox.clone();
        let job: Work = Box::new(move |pool, cache| {
            if !call.cancel.load(Ordering::Relaxed) {
                let out = call.run(id, pool, cache);
                put(&to, id, Done::Answer(out));
            }
        });
        if sender.send(job).is_err() {
            self.0 = None;
            put(inbox, id, Done::Content(Err("the backtest thread stopped".into())));
        }
    }
}

/// Where a backtest's bars come from.
pub enum Source {
    Demo,
    Terminal { commands: tokio::sync::mpsc::UnboundedSender<FeedCommand>, replies: Receiver<BarsReply> },
}

/// What `axes` of a sweep names, before the script's inputs are known.
pub struct Sweep {
    pub axes: Vec<Value>,
    pub rank_by: RankBy,
    pub top: usize,
    pub split: Option<i64>,
}

pub struct Call {
    pub tab: String,
    pub cell: String,
    pub source_code: String,
    pub name: String,
    /// The market as answers name it, and as the data serves it.
    pub symbol: String,
    pub served: String,
    pub timeframe: String,
    pub from: i64,
    pub to: i64,
    pub now: i64,
    pub zone: Zone,
    pub inputs: Inputs,
    pub props: Inputs,
    pub trades: bool,
    pub sweep: Option<Sweep>,
    pub data: Source,
    pub cancel: Arc<AtomicBool>,
    /// Every symbol the terminal or the demo lists, for comparison pairs.
    pub listed: Vec<String>,
}

/// Turns the agent's axis list into sweep axes, checked against the script's inputs.
pub fn parse_axes(raw: &[Value], schema: &[InputSpec]) -> Result<Vec<SweepAxis>, String> {
    if raw.is_empty() || raw.len() > 16 {
        return Err("axes must be a non-empty array".into());
    }
    raw.iter()
        .enumerate()
        .map(|(i, a)| {
            let a = a.as_object().ok_or_else(|| format!("axes[{i}] must be an object"))?;
            let key = a.get("key").and_then(Value::as_str).unwrap_or_default();
            let known = || schema.iter().map(|s| s.key.as_str()).collect::<Vec<_>>().join(", ");
            let input = schema.iter().find(|s| s.key == key).ok_or_else(|| format!("axes[{i}]: no input {}; inputs: {}", key.chars().take(80).collect::<String>(), known()))?;
            if let Some(values) = a.get("values").and_then(Value::as_array) {
                if values.is_empty() {
                    return Err(format!("axes[{i}]: values is empty"));
                }
                if values.len() > 10_000 || values.iter().any(|v| !(v.is_number() || v.is_string() || v.is_boolean())) {
                    return Err(format!("axes[{i}]: values must be up to 10000 strings, numbers or booleans"));
                }
                return Ok(SweepAxis::choices(&input.key, values.clone()));
            }
            let int = input.kind == zentra_algo::script::InputType::Int;
            if !int && input.kind != zentra_algo::script::InputType::Float {
                return Err(format!("axes[{i}]: {} is not a number; give values instead", input.key));
            }
            let n = |k: &str| a.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
            match (n("from"), n("to"), n("step")) {
                (Some(from), Some(to), Some(step)) if step > 0.0 => Ok(SweepAxis::range(&input.key, from, to, step, int)),
                _ => Err(format!("axes[{i}]: give numbers from, to and a step above 0")),
            }
        })
        .collect()
}

impl Call {
    fn fetch(&self, id: u64, asked: &mut u64, symbol: &str, from: i64, to: i64) -> Result<TerminalBars, String> {
        match &self.data {
            Source::Demo => {
                let step = timeframe_to_ms(&self.timeframe).max(60_000);
                let count = (to.saturating_sub(from) / step).clamp(1, 40_000) as usize;
                let mut bars = crate::demo_data::generate_demo_bars(symbol, &self.timeframe, count);
                let shift = bars.last().map_or(0, |b| to - to.rem_euclid(step) - b.time_ms);
                bars.iter_mut().for_each(|b| b.time_ms += shift);
                Ok(TerminalBars { bars, spec: None })
            }
            Source::Terminal { commands, replies } => {
                *asked += 1;
                let number = BARS_NUMBER + (id << 20) + *asked;
                let command = FeedCommand::BacktestBars { number, symbol: symbol.into(), tf: self.timeframe.clone(), from_ms: from, to_ms: to };
                commands.send(command).map_err(|_| "MetaTrader 5 is not connected.")?;
                let since = Instant::now();
                loop {
                    if self.cancel.load(Ordering::Relaxed) {
                        return Err("Stopped.".into());
                    }
                    match replies.recv_timeout(Duration::from_millis(50)) {
                        Ok((n, reply)) if n == number => return reply,
                        Ok(_) => {}
                        Err(RecvTimeoutError::Timeout) if since.elapsed() < BARS_TIMEOUT => {}
                        Err(_) => return Err("The terminal did not answer in time.".into()),
                    }
                }
            }
        }
    }

    fn run(&self, id: u64, pool: &mut BacktestPool, cache: &mut Option<BarCache>) -> Result<Value, String> {
        let script = JsScript::compile(&self.source_code).map_err(|e| e.to_string())?;
        let schema = script_schema(&script);
        let axes = match &self.sweep {
            Some(s) => {
                let axes = parse_axes(&s.axes, &schema)?;
                let count = sweep_count(&axes);
                if !count.is_finite() || count > MAX_SWEEP_COMBINATIONS as f64 {
                    return Err(format!("axes give {count} combinations; at most {MAX_SWEEP_COMBINATIONS}"));
                }
                axes
            }
            None => Vec::new(),
        };
        let mut base: Inputs = schema.iter().map(|i| (i.key.clone(), i.defval.clone())).collect();
        base.extend(self.inputs.clone());
        let request = LoadRequest { source: &self.source_code, symbol: &self.served, timeframe: &self.timeframe, from: self.from, to: self.to, inputs: &base, now: self.now };
        let (mut asked, mut spec) = (0, None);
        let listed: Vec<&str> = self.listed.iter().map(String::as_str).collect();
        let loaded = load_strategy_bars(
            &request,
            cache,
            |wanted, from, to| {
                let got = self.fetch(id, &mut asked, wanted, from, to)?;
                if wanted == self.served {
                    spec = got.spec;
                }
                Ok(got.bars)
            },
            |symbol| paired_symbol(symbol).and_then(|p| zentra_indicators::symbols::equivalent_ticker(&p, &listed).map(str::to_string)),
            || Ok(schema.clone()),
        )?;
        // Cached bars come without their symbol's details.
        if spec.is_none() && matches!(self.data, Source::Terminal { .. }) {
            spec = self.fetch(id, &mut asked, &self.served, self.to, self.to).ok().and_then(|g| g.spec);
        }
        let spec = spec.as_ref().and_then(paper_spec).unwrap_or_else(|| fallback_spec(&self.symbol, &loaded.loaded));
        let first = loaded.loaded.first().map_or(self.from, |b| b.time_ms.max(self.from));
        let head = json!({"tab": self.tab, "cell": self.cell, "symbol": self.symbol, "timeframe": self.timeframe, "range": {"from": first, "to": self.to}, "bars": loaded.traded});
        let Value::Object(mut out) = head else { return Err("no result".into()) };
        let Some(sweep) = &self.sweep else {
            let run = backtest_strategy(&script, &loaded, &base, &self.props, Some(spec), &self.symbol, self.from, &self.name, self.zone)?;
            out.insert("props".into(), json!(run.props));
            report(&mut out, &run.report);
            out.insert("costs".into(), json!(run.result.costs));
            out.insert("refused".into(), json!(run.result.refused.iter().take(20).collect::<Vec<_>>()));
            if self.trades {
                out.insert("trades".into(), json!(run.result.trades.iter().take(MAX_TRADES).collect::<Vec<_>>()));
                out.insert("tradesTruncated".into(), json!(run.result.trades.len() > MAX_TRADES));
            }
            return Ok(out.into());
        };
        drop(script);
        let bars = Arc::new(PreparedBars::new(loaded.loaded, &loaded.comparisons));
        let mut req = SweepRequest::new(zentra_script::compiler(self.source_code.as_str()), bars, spec);
        req.name = self.name.clone();
        req.symbol = self.symbol.clone();
        req.base = base;
        req.axes = axes;
        req.prop_values = self.props.clone();
        req.start = Some(self.from);
        req.rank_by = sweep.rank_by;
        req.curve_points = SWEEP_CURVE_POINTS;
        req.split = sweep.split;
        req.zone = self.zone;
        req.top_k = TOP_K_PER_METRIC;
        let combinations = sweep_count(&req.axes) as u64;
        let mut workers = 1;
        let res = pool.sweep(req, &self.cancel, &mut |_, _, w, _| workers = workers.max(w)).map_err(|e| e.to_string())?;
        let ranked = rank_runs(&res.runs, |r| &r.figures, sweep.rank_by);
        let runs: Vec<Value> = ranked
            .iter()
            .take(sweep.top)
            .map(|r| {
                let mut v = json!(r.figures);
                v["inputs"] = Value::Object(r.inputs.clone());
                v
            })
            .collect();
        out.insert("combinations".into(), json!(combinations));
        out.insert("tested".into(), json!(res.total_tested));
        out.insert("workers".into(), json!(workers));
        out.insert("rankBy".into(), json!(sweep.rank_by));
        out.insert("props".into(), json!(res.props));
        out.insert("runs".into(), runs.into());
        if let Some((index, detail)) = &res.detail {
            let mut best = Map::new();
            report(&mut best, &detail.report);
            best.insert("inputs".into(), json!(res.runs.iter().find(|r| r.index == *index).map(|r| &r.inputs)));
            best.insert("costs".into(), json!(detail.costs));
            out.insert("best".into(), best.into());
        }
        Ok(out.into())
    }
}

fn report(out: &mut Map<String, Value>, r: &zentra_algo::report::BacktestReport) {
    let s = &r.stats;
    out.insert(
        "stats".into(),
        json!({"trades": s.trades, "wins": s.wins, "losses": s.losses, "winRate": s.win_rate, "net": s.net, "profitFactor": s.profit_factor, "avgWin": s.avg_win,
            "avgLoss": s.avg_loss, "expectancy": s.expectancy, "avgR": s.avg_r, "maxDrawdown": s.max_drawdown, "dayWinRate": s.day_win_rate, "bestDay": s.best_day,
            "worstDay": s.worst_day, "streak": s.streak, "longestWinStreak": s.longest_win_streak, "longestLossStreak": s.longest_loss_streak, "avgHoldMs": s.avg_hold_ms}),
    );
    out.insert("netPct".into(), json!(r.net_pct));
    out.insert("grossProfit".into(), json!(r.gross_profit));
    out.insert("grossLoss".into(), json!(r.gross_loss));
    out.insert("maxDrawdown".into(), json!(r.max_drawdown));
    out.insert("maxDrawdownPct".into(), json!(r.max_drawdown_pct));
}

/// The terminal's symbol details as a test reads them: the spread is what is quoted now.
fn paper_spec(v: &Value) -> Option<PaperSpec> {
    let mut v = v.clone();
    let spread = (v["ask"].as_f64()? - v["bid"].as_f64()?).max(0.0);
    v.as_object_mut()?.insert("spread".into(), spread.into());
    serde_json::from_value(v).ok()
}

/// The strategy property names.
pub fn property_keys() -> Vec<String> {
    zentra_algo::properties::strategy_prop_schema(0.1).into_iter().map(|p| p.key).collect()
}
