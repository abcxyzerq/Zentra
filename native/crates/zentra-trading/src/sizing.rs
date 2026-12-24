//! Position size from the sizing mode. Sizes round down to the volume step.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::feed::Spec;
use crate::paper;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    #[default]
    RiskPercent,
    RiskMoney,
    Lots,
}

impl Mode {
    pub fn key(self) -> &'static str {
        match self {
            Mode::RiskPercent => "risk-percent",
            Mode::RiskMoney => "risk-money",
            Mode::Lots => "lots",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::RiskPercent => "Risk %",
            Mode::RiskMoney => "Risk amount",
            Mode::Lots => "Lots",
        }
    }

    pub fn presets(self) -> [f64; 4] {
        match self {
            Mode::RiskPercent => [0.5, 1.0, 2.0, 3.0],
            Mode::RiskMoney => [10.0, 25.0, 50.0, 100.0],
            Mode::Lots => [0.01, 0.1, 0.5, 1.0],
        }
    }

    pub const ALL: [Mode; 3] = [Mode::RiskPercent, Mode::RiskMoney, Mode::Lots];
}

/// The sizing the user last set, per mode, in the order of [`Mode::ALL`].
#[derive(Debug, Clone, PartialEq)]
pub struct Sizing {
    pub mode: Mode,
    pub values: [f64; 3],
}

impl Default for Sizing {
    fn default() -> Self {
        Self { mode: Mode::RiskPercent, values: [1.0, 50.0, 0.1] }
    }
}

impl Sizing {
    pub fn value(&self) -> f64 {
        self.values[self.mode as usize]
    }

    pub fn set_value(&mut self, value: f64) {
        self.values[self.mode as usize] = value;
    }

    pub fn load(text: Option<&str>) -> Sizing {
        let mut out = Sizing::default();
        let Some(raw) = text.and_then(|t| serde_json::from_str::<Value>(t).ok()) else { return out };
        if let Some(mode) = raw.get("mode").and_then(|m| Mode::deserialize(m).ok()) {
            out.mode = mode;
        }
        for m in Mode::ALL {
            if let Some(v) = raw["values"][m.key()].as_f64().filter(|v| *v > 0.0 && v.is_finite()) {
                out.values[m as usize] = v;
            }
        }
        out
    }

    pub fn save(&self) -> String {
        let values: serde_json::Map<String, Value> = Mode::ALL.iter().filter(|m| self.values[**m as usize] > 0.0).map(|m| (m.key().to_string(), json!(self.values[*m as usize]))).collect();
        json!({"mode": self.mode.key(), "values": values}).to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// A risk mode without a stop loss on the order.
    NoStop,
    BelowMin,
    /// The size is cut to the maximum.
    AboveMax,
    /// No size set.
    NoSize,
    /// The symbol's tick or volume details are missing.
    NoTickValue,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sized {
    pub lots: f64,
    /// Money lost at the stop; none without one.
    pub risk: Option<f64>,
    pub problem: Option<Problem>,
}

pub fn usable(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// Whether the symbol can be sized and its risk valued at all.
pub fn spec_ok(spec: &Spec) -> bool {
    [spec.tick_size, spec.tick_value_loss, spec.tick_value_profit, spec.volume_step, spec.volume_min, spec.volume_max].into_iter().all(usable)
}

/// Money a stop `distance` away costs on `lots`.
pub fn risk_of(spec: &Spec, distance: f64, lots: f64) -> f64 {
    distance.abs() / spec.tick_size * spec.tick_value_loss * lots
}

pub fn floor_to_step(lots: f64, step: f64) -> f64 {
    paper::round((lots / step + 1e-9).floor() * step, 8)
}

pub fn position_size(mode: Mode, value: f64, balance: f64, entry: f64, stop: f64, spec: &Spec) -> Sized {
    let none = |problem| Sized { lots: 0.0, risk: None, problem: Some(problem) };
    if !spec_ok(spec) || !usable(entry) {
        return none(Problem::NoTickValue);
    }
    if !usable(value) {
        return none(Problem::NoSize);
    }
    let per_lot = usable(stop).then(|| risk_of(spec, entry - stop, 1.0)).filter(|r| usable(*r));
    let lots = match (mode, per_lot) {
        (Mode::Lots, _) => value,
        (_, None) => return none(Problem::NoStop),
        (Mode::RiskPercent, Some(per)) if usable(balance) => balance * value / 100.0 / per,
        (Mode::RiskPercent, Some(_)) => return none(Problem::NoSize),
        (Mode::RiskMoney, Some(per)) => value / per,
    };
    let lots = floor_to_step(lots, spec.volume_step);
    if lots < spec.volume_min - 1e-9 {
        return none(Problem::BelowMin);
    }
    let above = lots > spec.volume_max + 1e-9;
    let lots = if above { floor_to_step(spec.volume_max, spec.volume_step) } else { lots };
    Sized { lots, risk: per_lot.map(|per| per * lots), problem: above.then_some(Problem::AboveMax) }
}
