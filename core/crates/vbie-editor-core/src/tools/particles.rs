//! `particle_burst`: a seeded burst of particles cloned from one template node. Each particle flies
//! from a center at its own speed and angle (with gravity), spins, shrinks and fades over its
//! lifetime. Baked into keys, so every runtime plays the same burst. One undo step.

use serde::Deserialize;
use serde_json::{Value as Json, json};
use vbie_schema::props;

use crate::doc::float_or_default as float;
use crate::{EditError, Editor};

use super::motion_fx::noise;
use super::{ToolResult, args, clone, refs};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BurstArgs {
    source_id: u32,
    /// Particles in total, the template included (2..=33).
    count: usize,
    animation_id: u32,
    #[serde(default)]
    start_time: f32,
    lifetime: f32,
    /// Defaults to the template's position.
    center: Option<[f32; 2]>,
    /// Pixels per second, [min, max].
    #[serde(default = "speed")]
    speed: [f32; 2],
    /// Radians, [from, to]; 0 points right, angles grow clockwise.
    #[serde(default = "angle")]
    angle: [f32; 2],
    /// Radians per second, the most a particle spins either way.
    #[serde(default)]
    spin: f32,
    /// Pixels per second squared, downward.
    #[serde(default)]
    gravity: f32,
    /// Scale at the end of the lifetime.
    #[serde(default = "shrink")]
    shrink: f32,
    #[serde(default)]
    seed: u64,
}

fn speed() -> [f32; 2] {
    [80.0, 160.0]
}
fn angle() -> [f32; 2] {
    [0.0, std::f32::consts::TAU]
}
fn shrink() -> f32 {
    0.3
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: BurstArgs = args(value)?;
    let numbers = [
        input.start_time,
        input.lifetime,
        input.spin,
        input.gravity,
        input.shrink,
        input.speed[0],
        input.speed[1],
        input.angle[0],
        input.angle[1],
    ];
    if !(2..=33).contains(&input.count)
        || !numbers.iter().all(|v| v.is_finite())
        || input.lifetime <= 0.0
        || input.start_time < 0.0
        || input.speed[0] < 0.0
        || input.speed[1] < input.speed[0]
        || input.shrink < 0.0
        || input
            .center
            .is_some_and(|c| !c.iter().all(|v| v.is_finite()))
    {
        return Err(EditError::BadQuery("count 2..=33, positive lifetime, speed [min<=max] >= 0 and finite numbers are required".into()));
    }
    let source = editor
        .doc
        .get(input.source_id)
        .ok_or(EditError::UnknownId(input.source_id))?;
    let [cx, cy] = input
        .center
        .unwrap_or([float(source, props::X), float(source, props::Y)]);
    let (sx, sy, rot) = (
        float(source, props::SCALE_X),
        float(source, props::SCALE_Y),
        float(source, props::ROTATION),
    );
    let needs_tx = !editor.in_transaction();
    if needs_tx {
        editor.begin()?;
    }
    let result = (|| -> Result<Json, EditError> {
        let cloned = match clone::call(
            editor,
            &json!({"sourceId": input.source_id, "count": input.count - 1}),
        )? {
            ToolResult::Json(v) => v,
            ToolResult::Png(_) => return Err(EditError::BadQuery("unexpected image".into())),
        };
        let mut ids = vec![json!(input.source_id)];
        ids.extend(cloned["roots"].as_array().cloned().unwrap_or_default());
        let (t0, life) = (input.start_time, input.lifetime);
        let ease_out = json!({"type": "cubic", "x1": 0.22, "y1": 1, "x2": 0.36, "y2": 1});
        let linear = json!({"type": "linear"});
        let hold = json!({"type": "hold"});
        let mut commands = Vec::new();
        for (i, id) in ids.iter().enumerate() {
            let r = |track: u64| (noise(input.seed, i as u32, track, 0) + 1.0) / 2.0; // 0..1
            let a = input.angle[0] + (input.angle[1] - input.angle[0]) * r(1);
            let v = input.speed[0] + (input.speed[1] - input.speed[0]) * r(2);
            let (vx, vy) = (v * a.cos(), v * a.sin());
            let spin = input.spin * (2.0 * r(3) - 1.0);
            let at = |t: f32| (cx + vx * t, cy + vy * t + 0.5 * input.gravity * t * t);
            let mut key = |prop: &str, time: f32, value: f32, ease: &Json| {
                commands.push(json!({"op": "setKeyframe", "animationId": input.animation_id, "id": id, "key": prop,
                    "time": time, "value": value, "interpolation": ease}));
            };
            let (_, my) = at(life / 2.0);
            let (ex, ey) = at(life);
            if t0 > 0.0 {
                key("opacity", 0.0, 0.0, &hold);
            }
            key("opacity", t0, 1.0, &linear);
            key("opacity", t0 + life * 0.6, 1.0, &linear);
            key("opacity", t0 + life, 0.0, &linear);
            key("x", t0, cx, &linear);
            key("x", t0 + life, ex, &linear);
            key("y", t0, cy, &linear);
            key("y", t0 + life / 2.0, my, &linear);
            key("y", t0 + life, ey, &linear);
            for (prop, base) in [("scaleX", sx), ("scaleY", sy)] {
                key(prop, t0, base, &ease_out);
                key(prop, t0 + life, base * input.shrink, &linear);
            }
            key("rotation", t0, rot, &linear);
            key("rotation", t0 + life, rot + spin * life, &linear);
        }
        for chunk in commands.chunks(250) {
            refs::apply_commands_with_refs(editor, &json!({ "commands": chunk }))?;
        }
        Ok(json!({"ids": ids}))
    })();
    match (needs_tx, result) {
        (true, Ok(v)) => {
            editor.commit()?;
            Ok(ToolResult::Json(v))
        }
        (true, Err(e)) => {
            let _ = editor.rollback();
            Err(e)
        }
        (false, r) => r.map(ToolResult::Json),
    }
}
