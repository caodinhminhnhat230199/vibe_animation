//! Topological resolution of rig constraints (`IK`, `Transform`, `Rotation`, `Scale`, `Distance`, `FollowPath`).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use vbie_format::{Object, Value};
use vbie_schema::{DefaultValue, DistanceMode, prop_def, props, types};

use super::scene::SceneBuilder;
use crate::model::constraints::{ConstraintDef, ConstraintKind};
use crate::model::scene::{NodeDef, NodeKind};

/// Hard budget on valid constraints evaluated per artboard.
pub(crate) const MAX_CONSTRAINTS: usize = 256;
/// Maximum bones in a single IK chain (root..=tip).
pub(crate) const MAX_IK_CHAIN: usize = 16;

fn is_constraint(type_key: u16) -> bool {
    matches!(
        type_key,
        types::IKCONSTRAINT
            | types::TRANSFORM_CONSTRAINT
            | types::ROTATION_CONSTRAINT
            | types::SCALE_CONSTRAINT
            | types::DISTANCE_CONSTRAINT
            | types::FOLLOW_PATH_CONSTRAINT
    )
}

fn flag(o: &Object, key: u16) -> bool {
    match o.get(key) {
        Some(Value::Bool(v)) => *v,
        _ => prop_def(key).is_some_and(|d| matches!(d.default, DefaultValue::Bool(true))),
    }
}

fn is_ancestor(nodes: &[NodeDef], anc: usize, mut node: usize, allow_equal: bool) -> bool {
    if !allow_equal {
        let Some(p) = nodes[node].parent else {
            return false;
        };
        node = p;
    }
    loop {
        if node == anc {
            return true;
        }
        let Some(p) = nodes[node].parent else {
            return false;
        };
        node = p;
    }
}

fn write_root(def: &ConstraintDef) -> usize {
    match &def.kind {
        ConstraintKind::Ik { bones, .. } => bones[0],
        ConstraintKind::Transform { owner_node, .. }
        | ConstraintKind::Rotation { owner_node, .. }
        | ConstraintKind::Scale { owner_node, .. }
        | ConstraintKind::Distance { owner_node, .. }
        | ConstraintKind::FollowPath { owner_node, .. } => *owner_node,
    }
}

fn topological_order(nodes: &[NodeDef], defs: Vec<ConstraintDef>) -> Vec<ConstraintDef> {
    let n = defs.len();
    if n <= 1 {
        return defs;
    }
    let write_roots: Vec<usize> = defs.iter().map(write_root).collect();
    let mut adj = vec![Vec::new(); n];
    let mut indeg = vec![0usize; n];
    for j in 0..n {
        let root_j = write_roots[j];
        for i in 0..n {
            if i == j {
                continue;
            }
            let dep = is_ancestor(nodes, root_j, defs[i].target_node, true)
                || is_ancestor(nodes, root_j, write_roots[i], false);
            if dep {
                adj[j].push(i);
                indeg[i] += 1;
            }
        }
    }

    // Kahn's with min-heap on file index preserves original order among independent nodes.
    let mut ready = BinaryHeap::new();
    for (i, &deg) in indeg.iter().enumerate() {
        if deg == 0 {
            ready.push(Reverse(i));
        }
    }
    let mut order = Vec::with_capacity(n);
    let mut seen = vec![false; n];
    while let Some(Reverse(u)) = ready.pop() {
        if seen[u] {
            continue;
        }
        seen[u] = true;
        order.push(u);
        for &v in &adj[u] {
            indeg[v] -= 1;
            if indeg[v] == 0 {
                ready.push(Reverse(v));
            }
        }
    }
    // Deterministic file-order fallback when cyclic references remain.
    for (i, &done) in seen.iter().enumerate() {
        if !done {
            order.push(i);
        }
    }

    let mut slots: Vec<Option<ConstraintDef>> = defs.into_iter().map(Some).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

impl<'a> SceneBuilder<'a> {
    /// Collects constraint children attached directly to `node_idx`.
    pub(super) fn add_constraints(&mut self, o: &Object, node_idx: usize) {
        for c in self.children_of(o) {
            if is_constraint(c.type_key) {
                self.raw_constraints.push((node_idx, c));
            }
        }
    }

    /// Resolves artboard constraints against the completed node table and sorts them topologically.
    pub(crate) fn resolve_constraints(&mut self) -> Vec<ConstraintDef> {
        let raw = std::mem::take(&mut self.raw_constraints);
        if raw.is_empty() {
            return Vec::new();
        }
        let mut defs = Vec::new();
        for (owner_node, obj) in raw {
            if defs.len() >= MAX_CONSTRAINTS {
                break;
            }
            let Some(target_id) = obj.reference(props::CONSTRAINT_TARGET_ID) else {
                continue;
            };
            let Some(&target_node) = self.node_ids.get(&target_id) else {
                continue;
            };
            let kind = match obj.type_key {
                types::IKCONSTRAINT => {
                    if !matches!(self.nodes[owner_node].kind, NodeKind::Bone { .. }) {
                        continue;
                    }
                    let count = (obj.uint(props::CHAIN_COUNT) as usize).clamp(1, MAX_IK_CHAIN);
                    let mut bones = Vec::with_capacity(count);
                    let mut cur = Some(owner_node);
                    while let Some(idx) = cur {
                        if !matches!(self.nodes[idx].kind, NodeKind::Bone { .. }) {
                            break;
                        }
                        bones.push(idx);
                        if bones.len() >= count {
                            break;
                        }
                        cur = self.nodes[idx].parent;
                    }
                    if bones.is_empty() {
                        continue;
                    }
                    bones.reverse();
                    if bones.contains(&target_node) {
                        continue;
                    }
                    let pole_node = obj
                        .reference(props::POLE_TARGET_ID)
                        .and_then(|id| self.node_ids.get(&id).copied())
                        .filter(|n| !bones.contains(n));
                    ConstraintKind::Ik {
                        bones,
                        invert: flag(obj, props::INVERT_DIRECTION),
                        pole_node,
                    }
                }
                types::TRANSFORM_CONSTRAINT => {
                    if owner_node == target_node {
                        continue;
                    }
                    ConstraintKind::Transform {
                        owner_node,
                        copy_x: flag(obj, props::COPY_X),
                        copy_y: flag(obj, props::COPY_Y),
                        copy_rot: flag(obj, props::COPY_ROTATION),
                        copy_scale: flag(obj, props::COPY_SCALE),
                    }
                }
                types::ROTATION_CONSTRAINT => {
                    if owner_node == target_node {
                        continue;
                    }
                    ConstraintKind::Rotation {
                        owner_node,
                        offset_angle: self.slots.float(obj, props::OFFSET_ANGLE),
                    }
                }
                types::SCALE_CONSTRAINT => {
                    if owner_node == target_node {
                        continue;
                    }
                    ConstraintKind::Scale {
                        owner_node,
                        copy_x: flag(obj, props::COPY_X),
                        copy_y: flag(obj, props::COPY_Y),
                    }
                }
                types::DISTANCE_CONSTRAINT => {
                    if owner_node == target_node {
                        continue;
                    }
                    ConstraintKind::Distance {
                        owner_node,
                        distance: self.slots.float(obj, props::DISTANCE),
                        mode: DistanceMode::from_u32(obj.uint(props::DISTANCE_MODE))
                            .unwrap_or(DistanceMode::Limit),
                    }
                }
                types::FOLLOW_PATH_CONSTRAINT => {
                    if owner_node == target_node {
                        continue;
                    }
                    let NodeKind::Shape(s) = &self.nodes[target_node].kind else {
                        continue;
                    };
                    ConstraintKind::FollowPath {
                        owner_node,
                        target_path: s.path,
                        path_offset: self.slots.float(obj, props::PATH_OFFSET),
                        orient: flag(obj, props::ORIENT),
                        offset_angle: self.slots.float(obj, props::OFFSET_ANGLE),
                    }
                }
                _ => continue,
            };
            let strength = self.slots.float(obj, props::STRENGTH);
            defs.push(ConstraintDef {
                target_node,
                strength,
                kind,
            });
        }
        topological_order(&self.nodes, defs)
    }
}
