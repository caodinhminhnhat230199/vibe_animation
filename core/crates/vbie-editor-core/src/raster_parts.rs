//! Bounded segmentation of artwork by a foreground mask or named polygon outlines.

use crate::EditError;
use crate::raster_artwork::{RasterRegion, bad};
use crate::{raster_ink, raster_joints, raster_underpaint};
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
    pub pivot_source: &'static str,
    pub pivot_delta: Option<[f32; 2]>,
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
                pivot_source: "model",
                pivot_delta: None,
            })
        })
        .collect()
}

fn normalized([x, y]: [f32; 2]) -> bool {
    (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)
}

/// One layer per outlined region. Each drawing pixel goes to one region, and parents keep underpaint beneath
/// their children (`raster_joints`, `raster_underpaint`), so parts neither repeat details nor open gaps when they turn.
pub(crate) fn outlined(image: &Pixmap, regions: &[RasterRegion]) -> Result<Vec<Part>, EditError> {
    if regions.len() > MAX_PARTS {
        return Err(bad("provide at most 16 raster parts"));
    }
    let (w, h) = (image.width() as f32, image.height() as f32);
    let scaled = |[x, y]: [f32; 2]| [x * w, y * h];
    let mut outlines = Vec::with_capacity(regions.len());
    for (index, region) in regions.iter().enumerate() {
        if region.name.trim().is_empty()
            || region.name.len() > 128
            || !(3..=MAX_POINTS).contains(&region.outline.len())
            || !region.outline.iter().copied().all(normalized)
            || region.pivot.is_some_and(|pivot| !normalized(pivot))
            || region.parent.is_some_and(|parent| parent >= index)
        {
            return Err(bad("invalid raster part name, outline, pivot or parent"));
        }
        outlines.push(
            region
                .outline
                .iter()
                .copied()
                .map(scaled)
                .collect::<Vec<_>>(),
        );
    }
    let mut owner = raster_joints::owners(image, &outlines);
    let parents: Vec<_> = regions.iter().map(|region| region.parent).collect();
    let stroke = raster_ink::claim_outlines(image, &mut owner, &parents);
    let centroid = |outline: &[[f32; 2]]| {
        let n = outline.len() as f32;
        outline
            .iter()
            .fold([0.0, 0.0], |[x, y], [px, py]| [x + px / n, y + py / n])
    };
    let pixels = image.data().as_chunks::<4>().0;
    let width = image.width() as usize;
    let mut part_boxes: Vec<Option<Box2>> = vec![None; regions.len()];
    for (at, &part) in owner.iter().enumerate() {
        if (part as usize) < regions.len() {
            let (x, y) = (at % width, at / width);
            let slot = &mut part_boxes[part as usize];
            match slot {
                Some(b) => b.include(x, y),
                None => *slot = Some(Box2::pixel(x, y)),
            }
        }
    }
    struct ResolvedPivot {
        point: Option<[f32; 2]>,
        source: &'static str,
        delta: Option<[f32; 2]>,
    }
    let resolved_pivots: Vec<ResolvedPivot> = regions
        .iter()
        .enumerate()
        .map(|(index, region)| {
            let model_pivot = region.pivot.map(scaled);
            let Some(parent) = region.parent else {
                return ResolvedPivot {
                    point: model_pivot,
                    source: "model",
                    delta: None,
                };
            };
            let Some(contact) = raster_joints::joint_contact(
                &owner,
                image.width(),
                image.height(),
                index as u8,
                parent as u8,
            ) else {
                return ResolvedPivot {
                    point: model_pivot,
                    source: "model",
                    delta: None,
                };
            };
            let Some(model) = model_pivot else {
                return ResolvedPivot {
                    point: Some(contact),
                    source: "joint",
                    delta: None,
                };
            };
            let child_size =
                part_boxes[index].map_or(0.0, |b| (b.right - b.left).max(b.bottom - b.top) as f32);
            let delta = [model[0] - contact[0], model[1] - contact[1]];
            let distance = delta[0].hypot(delta[1]);
            if distance <= child_size * 0.12 {
                ResolvedPivot {
                    point: Some(contact),
                    source: "joint",
                    delta: None,
                }
            } else {
                ResolvedPivot {
                    point: Some(model),
                    source: "model",
                    delta: Some(delta),
                }
            }
        })
        .collect();
    let mut remaining = MAX_LAYER_PIXELS;
    regions
        .iter()
        .enumerate()
        .map(|(index, region)| {
            let children: Vec<(usize, [f32; 2])> = regions
                .iter()
                .enumerate()
                .filter(|(_, child)| child.parent == Some(index))
                .map(|(child, _)| {
                    (
                        child,
                        resolved_pivots[child]
                            .point
                            .unwrap_or_else(|| centroid(&outlines[child])),
                    )
                })
                .collect();
            let mut layer: Vec<(usize, [u8; 4])> = (0..pixels.len())
                .filter(|&at| owner[at] == index as u8)
                .map(|at| (at, pixels[at]))
                .collect();
            if let Some(parent) = region.parent {
                raster_joints::feather_seam(
                    &mut layer,
                    &owner,
                    image.width(),
                    image.height(),
                    index as u8,
                    parent as u8,
                );
                // A drawn stroke is already a clean edge: feathering would only thin it.
                for (at, color) in layer.iter_mut().filter(|(at, _)| stroke[*at]) {
                    *color = pixels[*at];
                }
            }
            layer.extend(raster_underpaint::underpaint(
                image, &owner, index, &children, &parents,
            ));
            let mut cells = layer.iter().map(|&(at, _)| (at % width, at / width));
            let (x, y) = cells
                .next()
                .ok_or_else(|| bad("raster part contains no visible pixels"))?;
            let bbox = cells.fold(Box2::pixel(x, y), |mut bbox, (x, y)| {
                bbox.include(x, y);
                bbox
            });
            let mut cropped = bbox.allocate(&mut remaining)?;
            let cropped_width = cropped.width() as usize;
            let target = cropped.data_mut().as_chunks_mut::<4>().0;
            for (at, color) in layer {
                target[(at / width - bbox.top) * cropped_width + at % width - bbox.left] = color;
            }
            let center = bbox.center();
            let resolved = &resolved_pivots[index];
            Ok(Part {
                name: region.name.clone(),
                image: cropped,
                center,
                pivot: resolved.point.unwrap_or(center),
                parent: region.parent,
                pivot_source: resolved.source,
                pivot_delta: resolved.delta,
            })
        })
        .collect()
}
