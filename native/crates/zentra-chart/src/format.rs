use zentra_core::{PriceScale, PriceScaleMode, SymbolInfo};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const MS_PER_DAY: i64 = 86_400_000;
const MS_PER_HOUR: i64 = 3_600_000;
const MS_PER_MINUTE: i64 = 60_000;

/// Returns the fixed UTC offset in milliseconds for common trading timezone names.
pub fn timezone_offset_ms(tz: &str) -> i64 {
    match tz {
        "America/New_York" => -5 * MS_PER_HOUR,
        "Europe/London" | "UTC" => 0,
        "Europe/Berlin" => MS_PER_HOUR,
        "Asia/Ho_Chi_Minh" => 7 * MS_PER_HOUR,
        "Asia/Singapore" => 8 * MS_PER_HOUR,
        "Asia/Tokyo" => 9 * MS_PER_HOUR,
        _ => 0,
    }
}

/// `time_ms` as the wall clock of `zone` reads it, daylight saving included.
pub fn local_ms(time_ms: i64, zone: &str) -> i64 {
    time_ms + zentra_workspace::time::offset_ms(time_ms, zone)
}

/// A mark of the time axis: where it falls between the bars, and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeTick {
    pub index: f64,
    pub label: String,
    /// A day's, a month's or a year's start: it wins the room over the marks beside it.
    pub major: bool,
}

/// The place of the bars in time; outside them one bar follows the other every `span` ms.
pub struct BarTimes<F: Fn(usize) -> i64> {
    pub count: usize,
    pub span: i64,
    pub at: F,
}

impl<F: Fn(usize) -> i64> BarTimes<F> {
    fn time(&self, index: f64) -> i64 {
        let last = self.count - 1;
        if index <= 0.0 || last == 0 {
            return (self.at)(0) + (index * self.span as f64) as i64;
        }
        if index >= last as f64 {
            return (self.at)(last) + ((index - last as f64) * self.span as f64) as i64;
        }
        let i = index as usize;
        let from = (self.at)(i);
        from + (((self.at)(i + 1) - from) as f64 * index.fract()) as i64
    }

    fn index(&self, time: i64) -> f64 {
        let (last, span) = (self.count - 1, self.span.max(1) as f64);
        let (first_ms, last_ms) = ((self.at)(0), (self.at)(last));
        if time <= first_ms {
            return (time - first_ms) as f64 / span;
        }
        if time >= last_ms {
            return last as f64 + (time - last_ms) as f64 / span;
        }
        let (mut lo, mut hi) = (0, last);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if (self.at)(mid) <= time { lo = mid } else { hi = mid }
        }
        let (a, b) = ((self.at)(lo), (self.at)(hi));
        lo as f64 + if b > a { (time - a) as f64 / (b - a) as f64 } else { 0.0 }
    }
}

const MONTH: i64 = 30 * MS_PER_DAY;
const YEAR: i64 = 365 * MS_PER_DAY;
/// Milliseconds between marks, up to months, which follow the calendar.
const STEPS: [i64; 19] = [
    1_000,
    5_000,
    15_000,
    30_000,
    MS_PER_MINUTE,
    5 * MS_PER_MINUTE,
    15 * MS_PER_MINUTE,
    30 * MS_PER_MINUTE,
    MS_PER_HOUR,
    2 * MS_PER_HOUR,
    4 * MS_PER_HOUR,
    6 * MS_PER_HOUR,
    12 * MS_PER_HOUR,
    MS_PER_DAY,
    2 * MS_PER_DAY,
    7 * MS_PER_DAY,
    MONTH,
    3 * MONTH,
    YEAR,
];

/// About `target` marks between the bar positions `left` and `right`, on round times of `zone`.
/// The empty past before the first bar gets none.
pub fn time_ticks<F: Fn(usize) -> i64>(bars: &BarTimes<F>, left: f64, right: f64, target: usize, zone: &str) -> Vec<TimeTick> {
    if bars.count == 0 || right <= left {
        return Vec::new();
    }
    let (from, to) = (bars.time(left), bars.time(right));
    let across = to - from;
    if across <= 0 {
        return Vec::new();
    }
    // A day or more to the bar: its date is the same everywhere.
    let offset = if bars.span >= MS_PER_DAY { 0 } else { zentra_workspace::time::offset_ms(from + across / 2, zone) };
    let target = target.max(1) as i64;
    let step = STEPS.into_iter().find(|&s| s >= across / target).unwrap_or(YEAR);
    let (start, end) = (from.max((bars.at)(0)) + offset, to + offset);
    let tick = |local: i64, label: String, major: bool| TimeTick { index: bars.index(local - offset), label, major };
    let mut out = Vec::new();
    if step >= MONTH {
        let every = match step {
            YEAR => 12 * year_step(across, target),
            MONTH => 1,
            _ => 3,
        };
        let d = utc_from_epoch_ms(start);
        let first = i64::from(d.year) * 12 + i64::from(d.month) - 1;
        let first = if month_start(first) < start { first + 1 } else { first };
        let mut at = (first + every - 1).div_euclid(every) * every;
        while month_start(at) <= end {
            let label = if every >= 12 { at.div_euclid(12).to_string() } else { MONTHS[at.rem_euclid(12) as usize].to_owned() };
            out.push(tick(month_start(at), label, true));
            at += every;
        }
        return out;
    }
    let mut local = (start + step - 1).div_euclid(step) * step;
    while local <= end {
        let d = utc_from_epoch_ms(local);
        let month = MONTHS[d.month as usize - 1];
        let (label, major) = if step >= MS_PER_DAY {
            if d.day == 1 { (month.to_owned(), true) } else { (format!("{month} {}", d.day), false) }
        } else if d.hour == 0 && d.minute == 0 {
            (format!("{month} {}", d.day), true)
        } else {
            (format!("{:02}:{:02}", d.hour, d.minute), false)
        };
        out.push(tick(local, label, major));
        local += step;
    }
    out
}

/// Years between marks: 1, 2, 5, 10, 20, 50…
fn year_step(across: i64, target: i64) -> i64 {
    let need = across as f64 / (2 * target * YEAR) as f64;
    if need <= 1.0 {
        return 1;
    }
    let ten = 10f64.powf(need.log10().floor());
    let by = need / ten;
    (if by <= 1.0 { 1.0 } else if by <= 2.0 { 2.0 } else if by <= 5.0 { 5.0 } else { 10.0 } * ten) as i64
}

/// The first of a month counted from year 0 (`year * 12 + month`), in epoch ms.
fn month_start(month: i64) -> i64 {
    let (y, m) = (month.div_euclid(12), month.rem_euclid(12) + 1);
    // Days from civil: years start in March.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5;
    (era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468) * MS_PER_DAY
}

/// Civil UTC calendar components derived from Unix epoch milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CivilDateTime {
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
}

/// Howard Hinnant's `civil_from_days` algorithm (UTC, zero allocations, zero external crates).
fn utc_from_epoch_ms(time_ms: i64) -> CivilDateTime {
    let days = time_ms.div_euclid(MS_PER_DAY);
    let rem_ms = time_ms.rem_euclid(MS_PER_DAY);

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    let year = (y + i64::from(month <= 2)) as i32;

    let hour = (rem_ms / MS_PER_HOUR) as u32;
    let minute = ((rem_ms % MS_PER_HOUR) / MS_PER_MINUTE) as u32;

    CivilDateTime {
        year,
        month,
        day,
        hour,
        minute,
    }
}

/// Formats a UTC epoch-ms timestamp for bottom time-axis tick labels based on visible `span_ms`.
pub fn format_axis_time(time_ms: i64, span_ms: i64) -> String {
    let dt = utc_from_epoch_ms(time_ms);
    let month_name = MONTHS
        .get(dt.month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("Jan");

    if span_ms <= 2 * MS_PER_DAY {
        format!("{:02}:{:02}", dt.hour, dt.minute)
    } else if span_ms <= 120 * MS_PER_DAY {
        format!("{:02} {month_name}", dt.day)
    } else {
        let yy = dt.year.rem_euclid(100);
        format!("{month_name} {yy:02}")
    }
}

/// Formats a UTC epoch-ms timestamp for the crosshair time badge.
pub fn format_crosshair_time(time_ms: i64) -> String {
    let dt = utc_from_epoch_ms(time_ms);
    let month_name = MONTHS
        .get(dt.month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("Jan");
    let yy = dt.year.rem_euclid(100);
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let weekday = DAYS[(time_ms.div_euclid(MS_PER_DAY) + 4).rem_euclid(7) as usize];
    format!(
        "{weekday} {:02} {month_name} '{yy:02} {:02}:{:02}",
        dt.day, dt.hour, dt.minute
    )
}

/// Formats a price honoring `PriceScaleMode::Percentage` and `PriceScaleMode::Indexed` on the main pane.
pub fn format_scale_price(
    price: f64,
    is_main_pane: bool,
    scale: &PriceScale,
    symbol: &SymbolInfo,
) -> String {
    if !price.is_finite() {
        return "—".to_string();
    }
    if is_main_pane {
        let base = if scale.base_value.abs() > 1e-12 {
            scale.base_value
        } else {
            1.0
        };
        match scale.mode {
            PriceScaleMode::Percentage => {
                let pct = ((price - base) / base) * 100.0;
                format!("{pct:+.2}%")
            }
            PriceScaleMode::Indexed => {
                let idx = (price / base) * 100.0;
                format!("{idx:.2}")
            }
            _ => on_axis(price, scale, symbol),
        }
    } else {
        on_axis(price, scale, symbol)
    }
}

/// With the symbol's decimals, in every pane; never as a bare integer.
fn on_axis(price: f64, scale: &PriceScale, symbol: &SymbolInfo) -> String {
    let digits = match price.abs() {
        _ if !scale.is_wide() && symbol.price_precision > 0 => symbol.price_precision as usize,
        a if !scale.is_wide() || a >= 1.0 => 2,
        a if a >= 0.01 => 4,
        _ => 6,
    };
    format!("{price:.digits$}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unix_epoch_and_known_dates() {
        // 1970-01-01 00:00 UTC
        assert_eq!(format_axis_time(0, MS_PER_DAY), "00:00");
        assert_eq!(format_axis_time(0, 10 * MS_PER_DAY), "01 Jan");
        assert_eq!(format_axis_time(0, 365 * MS_PER_DAY), "Jan 70");
        assert_eq!(format_crosshair_time(0), "Thu 01 Jan '70 00:00");

        // 2024-02-29 14:30 UTC (leap day)
        let leap_day_ms = 1_709_217_000_000_i64;
        assert_eq!(format_axis_time(leap_day_ms, MS_PER_HOUR * 6), "14:30");
        assert_eq!(format_axis_time(leap_day_ms, 30 * MS_PER_DAY), "29 Feb");
        assert_eq!(format_axis_time(leap_day_ms, 400 * MS_PER_DAY), "Feb 24");
        assert_eq!(format_crosshair_time(leap_day_ms), "Thu 29 Feb '24 14:30");
    }

    #[test]
    fn formats_pane_prices() {
        let sym = SymbolInfo {
            ticker: "EURUSD".to_string(),
            description: None,
            exchange: None,
            price_precision: 5,
            tick_size: 0.00001,
        };
        let mut scale = PriceScale::default();
        scale.fit(0.0, 100.0);
        // A study's pane keeps the symbol's digits, as the prices do.
        assert_eq!(format_scale_price(1.08425, true, &scale, &sym), "1.08425");
        assert_eq!(format_scale_price(50.0, false, &scale, &sym), "50.00000");
        assert_eq!(format_scale_price(f64::NAN, false, &scale, &sym), "—");
    }
}
