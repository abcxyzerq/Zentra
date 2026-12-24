mod classics;
pub mod ink;
pub mod math;

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::types::{IndicatorOutput, InputKind, InputSchema, InputValue, Ohlcv};

/// What the catalog says of an indicator.
#[derive(Debug, Clone)]
pub struct IndicatorDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub short_name: &'static str,
    /// Drawn over the price; else in a pane of its own.
    pub overlay: bool,
    pub inputs: Vec<InputSchema>,
}

#[derive(Deserialize)]
struct Entry {
    id: &'static str,
    title: &'static str,
    short: &'static str,
    overlay: bool,
    inputs: Vec<EntryInput>,
}

#[derive(Deserialize)]
struct EntryInput {
    key: &'static str,
    title: &'static str,
    #[serde(rename = "type")]
    kind: &'static str,
    default: serde_json::Value,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    #[serde(default)]
    options: Vec<&'static str>,
    group: &'static str,
    #[serde(default)]
    hint: &'static str,
}

static CATALOG: LazyLock<Vec<IndicatorDescriptor>> = LazyLock::new(|| {
    let entries: Vec<Entry> = serde_json::from_str(include_str!("catalog.json")).expect("the built-in catalog is valid");
    entries.into_iter().map(described).collect()
});

fn described(e: Entry) -> IndicatorDescriptor {
    let input = |i: EntryInput| {
        let text = || i.default.as_str().unwrap_or_default().to_string();
        let (kind, default) = match i.kind {
            "int" => (InputKind::Int, InputValue::Int(i.default.as_i64().unwrap_or(0))),
            "float" => (InputKind::Float, InputValue::Float(i.default.as_f64().unwrap_or(0.0))),
            "bool" => (InputKind::Bool, InputValue::Bool(i.default == true)),
            "color" => (InputKind::Color, InputValue::Color(text())),
            _ => (InputKind::Select, InputValue::Str(text())),
        };
        InputSchema {
            key: i.key,
            title: i.title,
            kind,
            default,
            min: i.min,
            max: i.max,
            step: i.step,
            options: i.options,
            group: i.group,
            hint: i.hint,
        }
    };
    IndicatorDescriptor {
        id: e.id,
        name: e.title,
        short_name: e.short,
        overlay: e.overlay,
        inputs: e.inputs.into_iter().map(input).collect(),
    }
}

/// An active indicator instance attached to a chart pane.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveIndicator {
    pub instance_id: String,
    pub indicator_id: String,
    pub pane_id: String,
    pub visible: bool,
    pub inputs: HashMap<String, InputValue>,
    pub output: IndicatorOutput,
    /// Set for an indicator computed outside the registry (a script): its legend name.
    #[serde(default)]
    pub title: Option<String>,
}

/// The built-in indicators.
#[derive(Debug, Clone, Copy, Default)]
pub struct IndicatorRegistry;

impl IndicatorRegistry {
    pub fn new() -> Self {
        Self
    }

    /// The catalog's id for one an earlier version saved.
    pub fn resolve_id(id: &str) -> &str {
        match id {
            "bollinger" => "bollinger-bands",
            "keltner" => "keltner-channels",
            "donchian" | "price-channel" => "donchian-channels",
            "envelopes" => "ma-envelope",
            "psar" => "parabolic-sar",
            "pivots" => "pivot-points",
            "stoch" => "stochastic",
            "stoch-rsi" => "stochastic-rsi",
            "atr" => "average-true-range",
            "adx" | "dmi" => "average-directional-index",
            "cci" => "commodity-channel-index",
            "williams-r" => "williams-percent-r",
            "obv" => "on-balance-volume",
            "mfi" => "money-flow-index",
            "cmf" => "chaikin-money-flow",
            "roc" | "momentum" => "rate-of-change",
            "alligator" => "williams-alligator",
            "awesome" => "awesome-oscillator",
            "vortex" => "vortex-indicator",
            "uo" => "ultimate-oscillator",
            "cmo" => "chande-momentum-oscillator",
            "dpo" => "detrended-price-oscillator",
            "bb-width" => "bandwidth",
            "bb-percent" => "percent-b",
            "hv" => "historical-volatility",
            "adl" => "accumulation-distribution",
            "klinger" => "klinger-oscillator",
            "wma" | "hma" | "dema" | "tema" | "vwma" | "alma" | "kama" => "moving-average",
            other => other,
        }
    }

    pub fn get(&self, id: &str) -> Option<&'static IndicatorDescriptor> {
        let id = Self::resolve_id(id);
        CATALOG.iter().find(|d| d.id == id)
    }

    pub fn list(&self) -> &'static [IndicatorDescriptor] {
        &CATALOG
    }

    /// The defaults; an average with an id of its own once is now a type of one indicator.
    pub fn default_inputs(&self, id: &str) -> Option<HashMap<String, InputValue>> {
        let desc = self.get(id)?;
        let mut inputs: HashMap<_, _> = desc.inputs.iter().map(|s| (s.key.to_string(), s.default.clone())).collect();
        if desc.id == "moving-average" && id != desc.id {
            inputs.insert("maType".into(), InputValue::Str(id.to_uppercase()));
        }
        Some(inputs)
    }

    pub fn compute(&self, id: &str, bars: &[Ohlcv], inputs: &HashMap<String, InputValue>) -> Option<IndicatorOutput> {
        let desc = self.get(id)?;
        classics::compute(desc.id, &classics::Ctx { bars, inputs, schema: &desc.inputs })
    }
}

/// Manages active indicator instances on a chart.
#[derive(Debug)]
pub struct IndicatorManager {
    registry: IndicatorRegistry,
    active: Vec<ActiveIndicator>,
    next_id: u64,
}

impl Default for IndicatorManager {
    fn default() -> Self {
        Self::new()
    }
}

impl IndicatorManager {
    pub fn new() -> Self {
        Self {
            registry: IndicatorRegistry::new(),
            active: Vec::new(),
            next_id: 1,
        }
    }

    pub fn registry(&self) -> &IndicatorRegistry {
        &self.registry
    }

    pub fn list(&self) -> &[ActiveIndicator] {
        &self.active
    }

    pub fn get(&self, instance_id: &str) -> Option<&ActiveIndicator> {
        self.active.iter().find(|a| a.instance_id == instance_id)
    }

    pub fn set_pane(&mut self, instance_id: &str, pane_id: &str) {
        if let Some(i) = self.active.iter_mut().find(|i| i.instance_id == instance_id) {
            i.pane_id = pane_id.to_string();
        }
    }

    pub fn add(
        &mut self,
        indicator_id: &str,
        pane_id: Option<&str>,
        overrides: Option<HashMap<String, InputValue>>,
        bars: &[Ohlcv],
    ) -> Option<String> {
        let desc = self.registry.get(indicator_id)?;
        let mut inputs = self.registry.default_inputs(indicator_id)?;
        if let Some(ov) = overrides {
            inputs.extend(ov);
        }
        let instance_id = format!("{}-{}", desc.id, self.next_id);
        self.next_id += 1;

        let target_pane = if let Some(p) = pane_id {
            p.to_string()
        } else if desc.overlay {
            "main".to_string()
        } else {
            instance_id.clone()
        };

        let output = self
            .registry
            .compute(indicator_id, bars, &inputs)
            .unwrap_or_default();

        self.active.push(ActiveIndicator {
            instance_id: instance_id.clone(),
            indicator_id: desc.id.to_string(),
            pane_id: target_pane,
            visible: true,
            inputs,
            output,
            title: None,
        });
        Some(instance_id)
    }

    /// An indicator whose output the caller computes and hands in with [`Self::set_external`].
    pub fn add_external(&mut self, instance_id: &str, title: &str) {
        self.active.push(ActiveIndicator {
            instance_id: instance_id.to_string(),
            indicator_id: instance_id.to_string(),
            pane_id: "main".to_string(),
            visible: true,
            inputs: HashMap::new(),
            output: IndicatorOutput::default(),
            title: Some(title.to_string()),
        });
    }

    pub fn set_external(&mut self, instance_id: &str, title: &str, pane_id: &str, output: IndicatorOutput) {
        if let Some(a) = self.active.iter_mut().find(|a| a.instance_id == instance_id) {
            (a.title, a.pane_id, a.output) = (Some(title.to_string()), pane_id.to_string(), output);
        }
    }

    pub fn remove(&mut self, instance_id: &str) -> bool {
        let before = self.active.len();
        self.active.retain(|a| a.instance_id != instance_id);
        self.active.len() != before
    }

    pub fn set_visible(&mut self, instance_id: &str, visible: bool) -> bool {
        if let Some(ind) = self
            .active
            .iter_mut()
            .find(|a| a.instance_id == instance_id)
        {
            ind.visible = visible;
            true
        } else {
            false
        }
    }

    pub fn update_inputs(
        &mut self,
        instance_id: &str,
        updates: HashMap<String, InputValue>,
        bars: &[Ohlcv],
    ) -> bool {
        let Some(ind) = self
            .active
            .iter_mut()
            .find(|a| a.instance_id == instance_id)
        else {
            return false;
        };
        for (k, v) in updates {
            ind.inputs.insert(k, v);
        }
        ind.output = self
            .registry
            .compute(&ind.indicator_id, bars, &ind.inputs)
            .unwrap_or_default();
        true
    }

    pub fn recompute_all(&mut self, bars: &[Ohlcv]) {
        for ind in self.active.iter_mut().filter(|a| a.title.is_none()) {
            ind.output = self
                .registry
                .compute(&ind.indicator_id, bars, &ind.inputs)
                .unwrap_or_default();
        }
    }
}
