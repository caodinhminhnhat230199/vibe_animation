//! Bounded segmentation of artwork by a foreground mask or named polygon outlines.

use crate::EditError;
use crate::raster_artwork::{RasterRegion, bad};
use vbie_raster::Pixmap;

pub(crate) const MAX_PARTS: usize = 16;
pub(crate) const MAX_POINTS: usize = 64;
const MAX_LAYER_PIXELS: usize = 4 * 1024 * 1024;

pub(crate) struct Part {
    pub name: String,
    pub image: Pixmap,
    pub center: [f32; 2],
    pub pivot: [f32; 2],
    pub parent: Option<usize>,
}

#[derive(Clone, Copy)]
struct Box2 {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Box2 {
    fn pixel(x: usize, y: usize) -> Self {
        Self {
            left: x,
            top: y,
            right: x + 1,
            bottom: y + 1,
        }
    }

    fn include(&mut self, x: usize, y: usize) {
        self.left = self.left.min(x);
        self.top = self.top.min(y);
        self.right = self.right.max(x + 1);
        self.bottom = self.bottom.max(y + 1);
    }

    fn allocate(self, remaining: &mut usize) -> Result<Pixmap, EditError> {
        let width = self.right - self.left;
        let height = self.bottom - self.top;
        *remaining = remaining
            .checked_sub(width * height)
            .ok_or_else(|| bad("raster layers exceed four megapixels"))?;
        Pixmap::new(width as u32, height as u32).ok_or_else(|| bad("empty raster region"))
    }

    fn center(self) -> [f32; 2] {
        [
            (self.left + self.right) as f32 / 2.0,
            (self.top + self.bottom) as f32 / 2.0,
        ]
    }
}

fn neighbors(index: usize, width: usize, size: usize) -> impl Iterator<Item = usize> {
    [
        (!index.is_multiple_of(width)).then(|| index - 1),
        (!(index + 1).is_multiple_of(width)).then(|| index + 1),
        (index >= width).then(|| index - width),
        (index + width < size).then(|| index + width),
    ]
    .into_iter()
    .flatten()
}

/// The flat opaque color all four corners share, which `foreground` clears.
pub(crate) fn flat_background(image: &Pixmap) -> Option<[u8; 3]> {
    let w = image.width() as usize;
    let h = image.height() as usize;
    let rgba = |index: usize| {
        let pixel = image.pixels()[index];
        [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
    };
    let background = rgba(0);
    [0, w - 1, (h - 1) * w, w * h - 1]
        .into_iter()
        .all(|index| near(rgba(index), background))
        .then_some([background[0], background[1], background[2]])
}

fn near(p: [u8; 4], background: [u8; 4]) -> bool {
    p[3] == 255 && (0..3).all(|channel| p[channel].abs_diff(background[channel]) <= 22)
}

/// Remove a near-uniform opaque border background connected to the image edge.
pub(crate) fn foreground(mut image: Pixmap) -> Pixmap {
    let w = image.width() as usize;
    let h = image.height() as usize;
    let Some([r, g, b]) = flat_background(&image) else {
        return image;
    };
    let same = |p: [u8; 4]| near(p, [r, g, b, 255]);
    let mut queue = Vec::new();
    let pixels = image.data_mut().as_chunks_mut::<4>().0;
    let mut clear = |index: usize, queue: &mut Vec<usize>| {
        if same(pixels[index]) {
            pixels[index] = [0; 4];
            queue.push(index);
        }
    };
    for x in 0..w {
        clear(x, &mut queue);
        clear((h - 1) * w + x, &mut queue);
    }
    for y in 0..h {
        clear(y * w, &mut queue);
        clear(y * w + w - 1, &mut queue);
    }
    let mut cursor = 0;
    while let Some(&index) = queue.get(cursor) {
        for next in neighbors(index, w, w * h) {
            clear(next, &mut queue);
        }
        cursor += 1;
    }
    image
}

pub(crate) fn components(image: Pixmap) -> Result<Vec<Part>, EditError> {
    let width = image.width() as usize;
    let pixels = image.data().as_chunks::<4>().0;
    let mut labels = vec![0u8; pixels.len()];
    let mut bounds = Vec::new();
    let mut queue = Vec::new();
    for (start, pixel) in pixels.iter().enumerate() {
        if pixel[3] == 0 || labels[start] != 0 {
            continue;
        }
        if bounds.len() >= MAX_PARTS {
            return Err(bad(
                "more than 16 separate parts; provide named outlines or simplify the image",
            ));
        }
        let label = bounds.len() as u8 + 1;
        let mut bbox = Box2::pixel(start % width, start / width);
        queue.clear();
        queue.push(start);
        labels[start] = label;
        let mut cursor = 0;
        while let Some(&index) = queue.get(cursor) {
            bbox.include(index % width, index / width);
            for next in neighbors(index, width, pixels.len()) {
                if labels[next] == 0 && pixels[next][3] > 0 {
                    labels[next] = label;
                    queue.push(next);
                }
            }
            cursor += 1;
        }
        bounds.push(bbox);
    }
    if bounds.is_empty() {
        return Err(bad("the source has no visible foreground"));
    }
    let mut remaining = MAX_LAYER_PIXELS;
    bounds
        .into_iter()
        .enumerate()
        .map(|(i, bbox)| {
            let mut layer = bbox.allocate(&mut remaining)?;
            let crop_width = layer.width() as usize;
            for (index, pixel) in layer
                .data_mut()
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
            {
                let source =
                    (bbox.top + index / crop_width) * width + bbox.left + index % crop_width;
                if labels[source] as usize == i + 1 {
                    *pixel = pixels[source];
                }
            }
            let center = bbox.center();
            Ok(Part {
                name: format!("Part {}", i + 1),
                image: layer,
                center,
                pivot: center,
                parent: None,
            })
        })
        .collect()
}

fn normalized([x, y]: [f32; 2]) -> bool {
    (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)
}

pub(crate) fn outlined(image: &Pixmap, regions: &[RasterRegion]) -> Result<Vec<Part>, EditError> {
    if regions.len() > MAX_PARTS {
        return Err(bad("provide at most 16 raster parts"));
    }
    let (w, h) = (image.width() as f32, image.height() as f32);
    let scaled = |[x, y]: [f32; 2]| [x * w, y * h];
    let mut remaining = MAX_LAYER_PIXELS;
    regions
        .iter()
        .enumerate()
        .map(|(index, region)| {
            if region.name.trim().is_empty()
                || region.name.len() > 128
                || !(3..=MAX_POINTS).contains(&region.outline.len())
                || !region.outline.iter().copied().all(normalized)
                || region.pivot.is_some_and(|pivot| !normalized(pivot))
                || region.parent.is_some_and(|parent| parent >= index)
            {
                return Err(bad("invalid raster part name, outline, pivot or parent"));
            }
            let outline: Vec<_> = region.outline.iter().copied().map(scaled).collect();
            let (left, top, right, bottom) = outline
                .iter()
                .copied()
                .fold((w, h, 0.0f32, 0.0f32), |b, [x, y]| {
                    (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
                });
            let bbox = Box2 {
                left: left.floor() as usize,
                top: top.floor() as usize,
                right: right.ceil() as usize,
                bottom: bottom.ceil() as usize,
            };
            let mut cropped = bbox.allocate(&mut remaining)?;
            fill_polygon(image, &mut cropped, bbox, &outline);
            let (pixels, bounds) =
                trim(&cropped).ok_or_else(|| bad("raster part contains no visible pixels"))?;
            let center = [
                bbox.left as f32 + bounds.center()[0],
                bbox.top as f32 + bounds.center()[1],
            ];
            Ok(Part {
                name: region.name.clone(),
                image: pixels,
                center,
                pivot: region.pivot.map_or(center, scaled),
                parent: region.parent,
            })
        })
        .collect()
}

fn fill_polygon(source: &Pixmap, target: &mut Pixmap, bbox: Box2, outline: &[[f32; 2]]) {
    let source_width = source.width() as usize;
    let width = target.width() as usize;
    let source = source.data().as_chunks::<4>().0;
    let mut crossings = Vec::with_capacity(outline.len());
    for (row, pixels) in target
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .chunks_exact_mut(width)
        .enumerate()
    {
        let y = (row + bbox.top) as f32 + 0.5;
        crossings.clear();
        for (&[ax, ay], &[bx, by]) in outline.iter().zip(outline.iter().cycle().skip(1)) {
            if (ay > y) != (by > y) {
                crossings.push(ax + (y - ay) / (by - ay) * (bx - ax));
            }
        }
        crossings.sort_unstable_by(f32::total_cmp);
        for &[left, right] in crossings.as_chunks::<2>().0 {
            let from = ((left - 0.5).ceil() as usize).clamp(bbox.left, bbox.right);
            let to = ((right - 0.5).ceil() as usize).clamp(bbox.left, bbox.right);
            let line = (row + bbox.top) * source_width;
            pixels[from - bbox.left..to - bbox.left]
                .copy_from_slice(&source[line + from..line + to]);
        }
    }
}

fn trim(image: &Pixmap) -> Option<(Pixmap, Box2)> {
    let width = image.width() as usize;
    let mut visible = image
        .pixels()
        .iter()
        .enumerate()
        .filter(|(_, pixel)| pixel.alpha() != 0);
    let (first, _) = visible.next()?;
    let mut bbox = Box2::pixel(first % width, first / width);
    for (index, _) in visible {
        bbox.include(index % width, index / width);
    }
    let rect = vbie_raster::IntRect::from_xywh(
        bbox.left as i32,
        bbox.top as i32,
        (bbox.right - bbox.left) as u32,
        (bbox.bottom - bbox.top) as u32,
    )?;
    Some((image.clone_rect(rect)?, bbox))
}
