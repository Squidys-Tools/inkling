use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// O(1) amortized sliding-window rate limiter.
#[derive(Debug)]
pub struct SlidingWindowLimiter {
    max_requests: usize,
    window: Duration,
    timestamps: VecDeque<Instant>,
    last_seen: Option<Instant>,
}

impl SlidingWindowLimiter {
    pub fn new(max_requests: usize, window: Duration) -> Self {
        Self {
            max_requests,
            window,
            timestamps: VecDeque::with_capacity(max_requests),
            last_seen: None,
        }
    }

    pub fn allow(&mut self) -> bool {
        self.allow_at(Instant::now())
    }

    /// Evaluates whether a request at `now` fits within the sliding window.
    ///
    /// Out-of-order or non-monotonic `now` values are clamped to the latest
    /// observed timestamp so the internal queue remains strictly ordered.
    fn prune_at(&mut self, now: Instant) -> Instant {
        let effective_now = self.last_seen.map_or(now, |prev| prev.max(now));
        self.last_seen = Some(effective_now);

        if self.window.is_zero()
            || self.timestamps.back().is_some_and(|&newest| {
                effective_now.saturating_duration_since(newest) >= self.window
            })
        {
            self.timestamps.clear();
            return effective_now;
        }

        while let Some(&oldest) = self.timestamps.front() {
            if effective_now.saturating_duration_since(oldest) >= self.window {
                self.timestamps.pop_front();
            } else {
                break;
            }
        }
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
}
