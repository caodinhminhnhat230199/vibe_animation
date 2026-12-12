//! One layer of a playing state machine: its current state, transitions and
//! pose (plan Call 3, steps 2–4).

use vbie_schema::ConditionOp;

use super::InputValue;
use crate::animation::{AnimationPlayer, apply};
use crate::model::artboard::ArtboardDef;
use crate::model::state_machine::{ConditionDef, LayerDef, StateDef, StateKind, TransitionDef};

/// The playing animations of one active state.
pub(crate) struct StateRun {
    /// `(animation, player)`; an AnimationState has at most one.
    players: Vec<(usize, AnimationPlayer)>,
    /// Scaled seconds since the state started, unwrapped.
    elapsed: f32,
    /// Started and not advanced since.
    #[expect(dead_code, reason = "read from Task 5")]
    fresh: bool,
}

impl StateRun {
    /// `state` started fresh: time 0, elapsed 0.
    fn new(state: Option<&StateDef>, board: &ArtboardDef) -> StateRun {
        let players = match state.map(|s| &s.kind) {
            Some(&StateKind::Animation {
                animation: Some(a), ..
            }) => (board.animations.get(a))
                .map(|d| (a, AnimationPlayer::new(d.duration, d.loop_mode)))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        StateRun {
            players,
            elapsed: 0.0,
            fresh: true,
        }
    }
}

pub(crate) struct LayerRun {
    /// Index in `LayerDef::states`; `None` = inert (no EntryState).
    state: Option<usize>,
    run: StateRun,
}

impl LayerRun {
    /// A fresh layer is at its EntryState.
    pub fn new(layer: &LayerDef, board: &ArtboardDef) -> LayerRun {
        LayerRun {
            state: layer.entry,
            run: StateRun::new(layer.entry.and_then(|e| layer.states.get(e)), board),
        }
    }

    /// The current state, unless the layer is inert or at Exit.
    fn current<'l>(&self, layer: &'l LayerDef) -> Option<&'l StateDef> {
        let s = layer.states.get(self.state?)?;
        (!matches!(s.kind, StateKind::Exit)).then_some(s)
    }

    /// Step 2: fires the first passing transition, AnyState's first (except
    /// those to the current state), then the current state's.
    pub fn transition(
        &mut self,
        layer: &LayerDef,
        board: &ArtboardDef,
        values: &[InputValue],
        triggers: &[bool],
    ) {
        let Some(cur) = self.current(layer) else {
            return;
        };
        let any = layer.any.and_then(|a| layer.states.get(a));
        let target = (any.map_or(&[][..], |s| &s.transitions).iter())
            .filter(|t| t.target != self.state)
            .chain(&cur.transitions)
            .find(|t| t.target.is_some() && self.passes(t, cur, board, values, triggers))
            .and_then(|t| t.target);
        if let Some(target) = target {
            // Switches at once, also for `duration > 0` (the mix comes in Task 4).
            self.state = Some(target);
            self.run = StateRun::new(layer.states.get(target), board);
        }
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

    /// Steps 3–4: advances an AnimationState's animation by `dt` (finite,
    /// non-negative) × both speeds, once, and poses it.
    pub fn play(
        &mut self,
        layer: &LayerDef,
        board: &ArtboardDef,
        dt: f32,
        floats: &mut [f32],
        colors: &mut [u32],
    ) {
        let Some(StateKind::Animation { speed, .. }) = self.current(layer).map(|s| &s.kind) else {
            return;
        };
        let Some((a, player)) = self.run.players.first_mut() else {
            return;
        };
        let d = &board.animations[*a];
        let scaled = dt * d.speed * speed;
        if scaled > 0.0 {
            player.advance(scaled);
            // ponytail: an f32 sum of steps can land just under
            // `exitTime × duration`, opening the gate one frame late; keep
            // an f64 or compare with a small epsilon if authors hit it.
            self.run.elapsed += scaled;
        }
        apply(&d.props, player.time(), floats, colors);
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
