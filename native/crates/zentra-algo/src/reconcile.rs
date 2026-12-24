//! How a strategy's wanted position becomes trades. The backtest applies these actions to its demo
//! account; the ZentraAlgo EA follows the same rules on the real account.

use serde::{Deserialize, Serialize};

use crate::script::ScriptTarget;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Long,
    Short,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WantSide {
    Long,
    Short,
    Flat,
}

impl WantSide {
    pub fn direction(self) -> Option<Direction> {
        match self {
            Self::Long => Some(Direction::Long),
            Self::Short => Some(Direction::Short),
            Self::Flat => None,
        }
    }
}

/// The strategy's open position. Prices of 0 mean no SL or TP.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Holding {
    pub side: Direction,
    pub volume: f64,
    pub sl: f64,
    pub tp: f64,
}

/// What the strategy wants after a bar's close.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Want {
    pub side: WantSide,
    pub volume: f64,
    pub sl: f64,
    pub tp: f64,
    /// The bar of the signal that chose this wish (`None` before any signal).
    pub since: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Close,
    Open { side: Direction, volume: f64, sl: f64, tp: f64 },
    Modify { sl: f64, tp: f64 },
}

/// The wish at bar `i`: the side of the last signal up to `i`, and that bar's SL and TP (`None`
/// keeps the previous level). The volume is the one of the bar the side was chosen on.
pub fn want_at(target: &ScriptTarget, i: usize, prev: Option<Want>) -> Want {
    let at = |s: &[Option<f64>]| s.get(i).copied().flatten();
    let signal = at(&target.signal);
    let side = match signal {
        None => prev.map_or(WantSide::Flat, |p| p.side),
        Some(s) if s > 0.0 => WantSide::Long,
        Some(s) if s < 0.0 => WantSide::Short,
        Some(_) => WantSide::Flat,
    };
    let held = prev.filter(|p| p.side == side);
    Want {
        side,
        volume: held.map_or_else(|| at(&target.volume).unwrap_or(0.0), |p| p.volume),
        sl: at(&target.sl).unwrap_or_else(|| held.map_or(0.0, |p| p.sl)),
        tp: at(&target.tp).unwrap_or_else(|| held.map_or(0.0, |p| p.tp)),
        since: if signal.is_none() { prev.and_then(|p| p.since) } else { Some(i) },
    }
}

/// Whether the position a signal opened has closed since: the strategy then stays flat until its
/// next signal. `filled` is the `since` of the last wish that held a position (`None`: none yet).
pub fn spent(current: Option<Holding>, want: Want, filled: Option<Option<usize>>) -> bool {
    current.is_none() && want.side != WantSide::Flat && filled == Some(want.since)
}

/// Two prices match when they are closer than half a tick.
pub fn same_price(a: f64, b: f64, tick: f64) -> bool {
    (a - b).abs() < tick / 2.0
}

/// The actions that turn `current` into `want`, in order. Resending the same wish returns none.
pub fn plan(current: Option<Holding>, want: Want, tick: f64) -> Vec<Action> {
    let Some(side) = want.side.direction() else {
        return current.map(|_| Action::Close).into_iter().collect();
    };
    let open = Action::Open { side, volume: want.volume, sl: want.sl, tp: want.tp };
    match current {
        None if want.volume > 0.0 => vec![open],
        None => Vec::new(),
        Some(c) if c.side != side && want.volume > 0.0 => vec![Action::Close, open],
        Some(c) if c.side != side => vec![Action::Close],
        // Same side: the size was set at entry; only the stops follow the strategy.
        Some(c) if same_price(c.sl, want.sl, tick) && same_price(c.tp, want.tp, tick) => Vec::new(),
        Some(_) => vec![Action::Modify { sl: want.sl, tp: want.tp }],
    }
}
