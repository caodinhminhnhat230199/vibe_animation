//! Soft edges for artwork cut out of a flat background. The cut (`raster_parts::foreground`) is all or nothing,
//! so the anti-aliased rim of a drawing stays opaque and keeps a fringe of the background color, which reads as
//! jagged once the art moves. Each rim pixel is a blend of the background and the drawing's color just inside it:
//! its alpha is how far along that blend it lies, and the background's share is removed from its color.

use vbie_raster::Pixmap;

/// Pixels this close to a cleared one are rim pixels and get a fractional alpha.
const RIM: u8 = 2;
/// How far inward to look for the drawing color a rim pixel blends with.
const REACH: usize = 4;

/// Softens the rim left by clearing `background` (straight RGB). Pixmap data is premultiplied RGBA.
pub(crate) fn soften(image: &mut Pixmap, background: [u8; 3]) {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let distance = distances(image, w, h);
    let source: Vec<[u8; 4]> = image.data().as_chunks::<4>().0.to_vec();
    let pixels = image.data_mut().as_chunks_mut::<4>().0;
    for index in 0..w * h {
        if !(1..=RIM).contains(&distance[index]) || source[index][3] != 255 {
            continue;
        }
        let Some(inside) = interior(&source, &distance, index, w, h) else {
            continue;
        };
        pixels[index] = blend_out(source[index], inside, background);
    }
}

/// Chessboard distance to the nearest cleared pixel, capped at `RIM + 1` (two-pass chamfer).
fn distances(image: &Pixmap, w: usize, h: usize) -> Vec<u8> {
    let far = RIM + 1;
    let mut distance: Vec<u8> = image
        .pixels()
        .iter()
        .map(|pixel| if pixel.alpha() == 0 { 0 } else { far })
        .collect();
    let mut relax = |index: usize, neighbors: &[Option<usize>]| {
        for &neighbor in neighbors.iter().flatten() {
            distance[index] = distance[index].min(distance[neighbor].saturating_add(1));
        }
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let up = y.checked_sub(1).map(|row| row * w + x);
            relax(
                i,
                &[
                    x.checked_sub(1).map(|_| i - 1),
                    up,
                    up.filter(|_| x > 0).map(|u| u - 1),
                    up.filter(|_| x + 1 < w).map(|u| u + 1),
                ],
            );
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = y * w + x;
            let down = (y + 1 < h).then(|| i + w);
            relax(
                i,
                &[
                    (x + 1 < w).then(|| i + 1),
                    down,
                    down.filter(|_| x + 1 < w).map(|d| d + 1),
                    down.filter(|_| x > 0).map(|d| d - 1),
                ],
            );
        }
    }
    distance
}

/// The nearest opaque pixel past the rim, searched in growing squares around `index`.
fn interior(
    source: &[[u8; 4]],
    distance: &[u8],
    index: usize,
    w: usize,
    h: usize,
) -> Option<[u8; 4]> {
    let (x, y) = ((index % w) as isize, (index / w) as isize);
    (1..=REACH as isize).find_map(|r| {
        (-r..=r)
            .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| dx.abs() == r || dy.abs() == r)
            .find_map(|(dx, dy)| {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                    return None;
                }
                let at = ny as usize * w + nx as usize;
                (distance[at] > RIM && source[at][3] == 255).then_some(source[at])
            })
    })
}

/// `pixel` as the share of `inside` it holds over `background`, premultiplied, without the background.
fn blend_out(pixel: [u8; 4], inside: [u8; 4], background: [u8; 3]) -> [u8; 4] {
    let toward: [f32; 3] = std::array::from_fn(|c| f32::from(inside[c]) - f32::from(background[c]));
    let along: [f32; 3] = std::array::from_fn(|c| f32::from(pixel[c]) - f32::from(background[c]));
    let length = toward.iter().map(|v| v * v).sum::<f32>();
    if length < 1.0 {
        return pixel; // the drawing matches the background here: nothing to separate
    }
    let alpha =
        (toward.iter().zip(along).map(|(t, a)| t * a).sum::<f32>() / length).clamp(0.0, 1.0);
    let a = (alpha * 255.0).round();
    if a < 1.0 {
        return [0; 4];
    }
    let mut out = [0, 0, 0, a as u8];
    for c in 0..3 {
        // c = alpha·F + (1 − alpha)·B, so the premultiplied drawing color is c − (1 − alpha)·B.
        let value = f32::from(pixel[c]) - (1.0 - alpha) * f32::from(background[c]);
        out[c] = value.round().clamp(0.0, a) as u8;
    }
    out
}
