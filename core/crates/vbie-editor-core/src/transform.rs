//! The compound `transform` command (Call 12): an artboard-space matrix `M` (`W' = M·W`)
//! becomes `set`s of `x`, `y`, `rotation`, `scaleX`, `scaleY` per object, origin kept.
//! Local values come from a `Base`: the stored ones, or the posed ones inside `keyed`.

use crate::resolve::{Resolved, existing};
use crate::{EditDocument, EditError};
use std::collections::HashSet;
use std::f64::consts::TAU;
use vbie_format::{Object, Value};
use vbie_runtime::NodeView;
use vbie_schema::{prop_def, props, types};

pub(crate) type M = [f64; 6];
pub(crate) const IDENTITY: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// Reads an object's local float: `float_or_default` in Design mode, posed inside `keyed`.
pub(crate) type Base<'a> = &'a dyn Fn(&Object, u16) -> f32;

pub(crate) fn expand(
    doc: &EditDocument,
    nodes: &[NodeView],
    ids: &[u32],
    m: [f32; 6],
    base: Base,
) -> Result<Vec<Resolved>, EditError> {
    if !m.iter().all(|v| v.is_finite()) {
        return Err(EditError::NonFinite { key: "matrix" });
    }
    let m = m.map(f64::from);
    let mut out = Vec::new();
    for id in roots(doc, ids)? {
        let Some(o) = doc.get(id) else { continue };
        // A parent that is not posed (not in `nodes()`) or is singular: no change.
        let Some(p) = world(doc, nodes, o.parent_id()) else {
            continue;
        };
        let Some(pinv) = inverse(p) else { continue };
        let pure = m[..4] == IDENTITY[..4];
        let r = if pure {
            let [a, b, c, d, ..] = pinv;
            let [.., tx, ty] = m;
            [1.0, 0.0, 0.0, 1.0, a * tx + c * ty, b * tx + d * ty]
        } else {
            mul(pinv, mul(m, p))
        };
        out.extend(
            changes(o, r, pure, base)?
                .into_iter()
                .map(|(key, v)| Resolved::Put {
                    id,
                    key,
                    value: Some(Value::Float(v)),
                }),
        );
    }
    Ok(out)
}

/// `ids` without duplicates and ids under another listed id, in the given order. Every id
/// must be a Group, Bone, Shape, Image or Text.
pub(crate) fn roots(doc: &EditDocument, ids: &[u32]) -> Result<Vec<u32>, EditError> {
    for &id in ids {
        if !matches!(
            existing(doc, id)?.type_key,
            types::GROUP
                | types::BONE
                | types::SHAPE
                | types::IMAGE
                | types::TEXT
                | types::COMPONENT_INSTANCE
        ) {
            return Err(EditError::NotTransformable(id));
        }
    }
    let selected: HashSet<u32> = ids.iter().copied().collect();
    let mut seen = HashSet::new();
    let under = |id| doc.ancestors(id).any(|p| selected.contains(&p.id()));
    Ok(ids
        .iter()
        .copied()
        .filter(|&id| seen.insert(id) && !under(id))
        .collect())
}

/// The changed `(key, value)`s of `o` for `L' = R·L`, where `R = Pn⁻¹·M·Po`; `pure`: `R` is
/// a translation, which never rewrites rotation or scale with float noise.
pub(crate) fn changes(
    o: &Object,
    r: M,
    pure: bool,
    base: Base,
) -> Result<Vec<(u16, f32)>, EditError> {
    let mut out = Vec::new();
    for (key, v) in decompose(o, r, pure, base) {
        let v = v as f32 + 0.0; // +0.0 turns -0.0 into 0.0
        if !v.is_finite() {
            let key = prop_def(key).map_or("", |d| d.name);
            return Err(EditError::NonFinite { key });
        }
        if v.to_bits() != base(o, key).to_bits() {
            out.push((key, v));
        }
    }
    Ok(out)
}

fn decompose(o: &Object, r: M, pure: bool, base: Base) -> Vec<(u16, f64)> {
    let get = |key| f64::from(base(o, key));
    let (x, y, rot) = (get(props::X), get(props::Y), get(props::ROTATION));
    if pure {
        return vec![(props::X, x + r[4]), (props::Y, y + r[5])];
    }
    let (ox, oy) = (get(props::ORIGIN_X), get(props::ORIGIN_Y));
    let (sin, cos) = rot.sin_cos();
    let (sx, sy) = (get(props::SCALE_X), get(props::SCALE_Y));
    let local = mul(
        [cos * sx, sin * sx, -sin * sy, cos * sy, x, y],
        [1.0, 0.0, 0.0, 1.0, -ox, -oy],
    );
    let [a, b, c, d, tx, ty] = mul(r, local);
    let scales = |rot: f64| {
        let (sin, cos) = rot.sin_cos();
        (a * cos + b * sin, -c * sin + d * cos)
    };
    let rot = if a == 0.0 && b == 0.0 {
        rot
    } else {
        // (θ, ±scale) and (θ + π, ∓scale) give the same matrix: keep the current scale
        // signs (a turn past 180° stays a turn), else (a flip) the rotation nearer `rot`.
        let [r1, r2] = [b.atan2(a), (-b).atan2(-a)].map(|r| unwind(rot, r));
        let keeps = |r| {
            let (nx, ny) = scales(r);
            (nx < 0.0) == (sx < 0.0) && (ny < 0.0) == (sy < 0.0)
        };
        match (keeps(r1), keeps(r2)) {
            (true, false) => r1,
            (false, true) => r2,
            _ if (rot - r1).abs() <= (rot - r2).abs() => r1,
            _ => r2,
        }
    };
    let (nsx, nsy) = scales(rot);
    vec![
        (props::X, a * ox + c * oy + tx),
        (props::Y, b * ox + d * oy + ty),
        (props::ROTATION, rot),
        (props::SCALE_X, nsx),
        (props::SCALE_Y, nsy),
    ]
}

/// `r` shifted by whole turns towards `old` (so it may leave ±π).
fn unwind(old: f64, r: f64) -> f64 {
    r + TAU * ((old - r) / TAU).round()
}

/// The world matrix of `parent`: identity without one or for an artboard, else from the
/// posed nodes (`None` when the parent is not posed).
pub(crate) fn world(doc: &EditDocument, nodes: &[NodeView], parent: Option<u32>) -> Option<M> {
    let Some(pid) = parent else {
        return Some(IDENTITY);
    };
    if doc.get(pid)?.type_key == types::ARTBOARD {
        return Some(IDENTITY);
    }
    let n = nodes.iter().find(|n| n.id == pid)?;
    Some(n.world.0.map(f64::from))
}

pub(crate) fn mul(l: M, r: M) -> M {
    [
        l[0] * r[0] + l[2] * r[1],
        l[1] * r[0] + l[3] * r[1],
        l[0] * r[2] + l[2] * r[3],
        l[1] * r[2] + l[3] * r[3],
        l[0] * r[4] + l[2] * r[5] + l[4],
        l[1] * r[4] + l[3] * r[5] + l[5],
    ]
}

pub(crate) fn inverse([a, b, c, d, tx, ty]: M) -> Option<M> {
    let det = a * d - b * c;
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
    Some([ia, ib, ic, id, -(ia * tx + ic * ty), -(ib * tx + id * ty)])
}

#[cfg(test)]
#[path = "transform_tests.rs"]
mod tests;
