//! The Backtest panel's saved setup and input presets, in the same JSON as the old Zentra keeps.

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::{Map, Value, json};
use zentra_algo::compare::{MAX_COMPARED, color_slots};
use zentra_algo::oos::OverfitRules;
use zentra_algo::properties::shared_props;
use zentra_algo::script::{InputSpec, Inputs};
use zentra_algo::sweep::{RankBy, SweepAxis, SweepRange, choice_options, is_numeric_sweepable, sweepable, axis_length};

use super::persist::TextFile;

pub const SETTINGS_KEY: &str = "zentra.backtest";
pub const PRESETS_KEY: &str = "zentra.backtest.presets";

pub const PRESETS: [(&str, i64); 6] = [("1M", 1), ("3M", 3), ("6M", 6), ("1Y", 12), ("YTD", -1), ("custom", 0)];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    Compare,
    #[default]
    Performance,
    Trades,
    Simulation,
    Sweep,
}

impl Tab {
    pub fn key(self) -> &'static str {
        match self {
            Tab::Compare => "compare",
            Tab::Performance => "performance",
            Tab::Trades => "trades",
            Tab::Simulation => "simulation",
            Tab::Sweep => "sweep",
        }
    }

    /// Older saves name tabs that are gone.
    fn read(v: &str) -> Tab {
        match v {
            "compare" => Tab::Compare,
            "trades" | "log" | "analysis" | "report" => Tab::Trades,
            "simulation" => Tab::Simulation,
            "sweep" => Tab::Sweep,
            _ => Tab::Performance,
        }
    }
}

pub fn rank_key(r: RankBy) -> &'static str {
    match r {
        RankBy::Net => "net",
        RankBy::ProfitFactor => "profitFactor",
        RankBy::WinRate => "winRate",
        RankBy::Drawdown => "drawdown",
    }
}

fn rank_read(v: &str) -> RankBy {
    RankBy::ALL.iter().map(|r| r.0).find(|&r| rank_key(r) == v).unwrap_or(RankBy::Net)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prop {
    pub on: bool,
    pub max_loss: f64,
    pub target1: f64,
    pub target2: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub strategy: Option<String>,
    pub preset: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub tab: Tab,
    pub rank_by: RankBy,
    pub symbols: Vec<String>,
    pub timeframes: Vec<String>,
    /// By strategy: `{on, ranges: {key: {from, to, step}}, choices: {key: [..]}}`.
    pub sweep: Map<String, Value>,
    /// By strategy: `{inputs, props?}`.
    pub values: Map<String, Value>,
    pub props: Inputs,
    pub prop: Prop,
    pub strategies: Vec<String>,
    pub slots: HashMap<String, usize>,
    pub oos_on: bool,
    pub oos_pct: f64,
    pub rules: OverfitRules,
    pub hide_overfit: bool,
    /// The saved object: fields this app does not know survive.
    pub rest: Map<String, Value>,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

fn object(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

impl Default for Settings {
    fn default() -> Self {
        Settings::read(&Value::Null)
    }
}

impl Settings {
    pub fn read(v: &Value) -> Settings {
        let non_neg = |x: &Value, d: f64| x.as_f64().filter(|n| *n >= 0.0).unwrap_or(d);
        let positive = |x: &Value, d: f64| x.as_f64().filter(|n| *n > 0.0).unwrap_or(d);
        let strategy = v["strategy"].as_str().map(str::to_string);
        let mut strategies = strings(&v["strategies"]);
        strategies.truncate(MAX_COMPARED);
        if strategies.is_empty() {
            strategies.extend(strategy.clone());
        }
        let values = object(&v["values"]);
        let picked: Vec<&str> = strategies.iter().map(String::as_str).collect();
        let props = shared_props(v.get("props"), &Value::Object(values.clone()), &picked);
        let previous: HashMap<String, usize> = object(&v["slots"]).iter().filter_map(|(k, s)| Some((k.clone(), s.as_u64()? as usize))).collect();
        let slots = color_slots(&picked, &previous);
        let d = OverfitRules::default();
        let rules = &v["rules"];
        Settings {
            strategy,
            preset: v["preset"].as_str().filter(|p| PRESETS.iter().any(|x| x.0 == *p)).unwrap_or("3M").into(),
            from: v["from"].as_str().map(str::to_string),
            to: v["to"].as_str().map(str::to_string),
            tab: Tab::read(v["tab"].as_str().unwrap_or("")),
            rank_by: rank_read(v["rankBy"].as_str().unwrap_or("")),
            symbols: strings(&v["symbols"]),
            timeframes: strings(&v["timeframes"]),
            sweep: object(&v["sweep"]),
            values,
            props,
            prop: Prop {
                on: v["prop"]["on"] == true,
                max_loss: positive(&v["prop"]["maxLoss"], 10.0),
                target1: positive(&v["prop"]["target1"], 5.0),
                target2: positive(&v["prop"]["target2"], 10.0),
            },
            strategies,
            slots,
            oos_on: v["oos"]["on"] == true,
            oos_pct: v["oos"]["pct"].as_f64().filter(|p| (0.1..=0.5).contains(p)).unwrap_or(1.0 / 3.0),
            rules: OverfitRules {
                min_trades: non_neg(&rules["minTrades"], d.min_trades as f64).round() as u32,
                min_oos_pf: non_neg(&rules["minOosPF"], d.min_oos_pf),
                min_keep: non_neg(&rules["minKeep"], d.min_keep),
                min_neighbor: non_neg(&rules["minNeighbor"], d.min_neighbor),
                cut_peaks: rules["cutPeaks"] == true,
            },
            hide_overfit: v["hideOverfit"] == true,
            rest: object(v),
        }
    }

    pub fn write(&self) -> Value {
        let mut out = self.rest.clone();
        let mut put = |k: &str, v: Value| drop(out.insert(k.into(), v));
        if let Some(s) = &self.strategy {
            put("strategy", json!(s));
        }
        if let Some(s) = &self.from {
            put("from", json!(s));
        }
        if let Some(s) = &self.to {
            put("to", json!(s));
        }
        put("preset", json!(self.preset));
        put("tab", json!(self.tab.key()));
        put("rankBy", json!(rank_key(self.rank_by)));
        put("symbols", json!(self.symbols));
        put("timeframes", json!(self.timeframes));
        put("sweep", Value::Object(self.sweep.clone()));
        put("values", Value::Object(self.values.clone()));
        put("props", Value::Object(self.props.clone()));
        put("prop", json!({"on": self.prop.on, "maxLoss": self.prop.max_loss, "target1": self.prop.target1, "target2": self.prop.target2}));
        put("strategies", json!(self.strategies));
        put("slots", json!(self.slots));
        put("oos", json!({"on": self.oos_on, "pct": self.oos_pct}));
        put("rules", {
            let r = &self.rules;
            json!({"minTrades": r.min_trades, "minOosPF": r.min_oos_pf, "minKeep": r.min_keep, "minNeighbor": r.min_neighbor, "cutPeaks": r.cut_peaks})
        });
        put("hideOverfit", json!(self.hide_overfit));
        if self.strategy.is_none() {
            out.remove("strategy");
        }
        Value::Object(out)
    }

    pub fn inputs_of(&self, id: &str) -> Inputs {
        self.values.get(id).map(|v| object(&v["inputs"])).unwrap_or_default()
    }

    pub fn set_inputs(&mut self, id: &str, inputs: Inputs) {
        let entry = self.values.entry(id).or_insert_with(|| json!({}));
        if !entry.is_object() {
            *entry = json!({});
        }
        entry["inputs"] = Value::Object(inputs);
    }

    pub fn recolor(&mut self) {
        let picked: Vec<&str> = self.strategies.iter().map(String::as_str).collect();
        self.slots = color_slots(&picked, &self.slots);
    }

    pub fn sweep_on(&self, id: &str) -> bool {
        self.sweep.get(id).is_some_and(|c| c["on"] == true)
    }

    /// The strategy's sweep entry, made well formed.
    pub fn sweep_mut(&mut self, id: &str) -> &mut Value {
        let entry = self.sweep.entry(id).or_insert_with(|| json!({"on": false}));
        if !entry.is_object() {
            *entry = json!({"on": false});
        }
        for part in ["ranges", "choices"] {
            if !entry[part].is_object() {
                entry[part] = json!({});
            }
        }
        entry
    }

    /// The axes a run sweeps: only inputs the script declares, with a usable range or choices.
    pub fn axes(&self, id: &str, schema: &[InputSpec]) -> Vec<SweepAxis> {
        let Some(cfg) = self.sweep.get(id).filter(|c| c["on"] == true) else { return Vec::new() };
        let mut out = Vec::new();
        for i in schema.iter().filter(|i| sweepable(i)) {
            if is_numeric_sweepable(i) {
                let r = &cfg["ranges"][&i.key];
                let (Some(from), Some(to), Some(step)) = (r["from"].as_f64(), r["to"].as_f64(), r["step"].as_f64()) else { continue };
                let axis = SweepAxis::Range { key: i.key.clone(), range: SweepRange { from, to, step }, int: i.kind == zentra_algo::script::InputType::Int };
                if axis_length(&axis) > 0.0 {
                    out.push(axis);
                }
            } else {
                let allowed = choice_options(i);
                let mut picked: Vec<Value> = Vec::new();
                for v in cfg["choices"][&i.key].as_array().into_iter().flatten() {
                    if allowed.contains(v) && !picked.contains(v) {
                        picked.push(v.clone());
                    }
                }
                if !picked.is_empty() {
                    out.push(SweepAxis::choices(&i.key, picked));
                }
            }
        }
        out
    }
}

/// One saved JSON document; a damaged one is copied to `.bad` before it is replaced.
#[derive(Default)]
pub struct Saved {
    file: TextFile,
}

impl Saved {
    pub fn open(dir: Option<PathBuf>, key: &'static str) -> (Saved, Value, Option<String>) {
        let mut file = TextFile::new(dir, key);
        let (mut value, mut error) = (Value::Null, None);
        match file.read() {
            Ok(Some(raw)) => match serde_json::from_str(&raw) {
                Ok(v) => value = v,
                Err(e) => error = Some(file.keep_bad(&raw).err().unwrap_or_else(|| e.to_string())),
            },
            Ok(None) => {}
            Err(e) => error = Some(e),
        }
        (Saved { file }, value, error)
    }

    pub fn write(&self, value: &Value) -> Result<(), String> {
        self.file.write(&value.to_string())
    }
}

/// A named set of a strategy's inputs, with the score of the run it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub inputs: Inputs,
    pub score: Option<Value>,
    pub saved_at: i64,
}

fn values_of(v: &Value) -> Option<Inputs> {
    let map = v.as_object()?;
    Some(map.iter().filter(|(_, v)| v.is_string() || v.is_boolean() || v.is_number()).map(|(k, v)| (k.clone(), v.clone())).collect())
}

fn preset_of(v: &Value) -> Option<Preset> {
    let name = v["name"].as_str().filter(|n| !n.trim().is_empty())?;
    let score = v.get("score").filter(|s| s["symbol"].is_string() && s["timeframe"].is_string() && s["netPct"].is_number()).cloned();
    Some(Preset { id: v["id"].as_str()?.into(), name: name.into(), inputs: values_of(&v["inputs"])?, score, saved_at: v["savedAt"].as_f64().unwrap_or(0.0) as i64 })
}

/// A strategy's presets, newest first.
pub fn presets_of(store: &Value, strategy: &str) -> Vec<Preset> {
    let mut out: Vec<Preset> = store[strategy].as_array().into_iter().flatten().filter_map(preset_of).collect();
    out.sort_by_key(|p| std::cmp::Reverse(p.saved_at));
    out
}

/// Adds a preset; one of the same name is replaced. Entries this app cannot read are kept.
pub fn save_preset(store: &mut Value, strategy: &str, name: &str, inputs: &Inputs, score: Option<Value>, now: i64) {
    if !store.is_object() {
        *store = json!({});
    }
    let name = name.trim();
    let mut list = store[strategy].as_array().cloned().unwrap_or_default();
    list.retain(|p| p["name"] != name);
    let id = format!("{now:x}-{}", super::script_store::new_id());
    let mut preset = json!({"id": id, "name": name, "inputs": inputs, "savedAt": now});
    if let Some(score) = score {
        preset["score"] = score;
    }
    list.push(preset);
    store[strategy] = Value::Array(list);
}

pub fn delete_preset(store: &mut Value, strategy: &str, id: &str) {
    let Some(map) = store.as_object_mut() else { return };
    if let Some(list) = map.get_mut(strategy).and_then(Value::as_array_mut) {
        list.retain(|p| p["id"] != id);
        if list.is_empty() {
            map.remove(strategy);
        }
    }
}
