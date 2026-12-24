//! Long and short positions: the zones, the simulated trade, the sizing and the stats.

use zentra_core::Ohlcv;

use super::Ctx;
use super::opt::{grouped, quad};
use crate::geometry::{Pt, Rect, pt};
use crate::model::{Anchor, DrawingStyle};
use crate::msg;
use crate::project::View;
use crate::shape::{Align, Color, Face, INK, Out, arc, rounded, stroke, text_width};

/// The readouts the stats can show: key, message id, English name.
pub const POSITION_STATS: [(&str, &str, &str); 11] = [
    ("tpPrice", "drawing.position.stat.tpPrice", "TP price offset"),
    ("tpPercent", "drawing.position.stat.tpPercent", "TP percent offset"),
    ("tpTicks", "drawing.position.stat.tpTicks", "TP tick offset"),
    ("tpAmount", "drawing.position.stat.tpAmount", "TP amount"),
    ("pl", "drawing.position.stat.pl", "Open/closed PnL"),
    ("qty", "drawing.position.stat.qty", "Qty"),
    ("rr", "drawing.position.stat.rr", "Risk/reward ratio"),
    ("slPrice", "drawing.position.stat.slPrice", "SL price offset"),
    ("slPercent", "drawing.position.stat.slPercent", "SL percent offset"),
    ("slTicks", "drawing.position.stat.slTicks", "SL tick offset"),
    ("slAmount", "drawing.position.stat.slAmount", "SL amount"),
];

fn shows(style: &DrawingStyle, key: &str) -> bool {
    style.extra.get("stats").and_then(|v| v.as_array()).is_none_or(|a| a.iter().any(|v| v.as_str() == Some(key)))
}

/// A number without trailing zeros.
fn trim(v: f64, places: usize) -> String {
    let s = format!("{v:.places$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// `[target line, trade line, ratio line, stop line]`; a line with nothing to show is empty.
/// `exit` is the simulated trade's exit and whether it has closed.
pub fn position_stats(style: &DrawingStyle, long: bool, [entry, stop, target]: [f64; 3], tick: f64, places: usize, exit: Option<(f64, bool)>) -> [String; 4] {
    let account = style.account_size.unwrap_or(1000.0);
    let risk = style.risk_percent.unwrap_or(25.0);
    let lot = style.number("lotSize", 1.0);
    let amount = if style.word("riskUnit", "percent") == "money" { risk } else { account * risk / 100.0 };
    let (to_target, to_stop) = ((target - entry).abs(), (entry - stop).abs());
    let rr = if to_stop > 1e-12 { to_target / to_stop } else { 0.0 };
    let qty = if to_stop * lot > 1e-12 { amount / (to_stop * lot) } else { 0.0 };
    let compact = style.flag("compact", false);
    let side = |offset: f64, money: f64, keys: [&str; 4], name: &str| {
        let mut head = Vec::new();
        if shows(style, keys[0]) {
            head.push(format!("{offset:.places$}"));
        }
        if shows(style, keys[1]) {
            head.push(format!("({:.3}%)", if entry != 0.0 { offset / entry.abs() * 100.0 } else { 0.0 }));
        }
        if shows(style, keys[2]) && tick > 0.0 {
            head.push(grouped(&format!("{:.0}", offset / tick)));
        }
        let head = head.join(" ");
        let money = if shows(style, keys[3]) { trim(money, 2) } else { String::new() };
        if head.is_empty() && money.is_empty() {
            String::new()
        } else if compact {
            format!("{head} {money}").trim().to_string()
        } else {
            let money = if money.is_empty() { money } else { format!("{}: {money}", msg("drawing.position.label.amount", "Amount")) };
            let body = [head, money].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            format!("{name}: {body}")
        }
    };
    let top = side(to_target, account + amount * rr, ["tpPrice", "tpPercent", "tpTicks", "tpAmount"], msg("drawing.label.target", "Target"));
    let bottom = side(to_stop, account - amount, ["slPrice", "slPercent", "slTicks", "slAmount"], msg("drawing.label.stop", "Stop"));
    let pnl = exit.map_or(0.0, |(at, _)| if long { at - entry } else { entry - at });
    let qty_text = match style.word("qtyPrecision", "default").parse::<usize>() {
        Ok(digits) => format!("{qty:.digits$}"),
        Err(_) => trim(qty, 3),
    };
    let mut trade = Vec::new();
    if shows(style, "pl") {
        let value = format!("{pnl:.places$}");
        trade.push(match exit {
            _ if compact => value,
            Some((_, true)) => format!("{}: {value}", msg("drawing.position.label.closedPnl", "Closed PnL")),
            _ => format!("{}: {value}", msg("drawing.position.label.openPnl", "Open PnL")),
        });
    }
    if shows(style, "qty") {
        trade.push(if compact { qty_text } else { format!("{}: {qty_text}", msg("drawing.position.label.qty", "Qty")) });
    }
    let ratio = match () {
        _ if !shows(style, "rr") => String::new(),
        _ if compact => grouped(&trim(rr, 2)),
        _ => format!("{}: {}", msg("drawing.position.label.rr", "Risk/reward ratio"), grouped(&trim(rr, 2))),
    };
    [top, trade.join(if compact { " - " } else { ", " }), ratio, bottom]
}

/// Side of the handles, and how far from one the pointer takes it.
const HANDLE: f64 = 11.0;
const PROFIT: &str = "#0ecb8133";
const LOSS: &str = "#f6465d33";

/// `[entry, stop, target]` of a position placed at `entry`: a fifth of the plot wide and a tenth
/// of its height to each side, within limits.
pub fn default_position(v: &View, entry: Anchor, long: bool) -> Vec<Anchor> {
    let at = v.point(entry);
    let up = if long { -1.0 } else { 1.0 };
    let width = (v.rect.w * 0.2).clamp(80.0, 360.0);
    let risk = (v.bottom * 0.1).clamp(36.0, 140.0);
    let price = |y: f64| snap(v.price_at(y), v.tick);
    let end = v.time_of_index(v.index_at_x(at.x + width));
    let mut a = vec![
        Anchor { price: snap(entry.price, v.tick), ..entry },
        Anchor { time_ms: end, price: price(at.y - up * risk) },
        Anchor { time_ms: end, price: price(at.y + up * risk) },
    ];
    settle(&mut a, long, v.tick);
    a
}

pub fn snap(price: f64, tick: f64) -> f64 {
    if tick <= 0.0 {
        return price;
    }
    // Through text, so that a tick of 0.01 leaves no binary remainder.
    let places = (0..10).find(|p| (tick * 10f64.powi(*p) - (tick * 10f64.powi(*p)).round()).abs() < 1e-6).unwrap_or(8) as usize;
    format!("{:.*}", places, (price / tick).round() * tick).parse().unwrap_or(price)
}

/// Keeps stop and target at least a tick from the entry, each on its side.
fn settle(a: &mut [Anchor], long: bool, tick: f64) {
    let [entry, stop, target] = a else { return };
    let (over, under) = (entry.price + tick, entry.price - tick);
    (target.price, stop.price) = if long { (target.price.max(over), stop.price.min(under)) } else { (target.price.min(under), stop.price.max(over)) };
}

/// New anchors when handle `i` (entry, stop, target, width) moves to `to`.
pub fn move_handle(mut a: Vec<Anchor>, i: usize, to: Anchor, long: bool, tick: f64) -> Vec<Anchor> {
    if a.len() != 3 {
        return a;
    }
    match i {
        // The entry moves its price and the left edge alone.
        0 => {
            if to.time_ms < a[1].time_ms {
                a[0].time_ms = to.time_ms;
            }
            a[0].price = snap(to.price, tick);
        }
        1 | 2 => a[i].price = snap(to.price, tick),
        _ => {
            if to.time_ms > a[0].time_ms {
                (a[1].time_ms, a[2].time_ms) = (to.time_ms, to.time_ms);
            }
        }
    }
    settle(&mut a, long, tick);
    a
}

pub(super) fn handles(c: &Ctx) -> Option<Vec<Pt>> {
    let [entry, stop, target] = c.p[..] else { return None };
    Some(vec![entry, pt(entry.x, stop.y), pt(entry.x, target.y), pt(stop.x, entry.y)])
}

pub(super) fn tags(c: &Ctx) -> Vec<(f64, Color)> {
    if c.d.style.price_labels == Some(false) || c.d.anchors.len() != 3 {
        return Vec::new();
    }
    let s = &c.d.style;
    let grey = Color(0x78, 0x7b, 0x86, 255);
    vec![(c.a_price(2), c.zone(&s.profit_color, PROFIT).opaque()), (c.a_price(0), grey), (c.a_price(1), c.zone(&s.stop_color, LOSS).opaque())]
}

/// A simulated trade: indices of the bars it filled and left at, the exit price, and whether a
/// level closed it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trade {
    pub from: usize,
    pub to: usize,
    pub exit: f64,
    pub closed: bool,
    pub win: bool,
}

/// Fills at the first bar touching the entry, then leaves at the first later bar that reaches a
/// level; the stop wins a bar that reaches both.
pub fn simulate(bars: &[Ohlcv], long: bool, entry: f64, stop: f64, target: f64) -> Option<Trade> {
    let from = bars.iter().position(|b| b.low <= entry && entry <= b.high)?;
    for (to, b) in bars.iter().enumerate().skip(from + 1) {
        if if long { b.low <= stop } else { b.high >= stop } {
            return Some(Trade { from, to, exit: stop, closed: true, win: false });
        }
        if if long { b.high >= target } else { b.low <= target } {
            return Some(Trade { from, to, exit: target, closed: true, win: true });
        }
    }
    let last = bars.last()?.close;
    Some(Trade { from, to: bars.len() - 1, exit: last, closed: false, win: if long { last > entry } else { last < entry } })
}

fn trade<'a>(c: &'a Ctx) -> Option<(&'a [Ohlcv], Trade)> {
    let (a, b) = (c.d.anchors[0].time_ms, c.d.anchors[1].time_ms);
    let src = c.v.source;
    let start = src.partition_point(|x| x.time_ms < a.min(b));
    let end = src.partition_point(|x| x.time_ms <= a.max(b)).max(start);
    let bars = &src[start..end];
    let t = simulate(bars, c.d.tool == "position", c.a_price(0), c.a_price(1), c.a_price(2))?;
    Some((bars, t))
}

pub fn position(c: &Ctx, o: &mut Out) {
    let (entry, stop, target) = (c.p[0], c.p[1], c.p[2]);
    let (left, right) = (entry.x.min(stop.x), entry.x.max(stop.x));
    let profit = c.zone(&c.d.style.profit_color, PROFIT);
    let loss = c.zone(&c.d.style.stop_color, LOSS);
    quad(o, left, entry.y, right, target.y, profit, true);
    quad(o, left, entry.y, right, stop.y, loss, true);
    let mut dashed = None;
    if let Some((bars, t)) = trade(c) {
        let (mut x0, mut x1) = (c.v.x(bars[t.from].time_ms), c.v.x(bars[t.to].time_ms));
        if t.from == t.to {
            let half = c.v.time_scale.bar_spacing * 0.5;
            (x0, x1) = (left.max(x0 - half), right.min(x1 + half));
        }
        let y = c.v.y(t.exit);
        if x1 != x0 && y != entry.y {
            quad(o, x0, entry.y, x1, y, if t.win { profit } else { loss }, true);
            dashed = Some((pt(x0, entry.y), pt(x1, y)));
        }
    }
    o.line(pt(left, entry.y), pt(right, entry.y), stroke(INK, 2.0));
    if let Some((a, b)) = dashed {
        o.line(a, b, stroke(INK, 1.0).dashed());
    }
}

/// What a position shows over every drawing while it is picked, dragged or hovered.
pub(super) fn overlay(c: &Ctx, o: &mut Out, marked: bool) {
    let Some(h) = handles(c) else { return };
    if marked {
        let ring = stroke(Color(0x38, 0xc0, 0xfd, 255), 1.5);
        for at in [h[1], h[2], h[3]] {
            let mut edge = rounded(Rect { x: at.x - HANDLE * 0.5, y: at.y - HANDLE * 0.5, w: HANDLE, h: HANDLE }, 2.5);
            edge.push(edge[0]);
            o.path(&edge, ring);
        }
        o.path(&arc(h[0], HANDLE * 0.5, HANDLE * 0.5, 0.0, std::f64::consts::TAU), ring);
    }
    let long = c.d.tool == "position";
    let prices = [c.a_price(0), c.a_price(1), c.a_price(2)];
    let found = trade(c).map(|(_, t)| t);
    let [top, line, ratio, bottom] = position_stats(&c.d.style, long, prices, c.v.tick, c.v.precision, found.map(|t| (t.exit, t.closed)));
    let losing = found.is_some_and(|t| if long { t.exit < prices[0] } else { t.exit > prices[0] });
    let profit = c.zone(&c.d.style.profit_color, PROFIT).opaque();
    let loss = c.zone(&c.d.style.stop_color, LOSS).opaque();

    let size = (c.size() - 1.0).max(10.0);
    let ink = c.color_or(&c.d.style.text_color, "#ffffff");
    let (lh, pad) = ((size * 1.25).round(), (size * 0.45).round());
    let (ey, sy, ty) = (h[0].y, h[1].y, h[2].y);
    let middle = (h[0].x + h[3].x) * 0.5;
    let plot = c.rect();
    let face = Face { tabular: true, ..Face::default() };
    let mut pill = |lines: &[String], edge: f64, down: bool, back: Color| {
        let lines: Vec<&String> = lines.iter().filter(|l| !l.is_empty()).collect();
        if lines.is_empty() {
            return;
        }
        let w = lines.iter().map(|l| text_width(l, size, face)).fold(0.0, f64::max).ceil() + 16.0;
        let height = lines.len() as f64 * lh + 2.0 * pad;
        let y = (if down { edge } else { edge - height }).max(1.0).min(c.v.bottom - 1.0 - height);
        let x = (middle - w * 0.5).max(plot.x).min(plot.x + (plot.w - w).max(0.0));
        o.fill(&rounded(Rect { x, y, w, h: height }, 4.0), back, false);
        for (i, l) in lines.into_iter().enumerate() {
            o.write(pt(x + w * 0.5, y + pad + lh * (i as f64 + 0.5) + 0.5), l.clone(), ink, size, Align::Center, Align::Center, face, false);
        }
    };
    pill(&[top], if ty < ey { ty - 5.0 } else { ty + 5.0 }, ty > ey, profit);
    pill(&[bottom], if sy < ey { sy - 5.0 } else { sy + 5.0 }, sy > ey, loss);
    pill(&[line, ratio], if sy > ey { ey + 1.0 } else { ey - 1.0 }, sy > ey, if losing { loss } else { profit });
}
