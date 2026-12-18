use crate::encoder::{
    MAX_EFFECTS_PER_NODE, MAX_MESH_TRIANGLES, MAX_MESH_VERTICES, OP_CLIP_PATH, OP_DEFINE_IMAGE,
    OP_DEFINE_PATH, OP_EFFECT_BEGIN, OP_EFFECT_STACK_BEGIN, OP_FILL_LINEAR, OP_FILL_RADIAL,
    OP_FILL_SOLID, OP_FREE_PATH, OP_IMAGE, OP_LAYER_BEGIN, OP_LAYER_END, OP_MASK_BEGIN,
    OP_MASK_CONTENT, OP_MASK_END, OP_RESTORE, OP_SAVE, OP_STROKE, OP_TRANSFORM, OP_UPDATE_PATH,
    OP_VERTICES,
};
use crate::{
    BlendMode, DrawEffect, DrawEffectItem, DrawEffectKind, DrawMaskMode, FillRule, GradientStop,
    ImageMime, Mat2D, Paint, Path, StrokeCap, StrokeJoin, StrokeStyle, Verb,
};
use thiserror::Error;

/// One vertex of `OP_VERTICES` (`0x14`, draw list v1.7).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshVertex {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub v: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    DefinePath {
        id: u32,
        path: Path,
    },
    Save,
    Restore,
    Transform(Mat2D),
    FillSolid {
        path_id: u32,
        argb: u32,
        rule: FillRule,
    },
    UpdatePath {
        id: u32,
        path: Path,
    },
    FreePath {
        id: u32,
    },
    ClipPath {
        path_id: u32,
        rule: FillRule,
        matrix: Mat2D,
    },
    FillLinear {
        path_id: u32,
        rule: FillRule,
        start: [f32; 2],
        end: [f32; 2],
        stops: Vec<GradientStop>,
    },
    FillRadial {
        path_id: u32,
        rule: FillRule,
        center: [f32; 2],
        radius: f32,
        stops: Vec<GradientStop>,
    },
    Stroke {
        path_id: u32,
        style: StrokeStyle,
        paint: Paint,
    },
    LayerBegin {
        opacity: f32,
        blend: BlendMode,
    },
    EffectBegin {
        opacity: f32,
        blend: BlendMode,
        effect: DrawEffect,
        sigma: f32,
        tint: u32,
    },
    EffectStackBegin {
        opacity: f32,
        blend: BlendMode,
        effects: Vec<DrawEffectItem>,
    },
    LayerEnd,
    DefineImage {
        id: u32,
        mime: ImageMime,
        bytes: Vec<u8>,
    },
    Image {
        id: u32,
        rect: [f32; 4],
        opacity: f32,
    },
    MaskBegin(DrawMaskMode),
    MaskContent,
    MaskEnd,
    Vertices {
        image_id: u32,
        vertices: Vec<MeshVertex>,
        indices: Vec<u16>,
        paint: Paint,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DecodeError {
    #[error("unknown opcode 0x{opcode:02x} at offset {offset}")]
    UnknownOpcode { offset: usize, opcode: u8 },
    #[error("buffer truncated at offset {offset}")]
    Truncated { offset: usize },
    #[error("unknown path verb {verb} at offset {offset}")]
    UnknownVerb { offset: usize, verb: u8 },
    #[error("unknown fill rule {rule} at offset {offset}")]
    UnknownFillRule { offset: usize, rule: u8 },
    #[error("unknown {field} {value} at offset {offset}")]
    UnknownValue {
        offset: usize,
        field: &'static str,
        value: u8,
    },
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|end| *end <= self.bytes.len())
            .ok_or(DecodeError::Truncated { offset: self.pos })?;
        let s = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, DecodeError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f32(&mut self) -> Result<f32, DecodeError> {
        let b = self.take(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn rule(&mut self) -> Result<FillRule, DecodeError> {
        let offset = self.pos;
        let rule = self.u8()?;
        FillRule::from_u8(rule).ok_or(DecodeError::UnknownFillRule { offset, rule })
    }

    /// Reads one enum byte; an unknown value reports that byte's offset.
    fn enum_u8<T>(
        &mut self,
        field: &'static str,
        from_u8: fn(u8) -> Option<T>,
    ) -> Result<T, DecodeError> {
        let offset = self.pos;
        let value = self.u8()?;
        from_u8(value).ok_or(DecodeError::UnknownValue {
            offset,
            field,
            value,
        })
    }

    fn point(&mut self) -> Result<[f32; 2], DecodeError> {
        Ok([self.f32()?, self.f32()?])
    }

    fn stops(&mut self) -> Result<Vec<GradientStop>, DecodeError> {
        let count = self.u32()? as usize;
        let byte_len = count
            .checked_mul(8)
            .ok_or(DecodeError::Truncated { offset: self.pos })?;
        // `take` bounds-checks before the Vec exists.
        let (chunks, _) = self.take(byte_len)?.as_chunks::<8>();
        Ok(chunks
            .iter()
            .map(|s| GradientStop {
                position: f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                argb: u32::from_le_bytes([s[4], s[5], s[6], s[7]]),
            })
            .collect())
    }
}

pub fn decode(bytes: &[u8]) -> Result<Vec<Command>, DecodeError> {
    let mut c = Cursor { bytes, pos: 0 };
    let mut out = Vec::new();
    while c.pos < bytes.len() {
        let offset = c.pos;
        let opcode = c.u8()?;
        out.push(match opcode {
            OP_DEFINE_PATH => {
                let (id, path) = decode_path_body(&mut c)?;
                Command::DefinePath { id, path }
            }
            OP_SAVE => Command::Save,
            OP_RESTORE => Command::Restore,
            OP_TRANSFORM => {
                let mut m = [0.0; 6];
                for v in &mut m {
                    *v = c.f32()?;
                }
                Command::Transform(Mat2D(m))
            }
            OP_FILL_SOLID => {
                let path_id = c.u32()?;
                let argb = c.u32()?;
                let rule = c.rule()?;
                Command::FillSolid {
                    path_id,
                    argb,
                    rule,
                }
            }
            OP_UPDATE_PATH => {
                let (id, path) = decode_path_body(&mut c)?;
                Command::UpdatePath { id, path }
            }
            OP_FREE_PATH => Command::FreePath { id: c.u32()? },
            OP_CLIP_PATH => {
                let path_id = c.u32()?;
                let rule = c.rule()?;
                let mut m = [0.0; 6];
                for v in &mut m {
                    *v = c.f32()?;
                }
                Command::ClipPath {
                    path_id,
                    rule,
                    matrix: Mat2D(m),
                }
            }
            OP_FILL_LINEAR => {
                let path_id = c.u32()?;
                let rule = c.rule()?;
                let (start, end) = (c.point()?, c.point()?);
                Command::FillLinear {
                    path_id,
                    rule,
                    start,
                    end,
                    stops: c.stops()?,
                }
            }
            OP_FILL_RADIAL => {
                let path_id = c.u32()?;
                let rule = c.rule()?;
                let center = c.point()?;
                let radius = c.f32()?;
                Command::FillRadial {
                    path_id,
                    rule,
                    center,
                    radius,
                    stops: c.stops()?,
                }
            }
            OP_STROKE => decode_stroke(&mut c)?,
            OP_LAYER_BEGIN => {
                let opacity = c.f32()?;
                let blend = c.enum_u8("blend", BlendMode::from_u8)?;
                Command::LayerBegin { opacity, blend }
            }
            OP_EFFECT_BEGIN => Command::EffectBegin {
                opacity: c.f32()?,
                blend: c.enum_u8("blend", BlendMode::from_u8)?,
                effect: c.enum_u8("effect", DrawEffect::from_u8)?,
                sigma: c.f32()?,
                tint: c.u32()?,
            },
            OP_EFFECT_STACK_BEGIN => {
                let opacity = c.f32()?;
                let blend = c.enum_u8("blend", BlendMode::from_u8)?;
                let count_at = c.pos;
                let count = c.u8()? as usize;
                if count == 0 || count > MAX_EFFECTS_PER_NODE {
                    return Err(DecodeError::UnknownValue {
                        offset: count_at,
                        field: "effect_count",
                        value: count as u8,
                    });
                }
                let mut effects = Vec::with_capacity(count);
                for _ in 0..count {
                    effects.push(DrawEffectItem {
                        kind: c.enum_u8("effect_kind", DrawEffectKind::from_u8)?,
                        sigma: c.f32()?,
                        offset_x: c.f32()?,
                        offset_y: c.f32()?,
                        spread: c.f32()?,
                        color: c.u32()?,
                    });
                }
                Command::EffectStackBegin {
                    opacity,
                    blend,
                    effects,
                }
            }
            OP_LAYER_END => Command::LayerEnd,
            OP_DEFINE_IMAGE => {
                let id = c.u32()?;
                let mime = c.enum_u8("mime", ImageMime::from_u8)?;
                let len = c.u32()? as usize;
                // `take` bounds-checks before the Vec exists.
                let bytes = c.take(len)?.to_vec();
                Command::DefineImage { id, mime, bytes }
            }
            OP_IMAGE => {
                let id = c.u32()?;
                let rect = [c.f32()?, c.f32()?, c.f32()?, c.f32()?];
                Command::Image {
                    id,
                    rect,
                    opacity: c.f32()?,
                }
            }
            OP_MASK_BEGIN => Command::MaskBegin(c.enum_u8("mask", DrawMaskMode::from_u8)?),
            OP_MASK_CONTENT => Command::MaskContent,
            OP_MASK_END => Command::MaskEnd,
            OP_VERTICES => decode_vertices(&mut c)?,
            opcode => return Err(DecodeError::UnknownOpcode { offset, opcode }),
        });
    }
    Ok(out)
}

fn decode_stroke(c: &mut Cursor) -> Result<Command, DecodeError> {
    let path_id = c.u32()?;
    let thickness = c.f32()?;
    let cap_offset = c.pos;
    let cap = c.u8()?;
    let cap = StrokeCap::from_u8(cap).ok_or(DecodeError::UnknownValue {
        offset: cap_offset,
        field: "cap",
        value: cap,
    })?;
    let join_offset = c.pos;
    let join = c.u8()?;
    let join = StrokeJoin::from_u8(join).ok_or(DecodeError::UnknownValue {
        offset: join_offset,
        field: "join",
        value: join,
    })?;
    let miter_limit = c.f32()?;
    let paint = decode_paint(c)?;
    Ok(Command::Stroke {
        path_id,
        style: StrokeStyle {
            thickness,
            cap,
            join,
            miter_limit,
        },
        paint,
    })
}

fn decode_vertices(c: &mut Cursor) -> Result<Command, DecodeError> {
    let image_id = c.u32()?;
    let nv_at = c.pos;
    let nv = c.u16()? as usize;
    if nv > MAX_MESH_VERTICES {
        return Err(DecodeError::UnknownValue {
            offset: nv_at,
            field: "mesh_vertex_count",
            value: 0,
        });
    }
    let vbytes = c.take(nv * 16)?;
    let (vchunks, _) = vbytes.as_chunks::<16>();
    let vertices: Vec<MeshVertex> = vchunks
        .iter()
        .map(|b| MeshVertex {
            x: f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            y: f32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            u: f32::from_le_bytes([b[8], b[9], b[10], b[11]]),
            v: f32::from_le_bytes([b[12], b[13], b[14], b[15]]),
        })
        .collect();
    let ni_at = c.pos;
    let ni = c.u32()? as usize;
    if !ni.is_multiple_of(3) || ni > MAX_MESH_TRIANGLES * 3 {
        return Err(DecodeError::UnknownValue {
            offset: ni_at,
            field: "mesh_index_count",
            value: (ni & 0xff) as u8,
        });
    }
    let ibytes_len = ni
        .checked_mul(2)
        .ok_or(DecodeError::Truncated { offset: c.pos })?;
    let idx_offset = c.pos;
    let ibytes = c.take(ibytes_len)?;
    let (ichunks, _) = ibytes.as_chunks::<2>();
    let mut indices = Vec::with_capacity(ni);
    for (k, ch) in ichunks.iter().enumerate() {
        let idx = u16::from_le_bytes([ch[0], ch[1]]);
        if idx as usize >= vertices.len() {
            return Err(DecodeError::UnknownValue {
                offset: idx_offset + k * 2,
                field: "mesh_index",
                value: (idx & 0xff) as u8,
            });
        }
        indices.push(idx);
    }
    let paint = decode_paint(c)?;
    Ok(Command::Vertices {
        image_id,
        vertices,
        indices,
        paint,
    })
}

fn decode_paint(c: &mut Cursor) -> Result<Paint, DecodeError> {
    let paint_offset = c.pos;
    Ok(match c.u8()? {
        0 => Paint::Solid(c.u32()?),
        1 => {
            let (start, end) = (c.point()?, c.point()?);
            Paint::Linear {
                start,
                end,
                stops: c.stops()?,
            }
        }
        2 => {
            let center = c.point()?;
            let radius = c.f32()?;
            Paint::Radial {
                center,
                radius,
                stops: c.stops()?,
            }
        }
        value => {
            return Err(DecodeError::UnknownValue {
                offset: paint_offset,
                field: "paint",
                value,
            });
        }
    })
}

/// DEFINE_PATH and UPDATE_PATH share this layout.
fn decode_path_body(c: &mut Cursor) -> Result<(u32, Path), DecodeError> {
    let id = c.u32()?;
    let verb_count = c.u32()? as usize;
    // `take` bounds-checks before any allocation, so a hostile count cannot OOM us.
    let verb_offset = c.pos;
    let raw = c.take(verb_count)?;
    let mut verbs = Vec::with_capacity(verb_count);
    for (i, v) in raw.iter().enumerate() {
        verbs.push(Verb::from_u8(*v).ok_or(DecodeError::UnknownVerb {
            offset: verb_offset + i,
            verb: *v,
        })?);
    }
    let point_count = c.u32()? as usize;
    let byte_len = point_count
        .checked_mul(8)
        .ok_or(DecodeError::Truncated { offset: c.pos })?;
    let raw = c.take(byte_len)?;
    let (chunks, _) = raw.as_chunks::<8>();
    let points = chunks
        .iter()
        .map(|p| {
            [
                f32::from_le_bytes([p[0], p[1], p[2], p[3]]),
                f32::from_le_bytes([p[4], p[5], p[6], p[7]]),
            ]
        })
        .collect();
    Ok((id, Path { verbs, points }))
}

#[cfg(test)]
mod tests;
