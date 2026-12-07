use crate::error::FormatError;

/// Parses `#RRGGBB` (alpha defaults to `0xff`) or `#AARRGGBB` into ARGB.
pub fn parse_color(s: &str) -> Result<u32, FormatError> {
    let bad = || FormatError::InvalidColor(s.to_owned());
    let hex = s.strip_prefix('#').ok_or_else(bad)?;
    // from_str_radix accepts a leading '+', so check the digits ourselves.
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let v = u32::from_str_radix(hex, 16).map_err(|_| bad())?;
    match hex.len() {
        6 => Ok(0xff00_0000 | v),
        8 => Ok(v),
        _ => Err(bad()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_rrggbb() {
        assert_eq!(parse_color("#3B5BDB"), Ok(0xff3b5bdb));
    }

    #[test]
    fn color_aarrggbb() {
        assert_eq!(parse_color("#803B5BDB"), Ok(0x803b5bdb));
    }

    #[test]
    fn color_invalid() {
        for s in ["blue", "#12345", "#+12345", "#GGGGGG", "3B5BDB", "#", ""] {
            assert!(
                matches!(parse_color(s), Err(FormatError::InvalidColor(_))),
                "{s}"
            );
        }
    }
}
