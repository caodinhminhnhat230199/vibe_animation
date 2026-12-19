//! Interactive `render_state_machine` tool: replays scripted pointer/input steps on a fresh
//! runtime instance and returns a side-by-side PNG filmstrip.

use serde::Deserialize;
use serde_json::Value as Json;
use vbie_draw::Encoder;
use vbie_raster::Pixmap;
use vbie_runtime::{Fit, Instance, PointerKind, RuntimeError, Viewport};

use crate::render::{new_strip, put_frame};
use crate::{EditError, Editor};

use super::{ToolResult, args};

const MAX_STEPS: usize = 16;
const MAX_STEP_DT: f32 = 60.0;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum SmStep {
    Advance {
        dt: f32,
    },
    Pointer {
        event: String,
        x: f32,
        y: f32,
        dt: Option<f32>,
    },
    SetBool {
        name: String,
        value: bool,
        dt: Option<f32>,
    },
    SetNumber {
        name: String,
        value: f32,
        dt: Option<f32>,
    },
    FireTrigger {
        name: String,
        dt: Option<f32>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct RenderSmArg {
    pub(super) machine: Option<String>,
    pub(super) steps: Vec<SmStep>,
    pub(super) width: u32,
    pub(super) height: u32,
}

fn validate_dt(dt: f32) -> Result<f32, EditError> {
    if !dt.is_finite() || !(0.0..=MAX_STEP_DT).contains(&dt) {
        return Err(EditError::Render(format!(
            "step dt must be finite and within 0..={MAX_STEP_DT}"
        )));
    }
    Ok(dt)
}

fn parse_pointer(event: &str) -> Result<PointerKind, EditError> {
    match event {
        "down" => Ok(PointerKind::Down),
        "up" => Ok(PointerKind::Up),
        "move" | "enter" => Ok(PointerKind::Move),
        "leave" | "exit" => Ok(PointerKind::Leave),
        other => Err(EditError::Render(format!(
            "unknown pointer event {other:?}; use down|up|move|leave"
        ))),
    }
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    render(editor, args(value)?, false)?
        .encode_png()
        .map(ToolResult::Png)
        .map_err(|e| EditError::Render(e.to_string()))
}

pub(super) fn render(
    editor: &mut Editor,
    input: RenderSmArg,
    strict_inputs: bool,
) -> Result<Pixmap, EditError> {
    if input.steps.is_empty() || input.steps.len() > MAX_STEPS {
        return Err(EditError::Render(format!(
            "render_state_machine requires 1..={MAX_STEPS} steps"
        )));
    }
    let mut strip = new_strip(input.width, input.height, input.steps.len() as u32)?;
    let file = editor
        .preview
        .file(editor.doc.document())
        .ok_or(EditError::NoArtboard)?;
    let artboard = editor.preview.artboard_index();
    let machine_name = input
        .machine
        .as_deref()
        .filter(|name| !name.is_empty())
        .or_else(|| file.first_state_machine_name(artboard))
        .ok_or_else(|| EditError::Render("artboard has no StateMachine to render".into()))?
        .to_owned();
    let mut inst =
        Instance::new_on_artboard(file, artboard, Some(&machine_name)).map_err(|e| match e {
            RuntimeError::StateMachineNotFound(_) => {
                EditError::Render(format!("state machine {machine_name:?} not found"))
            }
            other => EditError::Render(other.to_string()),
        })?;

    let view = Viewport {
        width: input.width as f32,
        height: input.height as f32,
        fit: Fit::Contain,
    };

    // Pointer hit testing uses the transform established by the first draw.
    let mut out = Encoder::new();
    inst.draw(view, &mut out);
    for (idx, step) in input.steps.iter().enumerate() {
        match step {
            SmStep::Advance { dt } => {
                let dt = validate_dt(*dt)?;
                inst.advance(dt);
            }
            SmStep::Pointer { event, x, y, dt } => {
                if !x.is_finite() || !y.is_finite() {
                    return Err(EditError::Render(
                        "pointer coordinates must be finite".into(),
                    ));
                }
                let kind = parse_pointer(event)?;
                inst.pointer(kind, *x, *y);
                let dt = validate_dt(dt.unwrap_or(0.016))?;
                inst.advance(dt);
            }
            SmStep::SetBool { name, value, dt } => {
                if !inst.set_bool(name, *value) && strict_inputs {
                    return Err(EditError::Render(format!(
                        "step {idx}: unknown bool input {name:?}"
                    )));
                }
                let dt = validate_dt(dt.unwrap_or(0.016))?;
                inst.advance(dt);
            }
            SmStep::SetNumber { name, value, dt } => {
                if !value.is_finite() {
                    return Err(EditError::Render("input value must be finite".into()));
                }
                if !inst.set_number(name, *value) && strict_inputs {
                    return Err(EditError::Render(format!(
                        "step {idx}: unknown number input {name:?}"
                    )));
                }
                let dt = validate_dt(dt.unwrap_or(0.016))?;
                inst.advance(dt);
            }
            SmStep::FireTrigger { name, dt } => {
                if !inst.fire_trigger(name) && strict_inputs {
                    return Err(EditError::Render(format!(
                        "step {idx}: unknown trigger input {name:?}"
                    )));
                }
                let dt = validate_dt(dt.unwrap_or(0.016))?;
                inst.advance(dt);
            }
        }
        // The reference raster for each frame starts with an empty resource cache.
        inst.invalidate_paths();
        inst.draw(view, &mut out);
        let image = vbie_raster::render(out.as_bytes(), input.width, input.height)
            .map_err(|e| EditError::Render(e.to_string()))?;
        put_frame(&mut strip, &image, idx);
    }
    Ok(strip)
}
