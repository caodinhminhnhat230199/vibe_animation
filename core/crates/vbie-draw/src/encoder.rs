use crate::{Mat2D, Path};

pub(crate) const OP_DEFINE_PATH: u8 = 0x01;
pub(crate) const OP_SAVE: u8 = 0x02;
pub(crate) const OP_RESTORE: u8 = 0x03;
pub(crate) const OP_TRANSFORM: u8 = 0x04;
pub(crate) const OP_FILL_SOLID: u8 = 0x05;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillRule {
    NonZero = 0,
    EvenOdd = 1,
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
        self.buf.push(OP_DEFINE_PATH);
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
}
