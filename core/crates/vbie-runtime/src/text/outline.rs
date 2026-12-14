use ttf_parser::{GlyphId, OutlineBuilder};
use vbie_draw::{Path, Verb};

struct GlyphCollector {
    ox: f32,
    oy: f32,
    scale: f32,
    cur: [f32; 2],
    valid: bool,
    verbs: Vec<Verb>,
    points: Vec<[f32; 2]>,
}

impl GlyphCollector {
    fn pt(&mut self, x: f32, y: f32) -> [f32; 2] {
        let px = self.ox + x * self.scale;
        let py = self.oy - y * self.scale;
        if !(px.is_finite() && py.is_finite()) {
            self.valid = false;
        }
        [px, py]
    }
}

impl OutlineBuilder for GlyphCollector {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.cur = p;
        self.verbs.push(Verb::Move);
        self.points.push(p);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.cur = p;
        self.verbs.push(Verb::Line);
        self.points.push(p);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let q = self.pt(x1, y1);
        let end = self.pt(x, y);
        let c0 = self.cur;
        let c1 = [
            c0[0] + (2.0 / 3.0) * (q[0] - c0[0]),
            c0[1] + (2.0 / 3.0) * (q[1] - c0[1]),
        ];
        let c2 = [
            end[0] + (2.0 / 3.0) * (q[0] - end[0]),
            end[1] + (2.0 / 3.0) * (q[1] - end[1]),
        ];
        self.cur = end;
        self.verbs.push(Verb::Cubic);
        self.points.push(c1);
        self.points.push(c2);
        self.points.push(end);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let p1 = self.pt(x1, y1);
        let p2 = self.pt(x2, y2);
        let end = self.pt(x, y);
        self.cur = end;
        self.verbs.push(Verb::Cubic);
        self.points.push(p1);
        self.points.push(p2);
        self.points.push(end);
    }

    fn close(&mut self) {
        self.verbs.push(Verb::Close);
    }
}

/// Appends one glyph outline at pixel origin `(ox, oy)` scaled by `scale = font_size / upem`.
/// Skips cleanly if font has no outline for `glyph_id` or if emitting would exceed `remaining_verbs`.
pub(crate) fn append_glyph_outline(
    face: &ttf_parser::Face<'_>,
    glyph_id: u32,
    ox: f32,
    oy: f32,
    scale: f32,
    out: &mut Path,
    remaining_verbs: &mut usize,
) {
    let Ok(gid) = u16::try_from(glyph_id) else {
        return;
    };
    if !(ox.is_finite() && oy.is_finite() && scale.is_finite() && scale > 0.0) {
        return;
    }
    let mut collector = GlyphCollector {
        ox,
        oy,
        scale,
        cur: [ox, oy],
        valid: true,
        verbs: Vec::new(),
        points: Vec::new(),
    };
    if face.outline_glyph(GlyphId(gid), &mut collector).is_none() {
        return;
    }
    if !collector.valid || collector.verbs.is_empty() {
        return;
    }
    if collector.verbs.len() > *remaining_verbs {
        *remaining_verbs = 0;
        return;
    }
    *remaining_verbs -= collector.verbs.len();
    out.verbs.extend(collector.verbs);
    out.points.extend(collector.points);
}
