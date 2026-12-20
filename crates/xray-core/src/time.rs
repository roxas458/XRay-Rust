//! Asset-independent runtime clocks shared by the engine's subsystems.
//!
//! Presentation time is real monotonic time with explicit discontinuities.
//! Fixed simulation time is bounded and retains only a fractional tick;
//! neither clock attempts to replay an unbounded interval after a stall.
use std::time::{Duration, Instant};

/// Cumulative measurements since creation or the last explicit reset.
/// Paused intervals are excluded, not counted as overload.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameClockStats {
    pub samples: u64,
    pub clamped_samples: u64,
    pub dropped: Duration,
    pub regressions: u64,
}

/// Monotonic frame time with an explicit pause/focus-loss boundary.
#[derive(Debug)]
pub struct FrameClock {
    last: Option<Instant>,
    limit: Duration,
    stats: FrameClockStats,
}

impl FrameClock {
    pub fn new(limit: Duration) -> Option<Self> {
        if limit.is_zero() {
            return None;
        }
        Some(Self { last: None, limit, stats: FrameClockStats::default() })
    }

    /// The first active sample after startup or suspension establishes a new
    /// baseline. A clock regression does not move that baseline backwards.
    pub fn sample(&mut self, now: Instant, active: bool) -> Duration {
        if !active {
            self.suspend();
            return Duration::ZERO;
        }
        let Some(previous) = self.last else {
            self.last = Some(now);
            return Duration::ZERO;
        };
        let Some(elapsed) = now.checked_duration_since(previous) else {
            self.stats.regressions = self.stats.regressions.saturating_add(1);
            return Duration::ZERO;
        };
        self.last = Some(now);
        self.stats.samples = self.stats.samples.saturating_add(1);
        let accepted = elapsed.min(self.limit);
        if accepted < elapsed {
            self.stats.clamped_samples = self.stats.clamped_samples.saturating_add(1);
            self.stats.dropped = self.stats.dropped.saturating_add(elapsed - accepted);
        }
        accepted
    }

    pub fn suspend(&mut self) {
        self.last = None;
    }

    pub fn reset(&mut self) {
        self.suspend();
        self.stats = FrameClockStats::default();
    }

    pub fn stats(&self) -> FrameClockStats {
        self.stats
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepClockStats {
    pub batches: u64,
    pub total_steps: u64,
    /// Elapsed time intentionally not simulated (overload or discarded remainder).
    pub dropped_seconds: f64,
    /// Fraction of a fixed tick awaiting the next update, always in [0, 1).
    pub interpolation: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepBatch {
    pub steps: u32,
    pub interpolation: f64,
    pub dropped_seconds: f64,
}

/// Fixed-rate scheduler. No allocation, wall-clock dependency or game data.
/// Time is accumulated in fractional tick units with f64 precision.
#[derive(Debug)]
pub struct FixedStepClock {
    rate_hz: u32,
    max_steps: u32,
    stats: StepClockStats,
}

impl FixedStepClock {
    pub fn new(rate_hz: u32, max_steps: u32) -> Option<Self> {
        if !(1..=1000).contains(&rate_hz) || !(1..=256).contains(&max_steps) {
            return None;
        }
        Some(Self { rate_hz, max_steps, stats: StepClockStats::default() })
    }

    pub fn step_seconds(&self) -> f64 {
        1.0 / f64::from(self.rate_hz)
    }

    /// Plan a bounded number of fixed steps and retain a fractional tick.
    /// Invalid or negative deltas leave all state untouched.
    ///
    /// Long frames are deliberately truncated before rate conversion, so
    /// even the largest finite elapsed value cannot overflow the scheduler.
    pub fn advance(&mut self, elapsed_seconds: f64) -> Option<StepBatch> {
        if !elapsed_seconds.is_finite() || elapsed_seconds < 0.0 {
            return None;
        }
        let rate = f64::from(self.rate_hz);
        let cap = f64::from(self.max_steps) / rate;
        let accepted = elapsed_seconds.min(cap);
        let accepted_ticks = if elapsed_seconds >= cap { f64::from(self.max_steps) } else { accepted * rate };
        let total = self.stats.interpolation + accepted_ticks;
        // A sum of decimal fractions may land a few ulps below a whole
        // tick. Snap only at nonzero tick boundaries, never near zero.
        let ceiling = total.ceil();
        let tolerance = 8.0 * f64::EPSILON * total.abs().max(1.0);
        let total = if ceiling >= 1.0 && ceiling - total <= tolerance { ceiling } else { total };
        let steps = total.floor().min(f64::from(self.max_steps)) as u32;
        // The theoretical remainder is < 1. Guard against the final
        // floating-point rounding at max_steps + 1 as well.
        let remainder = (total - f64::from(steps)).clamp(0.0, 1.0 - f64::EPSILON);
        let dropped = elapsed_seconds - accepted;
        self.stats.batches = self.stats.batches.saturating_add(1);
        self.stats.total_steps = self.stats.total_steps.saturating_add(u64::from(steps));
        self.stats.interpolation = remainder;
        self.record_dropped(dropped);
        Some(StepBatch { steps, interpolation: remainder, dropped_seconds: dropped })
    }

    fn record_dropped(&mut self, seconds: f64) {
        self.stats.dropped_seconds = (self.stats.dropped_seconds + seconds).min(f64::MAX);
    }

    /// Drop only pending fractional time at a lifecycle boundary.
    /// Previously scheduled steps and overload measurements remain visible.
    pub fn discard_pending(&mut self) {
        let pending = self.stats.interpolation * self.step_seconds();
        self.stats.interpolation = 0.0;
        self.record_dropped(pending);
    }

    /// Start a new simulation timeline, for example after a successful restore.
    pub fn reset(&mut self) {
        self.stats = StepClockStats::default();
    }

    pub fn stats(&self) -> StepClockStats {
        self.stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration { Duration::from_millis(value) }
    fn near(a: f64, b: f64) { assert!((a-b).abs() < 1e-10, "{a} != {b}"); }

    #[test]
    fn rejects_invalid_clock_configuration() {
        assert!(FrameClock::new(Duration::ZERO).is_none());
        for (rate,limit) in [(0,6),(1001,6),(60,0),(60,257)] {
            assert!(FixedStepClock::new(rate,limit).is_none());
        }
    }

    #[test]
    fn frame_clock_records_actual_accepted_and_dropped_time() {
        let start = Instant::now();
        let mut clock = FrameClock::new(ms(100)).unwrap();
        assert_eq!(clock.sample(start,true),Duration::ZERO);
        assert_eq!(clock.sample(start+ms(16),true),ms(16));
        assert_eq!(clock.sample(start+ms(516),true),ms(100));
        assert_eq!(clock.stats(),FrameClockStats{
            samples:2, clamped_samples:1, dropped:ms(400), regressions:0,
        });
    }

    #[test]
    fn inactive_and_explicitly_suspended_intervals_never_replay() {
        let start = Instant::now();
        let mut clock = FrameClock::new(ms(100)).unwrap();
        clock.sample(start,true);
        assert_eq!(clock.sample(start+ms(10),false),Duration::ZERO);
        assert_eq!(clock.sample(start+ms(10000),true),Duration::ZERO);
        assert_eq!(clock.sample(start+ms(10020),true),ms(20));
        clock.suspend();
        assert_eq!(clock.sample(start+ms(20000),true),Duration::ZERO);
        assert_eq!(clock.stats().dropped,Duration::ZERO);
    }

    #[test]
    fn backward_clock_does_not_double_count_elapsed_time() {
        let start = Instant::now();
        let mut clock = FrameClock::new(ms(100)).unwrap();
        clock.sample(start+ms(30),true);
        assert_eq!(clock.sample(start+ms(20),true),Duration::ZERO);
        assert_eq!(clock.sample(start+ms(40),true),ms(10));
        assert_eq!(clock.stats().regressions,1);
        clock.reset();
        assert_eq!(clock.stats(),FrameClockStats::default());
        assert_eq!(clock.sample(start+ms(1000),true),Duration::ZERO);
    }

    #[test]
    fn equivalent_frame_partitions_keep_equal_tick_counts() {
        let mut a = FixedStepClock::new(60,6).unwrap();
        let mut b = FixedStepClock::new(60,6).unwrap();
        for _ in 0..60 { assert_eq!(a.advance(1.0/60.0).unwrap().steps,1); }
        for _ in 0..120 { b.advance(1.0/120.0).unwrap(); }
        assert_eq!(a.stats().total_steps,60);
        assert_eq!(b.stats().total_steps,60);
        near(a.stats().interpolation,b.stats().interpolation);
    }

    #[test]
    fn long_frame_is_bounded_and_fractional_remainder_survives() {
        let mut clock = FixedStepClock::new(60,6).unwrap();
        assert_eq!(clock.advance(1.0/120.0).unwrap().steps,0);
        let batch = clock.advance(10.0).unwrap();
        assert_eq!(batch.steps,6);
        near(batch.dropped_seconds,9.9);
        near(batch.interpolation,0.5);
        assert_eq!(clock.advance(0.0).unwrap().steps,0);
        assert_eq!(clock.advance(1.0/120.0).unwrap().steps,1);
    }

    #[test]
    fn huge_finite_time_does_not_overflow_clock_state() {
        let mut clock = FixedStepClock::new(60,6).unwrap();
        for _ in 0..4 {
            assert_eq!(clock.advance(f64::MAX).unwrap().steps,6);
            assert!(clock.stats().dropped_seconds.is_finite());
        }
        assert_eq!(clock.stats().total_steps,24);
        assert!((0.0..1.0).contains(&clock.stats().interpolation));
    }

    #[test]
    fn invalid_time_is_transactional() {
        let mut clock = FixedStepClock::new(60,6).unwrap();
        clock.advance(0.005).unwrap();
        let before = clock.stats();
        for bad in [f64::NAN,f64::INFINITY,f64::NEG_INFINITY,-1.0] {
            assert!(clock.advance(bad).is_none());
            assert_eq!(clock.stats(),before);
        }
    }

    #[test]
    fn discard_pending_time_and_restart_have_distinct_semantics() {
        let mut clock = FixedStepClock::new(60,6).unwrap();
        clock.advance(1.5/60.0).unwrap();
        clock.discard_pending();
        near(clock.stats().dropped_seconds,0.5/60.0);
        assert_eq!(clock.stats().total_steps,1);
        assert_eq!(clock.stats().interpolation,0.0);
        assert_eq!(clock.advance(0.5/60.0).unwrap().steps,0);
        clock.reset();
        assert_eq!(clock.stats(),StepClockStats::default());
    }

    #[test]
    fn fractional_rounding_does_not_delay_a_whole_tick() {
        let mut clock = FixedStepClock::new(60,6).unwrap();
        for _ in 0..10 { clock.advance(1.0/600.0).unwrap(); }
        assert_eq!(clock.stats().total_steps,1);
        near(clock.stats().interpolation,0.0);
    }

    #[test]
    fn scheduler_supports_another_rate_without_special_cases() {
        let mut clock = FixedStepClock::new(120,12).unwrap();
        near(clock.step_seconds(),1.0/120.0);
        assert_eq!(clock.advance(0.1).unwrap().steps,12);
        near(clock.stats().interpolation,0.0);
    }
}
