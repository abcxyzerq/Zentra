//! Calendar arithmetic without a time library.

/// The local offset from UTC, in ms east, at a given UTC time. The app supplies the computer's.
pub type Zone = fn(i64) -> i64;

pub const DAY: i64 = 86_400_000;
pub const HOUR: i64 = 3_600_000;

pub fn utc(_: i64) -> i64 {
    0
}

/// Days since 1970-01-01 of a calendar date. `month` is 1..=12; `day` may overflow the month.
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// (year, month 1..=12, day) of a day number.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// 0 = Monday … 6 = Sunday.
pub fn weekday(days: i64) -> i64 {
    (days + 3).rem_euclid(7)
}

fn local_ms(time: i64, zone: Zone) -> i64 {
    time.saturating_add(zone(time))
}

/// The local day number of a time.
pub fn local_day(time: i64, zone: Zone) -> i64 {
    local_ms(time, zone).div_euclid(DAY)
}

/// (hour, minute) of the local clock.
pub fn local_clock(time: i64, zone: Zone) -> (i64, i64) {
    let of_day = local_ms(time, zone).rem_euclid(DAY);
    (of_day / HOUR, of_day % HOUR / 60_000)
}

/// `YYYY-MM-DD` of a day number.
pub fn date_key(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y}-{m:02}-{d:02}")
}

/// The day number of a `YYYY-MM-DD` key.
pub fn parse_date_key(key: &str) -> Option<i64> {
    let mut parts = key.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    ((1..=12).contains(&m) && (1..=31).contains(&d) && parts.next().is_none()).then(|| days_from_civil(y, m, d))
}

/// Epoch ms of an ISO 8601 time: `YYYY-MM-DDTHH:MM[:SS[.fff]]` with `Z` or `±HH:MM`; none means UTC.
pub fn parse_iso(text: &str) -> Option<i64> {
    let (date, rest) = text.split_once(['T', ' ']).unwrap_or((text, ""));
    let mut ms = parse_date_key(date)?.checked_mul(DAY)?;
    let rest = rest.trim_end_matches('Z');
    let (clock, offset) = match rest.find(['+', '-']) {
        Some(i) => rest.split_at(i),
        None => (rest, ""),
    };
    if !clock.is_empty() {
        let mut parts = clock.split(':');
        let h: i64 = parts.next()?.parse().ok()?;
        let m: i64 = parts.next()?.parse().ok()?;
        let s: f64 = parts.next().map_or(Some(0.0), |s| s.parse().ok())?;
        ms += h * HOUR + m * 60_000 + (s * 1000.0).floor() as i64;
    }
    if !offset.is_empty() {
        let digits = offset[1..].replace(':', "");
        let n: i64 = digits.parse().ok()?;
        let shift = (n / 100) * HOUR + (n % 100) * 60_000;
        ms += if offset.starts_with('-') { shift } else { -shift };
    }
    Some(ms)
}

pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// The short month name as British English writes it.
pub fn short_month(month: i64) -> &'static str {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"][(month - 1).rem_euclid(12) as usize]
}
