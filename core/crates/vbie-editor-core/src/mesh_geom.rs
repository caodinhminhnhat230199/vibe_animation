//! Bounded alpha-contour tracing, Douglas–Peucker simplification, interior grid generation,
//! ear-clipping triangulation, and constrained Delaunay edge flipping for image meshes (Q7).

use std::collections::HashSet;

use serde::Deserialize;
use vbie_raster::Pixmap;

use crate::EditError;
use crate::mesh_triangulate::{cross, ear_clip, edge_key, flip_delaunay, insert_interior_point};

pub(crate) const MAX_MESH_PART_VERTICES: usize = 512;
const MAX_MESH_TRIANGLES: usize = 8192;
const MAX_CONTOUR_VERTICES: usize = 256;
const ALPHA_THRESHOLD: u8 = 16;
const MIN_AREA: f64 = 4.0;
const BASE_SIMPLIFY_EPS: f64 = 1.5;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MeshDensity {
    Low,
    #[default]
    Medium,
    High,
}

impl MeshDensity {
    pub(crate) fn spacing(self) -> f64 {
        match self {
            Self::Low => 24.0,
            Self::Medium => 16.0,
            Self::High => 10.0,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GeneratedMesh {
    /// Vertex positions in pixel coordinates `0..=width`, `0..=height`.
    pub vertices: Vec<[f32; 2]>,
    pub triangles: Vec<[u16; 3]>,
}

fn bad(msg: impl Into<String>) -> EditError {
    EditError::BadCommand(msg.into())
}

fn signed_area(pts: &[[f64; 2]]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0_f64;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum * 0.5
}

fn dist_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}

fn segments_intersect_proper(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let d1 = cross(a, b, c);
    let d2 = cross(a, b, d);
    let d3 = cross(c, d, a);
    let d4 = cross(c, d, b);
    if ((d1 > 1e-9 && d2 < -1e-9) || (d1 < -1e-9 && d2 > 1e-9))
        && ((d3 > 1e-9 && d4 < -1e-9) || (d3 < -1e-9 && d4 > 1e-9))
    {
        return true;
    }
    let on_seg = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        cross(p, q, r).abs() <= 1e-9
            && r[0] >= p[0].min(q[0]) - 1e-9
            && r[0] <= p[0].max(q[0]) + 1e-9
            && r[1] >= p[1].min(q[1]) - 1e-9
            && r[1] <= p[1].max(q[1]) + 1e-9
    };
    on_seg(a, b, c) || on_seg(a, b, d) || on_seg(c, d, a) || on_seg(c, d, b)
}

fn is_simple_polygon(pts: &[[f64; 2]]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        if (b[0] - a[0]).hypot(b[1] - a[1]) <= 1e-6 {
            return false;
        }
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if segments_intersect_proper(a, b, pts[j], pts[(j + 1) % n]) {
                return false;
            }
        }
    }
    signed_area(pts).abs() >= MIN_AREA
}

/// Traces directed boundary loops on pixel corners `(0..=w) x (0..=h)`.
/// Outer loops have positive signed area (clockwise in y-down); holes have negative area.
fn trace_loops(pixmap: &Pixmap) -> Result<Vec<Vec<[f64; 2]>>, EditError> {
    let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);
    if w < 2 || h < 2 {
        return Err(bad("degenerate image contour"));
    }
    let stride = w + 1;
    let pixels = pixmap.data().as_chunks::<4>().0;
    let solid = |x: isize, y: isize| -> bool {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            return false;
        }
        pixels[y as usize * w + x as usize][3] >= ALPHA_THRESHOLD
    };
    // Bitmask per corner: bit 0=right(+x), 1=down(+y), 2=left(-x), 3=up(-y).
    let mut edges = vec![0u8; stride * (h + 1)];
    for y in 0..h {
        for x in 0..w {
            if !solid(x as isize, y as isize) {
                continue;
            }
            let (xi, yi) = (x as isize, y as isize);
            if !solid(xi, yi - 1) {
                edges[y * stride + x] |= 1;
            }
            if !solid(xi + 1, yi) {
                edges[y * stride + (x + 1)] |= 1 << 1;
            }
            if !solid(xi, yi + 1) {
                edges[(y + 1) * stride + (x + 1)] |= 1 << 2;
            }
            if !solid(xi - 1, yi) {
                edges[(y + 1) * stride + x] |= 1 << 3;
            }
        }
    }
    let max_steps = edges.len().saturating_mul(4);
    let mut loops = Vec::new();
    for start in 0..edges.len() {
        while edges[start] != 0 {
            let mut dir = edges[start].trailing_zeros();
            let mut pos = start;
            let mut ring = Vec::new();
            let mut steps = 0usize;
            loop {
                if steps > max_steps {
                    return Err(bad("open or cyclic image contour"));
                }
                steps += 1;
                edges[pos] &= !(1 << dir);
                ring.push([(pos % stride) as f64, (pos / stride) as f64]);
                pos = match dir {
                    0 => pos + 1,
                    1 => pos + stride,
                    2 => pos
                        .checked_sub(1)
                        .ok_or_else(|| bad("open image contour"))?,
                    _ => pos
                        .checked_sub(stride)
                        .ok_or_else(|| bad("open image contour"))?,
                };
                if pos == start {
                    break;
                }
                let next = [3, 0, 1]
                    .into_iter()
                    .map(|turn| (dir + turn) % 4)
                    .find(|t| edges[pos] & (1 << t) != 0)
                    .ok_or_else(|| bad("open image contour"))?;
                dir = next;
            }
            if ring.len() >= 3 {
                loops.push(ring);
            }
        }
    }
    Ok(loops)
}

fn dp_open(pts: &[[f64; 2]], eps: f64) -> Vec<[f64; 2]> {
    let n = pts.len();
    if n <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((lo, hi)) = stack.pop() {
        if hi <= lo + 1 {
            continue;
        }
        let mut best_d = -1.0_f64;
        let mut best_i = lo;
        for (i, &p) in pts.iter().enumerate().take(hi).skip(lo + 1) {
            let d = dist_to_segment(p, pts[lo], pts[hi]);
            if d > best_d {
                best_d = d;
                best_i = i;
            }
        }
        if best_d > eps {
            keep[best_i] = true;
            stack.push((lo, best_i));
            stack.push((best_i, hi));
        }
    }
    pts.iter()
        .enumerate()
        .filter_map(|(i, &p)| keep[i].then_some(p))
        .collect()
}

fn simplify_closed(ring: &[[f64; 2]], eps: f64) -> Vec<[f64; 2]> {
    let n = ring.len();
    if n <= 4 {
        return ring.to_vec();
    }
    let mut far_i = 1;
    let mut far_d = -1.0_f64;
    for (i, &p) in ring.iter().enumerate().skip(1) {
        let d = (p[0] - ring[0][0]).hypot(p[1] - ring[0][1]);
        if d > far_d {
            far_d = d;
            far_i = i;
        }
    }
    let mut first = dp_open(&ring[..=far_i], eps);
    let mut second_in = ring[far_i..].to_vec();
    second_in.push(ring[0]);
    let mut second = dp_open(&second_in, eps);
    first.pop();
    second.pop();
    first.extend(second);
    // Drop near-collinear consecutive vertices.
    let mut out = Vec::with_capacity(first.len());
    let m = first.len();
    for i in 0..m {
        let prev = first[(i + m - 1) % m];
        let curr = first[i];
        let next = first[(i + 1) % m];
        if dist_to_segment(curr, prev, next) > 1e-4 {
            out.push(curr);
        }
    }
    out
}

fn point_in_polygon(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x_cross = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x_cross {
                inside = !inside;
            }
        }
    }
    inside
}

/// Generates a solid constrained-Delaunay triangle mesh covering `pixmap`'s opaque silhouette.
pub(crate) fn build_mesh_from_pixmap(
    pixmap: &Pixmap,
    density: MeshDensity,
) -> Result<GeneratedMesh, EditError> {
    let loops = trace_loops(pixmap)?;
    if loops.iter().any(|ring| signed_area(ring) < 0.0) {
        return Err(bad(
            "image contour contains a hole; mesh_image_part requires a solid silhouette without holes",
        ));
    }
    // Pick the single largest solid silhouette; smaller detached specks are ignored.
    let Some(outer) = loops
        .into_iter()
        .filter(|r| signed_area(r) >= MIN_AREA)
        .max_by(|a, b| signed_area(a).total_cmp(&signed_area(b)))
    else {
        return Err(bad("degenerate image contour"));
    };
    // Refuse pinched/bow-tie silhouettes where one loop visits the same corner twice.
    let mut visited = HashSet::with_capacity(outer.len());
    for &[x, y] in &outer {
        if !visited.insert((x as i64, y as i64)) {
            return Err(bad("image contour is pinched or self-touching"));
        }
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for &[x, y] in &outer {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    if max_x - min_x < 2.0 || max_y - min_y < 2.0 {
        return Err(bad("degenerate image contour"));
    }

    let mut contour = None;
    for eps in [BASE_SIMPLIFY_EPS, 0.75, 0.35, 0.0] {
        let cand = simplify_closed(&outer, eps);
        if is_simple_polygon(&cand) && cand.len() <= MAX_CONTOUR_VERTICES {
            contour = Some(cand);
            break;
        }
    }
    if contour.is_none() {
        for eps in [2.5, 4.0, 6.0, 9.0, 14.0, 22.0] {
            let cand = simplify_closed(&outer, eps);
            if is_simple_polygon(&cand) && cand.len() <= MAX_CONTOUR_VERTICES {
                contour = Some(cand);
                break;
            }
        }
    }
    let Some(mut contour) = contour else {
        return Err(bad("image contour is too complex or degenerate to mesh"));
    };
    let area_spacing =
        (((max_x - min_x) * (max_y - min_y)) / MAX_MESH_PART_VERTICES as f64).sqrt() * 0.7;
    let mut spacing = density.spacing().max(area_spacing);
    // Subdivide long straight boundary edges so limbs and ribbons bend smoothly instead of pinching.
    let mut subdivided = Vec::with_capacity(contour.len());
    let n = contour.len();
    for i in 0..n {
        let a = contour[i];
        let b = contour[(i + 1) % n];
        subdivided.push(a);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let segs = ((len / spacing).ceil() as usize).max(1);
        let room = MAX_CONTOUR_VERTICES.saturating_sub(subdivided.len() + (n - i - 1));
        let steps = segs.saturating_sub(1).min(room);
        for s in 1..=steps {
            let t = s as f64 / (steps + 1) as f64;
            subdivided.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    if subdivided.len() <= MAX_CONTOUR_VERTICES {
        contour = subdivided;
    }
    let boundary_n = contour.len();
    let mut verts = contour;
    let mut tris = ear_clip(&verts)?;
    let constrained: HashSet<(u16, u16)> = (0..boundary_n)
        .map(|i| edge_key(i as u16, ((i + 1) % boundary_n) as u16))
        .collect();

    let room = MAX_MESH_PART_VERTICES.saturating_sub(boundary_n);
    let mut interior = Vec::new();
    if room > 0 {
        for _ in 0..20 {
            interior.clear();
            let mut overflowed = false;
            let margin = spacing * 0.35;
            let mut y = min_y + spacing * 0.5;
            'grid: while y < max_y - margin * 0.5 {
                let mut x = min_x + spacing * 0.5;
                while x < max_x - margin * 0.5 {
                    let p = [x, y];
                    if point_in_polygon(p, &verts[..boundary_n]) {
                        let min_d = (0..boundary_n)
                            .map(|i| dist_to_segment(p, verts[i], verts[(i + 1) % boundary_n]))
                            .fold(f64::INFINITY, f64::min);
                        if min_d >= margin {
                            interior.push(p);
                            if interior.len() > room {
                                overflowed = true;
                                break 'grid;
                            }
                        }
                    }
                    x += spacing;
                }
                y += spacing;
            }
            if !overflowed {
                break;
            }
            spacing *= 1.25;
        }
        if interior.len() > room {
            let len = interior.len();
            interior = (0..room).map(|i| interior[i * len / room]).collect();
        }
    }

    for p in interior {
        let idx = verts.len() as u16;
        verts.push(p);
        if !insert_interior_point(&verts, &mut tris, &constrained, idx) {
            verts.pop();
        }
    }
    flip_delaunay(&verts, &mut tris, &constrained);
    tris.retain(|&[a, b, c]| cross(verts[a as usize], verts[b as usize], verts[c as usize]) > 1e-6);
    if tris.is_empty() || tris.len() > MAX_MESH_TRIANGLES {
        return Err(bad("mesh triangle count out of bounds"));
    }
    Ok(GeneratedMesh {
        vertices: verts
            .into_iter()
            .map(|[x, y]| [x as f32, y as f32])
            .collect(),
        triangles: tris,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixmap_from(w: u32, h: u32, fill: impl Fn(u32, u32) -> bool) -> Pixmap {
        let mut p = Pixmap::new(w, h).unwrap();
        let px = p.data_mut().as_chunks_mut::<4>().0;
        for y in 0..h {
            for x in 0..w {
                if fill(x, y) {
                    px[(y * w + x) as usize] = [255, 80, 120, 255];
                }
            }
        }
        p
    }

    #[test]
    fn meshes_convex_and_concave_shapes_within_limits() {
        let convex = pixmap_from(80, 40, |x, y| (8..72).contains(&x) && (8..32).contains(&y));
        let m = build_mesh_from_pixmap(&convex, MeshDensity::Medium).unwrap();
        assert!(m.vertices.len() <= MAX_MESH_PART_VERTICES);
        assert!(m.triangles.len() >= 2 && m.triangles.len() <= MAX_MESH_TRIANGLES);
        assert!(
            m.triangles
                .iter()
                .all(|t| t.iter().all(|&i| (i as usize) < m.vertices.len()))
        );

        // Concave L-shape.
        let l_shape = pixmap_from(80, 80, |x, y| {
            ((8..30).contains(&x) && (8..72).contains(&y))
                || ((8..72).contains(&x) && (50..72).contains(&y))
        });
        let lm = build_mesh_from_pixmap(&l_shape, MeshDensity::High).unwrap();
        assert!(lm.vertices.len() > 6 && lm.vertices.len() <= MAX_MESH_PART_VERTICES);
        assert!(lm.triangles.len() >= 4);
    }

    #[test]
    fn refuses_holes_and_degenerate_silhouettes() {
        let ring = pixmap_from(64, 64, |x, y| {
            let d = (x as f32 - 32.0).hypot(y as f32 - 32.0);
            (12.0..=26.0).contains(&d)
        });
        let err = build_mesh_from_pixmap(&ring, MeshDensity::Medium).unwrap_err();
        assert!(err.to_string().contains("hole"), "got: {err}");

        let line = pixmap_from(32, 32, |x, y| y == 10 && (4..28).contains(&x));
        assert!(build_mesh_from_pixmap(&line, MeshDensity::Medium).is_err());

        let speck = pixmap_from(16, 16, |x, y| x == 8 && y == 8);
        assert!(build_mesh_from_pixmap(&speck, MeshDensity::Medium).is_err());
    }

    #[test]
    fn caps_vertex_count_on_large_high_density_image() {
        let large = pixmap_from(320, 320, |x, y| {
            let dx = x as f32 - 160.0;
            let dy = y as f32 - 160.0;
            dx * dx + dy * dy <= 140.0 * 140.0
        });
        let m = build_mesh_from_pixmap(&large, MeshDensity::High).unwrap();
        assert!(m.vertices.len() <= MAX_MESH_PART_VERTICES);
        assert!(m.triangles.len() <= MAX_MESH_TRIANGLES);
    }

    #[test]
    fn refuses_pinched_bowtie_and_inserts_diagonal_interior_points() {
        // Two squares touching at one diagonal corner (16, 16) form a pinched figure-8 contour.
        let bowtie = pixmap_from(32, 32, |x, y| {
            ((4..16).contains(&x) && (4..16).contains(&y))
                || ((16..28).contains(&x) && (16..28).contains(&y))
        });
        let err = build_mesh_from_pixmap(&bowtie, MeshDensity::Medium).unwrap_err();
        assert!(err.to_string().contains("pinched"), "got: {err}");

        // Direct diagonal insertion test: point (10, 10) lies right on the diagonal of [0,0]-[20,20].
        let verts = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 20.0],
            [0.0, 20.0],
            [10.0, 10.0],
        ];
        let mut tris = vec![[0, 1, 2], [0, 2, 3]];
        let constrained: HashSet<(u16, u16)> =
            [(0, 1), (1, 2), (2, 3), (0, 3)].into_iter().collect();
        assert!(insert_interior_point(&verts, &mut tris, &constrained, 4));
        assert_eq!(tris.len(), 4);
    }
}
