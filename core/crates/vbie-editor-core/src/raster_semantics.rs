//! Groups traced swatches into named parts and positions their local pivots.

use crate::query::active_artboard;
use crate::svg::svg_commands;
use crate::{Command, EditError, Editor, ImportReport, NewObject};
use serde::Deserialize;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const MAX_TRACE_PARTS: usize = 16;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TracePart {
    pub(crate) name: String,
    pub(crate) colors: Vec<String>,
    pub(crate) pivot: Option<[f32; 2]>,
    pub(crate) within: Option<[f32; 4]>,
}

pub(crate) fn swatch(color: &str) -> Option<u32> {
    let hex = color.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

pub(crate) type PartsByColor = BTreeMap<u32, Vec<usize>>;

/// Each image is quantized on its own, so the same paint lands on slightly different swatches
/// in two state images: comparison matches a region to the closest listed swatch this near.
const MATCH_DISTANCE: u32 = 24;

fn nearest(by_color: &PartsByColor, color: u32) -> Option<&Vec<usize>> {
    let channels = |c: u32| c.to_be_bytes().map(u32::from);
    let [_, r, g, b] = channels(color);
    by_color
        .iter()
        .map(|(&listed, parts)| {
            let [_, lr, lg, lb] = channels(listed);
            (
                r.abs_diff(lr).pow(2) + g.abs_diff(lg).pow(2) + b.abs_diff(lb).pow(2),
                parts,
            )
        })
        .filter(|&(distance, _)| distance <= MATCH_DISTANCE.pow(2))
        .min_by_key(|&(distance, _)| distance)
        .map(|(_, parts)| parts)
}

pub(crate) fn parts_by_color(parts: &[TracePart]) -> Result<PartsByColor, EditError> {
    let mut colors = PartsByColor::new();
    let mut names = BTreeSet::new();
    if parts.len() > MAX_TRACE_PARTS {
        return Err(EditError::BadQuery(
            "at most 16 trace parts are allowed".into(),
        ));
    }
    for (i, part) in parts.iter().enumerate() {
        if part.name.trim().is_empty()
            || part.name.len() > 128
            || !names.insert(part.name.as_str())
            || !(1..=16).contains(&part.colors.len())
            || part
                .pivot
                .is_some_and(|point| point.iter().any(|n| !(0.0..=1.0).contains(n)))
            || part.within.is_some_and(|[x, y, w, h]| {
                !(x >= 0.0 && y >= 0.0 && w > 0.0 && h > 0.0 && x + w <= 1.0 && y + h <= 1.0)
            })
        {
            return Err(EditError::BadQuery(
                "trace parts require distinct names, 1..=16 colors, and normalized pivots and selector rectangles".into(),
            ));
        }
        for color in &part.colors {
            let rgb = swatch(color)
                .ok_or_else(|| EditError::BadQuery("trace part colors must be #RRGGBB".into()))?;
            let slots = colors.entry(rgb).or_default();
            if slots.contains(&i)
                || (!slots.is_empty()
                    && (part.within.is_none()
                        || slots.iter().any(|&slot| parts[slot].within.is_none())))
            {
                return Err(EditError::BadQuery(format!(
                    "trace swatch {color} needs distinct region selectors when shared"
                )));
            }
            slots.push(i);
        }
    }
    Ok(colors)
}

pub(crate) fn select_part(
    candidates: &[usize],
    parts: &[TracePart],
    [x, y]: [f32; 2],
) -> Result<Option<usize>, EditError> {
    let mut matching = candidates.iter().copied().filter(|&i| {
        parts[i]
            .within
            .is_none_or(|[left, top, w, h]| x >= left && x < left + w && y >= top && y < top + h)
    });
    let part = matching.next();
    if matching.next().is_some() {
        return Err(EditError::BadQuery(
            "part selectors overlap around a connected region".into(),
        ));
    }
    Ok(part)
}

fn center(group: &NewObject, axis: &str) -> f32 {
    let locations = group.children.iter().map(|shape| {
        shape
            .props
            .get(axis)
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
    });
    (locations.sum::<f64>() / group.children.len().max(1) as f64) as f32
}

fn place_pivot(group: &mut NewObject, pivot: [f32; 2]) {
    // SVG swatch groups have no local transform. Move their position by the
    // pivot so the newly imported geometry stays at its original coordinates.
    for (origin, position, value) in [("originX", "x", pivot[0]), ("originY", "y", pivot[1])] {
        group.props.insert(origin.into(), json!(value));
        group.props.insert(position.into(), json!(value));
    }
}

pub(crate) fn apply(
    editor: &mut Editor,
    svg: &str,
    name: &str,
    at: [f32; 2],
    parts: &[TracePart],
) -> Result<(u32, ImportReport), EditError> {
    let id = editor.doc.next_id();
    let board = active_artboard(&editor.doc)
        .ok_or(EditError::NoArtboard)?
        .id();
    let (mut commands, report) = svg_commands(svg, name, id, board, at)?;
    let Some(Command::Create { object, .. }) = commands.first_mut() else {
        return Err(EditError::BadSvg("raster trace has no root group".into()));
    };

    let mut children: Vec<NewObject> = Vec::new();
    let mut group_for_part = vec![None; parts.len()];
    for mut group in std::mem::take(&mut object.children) {
        let part = group
            .props
            .get("name")
            .and_then(|value| value.as_str())
            .and_then(|name| name.strip_prefix("trace-part-"))
            .and_then(|suffix| suffix.split_once('-'))
            .and_then(|(index, _)| index.parse::<usize>().ok())
            .filter(|&index| index < parts.len());
        let Some(part) = part else {
            let pivot = [center(&group, "x"), center(&group, "y")];
            place_pivot(&mut group, pivot);
            children.push(group);
            continue;
        };
        if let Some(index) = group_for_part[part] {
            let parent: &mut NewObject = &mut children[index];
            parent.children.append(&mut group.children);
        } else {
            group_for_part[part] = Some(children.len());
            children.push(group);
        }
    }

    for (part, index) in parts.iter().zip(group_for_part) {
        let Some(index) = index else {
            return Err(EditError::BadQuery(format!(
                "no traced swatch for part {:?}",
                part.name
            )));
        };
        let group = &mut children[index];
        group.props.insert("name".into(), json!(part.name));
        let pivot = part.pivot.map_or_else(
            || [center(group, "x"), center(group, "y")],
            |[x, y]| [x * report.width, y * report.height],
        );
        place_pivot(group, pivot);
    }

    object.children = children;
    editor.apply(&commands)?;
    Ok((id, report))
}

#[derive(Deserialize)]
pub(crate) struct ReferenceSnapshot {
    width: u32,
    height: u32,
    regions: Vec<SnapshotRegion>,
}

#[derive(Deserialize)]
struct SnapshotRegion {
    color: String,
    bounds: [u32; 4],
}

impl ReferenceSnapshot {
    fn part_bounds(
        &self,
        parts: &[TracePart],
        by_color: &PartsByColor,
    ) -> Result<Vec<Option<[u32; 4]>>, EditError> {
        if !(1..=512).contains(&self.width)
            || !(1..=512).contains(&self.height)
            || self.regions.len() > 32
        {
            return Err(EditError::BadQuery(
                "reference comparison must use bounded analysis dimensions and regions".into(),
            ));
        }
        let mut bounds: Vec<Option<[u32; 4]>> = vec![None; parts.len()];
        for region in &self.regions {
            let [x, y, w, h] = region.bounds;
            if w == 0
                || h == 0
                || x.saturating_add(w) > self.width
                || y.saturating_add(h) > self.height
            {
                return Err(EditError::BadQuery(
                    "reference comparison has a region outside the analysis image".into(),
                ));
            }
            let color = swatch(&region.color).ok_or_else(|| {
                EditError::BadQuery("reference region colors must be #RRGGBB".into())
            })?;
            let center = [
                (x as f32 + w as f32 / 2.0) / self.width as f32,
                (y as f32 + h as f32 / 2.0) / self.height as f32,
            ];
            let candidates = nearest(by_color, color)
                .map(Vec::as_slice)
                .unwrap_or_default();
            if let Some(i) = select_part(candidates, parts, center)? {
                let [left, top, right, bottom] = bounds[i].unwrap_or([x, y, x + w, y + h]);
                bounds[i] = Some([left.min(x), top.min(y), right.max(x + w), bottom.max(y + h)]);
            }
        }
        Ok(bounds
            .into_iter()
            .map(|bounds| bounds.map(|[x, y, right, bottom]| [x, y, right - x, bottom - y]))
            .collect())
    }

    fn scales(&self) -> [u32; 4] {
        [self.width, self.height, self.width, self.height]
    }

    fn normalized(&self, bounds: [u32; 4]) -> [f64; 4] {
        std::array::from_fn(|i| f64::from(bounds[i]) / f64::from(self.scales()[i]))
    }
}

fn bounds_changed(before: [u32; 4], from: [u32; 4], after: [u32; 4], to: [u32; 4]) -> bool {
    (0..4).any(|i| (before[i] * to[i]).abs_diff(after[i] * from[i]) * 50 > from[i] * to[i])
}

pub(crate) fn compare(
    current: &serde_json::Value,
    before: ReferenceSnapshot,
    parts: &[TracePart],
) -> Result<serde_json::Value, EditError> {
    if parts.is_empty() {
        return Err(EditError::BadQuery(
            "name the swatches to compare using parts".into(),
        ));
    }
    let by_color = parts_by_color(parts)?;
    let current: ReferenceSnapshot = serde_json::from_value(current.clone())
        .map_err(|error| EditError::BadQuery(error.to_string()))?;
    let baseline = before;
    let from = baseline.part_bounds(parts, &by_color)?;
    let to = current.part_bounds(parts, &by_color)?;
    let changes: Vec<_> = parts
        .iter()
        .zip(from)
        .zip(to)
        .map(|((part, before), after)| {
            let status = match (before, after) {
                (Some(before), Some(after))
                    if bounds_changed(before, baseline.scales(), after, current.scales()) =>
                {
                    "changed"
                }
                (Some(_), Some(_)) => "unchanged",
                (None, Some(_)) => "added",
                (Some(_), None) => "removed",
                (None, None) => "unseen",
            };
            json!({"name":part.name, "status":status,
                "before":before.map(|bounds| baseline.normalized(bounds)),
                "after":after.map(|bounds| current.normalized(bounds))
            })
        })
        .collect();
    Ok(json!(changes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_two_percent_change_is_below_the_strict_motion_cutoff() {
        assert!(!bounds_changed(
            [25, 5, 10, 10],
            [50; 4],
            [26, 5, 10, 10],
            [50; 4]
        ));
        assert!(bounds_changed(
            [25, 5, 10, 10],
            [50; 4],
            [27, 5, 10, 10],
            [50; 4]
        ));
    }
}
