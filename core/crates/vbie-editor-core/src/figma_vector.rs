//! Normalizes Figma geometry entries independently so each keeps its contours and winding.
use serde_json::Value;
use svgtypes::{SimplePathSegment, SimplifyingPathParser};
use usvg::tiny_skia_path::PathBuilder;

use crate::EditError;
use crate::svg_bake::{self, Sub};

const MAX_VECTOR_SEGMENTS: usize = 4096;

pub(crate) struct Geometry {
    pub contours: Vec<Sub>,
    pub even_odd: bool,
}

pub(crate) fn read_geometry(
    node: &Value,
    field: &str,
    segments: &mut usize,
) -> Result<Vec<Geometry>, EditError> {
    let Some(entries) = node.get(field).and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    if entries.len() > MAX_VECTOR_SEGMENTS {
        return Err(budget_error());
    }
    let mut result = Vec::new();
    for entry in entries {
        let data = entry
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| EditError::BadFigma(format!("{field} entry has no path")))?;
        let Some(geometry) = parse_path(data, segments)? else {
            continue;
        };
        result.push(Geometry {
            contours: geometry,
            even_odd: entry.get("windingRule").and_then(Value::as_str) == Some("EVENODD"),
        });
    }
    Ok(result)
}

fn budget_error() -> EditError {
    EditError::BadFigma("vector geometry exceeds 4096 segments".into())
}

fn coordinate(value: f64) -> Result<f32, EditError> {
    let value = value as f32;
    value
        .is_finite()
        .then_some(value)
        .ok_or_else(|| EditError::BadFigma("non-finite vector coordinate".into()))
}

fn parse_path(source: &str, segments: &mut usize) -> Result<Option<Vec<Sub>>, EditError> {
    let mut builder = PathBuilder::new();
    for result in SimplifyingPathParser::from(source) {
        if *segments == MAX_VECTOR_SEGMENTS {
            return Err(budget_error());
        }
        *segments += 1;
        let segment =
            result.map_err(|e| EditError::BadFigma(format!("invalid vector path: {e}")))?;
        match segment {
            SimplePathSegment::MoveTo { x, y } => builder.move_to(coordinate(x)?, coordinate(y)?),
            SimplePathSegment::LineTo { x, y } => builder.line_to(coordinate(x)?, coordinate(y)?),
            SimplePathSegment::Quadratic { x1, y1, x, y } => {
                builder.quad_to(
                    coordinate(x1)?,
                    coordinate(y1)?,
                    coordinate(x)?,
                    coordinate(y)?,
                );
            }
            SimplePathSegment::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => builder.cubic_to(
                coordinate(x1)?,
                coordinate(y1)?,
                coordinate(x2)?,
                coordinate(y2)?,
                coordinate(x)?,
                coordinate(y)?,
            ),
            SimplePathSegment::ClosePath => builder.close(),
        }
    }
    if let Some(path) = builder.finish() {
        let baked = svg_bake::bake(&path, usvg::Transform::identity())
            .ok_or_else(|| EditError::BadFigma("vector path has no usable contours".into()))?;
        Ok(Some(baked.subs))
    } else {
        Ok(None)
    }
}
