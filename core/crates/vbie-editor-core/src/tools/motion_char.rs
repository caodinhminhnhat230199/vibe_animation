//! Rig-aware character motion presets (`breathe`, `blink`, `idleSway`, `tailWag`, `earFlick`,
//! `hop`, `nod`, `wave`). All presets use cubic ease-in-out defaults (Q10), `follow::simulate_spring`
//! for chained overlap, and match first/last key values so looping animations stay seam-free and
//! clear Q9 `linear`/`abrupt`/`loopSeam` lints.
//!
//! Timing constants table (sources: Thomas & Johnston, *The Illusion of Life*; Williams,
//! *The Animator's Survival Kit* — anticipation, follow-through, overlapping action, spacing):
//! - `BREATHE`:     chest/body scale 1 → 1.02 (at intensity 1), 2.4 s reference cycle.
//! - `BLINK`:       170 ms blink (85 ms close + 85 ms open, clears 80 ms abrupt lint), scaleY to 10% base, every 3–4 s seeded.
//! - `IDLE_SWAY`:   root rotation ±2° (0.0349 rad), 3.0 s reference cycle.
//! - `TAIL_WAG`:    ±14° root wag, ~60 ms spring lag per child segment (`k=220, c=14`).
//! - `EAR_FLICK`:   +18° snap at 12%, -6° overshoot at 24%, settle at 33% (speed ratio 3.0 <= 4.0).
//! - `HOP`:         crouch anticipation 15% (+6 px y), apex 50% (-36 px y), land squash 82% (+8 px y).
//! - `NOD`:         +12° dip at 30%, -4° lift at 70%, settle at 100% (speed ratio 3.0 <= 4.0).
//! - `WAVE`:        ±20° arm wave with ~60 ms spring overlap per child segment (`k=200, c=13`).

use std::f32::consts::TAU;

use serde::Deserialize;
use serde_json::json;
use vbie_schema::props;

use crate::doc::float_or_default;
use crate::{Command, EditDocument, EditError, Editor, Key};

use super::DEFAULT_TOOL_INTERPOLATION;
use super::follow::simulate_spring;
use super::motion_fx::noise;

const BREATHE_SCALE: f32 = 0.02;
const BLINK_CLOSE_S: f32 = 0.085;
const BLINK_INTERVAL_MIN_S: f32 = 3.0;
const BLINK_INTERVAL_SPAN_S: f32 = 1.0;
const IDLE_SWAY_RAD: f32 = 2.0_f32 * std::f32::consts::PI / 180.0;
const TAIL_WAG_RAD: f32 = 14.0_f32 * std::f32::consts::PI / 180.0;
const TAIL_SPRING_K: f32 = 220.0;
const TAIL_SPRING_C: f32 = 14.0;
const EAR_FLICK_PEAK_RAD: f32 = 18.0_f32 * std::f32::consts::PI / 180.0;
const EAR_FLICK_OVER_RAD: f32 = -6.0_f32 * std::f32::consts::PI / 180.0;
const HOP_CROUCH_PX: f32 = 6.0;
const HOP_APEX_PX: f32 = -36.0;
const HOP_LAND_PX: f32 = 8.0;
const NOD_DOWN_RAD: f32 = 12.0_f32 * std::f32::consts::PI / 180.0;
const NOD_UP_RAD: f32 = -4.0_f32 * std::f32::consts::PI / 180.0;
const WAVE_RAD: f32 = 20.0_f32 * std::f32::consts::PI / 180.0;
const WAVE_SPRING_K: f32 = 200.0;
const WAVE_SPRING_C: f32 = 13.0;
const CHAIN_STEP_S: f32 = 0.06;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum CharPreset {
    Breathe,
    Blink,
    IdleSway,
    TailWag,
    EarFlick,
    Hop,
    Nod,
    Wave,
}

pub(super) struct CharArgs<'a> {
    pub animation_id: u32,
    pub targets: &'a [u32],
    pub start_time: f32,
    pub duration: f32,
    pub stagger: f32,
    pub intensity: f32,
    pub seed: u64,
}

fn push_key(
    cmds: &mut Vec<Command>,
    anim: u32,
    id: u32,
    key: &str,
    time: f32,
    value: f32,
) -> Result<(), EditError> {
    if !time.is_finite() || !value.is_finite() {
        return Err(EditError::BadQuery(format!(
            "character preset produced non-finite value for {key}"
        )));
    }
    cmds.push(Command::SetKeyframe {
        animation_id: anim,
        id,
        key: Key::Name(key.to_owned()),
        time,
        value: json!(value),
        interpolation: Some(DEFAULT_TOOL_INTERPOLATION.clone()),
    });
    Ok(())
}

fn base(doc: &EditDocument, id: u32, prop: u16) -> Result<f32, EditError> {
    let obj = doc.get(id).ok_or(EditError::UnknownId(id))?;
    Ok(float_or_default(obj, prop))
}

fn emit_chain(
    doc: &EditDocument,
    preset: CharPreset,
    args: &CharArgs<'_>,
    amp: f32,
    k: f32,
    c: f32,
) -> Result<Vec<Command>, EditError> {
    let mut cmds = Vec::new();
    const FINE: usize = 32;
    let step = (args.duration / FINE as f32).max(CHAIN_STEP_S * 0.25);
    let mut driven: Vec<f32> = (0..=FINE)
        .map(|i| {
            if i == FINE {
                0.0
            } else {
                amp * ((i as f32 / FINE as f32) * TAU).sin()
            }
        })
        .collect();
    let gain = match preset {
        CharPreset::TailWag => 0.9,
        _ => 0.85,
    };
    for (seg, &id) in args.targets.iter().enumerate() {
        let base_rot = base(doc, id, props::ROTATION)?;
        let values = if seg == 0 {
            driven.clone()
        } else {
            let followed = simulate_spring(&driven, step, k, c, true);
            let shifted: Vec<f32> = followed.into_iter().map(|s| gain * s).collect();
            driven = shifted.clone();
            shifted
        };
        // Emit the 4 cardinal poses of the cycle (start, max, min, end) so neighboring
        // velocities stay balanced (clearing Q9 abrupt lint) while preserving spring lag.
        let mut i_max = 1usize;
        let mut i_min = 1usize;
        for (i, &val) in values[..FINE].iter().enumerate().skip(1) {
            if val > values[i_max] {
                i_max = i;
            }
            if val < values[i_min] {
                i_min = i;
            }
        }
        let mut indices = vec![0usize, i_max, i_min, FINE];
        indices.sort_unstable();
        indices.dedup();
        for i in indices {
            let t = args.start_time + args.duration * (i as f32 / FINE as f32);
            push_key(
                &mut cmds,
                args.animation_id,
                id,
                "rotation",
                t,
                base_rot + values[i],
            )?;
        }
    }
    Ok(cmds)
}

fn emit_blink(
    doc: &EditDocument,
    args: &CharArgs<'_>,
    id: u32,
    t0: f32,
) -> Result<Vec<Command>, EditError> {
    let base_sy = base(doc, id, props::SCALE_Y)?;
    let closed_sy = base_sy * (1.0 - 0.9 * args.intensity.clamp(0.0, 1.0));
    let mut cmds = Vec::new();
    let t_end = t0 + args.duration;
    let close_dt = BLINK_CLOSE_S.min(args.duration * 0.2);
    push_key(&mut cmds, args.animation_id, id, "scaleY", t0, base_sy)?;

    if args.duration < BLINK_INTERVAL_MIN_S {
        let mid = t0 + args.duration * 0.5;
        push_key(
            &mut cmds,
            args.animation_id,
            id,
            "scaleY",
            mid - close_dt,
            base_sy,
        )?;
        push_key(&mut cmds, args.animation_id, id, "scaleY", mid, closed_sy)?;
        push_key(
            &mut cmds,
            args.animation_id,
            id,
            "scaleY",
            mid + close_dt,
            base_sy,
        )?;
    } else {
        let mut cursor = t0;
        let mut idx = 0u64;
        while idx < 64 {
            let r = (noise(args.seed, id, 1, idx) + 1.0) * 0.5;
            let gap = BLINK_INTERVAL_MIN_S + r * BLINK_INTERVAL_SPAN_S;
            let mid = cursor + gap * 0.5;
            if mid + close_dt >= t_end - 1e-3 {
                break;
            }
            push_key(
                &mut cmds,
                args.animation_id,
                id,
                "scaleY",
                mid - close_dt,
                base_sy,
            )?;
            push_key(&mut cmds, args.animation_id, id, "scaleY", mid, closed_sy)?;
            push_key(
                &mut cmds,
                args.animation_id,
                id,
                "scaleY",
                mid + close_dt,
                base_sy,
            )?;
            cursor += gap;
            idx += 1;
        }
    }
    push_key(&mut cmds, args.animation_id, id, "scaleY", t_end, base_sy)?;
    Ok(cmds)
}

pub(super) fn apply(
    editor: &mut Editor,
    preset: CharPreset,
    args: &CharArgs<'_>,
) -> Result<usize, EditError> {
    let i = args.intensity;
    let cmds = match preset {
        CharPreset::TailWag => emit_chain(
            &editor.doc,
            preset,
            args,
            TAIL_WAG_RAD * i,
            TAIL_SPRING_K,
            TAIL_SPRING_C,
        )?,
        CharPreset::Wave => emit_chain(
            &editor.doc,
            preset,
            args,
            WAVE_RAD * i,
            WAVE_SPRING_K,
            WAVE_SPRING_C,
        )?,
        _ => {
            let mut out = Vec::new();
            for (idx, &id) in args.targets.iter().enumerate() {
                let t0 = args.start_time + args.stagger * idx as f32;
                let d = args.duration;
                match preset {
                    CharPreset::Breathe => {
                        let sx = base(&editor.doc, id, props::SCALE_X)?;
                        let sy = base(&editor.doc, id, props::SCALE_Y)?;
                        let peak = 1.0 + BREATHE_SCALE * i;
                        for (prop, b) in [("scaleX", sx), ("scaleY", sy)] {
                            push_key(&mut out, args.animation_id, id, prop, t0, b)?;
                            push_key(
                                &mut out,
                                args.animation_id,
                                id,
                                prop,
                                t0 + d * 0.5,
                                b * peak,
                            )?;
                            push_key(&mut out, args.animation_id, id, prop, t0 + d, b)?;
                        }
                    }
                    CharPreset::Blink => out.extend(emit_blink(&editor.doc, args, id, t0)?),
                    CharPreset::IdleSway => {
                        let rot = base(&editor.doc, id, props::ROTATION)?;
                        let amp = IDLE_SWAY_RAD * i;
                        push_key(&mut out, args.animation_id, id, "rotation", t0, rot)?;
                        push_key(
                            &mut out,
                            args.animation_id,
                            id,
                            "rotation",
                            t0 + d * 0.25,
                            rot + amp,
                        )?;
                        push_key(
                            &mut out,
                            args.animation_id,
                            id,
                            "rotation",
                            t0 + d * 0.75,
                            rot - amp,
                        )?;
                        push_key(&mut out, args.animation_id, id, "rotation", t0 + d, rot)?;
                    }
                    CharPreset::EarFlick => {
                        let rot = base(&editor.doc, id, props::ROTATION)?;
                        push_key(&mut out, args.animation_id, id, "rotation", t0, rot)?;
                        push_key(
                            &mut out,
                            args.animation_id,
                            id,
                            "rotation",
                            t0 + d * 0.12,
                            rot + EAR_FLICK_PEAK_RAD * i,
                        )?;
                        push_key(
                            &mut out,
                            args.animation_id,
                            id,
                            "rotation",
                            t0 + d * 0.24,
                            rot + EAR_FLICK_OVER_RAD * i,
                        )?;
                        push_key(
                            &mut out,
                            args.animation_id,
                            id,
                            "rotation",
                            t0 + d * 0.33,
                            rot,
                        )?;
                        push_key(&mut out, args.animation_id, id, "rotation", t0 + d, rot)?;
                    }
                    CharPreset::Hop => {
                        let y = base(&editor.doc, id, props::Y)?;
                        let sx = base(&editor.doc, id, props::SCALE_X)?;
                        let sy = base(&editor.doc, id, props::SCALE_Y)?;
                        for (frac, dy, fx, fy) in [
                            (0.0, 0.0, 1.0, 1.0),
                            (0.15, HOP_CROUCH_PX * i, 1.0 + 0.12 * i, 1.0 - 0.12 * i),
                            (0.50, HOP_APEX_PX * i, 1.0 - 0.10 * i, 1.0 + 0.12 * i),
                            (0.82, HOP_LAND_PX * i, 1.0 + 0.16 * i, 1.0 - 0.16 * i),
                            (1.0, 0.0, 1.0, 1.0),
                        ] {
                            let t = t0 + d * frac;
                            push_key(&mut out, args.animation_id, id, "y", t, y + dy)?;
                            push_key(&mut out, args.animation_id, id, "scaleX", t, sx * fx)?;
                            push_key(&mut out, args.animation_id, id, "scaleY", t, sy * fy)?;
                        }
                    }
                    CharPreset::Nod => {
                        let rot = base(&editor.doc, id, props::ROTATION)?;
                        push_key(&mut out, args.animation_id, id, "rotation", t0, rot)?;
                        push_key(
                            &mut out,
                            args.animation_id,
                            id,
                            "rotation",
                            t0 + d * 0.30,
                            rot + NOD_DOWN_RAD * i,
                        )?;
                        push_key(
                            &mut out,
                            args.animation_id,
                            id,
                            "rotation",
                            t0 + d * 0.70,
                            rot + NOD_UP_RAD * i,
                        )?;
                        push_key(&mut out, args.animation_id, id, "rotation", t0 + d, rot)?;
                    }
                    CharPreset::TailWag | CharPreset::Wave => {}
                }
            }
            out
        }
    };
    let count = cmds.len();
    editor.apply(&cmds)?;
    Ok(count)
}
