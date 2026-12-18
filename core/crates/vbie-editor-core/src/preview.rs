//! The runtime instance the editor draws and queries, rebuilt after document changes.

use crate::resolve::existing;
use crate::{EditDocument, EditError};
use std::sync::Arc;
use vbie_draw::Encoder;
use vbie_format::Document;
use vbie_runtime::{File, Fit, Instance, Viewport};

/// What the instance shows: the base values (`animation` `None`, `time` 0) or
/// `animation` (the runtime's index on the first artboard) at `time`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pose {
    pub animation: Option<usize>,
    pub time: f32,
}

impl Pose {
    pub(crate) const BASE: Pose = Pose {
        animation: None,
        time: 0.0,
    };

    /// Bits, so a NaN time compares equal to itself and never forces a re-seek.
    fn key(self) -> (Option<usize>, u32) {
        (self.animation, self.time.to_bits())
    }
}

pub(crate) struct Preview {
    dirty: bool,
    artboard_id: Option<u32>,
    artboard_index: usize,
    file: Option<Arc<File>>,
    instance: Option<Instance>,
    /// The pose the instance was last seeked to; `None` right after a rebuild.
    posed: Option<(Option<usize>, u32)>,
    /// The active artboard's own size, so the fit is identity and draws are in artboard units.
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
            artboard_id: None,
            artboard_index: 0,
            file: None,
            instance: None,
            posed: None,
            view: Viewport {
                width: 0.0,
                height: 0.0,
                fit: Fit::Contain,
            },
        }
    }

    pub(crate) fn artboard_id(&self) -> Option<u32> {
        self.artboard_id
    }

    pub(crate) fn set_artboard(&mut self, id: Option<u32>) {
        if self.artboard_id != id {
            self.artboard_id = id;
            self.dirty = true;
        }
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Resolves the Animation object `animation` to a pose at `time`; the base pose
    /// (time 0) for `None`.
    pub(crate) fn pose(
        &mut self,
        doc: &EditDocument,
        animation: Option<u32>,
        time: f32,
    ) -> Result<Pose, EditError> {
        let Some(id) = animation else {
            return Ok(Pose::BASE);
        };
        existing(doc, id)?;
        self.refresh(doc.document());
        let index = self
            .file
            .as_ref()
            .and_then(|f| f.animation_index(self.artboard_index, id));
        let index = index.ok_or(EditError::NotAnimation(id))?;
        Ok(Pose {
            animation: Some(index),
            time,
        })
    }

    /// The file the preview builds its instance from, rebuilt when dirty.
    pub(crate) fn file(&mut self, doc: &Document) -> Option<Arc<File>> {
        self.refresh(doc);
        self.file.clone()
    }

    /// The first artboard's viewport (`Fit::Contain`), refreshed when dirty.
    pub(crate) fn view(&mut self, doc: &Document) -> Viewport {
        self.refresh(doc);
        self.view
    }

    /// The first artboard at `pose`; `None` without an artboard. Seeks only after a
    /// rebuild or when the pose changes.
    // ponytail: full rebuild per change; incremental rebuild per artboard if drags on large files lag.
    pub(crate) fn instance(&mut self, doc: &Document, pose: Pose) -> Option<&mut Instance> {
        self.refresh(doc);
        let inst = self.instance.as_mut()?;
        if self.posed != Some(pose.key()) {
            inst.seek(pose.animation, pose.time);
            self.posed = Some(pose.key());
        }
        Some(inst)
    }

    fn refresh(&mut self, doc: &Document) {
        if self.dirty {
            let file = Arc::new(File::from_document(doc));
            let boards: Vec<&vbie_format::Object> = doc
                .objects
                .iter()
                .filter(|o| o.type_key == vbie_schema::types::ARTBOARD)
                .collect();
            let idx = self
                .artboard_id
                .and_then(|id| boards.iter().position(|b| b.id() == id))
                .unwrap_or(0);
            self.artboard_index = idx;
            let name = boards
                .get(idx)
                .and_then(|b| match b.get(vbie_schema::props::NAME) {
                    Some(vbie_format::Value::String(s)) => Some(s.as_str()),
                    _ => None,
                });
            let (width, height) = file.artboard_size(idx).unwrap_or_default();
            self.view = Viewport {
                width,
                height,
                fit: Fit::Contain,
            };
            self.instance =
                Instance::new(file.clone(), if idx == 0 { None } else { name }, None).ok();
            self.file = Some(file);
            self.posed = None;
            self.dirty = false;
        }
    }

    /// Replaces `out` with the draw list at `pose`; empty without a drawable artboard.
    /// The first draw after a rebuild defines every path and image; later ones send
    /// only what changed (Call 2).
    // ponytail: images are resent only after a rebuild (every document change); upgrade
    // path = keep `images_sent` across rebuilds when the asset list is unchanged.
    pub(crate) fn draw(&mut self, doc: &Document, pose: Pose, out: &mut Encoder) {
        out.clear();
        self.refresh(doc);
        let view = self.view;
        if let Some(inst) = self.instance(doc, pose) {
            inst.draw(view, out);
        }
    }
}
