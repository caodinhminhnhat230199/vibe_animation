//! One layer of a playing state machine: its current state, transitions,
//! cross-fade and pose (plan Call 3, steps 2–4; Call 6).

use std::sync::Arc;

use vbie_schema::{ConditionOp, LayerBlendMode, StateEventWhen};

use super::pose::{apply, apply_additive, blend_poses, restore, sample_state};
use super::{Fired, InputValue, LayerDebugState};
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
    /// Started and no animation moved since (Call 7: passes `t = 0`).
    fresh: bool,
}

impl StateRun {
    /// `state` started fresh: time 0, elapsed 0.
    fn new(state: Option<&StateDef>, board: &ArtboardDef) -> StateRun {
        // Build stores only animation indices of this artboard.
        let player = |a: usize| {
            let d = &board.animations[a];
            (a, AnimationPlayer::new(d.duration, d.loop_mode))
        };
        let players = match state.map(|s| &s.kind) {
            Some(&StateKind::Animation {
                animation: Some(a), ..
            }) => vec![player(a)],
            // One player per entry, so `players[k]` plays `animations[k]`.
            Some(StateKind::Blend1D { animations, .. }) => {
                animations.iter().map(|&(_, a)| player(a)).collect()
            }
            Some(StateKind::Blend2D { animations, .. }) => {
                animations.iter().map(|&(_, a)| player(a)).collect()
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
    /// With `fired`, adds the `File::events` index of every EventKey passed:
    /// animation by animation in player order (a BlendState1D's sorted by
    /// value), each in the order its playhead meets them.
    fn advance(
        &mut self,
        state: &StateDef,
        board: &ArtboardDef,
        values: &[InputValue],
        dt: f32,
        mut fired: Option<&mut Fired>,
    ) {
        let speed = match state.kind {
            StateKind::Animation {
                speed, speed_input, ..
            } => match speed_input.and_then(|i| values.get(i)) {
                Some(&InputValue::Number(v)) => speed * v,
                _ => speed,
            },
            _ => 1.0,
        };
        let scaled = |a: usize| dt * board.animations[a].speed * speed;
        let fresh = self.fresh;
        for (a, player) in &mut self.players {
            let s = scaled(*a);
            if s > 0.0 {
                // A step the player takes ends `fresh`, even one landing on
                // the start time.
                self.fresh &= !s.is_finite();
                let _moved = match fired.as_deref_mut() {
                    Some(fired) => board.animations[*a].advance(player, s, fresh, fired),
                    None => player.advance(s),
                };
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

/// What a mix fades from.
enum Source {
    /// The state that was current when the transition fired (index in
    /// `LayerDef::states`), still playing.
    State(usize, StateRun),
    /// The transition interrupted a running mix: only the snapshot, the
    /// blended pose of the advance before.
    Pose,
}

/// A running cross-fade (Call 6).
struct Mix {
    source: Source,
    /// The slots when the mix first played; a slot of the target's pose fades
    /// from here unless the source keys it, so the fade is frame-rate free.
    from: Option<(Vec<f32>, Vec<u32>)>,
    /// Unscaled seconds since the transition fired.
    // ponytail: an f32 sum of `dt` drifts over very long mixes (≈1e-7 per
    // step); keep an f64 clock if authors see the end land a frame off.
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
    /// 1-slot per trigger input buffered while a non-interruptible mix blocks transitions.
    pending_triggers: Vec<bool>,
    /// Fired this advance, in order: the transition's StateEvents, then the
    /// EventKeys; the caller starts and queues it.
    pub(super) fired: Fired,
}

impl LayerRun {
    /// A fresh layer is at its EntryState.
    pub fn new(layer: &LayerDef, board: &ArtboardDef, input_count: usize) -> LayerRun {
        LayerRun {
            state: layer.entry,
            run: StateRun::new(layer.entry.and_then(|e| layer.states.get(e)), board),
            mix: None,
            pending_triggers: vec![false; input_count],
            fired: Fired::default(),
        }
    }

    /// The current state's object id (ExitState included); `None` when inert.
    pub fn state_id(&self, layer: &LayerDef) -> Option<u32> {
        Some(layer.states.get(self.state?)?.id)
    }

    pub fn debug_state(&self, layer: &LayerDef, layer_index: usize) -> LayerDebugState {
        let cur = self.state.and_then(|s| layer.states.get(s));
        let (mix_from_state_id, mix_progress) = match &self.mix {
            Some(m) if m.duration > 0.0 => {
                let from_id = match &m.source {
                    Source::State(si, _) => layer.states.get(*si).map(|s| s.id),
                    Source::Pose => None,
                };
                (from_id, Some((m.t / m.duration).clamp(0.0, 1.0)))
            }
            _ => (None, None),
        };
        LayerDebugState {
            layer_index,
            active_state_id: cur.map(|s| s.id),
            active_state_name: cur.map(|s| s.name.clone()).unwrap_or_default(),
            mix_from_state_id,
            mix_progress,
        }
    }

    pub fn force_state(&mut self, layer: &LayerDef, board: &ArtboardDef, state_id: u32) -> bool {
        let Some(idx) = layer.states.iter().position(|s| s.id == state_id) else {
            return false;
        };
        self.state = Some(idx);
        self.run = StateRun::new(layer.states.get(idx), board);
        self.mix = None;
        self.pending_triggers.fill(false);
        true
    }

    /// The current state, unless the layer is inert or at Exit.
    fn current<'l>(&self, layer: &'l LayerDef) -> Option<&'l StateDef> {
        let s = layer.states.get(self.state?)?;
        (!matches!(s.kind, StateKind::Exit)).then_some(s)
    }

    /// Step 2: unless a non-interruptible mix runs, fires the first passing
    /// transition, AnyState's first (except those to the current state), then
    /// the current state's. `duration > 0` starts a mix from the current state,
    /// or, when it interrupts a running mix, from that mix's last pose.
    pub fn transition(
        &mut self,
        layer: &LayerDef,
        board: &ArtboardDef,
        values: &[InputValue],
        triggers: &[bool],
    ) {
        if self.mix.as_ref().is_some_and(|m| !m.interruptible) {
            for (slot, &t) in self.pending_triggers.iter_mut().zip(triggers) {
                *slot |= t;
            }
            return;
        }
        let (Some(cur), Some(from_state)) = (self.current(layer), self.state) else {
            self.pending_triggers.fill(false);
            return;
        };
        let pending = &self.pending_triggers;
        let any = layer.any.and_then(|a| layer.states.get(a));
        let next = (any.map_or(&[][..], |s| &s.transitions).iter())
            .filter(|t| t.target != self.state)
            .chain(&cur.transitions)
            .find(|t| t.target.is_some() && self.passes(t, cur, board, values, triggers, pending));
        self.pending_triggers.fill(false);
        let Some((t, target)) = next.and_then(|t| Some((t, t.target?))) else {
            return;
        };
        // The source's exit StateEvents, then the target's enter ones.
        let to = layer.states.get(target).map_or(&[][..], |s| &s.events);
        for (when, events) in [
            (StateEventWhen::Exit, &cur.events[..]),
            (StateEventWhen::Enter, to),
        ] {
            (self.fired).extend(events.iter().filter(|e| e.0 == when).map(|e| e.1));
        }
        let old = std::mem::replace(
            &mut self.run,
            StateRun::new(layer.states.get(target), board),
        );
        self.state = Some(target);
        let source = match self.mix {
            Some(_) => Source::Pose,
            None => Source::State(from_state, old),
        };
        self.mix = (t.duration > 0.0).then(|| Mix {
            source,
            from: None,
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
        pending_triggers: &[bool],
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
        gate && t
            .conditions
            .iter()
            .all(|c| holds(c, values, triggers, pending_triggers))
    }

    /// Steps 3–4: advances the current state (its EventKeys go to `fired`;
    /// the mix source's fire nothing), the mix source and the mix clock by
    /// `dt` (finite, non-negative), then poses. While mixing: the
    /// snapshot into every slot of the current pose, the source at weight 1,
    /// then the current pose at `interp(t / duration)`. Otherwise the current
    /// state alone.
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
        self.run
            .advance(cur, board, values, dt, Some(&mut self.fired));
        let additive = layer.blend == LayerBlendMode::Additive;
        let Some(m) = self.mix.as_mut().filter(|m| m.t + dt < m.duration) else {
            self.mix = None;
            let pose = sample_state(cur, &self.run, board, values);
            if additive {
                apply_additive(&pose, 1.0, board, floats, colors);
            } else {
                apply(&pose, 1.0, floats, colors);
            }
            return;
        };
        m.t += dt;
        let p = m.t / m.duration;
        let weight = m.interp.as_ref().map_or(p, |i| i.transform(p));
        let pose = sample_state(cur, &self.run, board, values);
        if additive {
            let blended = match &mut m.source {
                Source::State(s, run) => {
                    if let Some(src) = layer.states.get(*s) {
                        run.advance(src, board, values, dt, None);
                        let src_pose = sample_state(src, run, board, values);
                        blend_poses(&src_pose, &pose, weight, board)
                    } else {
                        blend_poses(&[], &pose, weight, board)
                    }
                }
                Source::Pose => blend_poses(&[], &pose, weight, board),
            };
            apply_additive(&blended, 1.0, board, floats, colors);
            return;
        }
        let (snap_f, snap_c) = m
            .from
            .get_or_insert_with(|| (floats.to_vec(), colors.to_vec()));
        restore(&pose, snap_f, snap_c, floats, colors);
        if let Source::State(s, run) = &mut m.source
            && let Some(src) = layer.states.get(*s)
        {
            run.advance(src, board, values, dt, None);
            let source = sample_state(src, run, board, values);
            apply(&source, 1.0, floats, colors);
        }
        apply(&pose, weight, floats, colors);
    }
}

/// Whether a condition holds; a bool reads as 1 or 0 against 1 (Call 2).
fn holds(
    c: &ConditionDef,
    values: &[InputValue],
    triggers: &[bool],
    pending_triggers: &[bool],
) -> bool {
    match *c {
        ConditionDef::Bool { input, op } => match values.get(input) {
            Some(&InputValue::Bool(v)) => compare(if v { 1.0 } else { 0.0 }, op, 1.0),
            _ => false,
        },
        ConditionDef::Number { input, op, value } => match values.get(input) {
            Some(&InputValue::Number(v)) => compare(v, op, value),
            _ => false,
        },
        ConditionDef::Trigger { input } => {
            triggers.get(input) == Some(&true) || pending_triggers.get(input) == Some(&true)
        }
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
