//! An instance's path geometry and its lifecycle on the platform (Call 14).

use vbie_draw::{Encoder, Path};

use crate::animation::{KeyedProperty, Target};
use crate::model::path::{PathDef, generate};

/// One entry per path, index = path id − 1.
pub(crate) struct PathCache {
    /// Current geometry.
    paths: Vec<Path>,
    /// The platform holds this id.
    defined: Vec<bool>,
    /// Changed since the last draw.
    dirty: Vec<bool>,
    /// Reads a slot keyed by the active animation, so it is regenerated on every pose.
    dynamic: Vec<bool>,
}

impl PathCache {
    /// `props` are the keyed properties of the active animation.
    pub fn new(defs: &[PathDef], floats: &[f32], props: &[KeyedProperty]) -> PathCache {
        let mut keyed = vec![false; floats.len()];
        for p in props {
            if let Target::Float(i) = p.target {
                keyed[i] = true;
            }
        }
        let mut paths = Vec::with_capacity(defs.len());
        for def in defs {
            let p = generate(def, floats, &paths);
            paths.push(p);
        }
        PathCache {
            paths,
            defined: vec![false; defs.len()],
            dirty: vec![false; defs.len()],
            dynamic: defs
                .iter()
                .map(|d| d.inputs.iter().any(|&i| keyed[i]))
                .collect(),
        }
    }

    pub fn paths(&self) -> &[Path] {
        &self.paths
    }

    /// Regenerates the dynamic paths in id order, so effects see their updated base.
    pub fn regenerate(&mut self, defs: &[PathDef], floats: &[f32]) {
        for (i, def) in defs.iter().enumerate() {
            if !self.dynamic[i] {
                continue;
            }
            let p = generate(def, floats, &self.paths[..i]);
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
