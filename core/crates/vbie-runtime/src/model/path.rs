use vbie_draw::Path;
use vbie_schema::TrimMode;

use crate::geom;

pub(crate) struct PathDef {
    pub id: u32,
    pub source: PathSource,
    /// Every float slot `generate` reads; an effect path includes its base's inputs.
    pub inputs: Vec<usize>,
}

pub(crate) enum PathSource {
    /// A Shape's geometry children, file order.
    Geometry(Vec<GeomDef>),
    /// A Stroke's effects on its Shape's path (`base` indexes `ArtboardDef::paths`):
    /// trim first, then dash (Call 15).
    Effect {
        base: usize,
        trim: Option<TrimDef>,
        dash: Option<DashDef>,
    },
}

/// Float slots of a TrimPath.
pub(crate) struct TrimDef {
    pub start: usize,
    pub end: usize,
    pub offset: usize,
    pub mode: TrimMode,
}

/// Float slots of a Dash: its offset and its DashSegment lengths, file order.
pub(crate) struct DashDef {
    pub offset: usize,
    pub lengths: Vec<usize>,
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

impl GeomDef {
    /// The float slots this geometry reads.
    pub fn inputs(&self) -> Vec<usize> {
        match self {
            &GeomDef::Rect { w, h, r } | &GeomDef::Polygon { w, h, r, .. } => vec![w, h, r],
            &GeomDef::Ellipse { w, h } => vec![w, h],
            &GeomDef::Star { w, h, r, inner, .. } => vec![w, h, r, inner],
            GeomDef::Points { vertices, .. } => vertices
                .iter()
                .flat_map(|v| [v.x, v.y, v.in_x, v.in_y, v.out_x, v.out_y])
                .collect(),
        }
    }
}

/// The path of `def` for the current slot values. `done` holds the paths of lower
/// ids, already generated for these values (an effect reads its base there).
/// Empty when a point is not finite (finite inputs can overflow, e.g. a vertex
/// plus its handle), so the lifecycle FREEs it and its paints are skipped.
pub(crate) fn generate(def: &PathDef, floats: &[f32], done: &[Path]) -> Path {
    let p = match &def.source {
        PathSource::Geometry(geoms) => geometry(geoms, floats),
        PathSource::Effect { base, trim, dash } => {
            let mut p = done.get(*base).cloned().unwrap_or_default();
            if let Some(t) = trim {
                p = geom::trim(&p, floats[t.start], floats[t.end], floats[t.offset], t.mode);
            }
            if let Some(d) = dash {
                let lengths: Vec<f32> = d.lengths.iter().map(|&i| floats[i]).collect();
                p = geom::dash(&p, &lengths, floats[d.offset]);
            }
            p
        }
    };
    if p.points.iter().flatten().all(|v| v.is_finite()) {
        p
    } else {
        Path::default()
    }
}

/// Geometry concatenated in order.
fn geometry(geoms: &[GeomDef], floats: &[f32]) -> Path {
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
            inputs: vec![0, 1, 2],
        };
        let p = generate(&def, &[4.0, -6.0, -1.0], &[]);
        assert_eq!(p.verbs.len(), 10);
        assert_eq!(p.points[..4], [[-2., 0.], [2., 0.], [2., 0.], [-2., 0.]]);
        assert_eq!(p.points[4..], [[0., -2.], [0., -2.], [0., 2.], [0., 2.]]);
    }
}
