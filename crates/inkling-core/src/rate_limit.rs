use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Default upper bound on distinct keys tracked simultaneously by a [`SlidingWindowLimiter`].
pub const DEFAULT_MAX_TRACKED_KEYS: usize = 4_096;
/// Upper bound on initial `VecDeque` preallocation to prevent oversized allocations from config.
const MAX_INITIAL_QUEUE_CAPACITY: usize = 1_024;

/// Fixed-capacity sliding-window rate limiter supporting both global and per-key tracking
/// with a strict cardinality cap to prevent unbounded memory growth under key-flooding denial-of-service.
#[derive(Debug)]
pub struct SlidingWindowLimiter {
    max_requests: usize,
    window: Duration,
    timestamps: VecDeque<Instant>,
    last_seen: Option<Instant>,
    max_tracked_keys: usize,
    keyed: HashMap<String, VecDeque<Instant>>,
}

impl SlidingWindowLimiter {
    pub fn new(max_requests: usize, window: Duration) -> Self {
        Self::with_max_tracked_keys(max_requests, window, DEFAULT_MAX_TRACKED_KEYS)
    }

    /// Creates a limiter with an explicit maximum cardinality cap for per-key tracking.
    #[must_use]
    pub fn with_max_tracked_keys(
        max_requests: usize,
        window: Duration,
        max_tracked_keys: usize,
    ) -> Self {
        Self {
            max_requests,
            window,
            timestamps: VecDeque::with_capacity(max_requests.min(MAX_INITIAL_QUEUE_CAPACITY)),
            last_seen: None,
            max_tracked_keys,
            keyed: HashMap::new(),
        }
    }

    /// Returns the configured maximum number of distinct tracked keys.
    #[must_use]
    pub const fn max_tracked_keys(&self) -> usize {
        self.max_tracked_keys
    }

    /// Returns the number of keys currently tracked in memory.
    #[must_use]
    pub fn tracked_key_count(&self) -> usize {
        self.keyed.len()
    }

    pub fn allow(&mut self) -> bool {
        self.allow_at(Instant::now())
    }

    /// Evaluates per-key rate limiting for `key` at the current wall-clock instant.
    pub fn allow_key(&mut self, key: &str) -> bool {
        self.allow_key_at(key, Instant::now())
    }

    fn effective_now(&mut self, now: Instant) -> Instant {
        let effective = self.last_seen.map_or(now, |prev| prev.max(now));
        self.last_seen = Some(effective);
        effective
    }

    fn prune_queue(queue: &mut VecDeque<Instant>, window: Duration, effective_now: Instant) {
        if window.is_zero()
            || queue
                .back()
                .is_some_and(|&newest| effective_now.saturating_duration_since(newest) >= window)
        {
            queue.clear();
            return;
        }

        while let Some(&oldest) = queue.front() {
            if effective_now.saturating_duration_since(oldest) >= window {
                queue.pop_front();
            } else {
                break;
            }
        }
    }

    /// Evaluates whether a request at `now` fits within the sliding window.
    ///
    /// Out-of-order or non-monotonic `now` values are clamped to the latest
    /// observed timestamp so the internal queue remains strictly ordered.
    fn prune_at(&mut self, now: Instant) -> Instant {
        let effective_now = self.effective_now(now);
        Self::prune_queue(&mut self.timestamps, self.window, effective_now);
        effective_now
    }

    pub fn allow_at(&mut self, now: Instant) -> bool {
        if self.max_requests == 0 {
            return false;
        }
        let effective_now = self.prune_at(now);
        if self.window.is_zero() {
            return true;
        }
        if self.timestamps.len() >= self.max_requests {
            return false;
        }
        self.timestamps.push_back(effective_now);
        true
    }

    /// Evaluates per-key rate limiting at `now` while enforcing `max_tracked_keys`.
    ///
    /// When the key table reaches capacity, expired keys are swept first. If the
    /// table remains full with active keys, unknown keys fail closed (`false`) so
    /// key-flooding attackers cannot exhaust memory.
    pub fn allow_key_at(&mut self, key: &str, now: Instant) -> bool {
        if self.max_requests == 0 || self.max_tracked_keys == 0 {
            return false;
        }
        let effective_now = self.effective_now(now);
        if self.window.is_zero() {
            return true;
        }

        if let Some(queue) = self.keyed.get_mut(key) {
            Self::prune_queue(queue, self.window, effective_now);
            if queue.len() >= self.max_requests {
                return false;
            }
            queue.push_back(effective_now);
            return true;
        }

        if self.keyed.len() >= self.max_tracked_keys {
            self.evict_expired_keys(effective_now);
            if self.keyed.len() >= self.max_tracked_keys {
                return false;
            }
        }

        let mut queue = VecDeque::with_capacity(self.max_requests.min(MAX_INITIAL_QUEUE_CAPACITY));
        queue.push_back(effective_now);
        self.keyed.insert(key.to_owned(), queue);
        true
    }

    fn evict_expired_keys(&mut self, effective_now: Instant) {
        let window = self.window;
        self.keyed.retain(|_, queue| {
            Self::prune_queue(queue, window, effective_now);
            !queue.is_empty()
        });
    }

    /// Returns the number of requests still available in the current window at `now`.
    pub fn remaining_at(&mut self, now: Instant) -> usize {
        if self.max_requests == 0 {
            return 0;
        }
        let _ = self.prune_at(now);
        self.max_requests.saturating_sub(self.timestamps.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_window_and_recovers_after_expiry() {
        let mut limiter = SlidingWindowLimiter::new(2, Duration::from_secs(60));
        let start = Instant::now();
        assert!(limiter.allow_at(start));
        assert!(limiter.allow_at(start + Duration::from_secs(1)));
        assert!(!limiter.allow_at(start + Duration::from_secs(2)));
        assert!(limiter.allow_at(start + Duration::from_secs(61)));
    }

    #[test]
    fn handles_non_monotonic_timestamps_and_zero_capacity_safely() {
        let mut limiter = SlidingWindowLimiter::new(2, Duration::from_secs(60));
        let base = Instant::now();
        let t50 = base + Duration::from_secs(50);
        let t05 = base + Duration::from_secs(5);

        assert!(limiter.allow_at(t50));
        // Out-of-order earlier instant is clamped to t50 rather than corrupting queue order.
        assert!(limiter.allow_at(t05));
        assert!(!limiter.allow_at(t50 + Duration::from_secs(10)));
        // Both entries expire cleanly once t50 + 60s has elapsed.
        assert!(limiter.allow_at(t50 + Duration::from_secs(60)));
        assert!(limiter.allow_at(t50 + Duration::from_secs(60)));
        assert!(!limiter.allow_at(t50 + Duration::from_secs(60)));

        let mut zero = SlidingWindowLimiter::new(0, Duration::from_secs(60));
        assert!(!zero.allow_at(base));
    }

    #[test]
    fn bulk_expiry_zero_window_and_remaining_capacity_work_accurately() {
        let mut limiter = SlidingWindowLimiter::new(3, Duration::from_secs(10));
        let t0 = Instant::now();
        assert_eq!(limiter.remaining_at(t0), 3);
        assert!(limiter.allow_at(t0));
        assert!(limiter.allow_at(t0 + Duration::from_secs(1)));
        assert!(limiter.allow_at(t0 + Duration::from_secs(2)));
        assert_eq!(limiter.remaining_at(t0 + Duration::from_secs(2)), 0);
        assert!(!limiter.allow_at(t0 + Duration::from_secs(3)));

        // After an idle gap >= window from the newest entry, bulk clear restores full capacity.
        let after_gap = t0 + Duration::from_secs(20);
        assert_eq!(limiter.remaining_at(after_gap), 3);
        assert!(limiter.allow_at(after_gap));

        // Zero-duration window permits every call when max_requests > 0, and rejects when 0.
        let mut zero_win = SlidingWindowLimiter::new(1, Duration::ZERO);
        assert!(zero_win.allow_at(t0));
        assert!(zero_win.allow_at(t0));
        let mut zero_cap_zero_win = SlidingWindowLimiter::new(0, Duration::ZERO);
        assert!(!zero_cap_zero_win.allow_at(t0));
        assert_eq!(zero_cap_zero_win.remaining_at(t0), 0);
    }

    #[test]
    fn enforces_tracked_key_cardinality_cap_and_reclaims_expired_keys() {
        let mut limiter =
            SlidingWindowLimiter::with_max_tracked_keys(2, Duration::from_secs(30), 3);
        let t0 = Instant::now();

        // Fill up to the tracked-key cap.
        assert!(limiter.allow_key_at("ip-1", t0));
        assert!(limiter.allow_key_at("ip-2", t0 + Duration::from_secs(1)));
        assert!(limiter.allow_key_at("ip-3", t0 + Duration::from_secs(2)));
        assert_eq!(limiter.tracked_key_count(), 3);

        // Existing tracked keys still get their remaining per-key budget.
        assert!(limiter.allow_key_at("ip-1", t0 + Duration::from_secs(3)));
        assert!(!limiter.allow_key_at("ip-1", t0 + Duration::from_secs(4)));

        // Flood of novel keys beyond max_tracked_keys fails closed without growing map.
        for idx in 0..50 {
            let key = format!("attacker-{idx}");
            assert!(!limiter.allow_key_at(&key, t0 + Duration::from_secs(5)));
        }
        assert_eq!(limiter.tracked_key_count(), 3);

        // Once the window elapses, stale keys are evicted and legitimate new keys succeed.
        let after_expiry = t0 + Duration::from_secs(40);
        assert!(limiter.allow_key_at("ip-4", after_expiry));
        assert_eq!(limiter.tracked_key_count(), 1);
    }

    #[test]
    fn zero_tracked_key_cap_fails_closed() {
        let mut limiter =
            SlidingWindowLimiter::with_max_tracked_keys(5, Duration::from_secs(60), 0);
        assert_eq!(limiter.max_tracked_keys(), 0);
        assert!(!limiter.allow_key_at("client-a", Instant::now()));
        assert_eq!(limiter.tracked_key_count(), 0);
    }
}
