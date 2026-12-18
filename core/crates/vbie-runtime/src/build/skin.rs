//! Two-pass resolution of `Skin`, `SkinBone`, and `VertexWeight` rig bindings onto `PointsPath` geometry.

use std::collections::HashMap;

use vbie_format::Object;
use vbie_schema::{props, types};

use crate::geom::{MAX_BONES_PER_SKIN, invert_mat2d_f64, mul_mat2d_f64};
use crate::model::path::{GeomDef, PathSource, SkinBoneDef, SkinDef};
use crate::model::scene::{NodeDef, NodeKind};

use super::scene::SceneBuilder;

pub(crate) enum SkinTarget {
    PointsPath { path_idx: usize, geom_idx: usize },
    NodeMesh { node_idx: usize },
}

pub(crate) struct PendingSkin<'a> {
    pub geom_idx: usize,
    pub skin_obj: &'a Object,
    pub vertex_weights: Vec<Vec<(u32, usize)>>,
}

pub(crate) struct RawSkin<'a> {
    pub target: SkinTarget,
    pub owner_obj_id: u32,
    pub skin_obj: &'a Object,
    pub vertex_weights: Vec<Vec<(u32, usize)>>,
}

fn read_bind_mat(o: &Object) -> [f64; 6] {
    [
        o.float(props::BIND_XX),
        o.float(props::BIND_XY),
        o.float(props::BIND_YX),
        o.float(props::BIND_YY),
        o.float(props::BIND_TX),
        o.float(props::BIND_TY),
    ]
    .map(f64::from)
}

fn push_ancestor_transform_slots(
    mut idx: usize,
    nodes: &[NodeDef],
    parent: &[Option<usize>],
    seen: &mut [bool],
    out: &mut Vec<usize>,
) {
    loop {
        if seen[idx] {
            break;
        }
        seen[idx] = true;
        let t = &nodes[idx].transform;
        out.extend([
            t.x, t.y, t.rotation, t.scale_x, t.scale_y, t.origin_x, t.origin_y,
        ]);
        let Some(p) = parent[idx] else {
            break;
        };
        idx = p;
    }
}

impl<'a> SceneBuilder<'a> {
    /// Extracts raw `Skin` + `VertexWeight` metadata for a `PointsPath` (slots allocated now;
    /// bone node indices resolved after the full artboard node tree is built).
    pub(super) fn extract_skin(
        &mut self,
        geom_idx: usize,
        points_obj: &'a Object,
        vertices: &[&'a Object],
    ) -> Option<PendingSkin<'a>> {
        let skin_obj = self
            .children_of(points_obj)
            .find(|k| k.type_key == types::SKIN)?;
        let mut vertex_weights = Vec::with_capacity(vertices.len());
        for v in vertices {
            let weights: Vec<(u32, usize)> = self
                .children_of(v)
                .filter(|w| w.type_key == types::VERTEX_WEIGHT)
                .filter_map(|w| {
                    let bone_id = w.reference(props::BONE_ID)?;
                    let slot = self.slots.float(w, props::WEIGHT);
                    Some((bone_id, slot))
                })
                .collect();
            vertex_weights.push(weights);
        }
        Some(PendingSkin {
            geom_idx,
            skin_obj,
            vertex_weights,
        })
    }

    /// Resolves every recorded `Skin` against the completed artboard node table, attaches
    /// `SkinDef`s to `GeomDef::Points`, and records ancestor/weight float slots on `PathDef::inputs`
    /// (and downstream stroke effects) so `PathCache` updates deformed paths dynamically.
    pub(crate) fn resolve_skins(&mut self) -> bool {
        let raw_skins = std::mem::take(&mut self.raw_skins);
        if raw_skins.is_empty() {
            return false;
        }
        let mut parent = vec![None; self.nodes.len()];
        for (pi, n) in self.nodes.iter().enumerate() {
            for &ci in &n.children {
                parent[ci] = Some(pi);
            }
        }

        let mut has_skins = false;
        for raw in raw_skins {
            let Some(&shape_node) = self.node_ids.get(&raw.owner_obj_id) else {
                continue;
            };
            let s_bind = read_bind_mat(raw.skin_obj);
            let mut bones = Vec::new();
            let mut bone_map: HashMap<u32, usize> = HashMap::new();
            for sb in self.children_of(raw.skin_obj) {
                if sb.type_key != types::SKIN_BONE {
                    continue;
                }
                if bones.len() >= MAX_BONES_PER_SKIN {
                    break;
                }
                let Some(bone_id) = sb.reference(props::BONE_ID) else {
                    continue;
                };
                if bone_map.contains_key(&bone_id) {
                    continue;
                }
                let Some(&bone_node) = self.node_ids.get(&bone_id) else {
                    continue;
                };
                if !matches!(self.nodes[bone_node].kind, NodeKind::Bone { .. }) {
                    continue;
                }
                let b_bind = read_bind_mat(sb);
                let inv_bind_shape = invert_mat2d_f64(b_bind).map(|inv| mul_mat2d_f64(inv, s_bind));
                bone_map.insert(bone_id, bones.len());
                bones.push(SkinBoneDef {
                    bone_node,
                    inv_bind_shape,
                });
            }
            if bones.is_empty() {
                continue;
            }
            has_skins = true;

            let mut extra_inputs = Vec::new();
            let mut seen_nodes = vec![false; self.nodes.len()];
            push_ancestor_transform_slots(
                shape_node,
                &self.nodes,
                &parent,
                &mut seen_nodes,
                &mut extra_inputs,
            );
            for sb in &bones {
                push_ancestor_transform_slots(
                    sb.bone_node,
                    &self.nodes,
                    &parent,
                    &mut seen_nodes,
                    &mut extra_inputs,
                );
            }

            let skin_def = SkinDef { shape_node, bones };
            match raw.target {
                SkinTarget::PointsPath { path_idx, geom_idx } => {
                    if let PathSource::Geometry(geoms) = &mut self.paths[path_idx].source
                        && let Some(GeomDef::Points { vertices, skin, .. }) =
                            geoms.get_mut(geom_idx)
                    {
                        for (v, raw_vw) in vertices.iter_mut().zip(raw.vertex_weights) {
                            for (bone_id, slot) in raw_vw {
                                if let Some(&bone_idx) = bone_map.get(&bone_id) {
                                    v.weights.push((bone_idx, slot));
                                    extra_inputs.push(slot);
                                }
                            }
                        }
                        *skin = Some(skin_def);
                    }
                    self.paths[path_idx].uses_skin = true;
                    let inputs = &mut self.paths[path_idx].inputs;
                    inputs.extend(extra_inputs);
                    inputs.sort_unstable();
                    inputs.dedup();
                }
                SkinTarget::NodeMesh { node_idx } => {
                    let mesh = match &mut self.nodes[node_idx].kind {
                        NodeKind::Image { mesh, .. } => mesh.as_mut(),
                        NodeKind::Shape(s) => s.mesh.as_mut(),
                        _ => None,
                    };
                    if let Some(m) = mesh {
                        for (v, raw_vw) in m.vertices.iter_mut().zip(raw.vertex_weights) {
                            for (bone_id, slot) in raw_vw {
                                if let Some(&bone_idx) = bone_map.get(&bone_id) {
                                    v.weights.push((bone_idx, slot));
                                }
                            }
                        }
                        m.skin = Some(skin_def);
                    }
                }
            }
        }

        if has_skins {
            for i in 0..self.paths.len() {
                if let PathSource::Effect { base, .. } = self.paths[i].source {
                    let base_skin = self.paths[base].uses_skin;
                    let base_inputs = self.paths[base].inputs.clone();
                    let path_def = &mut self.paths[i];
                    path_def.uses_skin = base_skin;
                    path_def.inputs.extend(base_inputs);
                    path_def.inputs.sort_unstable();
                    path_def.inputs.dedup();
                }
            }
        }
        has_skins
    }
}
