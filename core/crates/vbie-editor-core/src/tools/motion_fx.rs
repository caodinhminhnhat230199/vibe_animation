//! Expressive `animate_preset` recipes (squash and stretch, anticipation, overshoot, shake, radial
//! burst, twinkle, suck-in, shockwave, draw-on): each target gets keyframes with their easing inline.

use serde::Deserialize;
use serde_json::json;
use vbie_schema::{props, types};

use crate::doc::float_or_default;
use crate::{Command, EditDocument, EditError, Editor, Interpolation, Key};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum FxPreset {
    SquashStretch,
    Anticipation,
    Overshoot,
    Shake,
    RadialBurst,
    Twinkle,
    SuckIn,
    Shockwave,
    DrawOn,
    Wiggle,
    Flicker,
}

pub(super) struct FxTarget {
    pub id: u32,
    pub t0: f32,
    pub duration: f32,
    pub intensity: f32,
    /// Where burst and suck-in start or end, in the targets' parent space.
    pub center: [f32; 2],
    /// Wiggle and flicker draw their offsets from this seed (mixed with the target id).
    pub seed: u64,
}

/// A number in -1..=1 that depends only on `seed`, the target, the track and the key index.
pub(super) fn noise(seed: u64, id: u32, track: u64, index: u64) -> f32 {
    let mut x = seed
        ^ u64::from(id).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (track << 32)
        ^ index.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    (x >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}

/// Keys at 8 even steps whose last value equals the first, so a looping animation has no seam.
fn looped(
    base: f32,
    amplitude: f32,
    seed: u64,
    id: u32,
    track: u64,
) -> Vec<(f32, f32, Interpolation)> {
    (0..=8u64)
        .map(|i| {
            let value = if i == 8 {
                base + amplitude * noise(seed, id, track, 0)
            } else {
                base + amplitude * noise(seed, id, track, i)
            };
            (i as f32 / 8.0, value, EASE_IN_OUT)
        })
        .collect()
}

const fn cubic(x1: f32, y1: f32, x2: f32, y2: f32) -> Interpolation {
    Interpolation::Cubic { x1, y1, x2, y2 }
}
const EASE_OUT: Interpolation = cubic(0.22, 1.0, 0.36, 1.0);
const EASE_IN: Interpolation = cubic(0.55, 0.0, 1.0, 0.45);
const EASE_IN_OUT: Interpolation = cubic(0.45, 0.0, 0.55, 1.0);
const OUT_BACK: Interpolation = cubic(0.34, 1.56, 0.64, 1.0);
const IN_BACK: Interpolation = cubic(0.36, 0.0, 0.66, -0.56);
const SPRING: Interpolation = Interpolation::Spring {
    mass: Some(1.0),
    stiffness: Some(260.0),
    damping: Some(18.0),
    settle: None,
};

/// A property's keys as (fraction of the duration, value, easing of the segment that starts there).
type Track = (&'static str, Vec<(f32, f32, Interpolation)>);

pub(super) fn keys(
    doc: &EditDocument,
    animation_id: u32,
    preset: FxPreset,
    target: &FxTarget,
) -> Result<Vec<Command>, EditError> {
    let obj = doc.get(target.id).ok_or(EditError::UnknownId(target.id))?;
    let f = |key| float_or_default(obj, key);
    let (x, y, sx, sy, op, rot) = (
        f(props::X),
        f(props::Y),
        f(props::SCALE_X),
        f(props::SCALE_Y),
        f(props::OPACITY),
        f(props::ROTATION),
    );
    let i = target.intensity;
    let [cx, cy] = target.center;
    let tracks: Vec<Track> = match preset {
        FxPreset::SquashStretch => vec![
            (
                "scaleY",
                vec![
                    (0.0, sy, EASE_OUT),
                    (0.25, sy * (1.0 - 0.08 * i), EASE_IN_OUT),
                    (0.6, sy * (1.0 + 0.08 * i), SPRING),
                    (1.0, sy, SPRING),
                ],
            ),
            (
                "scaleX",
                vec![
                    (0.0, sx, EASE_OUT),
                    (0.25, sx * (1.0 + 0.06 * i), EASE_IN_OUT),
                    (0.6, sx * (1.0 - 0.05 * i), SPRING),
                    (1.0, sx, SPRING),
                ],
            ),
        ],
        FxPreset::Anticipation => vec![
            (
                "y",
                vec![
                    (0.0, y, EASE_IN_OUT),
                    (0.35, y + 8.0 * i, OUT_BACK),
                    (1.0, y, EASE_OUT),
                ],
            ),
            (
                "scaleY",
                vec![
                    (0.0, sy, EASE_IN_OUT),
                    (0.35, sy * (1.0 - 0.06 * i), OUT_BACK),
                    (1.0, sy, EASE_OUT),
                ],
            ),
        ],
        FxPreset::Overshoot => vec![
            ("y", vec![(0.0, y - 24.0 * i, OUT_BACK), (1.0, y, EASE_OUT)]),
            ("opacity", vec![(0.0, 0.0, EASE_OUT), (0.4, op, EASE_OUT)]),
        ],
        FxPreset::Shake => {
            let a = 2.0 * i;
            vec![(
                "x",
                [0.0, a, -a, a * 0.6, -a * 0.4, 0.0]
                    .iter()
                    .enumerate()
                    .map(|(n, d)| (n as f32 / 5.0, x + d, EASE_IN_OUT))
                    .collect(),
            )]
        }
        FxPreset::RadialBurst => vec![
            ("x", vec![(0.0, cx, OUT_BACK), (1.0, x, EASE_OUT)]),
            ("y", vec![(0.0, cy, OUT_BACK), (1.0, y, EASE_OUT)]),
            ("scaleX", vec![(0.0, 0.0, OUT_BACK), (1.0, sx, EASE_OUT)]),
            ("scaleY", vec![(0.0, 0.0, OUT_BACK), (1.0, sy, EASE_OUT)]),
            (
                "rotation",
                vec![
                    (0.0, rot - std::f32::consts::FRAC_PI_2, EASE_OUT),
                    (1.0, rot, EASE_OUT),
                ],
            ),
        ],
        FxPreset::Twinkle => vec![
            (
                "scaleX",
                vec![
                    (0.0, sx, EASE_IN_OUT),
                    (0.5, sx * (1.0 + 0.25 * i), EASE_IN_OUT),
                    (1.0, sx, EASE_IN_OUT),
                ],
            ),
            (
                "scaleY",
                vec![
                    (0.0, sy, EASE_IN_OUT),
                    (0.5, sy * (1.0 + 0.25 * i), EASE_IN_OUT),
                    (1.0, sy, EASE_IN_OUT),
                ],
            ),
            (
                "opacity",
                vec![
                    (0.0, op, EASE_IN_OUT),
                    (0.5, (op * (1.0 - 0.4 * i)).max(0.1), EASE_IN_OUT),
                    (1.0, op, EASE_IN_OUT),
                ],
            ),
        ],
        FxPreset::SuckIn => vec![
            ("x", vec![(0.0, x, IN_BACK), (1.0, cx, EASE_IN)]),
            ("y", vec![(0.0, y, IN_BACK), (1.0, cy, EASE_IN)]),
            ("scaleX", vec![(0.0, sx, EASE_IN), (1.0, 0.0, EASE_IN)]),
            ("scaleY", vec![(0.0, sy, EASE_IN), (1.0, 0.0, EASE_IN)]),
        ],
        FxPreset::Shockwave => vec![
            (
                "scaleX",
                vec![
                    (0.0, 0.2 * sx, EASE_OUT),
                    (1.0, (1.0 + 0.6 * i) * sx, EASE_OUT),
                ],
            ),
            (
                "scaleY",
                vec![
                    (0.0, 0.2 * sy, EASE_OUT),
                    (1.0, (1.0 + 0.6 * i) * sy, EASE_OUT),
                ],
            ),
            (
                "opacity",
                vec![(0.0, 0.8 * op.max(0.01), EASE_OUT), (1.0, 0.0, EASE_OUT)],
            ),
        ],
        FxPreset::DrawOn => return draw_on(doc, animation_id, target),
        FxPreset::Wiggle => vec![
            ("x", looped(x, 6.0 * i, target.seed, target.id, 1)),
            ("y", looped(y, 6.0 * i, target.seed, target.id, 2)),
            ("rotation", looped(rot, 0.06 * i, target.seed, target.id, 3)),
        ],
        FxPreset::Flicker => {
            let mut frames = looped(0.0, 1.0, target.seed, target.id, 4);
            for (_, value, _) in &mut frames {
                *value = op * (0.7 + 0.3 * (*value).clamp(-1.0, 1.0));
            }
            vec![("opacity", frames)]
        }
    };
    Ok(commands(animation_id, target.id, target, tracks))
}

/// Gives every Stroke under `targets` that has no TrimPath one, so its line can be drawn.
pub(super) fn add_missing_trims(editor: &mut Editor, targets: &[u32]) -> Result<(), EditError> {
    fn find(doc: &EditDocument, id: u32, out: &mut Vec<serde_json::Value>) {
        if doc.get(id).is_some_and(|o| o.type_key == types::STROKE) {
            let mut trims = Vec::new();
            super::motion::find_trim_paths(doc, id, &mut trims);
            if trims.is_empty() {
                out.push(json!({"op": "create", "object": {"type": "TrimPath", "parentId": id}}));
            }
            return;
        }
        for child in doc.children(Some(id)) {
            find(doc, child, out);
        }
    }
    let mut commands = Vec::new();
    for &id in targets {
        if editor.doc.get(id).is_none() {
            return Err(EditError::UnknownId(id));
        }
        find(&editor.doc, id, &mut commands);
    }
    super::apply_all(editor, commands)?;
    Ok(())
}

/// Draws each TrimPath under the target on (`end` 0 to 1), then retracts it (`start` 0 to 1).
fn draw_on(
    doc: &EditDocument,
    animation_id: u32,
    target: &FxTarget,
) -> Result<Vec<Command>, EditError> {
    let mut trims = Vec::new();
    super::motion::find_trim_paths(doc, target.id, &mut trims);
    if trims.is_empty() {
        return Err(EditError::BadCommand(format!(
            "drawOn target {} has no Stroke to draw",
            target.id
        )));
    }
    Ok(trims
        .into_iter()
        .flat_map(|trim| {
            let tracks: Vec<Track> = vec![
                ("end", vec![(0.0, 0.0, EASE_OUT), (0.55, 1.0, EASE_OUT)]),
                (
                    "start",
                    vec![
                        (0.0, 0.0, EASE_IN),
                        (0.45, 0.0, EASE_IN),
                        (1.0, 1.0, EASE_IN),
                    ],
                ),
            ];
            commands(animation_id, trim, target, tracks)
        })
        .collect())
}

fn commands(animation_id: u32, id: u32, target: &FxTarget, tracks: Vec<Track>) -> Vec<Command> {
    tracks
        .into_iter()
        .flat_map(|(key, frames)| {
            frames
                .into_iter()
                .map(move |(at, value, interpolation)| Command::SetKeyframe {
                    animation_id,
                    id,
                    key: Key::Name(key.to_owned()),
                    time: target.t0 + at * target.duration,
                    value: json!(value),
                    interpolation: Some(interpolation),
                })
        })
        .collect()
}

/// The mean position of the targets: burst and suck-in default to it.
pub(super) fn centroid(doc: &EditDocument, targets: &[u32]) -> [f32; 2] {
    let found: Vec<_> = targets
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.type_key != types::TRIM_PATH)
        .collect();
    if found.is_empty() {
        return [0.0, 0.0];
    }
    let n = found.len() as f32;
    let sum = found.iter().fold([0.0, 0.0], |[a, b], o| {
        [
            a + float_or_default(o, props::X),
            b + float_or_default(o, props::Y),
        ]
    });
    [sum[0] / n, sum[1] / n]
}
