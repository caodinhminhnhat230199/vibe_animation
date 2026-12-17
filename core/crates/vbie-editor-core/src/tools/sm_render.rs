//! Interactive `render_state_machine` tool: replays scripted pointer/input steps on a fresh
//! runtime instance and returns a side-by-side PNG filmstrip.

use serde::Deserialize;
use serde_json::Value as Json;
use vbie_draw::Encoder;
use vbie_format::Value;
use vbie_raster::{MAX_SIDE, Pixmap};
use vbie_runtime::{Fit, Instance, PointerKind, RuntimeError, Viewport};
use vbie_schema::{props, types};

use crate::{EditError, Editor};

use super::{ToolResult, args};

const BUDGET: u32 = 4096;
const MAX_STEPS: usize = 16;
const MAX_STEP_DT: f32 = 60.0;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum SmStep {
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
struct RenderSmArg {
    machine: Option<String>,
    steps: Vec<SmStep>,
    width: u32,
    height: u32,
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

fn resolve_machine_name(editor: &Editor, requested: Option<&str>) -> Result<String, EditError> {
    if let Some(name) = requested
        && !name.is_empty()
    {
        return Ok(name.to_owned());
    }
    editor
        .doc
        .document()
        .objects
        .iter()
        .find(|o| o.type_key == types::STATE_MACHINE)
        .and_then(|o| match o.get(props::NAME) {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            _ => None,
        })
        .ok_or_else(|| EditError::Render("document has no StateMachine to render".into()))
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: RenderSmArg = args(value)?;
    if input.steps.is_empty() || input.steps.len() > MAX_STEPS {
        return Err(EditError::Render(format!(
            "render_state_machine requires 1..={MAX_STEPS} steps"
        )));
    }
    let count = input.steps.len() as u32;
    let total_width = input
        .width
        .checked_mul(count)
        .and_then(|px| px.checked_add(count - 1))
        .ok_or_else(|| EditError::Render("strip width overflows".into()))?;
    if !(1..=MAX_SIDE).contains(&input.width)
        || !(1..=MAX_SIDE).contains(&total_width)
        || !(1..=MAX_SIDE).contains(&input.height)
        || u64::from(total_width) * u64::from(input.height) > u64::from(BUDGET * BUDGET)
    {
        return Err(EditError::Render(format!(
            "render_state_machine strip {total_width}x{} exceeds pixel budget",
            input.height
        )));
    }
    let machine_name = resolve_machine_name(editor, input.machine.as_deref())?;
    let file = editor
        .preview
        .file(editor.doc.document())
        .ok_or(EditError::NoArtboard)?;
    let mut inst = Instance::new(file, None, Some(&machine_name)).map_err(|e| match e {
        RuntimeError::StateMachineNotFound(_) => {
            EditError::Render(format!("state machine {machine_name:?} not found"))
        }
        other => EditError::Render(other.to_string()),
    })?;

    let mut strip = Pixmap::new(total_width, input.height)
        .ok_or_else(|| EditError::Render("cannot allocate strip".into()))?;
    let stride = total_width as usize * 4;
    let frame_stride = input.width as usize * 4;
    let view = Viewport {
        width: input.width as f32,
        height: input.height as f32,
        fit: Fit::Contain,
    };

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
                inst.set_bool(name, *value);
                let dt = validate_dt(dt.unwrap_or(0.016))?;
                inst.advance(dt);
            }
            SmStep::SetNumber { name, value, dt } => {
                if !value.is_finite() {
                    return Err(EditError::Render("input value must be finite".into()));
                }
                inst.set_number(name, *value);
                let dt = validate_dt(dt.unwrap_or(0.016))?;
                inst.advance(dt);
            }
            SmStep::FireTrigger { name, dt } => {
                inst.fire_trigger(name);
                let dt = validate_dt(dt.unwrap_or(0.016))?;
                inst.advance(dt);
            }
        }
        let mut out = Encoder::new();
        inst.draw(view, &mut out);
        let image = vbie_raster::render(out.as_bytes(), input.width, input.height)
            .map_err(|e| EditError::Render(e.to_string()))?;
        let x = (idx as u32 * (input.width + 1)) as usize * 4;
        for y in 0..input.height as usize {
            let dst = y * stride + x;
            let src = y * frame_stride;
            strip.data_mut()[dst..dst + frame_stride]
                .copy_from_slice(&image.data()[src..src + frame_stride]);
            if idx + 1 < input.steps.len() {
                strip.data_mut()[dst + frame_stride..dst + frame_stride + 4]
                    .copy_from_slice(&[32, 32, 32, 255]);
            }
        }
    }

    strip
        .encode_png()
        .map(ToolResult::Png)
        .map_err(|e| EditError::Render(e.to_string()))
}
