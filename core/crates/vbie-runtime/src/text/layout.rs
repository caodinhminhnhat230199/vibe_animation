use vbie_draw::Path;
use vbie_schema::{TextAlign, TextWrap};

use super::on_path::Guide;
use super::outline::append_glyph_outline;
use super::{
    FontData, MAX_GLYPHS_PER_TEXT, MAX_OUTLINE_VERBS, MAX_TEXT_BYTES, RunSpec, TextLayoutOutput,
    TextLayoutSpec, truncate_utf8,
};

#[derive(Clone)]
struct GlyphItem {
    run_idx: usize,
    glyph_id: u32,
    x_advance: f32,
    x_offset: f32,
    y_offset: f32,
    is_space: bool,
    cluster: u32,
}

#[derive(Clone)]
struct Segment<'a> {
    run_idx: usize,
    text: &'a str,
    font: Option<&'a FontData>,
    size: f32,
    ascent: f32,
    line_advance: f32,
}

struct Line {
    glyphs: Vec<GlyphItem>,
    width: f32,
    ascent: f32,
    height: f32,
}

fn clamp_size(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v.clamp(0.1, 2048.0)
    } else {
        24.0
    }
}

fn clamp_line_height(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v.clamp(0.1, 20.0)
    } else {
        1.2
    }
}

fn clamp_letter_spacing(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-1024.0, 1024.0)
    } else {
        0.0
    }
}

fn split_paragraphs<'a>(runs: &[RunSpec<'a>], line_height: f32) -> Vec<Vec<Segment<'a>>> {
    let mut paragraphs: Vec<Vec<Segment<'a>>> = vec![Vec::new()];
    for (run_idx, run) in runs.iter().enumerate() {
        let size = clamp_size(run.font_size);
        let ascent = run
            .font
            .map_or(size * 0.8, |f| size * (f.ascender / f.units_per_em));
        let line_advance = size * line_height;
        let bounded = truncate_utf8(run.text, MAX_TEXT_BYTES);
        let mut iter = bounded.split('\n').peekable();
        while let Some(part) = iter.next() {
            if let Some(cur) = paragraphs.last_mut() {
                cur.push(Segment {
                    run_idx,
                    text: part,
                    font: run.font,
                    size,
                    ascent,
                    line_advance,
                });
            }
            if iter.peek().is_some() {
                paragraphs.push(Vec::new());
            }
        }
    }
    paragraphs
}

fn shape_segment(
    seg: &Segment<'_>,
    rb_face: Option<&rustybuzz::Face<'_>>,
    letter_spacing: f32,
    remaining_glyphs: &mut usize,
) -> Vec<GlyphItem> {
    if *remaining_glyphs == 0 || seg.text.is_empty() {
        return Vec::new();
    }
    let (Some(font), Some(rb_face)) = (seg.font, rb_face) else {
        return Vec::new();
    };
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(seg.text);
    let output = rustybuzz::shape(rb_face, &[], buffer);
    let scale = seg.size / font.units_per_em();
    let infos = output.glyph_infos();
    let positions = output.glyph_positions();
    let take = infos.len().min(*remaining_glyphs);
    *remaining_glyphs -= take;
    let mut items: Vec<GlyphItem> = Vec::with_capacity(take);
    // Defer spacing until the end of each advancing cluster so trailing combining marks stay aligned.
    let mut pending_spacing = 0.0f32;
    for (info, pos) in infos.iter().zip(positions.iter()).take(take) {
        let raw_adv = (pos.x_advance as f32) * scale;
        if raw_adv > 0.0 && pending_spacing != 0.0 {
            if let Some(prev) = items.last_mut() {
                prev.x_advance += pending_spacing;
            }
            pending_spacing = 0.0;
        }
        if raw_adv > 0.0 {
            let spaced = (raw_adv + letter_spacing).max(0.0);
            pending_spacing = spaced - raw_adv;
        }
        let is_space = seg
            .text
            .get(info.cluster as usize..)
            .and_then(|s| s.chars().next())
            .is_some_and(char::is_whitespace);
        items.push(GlyphItem {
            run_idx: seg.run_idx,
            glyph_id: info.glyph_id,
            x_advance: raw_adv,
            x_offset: (pos.x_offset as f32) * scale,
            y_offset: (pos.y_offset as f32) * scale,
            is_space,
            cluster: info.cluster,
        });
    }
    if pending_spacing != 0.0
        && let Some(last) = items.last_mut()
    {
        last.x_advance += pending_spacing;
    }
    items
}

fn paragraph_metrics(segs: &[Segment<'_>]) -> (f32, f32) {
    let mut ascent = 0.0f32;
    let mut height = 0.0f32;
    for s in segs {
        ascent = ascent.max(s.ascent);
        height = height.max(s.line_advance);
    }
    if height <= 0.0 {
        (24.0 * 0.8, 24.0 * 1.2)
    } else {
        (ascent, height)
    }
}

/// Breaks shaped paragraph items into word/whitespace tokens and wraps to `max_w` when positive.
fn wrap_paragraph(
    segs: &[Segment<'_>],
    rb_faces: &[Option<rustybuzz::Face<'_>>],
    letter_spacing: f32,
    max_w: Option<f32>,
    remaining_glyphs: &mut usize,
) -> Vec<Line> {
    let (ascent, height) = paragraph_metrics(segs);
    let mut shaped = Vec::new();
    for s in segs {
        let face = rb_faces.get(s.run_idx).and_then(Option::as_ref);
        shaped.extend(shape_segment(s, face, letter_spacing, remaining_glyphs));
    }
    if shaped.is_empty() || max_w.is_none() {
        let width: f32 = shaped.iter().map(|g| g.x_advance).sum();
        return vec![Line {
            glyphs: shaped,
            width,
            ascent,
            height,
        }];
    }
    let limit = max_w.unwrap_or(f32::MAX);
    // Partition into atomic tokens: whitespace runs or non-whitespace word runs.
    let mut tokens: Vec<(bool, Vec<GlyphItem>)> = Vec::new();
    for g in shaped {
        let same = tokens.last().is_some_and(|(sp, _)| *sp == g.is_space);
        if same {
            if let Some((_, list)) = tokens.last_mut() {
                list.push(g);
            }
        } else {
            tokens.push((g.is_space, vec![g]));
        }
    }

    let mut lines: Vec<Line> = Vec::new();
    let mut cur: Vec<GlyphItem> = Vec::new();
    let mut cur_w = 0.0f32;
    let flush = |lines: &mut Vec<Line>, glyphs: &mut Vec<GlyphItem>| {
        while glyphs.last().is_some_and(|g| g.is_space) {
            glyphs.pop();
        }
        let w: f32 = glyphs.iter().map(|g| g.x_advance).sum();
        lines.push(Line {
            glyphs: std::mem::take(glyphs),
            width: w,
            ascent,
            height,
        });
    };

    for (is_space, tok) in tokens {
        let tok_w: f32 = tok.iter().map(|g| g.x_advance).sum();
        if is_space && cur.is_empty() {
            continue;
        }
        if !cur.is_empty() && cur_w + tok_w > limit && !is_space {
            flush(&mut lines, &mut cur);
            cur_w = 0.0;
        }
        if cur.is_empty() && !is_space && tok_w > limit {
            // Break oversized single word by glyph cluster (preserving multi-glyph clusters together).
            let mut i = 0;
            while i < tok.len() {
                let c = tok[i].cluster;
                let r = tok[i].run_idx;
                let mut end = i + 1;
                while end < tok.len() && tok[end].cluster == c && tok[end].run_idx == r {
                    end += 1;
                }
                let cl_w: f32 = tok[i..end].iter().map(|g| g.x_advance).sum();
                if !cur.is_empty() && cur_w + cl_w > limit {
                    flush(&mut lines, &mut cur);
                    cur_w = 0.0;
                }
                cur.extend(tok[i..end].iter().cloned());
                cur_w += cl_w;
                i = end;
            }
        } else {
            cur.extend(tok);
            cur_w += tok_w;
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        flush(&mut lines, &mut cur);
    }
    lines
}

/// Shapes, wraps, aligns, and extracts Y-down glyph outline paths for each run in `spec`.
pub fn layout_text(spec: &TextLayoutSpec<'_>) -> TextLayoutOutput {
    layout(spec, None)
}

/// [`layout_text`], or the same runs along `guide`: no wrapping, and each further line one line
/// height off the path.
pub(super) fn layout(spec: &TextLayoutSpec<'_>, guide: Option<&Guide>) -> TextLayoutOutput {
    let runs = &spec.runs[..spec.runs.len().min(super::MAX_TEXT_RUNS)];
    let mut run_paths = vec![Path::default(); runs.len()];
    if runs.is_empty() {
        return TextLayoutOutput::default();
    }
    let line_height = clamp_line_height(spec.line_height);
    let letter_spacing = clamp_letter_spacing(spec.letter_spacing);
    let wrap_limit = (guide.is_none()
        && spec.wrap == TextWrap::Wrap
        && spec.width.is_finite()
        && spec.width > 0.0)
        .then_some(spec.width);

    let rb_faces: Vec<Option<rustybuzz::Face<'_>>> = runs
        .iter()
        .map(|r| {
            r.font
                .and_then(|f| rustybuzz::Face::from_slice(f.bytes(), 0))
        })
        .collect();
    let paragraphs = split_paragraphs(runs, line_height);
    let mut lines = Vec::new();
    let mut remaining_shape_glyphs = MAX_GLYPHS_PER_TEXT;
    for p in paragraphs {
        lines.extend(wrap_paragraph(
            &p,
            &rb_faces,
            letter_spacing,
            wrap_limit,
            &mut remaining_shape_glyphs,
        ));
    }

    let content_width = lines.iter().map(|l| l.width).fold(0.0f32, f32::max);
    let content_height: f32 = lines.iter().map(|l| l.height).sum();
    let box_w = if spec.width.is_finite() && spec.width > 0.0 {
        spec.width
    } else {
        content_width
    };
    let box_h = if spec.height.is_finite() && spec.height > 0.0 {
        spec.height
    } else {
        content_height
    };
    let left = -box_w / 2.0;
    let top = -box_h / 2.0;

    // Pre-parse ttf_parser faces once per font run for outline extraction.
    let parsed_faces: Vec<Option<(ttf_parser::Face<'_>, f32)>> = runs
        .iter()
        .map(|r| {
            let f = r.font?;
            let size = clamp_size(r.font_size);
            let face = ttf_parser::Face::parse(f.bytes(), 0).ok()?;
            Some((face, size / f.units_per_em()))
        })
        .collect();

    let mut remaining_glyphs = MAX_GLYPHS_PER_TEXT;
    let mut remaining_verbs = MAX_OUTLINE_VERBS;
    let mut y = top;
    'lines: for line in &lines {
        let baseline_y = y + line.ascent;
        let mut x = match spec.align {
            TextAlign::Left => left,
            TextAlign::Center => left + (box_w - line.width) / 2.0,
            TextAlign::Right => left + (box_w - line.width),
        };
        if let Some(guide) = guide {
            let first = lines.first().map_or(0.0, |l| l.ascent);
            x = guide.start(spec.align, line.width);
            let start = x;
            // A cluster (a letter and its marks) turns as one.
            for cluster in line
                .glyphs
                .chunk_by(|a, b| a.cluster == b.cluster && a.run_idx == b.run_idx)
            {
                let advance: f32 = cluster.iter().map(|g| g.x_advance).sum();
                let mut pen = -advance / 2.0;
                let place = guide.place(start, x + advance / 2.0);
                x += advance;
                for g in cluster {
                    if remaining_glyphs == 0 || remaining_verbs == 0 {
                        break 'lines;
                    }
                    remaining_glyphs -= 1;
                    let (ox, oy) = (pen + g.x_offset, baseline_y - top - first - g.y_offset);
                    pen += g.x_advance;
                    if let (Some(place), Some(Some((face, scale)))) =
                        (&place, parsed_faces.get(g.run_idx))
                    {
                        let out = &mut run_paths[g.run_idx];
                        let from = (out.verbs.len(), out.points.len());
                        append_glyph_outline(
                            face,
                            g.glyph_id,
                            ox,
                            oy,
                            *scale,
                            out,
                            &mut remaining_verbs,
                        );
                        place.turn(out, from);
                    }
                }
            }
            y += line.height;
            continue;
        }
        for g in &line.glyphs {
            if remaining_glyphs == 0 || remaining_verbs == 0 {
                break 'lines;
            }
            remaining_glyphs -= 1;
            if let Some(Some((face, scale))) = parsed_faces.get(g.run_idx) {
                append_glyph_outline(
                    face,
                    g.glyph_id,
                    x + g.x_offset,
                    baseline_y - g.y_offset,
                    *scale,
                    &mut run_paths[g.run_idx],
                    &mut remaining_verbs,
                );
            }
            x += g.x_advance;
        }
        y += line.height;
    }

    TextLayoutOutput {
        run_paths,
        content_width,
        content_height,
    }
}
