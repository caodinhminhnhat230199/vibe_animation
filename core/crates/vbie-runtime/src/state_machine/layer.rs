//! One layer of a playing state machine: its current state, transitions,
//! cross-fade and pose (plan Call 3, steps 2–4; Call 6).

use std::sync::Arc;

use vbie_schema::ConditionOp;

use super::InputValue;
use super::pose::{apply, sample_state};
use crate::animation::{AnimationPlayer, Interpolator};
use crate::model::artboard::ArtboardDef;
use crate::model::state_machine::{ConditionDef, LayerDef, StateDef, StateKind, TransitionDef};

/// The playing animations of one active state.
pub(crate) struct StateRun {
    /// `(animation, player)`: an AnimationState's one, or a BlendState1D's in
    /// the order of its `animations`.
    pub(super) players: Vec<(usize, AnimationPlayer)>,
    /// Scaled seconds since the state started, unwrapped.
    elapsed: f32,
    /// Started and not advanced since.
    #[expect(dead_code, reason = "read from Task 5")]
    fresh: bool,
}

impl StateRun {
    /// `state` started fresh: time 0, elapsed 0.
    fn new(state: Option<&StateDef>, board: &ArtboardDef) -> StateRun {
        let player = |a: usize| {
            (board.animations.get(a)).map(|d| (a, AnimationPlayer::new(d.duration, d.loop_mode)))
        };
        let players = match state.map(|s| &s.kind) {
            Some(&StateKind::Animation {
                animation: Some(a), ..
            }) => player(a).into_iter().collect(),
            Some(StateKind::Blend1D { animations, .. }) => {
                animations.iter().filter_map(|&(_, a)| player(a)).collect()
            }
            _ => Vec::new(),
        };
        StateRun {
            players,
            elapsed: 0.0,
            fresh: true,
        }
    }

    /// Step 3: advances every animation by `dt` (finite, non-negative) × its
    /// speed × the AnimationState speed; a non-positive product plays nothing.
    fn advance(&mut self, state: &StateDef, board: &ArtboardDef, dt: f32) {
        let speed = match state.kind {
            StateKind::Animation { speed, .. } => speed,
            _ => 1.0,
        };
        let scaled = |a: usize| dt * board.animations[a].speed * speed;
        for (a, player) in &mut self.players {
            let s = scaled(*a);
            if s > 0.0 {
                player.advance(s);
            }
        }
        // Once per advance, by the first animation's step (an AnimationState's
        // only one; only AnimationStates read it).
        // ponytail: an f32 sum of steps can land just under
        // `exitTime × duration`, opening the gate one frame late; keep an f64
        // or compare with a small epsilon if authors hit it.
        if let Some(s) = self.players.first().map(|&(a, _)| scaled(a))
            && s > 0.0
        {
            self.elapsed += s;
        }
    }
}

/// A running cross-fade from the state that was current when its transition
/// fired.
struct Mix {
    /// Index in `LayerDef::states`.
    state: usize,
    run: StateRun,
    /// Unscaled seconds since the transition fired.
    t: f32,
    duration: f32,
    interruptible: bool,
    interp: Option<Arc<dyn Interpolator + Send + Sync>>,
}

pub(crate) struct LayerRun {
    /// Index in `LayerDef::states`; `None` = inert (no EntryState).
    state: Option<usize>,
    run: StateRun,
    mix: Option<Mix>,
}

impl LayerRun {
    /// A fresh layer is at its EntryState.
    pub fn new(layer: &LayerDef, board: &ArtboardDef) -> LayerRun {
        LayerRun {
            state: layer.entry,
            run: StateRun::new(layer.entry.and_then(|e| layer.states.get(e)), board),
            mix: None,
        }
    }

    /// The current state, unless the layer is inert or at Exit.
    fn current<'l>(&self, layer: &'l LayerDef) -> Option<&'l StateDef> {
        let s = layer.states.get(self.state?)?;
        (!matches!(s.kind, StateKind::Exit)).then_some(s)
    }

    /// Step 2: unless a non-interruptible mix runs, fires the first passing
    /// transition, AnyState's first (except those to the current state), then
    /// the current state's. `duration > 0` starts a mix from the current state,
    /// dropping a running one.
    pub fn transition(
        &mut self,
        layer: &LayerDef,
        board: &ArtboardDef,
        values: &[InputValue],
        triggers: &[bool],
    ) {
        if self.mix.as_ref().is_some_and(|m| !m.interruptible) {
            return;
        }
        let (Some(cur), Some(from)) = (self.current(layer), self.state) else {
            return;
        };
        let any = layer.any.and_then(|a| layer.states.get(a));
        let fired = (any.map_or(&[][..], |s| &s.transitions).iter())
            .filter(|t| t.target != self.state)
            .chain(&cur.transitions)
            .find(|t| t.target.is_some() && self.passes(t, cur, board, values, triggers));
        let Some((t, target)) = fired.and_then(|t| Some((t, t.target?))) else {
            return;
        };
        let old = std::mem::replace(
            &mut self.run,
            StateRun::new(layer.states.get(target), board),
        );
        self.state = Some(target);
        self.mix = (t.duration > 0.0).then(|| Mix {
            state: from,
            run: old,
            t: 0.0,
            duration: t.duration,
            interruptible: t.interruptible,
            interp: t.interp.clone(),
        });
    }

    fn passes(
        &self,
        t: &TransitionDef,
        cur: &StateDef,
        board: &ArtboardDef,
        values: &[InputValue],
        triggers: &[bool],
    ) -> bool {
        // Exit time (NaN or ≤ 0 = none) waits for `elapsed ≥ exitTime ×
        // duration` only while an AnimationState plays a resolved animation
        // at a positive speed; otherwise it counts as met.
        let playing = match (&cur.kind, self.run.players.first()) {
            (&StateKind::Animation { speed, .. }, Some(&(a, _))) => {
                let d = &board.animations[a];
                (d.speed * speed > 0.0).then_some(d.duration)
            }
            _ => None,
        };
        let gate = if t.exit_time > 0.0 {
            playing.is_none_or(|d| self.run.elapsed >= t.exit_time * d)
        } else {
            true
        };
        gate && t.conditions.iter().all(|c| holds(c, values, triggers))
    }

    /// Steps 3–4: advances the current state, the mix source and the mix
    /// clock by `dt` (finite, non-negative), then poses: the source at weight
    /// 1 and the current state at `interp(t / duration)` while mixing, the
    /// current state alone otherwise.
    pub fn play(
        &mut self,
        layer: &LayerDef,
        board: &ArtboardDef,
        values: &[InputValue],
        dt: f32,
        floats: &mut [f32],
        colors: &mut [u32],
    ) {
        let Some(cur) = self.current(layer) else {
            return;
        };
        self.run.advance(cur, board, dt);
        let mut weight = 1.0;
        if let Some(m) = &mut self.mix {
            m.t += dt;
            match layer.states.get(m.state) {
                Some(src) if m.t < m.duration => {
                    m.run.advance(src, board, dt);
                    let source = sample_state(src, &m.run, board, values, floats, colors);
                    apply(&source, 1.0, floats, colors);
                    let p = m.t / m.duration;
                    weight = m.interp.as_ref().map_or(p, |i| i.transform(p));
                }
                _ => self.mix = None,
            }
        }
        let pose = sample_state(cur, &self.run, board, values, floats, colors);
        apply(&pose, weight, floats, colors);
    }
}

/// Whether a condition holds; a bool reads as 1 or 0 against 1 (Call 2).
fn holds(c: &ConditionDef, values: &[InputValue], triggers: &[bool]) -> bool {
    match *c {
        ConditionDef::Bool { input, op } => match values.get(input) {
            Some(&InputValue::Bool(v)) => compare(if v { 1.0 } else { 0.0 }, op, 1.0),
            _ => false,
        },
        ConditionDef::Number { input, op, value } => match values.get(input) {
            Some(&InputValue::Number(v)) => compare(v, op, value),
            _ => false,
        },
        ConditionDef::Trigger { input } => triggers.get(input) == Some(&true),
        ConditionDef::Never => false,
    }
}

fn compare(a: f32, op: ConditionOp, b: f32) -> bool {
    match op {
        ConditionOp::Equal => a == b,
        ConditionOp::NotEqual => a != b,
        ConditionOp::Less => a < b,
        ConditionOp::LessOrEqual => a <= b,
        ConditionOp::Greater => a > b,
        ConditionOp::GreaterOrEqual => a >= b,
    }
}
