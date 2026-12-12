use super::*;

fn path(verbs: &[Verb], points: &[P]) -> Path {
    Path {
        verbs: verbs.to_vec(),
        points: points.to_vec(),
    }
}

#[test]
fn aabb_maps_and_handles_empty_paths() {
    let r = Path::rect(10.0, 4.0);
    let m = Mat2D::from_trs(100.0, 50.0, 0.0, 2.0, 1.0);
    assert_eq!(path_aabb(&r, m), Some([90.0, 48.0, 110.0, 52.0]));
    assert_eq!(path_aabb(&Path::default(), Mat2D::IDENTITY), None);
    // A truncated cubic is dropped; the Move still counts.
    let cut = path(&[Verb::Move, Verb::Cubic], &[[1.0, 2.0], [3.0, 4.0]]);
    assert_eq!(path_aabb(&cut, Mat2D::IDENTITY), Some([1.0, 2.0, 1.0, 2.0]));
}

#[test]
fn aabb_takes_cubic_extrema() {
    // Arch from (0,0) to (10,0) peaking at y = 7.5; its x derivative is linear in t.
    let arch = path(
        &[Verb::Move, Verb::Cubic],
        &[[0.0, 0.0], [0.0, 10.0], [10.0, 10.0], [10.0, 0.0]],
    );
    let b = path_aabb(&arch, Mat2D::IDENTITY).unwrap();
    assert_eq!([b[0], b[1], b[2]], [0.0, 0.0, 10.0]);
    assert!((b[3] - 7.5).abs() < 1e-5);
}

#[test]
fn flatten_closes_and_reopens_contours() {
    let p = path(
        &[Verb::Move, Verb::Line, Verb::Close, Verb::Line, Verb::Cubic],
        &[
            [0.0, 0.0],
            [4.0, 0.0],
            [0.0, 4.0],
            [1.0, 1.0],
            [2.0, 2.0],
            [3.0, 3.0],
        ],
    );
    let polys = flatten(&p, Mat2D::IDENTITY);
    assert_eq!(polys[0], [[0.0, 0.0], [4.0, 0.0], [0.0, 0.0]]);
    assert_eq!(polys[1][..2], [[0.0, 0.0], [0.0, 4.0]]);
    assert_eq!(polys[1].len(), 2 + STEPS as usize);
    assert_eq!(polys[1].last(), Some(&[3.0, 3.0]));
    let lone = flatten(&path(&[Verb::Close], &[]), Mat2D::IDENTITY);
    assert_eq!(lone, [vec![[0.0, 0.0], [0.0, 0.0]]]);
}

#[test]
fn contains_by_rule() {
    // Two nested squares with the same winding: a hole only under even-odd.
    let mut p = Path::rect(20.0, 20.0);
    let inner = Path::rect(10.0, 10.0);
    p.verbs.extend(&inner.verbs);
    p.points.extend(&inner.points);
    let polys = flatten(&p, Mat2D::IDENTITY);
    assert!(contains(&polys, [0.0, 0.0], FillRule::NonZero));
    assert!(!contains(&polys, [0.0, 0.0], FillRule::EvenOdd));
    assert!(contains(&polys, [8.0, 0.0], FillRule::EvenOdd));
    assert!(!contains(&polys, [11.0, 0.0], FillRule::NonZero));
}

#[test]
fn distance_to_segments_and_points() {
    let polys = vec![vec![[0.0, 0.0], [10.0, 0.0]], vec![[20.0, 20.0]]];
    assert_eq!(distance(&polys, [5.0, 3.0]), 3.0);
    assert_eq!(distance(&polys, [-4.0, 3.0]), 5.0);
    assert_eq!(distance(&polys, [20.0, 23.0]), 3.0);
    assert_eq!(distance(&[], [0.0, 0.0]), f32::INFINITY);
}

#[test]
fn node_hit_matches_the_editor_rule() {
    let mut n = NodeView {
        id: 1,
        world: Mat2D::IDENTITY,
        geometry: Some(std::borrow::Cow::Owned(Path::rect(40.0, 40.0))),
        fill: None,
        stroke: 10.0,
    };
    assert!(!node_hit(&n, [0.0, 0.0], 0.0));
    assert!(node_hit(&n, [22.0, 0.0], 0.0));
    assert!(!node_hit(&n, [26.0, 0.0], 0.0));
    n.fill = Some(FillRule::NonZero);
    assert!(node_hit(&n, [0.0, 0.0], 0.0));
    n.geometry = None;
    assert!(!node_hit(&n, [0.0, 0.0], 0.0));
}
