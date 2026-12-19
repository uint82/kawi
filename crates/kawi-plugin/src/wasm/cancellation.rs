use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use crate::error::PluginError;

const RUNNING: u8 = 0;
const RESTARTING: u8 = 1;
const SHUTTING_DOWN: u8 = 2;

#[derive(Clone)]
pub struct Cancellation {
    reason: Arc<AtomicU8>,
}

impl Cancellation {
    pub fn new() -> Self {
        Self {
            reason: Arc::new(AtomicU8::new(RUNNING)),
        }
    }

    pub fn request_restart(&self) {
        let _ =
            self.reason
                .compare_exchange(RUNNING, RESTARTING, Ordering::SeqCst, Ordering::SeqCst);
    }

    pub fn request_shutdown(&self) {
        self.reason.store(SHUTTING_DOWN, Ordering::SeqCst);
    }

    pub fn clear_restart(&self) {
        let _ =
            self.reason
                .compare_exchange(RESTARTING, RUNNING, Ordering::SeqCst, Ordering::SeqCst);
    }

    pub fn is_requested(&self) -> bool {
        self.reason.load(Ordering::SeqCst) != RUNNING
    }

    pub fn error(&self) -> Option<PluginError> {
        match self.reason.load(Ordering::SeqCst) {
            RESTARTING => Some(PluginError::Restart),
            SHUTTING_DOWN => Some(PluginError::Shutdown),
            _ => None,
        }
    }
}

impl Default for Cancellation {
    fn default() -> Self {
        Self::new()
    }
}
