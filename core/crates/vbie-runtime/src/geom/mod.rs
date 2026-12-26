//! Pure geometry generators (shapes → `Path`) and path effects (trim, dash).

mod constraints;
mod dash;
mod measure;
mod shapes;
mod skin;
mod trim;

pub(crate) use constraints::solve_constraints;
pub(crate) use dash::dash_into;
pub use measure::sample_points;
pub(crate) use measure::{PathScratch, measure_into, sample_measured, sample_point_and_tangent};
pub(crate) use shapes::{PathVertex, ellipse, points_path, polygon, rect, star};
pub(crate) use skin::{
    MAX_BONES_PER_SKIN, MAX_WEIGHTS_PER_VERTEX, compute_skin_xforms, deform_point, deform_vertex,
    invert_mat2d_f64, map_point, mat2d_to_f64, mul_mat2d_f64,
};
pub(crate) use trim::trim_into;

/// `sqrt(dx² + dy²)` in f64, cast once: the same on every platform (libm `hypotf`
/// does not have to match) and no f32 overflow on huge deltas.
pub(crate) fn length(dx: f32, dy: f32) -> f32 {
    (f64::from(dx) * f64::from(dx) + f64::from(dy) * f64::from(dy)).sqrt() as f32
}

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
