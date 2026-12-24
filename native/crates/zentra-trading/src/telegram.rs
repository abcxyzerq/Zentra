//! The Telegram bot as data: the requests to send and what the updates ask for. It only reports;
//! nothing it does reaches an account. Only the configured chat is answered.

use serde::Deserialize;
use serde_json::{Value, json};
use zentra_journal::cards::{Card, ListRow, SummaryInput, calendar_card, list_card, stats_card, summary_card, trade_rows};
use zentra_journal::format::{format_price, money, signed};
use zentra_journal::time::Zone;
use zentra_journal::{JournalTrade, day_key};

use crate::alerts::Alert;
use crate::feed::{Account, Snapshot};

pub const COMMANDS: [(&str, &str); 7] = [
    ("summary", "Net P&L and its curve, today, open positions, balance and equity"),
    ("stats", "Win rate, profit factor, expectancy, drawdown and streaks"),
    ("trades", "The latest closed trades"),
    ("calendar", "Daily P&L this month, or /calendar 2026-11"),
    ("positions", "Open positions"),
    ("alerts", "Price alerts that are set"),
    ("chart", "Picture of the chart in front, or /chart EURUSD H1 Preset; /chart default-preset set Preset"),
];
/// Commands older than this are not answered.
pub const STALE_S: i64 = 600;
pub const POLL_S: u32 = 25;
pub const RETRY_MS: i64 = 5_000;

/// A form POST to `https://api.telegram.org/bot<token>/<method>`. A picture goes as the file
/// field `photo` (`chart.png`). The token is not kept here, so logging a request cannot leak it.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: &'static str,
    pub fields: Vec<(&'static str, String)>,
}

pub fn send_message(chat: &str, text: &str) -> Request {
    Request { method: "sendMessage", fields: vec![("chat_id", chat.into()), ("text", text.into())] }
}

pub fn send_photo(chat: &str, caption: &str) -> Request {
    Request { method: "sendPhoto", fields: vec![("chat_id", chat.into()), ("caption", caption.into())] }
}

pub fn get_updates(offset: i64) -> Request {
    Request { method: "getUpdates", fields: vec![("offset", offset.to_string()), ("timeout", POLL_S.to_string()), ("allowed_updates", "[\"message\"]".into())] }
}

pub fn set_commands() -> Request {
    let list: Vec<Value> = COMMANDS.iter().map(|(c, d)| json!({"command": c, "description": d})).collect();
    Request { method: "setMyCommands", fields: vec![("commands", Value::Array(list).to_string())] }
}

/// `123456:ABC-def`, as the bot's maker gives it.
pub fn token_ok(token: &str) -> bool {
    token.split_once(':').is_some_and(|(id, key)| {
        !id.is_empty() && !key.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

#[derive(Debug, Deserialize)]
pub struct Chat {
    pub id: i64,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    pub chat: Chat,
    /// Epoch seconds.
    pub date: i64,
    pub text: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Update {
    pub update_id: i64,
    pub message: Option<Message>,
}

/// The updates of a reply, or the API's reason.
pub fn parse_updates(body: &str) -> Result<Vec<Update>, String> {
    let reply: Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    if reply["ok"] != json!(true) {
        return Err(reply["description"].as_str().unwrap_or("Telegram refused the request").to_string());
    }
    Vec::<Update>::deserialize(&reply["result"]).map_err(|e| e.to_string())
}

/// The chat that last wrote to the bot; used once, to set the chat up.
pub fn find_chat(updates: &[Update]) -> Option<String> {
    updates.iter().rev().find_map(|u| u.message.as_ref()).map(|m| m.chat.id.to_string())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub name: String,
    pub args: Vec<String>,
}

pub fn parse_command(text: &str) -> Option<Command> {
    let mut words = text.split_whitespace();
    let head = words.next()?.strip_prefix('/')?;
    let (name, bot) = head.split_once('@').unwrap_or((head, "x"));
    let name_ok = name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.chars().all(|c| c.is_ascii_alphabetic() || c == '-');
    let bot_ok = !bot.is_empty() && bot.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    (name_ok && bot_ok).then(|| Command { name: name.to_lowercase(), args: words.map(str::to_string).collect() })
}

/// The commands to answer, from the configured chat only, and the offset to ask from next.
pub fn commands(updates: &[Update], chat: &str, now_s: i64, offset: i64) -> (Vec<Command>, i64) {
    let mut out = Vec::new();
    let mut offset = offset;
    for u in updates {
        offset = offset.max(u.update_id + 1);
        let Some(m) = &u.message else { continue };
        if chat.is_empty() || m.chat.id.to_string() != chat || now_s - m.date > STALE_S {
            continue;
        }
        out.extend(m.text.as_deref().and_then(parse_command));
    }
    (out, offset)
}

/// A chart timeframe typed after /chart, canonical (minutes, or seconds with `S`).
pub fn parse_chart_timeframe(text: &str) -> Option<String> {
    let digits = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    let (number, unit) = text.split_at(digits);
    // The terminal writes the unit first (M15, H1, MN1).
    let (unit, number, terminal) = if number.is_empty() {
        let split = unit.find(|c: char| c.is_ascii_digit()).unwrap_or(unit.len());
        let (u, n) = unit.split_at(split);
        (u, n, !n.is_empty())
    } else {
        (unit, number, false)
    };
    let n: u64 = if number.is_empty() { 1 } else { number.parse().ok()? };
    let per = match (unit, terminal) {
        _ if terminal && unit.eq_ignore_ascii_case("MN") => 43_200,
        _ if terminal && unit.eq_ignore_ascii_case("M") => 1,
        ("", _) | ("m", false) => 1,
        ("S" | "s", _) => return (n > 0).then(|| format!("{n}S")),
        ("H" | "h", _) => 60,
        ("D" | "d", _) => 1_440,
        ("W" | "w", _) => 10_080,
        ("M", false) => 43_200,
        _ => return None,
    };
    n.checked_mul(per).filter(|m| *m > 0).map(|m| m.to_string())
}

/// What /chart asks for: `SYMBOL [TIMEFRAME] [PRESET]`; a preset's name may hold spaces.
pub fn parse_chart_args(args: &[String]) -> (String, Option<String>, String) {
    let symbol = args.first().map(|s| s.to_uppercase()).unwrap_or_default();
    let timeframe = args.get(1).and_then(|s| parse_chart_timeframe(s));
    let rest = args.get(if timeframe.is_some() { 2 } else { 1 }..).unwrap_or(&[]);
    (symbol, timeframe, rest.join(" ").trim().to_string())
}

pub fn find_preset<'a>(presets: &'a [String], name: &str) -> Option<&'a String> {
    let want = name.trim().to_lowercase();
    presets.iter().find(|p| p.to_lowercase() == want)
}

fn preset_list(presets: &[String]) -> String {
    if presets.is_empty() { "No presets are saved in Zentra yet: save one from Presets in the top bar.".into() } else { format!("Presets: {}.", presets.join(", ")) }
}

/// `/chart default-preset [set NAME | clear]`: the reply, and the new default when it changes.
pub fn default_preset_command(args: &[String], presets: &[String], current: &str) -> (String, Option<String>) {
    let verb = args.first().map(|s| s.to_lowercase()).unwrap_or_default();
    let name = args.get(1..).unwrap_or(&[]).join(" ").trim().to_string();
    match verb.as_str() {
        "clear" => ("/chart now shows the candles alone unless you name a preset.".into(), Some(String::new())),
        "set" => match find_preset(presets, &name).filter(|_| !name.is_empty()) {
            Some(found) => (format!("/chart now draws with the \"{found}\" preset unless you name another."), Some(found.clone())),
            None => {
                let why = if name.is_empty() { "Name the preset: /chart default-preset set NAME.".into() } else { format!("No preset is named \"{name}\".") };
                (format!("{why} {}", preset_list(presets)), None)
            }
        },
        _ => {
            let now = if current.is_empty() { "/chart shows the candles alone unless you name a preset.".into() } else { format!("/chart draws with the \"{current}\" preset unless you name another.") };
            (format!("{now} {}\nChange it with /chart default-preset set NAME, or /chart default-preset clear.", preset_list(presets)), None)
        }
    }
}

pub fn account_text(a: &Account) -> String {
    format!("Account {} · {} ({})\nBalance {} {} · Equity {} {}", a.login, a.server, a.mode, money(a.balance), a.currency, money(a.equity), a.currency)
}

pub fn position_rows(s: &Snapshot) -> Vec<ListRow> {
    s.positions
        .iter()
        .map(|p| {
            let price = |v: f64| format_price(v, p.digits as usize);
            let mut sub = format!("@ {}", price(p.price));
            for (name, level) in [("SL", p.sl), ("TP", p.tp)] {
                if level > 0.0 {
                    sub += &format!(" · {name} {}", price(level));
                }
            }
            ListRow { main: format!("{} · {} {}", p.symbol, p.side, p.volume), sub, value: Some(p.profit + p.swap) }
        })
        .collect()
}

/// One row per symbol.
pub fn alert_rows(alerts: &[Alert]) -> Vec<ListRow> {
    let mut rows: Vec<ListRow> = Vec::new();
    for a in alerts {
        match rows.iter_mut().find(|r| r.main == a.symbol) {
            Some(r) => r.sub += &format!(" · {}", a.price),
            None => rows.push(ListRow { main: a.symbol.clone(), sub: a.price.to_string(), value: None }),
        }
    }
    rows
}

/// `YYYY-MM` as typed, or the month of `now`.
pub fn calendar_month(arg: Option<&str>, now: i64, zone: Zone) -> Option<String> {
    let Some(arg) = arg else { return Some(day_key(now, zone)[..7].to_string()) };
    let (y, m) = arg.split_once('-')?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if y.len() != 4 || !(1..=2).contains(&m.len()) || !digits(y) || !digits(m) {
        return None;
    }
    let m: u32 = m.parse().ok().filter(|m| (1..=12).contains(m))?;
    Some(format!("{y}-{m:02}"))
}

/// What a command answers with.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Message(String),
    /// A card to draw as a PNG and send with the caption.
    Card { card: Card, caption: String },
    /// A chart picture to draw off screen; `symbol` empty means none is named.
    Chart { symbol: String, timeframe: Option<String>, preset: Option<String> },
    SetDefaultPreset { preset: String, text: String },
}

pub struct Sources<'a> {
    pub snapshot: Option<&'a Snapshot>,
    /// The connected account's journal name and trades; sync it before a journal command.
    pub account_name: &'a str,
    pub trades: &'a [JournalTrade],
    pub alerts: &'a [Alert],
    pub presets: &'a [String],
    pub default_preset: &'a str,
    pub now: i64,
    pub zone: Zone,
}

pub fn needs_journal(c: &Command) -> bool {
    matches!(c.name.as_str(), "summary" | "stats" | "trades" | "calendar")
}

fn help() -> String {
    let lines: Vec<String> = COMMANDS.iter().map(|(c, d)| format!("/{c}: {d}")).collect();
    format!("Zentra answers:\n{}", lines.join("\n"))
}

pub fn answer(c: &Command, src: &Sources) -> Reply {
    let say = |s: &str| Reply::Message(s.to_string());
    let card = |card, caption| Reply::Card { card, caption };
    match c.name.as_str() {
        "chart" if c.args.first().is_some_and(|a| a.eq_ignore_ascii_case("default-preset")) => {
            let (text, next) = default_preset_command(&c.args[1..], src.presets, src.default_preset);
            match next {
                Some(preset) => Reply::SetDefaultPreset { preset, text },
                None => Reply::Message(text),
            }
        }
        "chart" => {
            let (symbol, timeframe, preset) = parse_chart_args(&c.args);
            let named = !preset.eq_ignore_ascii_case("none");
            let wanted = if preset.is_empty() { src.default_preset } else { &preset };
            let found = if named { find_preset(src.presets, wanted).cloned() } else { None };
            if named && !preset.is_empty() && found.is_none() {
                return Reply::Message(format!("\"{preset}\" is neither a timeframe nor a saved preset. {}", preset_list(src.presets)));
            }
            Reply::Chart { symbol, timeframe, preset: found }
        }
        "alerts" => {
            let n = src.alerts.len();
            card(list_card("Price alerts", &format!("{n} set"), &alert_rows(src.alerts), "No price alerts."), format!("{n} price alert{}", if n == 1 { "" } else { "s" }))
        }
        "summary" | "stats" | "trades" | "calendar" | "positions" => {
            let Some(snap) = src.snapshot else { return say("Zentra is not connected to MetaTrader 5.") };
            let a = &snap.account;
            let floating = snap.positions.iter().map(|p| p.profit + p.swap).sum::<f64>() + 0.0;
            let who = src.account_name;
            match c.name.as_str() {
                "positions" => card(
                    list_card("Open positions", &format!("{} · {} open", a.login, snap.positions.len()), &position_rows(snap), "No open positions."),
                    format!("Open {} {}", signed(floating), a.currency),
                ),
                "summary" => {
                    let net = src.trades.iter().map(|t| t.net).sum::<f64>() + 0.0;
                    let input = SummaryInput { account: who, currency: &a.currency, trades: src.trades, balance: a.balance, equity: a.equity, floating, positions: snap.positions.len(), now: src.now };
                    card(summary_card(&input, src.zone), format!("Net P&L {} {} · {who}", signed(net), a.currency))
                }
                "stats" => card(stats_card(who, src.trades, src.zone), format!("Performance · {who}")),
                "trades" => card(list_card("Recent trades", who, &trade_rows(src.trades, 8, src.zone), "No closed trades yet."), format!("Recent trades · {who}")),
                _ => {
                    let month = calendar_month(c.args.first().map(String::as_str), src.now, src.zone);
                    match month.and_then(|m| calendar_card(who, &m, src.trades, src.zone).map(|card| (card, m))) {
                        Some((picture, month)) => card(picture, format!("Calendar {month} · {who}")),
                        None => say("Name the month as /calendar 2026-11, or send /calendar for this one."),
                    }
                }
            }
        }
        _ => Reply::Message(help()),
    }
}
