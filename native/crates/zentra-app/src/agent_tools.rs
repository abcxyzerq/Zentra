//! The tools an agent may call, the same names, parameters and answers as the old Zentra.
//! None trades; keep it that way: `test/agent_app.rs` pins the list and walks every tool.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use iced::Task;
use serde_json::{Map, Value, json};
use zentra_algo::script::InputSpec;
use zentra_algo::sweep::{RankBy, TOP_K_PER_METRIC};
use zentra_core::{InputValue, Ohlcv, normalize_timeframe, timeframe_to_ms};
use zentra_drawings::{Anchor, Drawing, DrawingStyle};
use zentra_indicators::Request as BarsRequest;
use zentra_workspace::grid::LayoutId;
use zentra_workspace::workspace::SyncLink;

use super::super::backtest_settings::{PRESETS_KEY, Saved, delete_preset, presets_of, save_preset};
use super::super::cell::{input_to_value, value_to_input};
use super::super::script_store::{SavedScript, is_strategy};
use super::super::study_app;
use super::work::{self, Call, Source, Sweep};
use super::{AgentMsg, Done, FETCH, Kind, PAGE};
use crate::demo_data::{DEMO_SYMBOLS, find_demo_spec};
use crate::feed::FeedCommand;
use crate::state::{App, ChartKey, Message, RightPanel};

const DEFAULT_BARS: usize = 500;
const MAX_BARS: usize = 20_000;
/// Runs a sweep returns by default.
const DEFAULT_TOP: usize = 10;
const DEFAULT_SPAN_BARS: usize = 500;
const MAX_NAME: usize = 200;
const MAX_SOURCE: usize = 1024 * 1024;
const MAX_POINTS: usize = 1000;
const SCRIPT_PREFIX: &str = "script:";
const TRADE_REFUSED: &str = "the Trade panel is not available to agents";

pub struct Tool {
    pub name: &'static str,
    pub description: String,
    pub schema: Value,
    /// Changing tools run one at a time, in call order.
    pub mutates: bool,
}

pub enum Out {
    Ready(Value),
    Wait(Kind, Task<Message>, Arc<AtomicBool>),
}

fn wait(kind: Kind, task: Task<Message>) -> Result<Out, String> {
    Ok(Out::Wait(kind, task, Arc::default()))
}

/// One input of an indicator, whichever kind of indicator it is.
#[derive(Debug, Clone)]
pub struct Field {
    pub key: String,
    /// `int`, `float`, `bool` or `string`.
    pub kind: &'static str,
    pub options: Vec<String>,
    pub defval: Value,
}

impl Field {
    pub fn of_spec(i: &InputSpec) -> Field {
        use zentra_algo::script::InputType as T;
        let kind = match i.kind {
            T::Int => "int",
            T::Float => "float",
            T::Bool => "bool",
            T::String | T::Color | T::Symbol => "string",
        };
        Field { key: i.key.clone(), kind, options: i.options.clone().unwrap_or_default(), defval: i.defval.clone() }
    }

    fn of_value(key: &str, v: &InputValue, options: &[&str]) -> Field {
        let kind = match v {
            InputValue::Int(_) => "int",
            InputValue::Float(_) => "float",
            InputValue::Bool(_) => "bool",
            InputValue::Str(_) | InputValue::Color(_) => "string",
        };
        Field { key: key.into(), kind, options: options.iter().map(|s| s.to_string()).collect(), defval: input_to_value(v) }
    }

    fn json(&self) -> Value {
        let mut out = json!({"key": self.key, "type": self.kind, "defval": self.defval});
        if !self.options.is_empty() {
            out["options"] = json!(self.options);
        }
        out
    }
}

/// The first key the indicator does not declare, or a value of the wrong type.
pub fn check_inputs(fields: &[Field], inputs: &Map<String, Value>) -> Result<(), String> {
    for (key, value) in inputs {
        let field = fields.iter().find(|f| f.key == *key).ok_or_else(|| format!("unknown input {}", short(key)))?;
        let typed = match field.kind {
            "int" => value.as_i64().is_some() || value.as_f64().is_some_and(|v| v.fract() == 0.0 && v.abs() < 1e15),
            "float" => value.as_f64().is_some(),
            "bool" => value.is_boolean(),
            _ => value.as_str().is_some_and(|s| s.len() <= 4000),
        };
        let listed = field.options.is_empty() || value.as_str().is_some_and(|v| field.options.iter().any(|o| o == v));
        if !(typed && listed) {
            let want = match field.kind {
                _ if !field.options.is_empty() => format!("one of {}", field.options.join(", ")),
                "int" => "an integer".into(),
                "float" => "a number".into(),
                "bool" => "a boolean".into(),
                _ => "a string".into(),
            };
            return Err(format!("input {key} must be {want}"));
        }
    }
    Ok(())
}

/// What `add_indicator` waits with for a script's inputs.
pub struct AddScript {
    key: ChartKey,
    id: String,
    inputs: Map<String, Value>,
}

/// `get_bars` while the terminal pages back.
pub struct BarsWait {
    head: Value,
    symbol: String,
    served: String,
    timeframe: String,
    from: Option<i64>,
    limit: usize,
    bars: Vec<Ohlcv>,
}

impl BarsWait {
    fn request(&self, to: Option<i64>) -> BarsRequest {
        BarsRequest { symbol: self.served.clone(), timeframe: self.timeframe.clone(), limit: (self.limit - self.bars.len()).min(PAGE), from: self.from, to }
    }

    /// Puts an older page in front; returns the request for the one before it, if wanted.
    pub fn take(&mut self, mut page: Vec<Ohlcv>) -> Option<BarsRequest> {
        let full = page.len() >= (self.limit - self.bars.len()).min(PAGE);
        if let Some(oldest) = self.bars.first().map(|b| b.time_ms) {
            page.retain(|b| b.time_ms < oldest);
        }
        let grew = !page.is_empty();
        page.append(&mut self.bars);
        self.bars = page;
        let first = self.bars.first()?.time_ms;
        (full && grew && self.bars.len() < self.limit && self.from.is_none_or(|f| first > f)).then(|| self.request(Some(first - 1)))
    }

    pub fn answer(&mut self) -> Result<Value, String> {
        if self.bars.is_empty() {
            return Err(format!("No data provider serves {}.", self.symbol));
        }
        let start = self.bars.len().saturating_sub(self.limit);
        let mut out = self.head.clone();
        out["bars"] = bars_json(&self.bars[start..]);
        Ok(out)
    }
}

fn bars_json(bars: &[Ohlcv]) -> Value {
    bars.iter().map(|b| json!({"time": b.time_ms, "open": b.open, "high": b.high, "low": b.low, "close": b.close, "volume": b.volume})).collect()
}

pub struct PerfWait {
    duration: u64,
    started: Instant,
    views: BTreeMap<String, u64>,
    runs: BTreeMap<String, u64>,
    cpu: Option<f64>,
}

fn tool(name: &'static str, mutates: bool, required: &[&str], properties: Value, description: impl Into<String>) -> Tool {
    let mut schema = json!({"type": "object", "properties": properties});
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    Tool { name, description: description.into(), schema, mutates }
}

/// `tab`, `cell` and the given properties.
fn targeted(extra: Value) -> Value {
    let mut out = json!({
        "tab": {"type": "string", "description": "Tab id from get_state. Defaults to the tab in front."},
        "cell": {"type": "string", "description": "Chart id within the tab. Defaults to the tab's active chart."},
    });
    if let (Some(out), Value::Object(extra)) = (out.as_object_mut(), extra) {
        out.extend(extra);
    }
    out
}

static TOOLS: LazyLock<Vec<Tool>> = LazyLock::new(catalogue);

fn catalogue() -> Vec<Tool> {
    let s = || json!({"type": "string"});
    let n = || json!({"type": "number"});
    let o = || json!({"type": "object"});
    let b = || json!({"type": "boolean"});
    let id = || json!({"type": "string", "description": "Script id from list_scripts."});
    let keys = work::property_keys().join(", ");
    let strategy = |extra: Value| {
        let mut out = targeted(json!({"id": id(), "source": {"type": "string", "description": "Unsaved strategy source. Give id or source, not both."}, "symbol": s(), "timeframe": s(),
            "from": {"type": "number", "description": "Range start, epoch ms."}, "to": {"type": "number", "description": "Range end, epoch ms."},
            "inputs": {"type": "object", "description": "Script input values by key."}, "properties": {"type": "object", "description": "Strategy property values by key."}}));
        if let (Some(out), Value::Object(extra)) = (out.as_object_mut(), extra) {
            out.extend(extra);
        }
        out
    };
    vec![
        tool("get_state", false, &[], json!({}), "List the tabs, their layouts and charts (symbol, timeframe, indicators, drawing count), the theme, the MT5 connection and the window state."),
        tool("inspect_chart", false, &[], targeted(json!({})), "Describe what a chart currently draws: panes, series and overlays."),
        tool("screenshot", false, &[], targeted(json!({"whole": b()})), "Capture a chart as a PNG, or with whole: true the visible layout of the tab. The tab must be in front, with nothing open over the charts. The picture shows the charts as on screen: prices, indicators, drawings, trade lines and the legend."),
        tool("get_bars", false, &[], targeted(json!({"symbol": s(), "timeframe": s(), "from": n(), "to": n(), "limit": {"type": "integer"}})),
            format!("Read price bars for the chart's symbol and timeframe unless symbol or timeframe is given (the chart does not change). from and to are epoch ms. limit defaults to {DEFAULT_BARS}, at most {MAX_BARS}.")),
        tool("get_logs", false, &[], json!({"since": n(), "level": {"type": "string", "enum": ["error", "warn"]}}), "Read the app's recent errors since agents were allowed."),
        tool("set_symbol", true, &["symbol"], targeted(json!({"symbol": s()})), "Change a chart's symbol, as the symbol picker does (the layout saves it)."),
        tool("set_timeframe", true, &["timeframe"], targeted(json!({"timeframe": s()})), "Change a chart's timeframe, as the timeframe menu does (for example \"15\", \"60\", \"1D\")."),
        tool("set_layout", true, &["layout"], json!({"tab": s(), "layout": s()}), "Set the tab's chart layout by id, such as \"1\", \"2h\", \"4\", \"3-left\" or \"g3x2\" (rows by columns)."),
        tool("set_active_cell", true, &[], targeted(json!({})), "Make a chart the tab's active one."),
        tool("maximize_cell", true, &[], targeted(json!({"restore": b()})), "Maximize a chart within its tab. With restore: true, restore the layout instead."),
        tool("set_active_tab", true, &["id"], json!({"id": {"type": "string", "description": "Tab id from get_state."}}), "Bring a tab to the front."),
        tool("list_indicator_types", false, &[], json!({}), "List the built-in indicator types and the saved scripts that add_indicator takes."),
        tool("add_indicator", true, &["type"], targeted(json!({"type": s(), "inputs": o()})), "Add an indicator by type from list_indicator_types, with optional inputs. Makes the target cell the active one first. Returns the new indicator's id and input schema."),
        tool("update_indicator", true, &["id", "inputs"], targeted(json!({"id": s(), "inputs": o()})), "Change an indicator's input values."),
        tool("remove_indicator", true, &["id"], targeted(json!({"id": s()})), "Remove an indicator from a chart."),
        tool("add_drawing", true, &["type", "points"], targeted(json!({"type": {"type": "string", "description": "Drawing type, such as trendline, hline, vline, rect."}, "points": {"type": "array"}, "style": o()})),
            "Add a drawing. points are {time (epoch ms), price} anchors; style is a partial drawing style (for example color, width). Returns the drawing id."),
        tool("remove_drawing", true, &["id"], targeted(json!({"id": s()})), "Remove a drawing by id."),
        tool("list_drawings", false, &[], targeted(json!({})), "List a chart's drawings (id, type, anchors, style)."),
        tool("toggle_panel", true, &["id"], json!({"tab": s(), "id": s(), "open": {"type": "boolean", "description": "Omit to flip it."}}),
            "Open or close a side panel by id (get_state lists the open one). The Trade panel is refused."),
        tool("list_scripts", false, &[], json!({}), "List the saved scripts: id, name, kind (indicator or strategy), author (user or agent), mine (true when this connection may update or delete it) and when each was last saved."),
        tool("read_script", false, &["id"], json!({"id": id()}), "Read a saved script's name, kind and source."),
        tool("save_script", true, &["source"], json!({"id": id(), "name": s(), "source": s()}),
            "Save a script. Without id, creates a new one. With the id of a script this connection may edit (mine in list_scripts), updates it. With the id of any other script (the user's, another agent's, or one the user has an unsaved draft of), saves a copy named \"<name> (agent)\" and returns its id: the original stays as it is. Returns the id, the kind and a syntax check."),
        tool("save_preset", true, &["id", "name", "inputs"], json!({"id": id(), "name": s(), "inputs": o(), "properties": o(), "score": o()}),
            "Save a named preset of a strategy for the Backtest panel's preset menu, where the user applies it in one click. inputs are the script's input values by key; properties, if given, are strategy property values. score optionally records the run it came from: {symbol, timeframe, netPct, profitFactor, drawdownPct, trades}, with netPct and drawdownPct in percent of the starting capital. A preset of the same name on that strategy is replaced."),
        tool("delete_preset", true, &["id", "name"], json!({"id": id(), "name": s()}), "Delete a strategy's preset by name. Returns the names of its presets left."),
        tool("delete_script", true, &["id"], json!({"id": id()}), "Delete a saved script. Only scripts this connection may edit (mine in list_scripts) can be deleted."),
        tool("run_script", true, &["id"], targeted(json!({"id": id()})),
            "Add a saved script to a chart, or run its saved code where it already is. Makes the target cell the active one first. A strategy is not added to a chart: it goes on the Strategies canvas instead, stopped, and `strategies` is true. Returns the run's error (or null), the time it took in ms, and a summary of what it draws."),
        tool("backtest", false, &[], strategy(json!({"trades": b()})),
            format!("Backtest a strategy over real bars. Give a saved script id, or source to run unsaved code. Uses the target chart's symbol and timeframe unless given, and its loaded span as the range unless from/to (epoch ms) are given. inputs override the script's inputs; properties override the strategy properties ({keys}). Returns the statistics, drawdown and the assumptions used. trades: true adds the trade list, at most 1000. Runs headless and changes nothing on the chart.")),
        tool("backtest_sweep", false, &["axes"], strategy(json!({"axes": {"type": "array"}, "rankBy": {"type": "string", "enum": ["net", "profitFactor", "winRate", "drawdown"]}, "top": {"type": "integer"}, "split": n()})),
            format!("Backtest a strategy over every combination of the given input values, on several worker threads, and rank the runs. Strategy, market, range, inputs and properties work as in backtest; inputs set the values the axes do not vary. axes: [{{ key, from, to, step }}] for a number input, or [{{ key, values: [...] }}] for any input. rankBy: net (default), profitFactor, winRate or drawdown. split (epoch ms) holds the trades after it back as out-of-sample. Returns the number of combinations tested, the top runs (top, default {DEFAULT_TOP}, at most {TOP_K_PER_METRIC}) and the best run's full statistics. Runs headless and changes nothing on the chart.")),
        tool("perf_sample", false, &["durationMs"], json!({"durationMs": {"type": "integer", "description": "Sample window in ms, 1000 to 60000."}}),
            "Measure what the app does for durationMs (1000 to 60000): interface rebuilds per second (total and per tab), script runs, running animations and CPU percent of the app process tree. Reads only. A minimized window is throttled, and the report says so."),
    ]
}

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.name == name)
}

pub fn list() -> Value {
    json!({"tools": TOOLS.iter().map(|t| json!({"name": t.name, "description": t.description, "inputSchema": t.schema})).collect::<Vec<_>>()})
}

/// The first problem with `params`. Unknown keys are ignored.
pub fn validate(schema: &Value, params: &Value) -> Option<String> {
    let Some(map) = params.as_object() else { return Some("arguments must be an object".into()) };
    for key in schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        if !map.contains_key(key) {
            return Some(format!("missing required parameter: {key}"));
        }
    }
    for (key, spec) in schema["properties"].as_object()? {
        let Some(v) = map.get(key) else { continue };
        let kind = spec["type"].as_str().unwrap_or_default();
        let ok = match kind {
            "integer" => v.as_i64().is_some() || v.as_f64().is_some_and(|f| f.fract() == 0.0),
            "number" => v.as_f64().is_some(),
            "string" => v.is_string(),
            "boolean" => v.is_boolean(),
            "array" => v.is_array(),
            "object" => v.is_object(),
            _ => false,
        };
        if !ok {
            return Some(format!("parameter {key} must be {kind}"));
        }
        if let Some(allowed) = spec["enum"].as_array()
            && !allowed.contains(v)
        {
            let names: Vec<&str> = allowed.iter().filter_map(Value::as_str).collect();
            return Some(format!("parameter {key} must be one of {}", names.join(", ")));
        }
    }
    None
}

/// A piece of an argument, short enough to repeat in an error.
fn short(s: &str) -> String {
    s.chars().take(80).collect()
}

fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args[key].as_str().filter(|s| !s.is_empty()).ok_or_else(|| format!("{key} is required"))
}

fn optional<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args[key].as_str().filter(|s| !s.is_empty())
}

/// Epoch ms within reach.
fn time_of(args: &Value, key: &str) -> Result<Option<i64>, String> {
    match args[key].as_f64() {
        None => Ok(None),
        Some(t) if (0.0..1e14).contains(&t) => Ok(Some(t as i64)),
        Some(_) => Err(format!("{key} must be a time in epoch ms")),
    }
}

fn source_of(args: &Value) -> Result<&str, String> {
    let source = text(args, "source")?;
    if source.len() > MAX_SOURCE { Err("source is too large".into()) } else { Ok(source) }
}

fn kind_of(source: &str) -> &'static str {
    if is_strategy(source) { "strategy" } else { "indicator" }
}

/// Whether the agent calling with `session` may update or delete `s` in place.
pub fn can_edit(s: &SavedScript, session: Option<&str>) -> bool {
    s.by_agent && s.owner.as_deref().is_none_or(|o| Some(o) == session)
}

fn timeframe_of(raw: &str) -> Result<String, String> {
    let tf = normalize_timeframe(raw);
    let known = matches!(tf.as_str(), "D" | "W" | "M" | "15S" | "30S") || tf.parse::<u32>().is_ok_and(|n| (1..=1440).contains(&n));
    if raw.len() <= 8 && known { Ok(tf) } else { Err(format!("unknown timeframe {}", short(raw))) }
}

impl App {
    /// The tab and chart a call addresses: an explicit id keeps hitting the same chart when the
    /// user switches tabs.
    fn agent_target(&self, args: &Value) -> Result<ChartKey, String> {
        let tab = args["tab"].as_str().map_or_else(|| self.tab_id(), str::to_string);
        let workspace = &self.doc.tab(&tab).ok_or_else(|| format!("no tab {}", short(&tab)))?.workspace;
        let cell = args["cell"].as_str().map_or_else(|| workspace.active().id.clone(), str::to_string);
        let key = (tab, cell);
        if self.cells.contains_key(&key) { Ok(key) } else { Err(format!("no cell {} in tab {}", short(&key.1), key.0)) }
    }

    /// Runs `f` with `key` as the chart in use, then goes back.
    fn with_chart<R>(&mut self, key: &ChartKey, f: impl FnOnce(&mut App) -> R) -> R {
        let before = std::mem::replace(&mut self.active, key.clone());
        let out = f(self);
        self.active = before;
        out
    }

    fn agent_activate(&mut self, key: &ChartKey) {
        if key.0 == self.tab_id() {
            self.activate(key.clone());
        } else if let Some(tab) = self.doc.tab_mut(&key.0) {
            tab.workspace.set_active(&key.1);
        }
    }

    /// The symbol as the data serves it; the chart's own is taken as it is.
    fn agent_symbol(&self, chart: &str, wanted: &str) -> Result<String, String> {
        let no = || format!("No data provider serves {}.", short(wanted));
        if wanted.len() > 64 {
            return Err(no());
        }
        if wanted == chart {
            return Ok(chart.into());
        }
        if !self.feed_symbols.is_empty() {
            return self.feed_symbols.iter().find(|s| s.name.eq_ignore_ascii_case(wanted)).map(|s| s.name.clone()).ok_or_else(no);
        }
        if self.feed_connected {
            return Ok(wanted.into());
        }
        find_demo_spec(wanted).map(|s| s.ticker.to_string()).ok_or_else(no)
    }

    fn agent_script(&self, args: &Value) -> Result<SavedScript, String> {
        let id = text(args, "id")?;
        self.scripts.get(id).cloned().ok_or_else(|| format!("no script {}", short(id)))
    }

    pub(super) fn agent_tool(&mut self, id: u64, name: &str, args: &Value, session: Option<&str>) -> Result<Out, String> {
        match name {
            "get_state" => Ok(Out::Ready(self.agent_state())),
            "inspect_chart" => {
                let key = self.agent_target(args)?;
                Ok(Out::Ready(json!({"tab": key.0, "cell": key.1, "scene": self.agent_scene(&key)})))
            }
            "screenshot" => self.agent_screenshot(id, args),
            "get_bars" => self.agent_get_bars(id, args),
            "get_logs" => {
                let since = args["since"].as_f64();
                let level = args["level"].as_str();
                let entries: Vec<Value> = self
                    .agent
                    .log
                    .iter()
                    .filter(|e| since.is_none_or(|s| e.0 as f64 >= s) && level.is_none_or(|l| l == e.1))
                    .map(|e| json!({"at": e.0, "level": e.1, "message": e.2}))
                    .collect();
                Ok(Out::Ready(json!({"entries": entries})))
            }
            "set_symbol" => {
                let key = self.agent_target(args)?;
                let wanted = text(args, "symbol")?;
                let symbol = self.agent_symbol(&self.cells[&key].want.0, wanted)?;
                self.commit_drawings();
                self.with_chart(&key, |app| {
                    if let Some(tab) = app.doc.tab_mut(&key.0) {
                        tab.workspace.set_symbol(&key.1, &symbol);
                    }
                    app.link_popped(SyncLink::Symbol);
                });
                self.agent_market(&key)
            }
            "set_timeframe" => {
                let key = self.agent_target(args)?;
                let tf = timeframe_of(text(args, "timeframe")?)?;
                self.with_chart(&key, |app| {
                    if let Some(tab) = app.doc.tab_mut(&key.0) {
                        tab.workspace.set_timeframe(&key.1, &tf);
                    }
                    app.link_popped(SyncLink::Timeframe);
                });
                self.agent_market(&key)
            }
            "set_layout" => {
                let tab = self.agent_target(&json!({"tab": args["tab"]}))?.0;
                let wanted = text(args, "layout")?;
                let layout = LayoutId::from_id(wanted).ok_or_else(|| format!("unknown layout {}", short(wanted)))?;
                self.commit_drawings();
                if let Some(t) = self.doc.tab_mut(&tab) {
                    t.workspace.set_layout(layout);
                }
                self.doc.apply_shared(&tab);
                Ok(Out::Ready(json!({"tab": tab, "layout": layout.id()})))
            }
            "set_active_cell" => {
                let key = self.agent_target(args)?;
                self.agent_activate(&key);
                Ok(Out::Ready(json!({"tab": key.0, "cell": key.1})))
            }
            "maximize_cell" => {
                let key = self.agent_target(args)?;
                let restore = args["restore"] == true;
                let mut now = None;
                if let Some(t) = self.doc.tab_mut(&key.0) {
                    let ws = &mut t.workspace;
                    match ws.maximized().map(str::to_string) {
                        Some(m) if restore || m != key.1 => ws.toggle_maximize(&m),
                        _ => {}
                    }
                    if !restore && ws.maximized().is_none() {
                        ws.toggle_maximize(&key.1);
                    }
                    now = ws.maximized().map(str::to_string);
                }
                Ok(Out::Ready(json!({"tab": key.0, "cell": key.1, "maximized": now})))
            }
            "set_active_tab" => {
                let tab = text(args, "id")?;
                if self.doc.tab(tab).is_none() {
                    return Err(format!("no tab {}", short(tab)));
                }
                let tab = tab.to_string();
                let task = self.handle(Message::SelectTab(tab.clone()));
                // Selecting a tab never leaves work behind that this call waits for.
                drop(task);
                Ok(Out::Ready(json!({"tab": tab})))
            }
            "list_indicator_types" => {
                let registry = self.engine.indicators.registry();
                let builtin: Vec<Value> = registry
                    .list()
                    .iter()
                    .map(|d| json!({"type": d.id, "name": d.name, "multiInstance": true}))
                    .chain(study_app::descriptors().iter().map(|d| json!({"type": d.type_id, "name": d.short_title, "multiInstance": true})))
                    .collect();
                let scripts: Vec<Value> = self.scripts.list().iter().map(|s| json!({"type": format!("{SCRIPT_PREFIX}{}", s.id), "name": s.name})).collect();
                Ok(Out::Ready(json!({"builtin": builtin, "scripts": scripts})))
            }
            "add_indicator" => self.agent_add_indicator(id, args),
            "update_indicator" => {
                let key = self.agent_target(args)?;
                let instance = text(args, "id")?.to_string();
                let inputs = args["inputs"].as_object().cloned().unwrap_or_default();
                let fields = self.agent_fields(&key, &instance)?;
                check_inputs(&fields, &inputs)?;
                self.agent_set_inputs(&key, &instance, &inputs);
                let values = self.agent_values(&key, &instance);
                Ok(Out::Ready(json!({"tab": key.0, "cell": key.1, "id": instance, "inputs": values})))
            }
            "remove_indicator" => {
                let key = self.agent_target(args)?;
                let instance = text(args, "id")?.to_string();
                if !self.cells[&key].shown_indicators().iter().any(|i| i.0 == instance) {
                    return Err(format!("no indicator {}", short(&instance)));
                }
                self.with_chart(&key, |app| {
                    app.remove_indicator(&instance);
                    app.refit();
                    app.store_indicators();
                });
                Ok(Out::Ready(json!({"tab": key.0, "cell": key.1, "removed": instance})))
            }
            "add_drawing" => self.agent_add_drawing(args),
            "remove_drawing" => {
                let key = self.agent_target(args)?;
                let drawing = text(args, "id")?;
                let cell = self.cells.get_mut(&key).ok_or("no cell")?;
                if !cell.view_state.drawings.manager.remove(drawing) {
                    return Err(format!("no drawing {}", short(drawing)));
                }
                cell.view_state.invalidate_overlay();
                cell.view_state.invalidate_base();
                self.commit_drawings();
                Ok(Out::Ready(json!({"tab": key.0, "cell": key.1, "removed": drawing})))
            }
            "list_drawings" => {
                let key = self.agent_target(args)?;
                let drawings = json!(self.cells[&key].view_state.drawings.manager.all());
                Ok(Out::Ready(json!({"tab": key.0, "cell": key.1, "drawings": drawings})))
            }
            "toggle_panel" => self.agent_toggle_panel(args),
            "list_scripts" => Ok(Out::Ready(
                self.scripts
                    .list()
                    .iter()
                    .map(|s| json!({"id": s.id, "name": s.name, "kind": kind_of(&s.source), "author": if s.by_agent { "agent" } else { "user" }, "mine": can_edit(s, session), "updatedAt": s.updated_at()}))
                    .collect(),
            )),
            "read_script" => {
                let s = self.agent_script(args)?;
                Ok(Out::Ready(json!({"id": s.id, "name": s.name, "kind": kind_of(&s.source), "author": if s.by_agent { "agent" } else { "user" }, "source": s.source})))
            }
            "save_script" => self.agent_save_script(id, args, session),
            "save_preset" => self.agent_save_preset(args),
            "delete_preset" => {
                let s = self.agent_script(args)?;
                let wanted = text(args, "name")?;
                let found = presets_of(&self.backtest.presets, &s.id);
                let Some(preset) = found.iter().find(|p| p.name == wanted) else {
                    let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
                    let names = if names.is_empty() { "none".to_string() } else { names.join(", ") };
                    return Err(format!("{} has no preset \"{}\"; its presets: {names}", s.name, short(wanted)));
                };
                delete_preset(&mut self.backtest.presets, &s.id, &preset.id);
                self.agent_write_presets()?;
                let left: Vec<String> = presets_of(&self.backtest.presets, &s.id).into_iter().map(|p| p.name).collect();
                Ok(Out::Ready(json!({"removed": wanted, "left": left})))
            }
            "delete_script" => {
                let s = self.agent_script(args)?;
                if !s.by_agent {
                    return Err("only scripts an agent wrote can be deleted".into());
                }
                if !can_edit(&s, session) {
                    return Err("another agent wrote this script; it cannot be deleted".into());
                }
                if self.scripts.draft(&s.id).is_some() {
                    return Err("the user is editing this script; it cannot be deleted".into());
                }
                self.scripts.remove(&s.id);
                self.scripts.error.clone().map_or_else(|| Ok(Out::Ready(json!({"removed": s.id}))), Err)
            }
            "run_script" => self.agent_run_script(id, args),
            "backtest" => self.agent_backtest(id, args, false),
            "backtest_sweep" => self.agent_backtest(id, args, true),
            "perf_sample" => self.agent_perf(id, args),
            other => Err(format!("unknown tool: {other}")),
        }
    }

    fn agent_market(&self, key: &ChartKey) -> Result<Out, String> {
        let chart = self.doc.tab(&key.0).and_then(|t| t.workspace.chart(&key.1)).ok_or("no cell")?;
        Ok(Out::Ready(json!({"tab": key.0, "cell": key.1, "symbol": chart.symbol, "timeframe": chart.timeframe})))
    }

    fn agent_state(&self) -> Value {
        let front = self.tab_id();
        let tabs: Vec<Value> = self
            .doc
            .windows
            .iter()
            .flat_map(|w| w.tabs.iter())
            .filter(|tab| !tab.home)
            .map(|tab| {
                let ws = &tab.workspace;
                let cells: Vec<Value> = ws
                    .charts()
                    .iter()
                    .filter_map(|chart| {
                        let key = (tab.id.clone(), chart.id.clone());
                        let cell = self.cells.get(&key)?;
                        let indicators: Vec<Value> = cell.shown_indicators().into_iter().map(|(id, name, _)| json!({"id": id, "name": name, "inputs": self.agent_values(&key, &id)})).collect();
                        Some(json!({"id": chart.id, "symbol": chart.symbol, "timeframe": chart.timeframe, "indicators": indicators, "drawings": cell.view_state.drawings.manager.all().len()}))
                    })
                    .collect();
                let panels: Vec<&str> = (tab.id == front).then(|| panel_id(self.right_panel)).flatten().into_iter().collect();
                json!({"id": tab.id, "front": tab.id == front, "name": format!("{} · {}", ws.active().symbol, ws.active().timeframe), "layout": ws.layout().id(), "cells": cells,
                    "active": ws.active().id, "maximized": ws.maximized(), "panels": panels})
            })
            .collect();
        let shown = self.windows.get(&self.focus).is_none_or(|w| !self.minimized.contains(w));
        json!({"tabs": tabs, "theme": self.theme_id(), "mt5": {"connected": self.feed_connected, "demo": self.demo}, "window": {"visible": shown}})
    }

    fn agent_scene(&self, key: &ChartKey) -> Value {
        let cell = &self.cells[key];
        let bars = cell.engine.display_bars_ref();
        let engine = cell.engine.indicators.list();
        let indicators: Vec<Value> = cell
            .shown_indicators()
            .into_iter()
            .map(|(id, title, visible)| {
                let mut out = json!({"id": id, "title": title, "visible": visible});
                if let Some(i) = engine.iter().find(|i| i.instance_id == id) {
                    out["pane"] = json!(i.pane_id);
                    out["plots"] = i.output.plots.iter().map(|p| json!({"title": p.title, "color": p.color, "points": p.values.iter().flatten().count(), "last": p.values.iter().rev().find_map(|v| *v)})).collect();
                }
                if let Some(s) = cell.studies.iter().find(|s| s.instance == id) {
                    out["boxes"] = json!(s.out.boxes.len());
                    out["labels"] = json!(s.out.labels.len());
                }
                if let Some(e) = cell.script_studies.iter().find(|s| s.instance == id).and_then(|s| s.error.as_ref()) {
                    out["error"] = json!(e);
                }
                out
            })
            .collect();
        let mut panes: Vec<&str> = vec!["main"];
        for i in engine {
            if !panes.contains(&i.pane_id.as_str()) {
                panes.push(&i.pane_id);
            }
        }
        json!({"symbol": cell.engine.symbol.ticker, "timeframe": cell.engine.timeframe, "chartType": cell.engine.chart_type.id(), "bars": bars.len(),
            "from": bars.first().map(|b| b.time_ms), "to": bars.last().map(|b| b.time_ms), "lastClose": bars.last().map(|b| b.close),
            "panes": panes, "indicators": indicators, "drawings": cell.view_state.drawings.manager.all().len()})
    }

    fn agent_screenshot(&mut self, id: u64, args: &Value) -> Result<Out, String> {
        let key = self.agent_target(args)?;
        if self.agent.waiting.values().any(|w| matches!(w.kind, Kind::Shot { .. })) {
            return Err("a screenshot is already being taken".into());
        }
        self.shot_window(&key.0)?;
        let whole = args["whole"] == true;
        if !whole && !self.visible_charts().contains(&key) {
            return Err("the chart is hidden by a maximized one".into());
        }
        self.agent.capturing = true;
        // A frame without the toast has to be drawn before the picture is taken.
        let task = Task::perform(super::tokio_sleep(Duration::from_millis(150)), move |()| Message::Agent(AgentMsg::Locate(id)));
        wait(Kind::Shot { tab: key.0, cell: key.1, whole }, task)
    }

    fn agent_get_bars(&mut self, id: u64, args: &Value) -> Result<Out, String> {
        let key = self.agent_target(args)?;
        let (chart_symbol, chart_tf) = self.cells[&key].want.clone();
        let symbol = optional(args, "symbol").map_or_else(|| chart_symbol.clone(), str::to_string);
        let served = self.agent_symbol(&chart_symbol, &symbol)?;
        let timeframe = match optional(args, "timeframe") {
            Some(tf) => timeframe_of(tf)?,
            None => chart_tf,
        };
        let limit = args["limit"].as_f64().map_or(DEFAULT_BARS, |n| n.clamp(1.0, MAX_BARS as f64) as usize);
        let (from, to) = (time_of(args, "from")?, time_of(args, "to")?);
        let head = json!({"tab": key.0, "cell": key.1, "symbol": symbol, "timeframe": timeframe});
        let mut ask = BarsWait { head, symbol, served, timeframe, from, limit, bars: Vec::new() };
        if !self.feed_connected {
            if !self.demo {
                return Err("MetaTrader 5 is not connected.".into());
            }
            let mut bars = crate::demo_data::generate_demo_bars(&ask.served, &ask.timeframe, limit);
            bars.retain(|b| from.is_none_or(|f| b.time_ms >= f) && to.is_none_or(|t| b.time_ms <= t));
            ask.bars = bars;
            return ask.answer().map(Out::Ready);
        }
        let command = FeedCommand::Fetch { key: (String::new(), String::new()), instance: FETCH.into(), id, requests: vec![ask.request(to)] };
        self.send(command);
        wait(Kind::Bars(Box::new(ask)), Task::none())
    }

    /// The inputs an indicator of a chart declares.
    fn agent_fields(&self, key: &ChartKey, instance: &str) -> Result<Vec<Field>, String> {
        let cell = self.cells.get(key).ok_or("no cell")?;
        if let Some(s) = cell.studies.iter().find(|s| s.instance == instance) {
            let inputs = study_app::descriptor(s.type_id).map(|d| (d.inputs)()).unwrap_or_default();
            return Ok(inputs.iter().map(|i| Field::of_value(&i.key, &i.default, &i.options)).collect());
        }
        if let Some(s) = cell.script_studies.iter().find(|s| s.instance == instance) {
            let (specs, _) = s.meta.as_ref().ok_or("the script has not run yet; try again")?;
            return Ok(specs.iter().map(Field::of_spec).collect());
        }
        let i = cell.engine.indicators.get(instance).ok_or_else(|| format!("no indicator {}", short(instance)))?;
        let schema = cell.engine.indicators.registry().get(&i.indicator_id).map(|d| d.inputs.as_slice()).unwrap_or_default();
        Ok(schema.iter().map(|s| Field::of_value(s.key, &s.default, &s.options)).collect())
    }

    fn agent_values(&self, key: &ChartKey, instance: &str) -> Value {
        let Some(cell) = self.cells.get(key) else { return json!({}) };
        if let Some(s) = cell.studies.iter().find(|s| s.instance == instance) {
            return s.entry()["inputs"].clone();
        }
        if let Some(s) = cell.script_studies.iter().find(|s| s.instance == instance) {
            return Value::Object(s.values());
        }
        cell.engine.indicators.get(instance).map_or_else(|| json!({}), |i| i.inputs.iter().map(|(k, v)| (k.clone(), input_to_value(v))).collect::<Map<_, _>>().into())
    }

    /// `inputs` have passed `check_inputs`.
    fn agent_set_inputs(&mut self, key: &ChartKey, instance: &str, inputs: &Map<String, Value>) {
        self.with_chart(key, |app| {
            let cell = &mut **app;
            if let Some(s) = cell.studies.iter_mut().find(|s| s.instance == instance) {
                let mut merged = s.entry()["inputs"].clone();
                for (k, v) in inputs {
                    merged[k.as_str()] = v.clone();
                }
                if let Some(d) = study_app::descriptor(s.type_id) {
                    s.set_inputs(study_app::inputs_from(d, &merged));
                }
            } else if let Some(s) = cell.script_studies.iter_mut().find(|s| s.instance == instance) {
                s.inputs.extend(inputs.clone());
                s.restart();
            } else if let Some(now) = cell.engine.indicators.get(instance).map(|i| i.inputs.clone()) {
                let next: HashMap<String, InputValue> = now.iter().filter_map(|(k, v)| Some((k.clone(), value_to_input(inputs.get(k)?, v)?))).collect();
                let bars = cell.engine.display_bars_ref().to_vec();
                cell.engine.indicators.update_inputs(instance, next, &bars);
            }
            app.refit();
            app.store_indicators();
        });
    }

    fn agent_add_indicator(&mut self, id: u64, args: &Value) -> Result<Out, String> {
        let kind = text(args, "type")?;
        let key = self.agent_target(args)?;
        let inputs = args["inputs"].as_object().cloned().unwrap_or_default();
        if let Some(script) = kind.strip_prefix(SCRIPT_PREFIX) {
            let source = self.scripts.get(script).ok_or_else(|| format!("unknown indicator type {}", short(kind)))?.source.clone();
            if is_strategy(&source) {
                return Err("a strategy is not an indicator: use run_script or backtest".into());
            }
            let add = AddScript { key, id: script.into(), inputs };
            work::spawn(&self.agent.inbox, id, move || Done::Schema(work::schema_of(&source).map(|s| s.iter().map(Field::of_spec).collect())));
            return wait(Kind::AddScript(Box::new(add)), Task::none());
        }
        let known = study_app::descriptor(kind).is_some() || self.engine.indicators.registry().get(kind).is_some();
        if !known {
            return Err(format!("unknown indicator type {}", short(kind)));
        }
        let fields: Vec<Field> = match study_app::descriptor(kind) {
            Some(d) => (d.inputs)().iter().map(|i| Field::of_value(&i.key, &i.default, &i.options)).collect(),
            None => self.engine.indicators.registry().get(kind).map(|d| d.inputs.iter().map(|s| Field::of_value(s.key, &s.default, &s.options)).collect()).unwrap_or_default(),
        };
        // Checked first: a failed call leaves the chart as it was.
        check_inputs(&fields, &inputs)?;
        self.agent_activate(&key);
        let before: Vec<String> = self.cells[&key].shown_indicators().into_iter().map(|i| i.0).collect();
        self.with_chart(&key, |app| {
            if app.add_study(kind) || app.add_indicator(kind, None).is_some() {
                app.refit();
                app.store_indicators();
            }
        });
        let added = self.cells[&key].shown_indicators().into_iter().find(|i| !before.contains(&i.0));
        let (instance, name, _) = added.ok_or_else(|| format!("the chart did not take {}", short(kind)))?;
        if !inputs.is_empty() {
            self.agent_set_inputs(&key, &instance, &inputs);
        }
        let schema: Vec<Value> = fields.iter().map(Field::json).collect();
        Ok(Out::Ready(json!({"tab": key.0, "cell": key.1, "id": instance, "name": name, "inputs": schema})))
    }

    /// The rest of `add_indicator` for a script, once its inputs are known.
    pub(super) fn add_script(&mut self, add: AddScript, fields: Vec<Field>) -> Result<Value, String> {
        let AddScript { key, id, inputs } = add;
        check_inputs(&fields, &inputs)?;
        if !self.cells.contains_key(&key) {
            return Err("the chart is gone".into());
        }
        let here = format!("{SCRIPT_PREFIX}{id}");
        if self.cells[&key].script_studies.iter().any(|s| s.id == here) {
            return Err(format!("{here} is already on the chart; use update_indicator"));
        }
        self.agent_activate(&key);
        let (instance, _) = self.with_chart(&key, |app| app.script_to_chart(&id)).ok_or("the chart did not take the script")?;
        if !inputs.is_empty() {
            self.agent_set_inputs(&key, &instance, &inputs);
        }
        let name = self.scripts.get(&id).map(|s| s.name.clone());
        let schema: Vec<Value> = fields.iter().map(Field::json).collect();
        Ok(json!({"tab": key.0, "cell": key.1, "id": instance, "name": name, "inputs": schema}))
    }

    fn agent_add_drawing(&mut self, args: &Value) -> Result<Out, String> {
        let key = self.agent_target(args)?;
        let kind = text(args, "type")?;
        if zentra_drawings::tool(kind).is_none() {
            return Err(format!("unknown drawing type {}", short(kind)));
        }
        let points = args["points"].as_array().ok_or("points is required")?;
        if points.len() > MAX_POINTS {
            return Err(format!("at most {MAX_POINTS} points"));
        }
        let anchors = points
            .iter()
            .map(|p| match (p["time"].as_f64(), p["price"].as_f64()) {
                (Some(t), Some(price)) if t.abs() < 1e14 => Ok(Anchor { time_ms: t.round() as i64, price }),
                _ => Err("each point needs a time (epoch ms) and a price".to_string()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut drawing = Drawing::new(kind, anchors);
        if let Some(style) = args["style"].as_object() {
            if args["style"].to_string().len() > 20_000 {
                return Err("style is too large".into());
            }
            drawing.style = serde_json::from_value::<DrawingStyle>(Value::Object(style.clone())).map_err(|e| format!("style: {e}"))?;
        }
        let cell = self.cells.get_mut(&key).ok_or("no cell")?;
        let added = cell.view_state.drawings.manager.add(drawing, None).ok_or("the chart did not take the drawing")?;
        cell.view_state.invalidate_overlay();
        cell.view_state.invalidate_base();
        self.commit_drawings();
        Ok(Out::Ready(json!({"tab": key.0, "cell": key.1, "id": added})))
    }

    fn agent_toggle_panel(&mut self, args: &Value) -> Result<Out, String> {
        let id = text(args, "id")?;
        let name = id.strip_prefix("desktop.").unwrap_or(id);
        if name == "trade" {
            return Err(TRADE_REFUSED.into());
        }
        let panel = [RightPanel::Objects, RightPanel::DataWindow, RightPanel::Journal, RightPanel::Backtest, RightPanel::Script, RightPanel::Strategies, RightPanel::Account]
            .into_iter()
            .find(|p| panel_id(*p).is_some_and(|i| i.strip_prefix("desktop.").unwrap_or(i) == name))
            .ok_or_else(|| format!("no panel {}", short(id)))?;
        let tab = self.agent_target(&json!({"tab": args["tab"]}))?.0;
        if tab != self.tab_id() {
            return Err("the tab is not in front: call set_active_tab first".into());
        }
        if panel == RightPanel::Account && self.doc.tab(&tab).is_none_or(|t| t.replay.is_none()) {
            return Err("the Account panel only follows a replay".into());
        }
        let open = self.right_panel == panel;
        if args["open"].as_bool().unwrap_or(!open) != open {
            // Closing the ticket under the user's hands would change it.
            if self.right_panel == RightPanel::Trade {
                return Err("the user has the Trade panel open".into());
            }
            drop(self.handle(Message::ToggleRightPanel(panel)));
        }
        Ok(Out::Ready(json!({"tab": tab, "panel": id})))
    }

    fn agent_save_script(&mut self, id: u64, args: &Value, session: Option<&str>) -> Result<Out, String> {
        let source = source_of(args)?.to_string();
        let name = optional(args, "name");
        if name.is_some_and(|n| n.chars().count() > MAX_NAME) {
            return Err("name is too long".into());
        }
        let old = match args.get("id") {
            Some(_) => Some(self.agent_script(args)?),
            None => None,
        };
        let script = match &old {
            Some(old) if can_edit(old, session) && self.scripts.draft(&old.id).is_none() => {
                // An update keeps the script's owner, so a script from before sessions stays shared.
                let mut next = old.clone();
                next.source.clone_from(&source);
                if let Some(name) = name {
                    next.name = name.into();
                }
                next
            }
            _ => {
                let fallback = old.as_ref().map_or_else(|| "Untitled script".to_string(), |o| format!("{} (agent)", o.name));
                let mut new = SavedScript::new(name.unwrap_or(&fallback), &source);
                new.by_agent = true;
                new.owner = session.map(str::to_string);
                new
            }
        };
        let (saved, now) = (script.id.clone(), self.trading.now());
        self.scripts.save(script, now);
        if let Some(e) = &self.scripts.error {
            return Err(e.clone());
        }
        work::spawn(&self.agent.inbox, id, move || Done::Answer(Ok(json!({"id": saved, "kind": kind_of(&source), "syntax": work::syntax(&source)}))));
        wait(Kind::Script, Task::none())
    }

    fn agent_write_presets(&self) -> Result<(), String> {
        // The panel's own writer is private to it: the same file, opened the same way.
        Saved::open(self.platform_dir.clone(), PRESETS_KEY).0.write(&self.backtest.presets)
    }

    fn agent_save_preset(&mut self, args: &Value) -> Result<Out, String> {
        let s = self.agent_script(args)?;
        if !is_strategy(&s.source) {
            return Err(format!("{} is not a strategy", s.name));
        }
        let name = args["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).ok_or("name is required")?;
        if name.chars().count() > 80 {
            return Err("name is too long".into());
        }
        let inputs = scalars(&args["inputs"], "inputs")?;
        let props = args.get("properties").map(|p| scalars(p, "properties")).transpose()?;
        let score = args.get("score").map(|s| scalars(s, "score")).transpose()?;
        let now = self.trading.now();
        save_preset(&mut self.backtest.presets, &s.id, name, &inputs, score.map(Value::Object), now);
        let saved = presets_of(&self.backtest.presets, &s.id).into_iter().find(|p| p.name == name).ok_or("the preset was not saved")?;
        if let (Some(props), Some(list)) = (props, self.backtest.presets[s.id.as_str()].as_array_mut())
            && let Some(entry) = list.iter_mut().find(|p| p["id"] == saved.id.as_str())
        {
            entry["props"] = Value::Object(props);
        }
        self.agent_write_presets()?;
        Ok(Out::Ready(json!({"strategy": s.id, "preset": saved.id, "name": saved.name})))
    }

    fn agent_run_script(&mut self, id: u64, args: &Value) -> Result<Out, String> {
        let script = self.agent_script(args)?;
        let key = self.agent_target(args)?;
        self.agent_activate(&key);
        let (tab, cell_id) = key.clone();
        if is_strategy(&script.source) {
            // The canvas holds it stopped: starting it live is the user's button.
            if !self.strategy_requests.contains(&script.id) {
                if self.right_panel == RightPanel::Trade {
                    self.strategy_requests.push(script.id.clone());
                } else {
                    self.add_to_strategies(&script.id);
                }
            }
            let source = script.source;
            work::spawn(&self.agent.inbox, id, move || {
                let syntax = work::syntax(&source);
                let error = if syntax["ok"] == true { Value::Null } else { json!({"message": syntax["message"], "line": syntax["line"]}) };
                Done::Answer(Ok(json!({"tab": tab, "cell": cell_id, "error": error, "ms": 0, "indicator": null, "strategies": true})))
            });
            return wait(Kind::Script, Task::none());
        }
        let (instance, _) = self.with_chart(&key, |app| app.script_to_chart(&script.id)).ok_or("the chart did not take the script")?;
        let cell = &self.cells[&key];
        let inputs = cell.script_studies.iter().find(|s| s.instance == instance).map(|s| s.values()).unwrap_or_default();
        let bars = cell.engine.display_bars_ref().to_vec();
        // shortcut: this run has no other symbols' bars; a script that compares shows them on the chart only.
        work::spawn(&self.agent.inbox, id, move || {
            let (error, ms, mut summary) = work::run_once(&script.source, bars, &inputs);
            if let Value::Object(s) = &mut summary {
                s.insert("id".into(), json!(instance));
            }
            Done::Answer(Ok(json!({"tab": tab, "cell": cell_id, "error": error, "ms": ms as u64, "indicator": summary})))
        });
        wait(Kind::Script, Task::none())
    }

    fn agent_backtest(&mut self, id: u64, args: &Value, sweeping: bool) -> Result<Out, String> {
        let (has_id, has_source) = (args.get("id").is_some(), args.get("source").is_some());
        if has_id == has_source {
            return Err("give exactly one of id and source".into());
        }
        let saved = if has_id { Some(self.agent_script(args)?) } else { None };
        let source_code = match &saved {
            Some(s) => s.source.clone(),
            None => source_of(args)?.to_string(),
        };
        let key = self.agent_target(args)?;
        let (chart_symbol, chart_tf) = self.cells[&key].want.clone();
        let symbol = optional(args, "symbol").map_or_else(|| chart_symbol.clone(), str::to_string);
        let served = self.agent_symbol(&chart_symbol, &symbol)?;
        let timeframe = match optional(args, "timeframe") {
            Some(tf) => timeframe_of(tf)?,
            None => chart_tf,
        };
        let now = self.trading.now();
        let to = time_of(args, "to")?.unwrap_or(now);
        let cell = &self.cells[&key];
        let span = match cell.all_bars().len() {
            0 => DEFAULT_SPAN_BARS,
            n => n,
        };
        let from = time_of(args, "from")?.unwrap_or_else(|| (to - span as i64 * timeframe_to_ms(&timeframe)).max(0));
        if from >= to {
            return Err("from must be before to".into());
        }
        let known = work::property_keys();
        let properties = args.get("properties").map(|p| scalars(p, "properties")).transpose()?.unwrap_or_default();
        let unknown: Vec<String> = properties.keys().filter(|k| !known.contains(k)).map(|k| short(k)).collect();
        if !unknown.is_empty() {
            return Err(format!("unknown properties {}; known: {}", unknown.join(", "), known.join(", ")));
        }
        // The values on the chart, under the call's own.
        let on_chart = saved.as_ref().and_then(|s| cell.script_studies.iter().find(|x| x.id == format!("{SCRIPT_PREFIX}{}", s.id)));
        let mut inputs = on_chart.map(|s| s.inputs.clone()).unwrap_or_default();
        inputs.extend(args.get("inputs").map(|p| scalars(p, "inputs")).transpose()?.unwrap_or_default());
        let sweep = if sweeping {
            let top = args["top"].as_f64().map_or(DEFAULT_TOP, |t| t.round().max(0.0) as usize);
            if !(1..=TOP_K_PER_METRIC).contains(&top) {
                return Err(format!("top must be 1 to {TOP_K_PER_METRIC}"));
            }
            let split = time_of(args, "split")?;
            if split.is_some_and(|s| s <= from || s >= to) {
                return Err("split must fall inside the range".into());
            }
            let rank_by = serde_json::from_value::<RankBy>(args.get("rankBy").cloned().unwrap_or(json!("net"))).map_err(|e| e.to_string())?;
            let axes = args["axes"].as_array().filter(|a| !a.is_empty()).ok_or("axes must be a non-empty array")?.clone();
            Some(Sweep { axes, rank_by, top, split })
        } else {
            None
        };
        let mut replies = None;
        let data = if self.feed_connected {
            let commands = self.feed_tx.clone().ok_or("MetaTrader 5 is not connected.")?;
            let (tx, rx) = std::sync::mpsc::channel();
            replies = Some(tx);
            Source::Terminal { commands, replies: rx }
        } else if self.demo {
            Source::Demo
        } else {
            return Err("MetaTrader 5 is not connected.".into());
        };
        let listed: Vec<String> = if self.feed_symbols.is_empty() {
            DEMO_SYMBOLS.iter().map(|s| s.ticker.to_string()).collect()
        } else {
            self.feed_symbols.iter().map(|s| s.name.clone()).collect()
        };
        let cancel: Arc<AtomicBool> = Arc::default();
        let call = Call {
            tab: key.0,
            cell: key.1,
            name: saved.map(|s| s.name).unwrap_or_else(|| "Strategy".into()),
            source_code,
            symbol,
            served,
            timeframe,
            from,
            to,
            now,
            zone: self.journal_zone(),
            inputs,
            props: properties,
            trades: args["trades"] == true,
            sweep,
            data,
            cancel: cancel.clone(),
            listed,
        };
        self.agent.backtests.submit(&self.agent.inbox, id, call);
        Ok(Out::Wait(Kind::Backtest { replies }, Task::none(), cancel))
    }

    fn agent_perf(&mut self, id: u64, args: &Value) -> Result<Out, String> {
        let duration = args["durationMs"].as_f64().filter(|d| (1000.0..=60_000.0).contains(d)).ok_or("durationMs must be a number from 1000 to 60000")? as u64;
        if self.agent.waiting.values().any(|w| matches!(w.kind, Kind::Perf(_))) {
            return Err("a performance sample is already running".into());
        }
        let views = self.agent.views.lock().map(|v| v.clone()).unwrap_or_default();
        let sample = PerfWait { duration, started: Instant::now(), views, runs: self.agent.script_runs.clone(), cpu: zentra_backend::agent::AgentServer::cpu_sample() };
        let task = Task::perform(super::tokio_sleep(Duration::from_millis(duration)), move |()| Message::Agent(AgentMsg::PerfDone(id)));
        wait(Kind::Perf(Box::new(sample)), task)
    }

    pub(super) fn perf_report(&self, sample: &PerfWait) -> Value {
        let secs = sample.started.elapsed().as_secs_f64().max(0.001);
        let rate = |n: u64| (n as f64 / secs * 10.0).round() / 10.0;
        let now = self.agent.views.lock().map(|v| v.clone()).unwrap_or_default();
        let (mut total, mut by_tab) = (0, Map::new());
        for (window, count) in &now {
            let grew = count - sample.views.get(window).copied().unwrap_or(0);
            total += grew;
            by_tab.insert(self.window_tab(window), json!(rate(grew)));
        }
        let scripts: Vec<Value> = self
            .agent
            .script_runs
            .iter()
            .filter_map(|(name, n)| {
                let runs = n - sample.runs.get(name).copied().unwrap_or(0);
                (runs > 0).then(|| json!({"name": name, "runs": runs}))
            })
            .collect();
        let cpu = zentra_backend::agent::AgentServer::cpu_sample().zip(sample.cpu).map(|(a, b)| (a - b).max(0.0) / (secs * 1000.0) * 100.0);
        let visible = self.windows.values().any(|w| !self.minimized.contains(w));
        let mut window = json!({"visible": visible});
        if !visible {
            window["note"] = json!("window hidden: frame numbers are throttled and not real");
        }
        let animations = self.cells.values().filter(|c| c.view_state.animating()).count();
        json!({"durationMs": sample.duration, "window": window, "repaintsPerSecond": {"total": rate(total), "byTab": by_tab}, "longFrames": [], "scripts": scripts,
            "heapMB": null, "animations": animations, "cpuPercent": cpu})
    }
}

/// The id the old Zentra gives a panel.
fn panel_id(panel: RightPanel) -> Option<&'static str> {
    Some(match panel {
        RightPanel::None => return None,
        RightPanel::Objects => "objects",
        RightPanel::DataWindow => "data-window",
        RightPanel::Trade => "desktop.trade",
        RightPanel::Account => "desktop.account",
        RightPanel::Journal => "desktop.journal",
        RightPanel::Backtest => "desktop.backtest",
        RightPanel::Script => "desktop.script",
        RightPanel::Strategies => "desktop.strategies",
    })
}

/// An object of strings, numbers and booleans, as inputs and properties are.
fn scalars(v: &Value, name: &str) -> Result<Map<String, Value>, String> {
    let map = v.as_object().ok_or_else(|| format!("{name} must be an object"))?;
    if map.len() > 200 {
        return Err(format!("{name} has too many values"));
    }
    for (k, x) in map {
        let ok = x.is_number() || x.is_boolean() || x.is_null() && name == "score" || x.as_str().is_some_and(|s| s.len() <= 4000);
        if !ok {
            return Err(format!("{name}.{} must be a string, number or boolean", short(k)));
        }
    }
    Ok(map.clone())
}
