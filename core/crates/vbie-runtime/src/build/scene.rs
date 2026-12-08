//! Artboard tree: Artboard → Group/Shape children in file order.

use std::collections::HashMap;

use vbie_draw::{BlendMode, FillRule};
use vbie_format::Object;
use vbie_schema::{props, types};

use super::slots::Slots;
use crate::model::paint::{PaintDef, PaintKind, PaintSource};
use crate::model::path::{GeomDef, PathDef, PathSource};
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
        let mut geoms = Vec::new();
        for c in self.children_of(o) {
            if c.type_key == types::RECT {
                geoms.push(GeomDef::Rect {
                    w: self.slots.float(c, props::WIDTH),
                    h: self.slots.float(c, props::HEIGHT),
                    r: self.slots.float(c, props::CORNER_RADIUS),
                });
            }
        }
        let path = self.paths.len();
        let has_geometry = !geoms.is_empty();
        self.paths.push(PathDef {
            id: path as u32 + 1, // at most MAX_OBJECTS paths
            source: PathSource::Geometry(geoms),
        });
        let mut paints = Vec::new();
        for c in self.children_of(o).filter(|c| c.type_key == types::FILL) {
            let rule = u8::try_from(c.uint(props::FILL_RULE))
                .ok()
                .and_then(FillRule::from_u8)
                .unwrap_or(FillRule::NonZero);
            let source = self.paint_source(c);
            paints.push(PaintDef {
                kind: PaintKind::Fill(rule),
                source,
            });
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

    /// The last paint child of a Fill wins.
    fn paint_source(&mut self, paint: &Object) -> PaintSource {
        match self
            .children_of(paint)
            .filter(|c| c.type_key == types::SOLID_COLOR)
            .last()
        {
            Some(c) => PaintSource::Solid(self.slots.color(c, props::COLOR)),
            None => PaintSource::None,
        }
    }
}
