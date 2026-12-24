//! What a script declares and draws, and the trait a script engine implements. A script runs once
//! over whole series (oldest bar first) and calls the methods of [`ScriptRun`]. No script language
//! lives here.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use zentra_core::Ohlcv;

use crate::ta::{Series, Ta};

/// Input values by key.
pub type Inputs = serde_json::Map<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputType {
    Int,
    Float,
    Bool,
    String,
    Color,
    Symbol,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InputSpec {
    pub key: std::string::String,
    pub title: std::string::String,
    #[serde(rename = "type")]
    pub kind: InputType,
    pub defval: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<std::string::String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<std::string::String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<std::string::String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline: Option<std::string::String>,
}

impl InputSpec {
    pub fn new(key: &str, title: &str, kind: InputType, defval: Value) -> Self {
        Self { key: key.into(), title: title.into(), kind, defval, min: None, max: None, step: None, options: None, group: None, tooltip: None, inline: None }
    }
}

/// The options of an `input()` call.
#[derive(Debug, Clone, Default)]
pub struct InputOptions {
    pub title: Option<String>,
    /// `color` or `symbol`; the default's type decides otherwise.
    pub kind: Option<InputType>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub options: Option<Vec<String>>,
    pub group: Option<String>,
    pub tooltip: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptPlot {
    pub title: String,
    pub values: Series,
    pub color: Option<String>,
    pub width: f64,
    pub kind: String,
    pub line_style: String,
}

#[derive(Debug, Clone, Default)]
pub struct PlotOptions {
    pub color: Option<String>,
    pub width: Option<f64>,
    pub style: Option<String>,
    pub line_style: Option<String>,
}

/// A zone between two bars (indices into the series), drawn as a filled box.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptBox {
    pub left: i64,
    pub right: i64,
    pub top: f64,
    pub bottom: f64,
    pub color: String,
    pub border: Option<String>,
    pub text: Option<String>,
    pub text_color: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct BoxOptions {
    pub color: Option<String>,
    pub border: Option<String>,
    pub text: Option<String>,
    pub text_color: Option<String>,
}

/// A text tag at a bar and price.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptLabel {
    pub bar: i64,
    pub price: f64,
    pub text: String,
    pub color: Option<String>,
    pub text_color: Option<String>,
    pub style: String,
    pub size: String,
}

#[derive(Debug, Clone, Default)]
pub struct LabelOptions {
    pub color: Option<String>,
    pub text_color: Option<String>,
    pub style: Option<String>,
    pub size: Option<String>,
}

/// A strategy's wanted position per bar, read at the bar's close and acted on at the next bar's
/// open. `signal`: 1 long, -1 short, 0 flat, `None` keep the previous wish.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScriptTarget {
    pub signal: Series,
    pub volume: Series,
    pub sl: Series,
    pub tp: Series,
    /// `Some(false)` when `target()` got no volume: a backtest then sizes each position by the
    /// strategy's order size property.
    #[serde(default)]
    pub sized: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct TargetOptions {
    pub volume: Option<Series>,
    pub sl: Option<Series>,
    pub tp: Option<Series>,
}

/// Drawings past this many per script are dropped: a script in a loop must not flood the chart.
pub const MAX_DRAWINGS: usize = 500;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScriptResult {
    pub title: String,
    pub overlay: bool,
    pub precision: Option<f64>,
    pub inputs: Vec<InputSpec>,
    pub plots: Vec<ScriptPlot>,
    pub boxes: Vec<ScriptBox>,
    pub labels: Vec<ScriptLabel>,
    /// The default lot size, when the script declared `strategy()`.
    pub strategy: Option<f64>,
    pub target: Option<ScriptTarget>,
}

impl Default for ScriptResult {
    fn default() -> Self {
        Self { title: "Script".into(), overlay: true, precision: None, inputs: Vec::new(), plots: Vec::new(), boxes: Vec::new(), labels: Vec::new(), strategy: None, target: None }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScriptError {
    pub message: String,
    /// The script's own 1-based line, when the engine knows it.
    pub line: Option<u32>,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "Line {line}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for ScriptError {}

impl From<String> for ScriptError {
    fn from(message: String) -> Self {
        Self { message, line: None }
    }
}
impl From<&str> for ScriptError {
    fn from(message: &str) -> Self {
        Self::from(message.to_string())
    }
}

/// A compiled script. A JavaScript engine implements this; so does any closure.
pub trait Script {
    fn run(&self, cx: &mut ScriptRun) -> Result<(), ScriptError>;
}

impl<F: Fn(&mut ScriptRun) -> Result<(), ScriptError>> Script for F {
    fn run(&self, cx: &mut ScriptRun) -> Result<(), ScriptError> {
        self(cx)
    }
}

/// Compiles the script again, once on each thread that runs it.
pub type Compile = Arc<dyn Fn() -> Result<Box<dyn Script>, ScriptError> + Send + Sync>;

/// Another symbol's bars lined up with the chart's: `None` where it has no bar at a bar's time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComparisonSeries {
    pub symbol: String,
    pub open: Series,
    pub high: Series,
    pub low: Series,
    pub close: Series,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    pub symbol: String,
    pub bars: Vec<Ohlcv>,
}

/// Other symbols' bars, keyed by the value of the symbol input that names each.
pub type ComparisonBars = BTreeMap<String, Comparison>;

/// Bar series extracted once and shared by every run over them.
#[derive(Debug, Clone, Default)]
pub struct PreparedBars {
    pub bars: Vec<Ohlcv>,
    pub open: Vec<f64>,
    pub high: Vec<f64>,
    pub low: Vec<f64>,
    pub close: Vec<f64>,
    pub volume: Vec<f64>,
    pub time: Vec<i64>,
    pub hl2: Vec<f64>,
    pub hlc3: Vec<f64>,
    pub ohlc4: Vec<f64>,
    comparisons: HashMap<String, ComparisonSeries>,
}

/// Lines `other` up with the chart's bar times; both run oldest first.
fn align(time: &[i64], symbol: &str, other: &[Ohlcv]) -> ComparisonSeries {
    let n = time.len();
    let mut out = ComparisonSeries { symbol: symbol.into(), open: vec![None; n], high: vec![None; n], low: vec![None; n], close: vec![None; n] };
    let mut j = 0;
    for (i, &t) in time.iter().enumerate() {
        while other.get(j).is_some_and(|b| b.time_ms < t) {
            j += 1;
        }
        let Some(b) = other.get(j).filter(|b| b.time_ms == t) else { continue };
        out.open[i] = Some(b.open);
        out.high[i] = Some(b.high);
        out.low[i] = Some(b.low);
        out.close[i] = Some(b.close);
    }
    out
}

impl PreparedBars {
    pub fn new(bars: Vec<Ohlcv>, comparisons: &ComparisonBars) -> Self {
        let map = |f: fn(&Ohlcv) -> f64| bars.iter().map(f).collect::<Vec<f64>>();
        let time: Vec<i64> = bars.iter().map(|b| b.time_ms).collect();
        let comparisons = comparisons.iter().map(|(k, c)| (k.clone(), align(&time, &c.symbol, &c.bars))).collect();
        Self {
            open: map(|b| b.open),
            high: map(|b| b.high),
            low: map(|b| b.low),
            close: map(|b| b.close),
            volume: map(|b| b.volume),
            hl2: map(Ohlcv::hl2),
            hlc3: map(Ohlcv::typical_price),
            ohlc4: map(|b| (b.open + b.high + b.low + b.close) / 4.0),
            time,
            comparisons,
            bars,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RunOptions {
    /// A runtime error returns what the script declared up to that point.
    pub tolerant: bool,
    /// Record no plots, boxes or labels.
    pub headless: bool,
}

/// What a running script reads and calls.
pub struct ScriptRun<'a> {
    pub data: &'a PreparedBars,
    pub ta: Ta<'a>,
    overrides: &'a Inputs,
    headless: bool,
    result: ScriptResult,
}

fn finite(v: f64, name: &str) -> Result<f64, ScriptError> {
    if v.is_finite() { Ok(v) } else { Err(format!("{name} must be a number").into()) }
}

/// Rounding with halves up, as the script language rounds.
pub(crate) fn js_round(v: f64) -> f64 {
    let r = v.floor();
    if v - r >= 0.5 { r + 1.0 } else { r }
}

fn non_empty(v: Option<String>) -> Option<String> {
    v.filter(|s| !s.is_empty())
}

fn one_of(v: Option<String>, allowed: &[&str], fallback: &str) -> String {
    v.filter(|v| allowed.contains(&v.as_str())).unwrap_or_else(|| fallback.into())
}

impl<'a> ScriptRun<'a> {
    pub fn indicator(&mut self, title: &str, overlay: Option<bool>, precision: Option<f64>) {
        if !title.trim().is_empty() {
            self.result.title = title.trim().into();
        }
        if let Some(overlay) = overlay {
            self.result.overlay = overlay;
        }
        if precision.is_some() {
            self.result.precision = precision;
        }
    }

    pub fn strategy(&mut self, title: &str, overlay: Option<bool>, volume: Option<f64>) {
        self.indicator(title, overlay, None);
        self.result.strategy = Some(volume.filter(|v| *v > 0.0).unwrap_or(0.1));
    }

    /// Declares an input and returns its value: the override, or `defval`.
    pub fn input(&mut self, key: &str, defval: impl Into<Value>, o: InputOptions) -> Result<Value, ScriptError> {
        let defval = defval.into();
        if key.is_empty() {
            return Err("input needs a key, such as input(\"length\", 14)".into());
        }
        if self.result.inputs.iter().any(|i| i.key == key) {
            return Err(format!("input \"{key}\" is declared twice").into());
        }
        let kind = match (&defval, o.kind) {
            (_, Some(InputType::Color)) => InputType::Color,
            (Value::String(_), Some(InputType::Symbol)) => InputType::Symbol,
            (Value::Bool(_), _) => InputType::Bool,
            (Value::String(_), _) => InputType::String,
            (Value::Number(n), _) if n.as_f64().is_some_and(|v| v.fract() == 0.0) => InputType::Int,
            (Value::Number(_), _) => InputType::Float,
            _ => return Err("input default must be a number, a boolean or a string".into()),
        };
        let mut spec = InputSpec::new(key, o.title.as_deref().unwrap_or(key), kind, defval.clone());
        spec.min = o.min;
        spec.max = o.max;
        spec.step = o.step;
        spec.options = o.options;
        spec.group = o.group;
        spec.tooltip = o.tooltip;
        self.result.inputs.push(spec);
        Ok(self.overrides.get(key).cloned().unwrap_or(defval))
    }

    /// `input()` of a number.
    pub fn input_number(&mut self, key: &str, defval: impl Into<Value>) -> Result<f64, ScriptError> {
        let value = self.input(key, defval, InputOptions::default())?;
        value.as_f64().ok_or_else(|| format!("input \"{key}\" must be a number").into())
    }

    pub fn target(&mut self, signal: &[Option<f64>], o: TargetOptions) -> Result<(), ScriptError> {
        let Some(default) = self.result.strategy else { return Err("call strategy() before target()".into()) };
        if self.result.target.is_some() {
            return Err("target() can be called once".into());
        }
        let n = self.data.bars.len();
        let per_bar = |s: &Option<Series>| -> Series { (0..n).map(|i| s.as_ref().and_then(|s| s.get(i).copied().flatten()).filter(|v| v.is_finite())).collect() };
        let sign = |v: f64| if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 };
        self.result.target = Some(ScriptTarget {
            signal: (0..n).map(|i| signal.get(i).copied().flatten().filter(|v| v.is_finite()).map(sign)).collect(),
            volume: if o.volume.is_none() { vec![Some(default); n] } else { per_bar(&o.volume) },
            sl: per_bar(&o.sl),
            tp: per_bar(&o.tp),
            sized: Some(o.volume.is_some()),
        });
        Ok(())
    }

    /// `values` is a series over the bars, or one number for a flat line.
    pub fn plot<'x>(&mut self, values: impl Into<crate::ta::Src<'x>>, title: &str, o: PlotOptions) {
        if self.headless {
            return;
        }
        let values = values.into();
        let title = if title.is_empty() { format!("Plot {}", self.result.plots.len() + 1) } else { title.into() };
        self.result.plots.push(ScriptPlot {
            title,
            values: (0..self.data.bars.len()).map(|i| values.at(i)).collect(),
            color: o.color,
            width: o.width.unwrap_or(1.0),
            kind: one_of(o.style, &["line", "area", "step", "histogram", "columns", "circles", "cross"], "line"),
            line_style: one_of(o.line_style, &["solid", "dashed", "dotted"], "solid"),
        });
    }

    pub fn draw_box(&mut self, left: f64, right: f64, top: f64, bottom: f64, o: BoxOptions) -> Result<(), ScriptError> {
        if self.headless || self.result.boxes.len() >= MAX_DRAWINGS {
            return Ok(());
        }
        let (top, bottom) = (finite(top, "box top")?, finite(bottom, "box bottom")?);
        self.result.boxes.push(ScriptBox {
            left: js_round(finite(left, "box left")?) as i64,
            right: js_round(finite(right, "box right")?) as i64,
            top: top.max(bottom),
            bottom: top.min(bottom),
            color: o.color.unwrap_or_else(|| "rgba(41, 98, 255, 0.2)".into()),
            border: non_empty(o.border),
            text: non_empty(o.text),
            text_color: non_empty(o.text_color),
        });
        Ok(())
    }

    pub fn label(&mut self, bar: f64, price: f64, text: &str, o: LabelOptions) -> Result<(), ScriptError> {
        if self.headless || self.result.labels.len() >= MAX_DRAWINGS {
            return Ok(());
        }
        self.result.labels.push(ScriptLabel {
            bar: js_round(finite(bar, "label bar")?) as i64,
            price: finite(price, "label price")?,
            text: text.into(),
            color: non_empty(o.color),
            text_color: non_empty(o.text_color),
            style: one_of(o.style, &["up", "down", "left", "right", "none"], "none"),
            size: one_of(o.size, &["tiny", "small", "normal", "large"], "small"),
        });
        Ok(())
    }

    pub fn symbol_bars(&self, key: &str) -> Result<ComparisonSeries, ScriptError> {
        if let Some(found) = self.data.comparisons.get(key) {
            return Ok(found.clone());
        }
        // Reading the inputs runs over no bars and loads no symbol.
        if self.data.bars.is_empty() {
            return Ok(ComparisonSeries { symbol: key.into(), ..ComparisonSeries::default() });
        }
        if key.is_empty() {
            return Err("symbolBars(): no comparison symbol. Set the symbol input: this chart symbol has no usual pair.".into());
        }
        Err(format!("symbolBars(\"{key}\"): no bars loaded. Pass the value of a symbol input, input(key, '', {{ type: 'symbol' }}); live trading does not load other symbols yet.").into())
    }
}

/// Run a compiled script over prepared bars with `overrides` for its inputs.
pub fn run_prepared(script: &dyn Script, data: &PreparedBars, overrides: &Inputs, opts: RunOptions) -> Result<ScriptResult, ScriptError> {
    let mut cx = ScriptRun { data, ta: Ta { bars: &data.bars }, overrides, headless: opts.headless, result: ScriptResult::default() };
    match script.run(&mut cx) {
        Err(err) if !opts.tolerant => Err(err),
        _ => Ok(cx.result),
    }
}

/// The values of a script's symbol inputs, each once; `""` asks for the chart symbol's usual pair.
pub fn comparison_keys(schema: &[InputSpec], values: &Inputs) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for spec in schema.iter().filter(|i| i.kind == InputType::Symbol) {
        let value = values.get(&spec.key).unwrap_or(&spec.defval);
        let key = value.as_str().map_or_else(|| value.to_string(), str::to_string);
        if !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

/// Loads each key's bars through `fetch`; `pair` names the chart symbol's usual pair. A key with
/// no symbol to read is left out: the script reports it when it asks for it.
pub fn load_comparisons(
    keys: &[String],
    chart_symbol: &str,
    pair: impl Fn(&str) -> Option<String>,
    mut fetch: impl FnMut(&str) -> Result<Vec<Ohlcv>, String>,
) -> Result<ComparisonBars, String> {
    let mut out = ComparisonBars::new();
    for key in keys {
        let symbol = if key.is_empty() { pair(chart_symbol) } else { Some(key.clone()) };
        if let Some(symbol) = symbol {
            let bars = fetch(&symbol)?;
            out.insert(key.clone(), Comparison { symbol, bars });
        }
    }
    Ok(out)
}

/// Tells cached bar sets apart when their comparison symbols differ.
pub fn comparison_tag(comparisons: &ComparisonBars) -> String {
    if comparisons.is_empty() {
        return String::new();
    }
    let mut list: Vec<String> = comparisons.iter().map(|(k, c)| format!("{k}={}", c.symbol)).collect();
    list.sort();
    format!("|{}", list.join(","))
}
