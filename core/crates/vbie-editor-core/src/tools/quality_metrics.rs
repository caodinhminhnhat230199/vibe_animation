//! Pure image/palette quality metrics shared by `tools/quality.rs`.

use serde_json::{Value as Json, json};
use vbie_raster::Pixmap;

use crate::{EditError, raster_analysis, raster_parts};

pub(crate) const ALIASING_EDGE_MAG: f32 = 40.0;
pub(crate) const ALIASING_MAX_SCORE: f32 = 0.03;
pub(crate) const FIDELITY_MAX_DISTANCE: f32 = 45.0;

fn luma(px: [u8; 4]) -> f32 {
    0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2])
}

fn downsample_2x(hi: &Pixmap, dst_w: u32, dst_h: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(dst_w, dst_h)?;
    let (sw, sh) = (hi.width() as usize, hi.height() as usize);
    let src = hi.data().as_chunks::<4>().0;
    let dst = out.data_mut().as_chunks_mut::<4>().0;
    for y in 0..dst_h as usize {
        let y0 = (y * sh) / dst_h as usize;
        let y1 = (((y + 1) * sh) / dst_h as usize).max(y0 + 1).min(sh);
        for x in 0..dst_w as usize {
            let x0 = (x * sw) / dst_w as usize;
            let x1 = (((x + 1) * sw) / dst_w as usize).max(x0 + 1).min(sw);
            let mut sum = [0u32; 4];
            let mut count = 0u32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = src[sy * sw + sx];
                    for (acc, c) in sum.iter_mut().zip(p) {
                        *acc += u32::from(c);
                    }
                    count += 1;
                }
            }
            dst[y * dst_w as usize + x] = sum.map(|v| ((v + count / 2) / count.max(1)) as u8);
        }
    }
    Some(out)
}

/// Measures edge discrepancy between a 1× render and a 2× render downsampled to 1×.
pub(crate) fn aliasing_metric(lo: &Pixmap, hi: &Pixmap) -> (Json, bool) {
    let (w, h) = (lo.width() as usize, lo.height() as usize);
    let Some(down) = downsample_2x(hi, lo.width(), lo.height()) else {
        return (
            json!({
                "score": 0.0,
                "edgePixels": 0,
                "measuredWidth": lo.width(),
                "measuredHeight": lo.height(),
                "threshold": ALIASING_MAX_SCORE,
                "passed": true,
            }),
            true,
        );
    };
    let lo_px = lo.data().as_chunks::<4>().0;
    let dn_px = down.data().as_chunks::<4>().0;
    let mut edge_pixels = 0usize;
    let mut diff_sum = 0.0_f64;
    if w >= 3 && h >= 3 {
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let sample = |ox: usize, oy: usize| -> (f32, f32) {
                    let p = lo_px[oy * w + ox];
                    (luma(p), f32::from(p[3]))
                };
                let (tl_l, tl_a) = sample(x - 1, y - 1);
                let (tc_l, tc_a) = sample(x, y - 1);
                let (tr_l, tr_a) = sample(x + 1, y - 1);
                let (ml_l, ml_a) = sample(x - 1, y);
                let (mr_l, mr_a) = sample(x + 1, y);
                let (bl_l, bl_a) = sample(x - 1, y + 1);
                let (bc_l, bc_a) = sample(x, y + 1);
                let (br_l, br_a) = sample(x + 1, y + 1);
                let gx_l = -tl_l + tr_l - 2.0 * ml_l + 2.0 * mr_l - bl_l + br_l;
                let gy_l = -tl_l - 2.0 * tc_l - tr_l + bl_l + 2.0 * bc_l + br_l;
                let gx_a = -tl_a + tr_a - 2.0 * ml_a + 2.0 * mr_a - bl_a + br_a;
                let gy_a = -tl_a - 2.0 * tc_a - tr_a + bl_a + 2.0 * bc_a + br_a;
                let mag = (gx_l.hypot(gy_l)).max(gx_a.hypot(gy_a)) / 4.0;
                if mag >= ALIASING_EDGE_MAG {
                    edge_pixels += 1;
                    let idx = y * w + x;
                    let d_l = f64::from((luma(lo_px[idx]) - luma(dn_px[idx])).abs()) / 255.0;
                    let d_a = f64::from(lo_px[idx][3].abs_diff(dn_px[idx][3])) / 255.0;
                    diff_sum += d_l.max(d_a);
                }
            }
        }
    }
    let score = if edge_pixels > 0 {
        (diff_sum / edge_pixels as f64) as f32
    } else {
        0.0
    };
    let passed = score <= ALIASING_MAX_SCORE;
    (
        json!({
            "score": (score * 10000.0).round() / 10000.0,
            "edgePixels": edge_pixels,
            "measuredWidth": lo.width(),
            "measuredHeight": lo.height(),
            "threshold": ALIASING_MAX_SCORE,
            "passed": passed,
        }),
        passed,
    )
}

fn parse_hex_rgb(hex: &str) -> Option<[f32; 3]> {
    let raw = hex.strip_prefix('#')?;
    if raw.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&raw[0..2], 16).ok()?;
    let g = u8::from_str_radix(&raw[2..4], 16).ok()?;
    let b = u8::from_str_radix(&raw[4..6], 16).ok()?;
    Some([f32::from(r), f32::from(g), f32::from(b)])
}

fn extract_palette(report: &Json) -> Vec<([f32; 3], f64)> {
    let Some(items) = report["palette"].as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|entry| {
            let rgb = parse_hex_rgb(entry["color"].as_str()?)?;
            let px = entry["pixels"].as_f64()?;
            (px > 0.0).then_some((rgb, px))
        })
        .collect()
}

fn weighted_palette_dist(src: &[([f32; 3], f64)], dst: &[([f32; 3], f64)]) -> f64 {
    let mut weight_sum = 0.0_f64;
    let mut dist_sum = 0.0_f64;
    for (s_rgb, pixels) in src {
        let min_d = dst
            .iter()
            .map(|(d_rgb, _)| {
                let dr = f64::from(s_rgb[0] - d_rgb[0]);
                let dg = f64::from(s_rgb[1] - d_rgb[1]);
                let db = f64::from(s_rgb[2] - d_rgb[2]);
                (dr * dr + dg * dg + db * db).sqrt()
            })
            .fold(f64::INFINITY, f64::min);
        dist_sum += min_d * pixels;
        weight_sum += pixels;
    }
    if weight_sum > 0.0 {
        dist_sum / weight_sum
    } else {
        441.7
    }
}

/// Symmetric share-weighted palette distance between `frame0` and the reference image.
pub(crate) fn fidelity_metric(
    frame0: &Pixmap,
    reference_source: &[u8],
) -> Result<(Json, bool), EditError> {
    let ref_report = raster_analysis::analyze(reference_source, 8)?;
    let stripped = raster_parts::foreground(frame0.clone());
    let draft_pix = if stripped.pixels().iter().any(|p| p.alpha() >= 128) {
        &stripped
    } else {
        frame0
    };
    if !draft_pix.pixels().iter().any(|p| p.alpha() >= 128) {
        return Ok((
            json!({
                "distance": 441.7,
                "threshold": FIDELITY_MAX_DISTANCE,
                "passed": false,
            }),
            false,
        ));
    }
    let draft_report = raster_analysis::analyze_pixmap(draft_pix, 8)?;
    let ref_pal = extract_palette(&ref_report);
    let draft_pal = extract_palette(&draft_report);
    if ref_pal.is_empty() || draft_pal.is_empty() {
        return Ok((
            json!({
                "distance": 441.7,
                "threshold": FIDELITY_MAX_DISTANCE,
                "passed": false,
            }),
            false,
        ));
    }
    let forward = weighted_palette_dist(&ref_pal, &draft_pal);
    let reverse = weighted_palette_dist(&draft_pal, &ref_pal);
    let distance = forward.max(reverse);
    let passed = distance <= f64::from(FIDELITY_MAX_DISTANCE);
    Ok((
        json!({
            "distance": (distance * 100.0).round() / 100.0,
            "threshold": FIDELITY_MAX_DISTANCE,
            "passed": passed,
        }),
        passed,
    ))
}
