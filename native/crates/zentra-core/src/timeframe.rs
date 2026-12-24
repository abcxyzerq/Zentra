/// Normalizes arbitrary timeframe strings (MT5, short, or numeric) into canonical form.
///
/// Examples:
/// - `"M1"`, `"1m"`, `"1"` -> `"1"`
/// - `"H1"`, `"1h"`, `"60"` -> `"60"`
/// - `"H4"`, `"4h"`, `"240"` -> `"240"`
/// - `"D1"`, `"1D"`, `"D"` -> `"D"`
/// - `"W1"`, `"1W"`, `"W"` -> `"W"`
/// - `"MN1"`, `"1M"`, `"M"` -> `"M"`
pub fn normalize_timeframe(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "60".to_string();
    }

    // Handle case-sensitive month vs minute before uppercasing.
    if trimmed == "M" || trimmed == "1M" || trimmed.eq_ignore_ascii_case("MN1") || trimmed.eq_ignore_ascii_case("MN") {
        return "M".to_string();
    }

    let upper = trimmed.to_ascii_uppercase();
    match upper.as_str() {
        "M1" | "1M" | "1" => {
            if trimmed == "1M" {
                "M".to_string()
            } else {
                "1".to_string()
            }
        }
        "M2" | "2" => "2".to_string(),
        "M3" | "3" => "3".to_string(),
        "M5" | "5" => "5".to_string(),
        "M10" | "10" => "10".to_string(),
        "M15" | "15" => "15".to_string(),
        "M20" | "20" => "20".to_string(),
        "M30" | "30" => "30".to_string(),
        "M45" | "45" => "45".to_string(),
        "H1" | "1H" | "60" => "60".to_string(),
        "H2" | "2H" | "120" => "120".to_string(),
        "H3" | "3H" | "180" => "180".to_string(),
        "H4" | "4H" | "240" => "240".to_string(),
        "H6" | "6H" | "360" => "360".to_string(),
        "H8" | "8H" | "480" => "480".to_string(),
        "H12" | "12H" | "720" => "720".to_string(),
        "D" | "D1" | "1D" => "D".to_string(),
        "W" | "W1" | "1W" => "W".to_string(),
        _ => {
            // Check lowercase-style suffixes like "5m", "15m", "4h".
            if let Some(num) = trimmed.strip_suffix('m')
                && let Ok(n) = num.parse::<u32>()
                && n > 0
            {
                return n.to_string();
            }
            if let Some(num) = upper.strip_suffix('H')
                && let Ok(n) = num.parse::<u32>()
                && n > 0
            {
                return (n * 60).to_string();
            }
            if let Some(num) = upper.strip_prefix('M')
                && let Ok(n) = num.parse::<u32>()
                && n > 0
            {
                return n.to_string();
            }
            if let Some(num) = upper.strip_prefix('H')
                && let Ok(n) = num.parse::<u32>()
                && n > 0
            {
                return (n * 60).to_string();
            }
            if let Ok(n) = upper.parse::<u32>()
                && n > 0
            {
                return n.to_string();
            }
            upper
        }
    }
}

/// Converts a timeframe string to its approximate duration in milliseconds.
pub fn timeframe_to_ms(tf: &str) -> i64 {
    const MIN_MS: i64 = 60_000;
    const DAY_MS: i64 = 86_400_000;
    match normalize_timeframe(tf).as_str() {
        "D" => DAY_MS,
        // Seconds bars, built by the terminal helper from its ticks.
        "15S" => 15_000,
        "30S" => 30_000,
        "W" => 7 * DAY_MS,
        "M" => 30 * DAY_MS,
        other => other
            .parse::<i64>()
            .ok()
            .filter(|&n| n > 0)
            .map(|n| n * MIN_MS)
            .unwrap_or(60 * MIN_MS),
    }
}

/// Formats a timeframe into a compact UI label (`"1m"`, `"1h"`, `"4h"`, `"1D"`, `"1W"`, `"1M"`).
pub fn format_timeframe_label(tf: &str) -> String {
    match normalize_timeframe(tf).as_str() {
        "D" => "1D".to_string(),
        "15S" => "15s".to_string(),
        "30S" => "30s".to_string(),
        "W" => "1W".to_string(),
        "M" => "1M".to_string(),
        other => {
            if let Ok(mins) = other.parse::<u32>() {
                if let Some((n, unit)) = [(525_600, "Y"), (43_200, "M"), (10_080, "W"), (1440, "D")].iter().find(|(n, _)| mins >= *n && mins.is_multiple_of(*n)) {
                    format!("{}{unit}", mins / n)
                } else if mins >= 60 && mins.is_multiple_of(60) {
                    format!("{}h", mins / 60)
                } else {
                    format!("{mins}m")
                }
            } else {
                other.to_string()
            }
        }
    }
}

/// Converts a timeframe string into its exact MT5 Expert Advisor key (`"1"`, `"5"`, `"15"`, `"60"`, `"240"`, `"D"`, `"W"`, `"M"`).
pub fn to_mt5_timeframe(tf: &str) -> String {
    normalize_timeframe(tf)
}
