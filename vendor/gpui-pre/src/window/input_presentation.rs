use std::{collections::VecDeque, time::Duration};

use scheduler::Instant;

use crate::PlatformInput;

/// Detects sustained input for the variable-refresh-rate presentation policy.
#[derive(Default)]
pub(crate) struct InputRateTracker {
    recent: VecDeque<Instant>,
    sustain_until: Option<Instant>,
}

impl InputRateTracker {
    const EVENTS: usize = 6;
    const WINDOW: Duration = Duration::from_millis(100);
    const SUSTAIN: Duration = Duration::from_secs(1);

    pub(crate) fn record_input(&mut self, input: &PlatformInput) {
        self.record_at(input, Instant::now);
    }

    fn record_at(&mut self, input: &PlatformInput, now: impl FnOnce() -> Instant) {
        // A shortcut can produce a key press and separate modifier-state
        // notifications. Dispatch handles redraws for all of them, while the
        // presentation rate should count only the press.
        if matches!(
            input,
            PlatformInput::KeyUp(_) | PlatformInput::ModifiersChanged(_)
        ) {
            return;
        }
        let now = now();
        if self.recent.len() == Self::EVENTS {
            self.recent.pop_front();
        }
        self.recent.push_back(now);
        if self.recent.len() == Self::EVENTS && now - self.recent[0] <= Self::WINDOW {
            self.sustain_until = Some(now + Self::SUSTAIN);
        }
    }

    pub(crate) fn is_high_rate(&self) -> bool {
        self.is_high_rate_at(Instant::now)
    }

    fn is_high_rate_at(&self, now: impl FnOnce() -> Instant) -> bool {
        self.sustain_until.is_some_and(|until| now() < until)
    }
}

/// Controls the optional presentation tail used to keep a hardware display awake.
#[derive(Clone, Copy)]
pub(crate) struct InputPresentationPolicy {
    windows_software_renderer: bool,
}

impl InputPresentationPolicy {
    pub(crate) fn new(is_windows: bool, software_emulated: Option<bool>) -> Self {
        Self {
            // Unknown adapters retain upstream behavior.
            windows_software_renderer: is_windows && software_emulated == Some(true),
        }
    }

    pub(crate) fn keep_presenting(self, high_rate_input: bool) -> bool {
        high_rate_input && !self.windows_software_renderer
    }

    pub(crate) fn needs_present(
        self,
        required: bool,
        explicit: bool,
        high_rate_input: impl FnOnce() -> bool,
    ) -> bool {
        required || explicit || (!self.windows_software_renderer && high_rate_input())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, ModifiersChangedEvent, ScrollWheelEvent,
    };

    #[test]
    fn releases_do_not_turn_typing_into_a_high_rate_input_burst() {
        let mut tracker = InputRateTracker::default();
        let start = Instant::now();
        let keystroke = Keystroke::parse("a").unwrap();
        let press = PlatformInput::KeyDown(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        let release = PlatformInput::KeyUp(KeyUpEvent { keystroke });
        for index in 0..14 {
            tracker.record_at(&press, || start + Duration::from_millis(index * 28));
            tracker.record_at(&release, || panic!("releases skip the rate tracker"));
        }
        assert!(!tracker.is_high_rate_at(|| start + Duration::from_millis(400)));

        for index in 0..6 {
            let now = start + Duration::from_millis(400 + index * 10);
            tracker.record_at(&press, || now);
        }
        assert!(tracker.is_high_rate_at(|| start + Duration::from_millis(1449)));
        assert!(!tracker.is_high_rate_at(|| start + Duration::from_millis(1450)));
    }

    #[test]
    fn shortcut_modifier_notifications_do_not_sustain_unchanged_presentations() {
        let mut tracker = InputRateTracker::default();
        let start = Instant::now();
        let key = |stroke| {
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: Keystroke::parse(stroke).unwrap(),
                is_held: false,
                prefer_character_input: false,
            })
        };
        let end = key("end");
        let select_all = key("ctrl-a");
        let control_down = PlatformInput::ModifiersChanged(ModifiersChangedEvent {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::default()
            },
            ..ModifiersChangedEvent::default()
        });
        let control_up = PlatformInput::ModifiersChanged(ModifiersChangedEvent::default());
        let policy = InputPresentationPolicy::new(false, None);

        for pair in 0..8 {
            let time = start + Duration::from_millis(pair * 90);
            for (event, offset) in [
                (&end, 0),
                (&control_down, 44),
                (&select_all, 45),
                (&control_up, 46),
            ] {
                let now = time + Duration::from_millis(offset);
                tracker.record_at(event, || now);
                assert!(!policy.needs_present(false, false, || tracker.is_high_rate_at(|| now)));
            }
        }

        let resumed = start + Duration::from_secs(2);
        for index in 0..6 {
            tracker.record_at(&select_all, || resumed + Duration::from_millis(index * 10));
        }
        assert!(policy.needs_present(false, false, || {
            tracker.is_high_rate_at(|| resumed + Duration::from_millis(50))
        }));
    }

    #[test]
    fn dense_wheel_input_sustains_presentation_until_its_burst_expires() {
        let mut tracker = InputRateTracker::default();
        let start = Instant::now();
        let scroll = PlatformInput::ScrollWheel(ScrollWheelEvent::default());
        for index in 0..6 {
            tracker.record_at(&scroll, || start + Duration::from_millis(index * 28));
        }
        assert!(!tracker.is_high_rate_at(|| start + Duration::from_millis(200)));
        for index in 0..200 {
            tracker.record_at(&scroll, || start + Duration::from_millis(200 + index * 3));
        }
        assert!(tracker.is_high_rate_at(|| start + Duration::from_millis(1796)));
        assert!(!tracker.is_high_rate_at(|| start + Duration::from_millis(1797)));
    }

    #[test]
    fn unchanged_software_scene_does_not_sustain_input_presentation() {
        let policy = InputPresentationPolicy::new(true, Some(true));
        assert!(!policy.keep_presenting(true));
        assert!(!policy.needs_present(false, false, || true));
    }

    #[test]
    fn hardware_unknown_and_other_platforms_keep_upstream_input_behavior() {
        for (is_windows, software_emulated) in [
            (true, Some(false)),
            (true, None),
            (false, Some(true)),
            (false, Some(false)),
            (false, None),
        ] {
            let policy = InputPresentationPolicy::new(is_windows, software_emulated);
            assert!(policy.keep_presenting(true));
            assert!(policy.needs_present(false, false, || true));
            assert!(!policy.keep_presenting(false));
            assert!(!policy.needs_present(false, false, || false));
        }
    }

    #[test]
    fn required_and_explicit_presentation_survive_software_policy() {
        for software_emulated in [Some(true), Some(false), None] {
            let policy = InputPresentationPolicy::new(true, software_emulated);
            for (required, explicit) in [(true, false), (false, true), (true, true)] {
                assert!(policy.needs_present(required, explicit, || {
                    panic!("explicit requests must not query the input tracker")
                }));
            }
        }
    }

    #[test]
    fn recovery_can_change_the_cached_renderer_classification() {
        let mut policy = InputPresentationPolicy::new(true, Some(false));
        assert!(policy.keep_presenting(true));
        policy = InputPresentationPolicy::new(true, Some(true));
        assert!(!policy.keep_presenting(true));
        policy = InputPresentationPolicy::new(true, None);
        assert!(policy.keep_presenting(true));
        policy = InputPresentationPolicy::new(true, Some(false));
        assert!(policy.keep_presenting(true));
    }
}
