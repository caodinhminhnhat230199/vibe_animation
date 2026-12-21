//! Ear-clipping triangulation, interior point insertion, and deterministic constrained Delaunay
//! edge flipping for `mesh_geom.rs` (Q7).

use std::collections::{HashMap, HashSet};

use crate::EditError;

pub(crate) fn cross(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

pub(crate) fn edge_key(a: u16, b: u16) -> (u16, u16) {
    (a.min(b), a.max(b))
}

pub(crate) fn ear_clip(poly: &[[f64; 2]]) -> Result<Vec<[u16; 3]>, EditError> {
    let n = poly.len();
    if n < 3 {
        return Err(EditError::BadCommand("degenerate image contour".into()));
    }
    let mut rem: Vec<usize> = (0..n).collect();
    let mut tris = Vec::with_capacity(n - 2);
    let mut guard = n.saturating_mul(n).saturating_add(16);
    while rem.len() > 3 {
        if guard == 0 {
            return Err(EditError::BadCommand(
                "could not triangulate image contour".into(),
            ));
        }
        guard -= 1;
        let len = rem.len();
        let mut clipped = false;
        for i in 0..len {
            let ia = rem[(i + len - 1) % len];
            let ib = rem[i];
            let ic = rem[(i + 1) % len];
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            if cross(a, b, c) <= 1e-6 {
                continue;
            }
            let any_inside = rem.iter().copied().any(|k| {
                k != ia
                    && k != ib
                    && k != ic
                    && cross(a, b, poly[k]) >= -1e-9
                    && cross(b, c, poly[k]) >= -1e-9
                    && cross(c, a, poly[k]) >= -1e-9
            });
            if !any_inside {
                tris.push([ia as u16, ib as u16, ic as u16]);
                rem.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            return Err(EditError::BadCommand(
                "could not triangulate image contour".into(),
            ));
        }
    }
    tris.push([rem[0] as u16, rem[1] as u16, rem[2] as u16]);
    Ok(tris)
}

fn in_circle(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> f64 {
    let (ax, ay) = (a[0] - d[0], a[1] - d[1]);
    let (bx, by) = (b[0] - d[0], b[1] - d[1]);
    let (cx, cy) = (c[0] - d[0], c[1] - d[1]);
    let (al, bl, cl) = (ax * ax + ay * ay, bx * bx + by * by, cx * cx + cy * cy);
    al * (bx * cy - by * cx) - bl * (ax * cy - ay * cx) + cl * (ax * by - ay * bx)
}

pub(crate) fn insert_interior_point(
    verts: &[[f64; 2]],
    tris: &mut Vec<[u16; 3]>,
    constrained: &HashSet<(u16, u16)>,
    p_idx: u16,
) -> bool {
    let p = verts[p_idx as usize];
    for t_idx in 0..tris.len() {
        let [a, b, c] = tris[t_idx];
        let (pa, pb, pc) = (verts[a as usize], verts[b as usize], verts[c as usize]);
        let (c0, c1, c2) = (cross(pa, pb, p), cross(pb, pc, p), cross(pc, pa, p));
        if c0 > 1e-6 && c1 > 1e-6 && c2 > 1e-6 {
            tris[t_idx] = [a, b, p_idx];
            tris.push([b, c, p_idx]);
            tris.push([c, a, p_idx]);
            return true;
        }
        // Handle a grid point landing squarely on a shared unconstrained internal edge (2 -> 4 split).
        let edges = [
            (a, b, c, c0, c1, c2),
            (b, c, a, c1, c2, c0),
            (c, a, b, c2, c0, c1),
        ];
        for (ea, eb, ec, ce, c_next, c_prev) in edges {
            if ce.abs() <= 1e-6
                && c_next > 1e-6
                && c_prev > 1e-6
                && !constrained.contains(&edge_key(ea, eb))
            {
                let adj = tris.iter().enumerate().find_map(|(j, &[x, y, z])| {
                    if j == t_idx {
                        return None;
                    }
                    if x == eb && y == ea {
                        Some((j, z))
                    } else if y == eb && z == ea {
                        Some((j, x))
                    } else if z == eb && x == ea {
                        Some((j, y))
                    } else {
                        None
                    }
                });
                if let Some((tj, ed)) = adj {
                    tris[t_idx] = [ea, p_idx, ec];
                    tris[tj] = [eb, p_idx, ed];
                    tris.push([p_idx, eb, ec]);
                    tris.push([p_idx, ea, ed]);
                    return true;
                }
            }
        }
    }
    false
}

pub(crate) fn flip_delaunay(
    verts: &[[f64; 2]],
    tris: &mut [[u16; 3]],
    constrained: &HashSet<(u16, u16)>,
) {
    let max_flips = tris.len().saturating_mul(8);
    let mut flips = 0usize;
    let mut edge_to_tri: HashMap<(u16, u16), (usize, u16)> = HashMap::with_capacity(tris.len() * 3);
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        edge_to_tri.insert((a, b), (ti, c));
        edge_to_tri.insert((b, c), (ti, a));
        edge_to_tri.insert((c, a), (ti, b));
    }
    let mut queue: Vec<(u16, u16)> = edge_to_tri
        .keys()
        .copied()
        .filter(|&(a, b)| a < b && !constrained.contains(&(a, b)))
        .collect();
    // Sort so flip order (and therefore triangle output) is deterministic across runs.
    queue.sort_unstable();
    while let Some((a, b)) = queue.pop() {
        if flips >= max_flips {
            break;
        }
        if constrained.contains(&edge_key(a, b)) {
            continue;
        }
        let Some(&(ti, c)) = edge_to_tri.get(&(a, b)) else {
            continue;
        };
        let Some(&(tj, d)) = edge_to_tri.get(&(b, a)) else {
            continue;
        };
        if ti == tj || d == c {
            continue;
        }
        let (pa, pb, pc, pd) = (
            verts[a as usize],
            verts[b as usize],
            verts[c as usize],
            verts[d as usize],
        );
        let span = (pb[0] - pa[0])
            .abs()
            .max((pb[1] - pa[1]).abs())
            .max((pc[0] - pd[0]).abs())
            .max((pc[1] - pd[1]).abs())
            .max(1.0);
        let tol = 1e-9 * span * span * span * span;
        if in_circle(pa, pb, pc, pd) <= tol
            || cross(pc, pd, pb) <= 1e-6
            || cross(pd, pc, pa) <= 1e-6
        {
            continue;
        }
        for &(u, v) in &[(a, b), (b, c), (c, a), (b, a), (a, d), (d, b)] {
            edge_to_tri.remove(&(u, v));
        }
        tris[ti] = [c, d, b];
        tris[tj] = [d, c, a];
        for (idx, &[x, y, z]) in [(ti, &tris[ti]), (tj, &tris[tj])] {
            edge_to_tri.insert((x, y), (idx, z));
            edge_to_tri.insert((y, z), (idx, x));
            edge_to_tri.insert((z, x), (idx, y));
        }
        for (u, v) in [(c, b), (b, d), (d, a), (a, c)] {
            queue.push(edge_key(u, v));
        }
        flips += 1;
    }
}
