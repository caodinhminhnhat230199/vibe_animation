//! 2D polygon boolean operations (`Union`, `Subtract`, `Intersect`, `Exclude`) for `Shape` nodes.
//! Flattens posed geometries into world-space polygons, splits edges at intersections,
//! classifies sub-edges via left/right normal point-in-polygon tests, chains closed loops,
//! and emits one replacement `Shape` (preserving the first shape's paints) in one undo step.

use crate::command::{BooleanKind, Command, Key, NewObject};
use crate::compound::Expansion;
use crate::resolve::existing;
use crate::{EditDocument, EditError};
use serde_json::{Map, json};
use std::collections::HashSet;
use vbie_draw::{Mat2D, Path, Verb};
use vbie_format::{Object, Value};
use vbie_runtime::NodeView;
use vbie_schema::{props, types};

const CUBIC_STEPS: usize = 12;
const MAX_INPUT_VERTICES: usize = 2048;
const MAX_INTERSECTIONS: usize = 4096;
const MAX_OUTPUT_VERTICES: usize = 4096;
const EPS: f64 = 1e-6;
const SNAP_KEY: f64 = 1e4;

type Pt = [f64; 2];
type Ring = Vec<Pt>;

/// Expands `Command::BooleanOp { ids, kind }` into creating one merged `Shape` and deleting the originals.
pub(crate) fn boolean_op(
    doc: &EditDocument,
    nodes: &[NodeView],
    ids: &[u32],
    kind: BooleanKind,
) -> Result<Expansion, EditError> {
    let mut unique = Vec::new();
    let mut seen = HashSet::new();
    for &id in ids {
        if seen.insert(id) {
            let o = existing(doc, id)?;
            if o.type_key != types::SHAPE {
                return Err(EditError::NotShape(id));
            }
            unique.push(id);
        }
    }
    if unique.len() < 2 {
        return Err(EditError::BadCommand(
            "booleanOp requires at least 2 distinct Shape ids".into(),
        ));
    }

    let mut polys: Vec<Vec<Ring>> = Vec::with_capacity(unique.len());
    let mut total_verts = 0usize;
    for &id in &unique {
        let node = nodes
            .iter()
            .find(|n| n.id == id)
            .ok_or(EditError::NotTransformable(id))?;
        let geom = node
            .geometry
            .as_ref()
            .ok_or_else(|| EditError::BadCommand(format!("shape {id} has no geometry")))?;
        let rings = flatten_path(geom, node.world)?;
        total_verts += rings.iter().map(Vec::len).sum::<usize>();
        if total_verts > MAX_INPUT_VERTICES {
            return Err(EditError::BadCommand(format!(
                "booleanOp input exceeds {MAX_INPUT_VERTICES} vertices"
            )));
        }
        polys.push(rings);
    }

    let mut acc = polys.remove(0);
    for next in polys {
        acc = combine_polygons(&acc, &next, kind)?;
    }
    if acc.is_empty() {
        return Err(EditError::BadCommand(
            "boolean operation produced an empty path".into(),
        ));
    }

    let out_verts: usize = acc.iter().map(Vec::len).sum();
    if out_verts > MAX_OUTPUT_VERTICES {
        return Err(EditError::BadCommand(format!(
            "booleanOp result exceeds {MAX_OUTPUT_VERTICES} vertices"
        )));
    }

    let first_id = unique[0];
    let first = existing(doc, first_id)?;
    let parent_id = first
        .parent_id()
        .ok_or(EditError::NotTransformable(first_id))?;
    let parent_world = nodes
        .iter()
        .find(|n| n.id == parent_id)
        .map_or(Mat2D::IDENTITY, |n| n.world);
    let inv_parent = invert_mat(parent_world).unwrap_or(Mat2D::IDENTITY);

    // Transform result rings into parent space and compute bounding center for the new Shape.
    let mut local_rings: Vec<Ring> = Vec::with_capacity(acc.len());
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for ring in &acc {
        let mut r = Vec::with_capacity(ring.len());
        for &p in ring {
            let lp = map_pt(inv_parent, p);
            min_x = min_x.min(lp[0]);
            min_y = min_y.min(lp[1]);
            max_x = max_x.max(lp[0]);
            max_y = max_y.max(lp[1]);
            r.push(lp);
        }
        local_rings.push(r);
    }
    let cx = (min_x + max_x) * 0.5;
    let cy = (min_y + max_y) * 0.5;

    let shape_id = doc.next_id();
    let mut next_id = shape_id + 1;
    let mut alloc = || {
        let id = next_id;
        next_id += 1;
        id
    };

    let mut children: Vec<NewObject> = Vec::new();
    for ring in &local_rings {
        let path_id = alloc();
        let verts: Vec<NewObject> = ring
            .iter()
            .map(|&[px, py]| {
                let mut props_map = Map::new();
                props_map.insert("x".into(), json!((px - cx) as f32));
                props_map.insert("y".into(), json!((py - cy) as f32));
                props_map.insert("vertexKind".into(), json!("straight"));
                NewObject {
                    type_name: Key::Name("Vertex".into()),
                    id: Some(alloc()),
                    parent_id: None,
                    props: props_map,
                    children: Vec::new(),
                }
            })
            .collect();
        let mut path_props = Map::new();
        path_props.insert("closed".into(), json!(true));
        children.push(NewObject {
            type_name: Key::Name("PointsPath".into()),
            id: Some(path_id),
            parent_id: None,
            props: path_props,
            children: verts,
        });
    }

    // Clone Fill & Stroke subtrees from the first Shape so visual styling is preserved.
    let mut has_paint = false;
    for child_id in doc.children(Some(first_id)) {
        if let Some(child) = doc.get(child_id)
            && matches!(child.type_key, types::FILL | types::STROKE)
        {
            children.push(clone_subtree_object(doc, child, &mut alloc));
            has_paint = true;
        }
    }
    if !has_paint {
        let mut color_props = Map::new();
        color_props.insert("color".into(), json!("#FFD9D9D9"));
        children.push(NewObject {
            type_name: Key::Name("Fill".into()),
            id: Some(alloc()),
            parent_id: None,
            props: Map::new(),
            children: vec![NewObject {
                type_name: Key::Name("SolidColor".into()),
                id: Some(alloc()),
                parent_id: None,
                props: color_props,
                children: Vec::new(),
            }],
        });
    }

    let op_label = match kind {
        BooleanKind::Union => "Union",
        BooleanKind::Subtract => "Subtract",
        BooleanKind::Intersect => "Intersect",
        BooleanKind::Exclude => "Exclude",
    };
    let mut shape_props = Map::new();
    shape_props.insert("name".into(), json!(op_label));
    shape_props.insert("x".into(), json!(cx as f32));
    shape_props.insert("y".into(), json!(cy as f32));
    if let Some(Value::Float(op)) = first.get(props::OPACITY) {
        shape_props.insert("opacity".into(), json!(*op));
    }

    let siblings = doc.children(Some(parent_id));
    let insert_idx = siblings.iter().position(|&c| c == first_id);

    let shape_obj = NewObject {
        type_name: Key::Name("Shape".into()),
        id: Some(shape_id),
        parent_id: Some(parent_id),
        props: shape_props,
        children,
    };

    let mut cmds = vec![Command::Create {
        object: shape_obj,
        index: insert_idx,
    }];
    for &id in &unique {
        cmds.push(Command::Delete { id });
    }

    Ok(Expansion {
        cmds,
        roots: vec![shape_id],
    })
}

fn clone_subtree_object(
    doc: &EditDocument,
    obj: &Object,
    alloc: &mut impl FnMut() -> u32,
) -> NewObject {
    let type_name = vbie_schema::type_def(obj.type_key).map_or_else(
        || Key::Number(obj.type_key),
        |d| Key::Name(d.name.to_owned()),
    );
    let mut map = Map::new();
    for prop in &obj.properties {
        if prop.key == props::ID || prop.key == props::PARENT_ID {
            continue;
        }
        if let Some(def) = vbie_schema::prop_def(prop.key) {
            map.insert(def.name.to_owned(), crate::query::to_json(def, &prop.value));
        }
    }
    let children = doc
        .children(Some(obj.id()))
        .into_iter()
        .filter_map(|cid| doc.get(cid))
        .map(|c| clone_subtree_object(doc, c, alloc))
        .collect();
    NewObject {
        type_name,
        id: Some(alloc()),
        parent_id: None,
        props: map,
        children,
    }
}

fn map_pt(m: Mat2D, [x, y]: Pt) -> Pt {
    let [a, b, c, d, e, f] = m.0;
    [
        a as f64 * x + c as f64 * y + e as f64,
        b as f64 * x + d as f64 * y + f as f64,
    ]
}

fn invert_mat(m: Mat2D) -> Option<Mat2D> {
    let [a, b, c, d, e, f] = m.0;
    let det = a * d - b * c;
    if det.abs() < 1e-12 || !det.is_finite() {
        return None;
    }
    Some(Mat2D([
        d / det,
        -b / det,
        -c / det,
        a / det,
        (c * f - d * e) / det,
        (b * e - a * f) / det,
    ]))
}

fn flatten_path(path: &Path, world: Mat2D) -> Result<Vec<Ring>, EditError> {
    let mut rings = Vec::new();
    let mut cur: Ring = Vec::new();
    let mut pi = 0usize;
    for &verb in &path.verbs {
        match verb {
            Verb::Move => {
                if cur.len() >= 3 {
                    rings.push(clean_ring(cur));
                }
                cur = Vec::new();
                if let Some(&p) = path.points.get(pi) {
                    cur.push(map_pt(world, [p[0] as f64, p[1] as f64]));
                }
                pi += 1;
            }
            Verb::Line => {
                if let Some(&p) = path.points.get(pi) {
                    cur.push(map_pt(world, [p[0] as f64, p[1] as f64]));
                }
                pi += 1;
            }
            Verb::Cubic => {
                if let (Some(&p0), Some(&c1), Some(&c2), Some(&p3)) = (
                    cur.last().copied().as_ref(),
                    path.points.get(pi),
                    path.points.get(pi + 1),
                    path.points.get(pi + 2),
                ) {
                    let c1w = map_pt(world, [c1[0] as f64, c1[1] as f64]);
                    let c2w = map_pt(world, [c2[0] as f64, c2[1] as f64]);
                    let p3w = map_pt(world, [p3[0] as f64, p3[1] as f64]);
                    for step in 1..=CUBIC_STEPS {
                        let t = step as f64 / CUBIC_STEPS as f64;
                        let u = 1.0 - t;
                        let x = u * u * u * p0[0]
                            + 3.0 * u * u * t * c1w[0]
                            + 3.0 * u * t * t * c2w[0]
                            + t * t * t * p3w[0];
                        let y = u * u * u * p0[1]
                            + 3.0 * u * u * t * c1w[1]
                            + 3.0 * u * t * t * c2w[1]
                            + t * t * t * p3w[1];
                        cur.push([x, y]);
                    }
                }
                pi += 3;
            }
            Verb::Close => {
                if cur.len() >= 3 {
                    rings.push(clean_ring(cur));
                }
                cur = Vec::new();
            }
        }
    }
    if cur.len() >= 3 {
        rings.push(clean_ring(cur));
    }
    rings.retain(|r| r.len() >= 3 && ring_area(r).abs() > 1e-4);
    Ok(rings)
}

fn clean_ring(mut ring: Ring) -> Ring {
    let mut dedup: Ring = Vec::with_capacity(ring.len());
    for p in ring.drain(..) {
        if dedup
            .last()
            .is_none_or(|&q| (p[0] - q[0]).hypot(p[1] - q[1]) > EPS)
        {
            dedup.push(p);
        }
    }
    while dedup.len() > 1
        && (dedup[0][0] - dedup[dedup.len() - 1][0]).hypot(dedup[0][1] - dedup[dedup.len() - 1][1])
            <= EPS
    {
        dedup.pop();
    }
    simplify_collinear(dedup)
}

fn simplify_collinear(ring: Ring) -> Ring {
    if ring.len() < 3 {
        return ring;
    }
    let mut out = Vec::with_capacity(ring.len());
    let n = ring.len();
    for i in 0..n {
        let prev = ring[(i + n - 1) % n];
        let cur = ring[i];
        let next = ring[(i + 1) % n];
        let cross =
            (cur[0] - prev[0]) * (next[1] - cur[1]) - (cur[1] - prev[1]) * (next[0] - cur[0]);
        let dot = (cur[0] - prev[0]) * (next[0] - cur[0]) + (cur[1] - prev[1]) * (next[1] - cur[1]);
        if cross.abs() > 1e-5 || dot < 0.0 {
            out.push(cur);
        }
    }
    out
}

fn ring_area(ring: &[Pt]) -> f64 {
    let n = ring.len();
    if n < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum * 0.5
}

fn point_in_polys(pt: Pt, polys: &[Ring]) -> bool {
    let mut inside = false;
    for ring in polys {
        let n = ring.len();
        if n < 3 {
            continue;
        }
        let mut j = n - 1;
        for i in 0..n {
            let a = ring[i];
            let b = ring[j];
            if ((a[1] > pt[1]) != (b[1] > pt[1]))
                && (pt[0] < (b[0] - a[0]) * (pt[1] - a[1]) / (b[1] - a[1]) + a[0])
            {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

fn eval_op(in_a: bool, in_b: bool, kind: BooleanKind) -> bool {
    match kind {
        BooleanKind::Union => in_a || in_b,
        BooleanKind::Subtract => in_a && !in_b,
        BooleanKind::Intersect => in_a && in_b,
        BooleanKind::Exclude => in_a ^ in_b,
    }
}

fn collect_edges(polys: &[Ring]) -> Vec<(Pt, Pt)> {
    let mut edges = Vec::new();
    for ring in polys {
        let n = ring.len();
        for i in 0..n {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            if (b[0] - a[0]).hypot(b[1] - a[1]) > EPS {
                edges.push((a, b));
            }
        }
    }
    edges
}

/// Computes parameter `t in [0, 1]` along segment `a0->a1` where it intersects or touches `b0->b1`.
fn split_params(a0: Pt, a1: Pt, b0: Pt, b1: Pt, out: &mut Vec<f64>) {
    let dax = a1[0] - a0[0];
    let day = a1[1] - a0[1];
    let dbx = b1[0] - b0[0];
    let dby = b1[1] - b0[1];
    let denom = dax * dby - day * dbx;
    if denom.abs() > 1e-10 {
        let t = ((b0[0] - a0[0]) * dby - (b0[1] - a0[1]) * dbx) / denom;
        let u = ((b0[0] - a0[0]) * day - (b0[1] - a0[1]) * dax) / denom;
        if (-EPS..=1.0 + EPS).contains(&t) && (-EPS..=1.0 + EPS).contains(&u) {
            out.push(t.clamp(0.0, 1.0));
        }
    } else {
        // Collinear overlap: project b0 and b1 onto a0->a1.
        let cross = (b0[0] - a0[0]) * day - (b0[1] - a0[1]) * dax;
        let len2 = dax * dax + day * day;
        if len2 > EPS * EPS && cross.abs() <= 1e-5 * len2.sqrt() {
            for p in [b0, b1] {
                let t = ((p[0] - a0[0]) * dax + (p[1] - a0[1]) * day) / len2;
                if (EPS..1.0 - EPS).contains(&t) {
                    out.push(t);
                }
            }
        }
    }
}

fn split_all(edges: &[(Pt, Pt)], others: &[(Pt, Pt)]) -> Result<Vec<(Pt, Pt)>, EditError> {
    let mut sub = Vec::new();
    let mut total_splits = 0usize;
    for &(a0, a1) in edges {
        let mut ts = vec![0.0_f64, 1.0_f64];
        for &(b0, b1) in others {
            split_params(a0, a1, b0, b1, &mut ts);
            if ts.len() + total_splits > MAX_INTERSECTIONS {
                return Err(EditError::BadCommand(
                    "booleanOp exceeded intersection limit".into(),
                ));
            }
        }
        ts.sort_by(|x, y| x.total_cmp(y));
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
        total_splits += ts.len().saturating_sub(2);
        for w in ts.windows(2) {
            let p0 = [
                a0[0] + (a1[0] - a0[0]) * w[0],
                a0[1] + (a1[1] - a0[1]) * w[0],
            ];
            let p1 = [
                a0[0] + (a1[0] - a0[0]) * w[1],
                a0[1] + (a1[1] - a0[1]) * w[1],
            ];
            if (p1[0] - p0[0]).hypot(p1[1] - p0[1]) > 1e-5 {
                sub.push((p0, p1));
            }
        }
    }
    Ok(sub)
}

fn pt_key(p: Pt) -> (i64, i64) {
    (
        (p[0] * SNAP_KEY).round() as i64,
        (p[1] * SNAP_KEY).round() as i64,
    )
}

fn combine_polygons(a: &[Ring], b: &[Ring], kind: BooleanKind) -> Result<Vec<Ring>, EditError> {
    let edges_a = collect_edges(a);
    let edges_b = collect_edges(b);
    let mut all_sub = split_all(&edges_a, &edges_b)?;
    all_sub.extend(split_all(&edges_b, &edges_a)?);

    let mut kept: Vec<(Pt, Pt)> = Vec::new();
    let mut seen_undirected = HashSet::new();

    for (p0, p1) in all_sub {
        let k0 = pt_key(p0);
        let k1 = pt_key(p1);
        if k0 == k1 {
            continue;
        }
        let canon = if k0 < k1 { (k0, k1) } else { (k1, k0) };
        if !seen_undirected.insert(canon) {
            continue;
        }
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        let len = dx.hypot(dy);
        if len <= 1e-5 {
            continue;
        }
        let mid = [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5];
        let probe = (len * 0.01).clamp(1e-4, 1e-2);
        let nx = -dy / len * probe;
        let ny = dx / len * probe;
        let left = [mid[0] + nx, mid[1] + ny];
        let right = [mid[0] - nx, mid[1] - ny];

        let left_in = eval_op(point_in_polys(left, a), point_in_polys(left, b), kind);
        let right_in = eval_op(point_in_polys(right, a), point_in_polys(right, b), kind);

        if left_in && !right_in {
            kept.push((p0, p1));
        } else if right_in && !left_in {
            kept.push((p1, p0));
        }
    }

    Ok(chain_edges(kept))
}

fn chain_edges(edges: Vec<(Pt, Pt)>) -> Vec<Ring> {
    let n = edges.len();
    if n == 0 {
        return Vec::new();
    }
    let mut used = vec![false; n];
    let mut out = Vec::new();

    for start_idx in 0..n {
        if used[start_idx] {
            continue;
        }
        used[start_idx] = true;
        let (s0, mut cur) = edges[start_idx];
        let start_key = pt_key(s0);
        let mut ring = vec![s0, cur];
        let mut prev_dir = [cur[0] - s0[0], cur[1] - s0[1]];

        for _ in 0..n {
            let cur_key = pt_key(cur);
            if cur_key == start_key {
                ring.pop();
                break;
            }
            let in_angle = prev_dir[1].atan2(prev_dir[0]);
            let mut best: Option<(usize, f64)> = None;
            for (i, &(e0, e1)) in edges.iter().enumerate() {
                if used[i] || pt_key(e0) != cur_key {
                    continue;
                }
                let out_angle = (e1[1] - e0[1]).atan2(e1[0] - e0[0]);
                // Smallest counter-clockwise turn from reverse incoming direction keeps faces separate.
                let mut turn = out_angle - (in_angle + std::f64::consts::PI);
                while turn <= 0.0 {
                    turn += std::f64::consts::TAU;
                }
                if best.is_none_or(|(_, bt)| turn < bt) {
                    best = Some((i, turn));
                }
            }
            let Some((next_idx, _)) = best else {
                break;
            };
            used[next_idx] = true;
            let (e0, e1) = edges[next_idx];
            prev_dir = [e1[0] - e0[0], e1[1] - e0[1]];
            cur = e1;
            ring.push(cur);
        }

        let cleaned = clean_ring(ring);
        if cleaned.len() >= 3 && ring_area(&cleaned).abs() > 1e-4 {
            out.push(cleaned);
        }
    }
    out
}
