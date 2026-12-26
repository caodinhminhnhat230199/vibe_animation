//! Builds the immutable model from a validated document. Lookups that miss
//! (unknown parents, wrong types) are skipped: validation already reported them.

mod anim;
mod constraints;
mod jpeg;
mod layout;
mod scene;
mod skin;
pub(crate) mod slots;
mod state_machine;
mod text;
pub(crate) mod viewmodel;

pub(crate) use text::fonts;

use std::collections::HashMap;

use vbie_draw::ImageMime;
use vbie_format::{Object, Value};
use vbie_schema::{props, types};

use crate::model::artboard::ArtboardDef;
use crate::model::scene::NodeKind;
use crate::model::state_machine::EventDef;
use crate::state_machine::{MAX_EVENT_NAME, MAX_EVENT_PAYLOAD};
use scene::SceneBuilder;

/// Largest width or height of an image asset the platforms may decode.
pub(crate) const MAX_IMAGE_SIDE: u32 = 4096;

/// Image assets in file order (an unknown mime counts as png), and how many
/// were rejected. A rejected asset (header unreadable, or a side over
/// [`MAX_IMAGE_SIDE`]) is emitted as empty bytes: a decode failure on every
/// platform, so none decodes a bomb. An asset without bytes is empty too.
pub(crate) fn assets(objs: &[Object]) -> (Vec<(ImageMime, Vec<u8>)>, usize) {
    let mut rejected = 0;
    let assets = objs
        .iter()
        .filter(|o| o.type_key == types::IMAGE_ASSET)
        .map(|o| {
            let mime = u8::try_from(o.uint(props::MIME))
                .ok()
                .and_then(ImageMime::from_u8)
                .unwrap_or(ImageMime::Png);
            let bytes = match o.get(props::BYTES) {
                Some(Value::Bytes(b)) => image_bytes(b).unwrap_or_else(|| {
                    rejected += 1;
                    Vec::new()
                }),
                _ => Vec::new(),
            };
            (mime, bytes)
        })
        .collect();
    (assets, rejected)
}

/// The bytes the platforms get, by content whatever the declared mime: a
/// PNG as is, a JPEG without EXIF; `None` for anything else, an unreadable
/// header or a side over [`MAX_IMAGE_SIDE`].
fn image_bytes(b: &[u8]) -> Option<Vec<u8>> {
    let fits = |[w, h]: [u32; 2]| w <= MAX_IMAGE_SIDE && h <= MAX_IMAGE_SIDE;
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        // IHDR length (4) and type (4), then width and height (BE).
        let be = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
        return (b.get(12..16)? == b"IHDR" && fits([be(16)?, be(20)?])).then(|| b.to_vec());
    }
    let (stripped, size) = jpeg::strip_exif(b)?;
    fits(size).then_some(stripped)
}

/// Every Event object within the string caps, file order, its index by
/// object id, and how many were dropped for a name over [`MAX_EVENT_NAME`]
/// or a payload over [`MAX_EVENT_PAYLOAD`] bytes. What references a dropped
/// Event (EventKey, StateEvent, listener action) is dropped with it.
pub(crate) fn events(objs: &[Object]) -> (Vec<EventDef>, HashMap<u32, usize>, usize) {
    let (mut defs, mut index, mut dropped) = (Vec::new(), HashMap::new(), 0);
    for o in objs.iter().filter(|o| o.type_key == types::EVENT) {
        let (name, payload) = (o.string(props::NAME), o.string(props::PAYLOAD));
        if name.len() > MAX_EVENT_NAME || payload.len() > MAX_EVENT_PAYLOAD {
            dropped += 1;
            continue;
        }
        index.insert(o.id(), defs.len());
        defs.push(EventDef {
            name: name.into(),
            payload: payload.into(),
        });
    }
    (defs, index, dropped)
}

/// `events`: Event object id -> index in `File::events`.
pub(crate) fn artboards(
    objs: &[Object],
    events: &HashMap<u32, usize>,
    font_ids: &HashMap<u32, usize>,
) -> Vec<ArtboardDef> {
    let mut children: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, o) in objs.iter().enumerate() {
        if let Some(p) = o.parent_id() {
            children.entry(p).or_default().push(i);
        }
    }
    let image_ids: HashMap<u32, u32> = objs
        .iter()
        .filter(|o| o.type_key == types::IMAGE_ASSET)
        .zip(1..)
        .map(|(o, n)| (o.id(), n))
        .collect();
    let counted = viewmodel::counted_bindings(objs);
    let mut boards: Vec<ArtboardDef> = objs
        .iter()
        .filter(|o| o.type_key == types::ARTBOARD)
        .map(|o| {
            let mut b = SceneBuilder {
                objs,
                children: &children,
                nodes: Vec::new(),
                paths: Vec::new(),
                slots: Default::default(),
                image_ids: &image_ids,
                font_ids,
                text_nodes: 0,
                text_runs: 0,
                text_paths: 0,
                text_run_slots: HashMap::new(),
                component_count: 0,
                has_layout: false,
                node_ids: HashMap::new(),
                raw_clips: Vec::new(),
                raw_skins: Vec::new(),
                raw_constraints: Vec::new(),
            };
            let roots = b.nodes_under(o, 0);
            b.add_clips(o, None);
            let clips = b.resolve_clips();
            let has_skins = b.resolve_skins();
            let constraints = b.resolve_constraints();
            let has_constraints = !constraints.is_empty();
            text::finalize_text_path_ids(&mut b.nodes, b.paths.len());
            let has_text_guides = text::resolve_text_guides(&mut b.nodes, &b.node_ids);
            let mut images: Vec<u32> = b
                .nodes
                .iter()
                .filter_map(|n| match n.kind {
                    NodeKind::Image { image_id, .. } => Some(image_id),
                    _ => None,
                })
                .collect();
            images.sort_unstable();
            images.dedup();
            let board_children: Vec<&Object> = children
                .get(&o.id())
                .into_iter()
                .flatten()
                .map(|&ci| &objs[ci])
                .collect();
            let layout_container =
                layout::container_under(o, board_children.iter().copied(), &mut b.slots);
            let has_layout = b.has_layout || layout_container.is_some();
            let bindings = viewmodel::collect_bindings(
                objs,
                &children,
                &counted,
                o.id(),
                &mut b.slots,
                &b.text_run_slots,
            );
            ArtboardDef {
                id: o.id(),
                name: o.string(props::NAME).to_owned(),
                width: o.float(props::WIDTH),
                height: o.float(props::HEIGHT),
                view_model_id: o.reference(props::VIEW_MODEL_ID),
                bindings,
                component_count: b.component_count,
                roots,
                clips,
                images,
                nodes: b.nodes,
                paths: b.paths,
                has_skins,
                constraints,
                has_constraints,
                has_text_guides,
                layout_container,
                has_layout,
                text_nodes: b.text_nodes,
                text_runs: b.text_runs,
                text_paths: b.text_paths,
                slots: b.slots,
                animations: Vec::new(),
                state_machines: Vec::new(),
            }
        })
        .collect();
    let interps = anim::interpolators(objs);
    anim::add_animations(objs, &mut boards, events, &interps);
    state_machine::add_state_machines(objs, &mut boards, events, &interps);
    let board_info: HashMap<u32, (usize, [f32; 2])> = boards
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id, (i, [b.width, b.height])))
        .collect();
    for b in &mut boards {
        for n in &mut b.nodes {
            if let NodeKind::Component(c) = &mut n.kind
                && let Some(&(idx, size)) = board_info.get(&c.artboard_id)
            {
                c.target_artboard = Some(idx);
                c.target_size = Some(size);
            }
        }
    }
    boards
}

#[cfg(test)]
mod tests {
    use super::*;
    use vbie_format::Property;

    fn asset(mime: u32, bytes: Vec<u8>) -> Object {
        let p = |key, value| Property { key, value };
        Object {
            type_key: types::IMAGE_ASSET,
            properties: vec![
                p(props::MIME, Value::Enum(mime)),
                p(props::BYTES, Value::Bytes(bytes)),
            ],
        }
    }

    /// PNG signature and an IHDR of `w` × `h` (no pixel data).
    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        b
    }

    /// SOI, APP1 Exif, SOF0 of `w` × `h`, SOS, EOI.
    fn jpeg(w: u16, h: u16) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE1, 0, 8, b'E', b'x', b'i', b'f', 0, 0];
        b.extend([0xFF, 0xC0, 0, 11, 8]);
        b.extend(h.to_be_bytes());
        b.extend(w.to_be_bytes());
        b.extend([1, 1, 0x11, 0, 0xFF, 0xDA, 0, 2, 0xFF, 0xD9]);
        b
    }

    fn built(objs: &[Object]) -> (Vec<Vec<u8>>, usize) {
        let (assets, rejected) = assets(objs);
        (assets.into_iter().map(|(_, b)| b).collect(), rejected)
    }

    #[test]
    fn images_over_4096_or_unreadable_become_empty() {
        let png_ok = png(4096, 1);
        let jpeg_ok = jpeg(1, 4096);
        let (bytes, rejected) = built(&[
            asset(0, png_ok.clone()),
            asset(0, png(30000, 30000)),
            asset(0, png(1, 4097)),
            asset(1, jpeg_ok.clone()),
            asset(1, jpeg(30000, 30000)),
            asset(1, jpeg(4097, 1)),
            asset(0, b"GIF89a".to_vec()),
            asset(1, png_ok[..20].to_vec()),
            asset(1, vec![0xFF, 0xD8, 0xFF, 0xD9]), // no SOF
        ]);
        let jpeg_clean = [&jpeg_ok[..2], &jpeg_ok[12..]].concat();
        let empty = Vec::new();
        let want = [
            &png_ok,
            &empty,
            &empty,
            &jpeg_clean,
            &empty,
            &empty,
            &empty,
            &empty,
            &empty,
        ];
        assert_eq!(bytes.iter().collect::<Vec<_>>(), want);
        assert_eq!(rejected, 7);
    }

    #[test]
    fn exif_is_stripped_whatever_the_declared_mime() {
        let j = jpeg(4, 4);
        let (bytes, rejected) = built(&[asset(0, j.clone())]);
        assert_eq!(bytes, [[&j[..2], &j[12..]].concat()]);
        assert_eq!(rejected, 0);
    }

    #[test]
    fn an_asset_without_bytes_is_empty_not_rejected() {
        let mut o = asset(0, Vec::new());
        o.properties.pop();
        assert_eq!(built(&[o]), (vec![Vec::new()], 0));
    }
}
