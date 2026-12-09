//! Reads a JPEG's size from its SOF segment and removes EXIF (APP1
//! `Exif\0\0`) segments: browsers and Flutter apply EXIF orientation, so no
//! platform may ever see it.

const EXIF: &[u8] = b"Exif\0\0";

/// `bytes` without APP1 Exif segments, and the `[width, height]` of the
/// first SOF. `None` when the marker sequence up to SOS (or EOI) is not
/// well formed or holds no SOF. Never panics and never produces more than
/// `bytes.len()` bytes.
pub(crate) fn strip_exif(b: &[u8]) -> Option<(Vec<u8>, [u32; 2])> {
    if b.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut out = Vec::with_capacity(b.len());
    out.extend_from_slice(&b[..2]);
    let mut size = None;
    let mut pos = 2;
    loop {
        // `start` keeps the 0xFF fill bytes that may precede a marker; they
        // go with their segment (copied or dropped).
        let start = pos;
        if *b.get(pos)? != 0xFF {
            return None;
        }
        while *b.get(pos + 1)? == 0xFF {
            pos += 1;
        }
        match b[pos + 1] {
            // SOS or EOI: the rest is entropy-coded data, copy verbatim.
            0xDA | 0xD9 => {
                out.extend_from_slice(&b[start..]);
                return Some((out, size?));
            }
            // Standalone markers (TEM, RSTn) carry no length.
            0x01 | 0xD0..=0xD7 => {
                pos += 2;
                out.extend_from_slice(&b[start..pos]);
            }
            m => {
                let len = usize::from(u16::from_be_bytes([*b.get(pos + 2)?, *b.get(pos + 3)?]));
                if len < 2 {
                    return None;
                }
                let end = pos.checked_add(2 + len)?;
                let seg = b.get(pos..end)?;
                // SOF0..SOF15 except DHT (C4), JPG (C8) and DAC (CC):
                // precision, height, width.
                if matches!(m, 0xC0..=0xCF) && !matches!(m, 0xC4 | 0xC8 | 0xCC) && size.is_none() {
                    let be = |i: usize| {
                        Some(u32::from(u16::from_be_bytes([
                            *seg.get(i)?,
                            *seg.get(i + 1)?,
                        ])))
                    };
                    size = Some([be(7)?, be(5)?]);
                }
                if !(m == 0xE1 && seg[4..].starts_with(EXIF)) {
                    out.extend_from_slice(&b[start..end]);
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
    /// SOF0 of 3 × 2.
    const SOF: &[u8] = &[0xFF, 0xC0, 0, 11, 8, 0, 2, 0, 3, 1, 1, 0x11, 0];
    /// DQT, SOF0, SOS, EOI.
    const TAIL: &[u8] = &[
        0xFF, 0xDB, 0, 4, 0, 0, 0xFF, 0xC0, 0, 11, 8, 0, 2, 0, 3, 1, 1, 0x11, 0, 0xFF, 0xDA, 0, 2,
        0x11, 0x22, 0xFF, 0xD9,
    ];

    fn ok(bytes: Vec<u8>) -> Option<(Vec<u8>, [u32; 2])> {
        Some((bytes, [3, 2]))
    }

    #[test]
    fn strips_exif_app1_only() {
        let exif: &[u8] = &[0xFF, 0xE1, 0, 10, b'E', b'x', b'i', b'f', 0, 0, 0, 0];
        let input = [&[0xFF, 0xD8][..], JFIF, exif, TAIL].concat();
        let want = [&[0xFF, 0xD8][..], JFIF, TAIL].concat();
        assert_eq!(strip_exif(&input), ok(want));
    }

    #[test]
    fn keeps_non_exif_app1() {
        let mut xmp = vec![0xFF, 0xE1, 0, 0];
        xmp.extend_from_slice(b"http://ns.adobe.com/xap/1.0/\0");
        let n = u16::try_from(xmp.len() - 2).unwrap();
        xmp[2..4].copy_from_slice(&n.to_be_bytes());
        let input = [&[0xFF, 0xD8][..], &xmp, TAIL].concat();
        assert_eq!(strip_exif(&input), ok(input));
    }

    #[test]
    fn malformed_or_without_sof_is_none() {
        let cases: [&[u8]; 11] = [
            &[0xFF, 0xD8, 0xFF],
            &[0x89, 0x50],
            &[],
            &[0xFF, 0xD8, 0xFF, 0xE1, 0x00],
            &[0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x01],
            &[0xFF, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF, 0x00],
            &[0xFF, 0xD8, 0x00, 0x00],
            &[0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0],
            // No SOF before EOI / SOS.
            &[0xFF, 0xD8, 0xFF, 0xD9],
            &[0xFF, 0xD8, 0xFF, 0xDA, 0, 2, 0xFF, 0xD9],
            // SOF too short for its size fields.
            &[0xFF, 0xD8, 0xFF, 0xC2, 0, 4, 8, 0, 0xFF, 0xD9],
        ];
        for c in cases {
            assert_eq!(strip_exif(c), None, "{c:?}");
        }
    }

    #[test]
    fn size_is_the_first_sof_and_skips_dht_jpg_dac() {
        let not_sof = |m: u8| [0xFF, m, 0, 6, 0, 0x7F, 0xFF, 0x7F];
        let late = [0xFF, 0xC2, 0, 11, 8, 0, 9, 0, 9, 1, 1, 0x11, 0];
        let input = [
            &[0xFF, 0xD8][..],
            &not_sof(0xC4),
            &not_sof(0xC8),
            &not_sof(0xCC),
            SOF,
            &late,
            &[0xFF, 0xD9],
        ]
        .concat();
        assert_eq!(strip_exif(&input), ok(input));
    }

    const EXIF_SEG: &[u8] = &[0xFF, 0xE1, 0, 8, b'E', b'x', b'i', b'f', 0, 0];

    #[test]
    fn fill_bytes_before_a_marker_still_drop_exif() {
        let filled = [&[0xFF, 0xFF][..], EXIF_SEG].concat();
        let input = [&[0xFF, 0xD8][..], JFIF, &filled, &[0xFF, 0xFF], TAIL].concat();
        let want = [&[0xFF, 0xD8][..], JFIF, &[0xFF, 0xFF], TAIL].concat();
        assert_eq!(strip_exif(&input), ok(want));
    }

    #[test]
    fn bytes_after_sos_are_copied_verbatim() {
        let scan = [&[0xFF, 0xDA, 0, 2][..], EXIF_SEG, &[0xFF, 0xD9]].concat();
        let input = [&[0xFF, 0xD8][..], SOF, &scan].concat();
        assert_eq!(strip_exif(&input), ok(input));
    }

    #[test]
    fn standalone_markers() {
        let standalone = [
            &[0xFF, 0xD8, 0xFF, 0x01, 0xFF, 0xD0, 0xFF, 0xD7][..],
            EXIF_SEG,
            TAIL,
        ]
        .concat();
        let want = [&[0xFF, 0xD8, 0xFF, 0x01, 0xFF, 0xD0, 0xFF, 0xD7][..], TAIL].concat();
        assert_eq!(strip_exif(&standalone), ok(want));
    }
}
