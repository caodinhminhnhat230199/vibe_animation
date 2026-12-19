//! Parsed, immutable animation file shared between instances.

use std::collections::HashMap;
use std::sync::Arc;

use vbie_draw::ImageMime;
use vbie_format::{Object, Value};
use vbie_schema::{props, types};

use crate::RuntimeError;
use crate::build;
use crate::model::artboard::ArtboardDef;
use crate::model::state_machine::EventDef;
use crate::model::viewmodel::ViewModelDef;
use crate::text::{FontData, MAX_FONTS};

pub struct File {
    pub(crate) artboards: Vec<ArtboardDef>,
    pub(crate) view_models: Vec<ViewModelDef>,
    pub(crate) vm_by_id: HashMap<u32, usize>,
    /// Image assets in file order; index + 1 is the image id.
    pub(crate) assets: Arc<[(ImageMime, Vec<u8>)]>,
    /// Font assets in file order (at most `MAX_FONTS`).
    pub(crate) fonts: Vec<Option<FontData>>,
    /// Every Event object, file order.
    pub(crate) events: Vec<EventDef>,
    rejected_images: usize,
    rejected_fonts: usize,
    rejected_events: usize,
    image_sig: u64,
    font_sig: u64,
}

fn fnv_bytes(h: &mut u64, bytes: &[u8]) {
    *h ^= bytes.len() as u64;
    *h = h.wrapping_mul(0x1000_0000_01b3);
    for &b in bytes {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(0x1000_0000_01b3);
    }
}

fn image_assets_sig(objs: &[Object]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for o in objs.iter().filter(|o| o.type_key == types::IMAGE_ASSET) {
        h ^= u64::from(o.id());
        h = h.wrapping_mul(0x1000_0000_01b3);
        h ^= u64::from(o.uint(props::MIME));
        h = h.wrapping_mul(0x1000_0000_01b3);
        if let Some(Value::Bytes(b)) = o.get(props::BYTES) {
            fnv_bytes(&mut h, b);
        }
    }
    h
}

fn font_assets_sig(objs: &[Object]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for o in objs.iter().filter(|o| o.type_key == types::FONT_ASSET) {
        h ^= u64::from(o.id());
        h = h.wrapping_mul(0x1000_0000_01b3);
        if let Some(Value::Bytes(b)) = o.get(props::BYTES) {
            fnv_bytes(&mut h, b);
        }
    }
    h
}

impl File {
    /// Alias of [`File::from_bytes`].
    pub fn from_json(bytes: &[u8]) -> Result<File, RuntimeError> {
        Self::from_bytes(bytes)
    }

    /// Parses `.vbie` binary or `.vbie.json` bytes (auto-detected).
    pub fn from_bytes(bytes: &[u8]) -> Result<File, RuntimeError> {
        Ok(Self::from_document(&vbie_format::from_bytes(bytes)?.0))
    }

    /// Builds from a valid in-memory document; objects that miss their parent or
    /// reference are skipped, as in `from_bytes`.
    pub fn from_document(doc: &vbie_format::Document) -> File {
        let image_sig = image_assets_sig(&doc.objects);
        let font_sig = font_assets_sig(&doc.objects);
        let (assets, rejected_images) = build::assets(&doc.objects);
        let (fonts, font_index, rejected_fonts) = build::fonts(&doc.objects);
        let (events, event_index, rejected_events) = build::events(&doc.objects);
        let mut children: HashMap<u32, Vec<usize>> = HashMap::new();
        for (i, o) in doc.objects.iter().enumerate() {
            if let Some(p) = o.parent_id() {
                children.entry(p).or_default().push(i);
            }
        }
        let (view_models, vm_by_id) = build::viewmodel::view_models(&doc.objects, &children);
        File {
            artboards: build::artboards(&doc.objects, &event_index, &font_index),
            view_models,
            vm_by_id,
            assets: assets.into(),
            fonts,
            events,
            rejected_images,
            rejected_fonts,
            rejected_events,
            image_sig,
            font_sig,
        }
    }

    /// Rebuilds from `doc`, reusing decoded image assets and parsed fonts from `prev`
    /// when their raw asset bytes are unchanged.
    pub fn from_document_reusing_assets(doc: &vbie_format::Document, prev: &File) -> File {
        let image_sig = image_assets_sig(&doc.objects);
        let font_sig = font_assets_sig(&doc.objects);
        let (assets, rejected_images) = if image_sig == prev.image_sig {
            (prev.assets.clone(), prev.rejected_images)
        } else {
            let (assets, rejected_images) = build::assets(&doc.objects);
            (assets.into(), rejected_images)
        };
        let (fonts, font_index, rejected_fonts) = if font_sig == prev.font_sig {
            let idx = doc
                .objects
                .iter()
                .filter(|o| o.type_key == types::FONT_ASSET)
                .take(MAX_FONTS)
                .enumerate()
                .map(|(pos, o)| (o.id(), pos))
                .collect();
            (prev.fonts.clone(), idx, prev.rejected_fonts)
        } else {
            build::fonts(&doc.objects)
        };
        let (events, event_index, rejected_events) = build::events(&doc.objects);
        let mut children: HashMap<u32, Vec<usize>> = HashMap::new();
        for (i, o) in doc.objects.iter().enumerate() {
            if let Some(p) = o.parent_id() {
                children.entry(p).or_default().push(i);
            }
        }
        let (view_models, vm_by_id) = build::viewmodel::view_models(&doc.objects, &children);
        File {
            artboards: build::artboards(&doc.objects, &event_index, &font_index),
            view_models,
            vm_by_id,
            assets,
            fonts,
            events,
            rejected_images,
            rejected_fonts,
            rejected_events,
            image_sig,
            font_sig,
        }
    }

    pub fn artboard_size(&self, index: usize) -> Option<(f32, f32)> {
        self.artboards.get(index).map(|a| (a.width, a.height))
    }

    /// Image assets emitted as empty bytes (a decode failure on every
    /// platform) because their header is unreadable or a side is over 4096 px.
    pub fn rejected_images(&self) -> usize {
        self.rejected_images
    }

    /// Font assets dropped or rejected at build because they exceeded `MAX_FONTS`,
    /// `MAX_FONT_BYTES`, or failed OpenType parsing.
    pub fn rejected_fonts(&self) -> usize {
        self.rejected_fonts
    }

    /// Event objects dropped at build because their name is over
    /// `MAX_EVENT_NAME` or their payload over `MAX_EVENT_PAYLOAD` bytes.
    pub fn rejected_events(&self) -> usize {
        self.rejected_events
    }

    /// Index in `artboard`'s animations (what `Instance::seek` takes) of the
    /// Animation object `id`; `None` when that artboard does not own it.
    pub fn animation_index(&self, artboard: usize, id: u32) -> Option<usize> {
        let anims = &self.artboards.get(artboard)?.animations;
        anims.iter().position(|a| a.id == id)
    }

    /// The first state machine assigned to this artboard during compilation.
    pub fn first_state_machine_name(&self, artboard: usize) -> Option<&str> {
        self.artboards
            .get(artboard)?
            .state_machines
            .first()
            .map(|machine| machine.name.as_str())
    }

    pub fn artboard_names(&self) -> Vec<&str> {
        self.artboards.iter().map(|a| a.name.as_str()).collect()
    }
}
