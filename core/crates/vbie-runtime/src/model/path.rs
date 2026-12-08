use vbie_draw::Path;

use crate::geom;

pub(crate) struct PathDef {
    pub id: u32,
    pub source: PathSource,
}

pub(crate) enum PathSource {
    /// A Shape's geometry children, file order.
    Geometry(Vec<GeomDef>),
}

/// Geometry with float-slot inputs.
pub(crate) enum GeomDef {
    Rect {
        w: usize,
        h: usize,
        r: usize,
    },
    Ellipse {
        w: usize,
        h: usize,
    },
    Polygon {
        w: usize,
        h: usize,
        r: usize,
        points: u32,
    },
    Star {
        w: usize,
        h: usize,
        r: usize,
        inner: usize,
        points: u32,
    },
    Points {
        closed: bool,
        vertices: Vec<VertexDef>,
    },
}

/// Float slots of one Vertex.
pub(crate) struct VertexDef {
    pub cubic: bool,
    pub x: usize,
    pub y: usize,
    pub in_x: usize,
    pub in_y: usize,
    pub out_x: usize,
    pub out_y: usize,
}

/// Sizes and radii below zero count as zero.
fn size(floats: &[f32], slot: usize) -> f32 {
    floats[slot].max(0.0)
}

/// The path of `def` for the current slot values; geometry is concatenated in order.
pub(crate) fn generate(def: &PathDef, floats: &[f32]) -> Path {
    let PathSource::Geometry(geoms) = &def.source;
    let mut out = Path::default();
    for g in geoms {
        let p = match g {
            &GeomDef::Rect { w, h, r } => {
                geom::rect(size(floats, w), size(floats, h), size(floats, r))
            }
            &GeomDef::Ellipse { w, h } => geom::ellipse(size(floats, w), size(floats, h)),
            &GeomDef::Polygon { w, h, r, points } => {
                geom::polygon(size(floats, w), size(floats, h), points, size(floats, r))
            }
            &GeomDef::Star {
                w,
                h,
                r,
                inner,
                points,
            } => geom::star(
                size(floats, w),
                size(floats, h),
                points,
                floats[inner].clamp(0.0, 1.0),
                size(floats, r),
            ),
            GeomDef::Points { closed, vertices } => {
                let vs: Vec<_> = vertices
                    .iter()
                    .map(|v| geom::PathVertex {
                        x: floats[v.x],
                        y: floats[v.y],
                        in_x: floats[v.in_x],
                        in_y: floats[v.in_y],
                        out_x: floats[v.out_x],
                        out_y: floats[v.out_y],
                        cubic: v.cubic,
                    })
                    .collect();
                geom::points_path(&vs, *closed)
            }
        };
        out.verbs.extend(p.verbs);
        out.points.extend(p.points);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_concatenates_and_clamps_negative_sizes() {
        let def = PathDef {
            id: 1,
            source: PathSource::Geometry(vec![
                GeomDef::Rect { w: 0, h: 1, r: 2 },
                GeomDef::Rect { w: 2, h: 0, r: 2 },
            ]),
        };
        let p = generate(&def, &[4.0, -6.0, -1.0]);
        assert_eq!(p.verbs.len(), 10);
        assert_eq!(p.points[..4], [[-2., 0.], [2., 0.], [2., 0.], [-2., 0.]]);
        assert_eq!(p.points[4..], [[0., -2.], [0., -2.], [0., 2.], [0., 2.]]);
    }
}
