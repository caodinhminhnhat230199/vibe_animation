//! `draw_pixels`: pixel art from rows of characters and a palette. Each color becomes one path whose
//! edges follow the grid, so it stays sharp at any size; several frames flip as sprite animation.

use serde::Deserialize;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::fmt::Write;

use crate::raster_trace::{boundaries, contours};
use crate::{EditError, Editor};

use super::flipbook::{self, Flipbook, MAX_FRAMES, bad, check_color, check_name};
use super::{ToolResult, args};

const MAX_SIDE: usize = 64;
/// Path corners of all frames together.
const MAX_CORNERS: usize = 12_000;
const EMPTY: u8 = 0;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PixelArgs {
    name: String,
    /// The sprite's center.
    at: [f32; 2],
    /// Side of one cell in artboard units.
    pixel_size: f32,
    /// One character per color; `.` and space are transparent.
    palette: BTreeMap<String, String>,
    rows: Option<Vec<String>>,
    frames: Option<Vec<Vec<String>>>,
    /// Rows hold the left half; the right half is its mirror image.
    #[serde(default)]
    mirror: bool,
    #[serde(default = "fps")]
    fps: f32,
    animation_id: Option<u32>,
}

fn fps() -> f32 {
    8.0
}

struct Grid {
    width: usize,
    height: usize,
    /// Palette index + 1 per cell, or `EMPTY`.
    cells: Vec<u8>,
}

fn grid(rows: &[String], colors: &[char], mirror: bool, frame: usize) -> Result<Grid, EditError> {
    let expected = rows.first().map_or(0, |row| row.chars().count());
    let width = if mirror { expected * 2 } else { expected };
    if width == 0 || width > MAX_SIDE || rows.len() > MAX_SIDE {
        return Err(bad(format!("a sprite is 1 to {MAX_SIDE} cells per side")));
    }
    let mut cells = Vec::with_capacity(width * rows.len());
    for (y, row) in rows.iter().enumerate() {
        let start = cells.len();
        for c in row.chars() {
            cells.push(match c {
                '.' | ' ' => EMPTY,
                c => {
                    colors.iter().position(|&known| known == c).ok_or_else(|| {
                        bad(format!(
                            "frame {frame} row {}: {c:?} is not in the palette",
                            y + 1
                        ))
                    })? as u8
                        + 1
                }
            });
        }
        let got = cells.len() - start;
        if got != expected {
            return Err(bad(format!(
                "frame {frame} row {} has {got} cells, the first row has {expected}",
                y + 1
            )));
        }
        if mirror {
            cells.extend_from_within(start..);
            cells[start + got..].reverse();
        }
    }
    if cells.iter().all(|&cell| cell == EMPTY) {
        return Err(bad(format!("frame {frame} is empty")));
    }
    Ok(Grid {
        width,
        height: rows.len(),
        cells,
    })
}

/// One path per color, the most used color first. Each path also covers the cells of the colors
/// painted after it, so no background shows between neighbors when edges fall between pixels.
fn markup(
    grid: &Grid,
    palette: &[&String],
    size: f32,
    corners: &mut usize,
) -> Result<String, EditError> {
    let mut order: Vec<(usize, usize)> = (0..palette.len())
        .map(|i| {
            let used = grid
                .cells
                .iter()
                .filter(|&&c| usize::from(c) == i + 1)
                .count();
            (used, i)
        })
        .filter(|&(used, _)| used > 0)
        .collect();
    order.sort_by_key(|&(used, i)| (std::cmp::Reverse(used), i));
    let mut left = vec![false; palette.len() + 1];
    for &(_, i) in &order {
        left[i + 1] = true;
    }
    let [dx, dy] = [grid.width, grid.height].map(|side| -(side as f32) * size / 2.0);
    let mut out = String::new();
    for &(_, i) in &order {
        let covered: Vec<bool> = grid.cells.iter().map(|&c| left[usize::from(c)]).collect();
        let mut edges = boundaries(&covered, grid.width, grid.height, true);
        let path = contours(&mut edges, grid.width + 1, corners, None)?;
        if *corners > MAX_CORNERS {
            return Err(bad(
                "the sprite is too detailed; use fewer cells, frames or dithered areas",
            ));
        }
        let color = palette[i];
        let _ = write!(
            out,
            r#"<g id="{color}"><path fill="{color}" fill-rule="evenodd" transform="matrix({size} 0 0 {size} {dx} {dy})" d="{path}"/></g>"#
        );
        left[i + 1] = false;
    }
    Ok(out)
}

pub(super) fn call(editor: &mut Editor, value: &Json) -> Result<ToolResult, EditError> {
    let input: PixelArgs = args(value)?;
    check_name(&input.name)?;
    if !(0.01..=1000.0).contains(&input.pixel_size) || !input.at.iter().all(|v| v.is_finite()) {
        return Err(bad("pixelSize must be 0.01 to 1000 and at finite"));
    }
    if !(0.5..=60.0).contains(&input.fps) {
        return Err(bad("fps must be 0.5 to 60"));
    }
    if input.palette.is_empty() || input.palette.len() > 32 {
        return Err(bad("palette needs 1 to 32 colors"));
    }
    let mut colors = Vec::new();
    for (key, color) in &input.palette {
        let mut chars = key.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if c != '.' && c != ' ' => colors.push(c),
            _ => {
                return Err(bad(format!(
                    "palette key {key:?} must be one character other than \".\" and space"
                )));
            }
        }
        check_color(color)?;
    }
    let frames = match (input.rows, input.frames) {
        (Some(rows), None) => vec![rows],
        (None, Some(frames)) if (1..=MAX_FRAMES).contains(&frames.len()) => frames,
        _ => {
            return Err(bad(format!(
                "pass rows or frames (1 to {MAX_FRAMES}), not both"
            )));
        }
    };
    let grids = frames
        .iter()
        .enumerate()
        .map(|(i, rows)| grid(rows, &colors, input.mirror, i + 1))
        .collect::<Result<Vec<_>, _>>()?;
    let [width, height] = [grids[0].width, grids[0].height];
    if let Some(i) = grids
        .iter()
        .position(|g| [g.width, g.height] != [width, height])
    {
        return Err(bad(format!(
            "frame {} is not {width} x {height} like frame 1",
            i + 1
        )));
    }
    let palette: Vec<_> = input.palette.values().collect();
    let mut corners = 0;
    let art = grids
        .iter()
        .map(|grid| markup(grid, &palette, input.pixel_size, &mut corners))
        .collect::<Result<Vec<_>, _>>()?;
    let book = Flipbook {
        animation_id: input.animation_id,
        fps: input.fps,
    };
    let mut out = flipbook::place(editor, &input.name, input.at, &art, &book)?;
    let size = [width, height].map(|side| side as f32 * input.pixel_size);
    out.insert("size".into(), json!(size));
    Ok(ToolResult::Json(Json::Object(out)))
}
