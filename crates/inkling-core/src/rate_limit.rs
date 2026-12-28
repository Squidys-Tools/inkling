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
    pub fn allow_at(&mut self, now: Instant) -> bool {
        let effective_now = self.last_seen.map_or(now, |prev| prev.max(now));
        self.last_seen = Some(effective_now);

        while let Some(&oldest) = self.timestamps.front() {
            if effective_now.saturating_duration_since(oldest) >= self.window {
                self.timestamps.pop_front();
            } else {
                break;
            }
        }
        if self.timestamps.len() >= self.max_requests {
            return false;
        }
        self.timestamps.push_back(effective_now);
        true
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
}
