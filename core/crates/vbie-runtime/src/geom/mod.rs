//! Pure geometry generators (shapes → `Path`) and path effects (trim, dash).
// ponytail: only `rect` is wired so far; drop this allow once Tasks 8 and 10 use the rest.
#![allow(dead_code, unused_imports)]

mod dash;
mod measure;
mod shapes;
mod trim;

pub(crate) use dash::{MAX_DASHES, dash};
pub(crate) use measure::{Contour, FLATTEN_TOLERANCE, measure};
pub(crate) use shapes::{
    KAPPA, PathVertex, ellipse, points_path, polygon, rect, rounded_polygon, star,
};
pub(crate) use trim::trim;

#[cfg(test)]
fn dump(p: vbie_draw::Path) -> String {
    vbie_draw::debug_dump(&[vbie_draw::Command::DefinePath { id: 1, path: p }])
}

/// `M x0 y0 L x1 y1`.
#[cfg(test)]
fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> vbie_draw::Path {
    vbie_draw::Path {
        verbs: vec![vbie_draw::Verb::Move, vbie_draw::Verb::Line],
        points: vec![[x0, y0], [x1, y1]],
    }
}
