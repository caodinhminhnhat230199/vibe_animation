//! Playback clock with loop modes.

use vbie_schema::LoopMode;

pub struct AnimationPlayer {
    duration: f32,
    loop_mode: LoopMode,
    time: f32,
    /// +1 forward, -1 backward (ping-pong only).
    direction: f32,
}

impl AnimationPlayer {
    pub fn new(duration: f32, loop_mode: LoopMode) -> Self {
        AnimationPlayer {
            duration,
            loop_mode,
            time: 0.0,
            direction: 1.0,
        }
    }

    pub fn time(&self) -> f32 {
        self.time
    }

    /// Jumps to `t` clamped to `[0, duration]` (NaN gives 0), playing forward.
    pub fn seek(&mut self, t: f32) {
        self.time = if t > 0.0 {
            t.min(self.duration.max(0.0))
        } else {
            0.0
        };
        self.direction = 1.0;
    }

    /// Advances by `dt` seconds. Negative, NaN or infinite `dt` is ignored.
    /// Returns true if `time` changed.
    pub fn advance(&mut self, dt: f32) -> bool {
        let d = self.duration;
        if !(d.is_finite() && d > 0.0 && dt.is_finite() && dt > 0.0) {
            return false;
        }
        let old = self.time;
        match self.loop_mode {
            LoopMode::OneShot => self.time = (old + dt).min(d),
            LoopMode::Loop => self.time = (old + dt) % d,
            LoopMode::PingPong => {
                // Unfold onto a phase in [0, 2d): forward 0..d, backward d..2d.
                let phase = if self.direction > 0.0 {
                    old
                } else {
                    2.0 * d - old
                };
                let phase = (phase + dt) % (2.0 * d);
                if phase <= d {
                    self.time = phase;
                    self.direction = 1.0;
                } else {
                    self.time = 2.0 * d - phase;
                    self.direction = -1.0;
                }
            }
        }
        self.time != old
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oneshot_clamps() {
        let mut p = AnimationPlayer::new(1.0, LoopMode::OneShot);
        assert!(p.advance(5.0));
        assert_eq!(p.time(), 1.0);
        assert!(!p.advance(1.0));
    }

    #[test]
    fn loop_wraps_large_dt() {
        let mut p = AnimationPlayer::new(1.0, LoopMode::Loop);
        assert!(p.advance(5.25));
        assert!((p.time() - 0.25).abs() < 1e-5);
    }

    #[test]
    fn pingpong_reflects() {
        let mut p = AnimationPlayer::new(1.0, LoopMode::PingPong);
        p.advance(1.25);
        assert!((p.time() - 0.75).abs() < 1e-5);
        p.advance(1.0);
        assert!((p.time() - 0.25).abs() < 1e-5);
        p.advance(0.5);
        assert!((p.time() - 0.75).abs() < 1e-5);
    }

    #[test]
    fn bad_dt_ignored() {
        for mode in [LoopMode::OneShot, LoopMode::Loop, LoopMode::PingPong] {
            let mut p = AnimationPlayer::new(1.0, mode);
            p.advance(0.5);
            for dt in [-1.0, f32::NAN, f32::INFINITY, 0.0] {
                assert!(!p.advance(dt));
                assert_eq!(p.time(), 0.5);
            }
        }
    }

    #[test]
    fn zero_duration() {
        for mode in [LoopMode::OneShot, LoopMode::Loop, LoopMode::PingPong] {
            let mut p = AnimationPlayer::new(0.0, mode);
            assert!(!p.advance(1.0));
            assert_eq!(p.time(), 0.0);
        }
    }
}
