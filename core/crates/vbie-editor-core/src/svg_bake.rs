//! SVG import geometry (Call 13): a usvg path baked into root space, quads raised to
//! cubics, closing points merged, centered on its anchors' AABB.

use crate::svg::round;
use usvg::Transform;
use usvg::tiny_skia_path::{self, PathSegment, Point};

/// A path in root space: the anchors' AABB center and its subpaths with ≥ 2 vertices.
pub(crate) struct Baked {
    pub center: [f64; 2],
    pub ts: Transform,
    pub subs: Vec<Sub>,
}

pub(crate) struct Sub {
    pub closed: bool,
    pub verts: Vec<V>,
}

/// An anchor and its absolute handle points (equal to the anchor when straight).
pub(crate) struct V {
    pub at: [f64; 2],
    pub inh: [f64; 2],
    pub out: [f64; 2],
}

impl V {
    fn at(p: [f64; 2]) -> V {
        V {
            at: p,
            inh: p,
            out: p,
        }
    }
}

/// `None` when no subpath keeps ≥ 2 vertices or a value does not fit f32.
pub(crate) fn bake(data: &tiny_skia_path::Path, ts: Transform) -> Option<Baked> {
    let pt = |p: Point| map(ts, p.x, p.y);
    let mut subs: Vec<Sub> = Vec::new();
    for seg in data.segments() {
        if let PathSegment::MoveTo(p) = seg {
            let verts = vec![V::at(pt(p))];
            subs.push(Sub {
                closed: false,
                verts,
            });
            continue;
        }
        match (seg, subs.last_mut().filter(|s| !s.closed)) {
            (PathSegment::LineTo(p), Some(s)) => s.verts.push(V::at(pt(p))),
            (PathSegment::QuadTo(c, p), Some(s)) => {
                // Raised to a cubic: c1 = p0 + 2/3(c − p0), c2 = p + 2/3(c − p).
                let (c, p) = (pt(c), pt(p));
                let lerp = |a: [f64; 2]| {
                    [
                        a[0] + (c[0] - a[0]) * 2.0 / 3.0,
                        a[1] + (c[1] - a[1]) * 2.0 / 3.0,
                    ]
                };
                cubic(s, lerp(s.verts.last()?.at), lerp(p), p);
            }
            (PathSegment::CubicTo(c1, c2, p), Some(s)) => cubic(s, pt(c1), pt(c2), pt(p)),
            (PathSegment::Close, Some(s)) => {
                s.closed = true;
                let same = |a: [f64; 2], b: [f64; 2]| a.map(round) == b.map(round);
                if s.verts.len() > 1 && same(s.verts[0].at, s.verts[s.verts.len() - 1].at) {
                    let last = s.verts.pop()?;
                    s.verts[0].inh = last.inh;
                }
            }
            _ => {}
        }
    }
    subs.retain(|s| s.verts.len() >= 2);
    let anchors = || subs.iter().flat_map(|s| &s.verts).map(|v| v.at);
    let all = || {
        subs.iter()
            .flat_map(|s| &s.verts)
            .flat_map(|v| [v.at, v.inh, v.out])
    };
    // Documents store f32: anything beyond its range counts as not finite.
    if subs.is_empty() || !all().flatten().all(|v| (v as f32).is_finite()) {
        return None;
    }
    let fold = |i: usize, f: fn(f64, f64) -> f64| anchors().map(|a| a[i]).reduce(f);
    let mid = |i| Some(round((fold(i, f64::min)? + fold(i, f64::max)?) / 2.0));
    let center = [mid(0)?, mid(1)?];
    let fits = |v: &V| finite(v.at, center) && finite(v.inh, v.at) && finite(v.out, v.at);
    if !subs.iter().flat_map(|s| &s.verts).all(fits) {
        return None;
    }
    Some(Baked { center, ts, subs })
}

fn cubic(s: &mut Sub, c1: [f64; 2], c2: [f64; 2], p: [f64; 2]) {
    if let Some(last) = s.verts.last_mut() {
        last.out = c1;
    }
    s.verts.push(V {
        at: p,
        inh: c2,
        out: p,
    });
}

/// `p − c` fits f32 (documents store f32): vertices relative to the center, handles to
/// their anchor, gradient points to the center.
pub(crate) fn finite(p: [f64; 2], c: [f64; 2]) -> bool {
    ((p[0] - c[0]) as f32).is_finite() && ((p[1] - c[1]) as f32).is_finite()
}

/// `ts` applied to `(x, y)`, in f64.
pub(crate) fn map(ts: Transform, x: f32, y: f32) -> [f64; 2] {
    let [a, b, c, d, e, f] = [ts.sx, ts.ky, ts.kx, ts.sy, ts.tx, ts.ty].map(f64::from);
    let (x, y) = (f64::from(x), f64::from(y));
    [a * x + c * y + e, b * x + d * y + f]
}

/// `√|det|`: how lengths (stroke widths, dashes, radii) scale under `ts`.
pub(crate) fn scale(ts: Transform) -> f64 {
    let [a, b, c, d] = [ts.sx, ts.ky, ts.kx, ts.sy].map(f64::from);
    (a * d - b * c).abs().sqrt()
}
