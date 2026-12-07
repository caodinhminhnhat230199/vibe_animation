use crate::encoder::{OP_DEFINE_PATH, OP_FILL_SOLID, OP_RESTORE, OP_SAVE, OP_TRANSFORM};
use crate::{FillRule, Mat2D, Path, Verb};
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
}

pub fn decode(bytes: &[u8]) -> Result<Vec<Command>, DecodeError> {
    let mut c = Cursor { bytes, pos: 0 };
    let mut out = Vec::new();
    while c.pos < bytes.len() {
        let offset = c.pos;
        let opcode = c.u8()?;
        out.push(match opcode {
            OP_DEFINE_PATH => decode_define_path(&mut c)?,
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
                let rule_offset = c.pos;
                let rule = match c.u8()? {
                    0 => FillRule::NonZero,
                    1 => FillRule::EvenOdd,
                    rule => {
                        return Err(DecodeError::UnknownFillRule {
                            offset: rule_offset,
                            rule,
                        });
                    }
                };
                Command::FillSolid {
                    path_id,
                    argb,
                    rule,
                }
            }
            opcode => return Err(DecodeError::UnknownOpcode { offset, opcode }),
        });
    }
    Ok(out)
}

fn decode_define_path(c: &mut Cursor) -> Result<Command, DecodeError> {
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
    Ok(Command::DefinePath {
        id,
        path: Path { verbs, points },
    })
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
}
