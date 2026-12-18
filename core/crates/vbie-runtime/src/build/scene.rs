//! Artboard tree: Artboard → Group/Shape children in file order.

use std::collections::HashMap;

use vbie_draw::{
    BlendMode, DrawEffect, DrawEffectKind, FillRule, MAX_EFFECTS_PER_NODE, MAX_MESH_TRIANGLES,
    MAX_MESH_VERTICES, StrokeCap, StrokeJoin,
};
use vbie_format::{Object, Value};
use vbie_schema::{EffectMode, MaskMode, TrimMode, props, types};

use super::skin::{PendingSkin, RawSkin, SkinTarget};
use super::slots::Slots;
use crate::model::paint::{PaintDef, PaintKind, PaintSource, StopDef};
use crate::model::path::{DashDef, GeomDef, PathDef, PathSource, TrimDef, VertexDef};
use crate::model::scene::{
    ClipDef, EffectSlots, MeshDef, MeshVertDef, NodeDef, NodeKind, ShapeDef, StackEffectSlots,
    TransformSlots,
};

/// Nodes nested deeper are dropped, so building and drawing never recurse
/// unboundedly on a hostile file.
const MAX_DEPTH: usize = 256;

/// Builds the nodes, paths and slots under one artboard.
pub(crate) struct SceneBuilder<'a> {
    pub objs: &'a [Object],
    /// Parent id → child object indices, file order.
    pub children: &'a HashMap<u32, Vec<usize>>,
    pub nodes: Vec<NodeDef>,
    pub paths: Vec<PathDef>,
    pub slots: Slots,
    /// ImageAsset object id → 1-based image id.
    pub image_ids: &'a HashMap<u32, u32>,
    /// FontAsset object id → index in `File::fonts`.
    pub font_ids: &'a HashMap<u32, usize>,
    pub text_nodes: usize,
    pub text_runs: usize,
    pub text_paths: usize,
    /// `TextRun` object id → `TextCache` slot index.
    pub text_run_slots: HashMap<u32, usize>,
    pub component_count: usize,
    pub has_layout: bool,
    /// Object id → node index.
    pub node_ids: HashMap<u32, usize>,
    /// `(owner node or None for the artboard, source object id, rule)`, file order.
    pub raw_clips: Vec<(Option<usize>, u32, FillRule)>,
    /// Unresolved `Skin` bindings on `PointsPath`s, resolved after the artboard tree is built.
    pub raw_skins: Vec<RawSkin<'a>>,
    /// `(owner_node, constraint Object)` collected in file order within this artboard.
    pub raw_constraints: Vec<(usize, &'a Object)>,
}

impl<'a> SceneBuilder<'a> {
    pub(super) fn children_of(&self, o: &Object) -> impl Iterator<Item = &'a Object> + use<'a> {
        let objs = self.objs;
        self.children
            .get(&o.id())
            .into_iter()
            .flatten()
            .map(move |&i| &objs[i])
    }

    /// Node indices of the node children of `parent`, file order.
    pub fn nodes_under(&mut self, parent: &Object, depth: usize) -> Vec<usize> {
        if depth >= MAX_DEPTH {
            return Vec::new();
        }
        self.children_of(parent)
            .filter_map(|c| self.node(c, depth + 1))
            .collect()
    }

    fn node(&mut self, o: &Object, depth: usize) -> Option<usize> {
        if !matches!(
            o.type_key,
            types::GROUP
                | types::BONE
                | types::SHAPE
                | types::IMAGE
                | types::TEXT
                | types::COMPONENT_INSTANCE
        ) {
            return None;
        }
        let image_id = match o.type_key {
            types::IMAGE => Some(*self.image_ids.get(&o.reference(props::ASSET_ID)?)?),
            _ => None,
        };
        let s = &mut self.slots;
        let transform = TransformSlots {
            x: s.float(o, props::X),
            y: s.float(o, props::Y),
            rotation: s.float(o, props::ROTATION),
            scale_x: s.float(o, props::SCALE_X),
            scale_y: s.float(o, props::SCALE_Y),
            origin_x: s.float(o, props::ORIGIN_X),
            origin_y: s.float(o, props::ORIGIN_Y),
            opacity: s.float(o, props::OPACITY),
        };
        let effect = match EffectMode::from_u32(o.uint(props::EFFECT_MODE)) {
            Some(EffectMode::Blur) => Some(DrawEffect::Blur),
            Some(EffectMode::Glow) => Some(DrawEffect::Glow),
            _ => None,
        }
        .map(|kind| EffectSlots {
            kind,
            radius: s.float(o, props::EFFECT_RADIUS),
            tint: s.color(o, props::EFFECT_COLOR),
        });
        let node_idx = self.nodes.len();
        let (kind, children, drawables) = if let Some(image_id) = image_id {
            let (mesh, mesh_skin) = self.build_mesh(o);
            if let Some(p) = mesh_skin {
                self.raw_skins.push(RawSkin {
                    target: SkinTarget::NodeMesh { node_idx },
                    owner_obj_id: o.id(),
                    skin_obj: p.skin_obj,
                    vertex_weights: p.vertex_weights,
                });
            }
            let kind = NodeKind::Image {
                image_id,
                width: self.slots.float(o, props::WIDTH),
                height: self.slots.float(o, props::HEIGHT),
                mesh,
            };
            (kind, Vec::new(), 1)
        } else if o.type_key == types::TEXT {
            let (text, drawables) = self.build_text(o);
            (NodeKind::Text(text), Vec::new(), drawables)
        } else if o.type_key == types::GROUP || o.type_key == types::BONE {
            let children = self.nodes_under(o, depth);
            let drawables = children
                .iter()
                .map(|&c| match &self.nodes[c].kind {
                    NodeKind::Shape(s) if s.mask.is_some() => 0,
                    _ => self.nodes[c].drawables,
                })
                .sum();
            let kind = if o.type_key == types::BONE {
                NodeKind::Bone {
                    length: self.slots.float(o, props::BONE_LENGTH),
                }
            } else {
                NodeKind::Group
            };
            (kind, children, drawables)
        } else if o.type_key == types::COMPONENT_INSTANCE {
            let comp = self.build_component(o)?;
            // Treat a component instance as potentially having multiple drawables so node opacity isolates cleanly.
            (NodeKind::Component(comp), Vec::new(), 2)
        } else {
            let (shape, drawables) = self.shape(o, node_idx);
            (NodeKind::Shape(shape), Vec::new(), drawables)
        };
        let effect_stack = self.build_effect_stack(o);
        let (layout_container, layout_sizing) = self.build_node_layout(o);
        self.nodes.push(NodeDef {
            id: o.id(),
            parent: None,
            transform,
            effect,
            effect_stack,
            children,
            drawables,
            kind,
            clips: Vec::new(),
            layout_container,
            layout_sizing,
        });
        let idx = self.nodes.len() - 1;
        for &c in &self.nodes[idx].children.clone() {
            self.nodes[c].parent = Some(idx);
        }
        self.node_ids.insert(o.id(), idx);
        self.add_clips(o, Some(idx));
        self.add_constraints(o, idx);
        Some(idx)
    }

    /// Records v1.6 child effect objects of `o` in file order (capped at `MAX_EFFECTS_PER_NODE`).
    fn build_effect_stack(&mut self, o: &Object) -> Vec<StackEffectSlots> {
        let kids: Vec<&'a Object> = self.children_of(o).collect();
        let mut out = Vec::new();
        for c in kids {
            if out.len() >= MAX_EFFECTS_PER_NODE {
                break;
            }
            let kind = match c.type_key {
                types::LAYER_BLUR => DrawEffectKind::LayerBlur,
                types::OUTER_GLOW => DrawEffectKind::OuterGlow,
                types::DROP_SHADOW => DrawEffectKind::DropShadow,
                types::INNER_SHADOW => DrawEffectKind::InnerShadow,
                types::BACKGROUND_BLUR => DrawEffectKind::BackgroundBlur,
                _ => continue,
            };
            if matches!(c.get(props::ENABLED), Some(Value::Bool(false))) {
                continue;
            }
            let blur_radius = self.slots.float(c, props::BLUR_RADIUS);
            let (offset_x, offset_y) = matches!(
                kind,
                DrawEffectKind::DropShadow | DrawEffectKind::InnerShadow
            )
            .then(|| {
                (
                    self.slots.float(c, props::OFFSET_X),
                    self.slots.float(c, props::OFFSET_Y),
                )
            })
            .map_or((None, None), |(x, y)| (Some(x), Some(y)));
            let spread = matches!(
                kind,
                DrawEffectKind::DropShadow
                    | DrawEffectKind::InnerShadow
                    | DrawEffectKind::OuterGlow
            )
            .then(|| self.slots.float(c, props::SPREAD));
            let tint = matches!(
                kind,
                DrawEffectKind::DropShadow
                    | DrawEffectKind::InnerShadow
                    | DrawEffectKind::OuterGlow
            )
            .then(|| self.slots.color(c, props::EFFECT_TINT));
            out.push(StackEffectSlots {
                kind,
                blur_radius,
                offset_x,
                offset_y,
                spread,
                tint,
            });
        }
        out
    }

    /// Records the ClipPath children of `o` (owner `None` = the artboard).
    pub fn add_clips(&mut self, o: &Object, owner: Option<usize>) {
        let raw: Vec<_> = self
            .children_of(o)
            .filter(|c| c.type_key == types::CLIP_PATH)
            .filter_map(|c| {
                let rule = u8::try_from(c.uint(props::FILL_RULE))
                    .ok()
                    .and_then(FillRule::from_u8)
                    .unwrap_or(FillRule::NonZero);
                Some((owner, c.reference(props::SOURCE_ID)?, rule))
            })
            .collect();
        self.raw_clips.extend(raw);
    }

    /// Attaches the recorded clips to their nodes once every Shape is known.
    /// A source that is not a Shape of this artboard is ignored. Returns the
    /// artboard-level clips.
    pub fn resolve_clips(&mut self) -> Vec<ClipDef> {
        let mut board = Vec::new();
        for (owner, src, rule) in std::mem::take(&mut self.raw_clips) {
            let Some(&source_node) = self.node_ids.get(&src) else {
                continue;
            };
            let NodeKind::Shape(s) = &self.nodes[source_node].kind else {
                continue;
            };
            let clip = ClipDef {
                source_node,
                path: s.path,
                rule,
            };
            match owner {
                Some(n) => self.nodes[n].clips.push(clip),
                None => board.push(clip),
            }
        }
        board
    }

    /// The Shape and its drawable count. Its path takes the next id (Call 8)
    /// before any child does, so later effect paths come after it.
    fn shape(&mut self, o: &Object, node_idx: usize) -> (ShapeDef, u32) {
        let mut geoms = Vec::new();
        let mut pending_skins = Vec::new();
        for c in self.children_of(o) {
            if let Some((geom, skin)) = self.geom(c, geoms.len()) {
                geoms.push(geom);
                if let Some(p) = skin {
                    pending_skins.push(p);
                }
            }
        }
        let size_slots = match geoms.first() {
            Some(GeomDef::Rect { w, h, .. })
            | Some(GeomDef::Ellipse { w, h })
            | Some(GeomDef::Polygon { w, h, .. })
            | Some(GeomDef::Star { w, h, .. }) => Some((*w, *h)),
            _ => None,
        };
        let has_geometry = !geoms.is_empty();
        let inputs = geoms.iter().flat_map(GeomDef::inputs).collect();
        let path = self.push_path(PathSource::Geometry(geoms), inputs);
        for p in pending_skins {
            self.raw_skins.push(RawSkin {
                target: SkinTarget::PointsPath {
                    path_idx: path,
                    geom_idx: p.geom_idx,
                },
                owner_obj_id: o.id(),
                skin_obj: p.skin_obj,
                vertex_weights: p.vertex_weights,
            });
        }
        let (mesh, mesh_skin) = self.build_mesh(o);
        if let Some(p) = mesh_skin {
            self.raw_skins.push(RawSkin {
                target: SkinTarget::NodeMesh { node_idx },
                owner_obj_id: o.id(),
                skin_obj: p.skin_obj,
                vertex_weights: p.vertex_weights,
            });
        }
        let mut paints = Vec::new();
        for c in self.children_of(o) {
            let kind = match c.type_key {
                types::FILL => PaintKind::Fill(
                    u8::try_from(c.uint(props::FILL_RULE))
                        .ok()
                        .and_then(FillRule::from_u8)
                        .unwrap_or(FillRule::NonZero),
                ),
                types::STROKE => PaintKind::Stroke {
                    path: self.effect_path(c, path),
                    thickness: self.slots.float(c, props::THICKNESS),
                    miter_limit: self.slots.float(c, props::MITER_LIMIT),
                    cap: u8::try_from(c.uint(props::CAP))
                        .ok()
                        .and_then(StrokeCap::from_u8)
                        .unwrap_or(StrokeCap::Butt),
                    join: u8::try_from(c.uint(props::JOIN))
                        .ok()
                        .and_then(StrokeJoin::from_u8)
                        .unwrap_or(StrokeJoin::Miter),
                },
                _ => continue,
            };
            let source = self.paint_source(c);
            paints.push(PaintDef { kind, source });
        }
        let drawables = if mesh.is_some() {
            paints
                .iter()
                .filter(|p| matches!(p.kind, PaintKind::Fill(_)))
                .count()
        } else if has_geometry {
            paints.len()
        } else {
            0
        };
        let blend = u8::try_from(o.uint(props::BLEND_MODE))
            .ok()
            .and_then(BlendMode::from_u8)
            .unwrap_or(BlendMode::Normal);
        let mask_mode = MaskMode::from_u32(o.uint(props::MASK_MODE)).unwrap_or(MaskMode::None);
        let invert = matches!(o.get(props::INVERT), Some(Value::Bool(true)));
        let mask = (mask_mode != MaskMode::None).then_some((mask_mode, invert));
        let shape = ShapeDef {
            path,
            size_slots,
            blend,
            mask,
            paints,
            mesh,
        };
        (shape, drawables as u32)
    }

    fn build_mesh(&mut self, owner: &Object) -> (Option<MeshDef>, Option<PendingSkin<'a>>) {
        let Some(mesh_obj) = self.children_of(owner).find(|k| k.type_key == types::MESH) else {
            return (None, None);
        };
        let kids: Vec<&'a Object> = self.children_of(mesh_obj).collect();
        let mut vert_objs = Vec::new();
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for k in &kids {
            if k.type_key == types::MESH_VERTEX && vertices.len() < MAX_MESH_VERTICES {
                vert_objs.push(*k);
                vertices.push(MeshVertDef {
                    x: self.slots.float(k, props::X),
                    y: self.slots.float(k, props::Y),
                    u: self.slots.float(k, props::U),
                    v: self.slots.float(k, props::V),
                    weights: Vec::new(),
                });
            }
        }
        let nv = vertices.len();
        for k in &kids {
            if k.type_key == types::MESH_TRIANGLE && indices.len() / 3 < MAX_MESH_TRIANGLES {
                let i0 = k.uint(props::I0) as usize;
                let i1 = k.uint(props::I1) as usize;
                let i2 = k.uint(props::I2) as usize;
                if i0 < nv && i1 < nv && i2 < nv {
                    indices.push(i0 as u16);
                    indices.push(i1 as u16);
                    indices.push(i2 as u16);
                }
            }
        }
        let pending = self.extract_skin(0, mesh_obj, &vert_objs);
        (
            Some(MeshDef {
                vertices,
                indices,
                skin: None,
            }),
            pending,
        )
    }

    /// Appends a path with the next id (Call 8); returns its index.
    fn push_path(&mut self, source: PathSource, inputs: Vec<usize>) -> usize {
        let index = self.paths.len();
        self.paths.push(PathDef {
            id: index as u32 + 1, // at most MAX_OBJECTS paths
            source,
            inputs,
            uses_skin: false,
        });
        index
    }

    /// The path a Stroke draws: `base`, or a new effect path when the Stroke has a
    /// TrimPath or Dash child (the first of each counts, Call 15).
    fn effect_path(&mut self, stroke: &Object, base: usize) -> usize {
        let kids: Vec<&Object> = self.children_of(stroke).collect();
        let first = |key| kids.iter().copied().find(|k| k.type_key == key);
        let (trim_obj, dash_obj) = (first(types::TRIM_PATH), first(types::DASH));
        if trim_obj.is_none() && dash_obj.is_none() {
            return base;
        }
        let dash_segments: Vec<&Object> = dash_obj
            .map(|d| {
                self.children_of(d)
                    .filter(|g| g.type_key == types::DASH_SEGMENT)
                    .collect()
            })
            .unwrap_or_default();
        let s = &mut self.slots;
        let trim = trim_obj.map(|t| TrimDef {
            start: s.float(t, props::START),
            end: s.float(t, props::END),
            offset: s.float(t, props::OFFSET),
            mode: TrimMode::from_u32(t.uint(props::MODE)).unwrap_or(TrimMode::Sequential),
        });
        let dash = dash_obj.map(|d| DashDef {
            offset: s.float(d, props::OFFSET),
            lengths: dash_segments
                .iter()
                .map(|g| s.float(g, props::LENGTH))
                .collect(),
        });
        let mut inputs = self.paths[base].inputs.clone();
        if let Some(t) = &trim {
            inputs.extend([t.start, t.end, t.offset]);
        }
        if let Some(d) = &dash {
            inputs.push(d.offset);
            inputs.extend(&d.lengths);
        }
        self.push_path(PathSource::Effect { base, trim, dash }, inputs)
    }

    fn geom(
        &mut self,
        c: &'a Object,
        geom_idx: usize,
    ) -> Option<(GeomDef, Option<PendingSkin<'a>>)> {
        let kids: Vec<&Object> = self.children_of(c).collect();
        let s = &mut self.slots;
        let mut pending = None;
        let geom = match c.type_key {
            types::RECT => GeomDef::Rect {
                w: s.float(c, props::WIDTH),
                h: s.float(c, props::HEIGHT),
                r: s.float(c, props::CORNER_RADIUS),
            },
            types::ELLIPSE => GeomDef::Ellipse {
                w: s.float(c, props::WIDTH),
                h: s.float(c, props::HEIGHT),
            },
            types::POLYGON => GeomDef::Polygon {
                w: s.float(c, props::WIDTH),
                h: s.float(c, props::HEIGHT),
                r: s.float(c, props::CORNER_RADIUS),
                points: c.uint(props::POINTS),
            },
            types::STAR => GeomDef::Star {
                w: s.float(c, props::WIDTH),
                h: s.float(c, props::HEIGHT),
                r: s.float(c, props::CORNER_RADIUS),
                inner: s.float(c, props::INNER_RADIUS),
                points: c.uint(props::POINTS),
            },
            types::POINTS_PATH => {
                let vert_objs: Vec<&Object> = kids
                    .into_iter()
                    .filter(|v| v.type_key == types::VERTEX)
                    .collect();
                let vertices = vert_objs
                    .iter()
                    .map(|v| VertexDef {
                        cubic: v.uint(props::VERTEX_KIND) == 1,
                        x: s.float(v, props::X),
                        y: s.float(v, props::Y),
                        in_x: s.float(v, props::IN_X),
                        in_y: s.float(v, props::IN_Y),
                        out_x: s.float(v, props::OUT_X),
                        out_y: s.float(v, props::OUT_Y),
                        weights: Vec::new(),
                    })
                    .collect();
                pending = self.extract_skin(geom_idx, c, &vert_objs);
                GeomDef::Points {
                    closed: matches!(c.get(props::CLOSED), Some(Value::Bool(true))),
                    vertices,
                    skin: None,
                }
            }
            _ => return None,
        };
        Some((geom, pending))
    }

    /// The last paint child (SolidColor or gradient) of a Fill or Stroke wins.
    fn paint_source(&mut self, paint: &Object) -> PaintSource {
        let Some(c) = self
            .children_of(paint)
            .filter(|c| {
                matches!(
                    c.type_key,
                    types::SOLID_COLOR | types::LINEAR_GRADIENT | types::RADIAL_GRADIENT
                )
            })
            .last()
        else {
            return PaintSource::None;
        };
        if c.type_key == types::SOLID_COLOR {
            return PaintSource::Solid(self.slots.color(c, props::COLOR));
        }
        let stops = self
            .children_of(c)
            .filter(|g| g.type_key == types::GRADIENT_STOP)
            .map(|g| StopDef {
                color: self.slots.color(g, props::COLOR),
                position: self.slots.float(g, props::POSITION),
            })
            .collect();
        let s = &mut self.slots;
        if c.type_key == types::LINEAR_GRADIENT {
            PaintSource::Linear {
                start: [s.float(c, props::START_X), s.float(c, props::START_Y)],
                end: [s.float(c, props::END_X), s.float(c, props::END_Y)],
                stops,
            }
        } else {
            PaintSource::Radial {
                center: [s.float(c, props::CENTER_X), s.float(c, props::CENTER_Y)],
                radius: s.float(c, props::RADIUS),
                stops,
            }
        }
    }
}
