//! `place_icon` places one of the ready-made icons the editor offers (spec/icons.json), and
//! `draw_line` draws a line or an arrow as the editor's line tools do. One undo step each.

use std::f32::consts::FRAC_PI_6;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::{EditError, Editor};

use super::surface::bad;
use super::{ToolResult, apply_all, args, atomic};

#[derive(Deserialize)]
struct Icon {
    name: String,
    kind: String,
    d: String,
}

fn icons() -> &'static [Icon] {
    static ICONS: OnceLock<Vec<Icon>> = OnceLock::new();
    ICONS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../../spec/icons.json")).unwrap_or_default()
    })
}

pub(super) fn icon_names() -> Vec<&'static str> {
    icons().iter().map(|i| i.name.as_str()).collect()
}

fn black() -> String {
    "#1A1A1A".into()
}

fn is_color(hex: &str) -> bool {
    hex.strip_prefix('#')
        .is_some_and(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()))
}

const COLOR: &str = "color must be #RRGGBB";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IconArgs {
    name: String,
    /// The middle of the icon, artboard units.
    at: [f32; 2],
    size: f32,
    #[serde(default = "black")]
    color: String,
}

pub(super) fn place_icon(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: IconArgs = args(value)?;
    let icon = icons()
        .iter()
        .find(|i| i.name.eq_ignore_ascii_case(input.name.trim()))
        .ok_or_else(|| {
            bad(&format!(
                "no such icon; use one of {}",
                icon_names().join(", ")
            ))
        })?;
    if !is_color(&input.color) {
        return Err(bad(COLOR));
    }
    let (size, color) = (input.size, &input.color);
    if !(1.0..=10_000.0).contains(&size) || !input.at.iter().all(|v| v.is_finite()) {
        return Err(bad("size must be 1 to 10000 and at finite"));
    }
    let paint = if icon.kind == "solid" {
        format!("fill=\"{color}\"")
    } else {
        format!(
            "fill=\"none\" stroke=\"{color}\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\""
        )
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 24 24\"><path d=\"{}\" {paint}/></svg>",
        icon.d
    );
    let corner = input.at.map(|v| v - size / 2.0);
    let id = atomic(editor, |editor| {
        let (id, _) = editor.apply_svg(&svg, &icon.name, corner)?;
        // The pivot in the middle, so that it grows and turns in place.
        let half = size / 2.0;
        let set = [
            ("originX", half),
            ("originY", half),
            ("x", input.at[0]),
            ("y", input.at[1]),
        ]
        .map(|(key, value)| json!({"op": "set", "id": id, "key": key, "value": value}));
        apply_all(editor, set.to_vec())?;
        Ok(id)
    })?;
    Ok(ToolResult::Json(json!({"id": id})))
}

#[derive(Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Head {
    #[default]
    None,
    End,
    Both,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LineArgs {
    parent_id: Option<u32>,
    from: [f32; 2],
    to: [f32; 2],
    #[serde(default)]
    arrow: Head,
    #[serde(default = "thickness")]
    thickness: f32,
    #[serde(default = "black")]
    color: String,
    name: Option<String>,
}

const fn thickness() -> f32 {
    2.0
}

pub(super) fn draw_line(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: LineArgs = args(value)?;
    let ([x0, y0], [x1, y1]) = (input.from, input.to);
    let length = (x1 - x0).hypot(y1 - y0);
    if !length.is_finite() || length <= 0.0 {
        return Err(bad("from and to must be finite and different"));
    }
    if !(input.thickness > 0.0 && input.thickness <= 1000.0) {
        return Err(bad("thickness must be above 0 and at most 1000"));
    }
    if !is_color(&input.color) {
        return Err(bad(COLOR));
    }
    let parent = input
        .parent_id
        .or_else(|| editor.active_artboard())
        .ok_or(EditError::NoArtboard)?;
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let path = |points: &[[f32; 2]]| {
        let vertices: Vec<Json> = points
            .iter()
            .map(|[x, y]| json!({"type": "Vertex", "props": {"x": x - cx, "y": y - cy}}))
            .collect();
        json!({"type": "PointsPath", "children": vertices})
    };
    // A head of 12 units suits the 2 unit line of the editor's own tool; a thicker line needs more.
    let size = (input.thickness * 6.0).max(12.0).min(length * 0.4);
    let angle = (y1 - y0).atan2(x1 - x0);
    let head = |[x, y]: [f32; 2], angle: f32| {
        let wing = |turn: f32| {
            [
                x - size * (angle + turn).cos(),
                y - size * (angle + turn).sin(),
            ]
        };
        path(&[wing(FRAC_PI_6), [x, y], wing(-FRAC_PI_6)])
    };
    let mut children = vec![path(&[input.from, input.to])];
    if input.arrow != Head::None {
        children.push(head(input.to, angle));
    }
    if input.arrow == Head::Both {
        children.push(head(input.from, angle + std::f32::consts::PI));
    }
    let color = format!("#FF{}", input.color[1..].to_ascii_uppercase());
    children.push(json!({"type": "Stroke", "props": {"thickness": input.thickness, "cap": "round", "join": "round"},
        "children": [{"type": "SolidColor", "props": {"color": color}}]}));
    let fallback = if input.arrow == Head::None {
        "Line"
    } else {
        "Arrow"
    };
    let name = input.name.unwrap_or_else(|| fallback.into());
    let object = json!({"type": "Shape", "parentId": parent,
        "props": {"name": name, "x": cx, "y": cy}, "children": children});
    let created = apply_all(editor, vec![json!({"op": "create", "object": object})])?;
    Ok(ToolResult::Json(json!({"id": created.first()})))
}
