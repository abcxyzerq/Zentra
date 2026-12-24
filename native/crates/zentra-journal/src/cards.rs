//! The journal's cards as SVG pictures, for the Telegram bot. The app turns one into a PNG.

use crate::format::{clock, money};
use crate::model::{daily_summary, equity_curve, journal_stats, Direction, JournalTrade};
use crate::time::{self, Zone};

/// An SVG picture and its size in CSS pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub svg: String,
    pub width: u32,
    pub height: u32,
}

const W: f64 = 960.0;
const PAD: f64 = 40.0;
const BG: &str = "#000";
const CARD: &str = "#0a0a0b";
const TILE: &str = "#111114";
const LINE: &str = "#2a2b30";
const FG: &str = "#d1d4dc";
const BRIGHT: &str = "#f0f3fa";
const MUTED: &str = "#868a96";
const PROFIT: &str = "#089981";
const LOSS: &str = "#f23645";
const ACCENT: &str = "#2962ff";
const SANS: &str = "'Segoe UI', system-ui, -apple-system, sans-serif";
const SERIF: &str = "Georgia, 'Times New Roman', serif";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn tone_of(n: f64) -> &'static str {
    if n > 0.0 { PROFIT } else if n < 0.0 { LOSS } else { BRIGHT }
}

pub use crate::format::signed as signed_money;

fn pct(n: Option<f64>) -> String {
    crate::format::pct(n)
}

fn fixed(n: Option<f64>, unit: &str) -> String {
    n.map_or("—".into(), |n| format!("{}{:.2}{unit}", if n < 0.0 { "−" } else { "" }, n.abs()))
}

fn day_label(t: i64, zone: Zone) -> String {
    let (_, m, d) = time::civil_from_days(time::local_day(t, zone));
    format!("{d} {}", time::short_month(m))
}

struct Style {
    size: f64,
    weight: u32,
    fill: &'static str,
    anchor: &'static str,
    spacing: f64,
}

const STYLE: Style = Style { size: 14.0, weight: 400, fill: FG, anchor: "start", spacing: 0.0 };

fn text(x: f64, y: f64, s: &str, o: Style) -> String {
    let extra = if o.spacing != 0.0 { format!(" letter-spacing=\"{}\"", o.spacing) } else { String::new() };
    format!(
        "<text x=\"{x}\" y=\"{y}\" font-family=\"{SANS}\" font-size=\"{}\" font-weight=\"{}\" fill=\"{}\" text-anchor=\"{}\"{extra}>{}</text>",
        o.size,
        o.weight,
        o.fill,
        o.anchor,
        esc(s)
    )
}

fn label(x: f64, y: f64, s: &str) -> String {
    text(x, y, &s.to_uppercase(), Style { size: 12.0, weight: 600, fill: MUTED, spacing: 1.3, ..STYLE })
}

/// A large amount with its cents faded.
fn big_money(x: f64, y: f64, n: f64, size: f64) -> String {
    let amount = signed_money(n);
    let (whole, cents) = amount.split_once('.').unwrap_or((&amount, "00"));
    format!(
        "<text x=\"{x}\" y=\"{y}\" font-family=\"{SANS}\" font-size=\"{size}\" font-weight=\"600\" fill=\"{}\" letter-spacing=\"-1\">{}<tspan opacity=\"0.55\">.{cents}</tspan></text>",
        tone_of(n),
        esc(whole)
    )
}

fn meter(x: f64, y: f64, w: f64, share: f64) -> String {
    let s = share.clamp(0.0, 1.0);
    let back = format!("<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"5\" rx=\"2.5\" fill=\"{LINE}\"/>");
    if s > 0.0 { format!("{back}<rect x=\"{x}\" y=\"{y}\" width=\"{:.1}\" height=\"5\" rx=\"2.5\" fill=\"{ACCENT}\"/>", w * s) } else { back }
}

/// The picture around a card's body: its title, a note at the right and the journal's mark.
fn frame(height: f64, title: &str, note: &str, body: &str) -> Card {
    let brand = format!(
        "<text x=\"{}\" y=\"{}\" text-anchor=\"end\" font-size=\"15\" fill=\"{MUTED}\"><tspan font-family=\"{SANS}\" font-weight=\"600\">Zentra </tspan><tspan font-family=\"{SERIF}\" font-style=\"italic\">Journal</tspan></text>",
        W - PAD,
        height - 30.0
    );
    let note = if note.is_empty() { String::new() } else { text(W - PAD, 56.0, note, Style { size: 13.0, fill: MUTED, anchor: "end", ..STYLE }) };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{W}\" height=\"{height}\" viewBox=\"0 0 {W} {height}\"><rect width=\"{W}\" height=\"{height}\" fill=\"{BG}\"/><rect x=\"12.5\" y=\"12.5\" width=\"{}\" height=\"{}\" rx=\"18\" fill=\"{CARD}\" stroke=\"{LINE}\"/>{}{note}{body}{brand}</svg>",
        W - 25.0,
        height - 25.0,
        label(PAD, 56.0, title)
    );
    Card { svg, width: W as u32, height: height as u32 }
}

/// The running net P&L as a line over an area that runs to zero, green over zero and red under it.
fn curve(points: &[(i64, f64)], x: f64, y: f64, w: f64, h: f64, zone: Zone) -> String {
    let Some(&first) = points.first() else { return String::new() };
    let start = if points.len() == 1 { first.0 - 1 } else { first.0 };
    let pts: Vec<(i64, f64)> = std::iter::once((start, 0.0)).chain(points.iter().copied()).collect();
    let (x0, x1) = (pts[0].0, pts[pts.len() - 1].0);
    let lo = pts.iter().fold(0.0f64, |m, p| m.min(p.1));
    let hi = pts.iter().fold(0.0f64, |m, p| m.max(p.1));
    let span = if hi - lo == 0.0 { 1.0 } else { hi - lo };
    let px = |v: i64| x + (v - x0) as f64 / (if x1 == x0 { 1.0 } else { (x1 - x0) as f64 }) * w;
    let py = |v: f64| y + (hi - v) / span * h;
    let line: String = pts.iter().enumerate().map(|(i, p)| format!("{}{:.1} {:.1}", if i > 0 { "L" } else { "M" }, px(p.0), py(p.1))).collect();
    let zero_text = format!("{:.1}", py(0.0));
    let zero = (py(0.0) * 10.0).round() / 10.0;
    let area = format!("{line}L{:.1} {zero_text}L{:.1} {zero_text}Z", px(x1), px(x0));
    let ax = x + w + 14.0;
    let muted = |size: f64| Style { size, fill: MUTED, ..STYLE };
    let mut out = format!("<line x1=\"{x}\" y1=\"{zero_text}\" x2=\"{}\" y2=\"{zero_text}\" stroke=\"{LINE}\" stroke-dasharray=\"4 4\"/>", x + w);
    for (side, color, y0, y1) in [("up", PROFIT, y - 4.0, zero), ("down", LOSS, zero, y + h + 4.0)] {
        let (from, to) = if side == "up" { (y0, y1) } else { (y1, y0) };
        out += &format!(
            "<defs><linearGradient id=\"fade-{side}\" gradientUnits=\"userSpaceOnUse\" x1=\"0\" y1=\"{from}\" x2=\"0\" y2=\"{to}\"><stop offset=\"0\" stop-color=\"{color}\" stop-opacity=\"0.45\"/><stop offset=\"1\" stop-color=\"{color}\" stop-opacity=\"0.04\"/></linearGradient><clipPath id=\"clip-{side}\"><rect x=\"{}\" y=\"{y0}\" width=\"{}\" height=\"{}\"/></clipPath></defs><path d=\"{area}\" fill=\"url(#fade-{side})\" clip-path=\"url(#clip-{side})\"/><path d=\"{line}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2.5\" stroke-linejoin=\"round\" clip-path=\"url(#clip-{side})\"/>",
            x - 4.0,
            w + 8.0,
            (y1 - y0).max(0.0)
        );
    }
    if hi > 0.0 {
        out += &text(ax, y + 5.0, &money(hi), muted(12.0));
    }
    out += &text(ax, zero + 4.0, "0.00", muted(12.0));
    if lo < 0.0 {
        out += &text(ax, y + h + 4.0, &format!("−{}", money(-lo)), muted(12.0));
    }
    out += &text(x, y + h + 26.0, &day_label(x0, zone), muted(12.0));
    out += &text(x + w, y + h + 26.0, &day_label(x1, zone), Style { anchor: "end", ..muted(12.0) });
    out
}

pub struct SummaryInput<'a> {
    /// The account as the journal names it (`Broker · 123`).
    pub account: &'a str,
    pub currency: &'a str,
    /// Newest first.
    pub trades: &'a [JournalTrade],
    pub balance: f64,
    pub equity: f64,
    /// The open positions' result and count.
    pub floating: f64,
    pub positions: usize,
    pub now: i64,
}

/// The net P&L card.
pub fn summary_card(input: &SummaryInput, zone: Zone) -> Card {
    let trades = input.trades;
    let s = journal_stats(trades, zone);
    let today_key = time::date_key(time::local_day(input.now, zone));
    let (today_net, today_count) = daily_summary(trades, zone).into_iter().find(|d| d.0 == today_key).map_or((0.0, 0), |d| (d.1.net, d.1.trades));
    let range = match (trades.last(), trades.first()) {
        (Some(a), Some(b)) => format!("{} → {}", day_label(a.closed_at, zone), day_label(b.closed_at, zone)),
        _ => "No closed trades yet".into(),
    };
    let cell = |i: u32, name: &str, value: &str, sub: &str, fill: &'static str| {
        let x = PAD + f64::from(i) * 220.0;
        label(x, 318.0, name) + &text(x, 352.0, value, Style { size: 24.0, weight: 600, fill, ..STYLE }) + &text(x, 376.0, sub, Style { size: 13.0, fill: MUTED, ..STYLE })
    };
    let muted = || Style { fill: MUTED, ..STYLE };
    let positions = format!("{} position{}", input.positions, if input.positions == 1 { "" } else { "s" });
    let body = [
        big_money(PAD, 140.0, s.net, 64.0),
        text(PAD, 178.0, &range, muted()),
        text(PAD, 200.0, &format!("{} trades ({}W / {}L) · {} per trade", s.trades, s.wins, s.losses, signed_money(s.expectancy.unwrap_or(0.0))), muted()),
        curve(&equity_curve(trades), 430.0, 84.0, 400.0, 150.0, zone),
        format!("<line x1=\"{PAD}\" y1=\"282\" x2=\"{}\" y2=\"282\" stroke=\"{LINE}\"/>", W - PAD),
        cell(0, "Today", &signed_money(today_net), &format!("{today_count} closed"), tone_of(today_net)),
        cell(1, "Open", &signed_money(input.floating), &positions, tone_of(input.floating)),
        cell(2, "Balance", &money(input.balance), input.currency, BRIGHT),
        cell(3, "Equity", &money(input.equity), input.currency, BRIGHT),
    ]
    .concat();
    frame(450.0, "Net P&L", input.account, &body)
}

/// The performance card: the journal's figures as tiles.
pub fn stats_card(account: &str, trades: &[JournalTrade], zone: Zone) -> Card {
    let s = journal_stats(trades, zone);
    let days = daily_summary(trades, zone);
    let green = days.iter().filter(|(_, d)| d.net > 0.0).count();
    let streak = if s.streak > 0 { format!("{}W", s.streak) } else if s.streak < 0 { format!("{}L", -s.streak) } else { "—".into() };
    let ratio = match (s.avg_win, s.avg_loss) {
        (Some(w), Some(l)) if l != 0.0 => fixed(Some(w / -l), ""),
        _ => "—".into(),
    };
    let drawdown = if s.max_drawdown != 0.0 { format!("−{}", money(s.max_drawdown)) } else { money(0.0) };
    let tiles: [(&str, String, String, &'static str, Option<f64>); 8] = [
        ("Win rate", pct(s.win_rate), format!("{} wins · {} losses", s.wins, s.losses), BRIGHT, Some(s.win_rate.unwrap_or(0.0))),
        ("Profit factor", fixed(s.profit_factor, ""), "gross win ÷ gross loss".into(), BRIGHT, None),
        ("Avg win / loss", ratio, format!("{} / {}", money(s.avg_win.unwrap_or(0.0)), money(-s.avg_loss.unwrap_or(0.0) + 0.0)), BRIGHT, None),
        ("Expectancy", s.expectancy.map_or("—".into(), signed_money), "net per trade".into(), tone_of(s.expectancy.unwrap_or(0.0)), None),
        ("Avg R", fixed(s.avg_r, "R"), "trades with a stop".into(), tone_of(s.avg_r.unwrap_or(0.0)), None),
        ("Max drawdown", drawdown, "from an equity peak".into(), if s.max_drawdown != 0.0 { LOSS } else { BRIGHT }, None),
        ("Day win %", pct(s.day_win_rate), format!("{green} green · {} red days", days.len() - green), BRIGHT, Some(s.day_win_rate.unwrap_or(0.0))),
        ("Streak", streak, format!("best {}W · worst {}L", s.longest_win_streak, s.longest_loss_streak), tone_of(f64::from(s.streak)), None),
    ];
    let tw = (W - 2.0 * PAD - 3.0 * 14.0) / 4.0;
    let body: String = tiles
        .into_iter()
        .enumerate()
        .map(|(i, (name, value, sub, fill, share))| {
            let x = PAD + (i % 4) as f64 * (tw + 14.0);
            let y = 84.0 + (i / 4) as f64 * 132.0;
            format!("<rect x=\"{x}\" y=\"{y}\" width=\"{tw}\" height=\"118\" rx=\"12\" fill=\"{TILE}\" stroke=\"{LINE}\"/>")
                + &label(x + 18.0, y + 32.0, name)
                + &text(x + 18.0, y + 72.0, &value, Style { size: 28.0, weight: 600, fill, ..STYLE })
                + &share.map_or(String::new(), |s| meter(x + 18.0, y + 84.0, tw - 36.0, s))
                + &text(x + 18.0, y + 104.0, &sub, Style { size: 12.0, fill: MUTED, ..STYLE })
        })
        .collect();
    frame(430.0, "Performance", &format!("{account} · {} trades", s.trades), &body)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListRow {
    pub main: String,
    pub sub: String,
    /// The amount at the right, toned by its sign.
    pub value: Option<f64>,
}

/// A card of rows: trades, positions, alerts.
pub fn list_card(title: &str, note: &str, rows: &[ListRow], empty: &str) -> Card {
    let (top, h) = (92.0, 62.0);
    let body: String = if rows.is_empty() {
        text(PAD, top + 20.0, empty, Style { size: 15.0, fill: MUTED, ..STYLE })
    } else {
        rows.iter()
            .enumerate()
            .map(|(i, r)| {
                let y = top + i as f64 * h;
                let rule = if i > 0 { format!("<line x1=\"{PAD}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{LINE}\"/>", y - 14.0, W - PAD, y - 14.0) } else { String::new() };
                rule + &text(PAD, y + 8.0, &r.main, Style { size: 17.0, weight: 600, fill: BRIGHT, ..STYLE })
                    + &text(PAD, y + 30.0, &r.sub, Style { size: 13.0, fill: MUTED, ..STYLE })
                    + &r.value.map_or(String::new(), |v| text(W - PAD, y + 20.0, &signed_money(v), Style { size: 18.0, weight: 600, fill: tone_of(v), anchor: "end", ..STYLE }))
            })
            .collect()
    };
    frame(top + rows.len().max(1) as f64 * h + 50.0, title, note, &body)
}

/// The latest closed trades as rows (8 on a card).
pub fn trade_rows(trades: &[JournalTrade], count: usize, zone: Zone) -> Vec<ListRow> {
    trades
        .iter()
        .take(count)
        .map(|t| ListRow {
            main: format!("{} · {}", t.symbol, if t.direction == Direction::Long { "long" } else { "short" }),
            sub: format!(
                "{} · {} → {} · {} lots{}",
                day_label(t.closed_at, zone),
                clock(t.opened_at, zone),
                clock(t.closed_at, zone),
                t.volume,
                t.r.map_or(String::new(), |r| format!(" · {}", fixed(Some(r), "R")))
            ),
            value: Some(t.net),
        })
        .collect()
}

/// The month card: each trading day's result in a Monday-first grid. `month` is `YYYY-MM`;
/// none for a month that cannot be read.
pub fn calendar_card(account: &str, month: &str, trades: &[JournalTrade], zone: Zone) -> Option<Card> {
    let first = time::parse_date_key(&format!("{month}-01"))?;
    let (y, m, _) = time::civil_from_days(first);
    let next = if m == 12 { time::days_from_civil(y + 1, 1, 1) } else { time::days_from_civil(y, m + 1, 1) };
    let prefix = format!("{month}-");
    let days: std::collections::HashMap<String, _> = daily_summary(trades, zone).into_iter().filter(|d| d.0.starts_with(&prefix)).collect();
    let net: f64 = days.values().map(|d| d.net).sum::<f64>() + 0.0;
    let lead = time::weekday(first);
    let count = next - first;
    let rows = (lead + count + 6) / 7;
    let cw = (W - 2.0 * PAD - 6.0 * 8.0) / 7.0;
    let ch = 78.0;
    let top = 136.0;
    let head: String = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
        .iter()
        .enumerate()
        .map(|(i, d)| text(PAD + i as f64 * (cw + 8.0) + 12.0, top - 12.0, d, Style { size: 12.0, weight: 600, fill: MUTED, ..STYLE }))
        .collect();
    let mut cells = String::new();
    for d in 1..=count {
        let i = lead + d - 1;
        let x = PAD + (i % 7) as f64 * (cw + 8.0);
        let yy = top + (i / 7) as f64 * (ch + 8.0);
        let day = days.get(&format!("{month}-{d:02}"));
        let fill = day.map_or(TILE, |d| tone_of(d.net));
        cells += &format!(
            "<rect x=\"{x}\" y=\"{yy}\" width=\"{cw}\" height=\"{ch}\" rx=\"10\" fill=\"{fill}\" fill-opacity=\"{}\" stroke=\"{}\" stroke-opacity=\"{}\"/>",
            if day.is_some() { 0.16 } else { 1.0 },
            if day.is_some() { fill } else { LINE },
            if day.is_some() { 0.5 } else { 1.0 }
        );
        cells += &text(x + 12.0, yy + 22.0, &d.to_string(), Style { size: 13.0, weight: 600, fill: if day.is_some() { BRIGHT } else { MUTED }, ..STYLE });
        if let Some(day) = day {
            cells += &text(x + 12.0, yy + 48.0, &signed_money(day.net), Style { size: 15.0, weight: 600, fill: tone_of(day.net), ..STYLE });
            cells += &text(x + 12.0, yy + 67.0, &format!("{} trade{}", day.trades, if day.trades == 1 { "" } else { "s" }), Style { size: 11.5, fill: MUTED, ..STYLE });
        }
    }
    let title = format!("{} {y}", time::MONTHS[(m - 1) as usize]);
    let line = format!("{title} · {} · {} trading day{}", signed_money(net), days.len(), if days.len() == 1 { "" } else { "s" });
    let summary = text(PAD, 92.0, &line, Style { size: 15.0, weight: 600, fill: tone_of(net), ..STYLE });
    Some(frame(top + rows as f64 * (ch + 8.0) + 56.0, "Calendar", account, &(summary + &head + &cells)))
}
