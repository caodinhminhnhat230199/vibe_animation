//! The compound `transform` command (Call 12): an artboard-space matrix `M` (`W' = M·W`)
//! becomes `set`s of `x`, `y`, `rotation`, `scaleX`, `scaleY` per object, origin kept.

use crate::command::{Resolved, existing};
use crate::{EditDocument, EditError};
use std::collections::HashSet;
use std::f64::consts::TAU;
use vbie_format::{Object, Value};
use vbie_runtime::NodeView;
use vbie_schema::{DefaultValue, prop_def, props, types};

type M = [f64; 6];

pub(crate) fn expand(
    doc: &EditDocument,
    nodes: &[NodeView],
    ids: &[u32],
    m: [f32; 6],
) -> Result<Vec<Resolved>, EditError> {
    if !m.iter().all(|v| v.is_finite()) {
        return Err(EditError::NonFinite { key: "matrix" });
    }
    for &id in ids {
        if !matches!(
            existing(doc, id)?.type_key,
            types::GROUP | types::SHAPE | types::IMAGE
        ) {
            return Err(EditError::NotTransformable(id));
        }
    }
    let m = m.map(f64::from);
    let selected: HashSet<u32> = ids.iter().copied().collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &id in ids {
        if !seen.insert(id) || under(doc, id, &selected) {
            continue;
        }
        let Some(o) = doc.get(id) else { continue };
        // A parent that is not posed (not in `nodes()`) or is singular: no change.
        let Some(p) = parent_world(doc, nodes, o) else {
            continue;
        };
        let Some(pinv) = inverse(p) else { continue };
        for (key, v) in decompose(o, m, p, pinv) {
            let v = v as f32 + 0.0; // +0.0 turns -0.0 into 0.0
            let def_name = prop_def(key).map_or("", |d| d.name);
            if !v.is_finite() {
                return Err(EditError::NonFinite { key: def_name });
            }
            if v.to_bits() != float(o, key).to_bits() {
                out.push(Resolved::Put {
                    id,
                    key,
                    value: Some(Value::Float(v)),
                });
            }
        }
    }
    Ok(out)
}

/// New `(key, value)`s of `o` for `L' = P⁻¹·M·P·L`.
fn decompose(o: &Object, m: M, p: M, pinv: M) -> Vec<(u16, f64)> {
    let get = |key| f64::from(float(o, key));
    let (x, y, r) = (get(props::X), get(props::Y), get(props::ROTATION));
    let [a, b, c, d, tx, ty] = m;
    if [a, b, c, d] == [1.0, 0.0, 0.0, 1.0] {
        // A pure move never rewrites rotation or scale with float noise.
        let [a, b, c, d, ..] = pinv;
        return vec![
            (props::X, x + a * tx + c * ty),
            (props::Y, y + b * tx + d * ty),
        ];
    }
    let (ox, oy) = (get(props::ORIGIN_X), get(props::ORIGIN_Y));
    let (sin, cos) = r.sin_cos();
    let (sx, sy) = (get(props::SCALE_X), get(props::SCALE_Y));
    let local = mul(
        [cos * sx, sin * sx, -sin * sy, cos * sy, x, y],
        [1.0, 0.0, 0.0, 1.0, -ox, -oy],
    );
    let [a, b, c, d, tx, ty] = mul(mul(pinv, mul(m, p)), local);
    let r = if a == 0.0 && b == 0.0 {
        r
    } else {
        nearest(r, b.atan2(a), (-b).atan2(-a))
    };
    let (sin, cos) = r.sin_cos();
    vec![
        (props::X, a * ox + c * oy + tx),
        (props::Y, b * ox + d * oy + ty),
        (props::ROTATION, r),
        (props::SCALE_X, a * cos + b * sin),
        (props::SCALE_Y, -c * sin + d * cos),
    ]
}

/// Of `r1` and `r2`, each shifted by whole turns towards `old`, the nearer (a tie takes `r1`).
fn nearest(old: f64, r1: f64, r2: f64) -> f64 {
    let shift = |r: f64| r + TAU * ((old - r) / TAU).round();
    let (s1, s2) = (shift(r1), shift(r2));
    if (old - s1).abs() <= (old - s2).abs() {
        s1
    } else {
        s2
    }
}

/// True when an ancestor of `id` is selected.
fn under(doc: &EditDocument, id: u32, selected: &HashSet<u32>) -> bool {
    let mut at = doc.get(id).and_then(Object::parent_id);
    // The bound keeps a (never expected) cyclic document from looping forever.
    for _ in 0..doc.document().objects.len() {
        match at {
            Some(p) if selected.contains(&p) => return true,
            Some(p) => at = doc.get(p).and_then(Object::parent_id),
            None => return false,
        }
    }
    false
}

/// The parent's world matrix: identity without a parent or under an artboard, else from
/// the posed nodes (`None` when the parent is not posed).
fn parent_world(doc: &EditDocument, nodes: &[NodeView], o: &Object) -> Option<M> {
    const IDENTITY: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let Some(pid) = o.parent_id() else {
        return Some(IDENTITY);
    };
    let parent = doc.get(pid)?;
    if parent.type_key == types::ARTBOARD {
        return Some(IDENTITY);
    }
    let n = nodes.iter().find(|n| n.id == parent.id())?;
    Some(n.world.0.map(f64::from))
}

/// The stored float, else the registry default, else 0.
fn float(o: &Object, key: u16) -> f32 {
    match (o.get(key), prop_def(key).map(|d| &d.default)) {
        (Some(Value::Float(v)), _) => *v,
        (_, Some(DefaultValue::Float(v))) => *v,
        _ => 0.0,
    }
}

fn mul(l: M, r: M) -> M {
    [
        l[0] * r[0] + l[2] * r[1],
        l[1] * r[0] + l[3] * r[1],
        l[0] * r[2] + l[2] * r[3],
        l[1] * r[2] + l[3] * r[3],
        l[0] * r[4] + l[2] * r[5] + l[4],
        l[1] * r[4] + l[3] * r[5] + l[5],
    ]
}

fn inverse([a, b, c, d, tx, ty]: M) -> Option<M> {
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
