//! Dynamic glyph outline path cache and draw-list emission for `Text` nodes.

use vbie_draw::{Encoder, FillRule, Mat2D, Path};

use super::{Frame, fold_alpha};
use crate::animation::{KeyedProperty, Target};
use crate::geom::{invert_mat2d_f64, map_point, mat2d_to_f64, mul_mat2d_f64};
use crate::model::artboard::ArtboardDef;
use crate::model::scene::{NodeKind, TextDef};
use crate::model::viewmodel::BindingTarget;
use crate::path_cache::MAX_POINTS_PER_ARTBOARD;
use crate::text::{
    FontData, MAX_TEXT_BYTES, RunSpec, TextLayoutOutput, TextLayoutSpec, layout_text,
    layout_text_on_path, truncate_utf8,
};

/// Per-instance cache of dynamic text glyph outline and overflow clip paths.
pub(crate) struct TextCache {
    paths: Vec<Path>,
    defined: Vec<bool>,
    dirty: Vec<bool>,
    ids: Vec<u32>,
    box_sizes: Vec<[f32; 2]>,
    content_sizes: Vec<[f32; 2]>,
    /// What selects, hits and clips each `Text`: its box, or the bounds of its glyphs on a path.
    areas: Vec<Path>,
    /// The guide, in the text's own space, and the offset each text on a path was last laid out
    /// with; `None` when its letters changed since.
    guides: Vec<Option<(Path, f32)>>,
    /// True for `Text` nodes whose layout floats are keyed by the active animation(s).
    dynamic: Vec<bool>,
    /// Marked dirty by `set_text` / `reset` / animation switches so the next `sync` updates them.
    needs_layout: Vec<bool>,
    /// Current runtime string per text-run cache slot (`None` for clip slots).
    slot_texts: Vec<Option<String>>,
    /// `(run_name, cache_slot, text_idx)` in file order.
    runs: Vec<(String, usize, usize)>,
}

fn compute_dynamic<'a>(
    board: &ArtboardDef,
    float_count: usize,
    props: impl IntoIterator<Item = &'a KeyedProperty>,
) -> Vec<bool> {
    let mut keyed = vec![false; float_count];
    for p in props {
        if let Target::Float(i) = p.target
            && let Some(slot) = keyed.get_mut(i)
        {
            *slot = true;
        }
    }
    for b in &board.bindings {
        if let BindingTarget::FloatSlot(i) = b.target
            && let Some(slot) = keyed.get_mut(i)
        {
            *slot = true;
        }
    }
    let mut dynamic = vec![false; board.text_nodes];
    for node in &board.nodes {
        if let NodeKind::Text(t) = &node.kind {
            dynamic[t.text_idx] = keyed[t.width]
                || keyed[t.height]
                || keyed[t.line_height]
                || keyed[t.letter_spacing]
                || t.runs.iter().any(|r| keyed[r.font_size]);
        }
    }
    dynamic
}

/// Whether two guides differ by no more than rounding, as when text and shape move together.
fn same_place(a: &Path, b: &Path) -> bool {
    a.verbs == b.verbs
        && a.points.len() == b.points.len()
        && (a.points.iter().flatten())
            .zip(b.points.iter().flatten())
            .all(|(a, b)| (a - b).abs() <= 1e-3)
}

/// The box around every point of `paths`; empty without an area.
fn bounds(paths: &[Path]) -> Path {
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in paths.iter().flat_map(|p| &p.points) {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
        return Path::default();
    }
    let mut area = Path::rect(w, h);
    for p in &mut area.points {
        *p = [p[0] + lo[0] + w / 2.0, p[1] + lo[1] + h / 2.0];
    }
    area
}

impl TextCache {
    pub fn new<'a>(
        board: &ArtboardDef,
        fonts: &[Option<FontData>],
        floats: &[f32],
        props: impl IntoIterator<Item = &'a KeyedProperty>,
    ) -> Self {
        let n = board.text_paths;
        let base = board.paths.len() as u32 + 1;
        let mut slot_texts = vec![None; n];
        let mut runs = Vec::with_capacity(board.text_runs);
        for node in &board.nodes {
            if let NodeKind::Text(t) = &node.kind {
                for r in &t.runs {
                    if let Some(slot) = slot_texts.get_mut(r.cache_slot) {
                        *slot = Some(r.initial_text.clone());
                    }
                    runs.push((r.name.clone(), r.cache_slot, t.text_idx));
                }
            }
        }
        let mut cache = Self {
            paths: vec![Path::default(); n],
            defined: vec![false; n],
            dirty: vec![false; n],
            ids: (0..n).map(|i| base + i as u32).collect(),
            box_sizes: vec![[0.0; 2]; board.text_nodes],
            content_sizes: vec![[0.0; 2]; board.text_nodes],
            areas: vec![Path::default(); board.text_nodes],
            guides: vec![None; board.text_nodes],
            dynamic: compute_dynamic(board, floats.len(), props),
            needs_layout: vec![false; board.text_nodes],
            slot_texts,
            runs,
        };
        cache.sync(board, fonts, floats, true);
        cache.dirty.fill(false);
        cache
    }

    pub fn update_dynamic<'a>(
        &mut self,
        board: &ArtboardDef,
        float_count: usize,
        props: impl IntoIterator<Item = &'a KeyedProperty>,
    ) {
        self.dynamic = compute_dynamic(board, float_count, props);
        self.needs_layout.fill(true);
    }

    pub fn paths(&self) -> &[Path] {
        &self.paths
    }

    pub fn box_size(&self, text_idx: usize) -> [f32; 2] {
        self.box_sizes.get(text_idx).copied().unwrap_or([0.0, 0.0])
    }

    pub fn content_size(&self, text_idx: usize) -> [f32; 2] {
        self.content_sizes
            .get(text_idx)
            .copied()
            .unwrap_or([0.0, 0.0])
    }

    pub fn area(&self, text_idx: usize) -> &Path {
        &self.areas[text_idx]
    }

    pub fn slot_path(&self, slot: usize) -> &Path {
        &self.paths[slot]
    }

    pub fn set_text(&mut self, run_name: &str, value: &str) -> bool {
        if run_name.is_empty() {
            return false;
        }
        let bounded = truncate_utf8(value, MAX_TEXT_BYTES);
        let mut matched = false;
        for (name, slot, text_idx) in &self.runs {
            if name == run_name
                && let Some(entry) = self.slot_texts.get_mut(*slot)
            {
                *entry = Some(bounded.to_owned());
                if let Some(flag) = self.needs_layout.get_mut(*text_idx) {
                    *flag = true;
                }
                matched = true;
            }
        }
        matched
    }

    pub fn get_text(&self, run_name: &str) -> Option<&str> {
        if run_name.is_empty() {
            return None;
        }
        let (_, slot, _) = self.runs.iter().find(|(name, _, _)| name == run_name)?;
        self.slot_texts.get(*slot).and_then(Option::as_deref)
    }

    /// Returns whether the run's text changed.
    pub fn set_run_by_slot(&mut self, cache_slot: usize, value: &str) -> bool {
        let bounded = truncate_utf8(value, MAX_TEXT_BYTES);
        let Some(entry) = self.slot_texts.get_mut(cache_slot) else {
            return false;
        };
        if entry.as_deref() == Some(bounded) {
            return false;
        }
        *entry = Some(bounded.to_owned());
        if let Some((_, _, text_idx)) = self.runs.iter().find(|(_, s, _)| *s == cache_slot)
            && let Some(flag) = self.needs_layout.get_mut(*text_idx)
        {
            *flag = true;
        }
        true
    }

    pub fn run_text(&self, cache_slot: usize) -> Option<&str> {
        self.slot_texts.get(cache_slot).and_then(Option::as_deref)
    }

    pub fn text_runs(&self) -> Vec<(&str, &str)> {
        self.runs
            .iter()
            .filter(|(name, _, _)| !name.is_empty())
            .filter_map(|(name, slot, _)| {
                Some((name.as_str(), self.slot_texts.get(*slot)?.as_deref()?))
            })
            .collect()
    }

    pub fn reset(&mut self, board: &ArtboardDef) {
        for node in &board.nodes {
            if let NodeKind::Text(t) = &node.kind {
                for r in &t.runs {
                    if let Some(slot) = self.slot_texts.get_mut(r.cache_slot) {
                        *slot = Some(r.initial_text.clone());
                    }
                }
            }
        }
        self.needs_layout.fill(true);
    }

    pub fn sync(
        &mut self,
        board: &ArtboardDef,
        fonts: &[Option<FontData>],
        floats: &[f32],
        force_all: bool,
    ) {
        if board.text_nodes == 0 {
            return;
        }
        for node in &board.nodes {
            let NodeKind::Text(t) = &node.kind else {
                continue;
            };
            if !force_all && !self.dynamic[t.text_idx] && !self.needs_layout[t.text_idx] {
                continue;
            }
            self.needs_layout[t.text_idx] = false;
            let (w, h) = (floats[t.width], floats[t.height]);
            let out = self.lay_out(t, fonts, floats, None);
            let bw = if w.is_finite() && w > 0.0 {
                w
            } else {
                out.content_width
            };
            let bh = if h.is_finite() && h > 0.0 {
                h
            } else {
                out.content_height
            };
            if let Some(b) = self.box_sizes.get_mut(t.text_idx) {
                *b = [bw, bh];
            }
            if let Some(c) = self.content_sizes.get_mut(t.text_idx) {
                *c = [out.content_width, out.content_height];
            }
            if t.guide.is_some() {
                self.guides[t.text_idx] = None;
            } else {
                let area = if bw.is_finite() && bh.is_finite() && bw > 0.0 && bh > 0.0 {
                    Path::rect(bw, bh)
                } else {
                    Path::default()
                };
                self.store(t, area, out.run_paths);
            }
        }
    }

    /// Lays out the texts that follow a shape, once this pose's paths and worlds are known.
    pub fn sync_on_paths(
        &mut self,
        board: &ArtboardDef,
        fonts: &[Option<FontData>],
        floats: &[f32],
        paths: &[Path],
        worlds: &[Mat2D],
    ) {
        let mut points = 0;
        for (i, node) in board.nodes.iter().enumerate() {
            let NodeKind::Text(t) = &node.kind else {
                continue;
            };
            let Some((shape, path)) = t.guide else {
                continue;
            };
            points += paths[path].points.len();
            let mut guide = if points <= MAX_POINTS_PER_ARTBOARD {
                paths[path].clone()
            } else {
                Path::default() // straight
            };
            match invert_mat2d_f64(mat2d_to_f64(worlds[i])) {
                Some(inv) => {
                    let m = mul_mat2d_f64(inv, mat2d_to_f64(worlds[shape]));
                    for p in &mut guide.points {
                        *p = map_point(m, p[0], p[1]).into();
                    }
                }
                None => guide = Path::default(),
            }
            let offset = floats[t.guide_offset];
            if matches!(&self.guides[t.text_idx], Some((g, o)) if *o == offset && same_place(g, &guide))
            {
                continue;
            }
            let out = self.lay_out(t, fonts, floats, Some((&guide, offset)));
            self.store(t, bounds(&out.run_paths), out.run_paths);
            self.guides[t.text_idx] = Some((guide, offset));
        }
    }

    fn lay_out(
        &self,
        t: &TextDef,
        fonts: &[Option<FontData>],
        floats: &[f32],
        guide: Option<(&Path, f32)>,
    ) -> TextLayoutOutput {
        let runs: Vec<RunSpec<'_>> = t
            .runs
            .iter()
            .map(|r| RunSpec {
                text: self.run_text(r.cache_slot).unwrap_or(""),
                font: r.font.and_then(|fi| fonts.get(fi)?.as_ref()),
                font_size: floats[r.font_size],
            })
            .collect();
        let spec = TextLayoutSpec {
            width: floats[t.width],
            height: floats[t.height],
            align: t.align,
            wrap: t.wrap,
            line_height: floats[t.line_height],
            letter_spacing: floats[t.letter_spacing],
            runs: &runs,
        };
        match guide {
            Some((path, offset)) => layout_text_on_path(&spec, path, offset),
            None => layout_text(&spec),
        }
    }

    fn store(&mut self, t: &TextDef, area: Path, run_paths: Vec<Path>) {
        let clip = t.clip_path.map(|(slot, _)| (slot, area.clone()));
        self.areas[t.text_idx] = area;
        let runs = t.runs.iter().map(|r| r.cache_slot).zip(run_paths);
        for (slot, path) in clip.into_iter().chain(runs) {
            if path != self.paths[slot] {
                self.paths[slot] = path;
                self.dirty[slot] = true;
            }
        }
    }

    pub fn emit_offset(&mut self, offset: u32, out: &mut Encoder) {
        for (i, &base_id) in self.ids.iter().enumerate() {
            let id = base_id + offset;
            let (path, defined) = (&self.paths[i], &mut self.defined[i]);
            match (path.verbs.is_empty(), *defined) {
                (true, true) => {
                    out.free_path(id);
                    *defined = false;
                }
                (false, false) => {
                    out.define_path(id, path);
                    *defined = true;
                }
                (false, true) if self.dirty[i] => out.update_path(id, path),
                _ => {}
            }
            self.dirty[i] = false;
        }
    }

    pub fn invalidate(&mut self) {
        self.defined.fill(false);
    }
}

impl Frame<'_> {
    pub(super) fn emit_text_node(&self, t: &TextDef, factor: f32, out: &mut Encoder) {
        for r in &t.runs {
            if self.text_paths[r.cache_slot].verbs.is_empty() {
                continue;
            }
            let argb = fold_alpha(self.colors[r.color], factor);
            out.fill_solid(r.path_id + self.path_id_offset, argb, FillRule::NonZero);
        }
    }
}
