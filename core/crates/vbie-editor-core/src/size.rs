//! `setSize` (Call 10): resizes the displayed `bounds` obb of the nodes.

use crate::command::{Command, Key};
use crate::compound::Expansion;
use crate::inspect::{GEOMETRY, kids};
use crate::measure::measure;
use crate::transform::{Base, inverse, mul, roots};
use crate::{EditDocument, EditError};
use serde_json::json;
use std::collections::HashSet;
use vbie_runtime::{Instance, NodeView};
use vbie_schema::{props, types};

const PARAMETRIC: &[u16] = &[types::RECT, types::ELLIPSE, types::POLYGON, types::STAR];

/// One Shape whose only geometry is parametric, measured in its own (invertible) world:
/// that geometry's `width`/`height` scale and the Shape moves so obb corner 0 stays put.
/// Otherwise: a `transform` scaling along the obb axes about corner 0. An omitted side, or a
/// zero obb side, keeps factor 1. Geometry sizes come from `base` (posed inside `keyed`).
pub(crate) fn expand(
    doc: &EditDocument,
    nodes: &[NodeView],
    ids: &[u32],
    width: Option<f32>,
    height: Option<f32>,
    base: Base,
    posed: Option<&Instance>,
) -> Result<Expansion, EditError> {
    for (key, v) in [("width", width), ("height", height)] {
        match v {
            Some(v) if !v.is_finite() => return Err(EditError::NonFinite { key }),
            Some(v) if v <= 0.0 => {
                return Err(EditError::BadCommand("size must be positive".into()));
            }
            _ => {}
        }
    }
    roots(doc, ids)?; // only checks: every id is a Group, Bone, Shape, Image or Text
    let set: HashSet<u32> = ids.iter().copied().collect();
    let single = (ids.len() == 1).then(|| ids[0]);
    let m = match measure(doc, nodes, posed, &set, single) {
        Some(m) if width.is_some() || height.is_some() => m,
        _ => return Ok(Expansion::default()),
    };
    let [ow, oh] = m.size();
    let factor = |new: Option<f32>, old: f32| match new {
        Some(n) if old > 0.0 => f64::from(n) / f64::from(old),
        _ => 1.0,
    };
    let (kx, ky) = (factor(width, ow), factor(height, oh));
    let [a, b, c, d, ..] = m.frame.0.map(f64::from);
    let [x0, y0, ..] = m.local.map(f64::from);
    // Case 1 needs the obb in the Shape's own space: a singular world falls back to an
    // artboard-space frame, so it takes case 2.
    let own = |id| nodes.iter().any(|n| n.id == id && n.world == m.frame);
    let parametric = |id: u32| -> Option<(u32, &vbie_format::Object)> {
        let obj = doc.get(id)?;
        // Text on a path has no box: its scale sizes the letters.
        if obj.type_key == types::TEXT && obj.reference(props::TEXT_PATH_ID).is_none() {
            return Some((id, obj));
        }
        if obj.type_key == types::SHAPE {
            let geom = kids(doc, id, GEOMETRY);
            if let [g] = geom.as_slice()
                && PARAMETRIC.contains(&g.type_key)
            {
                return Some((id, *g));
            }
        }
        None
    };
    if let Some((node_id, target)) = single.filter(|&id| own(id)).and_then(parametric) {
        // Geometry scales about the node origin: corner 0 moves by W·((1−k)·corner).
        let (ux, uy) = ((1.0 - kx) * x0, (1.0 - ky) * y0);
        let shift = [1.0, 0.0, 0.0, 1.0, a * ux + c * uy, b * ux + d * uy];
        let mut cmds = vec![transform(vec![node_id], shift)];
        for (key, k, name) in [(props::WIDTH, kx, "width"), (props::HEIGHT, ky, "height")] {
            if k != 1.0 {
                let stored = base(target, key);
                let old_local = if target.type_key == types::TEXT && stored <= 0.0 {
                    if key == props::WIDTH {
                        m.local[2] - m.local[0]
                    } else {
                        m.local[3] - m.local[1]
                    }
                } else {
                    stored
                };
                let v = (f64::from(old_local) * k) as f32;
                if !v.is_finite() {
                    return Err(EditError::NonFinite { key: name });
                }
                let (tid, key) = (target.id(), Key::Number(key));
                cmds.push(Command::Set {
                    id: tid,
                    key,
                    value: json!(v),
                });
            }
        }
        return Ok(Expansion {
            cmds,
            roots: Vec::new(),
        });
    }
    let Some(binv) = inverse([a, b, c, d, 0.0, 0.0]) else {
        return Ok(Expansion::default());
    };
    let s = mul(
        [a, b, c, d, 0.0, 0.0],
        mul([kx, 0.0, 0.0, ky, 0.0, 0.0], binv),
    );
    // About corner 0: T(c0)·S·T(−c0).
    let [cx, cy] = m.at(m.local[0], m.local[1]).map(f64::from);
    let (tx, ty) = (cx - (s[0] * cx + s[2] * cy), cy - (s[1] * cx + s[3] * cy));
    let matrix = [s[0], s[1], s[2], s[3], tx, ty];
    Ok(Expansion {
        cmds: vec![transform(ids.to_vec(), matrix)],
        roots: Vec::new(),
    })
}

fn transform(ids: Vec<u32>, m: [f64; 6]) -> Command {
    Command::Transform {
        ids,
        matrix: m.map(|v| v as f32),
    }
}
