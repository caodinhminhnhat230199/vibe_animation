//! Lower supported draw commands to triangles in draw order. Coverage and blending run on the GPU.
use std::collections::HashMap;

use lyon_tessellation::geometry_builder::{BuffersBuilder, VertexBuffers};
use lyon_tessellation::math::point;
use lyon_tessellation::{FillOptions, FillTessellator, FillVertex};
use vbie_draw::{Command, FillRule, Mat2D, Path, Verb};

use crate::GpuError;

// Self-intersections grow with the square of the points. A worst-case 256-point star polygon
// renders at 2048 x 2048 in about 90 ms (release, Apple M2 Pro); 1024 points took 0.39 s.
const MAX_PATH_POINTS: usize = 256;
const MAX_FRAME_VERTICES: usize = 262_144;
const MAX_FRAME_FILL_POINTS: usize = 65_536;

pub(crate) fn triangles(
    commands: Vec<Command>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, GpuError> {
    let mut paths = HashMap::new();
    let mut matrix = Mat2D::IDENTITY;
    let mut stack = Vec::new();
    let mut fill_points = 0;
    let mut bytes = Vec::new();
    let mut tessellator = FillTessellator::new();

    for command in commands {
        match command {
            Command::DefinePath { id, path } | Command::UpdatePath { id, path } => {
                paths.insert(id, path);
            }
            Command::FreePath { id } => {
                paths.remove(&id);
            }
            Command::Save => stack.push(matrix),
            // An unbalanced Restore keeps the current transform, as in vbie-raster.
            Command::Restore => {
                if let Some(saved) = stack.pop() {
                    matrix = saved;
                }
            }
            Command::Transform(transform) => matrix = matrix * transform,
            Command::FillSolid {
                path_id,
                argb,
                rule,
            } => {
                let Some(path) = paths.get(&path_id) else {
                    continue;
                };
                fill_points += path.points.len();
                if path.points.len() > MAX_PATH_POINTS || fill_points > MAX_FRAME_FILL_POINTS {
                    return Err(GpuError::Unsupported("solid fill point budget"));
                }
                let mut mesh = VertexBuffers::<_, u16>::new();
                let rule = match rule {
                    FillRule::NonZero => lyon_tessellation::FillRule::NonZero,
                    FillRule::EvenOdd => lyon_tessellation::FillRule::EvenOdd,
                };
                tessellator
                    .tessellate_path(
                        &lyon_path(path, matrix)?,
                        &FillOptions::tolerance(0.1).with_fill_rule(rule),
                        &mut BuffersBuilder::new(&mut mesh, |vertex: FillVertex| vertex.position()),
                    )
                    .map_err(|_| GpuError::Unsupported("solid fill tessellation"))?;
                if bytes.len() / 12 + mesh.indices.len() > MAX_FRAME_VERTICES {
                    return Err(GpuError::Unsupported("frame triangle budget"));
                }
                let [a, r, g, b] = argb.to_be_bytes();
                for index in mesh.indices {
                    let p = mesh.vertices[usize::from(index)];
                    bytes.extend((2.0 * p.x / width as f32 - 1.0).to_ne_bytes());
                    bytes.extend((1.0 - 2.0 * p.y / height as f32).to_ne_bytes());
                    bytes.extend([r, g, b, a]);
                }
            }
            _ => return Err(GpuError::Unsupported("draw command")),
        }
    }
    Ok(bytes)
}

fn lyon_path(path: &Path, matrix: Mat2D) -> Result<lyon_tessellation::path::Path, GpuError> {
    let [a, b, c, d, tx, ty] = matrix.0;
    let mut points = path.points.iter();
    let mut next = || {
        let [x, y] = *points
            .next()
            .ok_or(GpuError::Unsupported("path point count"))?;
        let p = point(a * x + c * y + tx, b * x + d * y + ty);
        if p.x.abs() <= 16384.0 && p.y.abs() <= 16384.0 {
            Ok(p)
        } else {
            Err(GpuError::Unsupported("path coordinates"))
        }
    };
    let mut builder = lyon_tessellation::path::Path::builder();
    let mut open = false;
    for verb in &path.verbs {
        match verb {
            Verb::Move => {
                if open {
                    builder.end(false);
                }
                builder.begin(next()?);
                open = true;
            }
            Verb::Line if open => {
                builder.line_to(next()?);
            }
            Verb::Cubic if open => {
                builder.cubic_bezier_to(next()?, next()?, next()?);
            }
            Verb::Close if open => {
                builder.end(true);
                open = false;
            }
            _ => return Err(GpuError::Unsupported("path contour")),
        }
    }
    if open {
        builder.end(false);
    }
    if points.next().is_some() {
        return Err(GpuError::Unsupported("path point count"));
    }
    Ok(builder.build())
}
