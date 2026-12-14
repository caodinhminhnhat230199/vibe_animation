//! Parsed, immutable animation file shared between instances.

use vbie_draw::ImageMime;

use crate::RuntimeError;
use crate::build;
use crate::model::artboard::ArtboardDef;
use crate::model::state_machine::EventDef;
use crate::text::FontData;

pub struct File {
    pub(crate) artboards: Vec<ArtboardDef>,
    /// Image assets in file order; index + 1 is the image id.
    pub(crate) assets: Vec<(ImageMime, Vec<u8>)>,
    /// Font assets in file order (at most `MAX_FONTS`).
    pub(crate) fonts: Vec<Option<FontData>>,
    /// Every Event object, file order.
    pub(crate) events: Vec<EventDef>,
    rejected_images: usize,
    rejected_fonts: usize,
    rejected_events: usize,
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
        let (fonts, font_index, rejected_fonts) = build::fonts(&doc.objects);
        let (events, event_index, rejected_events) = build::events(&doc.objects);
        File {
            artboards: build::artboards(&doc.objects, &event_index, &font_index),
            assets,
            fonts,
            events,
            rejected_images,
            rejected_fonts,
            rejected_events,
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

    pub fn artboard_names(&self) -> Vec<&str> {
        self.artboards.iter().map(|a| a.name.as_str()).collect()
    }
}
