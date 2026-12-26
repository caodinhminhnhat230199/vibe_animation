use vbie_draw::{BlendMode, DrawEffect, DrawEffectKind, FillRule, Mat2D};
use vbie_schema::{MaskMode, TextAlign, TextWrap};

use super::artboard::ArtboardDef;
use super::layout::{LayoutContainerDef, LayoutSizingDef};
use super::paint::PaintDef;
use super::path::SkinDef;
use super::viewmodel::ComponentInstanceDef;

/// Float slots of a node's transform and opacity.
pub(crate) struct TransformSlots {
    pub x: usize,
    pub y: usize,
    pub rotation: usize,
    pub scale_x: usize,
    pub scale_y: usize,
    pub origin_x: usize,
    pub origin_y: usize,
    pub opacity: usize,
}

pub(crate) struct EffectSlots {
    pub kind: DrawEffect,
    pub radius: usize,
    pub tint: usize,
}

pub(crate) struct StackEffectSlots {
    pub kind: DrawEffectKind,
    pub blur_radius: usize,
    pub offset_x: Option<usize>,
    pub offset_y: Option<usize>,
    pub spread: Option<usize>,
    pub tint: Option<usize>,
}

pub(crate) struct NodeDef {
    /// Object id.
    pub id: u32,
    /// Parent node index in `ArtboardDef::nodes`, `None` for artboard roots.
    pub parent: Option<usize>,
    pub transform: TransformSlots,
    pub effect: Option<EffectSlots>,
    pub effect_stack: Vec<StackEffectSlots>,
    /// Child node indices, file order.
    pub children: Vec<usize>,
    /// Fills/Strokes on Shapes with geometry in this subtree (Call 10).
    pub drawables: u32,
    pub kind: NodeKind,
    /// ClipPath children, file order.
    pub clips: Vec<ClipDef>,
    pub layout_container: Option<LayoutContainerDef>,
    pub layout_sizing: Option<LayoutSizingDef>,
}

/// A ClipPath whose source Shape is in the same artboard (Call 12).
#[derive(Clone, Copy)]
pub(crate) struct ClipDef {
    /// Index into `ArtboardDef::nodes` (a Shape).
    pub source_node: usize,
    /// Index into `ArtboardDef::paths`.
    pub path: usize,
    pub rule: FillRule,
}

pub(crate) enum NodeKind {
    Group,
    Bone {
        length: usize,
    },
    Shape(ShapeDef),
    /// Float slots of width and height; `image_id` is 1-based, file-global.
    Image {
        image_id: u32,
        width: usize,
        height: usize,
        mesh: Option<MeshDef>,
    },
    Text(TextDef),
    Component(ComponentInstanceDef),
}

pub(crate) struct TextRunDef {
    pub font: Option<usize>,
    pub name: String,
    pub initial_text: String,
    pub font_size: usize,
    pub color: usize,
    /// Zero-based index inside `ArtboardDef`'s dynamic text path list.
    pub cache_slot: usize,
    /// Draw-list path id (`> ArtboardDef::paths.len()`).
    pub path_id: u32,
}

pub(crate) struct TextDef {
    /// Zero-based index across this artboard's `Text` nodes.
    pub text_idx: usize,
    pub width: usize,
    pub height: usize,
    pub align: TextAlign,
    pub wrap: TextWrap,
    pub line_height: usize,
    pub letter_spacing: usize,
    pub blend: BlendMode,
    /// `(cache_slot, path_id)` when `overflow == TextOverflow::Clip`.
    pub clip_path: Option<(usize, u32)>,
    /// `textPathId` of the file (format 1.11), resolved to `guide` once the tree is built.
    pub guide_id: Option<u32>,
    /// `(node, path)` of the shape the text follows.
    pub guide: Option<(usize, usize)>,
    pub guide_offset: usize,
    pub runs: Vec<TextRunDef>,
}

pub(crate) struct MeshVertDef {
    pub x: usize,
    pub y: usize,
    pub u: usize,
    pub v: usize,
    pub weights: Vec<(usize, usize)>,
}

pub(crate) struct MeshDef {
    pub vertices: Vec<MeshVertDef>,
    pub indices: Vec<u16>,
    pub skin: Option<SkinDef>,
}

pub(crate) struct ShapeDef {
    /// Index into `ArtboardDef::paths`.
    pub path: usize,
    /// Primary parametric `(width, height)` float slots (`Rect`, `Ellipse`, `Polygon`, `Star`).
    pub size_slots: Option<(usize, usize)>,
    pub blend: BlendMode,
    /// `Some((mode, invert))` when `MaskMode != None` (masks following sibling nodes).
    pub mask: Option<(MaskMode, bool)>,
    /// Fills in file order.
    pub paints: Vec<PaintDef>,
    /// Optional triangle mesh surface overriding path fills/strokes (format 1.7).
    pub mesh: Option<MeshDef>,
}

/// `T(x,y)·R(rotation)·S(scaleX,scaleY)·T(−originX,−originY)` (Call 11).
pub(crate) fn local_matrix(v: &[f32], t: &TransformSlots) -> Mat2D {
    let m = Mat2D::from_trs(v[t.x], v[t.y], v[t.rotation], v[t.scale_x], v[t.scale_y]);
    let (ox, oy) = (v[t.origin_x], v[t.origin_y]);
    if ox == 0.0 && oy == 0.0 {
        return m;
    }
    m * Mat2D([1.0, 0.0, 0.0, 1.0, -ox, -oy])
}

/// Artboard-space transform (fit excluded) of every node, `board.nodes` order.
pub(crate) fn world_transforms(board: &ArtboardDef, floats: &[f32]) -> Vec<Mat2D> {
    let mut out = vec![Mat2D::IDENTITY; board.nodes.len()];
    let mut stack: Vec<(usize, Mat2D)> =
        board.roots.iter().map(|&r| (r, Mat2D::IDENTITY)).collect();
    while let Some((i, parent)) = stack.pop() {
        let n = &board.nodes[i];
        out[i] = parent * local_matrix(floats, &n.transform);
        stack.extend(n.children.iter().map(|&c| (c, out[i])));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: TransformSlots = TransformSlots {
        x: 0,
        y: 1,
        rotation: 2,
        scale_x: 3,
        scale_y: 4,
        origin_x: 5,
        origin_y: 6,
        opacity: 7,
    };

    #[test]
    fn local_matrix_with_origin() {
        let m = local_matrix(&[100., 0., 0., 1., 1., 10., 0., 1.], &T);
        assert_eq!(m.0[4], 90.0);
        let r = std::f32::consts::FRAC_PI_2;
        let m = local_matrix(&[100., 0., r, 1., 1., 10., 0., 1.], &T);
        assert!((m.0[4] - 100.0).abs() < 1e-4 && (m.0[5] + 10.0).abs() < 1e-4);
        let m = local_matrix(&[3., 4., 0.7, 2., 0.5, 0., 0., 1.], &T);
        let bits = |m: Mat2D| m.0.map(f32::to_bits);
        assert_eq!(bits(m), bits(Mat2D::from_trs(3., 4., 0.7, 2., 0.5)));
    }
}
