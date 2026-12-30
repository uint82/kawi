use std::thread;
use std::time::Duration;

use crate::pacing::KeyPacer;

const PAUSE_INTERVAL: usize = 50;
const DEBOUNCE_PAUSE: Duration = Duration::from_millis(220);
const IN_FLIGHT_DENSE_KEYS: usize = 100;
const IN_FLIGHT_DENSE_DELAY: Duration = Duration::from_millis(5);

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
    use std::time::Duration;

    use super::{
        InFlightPacer, MixedPacer, IN_FLIGHT_DENSE_DELAY, IN_FLIGHT_DENSE_KEYS, PAUSE_INTERVAL,
    };

    const PLUGIN_DEBOUNCE: Duration = Duration::from_millis(150);
    const RAPID_MIN: Duration = Duration::from_millis(20);
    const RAPID_MAX: Duration = Duration::from_millis(40);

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
