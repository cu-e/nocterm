use std::time::{SystemTime, UNIX_EPOCH};

use super::*;

const LARGEST_OFFSET: i32 = 14 * 3600;

#[test]
fn the_offset_is_a_real_time_zone() {
    let time = SystemClock::default().now();
    assert!(
        (-LARGEST_OFFSET..=LARGEST_OFFSET).contains(&time.utc_offset_seconds),
        "offset {}",
        time.utc_offset_seconds
    );
}

#[test]
fn the_time_follows_the_system_clock() {
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let time = SystemClock::default().now();
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    assert!((before..=after + 1).contains(&time.unix_seconds));
}

#[test]
fn the_local_time_is_of_the_day() {
    let (hour, minute) = SystemClock::default().now().local_hour_minute();
    assert!(hour < 24 && minute < 60);
}

#[test]
fn shared_clock_refreshes_local_zone_without_refreshing_every_read() {
    use std::cell::Cell;
    let clock = SystemClock::default();
    let now: Timestamp = "2024-03-10T07:01:00Z".parse().unwrap();
    let refreshes = Cell::new(0);
    let read = |timestamp, offset| {
        clock.read(timestamp, || {
            refreshes.set(refreshes.get() + 1);
            TimeZone::fixed(jiff::tz::offset(offset))
        })
    };
    assert_eq!(read(now, -5).utc_offset_seconds, -5 * 3600);
    assert_eq!(read(now, -4).utc_offset_seconds, -5 * 3600);
    assert_eq!(refreshes.get(), 1);
    let later = now + std::time::Duration::from_secs(1);
    assert_eq!(read(later, -4).utc_offset_seconds, -4 * 3600);
    // A backward clock step must also refresh.
    assert_eq!(read(now, -5).utc_offset_seconds, -5 * 3600);
    assert_eq!(refreshes.get(), 3);
}

#[test]
fn fractional_time_before_epoch_uses_containing_unix_second() {
    let clock = SystemClock::default();
    let now: Timestamp = "1969-12-31T23:59:59.999Z".parse().unwrap();
    let value = clock.read(now, || TimeZone::UTC);
    assert_eq!(value.unix_seconds, -1);
    assert_eq!(value.local_hour_minute_second(), (23, 59, 59));
}
