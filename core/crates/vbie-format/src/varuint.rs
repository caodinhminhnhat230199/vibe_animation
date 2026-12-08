//! Unsigned LEB128 of a u32: at most 5 bytes, canonical only.

use crate::error::FormatError;

pub(crate) fn read_varuint(bytes: &[u8], pos: &mut usize) -> Result<u32, FormatError> {
    let start = *pos;
    if start >= bytes.len() {
        return Err(FormatError::Truncated { offset: start });
    }
    let bad = FormatError::BadVarint { offset: start };
    let mut value: u32 = 0;
    for i in 0..5 {
        let Some(&b) = bytes.get(start + i) else {
            return Err(bad);
        };
        if i == 4 && b > 0x0f {
            return Err(bad);
        }
        if i > 0 && b == 0 {
            return Err(bad);
        }
        value |= u32::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            *pos = start + i + 1;
            return Ok(value);
        }
    }
    Err(bad)
}

pub(crate) fn write_varuint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push((v & 0x7f) as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

#[cfg(test)]
mod tests {
    use super::*;

    const VECTORS: [(u32, &[u8]); 6] = [
        (0, &[0x00]),
        (127, &[0x7f]),
        (128, &[0x80, 0x01]),
        (300, &[0xac, 0x02]),
        (16384, &[0x80, 0x80, 0x01]),
        (u32::MAX, &[0xff, 0xff, 0xff, 0xff, 0x0f]),
    ];

    #[test]
    fn varuint_vectors() {
        for (v, enc) in VECTORS {
            let mut out = Vec::new();
            write_varuint(&mut out, v);
            assert_eq!(out, enc);
            let mut pos = 0;
            assert_eq!(read_varuint(enc, &mut pos), Ok(v));
            assert_eq!(pos, enc.len());
        }
    }

    #[test]
    fn varuint_rejects() {
        let cases: [&[u8]; 4] = [
            &[0x80],
            &[0x80, 0x00],
            &[0xff, 0xff, 0xff, 0xff, 0x10],
            &[0xff; 6],
        ];
        for c in cases {
            let mut pos = 0;
            assert_eq!(
                read_varuint(c, &mut pos),
                Err(FormatError::BadVarint { offset: 0 }),
                "{c:?}"
            );
        }
        let mut pos = 0;
        assert_eq!(
            read_varuint(&[], &mut pos),
            Err(FormatError::Truncated { offset: 0 })
        );
    }
}
