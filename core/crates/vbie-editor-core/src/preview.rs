//! The runtime instance the editor draws and queries, rebuilt after document changes.

use std::sync::Arc;
use vbie_draw::Encoder;
use vbie_format::Document;
use vbie_runtime::{File, Fit, Instance, Viewport};

pub(crate) struct Preview {
    dirty: bool,
    instance: Option<Instance>,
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

    /// The first artboard posed at its base values; `None` without an artboard.
    // ponytail: full rebuild per change; incremental rebuild per artboard if drags on large files lag
    pub(crate) fn instance(&mut self, doc: &Document, time: f32) -> Option<&mut Instance> {
        self.refresh(doc);
        let inst = self.instance.as_mut()?;
        // Every seek resends the path and image definitions, so each draw list stands alone.
        inst.seek(None, time);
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
            self.dirty = false;
        }
    }

    /// Replaces `out` with the draw list at `time`; empty without a drawable artboard.
    pub(crate) fn draw(&mut self, doc: &Document, time: f32, out: &mut Encoder) {
        out.clear();
        self.refresh(doc);
        let view = self.view;
        if let Some(inst) = self.instance(doc, time) {
            inst.draw(view, out);
        }
    }
}
