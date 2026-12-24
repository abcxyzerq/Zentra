//! Port of the volume-profile tests of desktop-chart-trading.test.ts.
mod common;
use common::*;
use serde_json::{json, Value};
use std::sync::Arc;
use zentra_indicators::volume_profile::{profile_periods, settings, ProfilePeriod};
use zentra_indicators::*;

/// New York time in January 2026.
fn ny(d: i64, h: i64) -> i64 {
    utc(2026, 1, d, h + 5, 0)
}
fn hourly(from: i64, to: i64, price: impl Fn(usize) -> f64) -> Vec<Ohlcv> {
    let n = ((to - from) / HOUR) as usize;
    (0..n).map(|i| bar(from + i as i64 * HOUR, price(i), price(i) + 1.0, price(i) - 1.0, price(i))).collect()
}
fn periods(bars: &[Ohlcv], inputs: Value, tf: &str) -> Vec<ProfilePeriod> {
    profile_periods(bars, &settings(&inputs_from_json(&inputs), tf))
}

#[test]
fn splits_days_at_18_new_york_and_keeps_only_the_last_few() {
    let bars = hourly(ny(12, 12), ny(15, 12), |_| 100.0);
    let p = periods(&bars, json!({ "period": "Day", "max_periods": 2 }), "60");
    assert_eq!(p.iter().map(|x| x.start).collect::<Vec<_>>(), [ny(13, 18), ny(14, 18)]);
    assert_eq!(p[1].end, ny(15, 18));
    assert_eq!((bars[p[0].i0].time_ms, bars[p[0].i1].time_ms), (ny(13, 18), ny(14, 17)));
}

#[test]
fn gives_each_session_its_own_profile() {
    let bars = hourly(ny(13, 18), ny(14, 18), |_| 100.0);
    let p = periods(&bars, json!({ "period": "Session", "max_periods": 10 }), "60");
    assert_eq!(p.iter().map(|x| (x.start, x.i1 - x.i0 + 1)).collect::<Vec<_>>(), [(ny(13, 18), 9), (ny(14, 3), 5), (ny(14, 8), 9)]);
}

#[test]
fn starts_a_week_on_sunday_and_draws_nothing_over_its_limit() {
    let bars = hourly(ny(16, 12), ny(19, 12), |_| 100.0);
    assert_eq!(periods(&bars, json!({ "period": "Week" }), "60").iter().map(|x| x.start).collect::<Vec<_>>(), [ny(11, 18), ny(18, 18)]);
    assert!(periods(&bars, json!({}), "240").is_empty());
}

#[test]
fn rebuilds_only_the_forming_profile_on_a_tick() {
    let bars = hourly(ny(13, 18), ny(15, 6), |i| if i < 24 { 100.0 } else { 200.0 });
    let mut c = Chart::new("desktop.session-volume-profile", bars, "60", json!({ "period": "Day" }));
    let first = c.update().profiles.unwrap();
    assert_eq!(first.profiles.len(), 2);
    assert_eq!((first.profiles[0].profile.min, first.profiles[1].profile.min), (99.0, 199.0));
    c.bars.last_mut().unwrap().high = 250.0;
    let next = c.update().profiles.unwrap();
    assert!(Arc::ptr_eq(&next.profiles[0].profile, &first.profiles[0].profile));
    let p = &next.profiles[1].profile;
    assert!((p.row_height * p.rows.len() as f64 - 51.0).abs() < 1e-6);
}

#[test]
fn spreads_volume_and_finds_the_point_of_control_and_value_area() {
    let mut bars = vec![bar(0, 0.0, 4.0, 0.0, 4.0), bar(1, 2.0, 2.0, 1.0, 1.0)];
    bars[1].volume = 10.0;
    let p = zentra_indicators::volume_profile::build_profile(&bars, 4, 0.7).unwrap();
    assert_eq!(p.rows.iter().map(|r| (r.up, r.down)).collect::<Vec<_>>(), [(0.25, 0.0), (0.25, 10.0), (0.25, 0.0), (0.25, 0.0)]);
    assert_eq!((p.poc, p.va_from, p.va_to, p.max_total), (1, 1, 1, 10.25));
}
