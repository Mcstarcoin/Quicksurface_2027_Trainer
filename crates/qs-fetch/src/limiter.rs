//! Per-host request spacing shared by every download.

use std::collections::HashMap;
use std::time::Duration;

use tokio::sync::Mutex;
use tokio::time::Instant;

pub(crate) struct HostLimiter {
    interval: Duration,
    next_slot: Mutex<HashMap<String, Instant>>,
}

impl HostLimiter {
    pub(crate) fn new(interval: Duration) -> Self {
        HostLimiter {
            interval,
            next_slot: Mutex::new(HashMap::new()),
        }
    }

    /// How long a request to `host` would wait right now.
    pub(crate) async fn wait_for(&self, host: &str) -> Duration {
        let map = self.next_slot.lock().await;
        map.get(host)
            .map(|t| t.saturating_duration_since(Instant::now()))
            .unwrap_or_default()
    }

    /// Reserve the next slot for `host` and sleep until it.
    pub(crate) async fn acquire(&self, host: &str) {
        let slot = {
            let mut map = self.next_slot.lock().await;
            let now = Instant::now();
            let slot = map.get(host).copied().filter(|t| *t > now).unwrap_or(now);
            map.insert(host.to_string(), slot + self.interval);
            slot
        };
        tokio::time::sleep_until(slot).await;
    }

    /// Push the host's next slot at least `pause` into the future (after a
    /// "Limit Is Reached" page or a 429/503).
    pub(crate) async fn penalize(&self, host: &str, pause: Duration) {
        let mut map = self.next_slot.lock().await;
        let until = Instant::now() + pause;
        let entry = map.entry(host.to_string()).or_insert(until);
        if *entry < until {
            *entry = until;
        }
    }
}
