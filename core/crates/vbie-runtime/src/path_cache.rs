//! An instance's path geometry and its lifecycle on the platform (Call 14).

use vbie_draw::{Encoder, Mat2D, Path};

use crate::animation::{KeyedProperty, Target};
use crate::geom::PathScratch;
use crate::model::path::{PathDef, generate_into};
use crate::model::viewmodel::{BindingDef, BindingTarget};

/// Generated path points one artboard may hold per pose, base and effect paths
/// counted in id order. A path that would take the total past it is generated
/// empty (FREEd, its paints skipped), so a small hostile file cannot make the
/// core allocate or emit unbounded geometry (beside `MAX_POINTS` and `MAX_DASHES`).
pub(crate) const MAX_POINTS_PER_ARTBOARD: usize = 2_000_000;

/// One entry per path, index = path id − 1.
pub(crate) struct PathCache {
    /// Current geometry.
    paths: Vec<Path>,
    /// The platform holds this id.
    defined: Vec<bool>,
    /// Changed since the last draw.
    dirty: Vec<bool>,
    /// Reads a slot keyed by `props` of `new`, so it is regenerated on every pose.
    dynamic: Vec<bool>,
    /// The last pose emptied a path to stay within `MAX_POINTS_PER_ARTBOARD`.
    over_budget: bool,
    scratch: PathScratch,
    scratch_out: Path,
}

impl PathCache {
    /// `props` are the keyed properties that may pose: the active animation's,
    /// or every animation of the artboard for a state machine.
    pub fn new<'a>(
        defs: &[PathDef],
        floats: &[f32],
        worlds: Option<&[Mat2D]>,
        has_constraints: bool,
        bindings: &[BindingDef],
        props: impl IntoIterator<Item = &'a KeyedProperty>,
    ) -> PathCache {
        let mut keyed = vec![false; floats.len()];
        for p in props {
            if let Target::Float(i) = p.target {
                keyed[i] = true;
            }
        }
        for b in bindings {
            if let BindingTarget::FloatSlot(i) = b.target {
                keyed[i] = true;
            }
        }
        let mut paths = Vec::with_capacity(defs.len());
        let (mut used, mut over_budget) = (0, false);
        let mut scratch = PathScratch::default();
        for def in defs {
            let mut p = Path::default();
            if generate_into(
                def,
                floats,
                &paths,
                worlds,
                MAX_POINTS_PER_ARTBOARD - used,
                &mut p,
                &mut scratch,
            ) {
                used += p.points.len();
            } else {
                over_budget = true;
            }
            paths.push(p);
        }
        PathCache {
            paths,
            defined: vec![false; defs.len()],
            dirty: vec![false; defs.len()],
            dynamic: defs
                .iter()
                .map(|d| (has_constraints && d.uses_skin) || d.inputs.iter().any(|&i| keyed[i]))
                .collect(),
            over_budget,
            scratch,
            scratch_out: Path::default(),
        }
    }

    pub fn paths(&self) -> &[Path] {
        &self.paths
    }

    /// Regenerates the dynamic paths in id order, so effects see their updated base,
    /// and re-applies the point budget to every path.
    pub fn regenerate(&mut self, defs: &[PathDef], floats: &[f32], worlds: Option<&[Mat2D]>) {
        self.regenerate_inner(defs, floats, worlds, None, false);
    }

    pub fn regenerate_all(&mut self, defs: &[PathDef], floats: &[f32], worlds: Option<&[Mat2D]>) {
        self.regenerate_inner(defs, floats, worlds, None, true);
    }

    /// Regenerates only paths matching `uses_skin`, allowing unskinned constraint paths
    /// to update before constraints run and skinned paths to deform afterwards.
    pub fn regenerate_matching(
        &mut self,
        defs: &[PathDef],
        floats: &[f32],
        worlds: Option<&[Mat2D]>,
        uses_skin: bool,
        force_all: bool,
    ) {
        self.regenerate_inner(defs, floats, worlds, Some(uses_skin), force_all);
    }

    fn regenerate_inner(
        &mut self,
        defs: &[PathDef],
        floats: &[f32],
        worlds: Option<&[Mat2D]>,
        uses_skin_filter: Option<bool>,
        force_all: bool,
    ) {
        // A path the budget emptied may fit again once a dynamic one shrinks.
        let all =
            (std::mem::take(&mut self.over_budget) && self.dynamic.contains(&true)) || force_all;
        let mut used = 0;
        for (i, def) in defs.iter().enumerate() {
            let matches_filter = uses_skin_filter.is_none_or(|f| def.uses_skin == f);
            if matches_filter && (all || self.dynamic[i]) {
                let ok = generate_into(
                    def,
                    floats,
                    &self.paths[..i],
                    worlds,
                    MAX_POINTS_PER_ARTBOARD - used,
                    &mut self.scratch_out,
                    &mut self.scratch,
                );
                if ok {
                    used += self.scratch_out.points.len();
                } else {
                    self.over_budget = true;
                }
                if self.scratch_out != self.paths[i] {
                    std::mem::swap(&mut self.paths[i], &mut self.scratch_out);
                    self.dirty[i] = true;
                }
            } else if used + self.paths[i].points.len() <= MAX_POINTS_PER_ARTBOARD {
                used += self.paths[i].points.len();
            } else {
                self.over_budget = true;
                if !self.paths[i].verbs.is_empty() || !self.paths[i].points.is_empty() {
                    self.paths[i].verbs.clear();
                    self.paths[i].points.clear();
                    self.dirty[i] = true;
                }
            }
        }
    }

    /// The path section: per path in id order, FREE an emptied one, DEFINE a new
    /// one, UPDATE a changed one.
    pub fn emit_offset(&mut self, defs: &[PathDef], offset: u32, out: &mut Encoder) {
        for (i, def) in defs.iter().enumerate() {
            let id = def.id + offset;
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

    /// The platform lost every path: the next `emit` DEFINEs the current geometry.
    pub fn invalidate(&mut self) {
        self.defined.fill(false);
    }
}
