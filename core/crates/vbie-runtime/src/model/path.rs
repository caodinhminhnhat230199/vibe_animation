use vbie_draw::{Mat2D, Path};
use vbie_schema::TrimMode;

use crate::geom;

pub(crate) struct PathDef {
    pub id: u32,
    pub source: PathSource,
    /// Every float slot `generate` reads; an effect path includes its base's inputs.
    pub inputs: Vec<usize>,
    /// True when this path (or its base path) binds a linear blend `Skin`.
    pub uses_skin: bool,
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
        skin: Option<SkinDef>,
    },
}

/// Bone entry resolved for a `Skin` in shape-local skinning.
pub(crate) struct SkinBoneDef {
    /// Node index in `ArtboardDef::nodes`.
    pub bone_node: usize,
    /// Precomputed `inv(B_bind) * S_bind` in `f64`, `None` when `B_bind` is singular.
    pub inv_bind_shape: Option<[f64; 6]>,
}

/// Linear blend skin definition owned by a `PointsPath`.
pub(crate) struct SkinDef {
    /// Owning `Shape` node index in `ArtboardDef::nodes`.
    pub shape_node: usize,
    pub bones: Vec<SkinBoneDef>,
}

/// Float slots of one Vertex and its resolved bone weight `(skin_bone_idx, weight_slot)` pairs.
pub(crate) struct VertexDef {
    pub cubic: bool,
    pub x: usize,
    pub y: usize,
    pub in_x: usize,
    pub in_y: usize,
    pub out_x: usize,
    pub out_y: usize,
    pub weights: Vec<(usize, usize)>,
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
                .flat_map(|v| {
                    [v.x, v.y, v.in_x, v.in_y, v.out_x, v.out_y]
                        .into_iter()
                        .chain(v.weights.iter().map(|&(_, slot)| slot))
                })
                .collect(),
        }
    }
}

/// The path of `def` for the current slot values. `done` holds the paths of lower
/// ids, already generated for these values (an effect reads its base there).
/// Empty when a point is not finite (finite inputs can overflow, e.g. a vertex
/// plus its handle), so the lifecycle FREEs it and its paints are skipped.
/// `None` when it would hold more than `budget` points: a geometry stops before
/// the append that would pass it (never built in memory), an effect is checked
/// once trimmed and dashed.
/// Writes the path of `def` for the current slot values into `out`, reusing `scratch`
/// buffers cleanly without transient allocations. Returns `false` when it would hold more
/// than `budget` points (leaving `out` empty).
pub(crate) fn generate_into(
    def: &PathDef,
    floats: &[f32],
    done: &[Path],
    worlds: Option<&[Mat2D]>,
    budget: usize,
    out: &mut Path,
    scratch: &mut geom::PathScratch,
) -> bool {
    out.verbs.clear();
    out.points.clear();
    match &def.source {
        PathSource::Geometry(geoms) => {
            if !geometry_into(geoms, floats, worlds, budget, out) {
                out.verbs.clear();
                out.points.clear();
                return false;
            }
        }
        PathSource::Effect { base, trim, dash } => {
            let empty = Path::default();
            let base_path = done.get(*base).unwrap_or(&empty);
            match (trim, dash) {
                (None, None) => {
                    out.verbs.extend_from_slice(&base_path.verbs);
                    out.points.extend_from_slice(&base_path.points);
                }
                (Some(t), None) => {
                    geom::trim_into(
                        base_path,
                        floats[t.start],
                        floats[t.end],
                        floats[t.offset],
                        t.mode,
                        out,
                        scratch,
                    );
                }
                (None, Some(d)) => {
                    let mut lengths = std::mem::take(&mut scratch.lengths);
                    lengths.clear();
                    lengths.extend(d.lengths.iter().map(|&i| floats[i]));
                    geom::dash_into(base_path, &lengths, floats[d.offset], out, scratch);
                    scratch.lengths = lengths;
                }
                (Some(t), Some(d)) => {
                    // Take `tmp_path` & `lengths` out temporarily so `trim_into`/`dash_into` reuse capacity with zero borrow conflicts.
                    let mut mid = std::mem::take(&mut scratch.tmp_path);
                    geom::trim_into(
                        base_path,
                        floats[t.start],
                        floats[t.end],
                        floats[t.offset],
                        t.mode,
                        &mut mid,
                        scratch,
                    );
                    let mut lengths = std::mem::take(&mut scratch.lengths);
                    lengths.clear();
                    lengths.extend(d.lengths.iter().map(|&i| floats[i]));
                    geom::dash_into(&mid, &lengths, floats[d.offset], out, scratch);
                    scratch.lengths = lengths;
                    scratch.tmp_path = mid;
                }
            }
            if out.points.len() > budget {
                out.verbs.clear();
                out.points.clear();
                return false;
            }
        }
    }
    if !out.points.iter().flatten().all(|v| v.is_finite()) {
        out.verbs.clear();
        out.points.clear();
    }
    true
}

#[cfg(test)]
pub(crate) fn generate(
    def: &PathDef,
    floats: &[f32],
    done: &[Path],
    worlds: Option<&[Mat2D]>,
    budget: usize,
) -> Option<Path> {
    let mut out = Path::default();
    let mut scratch = geom::PathScratch::default();
    generate_into(def, floats, done, worlds, budget, &mut out, &mut scratch).then_some(out)
}

/// Geometry concatenated in order into `out`.
fn geometry_into(
    geoms: &[GeomDef],
    floats: &[f32],
    worlds: Option<&[Mat2D]>,
    budget: usize,
    out: &mut Path,
) -> bool {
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
            GeomDef::Points {
                closed,
                vertices,
                skin,
            } => {
                let bone_xforms: Vec<Option<[f64; 6]>> = match (skin, worlds) {
                    (Some(sk), Some(ws)) => {
                        let shape_inv = ws
                            .get(sk.shape_node)
                            .and_then(|&m| geom::invert_mat2d_f64(geom::mat2d_to_f64(m)));
                        sk.bones
                            .iter()
                            .map(|sb| {
                                let si = shape_inv?;
                                let ibs = sb.inv_bind_shape?;
                                let bw = geom::mat2d_to_f64(*ws.get(sb.bone_node)?);
                                let m = geom::mul_mat2d_f64(geom::mul_mat2d_f64(si, bw), ibs);
                                m.iter().all(|c| c.is_finite()).then_some(m)
                            })
                            .collect()
                    }
                    _ => Vec::new(),
                };
                let vs: Vec<_> = vertices
                    .iter()
                    .map(|v| {
                        let base = geom::PathVertex {
                            x: floats[v.x],
                            y: floats[v.y],
                            in_x: floats[v.in_x],
                            in_y: floats[v.in_y],
                            out_x: floats[v.out_x],
                            out_y: floats[v.out_y],
                            cubic: v.cubic,
                        };
                        if bone_xforms.is_empty() || v.weights.is_empty() {
                            return base;
                        }
                        let mut vw = [(0usize, 0.0_f32); geom::MAX_WEIGHTS_PER_VERTEX];
                        let mut len = 0;
                        for &(bone_idx, slot) in &v.weights {
                            if len >= geom::MAX_WEIGHTS_PER_VERTEX {
                                break;
                            }
                            let w = floats[slot];
                            if !w.is_finite()
                                || w <= 0.0
                                || !bone_xforms.get(bone_idx).is_some_and(Option::is_some)
                            {
                                continue;
                            }
                            vw[len] = (bone_idx, w);
                            len += 1;
                        }
                        geom::deform_vertex(&base, &bone_xforms, &vw[..len])
                    })
                    .collect();
                geom::points_path(&vs, *closed)
            }
        };
        if out.points.len() + p.points.len() > budget {
            return false;
        }
        out.verbs.extend(p.verbs);
        out.points.extend(p.points);
    }
    true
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
            uses_skin: false,
        };
        let p = generate(&def, &[4.0, -6.0, -1.0], &[], None, usize::MAX).unwrap();
        assert_eq!(p.verbs.len(), 10);
        assert_eq!(p.points[..4], [[-2., 0.], [2., 0.], [2., 0.], [-2., 0.]]);
        assert_eq!(p.points[4..], [[0., -2.], [0., -2.], [0., 2.], [0., 2.]]);
    }

    #[test]
    fn geometry_stops_at_the_budget() {
        let rect = || GeomDef::Rect { w: 0, h: 1, r: 2 };
        let def = PathDef {
            id: 1,
            source: PathSource::Geometry(vec![rect(), rect(), rect()]),
            inputs: vec![0, 1, 2],
            uses_skin: false,
        };
        let floats = [4.0, 4.0, 0.0];
        assert_eq!(
            generate(&def, &floats, &[], None, 12).unwrap().points.len(),
            12
        );
        assert!(generate(&def, &floats, &[], None, 11).is_none());
        assert!(generate(&def, &floats, &[], None, 0).is_none());
    }

    #[test]
    fn effect_over_budget_is_none() {
        let base = PathDef {
            id: 1,
            source: PathSource::Geometry(vec![GeomDef::Rect { w: 0, h: 1, r: 2 }]),
            inputs: vec![0, 1, 2],
            uses_skin: false,
        };
        let effect = PathDef {
            id: 2,
            source: PathSource::Effect {
                base: 0,
                trim: None,
                dash: Some(DashDef {
                    offset: 2,
                    lengths: vec![3, 3],
                }),
            },
            inputs: vec![0, 1, 2, 3],
            uses_skin: false,
        };
        let floats = [40.0, 40.0, 0.0, 1.0];
        let base = generate(&base, &floats, &[], None, 10_000).unwrap();
        assert!(generate(&effect, &floats, std::slice::from_ref(&base), None, 10).is_none());
        let dashed = generate(&effect, &floats, &[base], None, 10_000).unwrap();
        assert!(dashed.points.len() > 10);
    }
}
