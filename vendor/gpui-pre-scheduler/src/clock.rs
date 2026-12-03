// Modified by Nocterm: UTC wall-clock timestamps use Jiff.
use jiff::Timestamp;
use parking_lot::Mutex;
use std::time::Duration;

pub use web_time::Instant;

pub trait Clock {
    fn utc_now(&self) -> Timestamp;
    fn now(&self) -> Instant;
}

pub struct TestClock(Mutex<TestClockState>);

struct TestClockState {
    now: Instant,
    utc_now: Timestamp,
}

impl TestClock {
    pub fn new() -> Self {
        const START_TIME: &str = "2025-07-01T23:59:58-00:00";
        let utc_now = START_TIME.parse().unwrap();
        Self(Mutex::new(TestClockState {
            now: Instant::now(),
            utc_now,
        }))
    }

    pub fn set_utc_now(&self, now: Timestamp) {
        let mut state = self.0.lock();
        state.utc_now = now;
    }

    pub fn advance(&self, duration: Duration) {
        let mut state = self.0.lock();
        state.now += duration;
        state.utc_now += duration;
    }
}

impl Clock for TestClock {
    fn utc_now(&self) -> Timestamp {
        self.0.lock().utc_now
    }

    fn now(&self) -> Instant {
        self.0.lock().now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clock_advances_wall_and_monotonic_time_together() {
        let clock = TestClock::new();
        let start = clock.now();
        clock.advance(Duration::from_secs(3));
        assert_eq!(clock.now() - start, Duration::from_secs(3));
        assert_eq!(clock.utc_now(), "2025-07-02T00:00:01Z".parse().unwrap());
        let replacement = "2024-02-29T23:59:59Z".parse().unwrap();
        clock.set_utc_now(replacement);
        assert_eq!(clock.utc_now(), replacement);
        assert_eq!(clock.now() - start, Duration::from_secs(3));
    }
}
