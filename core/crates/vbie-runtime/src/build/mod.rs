//! Builds the immutable model from a validated document. Lookups that miss
//! (unknown parents, wrong types) are skipped: validation already reported them.

mod anim;
mod jpeg;
mod scene;
pub(crate) mod slots;

use std::collections::HashMap;

use vbie_draw::ImageMime;
use vbie_format::{Object, Value};
use vbie_schema::{props, types};

use crate::model::artboard::ArtboardDef;
use crate::model::scene::NodeKind;
use scene::SceneBuilder;

/// Image assets in file order (an unknown mime counts as png).
pub(crate) fn assets(objs: &[Object]) -> Vec<(ImageMime, Vec<u8>)> {
    objs.iter()
        .filter(|o| o.type_key == types::IMAGE_ASSET)
        .map(|o| {
            let mime = u8::try_from(o.uint(props::MIME))
                .ok()
                .and_then(ImageMime::from_u8)
                .unwrap_or(ImageMime::Png);
            let bytes = match o.get(props::BYTES) {
                Some(Value::Bytes(b)) if mime == ImageMime::Jpeg => jpeg::strip_exif(b),
                Some(Value::Bytes(b)) => b.clone(),
                _ => Vec::new(),
            };
            (mime, bytes)
        })
        .collect()
}

pub(crate) fn artboards(objs: &[Object]) -> Vec<ArtboardDef> {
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
                node_ids: HashMap::new(),
                raw_clips: Vec::new(),
            };
            let roots = b.nodes_under(o, 0);
            b.add_clips(o, None);
            let clips = b.resolve_clips();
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
            ArtboardDef {
                name: o.string(props::NAME).to_owned(),
                width: o.float(props::WIDTH),
                height: o.float(props::HEIGHT),
                roots,
                clips,
                images,
                nodes: b.nodes,
                paths: b.paths,
                slots: b.slots,
                animations: Vec::new(),
            }
        })
        .collect();
    anim::add_animations(objs, &mut boards);
    boards
}
