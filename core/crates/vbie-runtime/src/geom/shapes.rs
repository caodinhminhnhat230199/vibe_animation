use vbie_draw::{Path, Verb};

/// 4/3 · (√2 − 1): cubic control offset for a quarter circle.
pub(crate) const KAPPA: f32 = 0.552_284_8;

/// Cap on polygon/star points so a hostile file cannot force a huge allocation.
const MAX_POINTS: u32 = 1024;

pub(crate) struct PathVertex {
    pub x: f32,
    pub y: f32,
    pub in_x: f32,
    pub in_y: f32,
    pub out_x: f32,
    pub out_y: f32,
    pub cubic: bool,
}

/// Unit vector from `from` to `to` and the distance, or `None` when they coincide.
fn dir(from: [f32; 2], to: [f32; 2]) -> Option<([f32; 2], f32)> {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    // f64 so the length matches across platforms (libm `hypotf` does not have to); cast once.
    let len = (f64::from(dx) * f64::from(dx) + f64::from(dy) * f64::from(dy)).sqrt() as f32;
    (len > 0.0 && len.is_finite()).then(|| ([dx / len, dy / len], len))
}

/// Closed polygon with each corner rounded by a cubic of radius `radius` (clamped per corner).
pub(crate) fn rounded_polygon(vertices: &[[f32; 2]], radius: f32) -> Path {
    let n = vertices.len();
    let mut path = Path::default();
    if n == 0 {
        return path;
    }
    if radius <= 0.0 {
        for (i, v) in vertices.iter().enumerate() {
            path.verbs
                .push(if i == 0 { Verb::Move } else { Verb::Line });
            path.points.push(*v);
        }
        path.verbs.push(Verb::Close);
        return path;
    }
    // Per vertex: (A, B) entry/exit points, or None when the corner is sharp.
    let corners: Vec<Option<([f32; 2], [f32; 2])>> = (0..n)
        .map(|i| {
            let v = vertices[i];
            let (u_prev, l_prev) = dir(v, vertices[(i + n - 1) % n])?;
            let (u_next, l_next) = dir(v, vertices[(i + 1) % n])?;
            let d = radius.min(l_prev / 2.0).min(l_next / 2.0);
            (d > 0.0).then(|| {
                (
                    [v[0] + u_prev[0] * d, v[1] + u_prev[1] * d],
                    [v[0] + u_next[0] * d, v[1] + u_next[1] * d],
                )
            })
        })
        .collect();
    let curve = |path: &mut Path, i: usize, (a, b): ([f32; 2], [f32; 2])| {
        let v = vertices[i];
        path.verbs.push(Verb::Cubic);
        path.points
            .push([a[0] + (v[0] - a[0]) * KAPPA, a[1] + (v[1] - a[1]) * KAPPA]);
        path.points
            .push([b[0] + (v[0] - b[0]) * KAPPA, b[1] + (v[1] - b[1]) * KAPPA]);
        path.points.push(b);
    };
    path.verbs.push(Verb::Move);
    path.points.push(corners[0].map_or(vertices[0], |c| c.1));
    for i in (1..n).chain([0]) {
        match corners[i] {
            Some(c) => {
                path.verbs.push(Verb::Line);
                path.points.push(c.0);
                curve(&mut path, i, c);
            }
            None if i != 0 => {
                path.verbs.push(Verb::Line);
                path.points.push(vertices[i]);
            }
            None => {}
        }
    }
    path.verbs.push(Verb::Close);
    path
}

pub(crate) fn rect(width: f32, height: f32, corner_radius: f32) -> Path {
    let (hw, hh) = (width / 2.0, height / 2.0);
    rounded_polygon(&[[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]], corner_radius)
}

pub(crate) fn ellipse(width: f32, height: f32) -> Path {
    let (rx, ry) = (width / 2.0, height / 2.0);
    let (kx, ky) = (KAPPA * rx, KAPPA * ry);
    let mut path = Path {
        verbs: vec![Verb::Move],
        points: vec![[0.0, -ry]],
    };
    let cubics = [
        [[kx, -ry], [rx, -ky], [rx, 0.0]],
        [[rx, ky], [kx, ry], [0.0, ry]],
        [[-kx, ry], [-rx, ky], [-rx, 0.0]],
        [[-rx, -ky], [-kx, -ry], [0.0, -ry]],
    ];
    for c in cubics {
        path.verbs.push(Verb::Cubic);
        path.points.extend(c);
    }
    path.verbs.push(Verb::Close);
    path
}

/// Point on the ellipse (rx, ry) scaled by `scale`, at `angle` radians; f64 math, cast once.
fn on_ellipse(rx: f32, ry: f32, scale: f32, angle: f64) -> [f32; 2] {
    let s = f64::from(scale);
    [
        (f64::from(rx) * s * angle.cos()) as f32,
        (f64::from(ry) * s * angle.sin()) as f32,
    ]
}

pub(crate) fn polygon(width: f32, height: f32, points: u32, corner_radius: f32) -> Path {
    let n = points.clamp(3, MAX_POINTS);
    let (rx, ry) = (width / 2.0, height / 2.0);
    let vs: Vec<[f32; 2]> = (0..n)
        .map(|i| {
            let a =
                -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * f64::from(i) / f64::from(n);
            on_ellipse(rx, ry, 1.0, a)
        })
        .collect();
    rounded_polygon(&vs, corner_radius)
}

pub(crate) fn star(
    width: f32,
    height: f32,
    points: u32,
    inner_radius: f32,
    corner_radius: f32,
) -> Path {
    let n = points.clamp(3, MAX_POINTS);
    let (rx, ry) = (width / 2.0, height / 2.0);
    let vs: Vec<[f32; 2]> = (0..2 * n)
        .map(|j| {
            let a =
                -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * f64::from(j) / f64::from(n);
            on_ellipse(rx, ry, if j % 2 == 0 { 1.0 } else { inner_radius }, a)
        })
        .collect();
    rounded_polygon(&vs, corner_radius)
}

/// Segment `a → b`: a line when both are straight, else a cubic with the vertices' handles.
fn segment(path: &mut Path, a: &PathVertex, b: &PathVertex) {
    if !a.cubic && !b.cubic {
        path.verbs.push(Verb::Line);
        path.points.push([b.x, b.y]);
        return;
    }
    path.verbs.push(Verb::Cubic);
    path.points.push(if a.cubic {
        [a.x + a.out_x, a.y + a.out_y]
    } else {
        [a.x, a.y]
    });
    path.points.push(if b.cubic {
        [b.x + b.in_x, b.y + b.in_y]
    } else {
        [b.x, b.y]
    });
    path.points.push([b.x, b.y]);
}

pub(crate) fn points_path(vertices: &[PathVertex], closed: bool) -> Path {
    let mut path = Path::default();
    let (Some(first), Some(last)) = (vertices.first(), vertices.last()) else {
        return path;
    };
    if vertices.len() < 2 {
        return path;
    }
    path.verbs.push(Verb::Move);
    path.points.push([first.x, first.y]);
    for w in vertices.windows(2) {
        segment(&mut path, &w[0], &w[1]);
    }
    if closed {
        if last.cubic || first.cubic {
            segment(&mut path, last, first);
        }
        path.verbs.push(Verb::Close);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::dump;

    #[test]
    fn dir_length_is_f64_sqrt_cast_once() {
        // Determinism: not libm `hypotf`, whose rounding is platform-defined.
        for (dx, dy) in [
            (3.0f32, 4.0f32),
            (1e-3, 7.25),
            (123.456, -0.001),
            (1e19, 1e19),
        ] {
            let want = (f64::from(dx) * f64::from(dx) + f64::from(dy) * f64::from(dy)).sqrt();
            let (_, len) = dir([0.0, 0.0], [dx, dy]).unwrap();
            assert_eq!(len.to_bits(), (want as f32).to_bits(), "{dx} {dy}");
        }
        assert!(dir([-3e38, 0.0], [3e38, 0.0]).is_none()); // dx overflows
    }

    fn close(p: &Path, want: &[(f32, f32)]) {
        assert_eq!(p.points.len(), want.len());
        for (g, w) in p.points.iter().zip(want) {
            assert!(
                (g[0] - w.0).abs() < 1e-3 && (g[1] - w.1).abs() < 1e-3,
                "{g:?} vs {w:?}"
            );
        }
    }

    #[test]
    fn rect_without_radius_is_path_rect() {
        assert_eq!(rect(100., 50., 0.), Path::rect(100., 50.));
    }

    #[test]
    fn rounded_rect_points() {
        assert_eq!(
            dump(rect(100., 50., 10.)),
            "DEFINE_PATH 1 M -40.000 -25.000 L 40.000 -25.000 C 45.523 -25.000 50.000 -20.523 50.000 -15.000 L 50.000 15.000 C 50.000 20.523 45.523 25.000 40.000 25.000 L -40.000 25.000 C -45.523 25.000 -50.000 20.523 -50.000 15.000 L -50.000 -15.000 C -50.000 -20.523 -45.523 -25.000 -40.000 -25.000 Z\n"
        );
    }

    #[test]
    fn rect_radius_clamps_to_half_side() {
        assert!(
            dump(rect(100., 50., 100.))
                .starts_with("DEFINE_PATH 1 M -25.000 -25.000 L 25.000 -25.000 C")
        );
    }

    #[test]
    fn ellipse_points() {
        assert_eq!(
            dump(ellipse(100., 50.)),
            "DEFINE_PATH 1 M 0.000 -25.000 C 27.614 -25.000 50.000 -13.807 50.000 0.000 C 50.000 13.807 27.614 25.000 0.000 25.000 C -27.614 25.000 -50.000 13.807 -50.000 0.000 C -50.000 -13.807 -27.614 -25.000 0.000 -25.000 Z\n"
        );
    }

    #[test]
    fn polygon_triangle() {
        assert_eq!(
            dump(polygon(100., 100., 3, 0.)),
            "DEFINE_PATH 1 M 0.000 -50.000 L 43.301 25.000 L -43.301 25.000 Z\n"
        );
        assert_eq!(polygon(100., 100., 1, 0.), polygon(100., 100., 3, 0.));
    }

    #[test]
    fn polygon_pentagon_vertices() {
        let p = polygon(100., 100., 5, 0.);
        close(
            &p,
            &[
                (0., -50.),
                (47.553, -15.451),
                (29.389, 40.451),
                (-29.389, 40.451),
                (-47.553, -15.451),
            ],
        );
    }

    #[test]
    fn star_vertices() {
        let p = star(100., 100., 5, 0.5, 0.);
        assert_eq!(p.points.len(), 10);
        close(
            &Path {
                verbs: vec![],
                points: p.points[..4].to_vec(),
            },
            &[
                (0., -50.),
                (14.695, -20.225),
                (47.553, -15.451),
                (23.776, 7.725),
            ],
        );
    }

    #[test]
    fn rounded_polygon_is_cubic_per_corner() {
        let p = polygon(100., 100., 6, 4.);
        let mut want = vec![Verb::Move];
        for _ in 0..6 {
            want.extend([Verb::Line, Verb::Cubic]);
        }
        want.push(Verb::Close);
        assert_eq!(p.verbs, want);
    }

    #[test]
    fn points_path_mixed() {
        let v = |x, y, cubic, in_x, out_y| PathVertex {
            x,
            y,
            in_x,
            in_y: 0.,
            out_x: 0.,
            out_y,
            cubic,
        };
        let vs = [
            v(0., 0., false, 0., 0.),
            v(100., 0., true, -30., 30.),
            v(100., 100., false, 0., 0.),
        ];
        let open = "DEFINE_PATH 1 M 0.000 0.000 C 0.000 0.000 70.000 0.000 100.000 0.000 C 100.000 30.000 100.000 100.000 100.000 100.000";
        assert_eq!(dump(points_path(&vs, false)), format!("{open}\n"));
        assert_eq!(dump(points_path(&vs, true)), format!("{open} Z\n"));
        assert!(points_path(&vs[..1], false).verbs.is_empty());
    }

    #[test]
    fn points_are_clamped() {
        assert_eq!(polygon(100., 100., u32::MAX, 0.).points.len(), 1024);
        assert_eq!(star(100., 100., u32::MAX, 0.5, 0.).points.len(), 2048);
    }

    #[test]
    fn sharp_vertex_zero_has_no_closing_curve() {
        let p = rounded_polygon(&[[0., 0.], [0., 0.], [10., 0.], [10., 10.]], 2.);
        assert_eq!(p.points[0], [0., 0.]);
        let n = p.verbs.len();
        assert_eq!(p.verbs[n - 1], Verb::Close);
        assert_eq!(p.verbs[n - 2], Verb::Cubic);
        assert_eq!(p.verbs[..3], [Verb::Move, Verb::Line, Verb::Line]);
        assert_eq!(p.verbs.iter().filter(|v| **v == Verb::Cubic).count(), 2);
    }

    #[test]
    fn points_path_closed_cubic_closing_segment() {
        let v = |x, cubic| PathVertex {
            x,
            y: 0.,
            in_x: 1.,
            in_y: 0.,
            out_x: 1.,
            out_y: 0.,
            cubic,
        };
        let p = points_path(&[v(0., true), v(10., false)], true);
        assert_eq!(p.verbs, [Verb::Move, Verb::Cubic, Verb::Cubic, Verb::Close]);
        assert_eq!(p.points.len(), 7);
    }
}
