//! How often the host samples observations and lets plugins draw.

use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

use gpui::WindowId;
use nocterm_plugin_api::LocalId;
use nocterm_plugin_api::{HostError, Observed};
use nocterm_plugin_model::PluginId;

use crate::caps::{MAX_RENDERS_PER_SECOND, OBSERVE_EVERY, OBSERVE_EVERY_FOCUSED};

type Sample = Result<Observed, HostError>;
const MAX_SAMPLES: usize = 4_096;

/// What was last read for a plugin in a window, and when.
#[derive(Default)]
struct Samples {
    cache: BTreeMap<(WindowId, PluginId, &'static str), (Instant, Sample)>,
}

/// Sampling cadence and the render budget.
#[derive(Default)]
pub(crate) struct Cadence {
    samples: Samples,
    renders: VecDeque<Instant>,
    waiting: VecDeque<((WindowId, PluginId, LocalId), Instant)>,
}

impl Cadence {
    /// Retrying contributions take turns across windows; a hidden/dropped caller cannot hold
    /// the queue after two seconds without a retry. The global render cap remains unchanged.
    pub(crate) fn admit_contribution(
        &mut self,
        call: &crate::Call,
        now: Instant,
    ) -> Result<(), u32> {
        let matches_call = |(window, plugin, local): &(WindowId, PluginId, LocalId)| {
            *window == call.window && plugin == &call.plugin && local == &call.local
        };
        self.waiting
            .retain(|(_, seen)| now.saturating_duration_since(*seen) < Duration::from_secs(2));
        let queued = self
            .waiting
            .iter_mut()
            .find(|(waiting, _)| matches_call(waiting));
        let queued = if let Some((_, seen)) = queued {
            *seen = now;
            true
        } else {
            false
        };
        let result = if self
            .waiting
            .front()
            .is_some_and(|(first, _)| !matches_call(first))
        {
            Err(100)
        } else {
            self.admit_render(now)
        };
        if result.is_ok() {
            if queued {
                self.waiting.pop_front();
            }
        } else if !queued && self.waiting.len() < MAX_SAMPLES {
            let key = (call.window, call.plugin.clone(), call.local.clone());
            self.waiting.push_back((key, now));
        }
        result
    }
    /// The last sample if it is younger than the cadence, else a fresh one from `read`.
    ///
    /// A plugin cannot ask faster than the cadence: the answer between two samples is the
    /// earlier one.
    pub(crate) fn sample(
        &mut self,
        key: (WindowId, &PluginId, &'static str),
        in_focus: bool,
        now: Instant,
        read: impl FnOnce() -> Sample,
    ) -> Sample {
        let every = if in_focus {
            OBSERVE_EVERY_FOCUSED
        } else {
            OBSERVE_EVERY
        };
        let key = (key.0, key.1.clone(), key.2);
        if let Some((at, sample)) = self.samples.cache.get(&key)
            && now.saturating_duration_since(*at) < every
        {
            return sample.clone();
        }
        let sample = read();
        if !self.samples.cache.contains_key(&key) && self.samples.cache.len() >= MAX_SAMPLES {
            let oldest = self
                .samples
                .cache
                .iter()
                .min_by_key(|(_, (at, _))| at)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                self.samples.cache.remove(&oldest);
            }
        }
        self.samples.cache.insert(key, (now, sample.clone()));
        sample
    }

    /// Counts one render, or says when the budget has room again.
    pub(crate) fn admit_render(&mut self, now: Instant) -> Result<(), u32> {
        let second = Duration::from_secs(1);
        while self
            .renders
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= second)
        {
            self.renders.pop_front();
        }
        if self.renders.len() >= MAX_RENDERS_PER_SECOND
            && let Some(oldest) = self.renders.front()
        {
            let wait = second.saturating_sub(now.saturating_duration_since(*oldest));
            return Err(u32::try_from(wait.as_millis()).unwrap_or(u32::MAX).max(1));
        }
        self.renders.push_back(now);
        Ok(())
    }

    pub(crate) fn forget(&mut self, plugin: &PluginId) {
        self.waiting.retain(|((_, owner, _), _)| owner != plugin);
        self.samples
            .cache
            .retain(|(_, owner, _), _| owner != plugin);
    }

    pub(crate) fn release_window(&mut self, window: WindowId) {
        self.waiting.retain(|((owner, _, _), _)| *owner != window);
        self.samples
            .cache
            .retain(|(owner, _, _), _| *owner != window);
    }
}

#[cfg(test)]
mod tests {
    use nocterm_plugin_api::capability::clock::ClockNow;

    use super::*;

    fn clock() -> Sample {
        Ok(Observed::Clock(ClockNow {
            unix_minutes: 1,
            utc_offset_seconds: 0,
        }))
    }

    #[test]
    fn a_sample_is_reused_until_the_cadence_has_passed() {
        let mut cadence = Cadence::default();
        let (window, plugin, now) = (
            WindowId::default(),
            PluginId::owned("user-a-b"),
            Instant::now(),
        );
        let mut reads = 0;
        let mut read = |cadence: &mut Cadence, at: Duration, in_focus: bool| {
            cadence.sample((window, &plugin, "clock.now"), in_focus, now + at, || {
                reads += 1;
                clock()
            })
        };
        read(&mut cadence, Duration::ZERO, false).unwrap();
        read(&mut cadence, Duration::from_millis(999), false).unwrap();
        read(&mut cadence, Duration::from_millis(1000), false).unwrap();
        read(&mut cadence, Duration::from_millis(1100), true).unwrap();
        read(&mut cadence, Duration::from_millis(1250), true).unwrap();
        assert_eq!(reads, 3);
    }

    #[test]
    fn a_refusal_is_sampled_at_the_same_cadence() {
        let mut cadence = Cadence::default();
        let (window, plugin, now) = (
            WindowId::default(),
            PluginId::owned("user-a-b"),
            Instant::now(),
        );
        let mut reads = 0;
        for _ in 0..5 {
            let sample = cadence.sample((window, &plugin, "monitor.usage"), false, now, || {
                reads += 1;
                Err(HostError::Unavailable)
            });
            assert_eq!(sample, Err(HostError::Unavailable));
        }
        assert_eq!(reads, 1);
    }

    #[test]
    fn renders_beyond_the_budget_wait_for_the_oldest_to_age_out() {
        let mut cadence = Cadence::default();
        let now = Instant::now();
        for _ in 0..MAX_RENDERS_PER_SECOND {
            assert_eq!(cadence.admit_render(now), Ok(()));
        }
        assert_eq!(
            cadence.admit_render(now + Duration::from_millis(400)),
            Err(600)
        );
        assert_eq!(cadence.admit_render(now + Duration::from_secs(1)), Ok(()));
    }
}
