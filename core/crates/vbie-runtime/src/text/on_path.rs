//! Text along a path: glyphs stand on the path's first contour and turn with it.

use vbie_draw::Path;
use vbie_schema::TextAlign;

use super::layout::layout;
use super::{TextLayoutOutput, TextLayoutSpec, layout_text};
use crate::geom::{PathScratch, measure_into, sample_measured};

/// A measured path that text follows.
pub(super) struct Guide {
    scratch: PathScratch,
    length: f32,
    closed: bool,
    /// Distance the text is moved along the path.
    shift: f32,
}

/// Where one glyph cluster stands: its middle on the baseline, and the direction of reading.
pub(super) struct Place {
    at: [f32; 2],
    dir: [f32; 2],
}

impl Guide {
    fn new(path: &Path, offset: f32) -> Option<Self> {
        let mut scratch = PathScratch::default();
        measure_into(path, &mut scratch);
        let contour = scratch.contours().first()?;
        let (length, closed) = (contour.length(), contour.closed());
        let shift = if offset.is_finite() {
            offset * length
        } else {
            0.0
        };
        (length > 0.0 && length.is_finite() && shift.is_finite()).then_some(Self {
            scratch,
            length,
            closed,
            shift,
        })
    }

    /// Distance along the path where a line of `width` starts.
    pub(super) fn start(&self, align: TextAlign, width: f32) -> f32 {
        self.shift
            + match align {
                TextAlign::Left => 0.0,
                TextAlign::Center => (self.length - width) / 2.0,
                TextAlign::Right => self.length - width,
            }
    }

    /// The place at distance `d` of a line that starts at `start`. `None` hides the glyph: past
    /// an end of an open path, or on a second lap of a closed one.
    pub(super) fn place(&self, start: f32, d: f32) -> Option<Place> {
        let shown = if self.closed {
            d - start <= self.length
        } else {
            (0.0..=self.length).contains(&d)
        };
        let (at, dir) = shown.then(|| sample_measured(&self.scratch, d / self.length))??;
        Some(Place { at, dir })
    }
}

impl Place {
    /// Moves what was added to `out` since `(verbs, points)` from the origin to this place.
    pub(super) fn turn(&self, out: &mut Path, (verbs, points): (usize, usize)) {
        let ([x, y], [cos, sin]) = (self.at, self.dir);
        for p in &mut out.points[points..] {
            *p = [x + p[0] * cos - p[1] * sin, y + p[0] * sin + p[1] * cos];
        }
        if !out.points[points..].iter().flatten().all(|v| v.is_finite()) {
            out.verbs.truncate(verbs);
            out.points.truncate(points);
        }
    }
}

/// Lays `spec` out along `path` (Y down, in the text's own space), moved by `offset` of the
/// path's length. A path without a length leaves the text straight.
pub fn layout_text_on_path(
    spec: &TextLayoutSpec<'_>,
    path: &Path,
    offset: f32,
) -> TextLayoutOutput {
    match Guide::new(path, offset) {
        Some(guide) => layout(spec, Some(&guide)),
        None => layout_text(spec),
    }
}
