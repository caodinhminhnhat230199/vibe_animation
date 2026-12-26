//! Pure-Rust text shaping, wrapping, alignment, and glyph-to-path outline conversion.

mod layout;
mod on_path;
mod outline;

pub use layout::layout_text;
pub use on_path::layout_text_on_path;

use vbie_draw::Path;
use vbie_schema::{TextAlign, TextWrap};

/// Maximum `FontAsset` objects parsed per file.
pub const MAX_FONTS: usize = 32;
/// Maximum byte size of a single embedded font binary (4 MiB).
pub const MAX_FONT_BYTES: usize = 4 * 1024 * 1024;
/// Maximum `TextRun` objects built per artboard.
pub const MAX_TEXT_RUNS: usize = 1024;
/// Maximum UTF-8 bytes accepted per `TextRun`.
pub const MAX_TEXT_BYTES: usize = 16 * 1024;
/// Maximum shaped glyphs emitted per `Text` node in one frame.
pub const MAX_GLYPHS_PER_TEXT: usize = 4096;
/// Maximum outline verbs emitted per `Text` node across all runs.
pub const MAX_OUTLINE_VERBS: usize = 65_536;

/// Validated, owned OpenType/TrueType font bytes plus normalized vertical metrics.
#[derive(Debug, Clone)]
pub struct FontData {
    bytes: Vec<u8>,
    units_per_em: f32,
    ascender: f32,
    descender: f32,
}

impl FontData {
    /// Parses font bytes, returning `None` for empty, corrupt, or oversized data.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || bytes.len() > MAX_FONT_BYTES {
            return None;
        }
        let face = ttf_parser::Face::parse(bytes, 0).ok()?;
        let upem = face.units_per_em();
        if upem == 0 {
            return None;
        }
        let upem_f = f32::from(upem);
        let raw_asc = f32::from(face.ascender());
        let ascender = if raw_asc > 0.0 { raw_asc } else { upem_f * 0.8 };
        let descender = f32::from(face.descender());
        Some(Self {
            bytes: bytes.to_vec(),
            units_per_em: upem_f,
            ascender,
            descender,
        })
    }

    /// Raw font bytes for creating a shaping `rustybuzz::Face` on demand.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn units_per_em(&self) -> f32 {
        self.units_per_em
    }

    pub fn ascender(&self) -> f32 {
        self.ascender
    }

    pub fn descender(&self) -> f32 {
        self.descender
    }
}

/// One styled inline span within a [`TextLayoutSpec`].
pub struct RunSpec<'a> {
    pub text: &'a str,
    pub font: Option<&'a FontData>,
    pub font_size: f32,
}

/// Layout and shaping parameters for one `Text` node.
pub struct TextLayoutSpec<'a> {
    pub width: f32,
    pub height: f32,
    pub align: TextAlign,
    pub wrap: TextWrap,
    pub line_height: f32,
    pub letter_spacing: f32,
    pub runs: &'a [RunSpec<'a>],
}

/// Combined glyph outline paths (one per input run) and natural content dimensions.
#[derive(Debug, Clone, Default)]
pub struct TextLayoutOutput {
    pub run_paths: Vec<Path>,
    pub content_width: f32,
    pub content_height: f32,
}

pub(crate) fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}
