use std::collections::HashMap;

use vbie_draw::BlendMode;
use vbie_format::{Object, Value};
use vbie_schema::{TextAlign, TextOverflow, TextWrap, props, types};

use super::scene::SceneBuilder;
use crate::model::scene::{NodeKind, TextDef, TextRunDef};
use crate::text::{FontData, MAX_FONTS, MAX_TEXT_BYTES, MAX_TEXT_RUNS, truncate_utf8};

/// Parses every `FontAsset` up to [`MAX_FONTS`] and within byte/validity limits.
/// Excess or unreadable fonts yield `(Vec entry None, rejected + 1)`.
pub(crate) fn fonts(objs: &[Object]) -> (Vec<Option<FontData>>, HashMap<u32, usize>, usize) {
    let mut out = Vec::new();
    let mut index = HashMap::new();
    let mut rejected = 0;
    for o in objs.iter().filter(|o| o.type_key == types::FONT_ASSET) {
        if out.len() >= MAX_FONTS {
            rejected += 1;
            continue;
        }
        let parsed = match o.get(props::BYTES) {
            Some(Value::Bytes(b)) => match FontData::parse(b) {
                Some(f) => Some(f),
                None => {
                    rejected += 1;
                    None
                }
            },
            _ => None,
        };
        index.insert(o.id(), out.len());
        out.push(parsed);
    }
    (out, index, rejected)
}

impl SceneBuilder<'_> {
    pub(super) fn build_text(&mut self, o: &Object) -> (TextDef, u32) {
        let align = u8::try_from(o.uint(props::ALIGN))
            .ok()
            .and_then(|v| TextAlign::from_u32(u32::from(v)))
            .unwrap_or(TextAlign::Left);
        let wrap = u8::try_from(o.uint(props::WRAP))
            .ok()
            .and_then(|v| TextWrap::from_u32(u32::from(v)))
            .unwrap_or(TextWrap::NoWrap);
        let overflow = u8::try_from(o.uint(props::OVERFLOW))
            .ok()
            .and_then(|v| TextOverflow::from_u32(u32::from(v)))
            .unwrap_or(TextOverflow::Visible);
        let blend = u8::try_from(o.uint(props::BLEND_MODE))
            .ok()
            .and_then(BlendMode::from_u8)
            .unwrap_or(BlendMode::Normal);

        let text_idx = self.text_nodes;
        self.text_nodes += 1;

        let clip_path = (overflow == TextOverflow::Clip).then(|| {
            let slot = self.text_paths;
            self.text_paths += 1;
            (slot, 0)
        });

        let mut runs = Vec::new();
        for c in self.children_of(o) {
            if c.type_key != types::TEXT_RUN {
                continue;
            }
            if self.text_runs >= MAX_TEXT_RUNS {
                break;
            }
            let font = c
                .reference(props::FONT_ID)
                .and_then(|fid| self.font_ids.get(&fid).copied());
            let slot = self.text_paths;
            self.text_paths += 1;
            self.text_runs += 1;
            let raw_text = c.string(props::TEXT);
            let initial_text = truncate_utf8(raw_text, MAX_TEXT_BYTES).to_owned();
            self.text_run_slots.insert(c.id(), slot);
            runs.push(TextRunDef {
                font,
                name: c.string(props::NAME).to_owned(),
                initial_text,
                font_size: self.slots.float(c, props::FONT_SIZE),
                color: self.slots.color(c, props::COLOR),
                cache_slot: slot,
                path_id: 0,
            });
        }

        let drawables = runs.len() as u32;
        let def = TextDef {
            text_idx,
            width: self.slots.float(o, props::WIDTH),
            height: self.slots.float(o, props::HEIGHT),
            align,
            wrap,
            line_height: self.slots.float(o, props::LINE_HEIGHT),
            letter_spacing: self.slots.float(o, props::LETTER_SPACING),
            blend,
            clip_path,
            runs,
        };
        (def, drawables)
    }
}

/// Assigns final path IDs `paths_len + 1 + cache_slot` to all `Text` runs and clip rects.
pub(super) fn finalize_text_path_ids(
    nodes: &mut [super::super::model::scene::NodeDef],
    paths_len: usize,
) {
    let base = paths_len as u32 + 1;
    for n in nodes {
        if let NodeKind::Text(t) = &mut n.kind {
            if let Some((slot, id)) = &mut t.clip_path {
                *id = base + *slot as u32;
            }
            for r in &mut t.runs {
                r.path_id = base + r.cache_slot as u32;
            }
        }
    }
}
