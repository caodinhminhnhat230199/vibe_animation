//! Mesh triangle rasterization for `Command::Vertices` (`0x14`, ADR-0015).

use tiny_skia::{
    FillRule, FilterQuality, Mask, Paint as SkiaPaint, PathBuilder, Pattern, Pixmap, SpreadMode,
    Transform,
};
use vbie_draw::{MAX_MESH_TRIANGLES, MAX_MESH_VERTICES, MeshVertex, Paint};

use crate::mip::Texture;
use crate::paint::shader;

fn tri_path(a: MeshVertex, b: MeshVertex, c: MeshVertex) -> Option<tiny_skia::Path> {
    if ![a.x, a.y, b.x, b.y, c.x, c.y].iter().all(|v| v.is_finite()) {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(a.x, a.y);
    pb.line_to(b.x, b.y);
    pb.line_to(c.x, c.y);
    pb.close();
    pb.finish()
}

fn affine_uv_transform(
    a: MeshVertex,
    b: MeshVertex,
    c: MeshVertex,
    iw: f32,
    ih: f32,
) -> Option<Transform> {
    let du1 = f64::from(b.u - a.u) * f64::from(iw);
    let dv1 = f64::from(b.v - a.v) * f64::from(ih);
    let du2 = f64::from(c.u - a.u) * f64::from(iw);
    let dv2 = f64::from(c.v - a.v) * f64::from(ih);
    let det = du1 * dv2 - du2 * dv1;
    if !det.is_finite() || det.abs() <= 1e-6 {
        return None;
    }
    let dx1 = f64::from(b.x - a.x);
    let dy1 = f64::from(b.y - a.y);
    let dx2 = f64::from(c.x - a.x);
    let dy2 = f64::from(c.y - a.y);
    let m_a = (dx1 * dv2 - dx2 * dv1) / det;
    let m_b = (dy1 * dv2 - dy2 * dv1) / det;
    let m_c = (dx2 * du1 - dx1 * du2) / det;
    let m_d = (dy2 * du1 - dy1 * du2) / det;
    let tx = f64::from(a.x)
        - m_a * f64::from(a.u) * f64::from(iw)
        - m_c * f64::from(a.v) * f64::from(ih);
    let ty = f64::from(a.y)
        - m_b * f64::from(a.u) * f64::from(iw)
        - m_d * f64::from(a.v) * f64::from(ih);
    let vals = [m_a, m_b, m_c, m_d, tx, ty];
    if !vals.iter().all(|v| v.is_finite()) {
        return None;
    }
    Some(Transform::from_row(
        m_a as f32, m_b as f32, m_c as f32, m_d as f32, tx as f32, ty as f32,
    ))
}

fn paint_opacity(paint: &Paint) -> f32 {
    match paint {
        Paint::Solid(argb) => f32::from((argb >> 24) as u8) / 255.0,
        _ => 1.0,
    }
}

pub(crate) fn draw_vertices(
    target: &mut Pixmap,
    vertices: &[MeshVertex],
    indices: &[u16],
    paint_def: &Paint,
    texture: Option<&Texture>,
    ctm: Transform,
    clip: Option<&Mask>,
) {
    let nv = vertices.len().min(MAX_MESH_VERTICES);
    let max_idx = (indices.len().min(MAX_MESH_TRIANGLES * 3) / 3) * 3;
    if nv == 0 || max_idx < 3 {
        return;
    }

    if let Some(tex) = texture {
        let opacity = paint_opacity(paint_def);
        if opacity <= 0.0 {
            return;
        }
        let (iw, ih) = (tex.base().width() as f32, tex.base().height() as f32);
        for tri in indices[..max_idx].as_chunks::<3>().0 {
            let (Some(&a), Some(&b), Some(&c)) = (
                vertices.get(tri[0] as usize),
                vertices.get(tri[1] as usize),
                vertices.get(tri[2] as usize),
            ) else {
                continue;
            };
            let Some(path) = tri_path(a, b, c) else {
                continue;
            };
            let Some(uv_xf) = affine_uv_transform(a, b, c, iw, ih) else {
                continue;
            };
            let sample = tex.sample(ctm.pre_concat(uv_xf));
            let uv_xf = uv_xf.pre_scale(iw / sample.width() as f32, ih / sample.height() as f32);
            let skia_paint = SkiaPaint {
                shader: Pattern::new(
                    sample.as_ref(),
                    SpreadMode::Pad,
                    FilterQuality::Bilinear,
                    opacity,
                    uv_xf,
                ),
                anti_alias: false,
                ..Default::default()
            };
            target.fill_path(&path, &skia_paint, FillRule::Winding, ctm, clip);
        }
        return;
    }

    let Some(sh) = shader(paint_def) else {
        return;
    };
    let skia_paint = SkiaPaint {
        shader: sh,
        anti_alias: true,
        ..Default::default()
    };
    for tri in indices[..max_idx].as_chunks::<3>().0 {
        let (Some(&a), Some(&b), Some(&c)) = (
            vertices.get(tri[0] as usize),
            vertices.get(tri[1] as usize),
            vertices.get(tri[2] as usize),
        ) else {
            continue;
        };
        let Some(path) = tri_path(a, b, c) else {
            continue;
        };
        target.fill_path(&path, &skia_paint, FillRule::Winding, ctm, clip);
    }
}

#[cfg(test)]
mod tests {
    use tiny_skia::{Pixmap, Transform};
    use vbie_draw::{MeshVertex, Paint};

    use super::{Texture, draw_vertices};

    #[test]
    fn draws_solid_mesh_and_textured_mesh() {
        let verts = [
            MeshVertex {
                x: 2.0,
                y: 2.0,
                u: 0.0,
                v: 0.0,
            },
            MeshVertex {
                x: 18.0,
                y: 2.0,
                u: 1.0,
                v: 0.0,
            },
            MeshVertex {
                x: 2.0,
                y: 18.0,
                u: 0.0,
                v: 1.0,
            },
        ];
        let mut out = Pixmap::new(24, 24).unwrap();
        draw_vertices(
            &mut out,
            &verts,
            &[0, 1, 2],
            &Paint::Solid(0xffff0000),
            None,
            Transform::identity(),
            None,
        );
        // Interior pixel (5, 5) must be solid red.
        let p = out.pixel(5, 5).unwrap();
        assert_eq!((p.red(), p.green(), p.blue(), p.alpha()), (255, 0, 0, 255));

        let mut tex = Pixmap::new(4, 4).unwrap();
        tex.fill(tiny_skia::Color::from_rgba8(0, 255, 0, 255));
        let mut out_tex = Pixmap::new(24, 24).unwrap();
        draw_vertices(
            &mut out_tex,
            &verts,
            &[0, 1, 2],
            &Paint::Solid(0xffffffff),
            Some(&Texture::new(tex)),
            Transform::identity(),
            None,
        );
        let tp = out_tex.pixel(5, 5).unwrap();
        assert_eq!(
            (tp.red(), tp.green(), tp.blue(), tp.alpha()),
            (0, 255, 0, 255)
        );
    }

    #[test]
    fn textured_quad_has_no_internal_diagonal_seam() {
        let quad = [
            MeshVertex {
                x: 2.0,
                y: 2.0,
                u: 0.0,
                v: 0.0,
            },
            MeshVertex {
                x: 22.0,
                y: 2.0,
                u: 1.0,
                v: 0.0,
            },
            MeshVertex {
                x: 22.0,
                y: 22.0,
                u: 1.0,
                v: 1.0,
            },
            MeshVertex {
                x: 2.0,
                y: 22.0,
                u: 0.0,
                v: 1.0,
            },
        ];
        let mut tex = Pixmap::new(4, 4).unwrap();
        tex.fill(tiny_skia::Color::from_rgba8(240, 180, 140, 255));
        let mut out = Pixmap::new(24, 24).unwrap();
        out.fill(tiny_skia::Color::from_rgba8(15, 23, 42, 255));
        draw_vertices(
            &mut out,
            &quad,
            &[0, 1, 2, 0, 2, 3],
            &Paint::Solid(0xffffffff),
            Some(&Texture::new(tex)),
            Transform::identity(),
            None,
        );
        // Every pixel along the shared diagonal x == y inside the quad must be exact texture color.
        for i in 4..20 {
            let p = out.pixel(i, i).unwrap();
            assert_eq!(
                (p.red(), p.green(), p.blue(), p.alpha()),
                (240, 180, 140, 255),
                "seam bleed at ({i}, {i})"
            );
        }
    }
}
