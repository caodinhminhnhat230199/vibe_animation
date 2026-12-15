//! An instance's path geometry and its lifecycle on the platform (Call 14).

use vbie_draw::{Encoder, Mat2D, Path};

use crate::animation::{KeyedProperty, Target};
use crate::model::path::{PathDef, generate};

/// Generated path points one artboard may hold per pose, base and effect paths
/// counted in id order. A path that would take the total past it is generated
/// empty (FREEd, its paints skipped), so a small hostile file cannot make the
/// core allocate or emit unbounded geometry (beside `MAX_POINTS` and `MAX_DASHES`).
pub(crate) const MAX_POINTS_PER_ARTBOARD: usize = 2_000_000;

/// `generate` within the remaining budget; an empty path (setting `over`) when over it.
fn within_budget(
    def: &PathDef,
    floats: &[f32],
    done: &[Path],
    worlds: Option<&[Mat2D]>,
    used: &mut usize,
    over: &mut bool,
) -> Path {
    match generate(def, floats, done, worlds, MAX_POINTS_PER_ARTBOARD - *used) {
        Some(p) => {
            *used += p.points.len();
            p
        }
        None => {
            *over = true;
            Path::default()
        }
    }
}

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
}

impl PathCache {
    /// `props` are the keyed properties that may pose: the active animation's,
    /// or every animation of the artboard for a state machine.
    pub fn new<'a>(
        defs: &[PathDef],
        floats: &[f32],
        worlds: Option<&[Mat2D]>,
        has_constraints: bool,
        props: impl IntoIterator<Item = &'a KeyedProperty>,
    ) -> PathCache {
        let mut keyed = vec![false; floats.len()];
        for p in props {
            if let Target::Float(i) = p.target {
                keyed[i] = true;
            }
        }
        let mut paths = Vec::with_capacity(defs.len());
        let (mut used, mut over_budget) = (0, false);
        for def in defs {
            let p = within_budget(def, floats, &paths, worlds, &mut used, &mut over_budget);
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
        }
    }

    pub fn paths(&self) -> &[Path] {
        &self.paths
    }

    /// Regenerates the dynamic paths in id order, so effects see their updated base,
    /// and re-applies the point budget to every path.
    pub fn regenerate(&mut self, defs: &[PathDef], floats: &[f32], worlds: Option<&[Mat2D]>) {
        self.regenerate_inner(defs, floats, worlds, None);
    }

    /// Regenerates only paths matching `uses_skin`, allowing unskinned constraint paths
    /// to update before constraints run and skinned paths to deform afterwards.
    pub fn regenerate_matching(
        &mut self,
        defs: &[PathDef],
        floats: &[f32],
        worlds: Option<&[Mat2D]>,
        uses_skin: bool,
    ) {
        self.regenerate_inner(defs, floats, worlds, Some(uses_skin));
    }

    fn regenerate_inner(
        &mut self,
        defs: &[PathDef],
        floats: &[f32],
        worlds: Option<&[Mat2D]>,
        uses_skin_filter: Option<bool>,
    ) {
        // A path the budget emptied may fit again once a dynamic one shrinks.
        let all = std::mem::take(&mut self.over_budget) && self.dynamic.contains(&true);
        let mut used = 0;
        for (i, def) in defs.iter().enumerate() {
            let matches_filter = uses_skin_filter.is_none_or(|f| def.uses_skin == f);
            let p = if matches_filter && (all || self.dynamic[i]) {
                within_budget(
                    def,
                    floats,
                    &self.paths[..i],
                    worlds,
                    &mut used,
                    &mut self.over_budget,
                )
            } else if used + self.paths[i].points.len() <= MAX_POINTS_PER_ARTBOARD {
                used += self.paths[i].points.len();
                continue;
            } else {
                self.over_budget = true;
                Path::default()
            };
            if p != self.paths[i] {
                self.paths[i] = p;
                self.dirty[i] = true;
            }
        }
    }

    /// The path section: per path in id order, FREE an emptied one, DEFINE a new
    /// one, UPDATE a changed one.
    pub fn emit(&mut self, defs: &[PathDef], out: &mut Encoder) {
        for (i, def) in defs.iter().enumerate() {
            let (path, defined) = (&self.paths[i], &mut self.defined[i]);
            match (path.verbs.is_empty(), *defined) {
                (true, true) => {
                    out.free_path(def.id);
                    *defined = false;
                }
                (false, false) => {
                    out.define_path(def.id, path);
                    *defined = true;
                }
                (false, true) if self.dirty[i] => out.update_path(def.id, path),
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
