//! Path geometry for hit testing and editor queries: tight bounds, flattening,
//! containment and distance (plan Call 8), shared by the runtime's pointer
//! listeners and the editor.

use vbie_draw::{FillRule, Mat2D, Path, Verb};

use crate::NodeView;

/// A point.
pub type P = [f32; 2];

/// Segments per flattened cubic.
// ponytail: fixed subdivision; adaptive flattening if hit tests on huge curves feel off
const STEPS: u32 = 16;

pub(crate) fn map(m: Mat2D, [x, y]: P) -> P {
    let [a, b, c, d, tx, ty] = m.0;
    [a * x + c * y + tx, b * x + d * y + ty]
}

/// One mapped segment; `Line`/`Cubic`/`Close` carry the current point first.
enum Seg {
    Move(P),
    Line(P, P),
    Cubic([P; 4]),
    Close(P),
}

/// The path's segments in `m`'s space. Paths start with a Move; a truncated tail is dropped.
fn walk(path: &Path, m: Mat2D) -> Vec<Seg> {
    let mut pts = path.points.iter().map(|&p| map(m, p));
    let (mut cur, mut start) = ([0.0; 2], [0.0; 2]);
    let mut out = Vec::new();
    for verb in &path.verbs {
        let seg = match verb {
            Verb::Move => match pts.next() {
                Some(p) => {
                    start = p;
                    Seg::Move(p)
                }
                None => break,
            },
            Verb::Line => match pts.next() {
                Some(p) => Seg::Line(cur, p),
                None => break,
            },
            Verb::Cubic => match (pts.next(), pts.next(), pts.next()) {
                (Some(a), Some(b), Some(c)) => Seg::Cubic([cur, a, b, c]),
                _ => break,
            },
            Verb::Close => Seg::Close(cur),
        };
        cur = match seg {
            Seg::Move(p) | Seg::Line(_, p) => p,
            Seg::Cubic(c) => c[3],
            Seg::Close(_) => start,
        };
        out.push(seg);
    }
    out
}

fn cubic_at(c: [P; 4], t: f64) -> P {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    let axis = |i: usize| {
        let v: f64 = c.iter().zip(w).map(|(p, w)| f64::from(p[i]) * w).sum();
        v as f32
    };
    [axis(0), axis(1)]
}

/// Parameters in (0, 1) where the cubic's x or y derivative is zero.
fn extrema(c: [P; 4]) -> Vec<f64> {
    let mut ts = Vec::new();
    for i in 0..2 {
        let [p0, p1, p2, p3] = c.map(|p| f64::from(p[i]));
        let (a, b, d) = (p1 - p0, p2 - p1, p3 - p2);
        // B'(t)/3 = (a - 2b + d)t² + 2(b - a)t + a
        let (qa, qb, qc) = (a - 2.0 * b + d, 2.0 * (b - a), a);
        if qa.abs() < 1e-12 {
            if qb != 0.0 {
                ts.push(-qc / qb);
            }
        } else {
            let disc = qb * qb - 4.0 * qa * qc;
            if disc >= 0.0 {
                let s = disc.sqrt();
                ts.extend([(-qb + s) / (2.0 * qa), (-qb - s) / (2.0 * qa)]);
            }
        }
    }
    ts.retain(|t| *t > 0.0 && *t < 1.0);
    ts
}

/// `[min x, min y, max x, max y]` of the path mapped by `m`, with tight cubic bounds.
pub fn path_aabb(path: &Path, m: Mat2D) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    let mut add = |[x, y]: P| {
        let r = b.get_or_insert([x, y, x, y]);
        *r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
    };
    for seg in walk(path, m) {
        match seg {
            Seg::Move(p) | Seg::Line(_, p) => add(p),
            Seg::Cubic(c) => {
                add(c[3]);
                extrema(c).into_iter().for_each(|t| add(cubic_at(c, t)));
            }
            Seg::Close(_) => {}
        }
    }
    b
}

/// One polyline per contour; closed contours end at their start.
pub fn flatten(path: &Path, m: Mat2D) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    let mut open: Option<Vec<P>> = None;
    for seg in walk(path, m) {
        match seg {
            Seg::Move(p) => out.extend(open.replace(vec![p])),
            Seg::Line(from, p) => open.get_or_insert_with(|| vec![from]).push(p),
            Seg::Cubic(c) => {
                let poly = open.get_or_insert_with(|| vec![c[0]]);
                poly.extend((1..=STEPS).map(|i| cubic_at(c, f64::from(i) / f64::from(STEPS))));
            }
            Seg::Close(from) => {
                let mut poly = open.take().unwrap_or_else(|| vec![from]);
                if let Some(&s) = poly.first() {
                    poly.push(s);
                }
                out.push(poly);
            }
        }
    }
    out.extend(open);
    out
}

/// Inside the contours (each implicitly closed) under `rule`.
pub fn contains(polys: &[Vec<P>], [px, py]: P, rule: FillRule) -> bool {
    let (mut winding, mut crossings) = (0i32, 0u32);
    for poly in polys {
        for (i, a) in poly.iter().enumerate() {
            let b = poly[(i + 1) % poly.len()];
            if (a[1] <= py) != (b[1] <= py) {
                let x = a[0] + (py - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                if x > px {
                    crossings += 1;
                    winding += if b[1] > a[1] { 1 } else { -1 };
                }
            }
        }
    }
    match rule {
        FillRule::NonZero => winding != 0,
        FillRule::EvenOdd => crossings % 2 == 1,
    }
}

/// Distance from `p` to the nearest contour segment (or lone point); infinite when empty.
pub fn distance(polys: &[Vec<P>], p: P) -> f32 {
    let mut best = f32::INFINITY;
    for poly in polys {
        if let [only] = poly.as_slice() {
            best = best.min(segment_distance(p, *only, *only));
        }
        for w in poly.windows(2) {
            best = best.min(segment_distance(p, w[0], w[1]));
        }
    }
    best
}

fn segment_distance([px, py]: P, [ax, ay]: P, [bx, by]: P) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - (ax + t * dx)).hypot(py - (ay + t * dy))
}

/// Whether `n` is hit at `p` (artboard space): inside its fill rule, or within
/// half its stroke (in artboard units) plus `tolerance` of its outline.
pub fn node_hit(n: &NodeView, p: P, tolerance: f32) -> bool {
    let Some(g) = &n.geometry else { return false };
    let polys = flatten(g, n.world);
    let [a, b, c, d, ..] = n.world.0;
    let reach = n.stroke / 2.0 * (a * d - b * c).abs().sqrt() + tolerance;
    n.fill.is_some_and(|r| contains(&polys, p, r)) || distance(&polys, p) <= reach
}

#[cfg(test)]
#[path = "hit_tests.rs"]
mod tests;
