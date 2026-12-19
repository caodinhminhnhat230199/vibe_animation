//! Deterministic `f64` two-pass Flexbox engine (format 1.8).

use vbie_schema::{LayoutAlign, LayoutAlignSelf, LayoutDirection, LayoutJustify, LayoutSizingMode};

use crate::emit::TextCache;
use crate::model::artboard::ArtboardDef;
use crate::model::layout::{LayoutContainerDef, LayoutSizingDef};
use crate::model::scene::NodeKind;

#[derive(Clone, Copy)]
struct Intrinsic {
    w: f64,
    h: f64,
    fill_w: bool,
    fill_h: bool,
    flex_grow: f64,
    align_self: LayoutAlignSelf,
    min_w: f64,
    max_w: f64,
    min_h: f64,
    max_h: f64,
}

impl Default for Intrinsic {
    fn default() -> Self {
        Self {
            w: 0.0,
            h: 0.0,
            fill_w: false,
            fill_h: false,
            flex_grow: 0.0,
            align_self: LayoutAlignSelf::Auto,
            min_w: 0.0,
            max_w: 0.0,
            min_h: 0.0,
            max_h: 0.0,
        }
    }
}

fn finite_pos(v: f32) -> f64 {
    let f = f64::from(v);
    if f.is_finite() && f > 0.0 { f } else { 0.0 }
}

fn finite_nonneg(v: f32) -> f64 {
    let f = f64::from(v);
    if f.is_finite() && f >= 0.0 { f } else { 0.0 }
}

fn clamp_dim(v: f64, min: f64, max: f64) -> f64 {
    let mut out = v.max(min).max(0.0);
    if max > 0.0 {
        out = out.min(max.max(min));
    }
    out
}

fn sizing_info(ls: Option<&LayoutSizingDef>, floats: &[f32], has_container: bool) -> Intrinsic {
    let Some(s) = ls else {
        return Intrinsic {
            fill_w: false,
            fill_h: false,
            ..Default::default()
        };
    };
    let _ = has_container;
    Intrinsic {
        w: 0.0,
        h: 0.0,
        fill_w: s.width_mode == LayoutSizingMode::Fill,
        fill_h: s.height_mode == LayoutSizingMode::Fill,
        flex_grow: finite_nonneg(floats[s.flex_grow]),
        align_self: s.align_self,
        min_w: finite_nonneg(floats[s.min_width]),
        max_w: finite_pos(floats[s.max_width]),
        min_h: finite_nonneg(floats[s.min_height]),
        max_h: finite_pos(floats[s.max_height]),
    }
}

fn leaf_intrinsic(
    board: &ArtboardDef,
    node_idx: usize,
    floats: &[f32],
    text_state: &TextCache,
) -> (f64, f64) {
    let node = &board.nodes[node_idx];
    let sizing = node.layout_sizing.as_ref();
    match &node.kind {
        NodeKind::Shape(s) => {
            if let Some((wi, hi)) = s.size_slots {
                (
                    finite_pos(board.slots.floats[wi]),
                    finite_pos(board.slots.floats[hi]),
                )
            } else {
                (0.0, 0.0)
            }
        }
        NodeKind::Image { width, height, .. } => (
            finite_pos(board.slots.floats[*width]),
            finite_pos(board.slots.floats[*height]),
        ),
        NodeKind::Text(t) => {
            let [cw, ch] = text_state.content_size(t.text_idx);
            let [bw, bh] = text_state.box_size(t.text_idx);
            let w_mode = sizing.map_or(LayoutSizingMode::Hug, |s| s.width_mode);
            let h_mode = sizing.map_or(LayoutSizingMode::Hug, |s| s.height_mode);
            let w = if w_mode == LayoutSizingMode::Fixed && board.slots.floats[t.width] > 0.0 {
                finite_pos(floats[t.width])
            } else if w_mode == LayoutSizingMode::Fill {
                0.0
            } else {
                finite_pos(cw).max(finite_pos(bw))
            };
            let h = if h_mode == LayoutSizingMode::Fixed && board.slots.floats[t.height] > 0.0 {
                finite_pos(floats[t.height])
            } else if h_mode == LayoutSizingMode::Fill {
                0.0
            } else {
                finite_pos(ch).max(finite_pos(bh))
            };
            (w, h)
        }
        NodeKind::Component(c) => c
            .target_size
            .map_or((0.0, 0.0), |[w, h]| (finite_pos(w), finite_pos(h))),
        NodeKind::Group | NodeKind::Bone { .. } => (0.0, 0.0),
    }
}

fn measure_node(
    board: &ArtboardDef,
    node_idx: usize,
    floats: &[f32],
    text_state: &TextCache,
    memo: &mut [Option<Intrinsic>],
) -> Intrinsic {
    if let Some(cached) = memo[node_idx] {
        return cached;
    }
    let node = &board.nodes[node_idx];
    let mut info = sizing_info(
        node.layout_sizing.as_ref(),
        floats,
        node.layout_container.is_some(),
    );

    let (raw_w, raw_h) = if let Some(lc) = &node.layout_container {
        let mut children = Vec::with_capacity(node.children.len());
        for &cid in &node.children {
            children.push(measure_node(board, cid, floats, text_state, memo));
        }
        let gap = finite_nonneg(floats[lc.gap]);
        let pad_h = finite_nonneg(floats[lc.pad_left]) + finite_nonneg(floats[lc.pad_right]);
        let pad_v = finite_nonneg(floats[lc.pad_top]) + finite_nonneg(floats[lc.pad_bottom]);
        let (sum_w, max_w, sum_h, max_h) = if lc.direction == LayoutDirection::Row {
            let sw: f64 = children.iter().map(|c| c.w).sum::<f64>()
                + gap * (children.len().saturating_sub(1) as f64);
            let mh = children.iter().map(|c| c.h).fold(0.0_f64, f64::max);
            (sw + pad_h, sw + pad_h, mh + pad_v, mh + pad_v)
        } else {
            let mw = children.iter().map(|c| c.w).fold(0.0_f64, f64::max);
            let sh: f64 = children.iter().map(|c| c.h).sum::<f64>()
                + gap * (children.len().saturating_sub(1) as f64);
            (mw + pad_h, mw + pad_h, sh + pad_v, sh + pad_v)
        };
        let _ = (max_w, max_h);
        let w = match node.layout_sizing.as_ref().map(|s| s.width_mode) {
            Some(LayoutSizingMode::Fixed) if info.min_w > 0.0 => info.min_w,
            Some(LayoutSizingMode::Fill) => 0.0,
            _ => match &node.kind {
                NodeKind::Shape(_)
                    if !matches!(
                        node.layout_sizing.as_ref().map(|s| s.width_mode),
                        Some(LayoutSizingMode::Hug)
                    ) =>
                {
                    leaf_intrinsic(board, node_idx, floats, text_state).0
                }
                _ => sum_w,
            },
        };
        let h = match node.layout_sizing.as_ref().map(|s| s.height_mode) {
            Some(LayoutSizingMode::Fixed) if info.min_h > 0.0 => info.min_h,
            Some(LayoutSizingMode::Fill) => 0.0,
            _ => match &node.kind {
                NodeKind::Shape(_)
                    if !matches!(
                        node.layout_sizing.as_ref().map(|s| s.height_mode),
                        Some(LayoutSizingMode::Hug)
                    ) =>
                {
                    leaf_intrinsic(board, node_idx, floats, text_state).1
                }
                _ => sum_h,
            },
        };
        (w, h)
    } else {
        leaf_intrinsic(board, node_idx, floats, text_state)
    };

    info.w = clamp_dim(raw_w, info.min_w, info.max_w);
    info.h = clamp_dim(raw_h, info.min_h, info.max_h);
    memo[node_idx] = Some(info);
    info
}

fn effective_align(parent: LayoutAlign, own: LayoutAlignSelf) -> LayoutAlign {
    match own {
        LayoutAlignSelf::Auto => parent,
        LayoutAlignSelf::Start => LayoutAlign::Start,
        LayoutAlignSelf::Center => LayoutAlign::Center,
        LayoutAlignSelf::End => LayoutAlign::End,
        LayoutAlignSelf::Stretch => LayoutAlign::Stretch,
    }
}

fn set_node_box(
    board: &ArtboardDef,
    node_idx: usize,
    rect: [f64; 4],
    resize_shape: bool,
    floats: &mut [f32],
) {
    let [x, y, w, h] = rect;
    let n = &board.nodes[node_idx];
    let centered = matches!(
        n.kind,
        NodeKind::Image { .. }
            | NodeKind::Shape(crate::model::scene::ShapeDef {
                size_slots: Some(_),
                ..
            })
    );
    if centered {
        floats[n.transform.x] = (x + w * 0.5) as f32;
        floats[n.transform.y] = (y + h * 0.5) as f32;
    } else {
        floats[n.transform.x] = x as f32;
        floats[n.transform.y] = y as f32;
    }
    if resize_shape {
        match &n.kind {
            NodeKind::Shape(s) => {
                if let Some((wi, hi)) = s.size_slots {
                    floats[wi] = w.max(0.0) as f32;
                    floats[hi] = h.max(0.0) as f32;
                }
            }
            NodeKind::Image { width, height, .. } => {
                floats[*width] = w.max(0.0) as f32;
                floats[*height] = h.max(0.0) as f32;
            }
            NodeKind::Text(t) => {
                if w > 0.0 {
                    floats[t.width] = w as f32;
                }
                if h > 0.0 {
                    floats[t.height] = h as f32;
                }
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn arrange_container(
    board: &ArtboardDef,
    lc: &LayoutContainerDef,
    children: &[usize],
    container_w: f64,
    container_h: f64,
    floats: &mut [f32],
    memo: &[Option<Intrinsic>],
) {
    if children.is_empty() {
        return;
    }
    let is_row = lc.direction == LayoutDirection::Row;
    let gap = finite_nonneg(floats[lc.gap]);
    let pt = finite_nonneg(floats[lc.pad_top]);
    let pr = finite_nonneg(floats[lc.pad_right]);
    let pb = finite_nonneg(floats[lc.pad_bottom]);
    let pl = finite_nonneg(floats[lc.pad_left]);

    let avail_main = (if is_row {
        container_w - pl - pr
    } else {
        container_h - pt - pb
    })
    .max(0.0);
    let avail_cross = (if is_row {
        container_h - pt - pb
    } else {
        container_w - pl - pr
    })
    .max(0.0);

    // Split children into flex lines.
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut cur_main = 0.0_f64;
    for &cid in children {
        let m = memo[cid].unwrap_or_default();
        let item_main = if is_row { m.w } else { m.h };
        let needed = if cur.is_empty() {
            item_main
        } else {
            cur_main + gap + item_main
        };
        if lc.wrap && !cur.is_empty() && needed > avail_main + 1e-6 {
            lines.push(std::mem::take(&mut cur));
            cur_main = item_main;
        } else {
            cur_main = needed;
        }
        cur.push(cid);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }

    let single_line = lines.len() == 1;
    let mut cross_cursor = if is_row { pt } else { pl };
    let origin_main = if is_row { pl } else { pt };

    for line in &lines {
        let count = line.len();
        let gaps_total = gap * (count.saturating_sub(1) as f64);
        let mut base_main = 0.0_f64;
        let mut grow_total = 0.0_f64;
        let mut max_item_cross = 0.0_f64;

        let mut dims: Vec<(f64, f64, bool, bool)> = Vec::with_capacity(count);
        for &cid in line {
            let m = memo[cid].unwrap_or_default();
            let (im, ic, fill_m, fill_c, min_m, max_m, min_c, max_c) = if is_row {
                (
                    m.w, m.h, m.fill_w, m.fill_h, m.min_w, m.max_w, m.min_h, m.max_h,
                )
            } else {
                (
                    m.h, m.w, m.fill_h, m.fill_w, m.min_h, m.max_h, m.min_w, m.max_w,
                )
            };
            let _ = (min_c, max_c);
            base_main += im;
            if fill_m || m.flex_grow > 0.0 {
                grow_total += if m.flex_grow > 0.0 { m.flex_grow } else { 1.0 };
            }
            max_item_cross = max_item_cross.max(ic);
            dims.push((
                clamp_dim(im, min_m, max_m),
                ic,
                fill_m || m.flex_grow > 0.0,
                fill_c,
            ));
        }

        let rem_main = (avail_main - base_main - gaps_total).max(0.0);
        if grow_total > 0.0 && rem_main > 0.0 {
            for (idx, &cid) in line.iter().enumerate() {
                if !dims[idx].2 {
                    continue;
                }
                let m = memo[cid].unwrap_or_default();
                let w = if m.flex_grow > 0.0 { m.flex_grow } else { 1.0 };
                let (min_m, max_m) = if is_row {
                    (m.min_w, m.max_w)
                } else {
                    (m.min_h, m.max_h)
                };
                dims[idx].0 = clamp_dim(dims[idx].0 + rem_main * (w / grow_total), min_m, max_m);
            }
        }

        let used_main: f64 = dims.iter().map(|d| d.0).sum::<f64>() + gaps_total;
        let free_main = (avail_main - used_main).max(0.0);
        let (start_off, extra_gap) = match lc.justify_content {
            LayoutJustify::Start => (0.0, 0.0),
            LayoutJustify::Center => (free_main * 0.5, 0.0),
            LayoutJustify::End => (free_main, 0.0),
            LayoutJustify::SpaceBetween => {
                if count > 1 {
                    (0.0, free_main / ((count - 1) as f64))
                } else {
                    (0.0, 0.0)
                }
            }
            LayoutJustify::SpaceAround => {
                let slice = free_main / (count as f64);
                (slice * 0.5, slice)
            }
            LayoutJustify::SpaceEvenly => {
                let slice = free_main / ((count + 1) as f64);
                (slice, slice)
            }
        };

        let line_cross = if single_line && avail_cross > max_item_cross {
            avail_cross
        } else {
            max_item_cross
        };

        let mut main_cursor = origin_main + start_off;
        for (idx, &cid) in line.iter().enumerate() {
            let m = memo[cid].unwrap_or_default();
            let (cm, mut cc, resized_m, fill_c) = dims[idx];
            let align = effective_align(lc.align_items, m.align_self);
            let stretch = fill_c || align == LayoutAlign::Stretch;
            let (min_c, max_c) = if is_row {
                (m.min_h, m.max_h)
            } else {
                (m.min_w, m.max_w)
            };
            if stretch {
                cc = clamp_dim(line_cross, min_c, max_c);
            }
            let cross_off = match align {
                LayoutAlign::Start | LayoutAlign::Stretch => 0.0,
                LayoutAlign::Center => ((line_cross - cc) * 0.5).max(0.0),
                LayoutAlign::End => (line_cross - cc).max(0.0),
            };

            let (bx, by, cw, ch) = if is_row {
                (main_cursor, cross_cursor + cross_off, cm, cc)
            } else {
                (cross_cursor + cross_off, main_cursor, cc, cm)
            };

            let resized = resized_m || stretch;
            set_node_box(board, cid, [bx, by, cw, ch], resized, floats);
            if let Some(child_lc) = &board.nodes[cid].layout_container {
                arrange_container(
                    board,
                    child_lc,
                    &board.nodes[cid].children,
                    cw,
                    ch,
                    floats,
                    memo,
                );
            }
            main_cursor += cm + gap + extra_gap;
        }
        cross_cursor += max_item_cross + gap;
    }
}

/// Runs bottom-up intrinsic measurement + top-down Flexbox arrangement in `f64`,
/// returning `true` when any `Text` box width/height float changed cleanly.
pub(crate) fn solve(
    board: &ArtboardDef,
    floats: &mut [f32],
    text_state: &TextCache,
    [width, height]: [f32; 2],
) -> bool {
    if !board.has_layout {
        return false;
    }
    let mut memo: Vec<Option<Intrinsic>> = vec![None; board.nodes.len()];
    if let Some(lc) = &board.layout_container {
        for &root in &board.roots {
            measure_node(board, root, floats, text_state, &mut memo);
        }
        arrange_container(
            board,
            lc,
            &board.roots,
            f64::from(width),
            f64::from(height),
            floats,
            &memo,
        );
    }

    for (idx, node) in board.nodes.iter().enumerate() {
        let Some(lc) = &node.layout_container else {
            continue;
        };
        let parent_arranges_node = node
            .parent
            .map_or(board.layout_container.is_some(), |parent| {
                board.nodes[parent].layout_container.is_some()
            });
        if parent_arranges_node {
            continue;
        }
        let m = measure_node(board, idx, floats, text_state, &mut memo);
        if matches!(
            node.layout_sizing.as_ref().map(|s| s.width_mode),
            Some(LayoutSizingMode::Hug)
        ) && let NodeKind::Shape(s) = &node.kind
            && let Some((wi, hi)) = s.size_slots
        {
            floats[wi] = m.w as f32;
            floats[hi] = m.h as f32;
        }
        arrange_container(board, lc, &node.children, m.w, m.h, floats, &memo);
    }
    board.text_nodes > 0
}
