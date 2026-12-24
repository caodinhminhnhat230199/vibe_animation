//! Shared by `draw_pixels` and `brush_stroke`: imports baked artwork as named groups and, when it has
//! several drawings, flips through them with hold keys on opacity.

use serde_json::{Value as Json, json};
use vbie_schema::{props, types};

use crate::doc::float_or_default as float;
use crate::{EditError, Editor};

use super::{ToolResult, refs};

pub(super) const MAX_FRAMES: usize = 16;
/// Opacity keys one flipbook may write.
const MAX_KEYS: usize = 1000;

pub(super) struct Flipbook {
    /// Flips this animation through the drawings until it ends; None makes a new loop of one cycle.
    pub animation_id: Option<u32>,
    pub fps: f32,
}

pub(super) fn bad(message: impl Into<String>) -> EditError {
    EditError::BadQuery(message.into())
}

pub(super) fn check_name(name: &str) -> Result<(), EditError> {
    if name.trim().is_empty() || name.len() > 256 {
        return Err(bad("name must have 1 to 256 bytes"));
    }
    Ok(())
}

/// A CSS color `#RRGGBB`; layers overlap to hide seams, so translucent colors would show.
pub(super) fn check_color(color: &str) -> Result<(), EditError> {
    let hex = color.strip_prefix('#').unwrap_or_default();
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(bad(format!("color {color:?} must be #RRGGBB")))
    }
}

/// `text` inside a double-quoted SVG attribute.
pub(super) fn attribute(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .fold(String::new(), |mut out, c| {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '"' => out.push_str("&quot;"),
                c => out.push(c),
            }
            out
        })
}

/// Imports `frames` (SVG markup, one per drawing) as a Group `name` at `at`, in one undo step.
pub(super) fn place(
    editor: &mut Editor,
    name: &str,
    at: [f32; 2],
    frames: &[String],
    book: &Flipbook,
) -> Result<serde_json::Map<String, Json>, EditError> {
    // Checked before anything is drawn: inside the caller's transaction a late error would leave the art behind.
    let steps = match frames.len() {
        0 | 1 => 0,
        count => flips(editor, count, book)?,
    };
    let mut svg = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">"#);
    for (i, frame) in frames.iter().enumerate() {
        if frames.len() > 1 {
            svg.push_str(&format!(r#"<g id="frame {}">{frame}</g>"#, i + 1));
        } else {
            svg.push_str(frame);
        }
    }
    svg.push_str("</svg>");
    let needs_tx = !editor.in_transaction();
    if needs_tx {
        editor.begin()?;
    }
    let result = import(editor, &svg, name, at, steps, book);
    match (needs_tx, result) {
        (true, Ok(out)) => editor.commit().map(|()| out),
        (true, Err(error)) => {
            let _ = editor.rollback();
            Err(error)
        }
        (false, result) => result,
    }
}

fn import(
    editor: &mut Editor,
    svg: &str,
    name: &str,
    at: [f32; 2],
    steps: usize,
    book: &Flipbook,
) -> Result<serde_json::Map<String, Json>, EditError> {
    let (id, _) = editor.apply_svg(svg, name, at)?;
    let mut out = serde_json::Map::new();
    out.insert("id".into(), json!(id));
    if steps > 0 {
        let frames = editor.doc.children(Some(id));
        let animation = flip(editor, name, &frames, steps, book)?;
        out.insert("frameIds".into(), json!(frames));
        out.insert("animationId".into(), json!(animation));
    }
    Ok(out)
}

/// How many times the drawings flip: until the chosen animation ends, or once through.
fn flips(editor: &Editor, count: usize, book: &Flipbook) -> Result<usize, EditError> {
    let duration = match book.animation_id {
        Some(id) => {
            let found = editor.doc.get(id).ok_or(EditError::UnknownId(id))?;
            if found.type_key != types::ANIMATION {
                return Err(EditError::NotAnimation(id));
            }
            float(found, props::DURATION)
        }
        None => count as f32 / book.fps,
    };
    // Every step hides one drawing and shows the next.
    let steps = (duration * book.fps - 1e-3).ceil().max(1.0) as usize;
    if steps.saturating_mul(2) > MAX_KEYS {
        return Err(bad("too many flips for this animation; lower fps"));
    }
    Ok(steps)
}

fn flip(
    editor: &mut Editor,
    name: &str,
    frames: &[u32],
    steps: usize,
    book: &Flipbook,
) -> Result<u32, EditError> {
    let animation = match book.animation_id {
        Some(id) => id,
        None => {
            let cycle = frames.len() as f32 / book.fps;
            let made = refs::apply_commands_with_refs(
                editor,
                &json!({"commands": [{"op": "addAnimation", "ref": "$flip", "name": format!("{name} loop"),
                    "duration": cycle, "loop": "loop"}]}),
            )?;
            let ToolResult::Json(made) = made else {
                return Err(bad("unexpected image"));
            };
            made["refs"]["$flip"]
                .as_u64()
                .and_then(|id| u32::try_from(id).ok())
                .ok_or_else(|| bad("the animation was not created"))?
        }
    };
    let hold = json!({"type": "hold"});
    let key = |id: u32, step: usize, value: f32| {
        json!({"op": "setKeyframe", "animationId": animation, "id": id, "key": "opacity",
            "time": step as f32 / book.fps, "value": value, "interpolation": hold})
    };
    let mut commands = Vec::with_capacity(2 * steps + 2 * frames.len());
    for (i, &id) in frames.iter().enumerate() {
        if i > 0 {
            commands.push(json!({"op": "set", "id": id, "key": "opacity", "value": 0}));
        }
        commands.push(key(id, 0, if i == 0 { 1.0 } else { 0.0 }));
    }
    for step in 1..steps {
        commands.push(key(frames[(step - 1) % frames.len()], step, 0.0));
        commands.push(key(frames[step % frames.len()], step, 1.0));
    }
    for chunk in commands.chunks(250) {
        refs::apply_commands_with_refs(editor, &json!({ "commands": chunk }))?;
    }
    Ok(animation)
}
