use std::thread;
use std::time::Duration;

const MIN_PAUSE_MILLIS: u64 = 20;
const MAX_PAUSE_MILLIS: u64 = 40;
const PAUSE_RANGE: u64 = MAX_PAUSE_MILLIS - MIN_PAUSE_MILLIS + 1;
const INITIAL_STATE: u64 = 0x4b61_7769_5f67_6174;
const MULTIPLIER: u64 = 6_364_136_223_846_793_005;
const INCREMENT: u64 = 1_442_695_040_888_963_407;
const PAUSE_INTERVAL: usize = 50;
const DEBOUNCE_PAUSE: Duration = Duration::from_millis(220);
const IN_FLIGHT_DENSE_KEYS: usize = 100;
const IN_FLIGHT_DENSE_DELAY: Duration = Duration::from_millis(5);

// A fixed sequence keeps runs comparable while avoiding frame-locked input.
pub struct KeyPacer {
    state: u64,
}

impl Default for KeyPacer {
    fn default() -> Self {
        Self {
            state: INITIAL_STATE,
        }
    }
}

impl KeyPacer {
    pub fn wait_before_key(&mut self) {
        thread::sleep(self.next_delay());
    }

    pub(crate) fn next_delay(&mut self) -> Duration {
        self.state = self.state.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT);
        let millis = MIN_PAUSE_MILLIS + (self.state >> 32) % PAUSE_RANGE;
        Duration::from_millis(millis)
    }
}

#[derive(Default)]
pub struct MixedPacer {
    rapid: KeyPacer,
    next_key: usize,
}

impl MixedPacer {
    pub fn wait_before_key(&mut self) {
        thread::sleep(self.next_delay());
    }

    pub(crate) fn next_delay(&mut self) -> Duration {
        let index = self.next_key;
        self.next_key += 1;
        if (index + 1).is_multiple_of(PAUSE_INTERVAL) {
            DEBOUNCE_PAUSE
        } else {
            self.rapid.next_delay()
        }
    }
}

#[derive(Default)]
pub struct InFlightPacer {
    rapid: KeyPacer,
    next_key: usize,
}

impl InFlightPacer {
    pub fn wait_before_key(&mut self) {
        thread::sleep(self.next_delay());
    }

    pub(crate) fn next_delay(&mut self) -> Duration {
        let index = self.next_key;
        self.next_key += 1;
        if index < IN_FLIGHT_DENSE_KEYS {
            IN_FLIGHT_DENSE_DELAY
        } else {
            self.rapid.next_delay()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::time::Duration;

    use super::{
        InFlightPacer, KeyPacer, MixedPacer, IN_FLIGHT_DENSE_DELAY, IN_FLIGHT_DENSE_KEYS,
        PAUSE_INTERVAL,
    };

    const PLUGIN_DEBOUNCE: Duration = Duration::from_millis(150);
    const RAPID_MIN: Duration = Duration::from_millis(20);
    const RAPID_MAX: Duration = Duration::from_millis(40);

    #[test]
    fn pauses_stay_between_twenty_and_forty_milliseconds() {
        let mut pacer = KeyPacer::default();
        for _ in 0..100 {
            let delay = pacer.next_delay();
            assert!(delay >= RAPID_MIN);
            assert!(delay <= RAPID_MAX);
        }
    }

    #[test]
    fn pauses_vary_between_keys() {
        let mut pacer = KeyPacer::default();
        let delays = (0..20).map(|_| pacer.next_delay()).collect::<BTreeSet<_>>();
        assert!(delays.len() > 1);
    }

    #[test]
    fn mixed_pacing_pauses_beyond_debounce_every_fiftieth_key() {
        let mut pacer = MixedPacer::default();
        for index in 0..PAUSE_INTERVAL * 3 {
            let delay = pacer.next_delay();
            if (index + 1) % PAUSE_INTERVAL == 0 {
                assert!(delay > PLUGIN_DEBOUNCE, "key {index} delay {delay:?}");
            } else {
                assert!(delay >= RAPID_MIN, "key {index} delay {delay:?}");
                assert!(delay <= RAPID_MAX, "key {index} delay {delay:?}");
            }
        }
    }

    #[test]
    fn mixed_pacing_is_deterministic() {
        let mut first = MixedPacer::default();
        let mut second = MixedPacer::default();
        for _ in 0..PAUSE_INTERVAL * 2 {
            assert_eq!(first.next_delay(), second.next_delay());
        }
    }

    #[test]
    fn in_flight_pacing_is_dense_then_rapid() {
        let mut pacer = InFlightPacer::default();
        for _ in 0..IN_FLIGHT_DENSE_KEYS {
            assert_eq!(pacer.next_delay(), IN_FLIGHT_DENSE_DELAY);
        }
        for _ in 0..100 {
            let delay = pacer.next_delay();
            assert!(delay >= RAPID_MIN, "delay {delay:?}");
            assert!(delay <= RAPID_MAX, "delay {delay:?}");
        }
    }

    #[test]
    fn in_flight_pacing_is_deterministic() {
        let mut first = InFlightPacer::default();
        let mut second = InFlightPacer::default();
        for _ in 0..IN_FLIGHT_DENSE_KEYS + 100 {
            assert_eq!(first.next_delay(), second.next_delay());
        }
    }
}
