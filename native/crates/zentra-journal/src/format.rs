//! Numbers, money and dates as the journal writes them.

use crate::time::{self, Zone};

fn group(text: String) -> String {
    let (sign, rest) = text.strip_prefix('-').map_or(("", text.as_str()), |r| ("-", r));
    let (whole, frac) = rest.split_once('.').map_or((rest, None), |(w, f)| (w, Some(f)));
    let mut out = String::from(sign);
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 && c.is_ascii_digit() {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push('.');
        out.push_str(f);
    }
    out
}

/// Fixed decimals with thousands grouping.
pub fn format_price(value: f64, digits: usize) -> String {
    group(format!("{value:.digits$}"))
}

pub fn money(value: f64) -> String {
    format_price(value, 2)
}

/// Money with its sign, using a true minus.
pub fn signed(n: f64) -> String {
    let sign = if n > 0.0 { "+" } else if n < 0.0 { "−" } else { "" };
    format!("{sign}{}", money(n.abs()))
}

/// Up to five decimals, no trailing zeros.
pub fn price(n: Option<f64>) -> String {
    let Some(n) = n else { return "—".into() };
    let text = format!("{n:.5}");
    group(text.trim_end_matches('0').trim_end_matches('.').to_string())
}

pub fn ratio(n: Option<f64>) -> String {
    n.map_or("—".into(), |n| format!("{n:.2}"))
}

/// An R multiple with a true minus sign; `unit` adds the R.
pub fn rr(n: Option<f64>, unit: bool) -> String {
    let Some(n) = n else { return "—".into() };
    format!("{}{:.2}{}", if n < 0.0 { "−" } else { "" }, n.abs(), if unit { "R" } else { "" })
}

pub fn pct(n: Option<f64>) -> String {
    n.map_or("—".into(), |n| format!("{:.1}%", n * 100.0))
}

pub fn duration(ms: Option<f64>) -> String {
    let Some(ms) = ms else { return "—".into() };
    let m = (ms / 60_000.0).round() as i64;
    if m < 60 {
        return format!("{m} min");
    }
    let h = m / 60;
    if h < 24 { format!("{h} h {} min", m % 60) } else { format!("{} d {} h", h / 24, h % 24) }
}

pub fn clock(t: i64, zone: Zone) -> String {
    let (h, m) = time::local_clock(t, zone);
    format!("{h:02}:{m:02}")
}

/// `26 Nov, 12:00`
pub fn when(t: i64, zone: Zone) -> String {
    let (_, m, d) = time::civil_from_days(time::local_day(t, zone));
    format!("{d:02} {}, {}", time::short_month(m), clock(t, zone))
}

/// `Thursday 26 November`, from a `YYYY-MM-DD` key; an unreadable key is returned as it is.
pub fn long_day(key: &str) -> String {
    let Some(days) = time::parse_date_key(key) else { return key.into() };
    let (_, m, d) = time::civil_from_days(days);
    format!("{} {d} {}", time::WEEKDAYS[time::weekday(days) as usize], time::MONTHS[(m - 1) as usize])
}

/// `26 Nov 2026`
pub fn short_day(key: &str) -> String {
    let Some(days) = time::parse_date_key(key) else { return key.into() };
    let (y, m, d) = time::civil_from_days(days);
    format!("{d} {} {y}", time::short_month(m))
}

pub fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
