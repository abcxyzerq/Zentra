//! Running several strategies side by side. Each picked strategy holds one color slot for as long
//! as it stays picked.

use std::collections::HashMap;

/// Most strategies one run compares.
pub const MAX_COMPARED: usize = 6;

/// The color slot of each picked strategy: the one it had when still free, else the lowest free
/// slot, in pick order. Strategies past the cap get none.
pub fn color_slots(picked: &[&str], prev: &HashMap<String, usize>) -> HashMap<String, usize> {
    let mut ids: Vec<&str> = Vec::new();
    for &id in picked {
        if ids.len() < MAX_COMPARED && !ids.contains(&id) {
            ids.push(id);
        }
    }
    let mut out = HashMap::new();
    let mut taken = [false; MAX_COMPARED];
    for &id in &ids {
        if let Some(&slot) = prev.get(id)
            && slot < MAX_COMPARED
            && !taken[slot]
        {
            out.insert(id.to_string(), slot);
            taken[slot] = true;
        }
    }
    for &id in &ids {
        if !out.contains_key(id)
            && let Some(slot) = taken.iter().position(|t| !t)
        {
            out.insert(id.to_string(), slot);
            taken[slot] = true;
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// Markets' equity curves summed on `steps` evenly spaced times across all of them. A market holds
/// its last value between points and 0 before its first.
pub fn sum_curves(curves: &[Vec<Point>], steps: usize) -> Vec<Point> {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for c in curves {
        if let (Some(first), Some(last)) = (c.first(), c.last()) {
            lo = lo.min(first.x);
            hi = hi.max(last.x);
        }
    }
    if !(hi >= lo) || steps < 1 {
        return Vec::new();
    }
    let n = if hi > lo { steps.max(2) } else { 1 };
    let mut out: Vec<Point> = (0..n).map(|i| Point { x: if n == 1 { lo } else { lo + (hi - lo) * i as f64 / (n - 1) as f64 }, y: 0.0 }).collect();
    for c in curves {
        let mut k = 0;
        for p in &mut out {
            while c.get(k).is_some_and(|q| q.x <= p.x) {
                k += 1;
            }
            if k > 0 {
                p.y += c[k - 1].y;
            }
        }
    }
    out
}

/// The deepest fall of a curve from its running high, as a share of `base + high`.
pub fn curve_drawdown(curve: &[f64], base: f64) -> f64 {
    let (mut high, mut worst) = (0.0, 0.0);
    for &y in curve {
        high = f64::max(high, y);
        let total = base + high;
        if total > 0.0 {
            worst = f64::max(worst, (high - y) / total);
        }
    }
    worst
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SideFigures {
    pub net: f64,
    pub trades: usize,
    pub gross_win: f64,
    pub gross_loss: f64,
}

/// `(opened at, net)` trades before `split` and from it on, summed.
pub fn split_trades(trades: &[(i64, f64)], split: i64) -> (SideFigures, SideFigures) {
    let mut out = (SideFigures::default(), SideFigures::default());
    for &(opened, net) in trades {
        let s = if opened < split { &mut out.0 } else { &mut out.1 };
        s.net += net;
        s.trades += 1;
        if net > 0.0 {
            s.gross_win += net;
        } else {
            s.gross_loss -= net;
        }
    }
    out
}

/// Closed trades by exit reason, most first; reasons past `max - 1` fold into "Other".
pub fn exit_mix(reasons: &[&str], max: usize) -> Vec<(String, usize)> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for r in reasons {
        let key = r.trim();
        *counts.entry(if key.is_empty() { "Other" } else { key }).or_default() += 1;
    }
    let mut sorted: Vec<(String, usize)> = counts.into_iter().map(|(r, n)| (r.to_string(), n)).collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    if sorted.len() <= max {
        return sorted;
    }
    let rest = sorted.split_off(max.saturating_sub(1)).iter().map(|r| r.1).sum();
    sorted.push(("Other".into(), rest));
    sorted
}
