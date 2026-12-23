//! Lints transitions whose `exitTime` was written in seconds: it is a multiple of the source
//! animation's duration (ADR-0007), so 2.4 on a 2.4 s one-shot freezes on its last pose for 3.36 s.

use vbie_format::Value;
use vbie_schema::{props, types};

use super::{Warnings, object_name};
use crate::EditDocument;
use crate::doc::float_or_default as float;

/// Warns only for one-shots: on a loop, values above 1 count whole passes and are legitimate.
pub(super) fn lint(doc: &EditDocument, warnings: &mut Warnings) {
    for t in &doc.document().objects {
        if t.type_key != types::STATE_TRANSITION {
            continue;
        }
        let exit = float(t, props::EXIT_TIME);
        if !exit.is_finite() || exit <= 1.0 {
            continue;
        }
        let Some(state) = t
            .parent_id()
            .and_then(|id| doc.get(id))
            .filter(|state| state.type_key == types::ANIMATION_STATE)
        else {
            continue;
        };
        let Some(anim) = state
            .reference(props::ANIMATION_ID)
            .and_then(|id| doc.get(id))
        else {
            continue;
        };
        // The runtime counts the gate as met when the speed product is not positive.
        let speed = float(anim, props::SPEED) * float(state, props::SPEED);
        if speed.is_nan() || speed <= 0.0 {
            continue;
        }
        let one_shot = matches!(
            anim.get(props::LOOP),
            None | Some(Value::Enum(0) | Value::Uint(0))
        );
        let duration = float(anim, props::DURATION);
        if !one_shot || !duration.is_finite() || duration <= 0.0 {
            continue;
        }
        let name = object_name(anim, "Animation");
        let leaves = exit * duration;
        warnings.push(
            "exitTime",
            (anim.id(), &name),
            (t.id(), "transition"),
            "exitTime",
            format!(
                "exitTime {exit} is a multiple of the {duration} s one-shot {name}, not seconds: it holds until {} s of animation time, {} s past its end",
                round(leaves),
                round(leaves - duration)
            ),
            "Set exitTime to 1 to leave when the animation ends; for a deliberate hold, lengthen the animation instead.",
        );
    }
}

fn round(seconds: f32) -> f32 {
    (seconds * 100.0).round() / 100.0
}
