//! A strategy's properties: the account and the costs its backtest assumes. They are saved with
//! the strategy and apply to the backtest only.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zentra_trading::paper::{PaperSpec, to_fixed};

use crate::script::{InputSpec, InputType, Inputs};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sizing {
    #[default]
    Lots,
    Equity,
    Risk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommissionType {
    #[default]
    Lot,
    Percent,
    Order,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategyProps {
    pub capital: f64,
    /// Lots, a percent of the equity, or the percent of equity lost at the stop, per `sizing`.
    pub size: f64,
    pub sizing: Sizing,
    /// Positions held in one direction: a new signal adds one while fewer are open.
    pub pyramiding: u32,
    pub leverage: f64,
    /// A fixed spread in points, or `None` for the symbol's own.
    pub spread: Option<f64>,
    /// Paid on the entry and again on the exit, per `commission_type`.
    pub commission: f64,
    pub commission_type: CommissionType,
    /// Points a market fill or a stop loss fills worse than its price.
    pub slippage: f64,
}

impl Default for StrategyProps {
    fn default() -> Self {
        Self { capital: 10_000.0, size: 0.1, sizing: Sizing::Lots, pyramiding: 1, leverage: 100.0, spread: None, commission: 0.0, commission_type: CommissionType::Lot, slippage: 0.0 }
    }
}

// Option values are saved with the chart: they stay as they are even if their labels change.
const SIZINGS: [(&str, Sizing); 3] = [("Lots", Sizing::Lots), ("% of equity", Sizing::Equity), ("% risk", Sizing::Risk)];
const COMMISSIONS: [(&str, CommissionType); 3] = [("Per lot", CommissionType::Lot), ("Percent", CommissionType::Percent), ("Per order", CommissionType::Order)];

/// The Properties tab of a strategy whose `strategy()` call sizes `volume` lots.
pub fn strategy_prop_schema(volume: f64) -> Vec<InputSpec> {
    let d = StrategyProps::default();
    type Row = (&'static str, &'static str, InputType, Value, Option<f64>, Option<f64>, Option<f64>, &'static str, Option<&'static str>, Option<&'static str>);
    use InputType::{Float, Int, String as Text};
    let rows: [Row; 10] = [
        ("initial_capital", "Initial capital", Float, json!(d.capital), Some(1.0), None, Some(1000.0), "Account", None, None),
        ("order_size", "Order size", Float, json!(volume), Some(0.0), None, Some(0.01), "Account", Some("size"), Some("Used when the script gives target() no volume.")),
        ("order_size_type", "", Text, json!("Lots"), None, None, None, "Account", Some("size"), Some("% of equity uses that share of equity as margin at the account leverage. % risk sizes each position so its stop loss costs that share of equity.")),
        ("pyramiding", "Pyramiding", Int, json!(1), Some(1.0), Some(50.0), None, "Account", None, Some("Positions the strategy may hold in one direction. A new signal adds one while fewer are open.")),
        ("leverage", "Leverage, 1:", Int, json!(d.leverage), Some(1.0), Some(5000.0), None, "Account", None, None),
        ("spread_type", "Spread", Text, json!("Symbol"), None, None, None, "Costs", Some("spread"), None),
        ("spread", "points", Float, json!(0), Some(0.0), None, Some(1.0), "Costs", Some("spread"), Some("Used when the spread is Fixed.")),
        ("commission", "Commission", Float, json!(0), Some(0.0), None, Some(0.5), "Costs", Some("commission"), Some("Paid on the entry and again on the exit.")),
        ("commission_type", "", Text, json!("Per lot"), None, None, None, "Costs", Some("commission"), None),
        ("slippage", "Slippage, points", Float, json!(0), Some(0.0), None, Some(1.0), "Costs", None, Some("Market entries, exits and stop losses fill this much worse. Take profits fill at their price.")),
    ];
    rows.into_iter()
        .map(|(key, title, kind, defval, min, max, step, group, inline, tooltip)| {
            let options: Option<Vec<&str>> = match key {
                "order_size_type" => Some(SIZINGS.iter().map(|s| s.0).collect()),
                "spread_type" => Some(vec!["Symbol", "Fixed"]),
                "commission_type" => Some(COMMISSIONS.iter().map(|s| s.0).collect()),
                _ => None,
            };
            InputSpec {
                min,
                max,
                step,
                options: options.map(|o| o.into_iter().map(Into::into).collect()),
                group: Some(group.into()),
                inline: inline.map(Into::into),
                tooltip: tooltip.map(Into::into),
                ..InputSpec::new(key, title, kind, defval)
            }
        })
        .collect()
}

/// The properties from their saved values, each one missing or out of range at its default.
pub fn strategy_props(values: &Inputs, volume: f64) -> StrategyProps {
    let d = StrategyProps::default();
    let num = |key: &str, ok: fn(f64) -> bool, fallback: f64| values.get(key).and_then(Value::as_f64).filter(|&n| n.is_finite() && ok(n)).unwrap_or(fallback);
    let text = |key: &str| values.get(key).and_then(Value::as_str).unwrap_or("");
    StrategyProps {
        capital: num("initial_capital", |n| n > 0.0, d.capital),
        size: num("order_size", |n| n >= 0.0, volume),
        sizing: SIZINGS.iter().find(|s| s.0 == text("order_size_type")).map_or(Sizing::Lots, |s| s.1),
        pyramiding: num("pyramiding", |n| n >= 1.0, 1.0).floor() as u32,
        leverage: num("leverage", |n| n >= 1.0, d.leverage),
        spread: (text("spread_type") == "Fixed").then(|| num("spread", |n| n >= 0.0, 0.0)),
        commission: num("commission", |n| n >= 0.0, 0.0),
        commission_type: COMMISSIONS.iter().find(|s| s.0 == text("commission_type")).map_or(CommissionType::Lot, |s| s.1),
        slippage: num("slippage", |n| n >= 0.0, 0.0),
    }
}

/// The size of one point, the symbol's smallest quoted digit.
pub fn point_of(spec: &PaperSpec) -> f64 {
    10f64.powi(-(spec.digits as i32))
}

/// What one lot at `price` is worth in the account currency.
fn lot_worth(spec: &PaperSpec, price: f64) -> f64 {
    if spec.tick_size > 0.0 { price / spec.tick_size * spec.tick_value_profit } else { 0.0 }
}

/// The lots of a new position entered at `entry` with its stop at `sl` (0 for none), rounded down
/// to the symbol's volume step. An error when it cannot be sized or is under the smallest volume.
pub fn order_volume(p: &StrategyProps, spec: &PaperSpec, equity: f64, entry: f64, sl: f64) -> Result<f64, String> {
    let mut lots = p.size;
    match p.sizing {
        Sizing::Lots => {}
        Sizing::Equity => {
            let worth = lot_worth(spec, entry);
            let margin = if worth > 0.0 { worth / p.leverage.max(1.0) } else { 0.0 };
            if !(margin > 0.0) {
                return Err(format!("Cannot size {} by % of equity at price {entry}.", spec.symbol));
            }
            lots = equity * p.size / 100.0 / margin;
        }
        Sizing::Risk => {
            if !(sl > 0.0) {
                return Err("% risk sizing needs a stop loss: give target() an sl.".into());
            }
            let loss = if spec.tick_size > 0.0 { (entry - sl).abs() / spec.tick_size * spec.tick_value_loss } else { 0.0 };
            if !(loss > 0.0) {
                return Err("% risk sizing needs a stop loss away from the entry price.".into());
            }
            lots = equity * p.size / 100.0 / loss;
        }
    }
    let step = if spec.volume_step > 0.0 { spec.volume_step } else { 0.01 };
    let max = if spec.volume_max > 0.0 { spec.volume_max } else { f64::INFINITY };
    // The small epsilon keeps a whole number of steps from flooring one step short.
    let rounded = max.min((lots / step + 1e-9).floor() * step);
    let decimals = (-(step.log10() + 1e-9).floor()).max(0.0) as u32;
    let out: f64 = to_fixed(rounded, decimals).parse().unwrap_or(f64::NAN);
    if !(out >= spec.volume_min) || !(out > 0.0) {
        return Err(format!("The order size comes to {} lots, under the smallest {} lots {} takes.", to_fixed(lots, 4), spec.volume_min, spec.symbol));
    }
    Ok(out)
}

/// The commission of one fill of `volume` lots at `price`.
pub fn commission_of(p: &StrategyProps, spec: &PaperSpec, volume: f64, price: f64) -> f64 {
    if p.commission == 0.0 {
        return 0.0;
    }
    match p.commission_type {
        CommissionType::Order => p.commission,
        CommissionType::Percent => lot_worth(spec, price) * volume * p.commission / 100.0,
        CommissionType::Lot => p.commission * volume,
    }
}

/// The properties every strategy of a backtest runs with. Saves made before they were shared kept
/// one set per strategy, in `legacy[id].props`; `picked` lists the strategies in pick order.
pub fn shared_props(saved: Option<&Value>, legacy: &Value, picked: &[&str]) -> Inputs {
    if let Some(Value::Object(saved)) = saved {
        return saved.clone();
    }
    picked
        .iter()
        .filter_map(|id| legacy.get(id)?.get("props")?.as_object())
        .find(|props| !props.is_empty())
        .cloned()
        .unwrap_or_default()
}
