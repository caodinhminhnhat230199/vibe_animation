//! Simplify pixel-edge contours and fit bounded cubic handles between gentle turns.

use std::fmt::Write;

type Point = [f32; 2];
const MIN_AREA: f32 = 4.0;
const TOLERANCE_SQ: f32 = 1.5 * 1.5;
const MAX_HANDLE_OFFSET: f32 = 1.0;

fn offset(from: Point, to: Point) -> Point {
    [to[0] - from[0], to[1] - from[1]]
}

fn dot(a: Point, b: Point) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn segment_distance_sq(point: Point, from: Point, to: Point) -> f32 {
    let along = offset(from, to);
    let delta = offset(from, point);
    let length_sq = dot(along, along);
    if length_sq == 0.0 {
        return dot(delta, delta);
    }
    let t = (dot(delta, along) / length_sq).clamp(0.0, 1.0);
    let error = [delta[0] - t * along[0], delta[1] - t * along[1]];
    dot(error, error)
}

fn area(points: &[Point]) -> f32 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|([x, y], [u, v])| x * v - y * u)
        .sum::<f32>()
        * 0.5
}

/// Simplify two open arcs between opposite points. Every scan spends from a
/// shared pixel-error budget so hostile jagged contours cannot force quadratic work.
fn simplified(points: &[Point], budget: &mut usize) -> Vec<Point> {
    if points.len() < 5 {
        return points.to_vec();
    }
    let opposite = (1..points.len())
        .max_by(|&a, &b| {
            let a = offset(points[0], points[a]);
            let b = offset(points[0], points[b]);
            dot(a, a).total_cmp(&dot(b, b))
        })
        .unwrap_or(1);
    let mut selected = vec![false; points.len()];
    selected[0] = true;
    selected[opposite] = true;
    let mut stack = vec![(0, opposite), (opposite, points.len())];
    while let Some((start, end)) = stack.pop() {
        let Some(remaining) = budget.checked_sub(end - start - 1) else {
            *budget = 0;
            return points.to_vec();
        };
        *budget = remaining;
        let to = points[end % points.len()];
        let mut far = start;
        let mut error = TOLERANCE_SQ;
        for (i, &point) in points.iter().enumerate().take(end).skip(start + 1) {
            let deviation = segment_distance_sq(point, points[start], to);
            if deviation > error {
                error = deviation;
                far = i;
            }
        }
        if far != start {
            selected[far] = true;
            stack.extend([(start, far), (far, end)]);
        }
    }
    if selected.iter().filter(|&&keep| keep).count() < 3 {
        return points.to_vec();
    }
    points
        .iter()
        .zip(selected)
        .filter_map(|(&point, keep)| keep.then_some(point))
        .collect()
}

fn tangent(before: Point, at: Point, after: Point) -> Option<Point> {
    let incoming = offset(before, at);
    let outgoing = offset(at, after);
    let (a, b) = (
        dot(incoming, incoming).sqrt(),
        dot(outgoing, outgoing).sqrt(),
    );
    if a < 2.0 || b < 2.0 || dot(incoming, outgoing) < 0.65 * a * b {
        return None;
    }
    let middle = [
        incoming[0] / a + outgoing[0] / b,
        incoming[1] / a + outgoing[1] / b,
    ];
    let length = dot(middle, middle).sqrt();
    Some([middle[0] / length, middle[1] / length])
}

fn control(point: Point, direction: Point, handle: f32) -> Point {
    [
        point[0] + direction[0] * handle,
        point[1] + direction[1] * handle,
    ]
}

pub(crate) fn append(path: &mut String, points: &[Point], budget: &mut usize) {
    let signed_area = area(points);
    if points.len() < 3 || (0.0..MIN_AREA).contains(&signed_area) {
        return;
    }
    let points = if signed_area.abs() < MIN_AREA {
        points.to_vec()
    } else {
        simplified(points, budget)
    };
    let count = points.len();
    let tangents: Vec<_> = (0..count)
        .map(|i| {
            tangent(
                points[(i + count - 1) % count],
                points[i],
                points[(i + 1) % count],
            )
        })
        .collect();
    let [x, y] = points[0];
    let _ = write!(path, "M{x} {y}");
    for i in 0..count {
        let next = (i + 1) % count;
        let [x, y] = points[next];
        let delta = offset(points[i], points[next]);
        let length = dot(delta, delta).sqrt();
        if length == 0.0 {
            continue;
        }
        match (tangents[i], tangents[next]) {
            (None, None) => {
                if next != 0 {
                    let _ = write!(path, "L{x} {y}");
                }
            }
            (from, to) => {
                let along = [delta[0] / length, delta[1] / length];
                // Clamp the perpendicular distance of the controls from the chord.
                let handle = |direction: Point| {
                    let perpendicular = (along[0] * direction[1] - along[1] * direction[0]).abs();
                    (length / 3.0).min(MAX_HANDLE_OFFSET / perpendicular)
                };
                let from = from.unwrap_or(along);
                let to = to.unwrap_or(along);
                let [ax, ay] = control(points[i], from, handle(from));
                let [bx, by] = control(points[next], to, -handle(to));
                let _ = write!(path, "C{ax:.2} {ay:.2} {bx:.2} {by:.2} {x} {y}");
            }
        }
    }
    path.push('Z');
}
