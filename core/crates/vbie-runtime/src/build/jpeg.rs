//! Removes EXIF (APP1 `Exif\0\0`) segments from JPEG bytes: browsers and
//! Flutter apply EXIF orientation, so no platform may ever see it.

const EXIF: &[u8] = b"Exif\0\0";

/// Copies `bytes` without APP1 Exif segments. Input that is not a well-formed
/// marker sequence up to SOS (or EOI) is returned unchanged. Never panics and
/// never produces more than `bytes.len()` bytes.
pub(crate) fn strip_exif(bytes: &[u8]) -> Vec<u8> {
    strip(bytes).unwrap_or_else(|| bytes.to_vec())
}

fn strip(b: &[u8]) -> Option<Vec<u8>> {
    if b.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut out = Vec::with_capacity(b.len());
    out.extend_from_slice(&b[..2]);
    let mut pos = 2;
    loop {
        let marker = b.get(pos..pos + 2)?;
        if marker[0] != 0xFF {
            return None;
        }
        match marker[1] {
            // SOS or EOI: the rest is entropy-coded data, copy verbatim.
            0xDA | 0xD9 => {
                out.extend_from_slice(&b[pos..]);
                return Some(out);
            }
            // Standalone markers (TEM, RSTn) carry no length.
            0x01 | 0xD0..=0xD7 => {
                out.extend_from_slice(marker);
                pos += 2;
            }
            m => {
                let len = usize::from(u16::from_be_bytes([*b.get(pos + 2)?, *b.get(pos + 3)?]));
                if len < 2 {
                    return None;
                }
                let end = pos.checked_add(2 + len)?;
                let seg = b.get(pos..end)?;
                if !(m == 0xE1 && seg[4..].starts_with(EXIF)) {
                    out.extend_from_slice(seg);
                }
                pos = end;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::strip_exif;

    const JFIF: &[u8] = &[0xFF, 0xE0, 0, 7, b'J', b'F', b'I', b'F', 0];
    const TAIL: &[u8] = &[
        0xFF, 0xDB, 0, 4, 0, 0, 0xFF, 0xDA, 0, 2, 0x11, 0x22, 0xFF, 0xD9,
    ];

    #[test]
    fn strips_exif_app1_only() {
        let exif: &[u8] = &[0xFF, 0xE1, 0, 10, b'E', b'x', b'i', b'f', 0, 0, 0, 0];
        let input = [&[0xFF, 0xD8][..], JFIF, exif, TAIL].concat();
        let want = [&[0xFF, 0xD8][..], JFIF, TAIL].concat();
        assert_eq!(strip_exif(&input), want);
    }

    #[test]
    fn keeps_non_exif_app1() {
        let mut xmp = vec![0xFF, 0xE1, 0, 0];
        xmp.extend_from_slice(b"http://ns.adobe.com/xap/1.0/\0");
        let n = u16::try_from(xmp.len() - 2).unwrap();
        xmp[2..4].copy_from_slice(&n.to_be_bytes());
        let input = [&[0xFF, 0xD8][..], &xmp, TAIL].concat();
        assert_eq!(strip_exif(&input), input);
    }

    #[test]
    fn malformed_is_unchanged() {
        let cases: [&[u8]; 8] = [
            &[0xFF, 0xD8, 0xFF],
            &[0x89, 0x50],
            &[],
            &[0xFF, 0xD8, 0xFF, 0xE1, 0x00],
            &[0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x01],
            &[0xFF, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF, 0x00],
            &[0xFF, 0xD8, 0x00, 0x00],
            &[0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0],
        ];
        for c in cases {
            assert_eq!(strip_exif(c), c);
        }
    }
}
