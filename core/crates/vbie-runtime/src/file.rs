//! Parsed, immutable animation file shared between instances.

use vbie_draw::ImageMime;

use crate::RuntimeError;
use crate::build;
use crate::model::artboard::ArtboardDef;
use crate::model::state_machine::EventDef;

pub struct File {
    pub(crate) artboards: Vec<ArtboardDef>,
    /// Image assets in file order; index + 1 is the image id.
    pub(crate) assets: Vec<(ImageMime, Vec<u8>)>,
    /// Every Event object, file order.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "events are queued from Task 5 on")
    )]
    pub(crate) events: Vec<EventDef>,
    rejected_images: usize,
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
        let (assets, rejected_images) = build::assets(&doc.objects);
        let (events, event_index) = build::events(&doc.objects);
        File {
            artboards: build::artboards(&doc.objects, &event_index),
            assets,
            events,
            rejected_images,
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

    /// Index in `artboard`'s animations (what `Instance::seek` takes) of the
    /// Animation object `id`; `None` when that artboard does not own it.
    pub fn animation_index(&self, artboard: usize, id: u32) -> Option<usize> {
        let anims = &self.artboards.get(artboard)?.animations;
        anims.iter().position(|a| a.id == id)
    }

    pub fn artboard_names(&self) -> Vec<&str> {
        self.artboards.iter().map(|a| a.name.as_str()).collect()
    }
}
