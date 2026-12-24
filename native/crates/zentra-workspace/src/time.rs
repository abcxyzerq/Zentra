//! Wall-clock time in the zones the app offers, daylight saving computed, and the trading
//! sessions replay can jump to. Times are UTC epoch milliseconds.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dst {
    None,
    Us,
    Eu,
}

/// (name, standard offset in minutes, daylight-saving rule)
pub const ZONES: [(&str, i64, Dst); 16] = [
    ("Etc/UTC", 0, Dst::None),
    ("America/New_York", -300, Dst::Us),
    ("America/Chicago", -360, Dst::Us),
    ("America/Los_Angeles", -480, Dst::Us),
    ("Europe/London", 0, Dst::Eu),
    ("Europe/Berlin", 60, Dst::Eu),
    ("Europe/Paris", 60, Dst::Eu),
    ("Africa/Johannesburg", 120, Dst::None),
    ("Europe/Moscow", 180, Dst::None),
    ("Asia/Dubai", 240, Dst::None),
    ("Asia/Kolkata", 330, Dst::None),
    ("Asia/Ho_Chi_Minh", 420, Dst::None),
    ("Asia/Bangkok", 420, Dst::None),
    ("Asia/Shanghai", 480, Dst::None),
    ("Asia/Singapore", 480, Dst::None),
    ("Asia/Tokyo", 540, Dst::None),
];

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;

/// Days since 1970-01-01 of a date in the proleptic Gregorian calendar.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

/// 0 is Sunday.
fn weekday(days: i64) -> i64 {
    (days + 4).rem_euclid(7)
}

/// What to add to `t` for the wall clock of `zone`.
pub fn offset_ms(t: i64, zone: &str) -> i64 {
    // An unknown zone reads as UTC.
    let Some(&(_, std, dst)) = ZONES.iter().find(|z| z.0 == zone) else { return 0 };
    let std = std * 60_000;
    let (y, _, _) = civil_from_days(t.div_euclid(DAY));
    let sunday_from = |m: i64, d: i64| {
        let first = days_from_civil(y, m, d);
        first + (7 - weekday(first)) % 7
    };
    let summer = match dst {
        Dst::None => false,
        // 2:00 local on the second Sunday of March to 2:00 daylight time on the first of November.
        Dst::Us => {
            let start = sunday_from(3, 8) * DAY + 2 * HOUR - std;
            let end = sunday_from(11, 1) * DAY + HOUR - std;
            t >= start && t < end
        }
        // 01:00 UTC on the last Sundays of March and October.
        Dst::Eu => t >= sunday_from(3, 25) * DAY + HOUR && t < sunday_from(10, 25) * DAY + HOUR,
    };
    std + if summer { HOUR } else { 0 }
}

/// Epoch ms of a wall-clock time in `zone` (`m` from 1).
pub fn zoned_time(y: i64, m: i64, d: i64, h: i64, min: i64, zone: &str) -> i64 {
    let wall = days_from_civil(y, m, d) * DAY + h * HOUR + min * 60_000;
    let mut t = wall;
    // Two passes settle the offset on either side of a daylight-saving change.
    for _ in 0..2 {
        t = wall - offset_ms(t, zone);
    }
    t
}

/// The first day at `hour`:00 in `zone` after `after`: a given weekday, or any Monday to Friday.
fn next_local(after: i64, zone: &str, hour: i64, only: Option<i64>) -> i64 {
    let start = (after.saturating_add(offset_ms(after, zone))).div_euclid(DAY);
    for days in start..start + 15 {
        let (y, m, d) = civil_from_days(days);
        let t = zoned_time(y, m, d, hour, 0, zone);
        let wd = weekday(days);
        if t > after && only.map_or(wd != 0 && wd != 6, |o| wd == o) {
            return t;
        }
    }
    after.saturating_add(DAY)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    Asia,
    London,
    NewYork,
}

/// When `session` next opens (Tokyo 09:00, London 08:00, New York 08:00 on weekdays); with none
/// given, whichever opens first.
pub fn next_session_open(after: i64, session: Option<Session>) -> i64 {
    let open = |s| match s {
        Session::Asia => next_local(after, "Asia/Tokyo", 9, None),
        Session::London => next_local(after, "Europe/London", 8, None),
        Session::NewYork => next_local(after, "America/New_York", 8, None),
    };
    match session {
        Some(s) => open(s),
        None => open(Session::Asia).min(open(Session::London)).min(open(Session::NewYork)),
    }
}

pub fn next_day(after: i64, zone: &str) -> i64 {
    next_local(after, zone, 0, None)
}

pub fn next_week(after: i64, zone: &str) -> i64 {
    next_local(after, zone, 0, Some(1))
}

/// `YYYY-MM-DDTHH:mm` of `time` in `zone`.
pub fn to_local_input(time: i64, zone: &str) -> String {
    let local = time.saturating_add(offset_ms(time, zone));
    let (y, m, d) = civil_from_days(local.div_euclid(DAY));
    let min = local.rem_euclid(DAY) / 60_000;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}", min / 60, min % 60)
}

/// The time `YYYY-MM-DDTHH:mm` names in `zone`; `None` when it names none.
pub fn from_local_input(value: &str, zone: &str) -> Option<i64> {
    let b = value.as_bytes();
    if b.len() < 16 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| -> Option<i64> {
        let s = value.get(r)?;
        s.bytes().all(|c| c.is_ascii_digit()).then(|| s.parse().ok())?
    };
    Some(zoned_time(n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, zone))
}
