//! The Strategies canvas: chart and strategy nodes, the links between them (one live run each) and
//! the sizing they share. Stored under [`STORE_KEY`] in the format the app has always written.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::live_runner::{LiveSizing, LiveStrategy, MAGIC_FROM};
use crate::properties::Sizing;
use crate::script::Inputs;

pub const STORE_KEY: &str = "zentra.strategies";
pub const CHART_X: f64 = 40.0;
pub const STRATEGY_X: f64 = 480.0;
const GAP: f64 = 40.0;
const CHART_H: f64 = 300.0;
const STRATEGY_H: f64 = 110.0;
/// The size a chart's plot may take: (min width, max width, min height, max height).
pub const PLOT_LIMITS: (f64, f64, f64, f64) = (260.0, 1200.0, 120.0, 800.0);
pub const CARD_LIMITS: (f64, f64, f64, f64) = (180.0, 600.0, 80.0, 600.0);

type Extra = Map<String, Value>;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChartNode {
    pub id: String,
    /// As the chart names it, such as `mt5:EURUSDc`.
    pub symbol: String,
    pub timeframe: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    pub x: f64,
    pub y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Map<String, Value>>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StrategyNode {
    /// The saved script's id.
    pub id: String,
    pub x: f64,
    pub y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    /// Also the live run's key.
    pub id: String,
    pub strategy_id: String,
    pub chart_id: String,
    pub magic: i64,
    pub inputs: Inputs,
    /// `None`: the canvas's shared sizing.
    pub sizing: Option<LiveSizing>,
    /// Why the runner stopped it on its own, until it runs again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct View {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Canvas {
    pub charts: Vec<ChartNode>,
    pub strategies: Vec<StrategyNode>,
    pub links: Vec<Link>,
    pub shared: LiveSizing,
    pub view: View,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            charts: Vec::new(),
            strategies: Vec::new(),
            links: Vec::new(),
            shared: LiveSizing { size: 0.1, sizing: Sizing::Lots, pyramiding: 1, from_script: true },
            view: View { x: 0.0, y: 0.0, zoom: 1.0 },
            extra: Extra::new(),
        }
    }
}

/// A strategy a saved chart layout carried, before strategies left the charts.
#[derive(Debug, Clone)]
pub struct ChartStrategy {
    pub script_id: String,
    pub symbol: String,
    pub timeframe: String,
    pub inputs: Inputs,
}

fn num(v: Option<&Value>, fallback: f64) -> f64 {
    v.and_then(Value::as_f64).filter(|n| n.is_finite()).unwrap_or(fallback)
}

fn text(o: &Extra, key: &str) -> Option<String> {
    o.get(key).and_then(Value::as_str).map(str::to_string)
}

fn read_sizing(v: Option<&Value>) -> Option<LiveSizing> {
    let o = v?.as_object()?;
    Some(LiveSizing {
        size: num(o.get("size"), 0.1).max(0.0),
        sizing: match o.get("sizing").and_then(Value::as_str) {
            Some("equity") => Sizing::Equity,
            Some("risk") => Sizing::Risk,
            _ => Sizing::Lots,
        },
        pyramiding: num(o.get("pyramiding"), 1.0).floor().clamp(1.0, 50.0) as u32,
        from_script: o.get("fromScript") != Some(&Value::Bool(false)),
    })
}

fn rest(o: &Extra, known: &[&str]) -> Extra {
    o.iter().filter(|(k, _)| !known.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn size(o: &Extra, (min_w, max_w, min_h, max_h): (f64, f64, f64, f64)) -> (Option<f64>, Option<f64>) {
    match (o.get("w").and_then(Value::as_f64), o.get("h").and_then(Value::as_f64)) {
        (Some(w), Some(h)) => (Some(w.clamp(min_w, max_w)), Some(h.clamp(min_h, max_h))),
        _ => (None, None),
    }
}

/// A saved canvas, each part that is missing or malformed dropped or at its default.
pub fn read_canvas(raw: &Value) -> Canvas {
    let mut c = Canvas::default();
    let Some(raw) = raw.as_object() else { return c };
    let list = |key: &str| raw.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object);
    c.charts = list("charts")
        .filter_map(|n| {
            let (w, h) = size(n, PLOT_LIMITS);
            Some(ChartNode {
                id: text(n, "id")?,
                symbol: text(n, "symbol")?,
                timeframe: text(n, "timeframe")?,
                preset: text(n, "preset"),
                x: num(n.get("x"), CHART_X),
                y: num(n.get("y"), 0.0),
                w,
                h,
                look: n.get("look").and_then(Value::as_object).cloned(),
                extra: rest(n, &["id", "symbol", "timeframe", "preset", "x", "y", "w", "h", "look"]),
            })
        })
        .collect();
    c.strategies = list("strategies")
        .filter_map(|n| {
            let (w, h) = size(n, CARD_LIMITS);
            Some(StrategyNode { id: text(n, "id")?, x: num(n.get("x"), STRATEGY_X), y: num(n.get("y"), 0.0), w, h, extra: rest(n, &["id", "x", "y", "w", "h"]) })
        })
        .collect();
    let mut linked = HashSet::new();
    c.links = list("links")
        .filter_map(|l| {
            let link = Link {
                id: text(l, "id")?,
                strategy_id: text(l, "strategyId")?,
                chart_id: text(l, "chartId")?,
                magic: l.get("magic").and_then(Value::as_i64)?,
                inputs: l.get("inputs").and_then(Value::as_object).cloned().unwrap_or_default(),
                sizing: read_sizing(l.get("sizing")),
                stopped: text(l, "stopped"),
                extra: rest(l, &["id", "strategyId", "chartId", "magic", "inputs", "sizing", "stopped"]),
            };
            (c.strategies.iter().any(|s| s.id == link.strategy_id) && c.charts.iter().any(|n| n.id == link.chart_id)).then_some(link)
        })
        .filter(|l| linked.insert((l.strategy_id.clone(), l.chart_id.clone())))
        .collect();
    if let Some(shared) = read_sizing(raw.get("shared")) {
        c.shared = shared;
    }
    if let Some(view) = raw.get("view").and_then(Value::as_object) {
        c.view = View { x: num(view.get("x"), 0.0), y: num(view.get("y"), 0.0), zoom: num(view.get("zoom"), 1.0).clamp(0.25, 2.0) };
    }
    c.extra = rest(raw, &["charts", "strategies", "links", "shared", "view"]);
    c
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// `(x, y)`, moved down until a box of `w` by `h` there overlaps none of `boxes`.
pub fn clear_spot(boxes: &[Rect], x: f64, mut y: f64, w: f64, h: f64) -> (f64, f64) {
    while let Some(b) = boxes.iter().find(|b| x < b.x + b.w && b.x < x + w && y < b.y + b.h && b.y < y + h) {
        y = b.y + b.h + 16.0;
    }
    (x, y)
}

fn base36(mut n: u64) -> String {
    let mut s = Vec::new();
    loop {
        s.push(std::char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
        n /= 36;
        if n == 0 {
            break;
        }
    }
    s.iter().rev().collect()
}

fn bare(symbol: &str) -> &str {
    symbol.split_once(':').map_or(symbol, |(_, s)| s)
}

impl Canvas {
    /// An id no node or link of this canvas has.
    fn new_id(&self, prefix: &str, now: i64) -> String {
        let used = |id: &str| self.charts.iter().any(|n| n.id == id) || self.links.iter().any(|l| l.id == id);
        let stem = format!("{prefix}{}", base36(now.max(0) as u64));
        (1u64..).map(|seq| format!("{stem}{}", base36(seq))).find(|id| !used(id)).unwrap_or(stem)
    }

    pub fn can_link(&self, strategy_id: &str, chart_id: &str) -> bool {
        self.strategies.iter().any(|s| s.id == strategy_id)
            && self.charts.iter().any(|n| n.id == chart_id)
            && !self.links.iter().any(|l| l.chart_id == chart_id && l.strategy_id == strategy_id)
    }

    /// The links a chart runs, in the order they were made.
    pub fn links_of_chart(&self, chart_id: &str) -> Vec<&Link> {
        self.links.iter().filter(|l| l.chart_id == chart_id).collect()
    }

    pub fn effective_sizing<'a>(&'a self, link: &'a Link) -> &'a LiveSizing {
        link.sizing.as_ref().unwrap_or(&self.shared)
    }

    /// A magic number no link and no other run holds.
    pub fn free_magic(&self, taken: &[i64]) -> i64 {
        (MAGIC_FROM..).find(|m| !taken.contains(m) && self.links.iter().all(|l| l.magic != *m)).unwrap_or(MAGIC_FROM)
    }

    /// Add a chart at `at`, or under the others; returns its id.
    pub fn add_chart(&mut self, symbol: &str, timeframe: &str, at: Option<(f64, f64)>, now: i64) -> String {
        let next = self.charts.iter().fold(GAP, |y, n| y.max(n.y + CHART_H + GAP));
        let (x, y) = at.unwrap_or((CHART_X, next));
        let id = self.new_id("c", now);
        self.charts.push(ChartNode { id: id.clone(), symbol: symbol.into(), timeframe: timeframe.into(), preset: None, x, y, w: None, h: None, look: None, extra: Extra::new() });
        id
    }

    /// Add the card of strategy `id` unless it is there.
    pub fn add_strategy(&mut self, id: &str, at: Option<(f64, f64)>) {
        if self.strategies.iter().any(|s| s.id == id) {
            return;
        }
        let next = self.strategies.iter().fold(GAP, |y, n| y.max(n.y + STRATEGY_H + GAP));
        let (x, y) = at.unwrap_or((STRATEGY_X, next));
        self.strategies.push(StrategyNode { id: id.into(), x, y, w: None, h: None, extra: Extra::new() });
    }

    fn remove_links(&mut self, gone: impl Fn(&Link) -> bool) -> Vec<Link> {
        let (out, kept) = std::mem::take(&mut self.links).into_iter().partition(|l| gone(l));
        self.links = kept;
        out
    }

    /// Remove a chart and its links, whose runs must stop.
    pub fn remove_chart(&mut self, id: &str) -> Vec<Link> {
        self.charts.retain(|n| n.id != id);
        self.remove_links(|l| l.chart_id == id)
    }

    /// Remove a strategy card and its links, whose runs must stop.
    pub fn remove_strategy(&mut self, id: &str) -> Vec<Link> {
        self.strategies.retain(|n| n.id != id);
        self.remove_links(|l| l.strategy_id == id)
    }

    /// A chart of the market that does not run `strategy_id`, or a new one.
    fn free_chart(&mut self, symbol: &str, timeframe: &str, strategy_id: &str, now: i64) -> String {
        let found = self.charts.iter().find(|n| bare(&n.symbol) == bare(symbol) && n.timeframe == timeframe && self.can_link(strategy_id, &n.id));
        if let Some(n) = found {
            return n.id.clone();
        }
        let symbol = if symbol.contains(':') { symbol.to_string() } else { format!("mt5:{symbol}") };
        self.add_chart(&symbol, timeframe, None, now)
    }

    /// Bring what ran before the canvas onto it: each live run without a link becomes one under
    /// its key and magic, and each strategy a chart layout carried becomes a paused link, unless
    /// it already trades a chart of that market.
    pub fn migrate(&mut self, runs: &[LiveStrategy], chart_strategies: &[ChartStrategy], now: i64) -> bool {
        let mut changed = false;
        for run in runs {
            if self.links.iter().any(|l| l.id == run.key) {
                continue;
            }
            self.add_strategy(&run.id, None);
            let chart_id = self.free_chart(&run.symbol, &run.timeframe, &run.id, now);
            self.links.push(Link { id: run.key.clone(), strategy_id: run.id.clone(), chart_id, magic: run.magic, inputs: run.inputs.clone(), sizing: run.sizing.clone(), stopped: None, extra: Extra::new() });
            changed = true;
        }
        let taken: Vec<i64> = runs.iter().map(|r| r.magic).collect();
        for s in chart_strategies {
            let trades = self.links.iter().any(|l| {
                l.strategy_id == s.script_id
                    && self.charts.iter().any(|n| n.id == l.chart_id && bare(&n.symbol) == bare(&s.symbol) && n.timeframe == s.timeframe)
            });
            if trades {
                continue;
            }
            self.add_strategy(&s.script_id, None);
            let chart_id = self.free_chart(&s.symbol, &s.timeframe, &s.script_id, now);
            let (id, magic) = (self.new_id("l", now), self.free_magic(&taken));
            self.links.push(Link { id, strategy_id: s.script_id.clone(), chart_id, magic, inputs: s.inputs.clone(), sizing: None, stopped: None, extra: Extra::new() });
            changed = true;
        }
        changed
    }
}
