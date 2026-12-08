//! Artboard tree: Artboard → Group/Shape children in file order.

use std::collections::HashMap;

use vbie_draw::{BlendMode, FillRule, StrokeCap, StrokeJoin};
use vbie_format::{Object, Value};
use vbie_schema::{props, types};

use super::slots::Slots;
use crate::model::paint::{PaintDef, PaintKind, PaintSource, StopDef};
use crate::model::path::{GeomDef, PathDef, PathSource, VertexDef};
use crate::model::scene::{NodeDef, NodeKind, ShapeDef, TransformSlots};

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
}

impl<'a> SceneBuilder<'a> {
    fn children_of(&self, o: &Object) -> impl Iterator<Item = &'a Object> + use<'a> {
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
        if !matches!(o.type_key, types::GROUP | types::SHAPE) {
            return None;
        }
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
        let (kind, children, drawables) = if o.type_key == types::GROUP {
            let children = self.nodes_under(o, depth);
            let drawables = children.iter().map(|&c| self.nodes[c].drawables).sum();
            (NodeKind::Group, children, drawables)
        } else {
            let (shape, drawables) = self.shape(o);
            (NodeKind::Shape(shape), Vec::new(), drawables)
        };
        self.nodes.push(NodeDef {
            transform,
            children,
            drawables,
            kind,
        });
        Some(self.nodes.len() - 1)
    }

    /// The Shape and its drawable count. Its path takes the next id (Call 8)
    /// before any child does, so later effect paths come after it.
    fn shape(&mut self, o: &Object) -> (ShapeDef, u32) {
        let geoms: Vec<GeomDef> = self.children_of(o).filter_map(|c| self.geom(c)).collect();
        let path = self.paths.len();
        let has_geometry = !geoms.is_empty();
        self.paths.push(PathDef {
            id: path as u32 + 1, // at most MAX_OBJECTS paths
            source: PathSource::Geometry(geoms),
        });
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
                    path,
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
        let drawables = if has_geometry { paints.len() } else { 0 };
        let blend = u8::try_from(o.uint(props::BLEND_MODE))
            .ok()
            .and_then(BlendMode::from_u8)
            .unwrap_or(BlendMode::Normal);
        let shape = ShapeDef {
            path,
            blend,
            paints,
        };
        (shape, drawables as u32)
    }

    fn geom(&mut self, c: &Object) -> Option<GeomDef> {
        let kids: Vec<&Object> = self.children_of(c).collect();
        let s = &mut self.slots;
        Some(match c.type_key {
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
                let vertices = kids
                    .into_iter()
                    .filter(|v| v.type_key == types::VERTEX)
                    .map(|v| VertexDef {
                        cubic: v.uint(props::VERTEX_KIND) == 1,
                        x: s.float(v, props::X),
                        y: s.float(v, props::Y),
                        in_x: s.float(v, props::IN_X),
                        in_y: s.float(v, props::IN_Y),
                        out_x: s.float(v, props::OUT_X),
                        out_y: s.float(v, props::OUT_Y),
                    })
                    .collect();
                GeomDef::Points {
                    closed: matches!(c.get(props::CLOSED), Some(Value::Bool(true))),
                    vertices,
                }
            }
            _ => return None,
        })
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
