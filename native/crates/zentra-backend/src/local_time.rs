//! This computer's time zone, read from Windows for the moment asked about.

/// What to add to the UTC time `utc_ms` to get the wall clock here, daylight saving of that date
/// included. 0 if the system cannot say (and on other systems).
#[cfg(windows)]
pub fn offset_ms(utc_ms: i64) -> i64 {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
    /// 100 ns ticks from 1601 to 1970.
    const EPOCH: i64 = 116_444_736_000_000_000;
    let Some(ticks) = utc_ms.checked_mul(10_000).and_then(|t| t.checked_add(EPOCH)).filter(|t| *t >= 0) else { return 0 };
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut back = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    // SAFETY: every pointer is to a live value of its type; a null zone means the current one.
    let ok = unsafe {
        FileTimeToSystemTime(&file, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0
            && SystemTimeToFileTime(&local, &mut back) != 0
    };
    if !ok {
        return 0;
    }
    let back = (i64::from(back.dwHighDateTime) << 32) | i64::from(back.dwLowDateTime);
    // The system time drops what is under a millisecond; offsets are whole minutes.
    ((back - ticks) as f64 / 600_000_000.0).round() as i64 * 60_000
}

#[cfg(not(windows))]
pub fn offset_ms(_utc_ms: i64) -> i64 {
    0
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_whole_number_of_quarter_hours_within_a_day() {
        for t in [0, 1_767_225_600_000, 1_782_864_000_000] {
            let offset = super::offset_ms(t);
            assert!(offset.abs() <= 14 * 3_600_000 && offset % 900_000 == 0, "{offset}");
        }
    }
}
