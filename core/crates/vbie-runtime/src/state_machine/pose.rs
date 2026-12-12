//! What a state poses and how a pose is weighted into the slots (plan Call 6).

use super::InputValue;
use super::layer::StateRun;
use crate::animation::{KeyValue, KeyedProperty, Target, lerp_color};
use crate::model::artboard::ArtboardDef;
use crate::model::state_machine::{StateDef, StateKind};

/// The samples a state poses: an AnimationState's animation; a BlendState1D's
/// two neighbours around its input; nothing for Entry, Any or Exit.
/// `floats`/`colors` give the value of a slot the lower neighbour leaves out.
pub(crate) fn sample_state(
    state: &StateDef,
    run: &StateRun,
    board: &ArtboardDef,
    inputs: &[InputValue],
    floats: &[f32],
    colors: &[u32],
) -> Vec<(Target, KeyValue)> {
    // `players[k]` plays the state's k-th animation (`StateRun::new`).
    let play = |k: usize| {
        let (a, p) = run.players.get(k)?;
        Some(samples(&board.animations[*a].props, p.time()))
    };
    match &state.kind {
        StateKind::Animation { .. } => play(0).unwrap_or_default(),
        StateKind::Blend1D { input, animations } => {
            let v = match input.and_then(|i| inputs.get(i)) {
                Some(&InputValue::Number(v)) => v,
                _ => 0.0,
            };
            // `animations` is sorted by value: the first above `v` is `hi`;
            // at or below the first value only the first plays.
            let hi = match animations.first() {
                Some(&(first, _)) if v <= first => 0,
                _ => animations.partition_point(|&(value, _)| value <= v),
            };
            let lo = hi.saturating_sub(1);
            let (Some(&(lo_value, _)), Some(mut out)) = (animations.get(lo), play(lo)) else {
                return Vec::new();
            };
            let (Some(&(hi_value, _)), Some(hi_samples), true) =
                (animations.get(hi), play(hi), hi > 0)
            else {
                return out;
            };
            let w = (v - lo_value) / (hi_value - lo_value);
            for (target, b) in hi_samples {
                // ponytail: linear scan per slot; index by target if blend
                // animations ever key hundreds of slots.
                match out.iter_mut().find(|(t, _)| *t == target) {
                    Some((_, a)) => *a = mix(*a, b, w),
                    None => out.push((target, mix(current(target, floats, colors), b, w))),
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

/// Writes `samples` into the slots: plain assignment at weight 1, else from
/// the slot's value toward the sample by `weight`. A non-finite float result
/// keeps the old value.
pub(crate) fn apply(
    samples: &[(Target, KeyValue)],
    weight: f32,
    floats: &mut [f32],
    colors: &mut [u32],
) {
    for &(target, v) in samples {
        let old = current(target, floats, colors);
        let new = if weight == 1.0 {
            v
        } else {
            mix(old, v, weight)
        };
        match (target, new) {
            (Target::Float(i), KeyValue::Float(v)) if v.is_finite() => floats[i] = v,
            (Target::Color(i), KeyValue::Color(v)) => colors[i] = v,
            _ => {}
        }
    }
}

/// Writes `from`'s value back into every slot `samples` targets.
pub(crate) fn restore(
    samples: &[(Target, KeyValue)],
    from_floats: &[f32],
    from_colors: &[u32],
    floats: &mut [f32],
    colors: &mut [u32],
) {
    for &(target, _) in samples {
        match target {
            Target::Float(i) => floats[i] = from_floats[i],
            Target::Color(i) => colors[i] = from_colors[i],
        }
    }
}

fn samples(props: &[KeyedProperty], time: f32) -> Vec<(Target, KeyValue)> {
    props
        .iter()
        .filter_map(|p| Some((p.target, p.sample(time)?)))
        .collect()
}

fn current(target: Target, floats: &[f32], colors: &[u32]) -> KeyValue {
    match target {
        Target::Float(i) => KeyValue::Float(floats[i]),
        Target::Color(i) => KeyValue::Color(colors[i]),
    }
}

/// `a + (b − a)·w` (f64 for floats), `lerp_color` for colors.
fn mix(a: KeyValue, b: KeyValue, w: f32) -> KeyValue {
    match (a, b) {
        (KeyValue::Float(a), KeyValue::Float(b)) => {
            let (a, b) = (f64::from(a), f64::from(b));
            KeyValue::Float((a + (b - a) * f64::from(w)) as f32)
        }
        (KeyValue::Color(a), KeyValue::Color(b)) => KeyValue::Color(lerp_color(a, b, w)),
        (_, b) => b,
    }
}
