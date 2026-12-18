use crate::{BlendMode, GradientStop, ImageMime, Mat2D, Paint, Path, StrokeStyle};

pub(crate) const OP_DEFINE_PATH: u8 = 0x01;
pub(crate) const OP_SAVE: u8 = 0x02;
pub(crate) const OP_RESTORE: u8 = 0x03;
pub(crate) const OP_TRANSFORM: u8 = 0x04;
pub(crate) const OP_FILL_SOLID: u8 = 0x05;
pub(crate) const OP_UPDATE_PATH: u8 = 0x06;
pub(crate) const OP_FREE_PATH: u8 = 0x07;
pub(crate) const OP_CLIP_PATH: u8 = 0x08;
pub(crate) const OP_FILL_LINEAR: u8 = 0x09;
pub(crate) const OP_FILL_RADIAL: u8 = 0x0A;
pub(crate) const OP_STROKE: u8 = 0x0B;
pub(crate) const OP_LAYER_BEGIN: u8 = 0x0C;
pub(crate) const OP_LAYER_END: u8 = 0x0D;
pub(crate) const OP_DEFINE_IMAGE: u8 = 0x0E;
pub(crate) const OP_IMAGE: u8 = 0x0F;
pub(crate) const OP_MASK_BEGIN: u8 = 0x10;
pub(crate) const OP_MASK_CONTENT: u8 = 0x11;
pub(crate) const OP_MASK_END: u8 = 0x12;
pub(crate) const OP_EFFECT_BEGIN: u8 = 0x13;
pub(crate) const OP_VERTICES: u8 = 0x14;
pub(crate) const OP_EFFECT_STACK_BEGIN: u8 = 0x15;

/// Hostile-input caps shared across emitter, decoder, and renderers (ADR-0012 / ADR-0015).
pub const MAX_EFFECTS_PER_NODE: usize = 8;
pub const MAX_BLUR_RADIUS: f32 = 64.0;
pub const MAX_EFFECT_OFFSET: f32 = 512.0;
pub const MAX_EFFECT_SPREAD: f32 = 64.0;
pub const MAX_MESH_VERTICES: usize = 4096;
pub const MAX_MESH_TRIANGLES: usize = 8192;

/// Ordered stack effect kind byte encoded in `OP_EFFECT_STACK_BEGIN` (draw list v1.6).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawEffectKind {
    LayerBlur = 1,
    OuterGlow = 2,
    DropShadow = 3,
    InnerShadow = 4,
    BackgroundBlur = 5,
}

impl DrawEffectKind {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::LayerBlur),
            2 => Some(Self::OuterGlow),
            3 => Some(Self::DropShadow),
            4 => Some(Self::InnerShadow),
            5 => Some(Self::BackgroundBlur),
            _ => None,
        }
    }
}

/// One entry in `OP_EFFECT_STACK_BEGIN` (draw list v1.6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawEffectItem {
    pub kind: DrawEffectKind,
    pub sigma: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub spread: f32,
    pub color: u32,
}

/// Isolated layer effect byte encoded in `OP_EFFECT_BEGIN` (draw list v1.2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawEffect {
    Blur = 1,
    Glow = 2,
}

impl DrawEffect {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Blur),
            2 => Some(Self::Glow),
            _ => None,
        }
    }
}

/// Mask mode byte encoded in `OP_MASK_BEGIN` (draw list v1.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawMaskMode {
    Alpha = 0,
    Luminance = 1,
    AlphaInverted = 2,
    LuminanceInverted = 3,
}

impl DrawMaskMode {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Alpha),
            1 => Some(Self::Luminance),
            2 => Some(Self::AlphaInverted),
            3 => Some(Self::LuminanceInverted),
            _ => None,
        }
    }
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillRule {
    NonZero = 0,
    EvenOdd = 1,
}

impl FillRule {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::NonZero),
            1 => Some(Self::EvenOdd),
            _ => None,
        }
    }
}

/// Appends draw-list commands to a reusable little-endian byte buffer.
#[derive(Debug, Default)]
pub struct Encoder {
    buf: Vec<u8>,
}

impl Encoder {
    pub fn new() -> Encoder {
        Encoder::default()
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn define_path(&mut self, id: u32, path: &Path) {
        self.path_body(OP_DEFINE_PATH, id, path);
    }

    pub fn update_path(&mut self, id: u32, path: &Path) {
        self.path_body(OP_UPDATE_PATH, id, path);
    }

    pub fn free_path(&mut self, id: u32) {
        self.buf.push(OP_FREE_PATH);
        self.u32(id);
    }

    pub fn clip_path(&mut self, path_id: u32, rule: FillRule, m: Mat2D) {
        self.buf.push(OP_CLIP_PATH);
        self.u32(path_id);
        self.buf.push(rule as u8);
        for v in m.0 {
            self.f32(v);
        }
    }

    pub fn fill_linear(
        &mut self,
        path_id: u32,
        rule: FillRule,
        start: [f32; 2],
        end: [f32; 2],
        stops: &[GradientStop],
    ) {
        self.buf.push(OP_FILL_LINEAR);
        self.u32(path_id);
        self.buf.push(rule as u8);
        self.linear_body(start, end, stops);
    }

    pub fn fill_radial(
        &mut self,
        path_id: u32,
        rule: FillRule,
        center: [f32; 2],
        radius: f32,
        stops: &[GradientStop],
    ) {
        self.buf.push(OP_FILL_RADIAL);
        self.u32(path_id);
        self.buf.push(rule as u8);
        self.radial_body(center, radius, stops);
    }

    pub fn stroke(&mut self, path_id: u32, style: &StrokeStyle, paint: &Paint) {
        self.buf.push(OP_STROKE);
        self.u32(path_id);
        self.f32(style.thickness);
        self.buf.push(style.cap as u8);
        self.buf.push(style.join as u8);
        self.f32(style.miter_limit);
        self.paint(paint);
    }

    pub fn vertices(
        &mut self,
        image_id: u32,
        vertices: &[crate::MeshVertex],
        indices: &[u16],
        paint: &Paint,
    ) {
        let nv = vertices.len().min(MAX_MESH_VERTICES);
        let max_idx = MAX_MESH_TRIANGLES * 3;
        let tri_end = (indices.len().min(max_idx) / 3) * 3;
        self.buf.push(OP_VERTICES);
        self.u32(image_id);
        self.u16(nv as u16);
        for v in &vertices[..nv] {
            self.f32(v.x);
            self.f32(v.y);
            self.f32(v.u);
            self.f32(v.v);
        }
        self.u32(tri_end as u32);
        for &idx in &indices[..tri_end] {
            self.u16(idx);
        }
        self.paint(paint);
    }

    fn paint(&mut self, paint: &Paint) {
        match paint {
            Paint::Solid(argb) => {
                self.buf.push(0);
                self.u32(*argb);
            }
            Paint::Linear { start, end, stops } => {
                self.buf.push(1);
                self.linear_body(*start, *end, stops);
            }
            Paint::Radial {
                center,
                radius,
                stops,
            } => {
                self.buf.push(2);
                self.radial_body(*center, *radius, stops);
            }
        }
    }

    pub fn layer_begin(&mut self, opacity: f32, blend: BlendMode) {
        self.buf.push(OP_LAYER_BEGIN);
        self.f32(opacity);
        self.buf.push(blend as u8);
    }

    pub fn effect_begin(
        &mut self,
        opacity: f32,
        blend: BlendMode,
        effect: DrawEffect,
        sigma: f32,
        tint: u32,
    ) {
        self.buf.push(OP_EFFECT_BEGIN);
        self.f32(opacity);
        self.buf.extend_from_slice(&[blend as u8, effect as u8]);
        self.f32(sigma);
        self.u32(tint);
    }

    pub fn effect_stack_begin(
        &mut self,
        opacity: f32,
        blend: BlendMode,
        effects: &[DrawEffectItem],
    ) {
        let count = effects.len().min(MAX_EFFECTS_PER_NODE);
        if count == 0 {
            self.layer_begin(opacity, blend);
            return;
        }
        self.buf.push(OP_EFFECT_STACK_BEGIN);
        self.f32(opacity);
        self.buf.push(blend as u8);
        self.buf.push(count as u8);
        for item in &effects[..count] {
            self.buf.push(item.kind as u8);
            self.f32(item.sigma);
            self.f32(item.offset_x);
            self.f32(item.offset_y);
            self.f32(item.spread);
            self.u32(item.color);
        }
    }

    pub fn layer_end(&mut self) {
        self.buf.push(OP_LAYER_END);
    }

    pub fn define_image(&mut self, id: u32, mime: ImageMime, bytes: &[u8]) {
        self.buf.push(OP_DEFINE_IMAGE);
        self.u32(id);
        self.buf.push(mime as u8);
        self.u32(bytes.len() as u32);
        self.buf.extend_from_slice(bytes);
    }

    pub fn image(&mut self, id: u32, rect: [f32; 4], opacity: f32) {
        self.buf.push(OP_IMAGE);
        self.u32(id);
        for v in rect {
            self.f32(v);
        }
        self.f32(opacity);
    }

    pub fn mask_begin(&mut self, mode: DrawMaskMode) {
        self.buf.push(OP_MASK_BEGIN);
        self.buf.push(mode as u8);
    }

    pub fn mask_content(&mut self) {
        self.buf.push(OP_MASK_CONTENT);
    }

    pub fn mask_end(&mut self) {
        self.buf.push(OP_MASK_END);
    }

    fn linear_body(&mut self, start: [f32; 2], end: [f32; 2], stops: &[GradientStop]) {
        for v in [start[0], start[1], end[0], end[1]] {
            self.f32(v);
        }
        self.stops(stops);
    }

    fn radial_body(&mut self, center: [f32; 2], radius: f32, stops: &[GradientStop]) {
        for v in [center[0], center[1], radius] {
            self.f32(v);
        }
        self.stops(stops);
    }

    fn stops(&mut self, stops: &[GradientStop]) {
        self.u32(stops.len() as u32);
        for s in stops {
            self.f32(s.position);
            self.u32(s.argb);
        }
    }

    /// DEFINE_PATH and UPDATE_PATH share this layout.
    fn path_body(&mut self, op: u8, id: u32, path: &Path) {
        self.buf.push(op);
        self.u32(id);
        self.u32(path.verbs.len() as u32);
        self.buf.extend(path.verbs.iter().map(|v| *v as u8));
        self.u32(path.points.len() as u32);
        for [x, y] in &path.points {
            self.f32(*x);
            self.f32(*y);
        }
    }

    pub fn save(&mut self) {
        self.buf.push(OP_SAVE);
    }

    pub fn restore(&mut self) {
        self.buf.push(OP_RESTORE);
    }

    pub fn transform(&mut self, m: Mat2D) {
        self.buf.push(OP_TRANSFORM);
        for v in m.0 {
            self.f32(v);
        }
    }

    pub fn fill_solid(&mut self, path_id: u32, argb: u32, rule: FillRule) {
        self.buf.push(OP_FILL_SOLID);
        self.u32(path_id);
        self.u32(argb);
        self.buf.push(rule as u8);
    }

    fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{StrokeCap, StrokeJoin, Verb};

    #[test]
    fn encode_bytes_exact() {
        let mut e = Encoder::new();
        e.save();
        e.fill_solid(7, 0xff3b5bdb, FillRule::NonZero);
        assert_eq!(
            e.as_bytes(),
            [0x02, 0x05, 7, 0, 0, 0, 0xdb, 0x5b, 0x3b, 0xff, 0x00]
        );
    }

    #[test]
    fn clear_empties_buffer() {
        let mut e = Encoder::new();
        e.restore();
        e.clear();
        assert!(e.as_bytes().is_empty());
    }

    fn stop(position: f32, argb: u32) -> GradientStop {
        GradientStop { position, argb }
    }

    fn f(vals: &[f32]) -> Vec<u8> {
        vals.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    #[test]
    fn encode_update_path_bytes() {
        let mut e = Encoder::new();
        e.update_path(
            2,
            &Path {
                verbs: vec![Verb::Move],
                points: vec![[1.0, 2.0]],
            },
        );
        assert_eq!(
            e.as_bytes(),
            [
                0x06, 2, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0x80, 0x3f, 0, 0, 0, 0x40
            ]
        );
    }

    #[test]
    fn encode_free_path_bytes() {
        let mut e = Encoder::new();
        e.free_path(9);
        assert_eq!(e.as_bytes(), [0x07, 9, 0, 0, 0]);
    }

    #[test]
    fn encode_clip_path_bytes() {
        let mut e = Encoder::new();
        e.clip_path(3, FillRule::EvenOdd, Mat2D::IDENTITY);
        let mut want = vec![0x08, 3, 0, 0, 0, 1];
        want.extend(f(&[1., 0., 0., 1., 0., 0.]));
        assert_eq!(e.as_bytes(), want);
    }

    #[test]
    fn encode_fill_linear_bytes() {
        let mut e = Encoder::new();
        e.fill_linear(
            1,
            FillRule::NonZero,
            [0., 0.],
            [10., 0.],
            &[stop(0., 0xffff0000), stop(1., 0x800000ff)],
        );
        assert_eq!(
            e.as_bytes(),
            [
                0x09, 1, 0, 0, 0, 0, // op, pathId, rule
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x20, 0x41, 0, 0, 0, 0, // x0 y0 x1 y1
                2, 0, 0, 0, // stopCount
                0, 0, 0, 0, 0, 0, 0xff, 0xff, // stop 0
                0, 0, 0x80, 0x3f, 0xff, 0, 0, 0x80, // stop 1
            ]
        );
    }

    #[test]
    fn encode_stroke_solid_bytes() {
        let mut e = Encoder::new();
        let style = StrokeStyle {
            thickness: 2.,
            cap: StrokeCap::Round,
            join: StrokeJoin::Bevel,
            miter_limit: 4.,
        };
        e.stroke(1, &style, &Paint::Solid(0xff000000));
        assert_eq!(
            e.as_bytes(),
            [
                0x0B, 1, 0, 0, 0, 0, 0, 0, 0x40, 1, 2, 0, 0, 0x80, 0x40, 0, 0, 0, 0, 0xff
            ]
        );
    }

    #[test]
    fn encode_layer_bytes() {
        let mut e = Encoder::new();
        e.layer_begin(0.5, BlendMode::Multiply);
        e.layer_end();
        assert_eq!(e.as_bytes(), [0x0C, 0, 0, 0, 0x3f, 1, 0x0D]);
    }

    #[test]
    fn encode_image_bytes() {
        let mut e = Encoder::new();
        e.define_image(1, ImageMime::Png, &[0x89, 0x50]);
        assert_eq!(e.as_bytes(), [0x0E, 1, 0, 0, 0, 0, 2, 0, 0, 0, 0x89, 0x50]);
        e.clear();
        e.image(1, [-5., -5., 10., 10.], 0.75);
        assert_eq!(
            e.as_bytes(),
            [
                0x0F, 1, 0, 0, 0, 0, 0, 0xa0, 0xc0, 0, 0, 0xa0, 0xc0, 0, 0, 0x20, 0x41, 0, 0, 0x20,
                0x41, 0, 0, 0x40, 0x3f
            ]
        );
    }

    #[test]
    fn encode_vertices_bytes_roundtrip() {
        let mut e = Encoder::new();
        let verts = [
            crate::MeshVertex {
                x: 0.0,
                y: 0.0,
                u: 0.0,
                v: 0.0,
            },
            crate::MeshVertex {
                x: 10.0,
                y: 0.0,
                u: 1.0,
                v: 0.0,
            },
            crate::MeshVertex {
                x: 0.0,
                y: 10.0,
                u: 0.0,
                v: 1.0,
            },
        ];
        e.vertices(0, &verts, &[0, 1, 2], &Paint::Solid(0xffff0000));
        assert_eq!(e.as_bytes()[0], OP_VERTICES);
        let decoded = crate::decode(e.as_bytes()).unwrap();
        assert_eq!(
            decoded,
            vec![crate::Command::Vertices {
                image_id: 0,
                vertices: verts.to_vec(),
                indices: vec![0, 1, 2],
                paint: Paint::Solid(0xffff0000),
            }]
        );
    }
}
