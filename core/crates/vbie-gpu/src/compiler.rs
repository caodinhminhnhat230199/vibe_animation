use vbie_draw::{
    BlendMode, Command, DrawEffect, DrawEffectItem, DrawEffectKind, FillRule, Mat2D, Paint,
    StrokeStyle,
};

use crate::GpuError;

#[derive(Debug, Clone, PartialEq)]
pub enum GpuShaderKind {
    SolidFill,
    LinearGradient,
    RadialGradient,
    TexturedQuad,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GpuBatch {
    pub shader: GpuShaderKind,
    pub path_id: u32,
    pub vertex_count: usize,
    pub blend: BlendMode,
    pub opacity: f32,
    pub fill_rule: FillRule,
    pub is_stroke: bool,
    pub has_clip: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GpuEffectPass {
    pub target_pass: usize,
    pub effects: Vec<DrawEffectItem>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GpuPass {
    pub pass_id: usize,
    pub parent_pass: Option<usize>,
    pub batches: Vec<GpuBatch>,
    pub effect_passes: Vec<GpuEffectPass>,
    pub blend: BlendMode,
    pub opacity: f32,
    pub is_mask: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GpuPlan {
    pub passes: Vec<GpuPass>,
    pub defined_paths: usize,
    pub updated_paths: usize,
    pub freed_paths: usize,
    pub defined_images: usize,
    pub total_batches: usize,
    pub total_effect_ops: usize,
}

fn shader_for_paint(paint: &Paint) -> GpuShaderKind {
    match paint {
        Paint::Solid(_) => GpuShaderKind::SolidFill,
        Paint::Linear { .. } => GpuShaderKind::LinearGradient,
        Paint::Radial { .. } => GpuShaderKind::RadialGradient,
    }
}

#[derive(Clone, Copy)]
struct State {
    matrix: Mat2D,
    has_clip: bool,
    pass_idx: usize,
}

/// Compiles a draw list byte stream into ordered GPU passes, batches, and effect dispatches.
pub fn compile(draw_list: &[u8]) -> Result<GpuPlan, GpuError> {
    let commands = vbie_draw::decode(draw_list)?;
    let mut passes = vec![GpuPass {
        pass_id: 0,
        parent_pass: None,
        batches: Vec::new(),
        effect_passes: Vec::new(),
        blend: BlendMode::Normal,
        opacity: 1.0,
        is_mask: false,
    }];
    let mut stack = vec![State {
        matrix: Mat2D::IDENTITY,
        has_clip: false,
        pass_idx: 0,
    }];

    let mut path_vertex_counts = std::collections::BTreeMap::<u32, usize>::new();
    let mut defined_paths = 0usize;
    let mut updated_paths = 0usize;
    let mut freed_paths = 0usize;
    let mut defined_images = 0usize;
    let mut total_batches = 0usize;
    let mut total_effect_ops = 0usize;

    for cmd in commands {
        let cur = stack.last().copied().unwrap_or(State {
            matrix: Mat2D::IDENTITY,
            has_clip: false,
            pass_idx: 0,
        });
        match cmd {
            Command::DefinePath { id, path } => {
                defined_paths += 1;
                path_vertex_counts.insert(id, path.verbs.len().max(1) * 3);
            }
            Command::UpdatePath { id, path } => {
                updated_paths += 1;
                path_vertex_counts.insert(id, path.verbs.len().max(1) * 3);
            }
            Command::FreePath { id } => {
                freed_paths += 1;
                path_vertex_counts.remove(&id);
            }
            Command::DefineImage { .. } => {
                defined_images += 1;
            }
            Command::Save => {
                stack.push(cur);
            }
            Command::Restore | Command::LayerEnd => {
                if stack.len() > 1 {
                    stack.pop();
                }
            }
            Command::Transform(matrix) => {
                if let Some(top) = stack.last_mut() {
                    top.matrix = top.matrix * matrix;
                }
            }
            Command::ClipPath { .. } => {
                if let Some(top) = stack.last_mut() {
                    top.has_clip = true;
                }
            }
            Command::FillSolid { path_id, rule, .. } => {
                let vertex_count = path_vertex_counts.get(&path_id).copied().unwrap_or(0);
                if let Some(pass) = passes.get_mut(cur.pass_idx) {
                    pass.batches.push(GpuBatch {
                        shader: GpuShaderKind::SolidFill,
                        path_id,
                        vertex_count,
                        blend: BlendMode::Normal,
                        opacity: 1.0,
                        fill_rule: rule,
                        is_stroke: false,
                        has_clip: cur.has_clip,
                    });
                    total_batches += 1;
                }
            }
            Command::FillLinear { path_id, rule, .. } => {
                let vertex_count = path_vertex_counts.get(&path_id).copied().unwrap_or(0);
                if let Some(pass) = passes.get_mut(cur.pass_idx) {
                    pass.batches.push(GpuBatch {
                        shader: GpuShaderKind::LinearGradient,
                        path_id,
                        vertex_count,
                        blend: BlendMode::Normal,
                        opacity: 1.0,
                        fill_rule: rule,
                        is_stroke: false,
                        has_clip: cur.has_clip,
                    });
                    total_batches += 1;
                }
            }
            Command::FillRadial { path_id, rule, .. } => {
                let vertex_count = path_vertex_counts.get(&path_id).copied().unwrap_or(0);
                if let Some(pass) = passes.get_mut(cur.pass_idx) {
                    pass.batches.push(GpuBatch {
                        shader: GpuShaderKind::RadialGradient,
                        path_id,
                        vertex_count,
                        blend: BlendMode::Normal,
                        opacity: 1.0,
                        fill_rule: rule,
                        is_stroke: false,
                        has_clip: cur.has_clip,
                    });
                    total_batches += 1;
                }
            }
            Command::Stroke {
                path_id,
                style: StrokeStyle { .. },
                paint,
            } => {
                let vertex_count = path_vertex_counts.get(&path_id).copied().unwrap_or(0) * 2;
                if let Some(pass) = passes.get_mut(cur.pass_idx) {
                    pass.batches.push(GpuBatch {
                        shader: shader_for_paint(&paint),
                        path_id,
                        vertex_count,
                        blend: BlendMode::Normal,
                        opacity: 1.0,
                        fill_rule: FillRule::NonZero,
                        is_stroke: true,
                        has_clip: cur.has_clip,
                    });
                    total_batches += 1;
                }
            }
            Command::Image { id, opacity, .. } => {
                if let Some(pass) = passes.get_mut(cur.pass_idx) {
                    pass.batches.push(GpuBatch {
                        shader: GpuShaderKind::TexturedQuad,
                        path_id: id,
                        vertex_count: 6,
                        blend: BlendMode::Normal,
                        opacity,
                        fill_rule: FillRule::NonZero,
                        is_stroke: false,
                        has_clip: cur.has_clip,
                    });
                    total_batches += 1;
                }
            }
            Command::LayerBegin { opacity, blend } => {
                let pass_id = passes.len();
                passes.push(GpuPass {
                    pass_id,
                    parent_pass: Some(cur.pass_idx),
                    batches: Vec::new(),
                    effect_passes: Vec::new(),
                    blend,
                    opacity,
                    is_mask: false,
                });
                stack.push(State {
                    matrix: cur.matrix,
                    has_clip: cur.has_clip,
                    pass_idx: pass_id,
                });
            }
            Command::EffectBegin {
                opacity,
                blend,
                effect,
                sigma,
                tint,
            } => {
                let pass_id = passes.len();
                let kind = match effect {
                    DrawEffect::Blur => DrawEffectKind::LayerBlur,
                    DrawEffect::Glow => DrawEffectKind::OuterGlow,
                };
                let item = DrawEffectItem {
                    kind,
                    sigma,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    spread: 0.0,
                    color: tint,
                };
                total_effect_ops += 1;
                passes.push(GpuPass {
                    pass_id,
                    parent_pass: Some(cur.pass_idx),
                    batches: Vec::new(),
                    effect_passes: vec![GpuEffectPass {
                        target_pass: pass_id,
                        effects: vec![item],
                    }],
                    blend,
                    opacity,
                    is_mask: false,
                });
                stack.push(State {
                    matrix: cur.matrix,
                    has_clip: cur.has_clip,
                    pass_idx: pass_id,
                });
            }
            Command::EffectStackBegin {
                opacity,
                blend,
                effects,
            } => {
                let pass_id = passes.len();
                total_effect_ops += effects.len();
                passes.push(GpuPass {
                    pass_id,
                    parent_pass: Some(cur.pass_idx),
                    batches: Vec::new(),
                    effect_passes: vec![GpuEffectPass {
                        target_pass: pass_id,
                        effects,
                    }],
                    blend,
                    opacity,
                    is_mask: false,
                });
                stack.push(State {
                    matrix: cur.matrix,
                    has_clip: cur.has_clip,
                    pass_idx: pass_id,
                });
            }
            Command::MaskBegin { .. } => {
                let pass_id = passes.len();
                passes.push(GpuPass {
                    pass_id,
                    parent_pass: Some(cur.pass_idx),
                    batches: Vec::new(),
                    effect_passes: Vec::new(),
                    blend: BlendMode::Normal,
                    opacity: 1.0,
                    is_mask: true,
                });
                stack.push(State {
                    matrix: cur.matrix,
                    has_clip: cur.has_clip,
                    pass_idx: pass_id,
                });
            }
            Command::MaskContent => {
                if stack.len() > 1 {
                    stack.pop();
                }
                let parent_idx = stack.last().map(|s| s.pass_idx).unwrap_or(0);
                let pass_id = passes.len();
                passes.push(GpuPass {
                    pass_id,
                    parent_pass: Some(parent_idx),
                    batches: Vec::new(),
                    effect_passes: Vec::new(),
                    blend: BlendMode::Normal,
                    opacity: 1.0,
                    is_mask: false,
                });
                stack.push(State {
                    matrix: cur.matrix,
                    has_clip: true,
                    pass_idx: pass_id,
                });
            }
            Command::MaskEnd => {
                if stack.len() > 1 {
                    stack.pop();
                }
            }
            Command::Vertices {
                image_id,
                vertices,
                paint,
                ..
            } => {
                if let Some(pass) = passes.get_mut(cur.pass_idx) {
                    let shader = if image_id != 0 {
                        GpuShaderKind::TexturedQuad
                    } else {
                        shader_for_paint(&paint)
                    };
                    pass.batches.push(GpuBatch {
                        shader,
                        path_id: image_id,
                        vertex_count: vertices.len(),
                        blend: BlendMode::Normal,
                        opacity: 1.0,
                        fill_rule: FillRule::NonZero,
                        is_stroke: false,
                        has_clip: cur.has_clip,
                    });
                    total_batches += 1;
                }
            }
        }
    }

    Ok(GpuPlan {
        passes,
        defined_paths,
        updated_paths,
        freed_paths,
        defined_images,
        total_batches,
        total_effect_ops,
    })
}
