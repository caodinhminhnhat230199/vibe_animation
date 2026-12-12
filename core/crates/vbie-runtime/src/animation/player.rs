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
        self.advance_crossing(dt, false, &[], &mut Vec::new())
    }

    /// [`advance`](Self::advance), also pushing to `out` the index of every
    /// key time in `keys` (sorted ascending) the playhead passes (plan
    /// Call 7): forward `from < t ≤ to`, backward `to ≤ t < from`; a loop
    /// wrap passes `duration` then 0; `fresh` (no step taken since a start or
    /// a seek to any time) also passes `from` itself. Each key at most once,
    /// in the order the playhead first meets it, ties in `keys` order; keys
    /// outside `[0, duration]` never fire, nor does anything when the time
    /// does not change.
    pub fn advance_crossing(
        &mut self,
        dt: f32,
        fresh: bool,
        keys: &[f32],
        out: &mut Vec<usize>,
    ) -> bool {
        self.advance_capped(dt, fresh, keys, out, usize::MAX)
    }

    /// [`advance_crossing`](Self::advance_crossing) that pushes at most `cap`
    /// indices (the first ones met); the playhead moves all the same.
    pub(crate) fn advance_capped(
        &mut self,
        dt: f32,
        fresh: bool,
        keys: &[f32],
        out: &mut Vec<usize>,
        cap: usize,
    ) -> bool {
        let d = self.duration;
        if !(d.is_finite() && d > 0.0 && dt.is_finite() && dt > 0.0) {
            return false;
        }
        let old = self.time;
        let mut k = Keys {
            keys,
            out,
            seen: None,
            left: cap,
        };
        match self.loop_mode {
            LoopMode::OneShot => {
                self.time = (old + dt).min(d);
                // At the end already (a seek to `d`): nothing is passed.
                if self.time != old {
                    k.up(old, fresh, self.time, true);
                }
            }
            LoopMode::Loop => {
                self.time = (old + dt) % d;
                if old + dt < d {
                    k.up(old, fresh, self.time, true);
                } else {
                    k.up(old, fresh, d, true);
                    // A whole cycle (any dt ≥ d) meets every key once.
                    if dt >= d || self.time >= old {
                        k.up(0.0, true, old, !fresh);
                    } else {
                        k.up(0.0, true, self.time, true);
                    }
                }
            }
            LoopMode::PingPong => {
                // Unfold onto a phase in [0, 2d): forward 0..d, backward d..2d.
                let p = 2.0 * d;
                let p0 = if self.direction > 0.0 { old } else { p - old };
                let p1 = (p0 + dt) % p;
                if p1 <= d {
                    self.time = p1;
                    self.direction = 1.0;
                } else {
                    self.time = p - p1;
                    self.direction = -1.0;
                }
                let (a, b) = (Point(p0, old), Point(p1, self.time));
                if p0 + dt < p {
                    k.phase(d, a, fresh, b, true);
                } else {
                    // Phase 2d is position 0; a fresh start at 0 met it already.
                    k.phase(d, a, fresh, Point(p, 0.0), !(fresh && p0 == 0.0));
                    if dt >= p || p1 >= p0 {
                        k.phase(d, Point(0.0, 0.0), false, a, !fresh);
                    } else {
                        k.phase(d, Point(0.0, 0.0), false, b, true);
                    }
                }
            }
        }
        self.time != old
    }
}

/// A ping-pong phase and the position it maps to (stored exactly, so the
/// next advance starts where this one ended).
#[derive(Clone, Copy)]
struct Point(f32, f32);

/// Positions `lo..hi`, each end included when its flag says so.
#[derive(Clone, Copy)]
struct Span(f32, bool, f32, bool);

impl Span {
    fn has(self, t: f32) -> bool {
        (t > self.0 || (self.1 && t == self.0)) && (t < self.2 || (self.3 && t == self.2))
    }

    /// The union with a span that touches it.
    fn join(self, o: Span) -> Span {
        let (lo, lo_in) = if o.0 < self.0 || (o.0 == self.0 && o.1) {
            (o.0, o.1)
        } else {
            (self.0, self.1)
        };
        let (hi, hi_in) = if o.2 > self.2 || (o.2 == self.2 && o.3) {
            (o.2, o.3)
        } else {
            (self.2, self.3)
        };
        Span(lo, lo_in, hi, hi_in)
    }
}

/// Pushes crossed key indices.
struct Keys<'a> {
    keys: &'a [f32],
    out: &'a mut Vec<usize>,
    /// Ping-pong only: the positions met so far this advance (one span, as
    /// the path is continuous); a key in it already fired.
    seen: Option<Span>,
    /// How many more indices may be pushed.
    left: usize,
}

impl Keys<'_> {
    /// Keys in `lo..hi` (each end included when its flag says so), ascending.
    fn up(&mut self, lo: f32, lo_in: bool, hi: f32, hi_in: bool) {
        let span = Span(lo, lo_in, hi, hi_in);
        let (s, e) = self.range(span);
        self.push(s..e);
    }

    /// The same range descending; equal times keep `keys` order.
    fn down(&mut self, lo: f32, lo_in: bool, hi: f32, hi_in: bool) {
        let (s, mut e) = self.range(Span(lo, lo_in, hi, hi_in));
        while e > s && self.left > 0 {
            let t = self.keys[e - 1];
            let j = s + self.keys[s..e].partition_point(|&k| k < t);
            self.push(j..e);
            e = j;
        }
    }

    fn range(&self, Span(lo, lo_in, hi, hi_in): Span) -> (usize, usize) {
        let s = (self.keys).partition_point(|&k| if lo_in { k < lo } else { k <= lo });
        let e = (self.keys).partition_point(|&k| if hi_in { k <= hi } else { k < hi });
        (s, e.max(s))
    }

    fn push(&mut self, r: std::ops::Range<usize>) {
        let Keys {
            keys,
            out,
            seen,
            left,
        } = self;
        let n = out.len();
        out.extend(
            r.filter(|&i| !seen.is_some_and(|s| s.has(keys[i])))
                .take(*left),
        );
        *left -= out.len() - n;
    }

    /// The ping-pong phase interval `a..b` (`a.0 ≤ b.0`, in `[0, 2d]`): its
    /// forward half `[0, d]` up, its backward half `(d, 2d]` down. Phase `d`
    /// belongs to the forward half only.
    fn phase(&mut self, d: f32, a: Point, a_in: bool, b: Point, b_in: bool) {
        if a.0 < d || (a.0 == d && a_in) {
            let (hi, hi_in) = if b.0 <= d { (b.1, b_in) } else { (d, true) };
            self.up(a.1, a_in, hi, hi_in);
            self.see(Span(a.1, a_in, hi, hi_in));
        }
        if b.0 > d {
            let (from, from_in) = if a.0 > d { (a.1, a_in) } else { (d, false) };
            self.down(b.1, b_in, from, from_in);
            self.see(Span(b.1, b_in, from, from_in));
        }
    }

    fn see(&mut self, span: Span) {
        self.seen = Some(self.seen.map_or(span, |s| s.join(span)));
    }
}

#[cfg(test)]
#[path = "player_tests.rs"]
mod tests;
