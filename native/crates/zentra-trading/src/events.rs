//! Fills between two snapshots: which sound plays and which notices go out.

use zentra_journal::format::{format_price, money};

use crate::feed::{Position, Snapshot};
use crate::paper::round;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillKind {
    Entry,
    Tp,
    Sl,
}

/// The level the price stood nearer to than to the entry, or, far from both, the profit's side.
fn exit_kind(p: &Position) -> FillKind {
    let away = (p.current - p.price).abs();
    let to = |level: f64| if level > 0.0 { (p.current - level).abs() } else { f64::INFINITY };
    let (tp, sl) = (to(p.tp), to(p.sl));
    if tp.min(sl) <= away {
        if tp < sl { FillKind::Tp } else { FillKind::Sl }
    } else if p.profit >= 0.0 {
        FillKind::Tp
    } else {
        FillKind::Sl
    }
}

fn same_account(a: &Snapshot, b: &Snapshot) -> bool {
    a.account.login == b.account.login && a.account.server == b.account.server
}

fn volume_of(s: &Snapshot, ticket: i64) -> Option<&Position> {
    s.positions.iter().find(|p| p.ticket == ticket)
}

/// What filled: a stop loss outranks a take profit, and both outrank an entry. A missing snapshot
/// or another account is a reconnect or a login, not a fill.
pub fn fill_kind(prev: Option<&Snapshot>, next: Option<&Snapshot>) -> Option<FillKind> {
    let (prev, next) = (prev?, next?);
    if !same_account(prev, next) {
        return None;
    }
    let mut exit = None;
    for p in &prev.positions {
        if volume_of(next, p.ticket).is_some_and(|n| n.volume >= p.volume) {
            continue;
        }
        if exit_kind(p) == FillKind::Sl {
            return Some(FillKind::Sl);
        }
        exit = Some(FillKind::Tp);
    }
    exit.or_else(|| next.positions.iter().any(|p| p.volume > volume_of(prev, p.ticket).map_or(0.0, |w| w.volume)).then_some(FillKind::Entry))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

pub fn fill_notices(prev: Option<&Snapshot>, next: Option<&Snapshot>) -> Vec<Notice> {
    let mut out = Vec::new();
    let (Some(prev), Some(next)) = (prev, next) else { return out };
    if !same_account(prev, next) {
        return out;
    }
    let currency = &next.account.currency;
    for p in &prev.positions {
        let now = volume_of(next, p.ticket);
        if now.is_some_and(|n| n.volume >= p.volume) {
            continue;
        }
        let closed = now.map_or(p.volume, |n| round(p.volume - n.volume, 8));
        // The share of the floating result the closed part took, as last seen.
        let result = (p.profit + p.swap) * closed / p.volume;
        let near = |level: f64| level > 0.0 && (p.current - level).abs() <= (p.current - p.price).abs() * 0.1;
        let title = if near(p.sl) { "Stop loss hit" } else if near(p.tp) { "Take profit hit" } else if now.is_some() { "Position partly closed" } else { "Position closed" };
        let body = format!("{} {} {closed} at {}: {}{} {currency}", p.symbol, p.side, format_price(p.current, p.digits as usize), if result >= 0.0 { "+" } else { "−" }, money(result.abs()));
        out.push(Notice { title: title.into(), body });
    }
    for p in &next.positions {
        if volume_of(prev, p.ticket).is_some_and(|w| p.volume <= w.volume) {
            continue;
        }
        out.push(Notice { title: "Order filled".into(), body: format!("{} {} {} at {}", p.symbol, p.side, p.volume, format_price(p.price, p.digits as usize)) });
    }
    out
}

/// Follows one feed; a dropped snapshot keeps the last positions, so a fill during a reconnect
/// still reports.
#[derive(Debug, Default)]
pub struct Watcher(Option<Snapshot>);

impl Watcher {
    pub fn starting_at(snapshot: Option<Snapshot>) -> Watcher {
        Watcher(snapshot)
    }

    pub fn next(&mut self, next: Option<&Snapshot>) -> (Option<FillKind>, Vec<Notice>) {
        let out = (fill_kind(self.0.as_ref(), next), fill_notices(self.0.as_ref(), next));
        if let Some(n) = next {
            self.0 = Some(n.clone());
        }
        out
    }
}

/// Below this a sample counts as silence.
const SILENCE: f32 = 0.01;

/// The first audible sample on any channel and the loudest one.
pub fn audible_range(channels: &[&[f32]]) -> (usize, f32) {
    let first = channels.iter().filter_map(|c| c.iter().position(|v| v.abs() >= SILENCE)).min().unwrap_or(0);
    let peak = channels.iter().flat_map(|c| c.iter()).fold(0.0f32, |m, v| m.max(v.abs()));
    (first, peak)
}

/// Where to start playing a clip (s) and its gain, bringing every sound to one peak.
pub fn clip_start_and_gain(first: usize, peak: f32, sample_rate: f32) -> (f32, f32) {
    let start = (first as f32 / sample_rate - 0.08).max(0.0);
    (start, if peak > 0.0 { (0.8 / peak).min(4.0) } else { 1.0 })
}
