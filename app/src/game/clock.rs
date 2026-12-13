use rise_core::TICKS_PER_SECOND;
use std::time::Duration;

const MAX_FRAME: Duration = Duration::from_millis(250);
const TICK: Duration = Duration::from_nanos(1_000_000_000 / TICKS_PER_SECOND as u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Speed {
    #[default]
    Normal,
    Fast,
    Rapid,
}

impl Speed {
    pub(crate) const fn factor(self) -> u32 {
        match self {
            Self::Normal => 1,
            Self::Fast => 2,
            Self::Rapid => 4,
        }
    }

    pub(super) const fn next(self) -> Self {
        match self {
            Self::Normal => Self::Fast,
            Self::Fast => Self::Rapid,
            Self::Rapid => Self::Normal,
        }
    }
}

#[derive(Default)]
pub(super) struct Clock {
    remainder: Duration,
}

impl Clock {
    pub(super) fn phase(&self, running: Option<Speed>) -> f32 {
        if running.is_none() {
            return 1.;
        }
        self.remainder.div_duration_f32(TICK)
    }

    pub(super) fn advance(&mut self, elapsed: Duration, running: Option<Speed>) -> u32 {
        let Some(speed) = running else { return 0 };
        self.remainder += elapsed.min(MAX_FRAME) * speed.factor();
        let steps = (self.remainder.as_nanos() / TICK.as_nanos()) as u32;
        self.remainder -= TICK * steps;
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pausing_shows_the_last_confirmed_tick_and_speed_scales_partial_frames() {
        let mut clock = Clock::default();
        let speed = Some(Speed::Normal);
        assert_eq!(clock.advance(TICK / 2, speed), 0);
        assert_eq!(clock.phase(speed), 0.5);
        assert_eq!(clock.advance(TICK, None), 0);
        assert_eq!(clock.phase(None), 1.);
        let fast = Some(Speed::Fast);
        assert_eq!(clock.advance(TICK / 4, fast), 1);
        assert_eq!(clock.phase(fast), 0.);
    }

    #[test]
    fn partial_frames_are_carried_over_and_pauses_do_not_accumulate_ticks() {
        for speed in [Speed::Normal, Speed::Fast, Speed::Rapid] {
            let mut clock = Clock::default();
            let mut ticks = 0;
            for _ in 0..10 {
                ticks += clock.advance(Duration::from_millis(57), Some(speed));
                assert_eq!(clock.advance(Duration::from_secs(30), None), 0);
                ticks += clock.advance(Duration::from_millis(43), Some(speed));
            }
            assert_eq!(ticks, TICKS_PER_SECOND * speed.factor());
        }
    }

    #[test]
    fn resuming_a_background_tab_has_a_bounded_backlog() {
        let mut clock = Clock::default();
        assert_eq!(
            clock.advance(Duration::from_secs(300), Some(Speed::Normal)),
            TICKS_PER_SECOND / 4
        );
        assert_eq!(clock.advance(Duration::ZERO, Some(Speed::Normal)), 0);
    }
}
