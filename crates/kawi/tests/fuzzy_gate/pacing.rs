use std::thread;
use std::time::Duration;

const MIN_PAUSE_MILLIS: u64 = 20;
const MAX_PAUSE_MILLIS: u64 = 40;
const PAUSE_RANGE: u64 = MAX_PAUSE_MILLIS - MIN_PAUSE_MILLIS + 1;
const INITIAL_STATE: u64 = 0x4b61_7769_5f67_6174;
const MULTIPLIER: u64 = 6_364_136_223_846_793_005;
const INCREMENT: u64 = 1_442_695_040_888_963_407;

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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::time::Duration;

    use super::KeyPacer;

    #[test]
    fn pauses_stay_between_twenty_and_forty_milliseconds() {
        let mut pacer = KeyPacer::default();
        for _ in 0..100 {
            let delay = pacer.next_delay();
            assert!(delay >= Duration::from_millis(20));
            assert!(delay <= Duration::from_millis(40));
        }
    }

    #[test]
    fn pauses_vary_between_keys() {
        let mut pacer = KeyPacer::default();
        let delays = (0..20).map(|_| pacer.next_delay()).collect::<BTreeSet<_>>();
        assert!(delays.len() > 1);
    }
}
