//! The runtime instance the editor draws and queries, rebuilt after document changes.

use std::sync::Arc;
use vbie_draw::Encoder;
use vbie_format::Document;
use vbie_runtime::{File, Fit, Instance, Viewport};

pub(crate) struct Preview {
    dirty: bool,
    instance: Option<Instance>,
    /// Bits of the time the instance was last posed at; `None` right after a rebuild.
    posed: Option<u32>,
    /// The first artboard's own size, so the fit is identity and draws are in artboard units.
    view: Viewport,
}

impl std::fmt::Debug for Preview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Preview")
            .field("dirty", &self.dirty)
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
}

impl Preview {
    pub(crate) fn new() -> Preview {
        Preview {
            dirty: true,
            instance: None,
            posed: None,
            view: Viewport {
                width: 0.0,
                height: 0.0,
                fit: Fit::Contain,
            },
        }
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// The first artboard posed at its base values; `None` without an artboard. Seeks
    /// only after a rebuild or when `time` changes.
    // ponytail: full rebuild per change; incremental rebuild per artboard if drags on large files lag.
    // DEFINE_IMAGE bytes are also re-sent on every frame; upgrade path = keep `images_sent`
    // across rebuilds when the asset list is unchanged.
    pub(crate) fn instance(&mut self, doc: &Document, time: f32) -> Option<&mut Instance> {
        self.refresh(doc);
        let inst = self.instance.as_mut()?;
        if self.posed != Some(time.to_bits()) {
            inst.seek(None, time);
            self.posed = Some(time.to_bits());
        }
        Some(inst)
    }

    fn refresh(&mut self, doc: &Document) {
        if self.dirty {
            let file = Arc::new(File::from_document(doc));
            let (width, height) = file.artboard_size(0).unwrap_or_default();
            self.view = Viewport {
                width,
                height,
                fit: Fit::Contain,
            };
            self.instance = Instance::new(file, None, None).ok();
            self.posed = None;
            self.dirty = false;
        }
    }

    /// Replaces `out` with the draw list at `time`; empty without a drawable artboard.
    pub(crate) fn draw(&mut self, doc: &Document, time: f32, out: &mut Encoder) {
        out.clear();
        self.refresh(doc);
        let view = self.view;
        if let Some(inst) = self.instance(doc, time) {
            // Resend every DEFINE_PATH (without regenerating the cache) so each list stands alone.
            inst.invalidate_paths();
            inst.draw(view, out);
        }
    }
}
