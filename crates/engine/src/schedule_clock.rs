//! Correct the deadline of a waiting message after sleep or a clock change.

use std::time::{Duration, SystemTime};
use tokio::sync::watch;
use tokio::time::Instant;

pub struct HoldClock {
    steady: Instant,
    wall: SystemTime,
}

impl HoldClock {
    pub fn new(steady: Instant, wall: SystemTime) -> Self {
        Self { steady, wall }
    }

    /// Keep a common reference until the clocks differ by a second. Delayed work
    /// advances both clocks and is not by itself a reason to wake the queue.
    pub fn check(&mut self, steady: Instant, wall: SystemTime, changed: &watch::Sender<()>) {
        let elapsed = steady.duration_since(self.steady);
        if wall
            .duration_since(self.wall)
            .is_ok_and(|d| d.abs_diff(elapsed) < Duration::from_secs(1))
        {
            return;
        }
        *self = Self::new(steady, wall);
        changed.send_replace(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn seconds(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn sleep_can_cross_a_deadline_even_when_the_timer_has_barely_advanced() {
        let wall = UNIX_EPOCH + seconds(1_000);
        let start = Instant::now();
        let due = wall + seconds(3_600);
        let changed = watch::Sender::new(());
        let mut a = changed.subscribe();
        let b = changed.subscribe();
        let mut clock = HoldClock::new(start, wall);
        clock.check(start + seconds(2), wall + seconds(2), &changed);
        assert!(!a.has_changed().unwrap());
        let after_sleep = start + seconds(4);
        clock.check(after_sleep, due + seconds(10), &changed);
        assert!(a.has_changed().unwrap() && b.has_changed().unwrap());
        // A worker might have been busy at the moment of the change.
        a.borrow_and_update();
        clock.check(after_sleep + seconds(2), due + seconds(12), &changed);
        assert!(!a.has_changed().unwrap());
        assert!(b.has_changed().unwrap());
        // A new worker already uses the new wall time.
        assert!(!changed.subscribe().has_changed().unwrap());
    }

    #[test]
    fn moving_the_clock_back_rearms_once_without_waking_on_normal_jitter() {
        let wall = UNIX_EPOCH + seconds(10_000);
        let start = Instant::now();
        let changed = watch::Sender::new(());
        let mut worker = changed.subscribe();
        let mut clock = HoldClock::new(start, wall);
        clock.check(
            start + seconds(1),
            wall + Duration::from_millis(1003),
            &changed,
        );
        // Slow event processing is not a clock jump.
        clock.check(start + seconds(120), wall + seconds(120), &changed);
        assert!(!worker.has_changed().unwrap());
        let earlier = wall - seconds(3_600);
        clock.check(start + seconds(121), earlier, &changed);
        assert!(worker.has_changed().unwrap());
        worker.borrow_and_update();
        clock.check(start + seconds(123), earlier + seconds(2), &changed);
        assert!(!worker.has_changed().unwrap());
    }
}
