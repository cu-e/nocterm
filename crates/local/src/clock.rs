//! The local wall clock, read from the operating system.

use std::sync::Mutex;

use jiff::{Timestamp, tz::TimeZone};
use nocterm_core::clock::{WallClock, WallTime};

/// Reads the system time and the local time zone, so the zone is the one in effect at that
/// instant (daylight saving included). A zone the system cannot report is UTC.
#[derive(Debug, Default)]
pub struct SystemClock {
    zone: Mutex<Option<(i64, TimeZone)>>,
}

impl SystemClock {
    // Jiff's system timezone cache otherwise expires after five minutes. Keep one
    // observation per wall-clock second, including fallback UTC, for all consumers
    // of this adapter. A clock step also changes the key; no work runs when idle.
    fn read(&self, now: Timestamp, load_zone: impl FnOnce() -> TimeZone) -> WallTime {
        // Unix seconds label the containing second, including before the epoch.
        let seconds = now.as_second() - i64::from(now.subsec_nanosecond() < 0);
        let mut cached = self.zone.lock().unwrap_or_else(|e| e.into_inner());
        if cached.as_ref().is_some_and(|(last, _)| *last != seconds) {
            *cached = None;
        }
        let (_, zone) = cached.get_or_insert_with(|| (seconds, load_zone()));
        WallTime {
            unix_seconds: seconds,
            utc_offset_seconds: zone.to_offset(now).seconds(),
        }
    }
}

impl WallClock for SystemClock {
    fn now(&self) -> WallTime {
        self.read(Timestamp::now(), || {
            jiff::tz::reset_system_time_zone_cache();
            TimeZone::system()
        })
    }
}

#[cfg(test)]
mod tests;
