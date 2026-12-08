use crate::encoder::{
    OP_CLIP_PATH, OP_DEFINE_PATH, OP_FILL_LINEAR, OP_FILL_RADIAL, OP_FILL_SOLID, OP_FREE_PATH,
    OP_RESTORE, OP_SAVE, OP_STROKE, OP_TRANSFORM, OP_UPDATE_PATH,
};
use crate::{FillRule, GradientStop, Mat2D, Paint, Path, StrokeCap, StrokeJoin, StrokeStyle, Verb};
use thiserror::Error;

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
        match self.u8()? {
            0 => Ok(FillRule::NonZero),
            1 => Ok(FillRule::EvenOdd),
            rule => Err(DecodeError::UnknownFillRule { offset, rule }),
        }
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
    let paint_offset = c.pos;
    let paint = match c.u8()? {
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
    };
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
mod tests {
    use super::*;
    use crate::Encoder;

    fn sample() -> (Vec<u8>, Vec<Command>) {
        let mut path = Path::rect(100.0, 50.0);
        path.verbs.push(Verb::Cubic);
        path.points.extend([[1.5, 2.5], [3.5, 4.5], [5.5, 6.5]]);
        let m = Mat2D::from_trs(100.0, 40.0, 0.3, 1.0, 2.0);
        let mut e = Encoder::new();
        e.define_path(1, &path);
        e.save();
        e.transform(m);
        e.fill_solid(1, 0xff3b5bdb, FillRule::EvenOdd);
        e.restore();
        let sp = Path {
            verbs: vec![Verb::Move, Verb::Line],
            points: vec![[1.0, 2.0], [3.0, 4.0]],
        };
        let stops = [
            GradientStop {
                position: 0.0,
                argb: 0xffffffff,
            },
            GradientStop {
                position: 0.5,
                argb: 0xff00ff00,
            },
            GradientStop {
                position: 1.0,
                argb: 0x00000000,
            },
        ];
        let style = StrokeStyle {
            thickness: 2.0,
            cap: StrokeCap::Square,
            join: StrokeJoin::Round,
            miter_limit: 4.0,
        };
        e.update_path(1, &sp);
        e.clip_path(1, FillRule::EvenOdd, m);
        e.fill_linear(1, FillRule::NonZero, [0., 0.], [10., 0.], &stops);
        e.fill_radial(1, FillRule::EvenOdd, [5., 5.], 5.0, &stops);
        e.stroke(1, &style, &Paint::Solid(0xff000000));
        e.stroke(
            1,
            &style,
            &Paint::Linear {
                start: [0., 0.],
                end: [10., 0.],
                stops: stops.to_vec(),
            },
        );
        e.stroke(
            1,
            &style,
            &Paint::Radial {
                center: [5., 5.],
                radius: 5.0,
                stops: stops.to_vec(),
            },
        );
        e.free_path(1);
        let cmds = vec![
            Command::DefinePath { id: 1, path },
            Command::Save,
            Command::Transform(m),
            Command::FillSolid {
                path_id: 1,
                argb: 0xff3b5bdb,
                rule: FillRule::EvenOdd,
            },
            Command::Restore,
            Command::UpdatePath { id: 1, path: sp },
            Command::ClipPath {
                path_id: 1,
                rule: FillRule::EvenOdd,
                matrix: m,
            },
            Command::FillLinear {
                path_id: 1,
                rule: FillRule::NonZero,
                start: [0., 0.],
                end: [10., 0.],
                stops: stops.to_vec(),
            },
            Command::FillRadial {
                path_id: 1,
                rule: FillRule::EvenOdd,
                center: [5., 5.],
                radius: 5.0,
                stops: stops.to_vec(),
            },
            Command::Stroke {
                path_id: 1,
                style,
                paint: Paint::Solid(0xff000000),
            },
            Command::Stroke {
                path_id: 1,
                style,
                paint: Paint::Linear {
                    start: [0., 0.],
                    end: [10., 0.],
                    stops: stops.to_vec(),
                },
            },
            Command::Stroke {
                path_id: 1,
                style,
                paint: Paint::Radial {
                    center: [5., 5.],
                    radius: 5.0,
                    stops: stops.to_vec(),
                },
            },
            Command::FreePath { id: 1 },
        ];
        (e.as_bytes().to_vec(), cmds)
    }

    #[test]
    fn encode_decode_roundtrip() {
        let (bytes, cmds) = sample();
        assert_eq!(decode(&bytes).unwrap(), cmds);
    }

    #[test]
    fn decode_empty() {
        assert_eq!(decode(&[]).unwrap(), vec![]);
    }

    #[test]
    fn decode_truncated() {
        let mut e = Encoder::new();
        e.transform(Mat2D::IDENTITY);
        let bytes = e.as_bytes();
        let err = decode(&bytes[..bytes.len() - 1]).unwrap_err();
        assert!(matches!(err, DecodeError::Truncated { .. }));
    }

    #[test]
    fn decode_truncated_in_every_prefix() {
        let (bytes, _) = sample();
        for n in 1..bytes.len() {
            // Must never panic; a prefix is either valid or a typed error.
            let _ = decode(&bytes[..n]);
        }
    }

    #[test]
    fn decode_unknown_opcode() {
        assert_eq!(
            decode(&[0x7f]),
            Err(DecodeError::UnknownOpcode {
                offset: 0,
                opcode: 0x7f
            })
        );
    }

    #[test]
    fn decode_unknown_verb() {
        let bytes = [0x01, 1, 0, 0, 0, 1, 0, 0, 0, 9];
        assert_eq!(
            decode(&bytes),
            Err(DecodeError::UnknownVerb { offset: 9, verb: 9 })
        );
    }

    #[test]
    fn decode_unknown_fill_rule() {
        let bytes = [0x05, 0, 0, 0, 0, 0, 0, 0, 0, 2];
        assert_eq!(
            decode(&bytes),
            Err(DecodeError::UnknownFillRule { offset: 9, rule: 2 })
        );
    }

    #[test]
    fn decode_huge_counts_do_not_allocate_or_panic() {
        let verbs = [0x01, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
        assert!(matches!(decode(&verbs), Err(DecodeError::Truncated { .. })));
        let points = [0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
        assert!(matches!(
            decode(&points),
            Err(DecodeError::Truncated { .. })
        ));
    }

    #[test]
    fn roundtrip_v1_paths_and_paints() {
        let (bytes, cmds) = sample();
        let decoded = decode(&bytes).unwrap();
        assert_eq!(decoded.len(), 5 + 8);
        assert_eq!(decoded, cmds);
    }

    // STROKE: op, pathId(1..5), thickness(5..9), cap 9, join 10, miter(11..15), paint 15.
    fn stroke_bytes(cap: u8, join: u8, paint: u8) -> Vec<u8> {
        let mut b = vec![
            0x0B, 1, 0, 0, 0, 0, 0, 0, 0x40, cap, join, 0, 0, 0x80, 0x40, paint,
        ];
        b.extend([0, 0, 0, 0xff]);
        b
    }

    #[test]
    fn decode_rejects_unknown_values() {
        let unknown = |offset, field, value| {
            Err(DecodeError::UnknownValue {
                offset,
                field,
                value,
            })
        };
        assert_eq!(decode(&stroke_bytes(3, 0, 0)), unknown(9, "cap", 3));
        assert_eq!(decode(&stroke_bytes(0, 3, 0)), unknown(10, "join", 3));
        assert_eq!(decode(&stroke_bytes(0, 0, 3)), unknown(15, "paint", 3));
        let rule = Err(DecodeError::UnknownFillRule { offset: 5, rule: 2 });
        assert_eq!(decode(&[0x09, 0, 0, 0, 0, 2]), rule);
        assert_eq!(decode(&[0x08, 0, 0, 0, 0, 2]), rule);
    }

    #[test]
    fn unknown_value_display() {
        let e = DecodeError::UnknownValue {
            offset: 9,
            field: "cap",
            value: 3,
        };
        assert_eq!(e.to_string(), "unknown cap 3 at offset 9");
    }

    #[test]
    fn decode_huge_stop_count_is_truncated() {
        let mut b = vec![0x09, 0, 0, 0, 0, 0];
        b.extend([0u8; 16]);
        b.extend([0xff; 4]);
        assert!(matches!(decode(&b), Err(DecodeError::Truncated { .. })));
    }
}
