//! The runtime instance the editor draws and queries, rebuilt incrementally on document changes.

use std::sync::Arc;
use vbie_draw::Encoder;
use vbie_format::{Document, Object, Value};
use vbie_runtime::{File, Fit, Instance, Viewport};
use vbie_schema::{Kind, prop_def, props, types};

use crate::resolve::existing;
use crate::{EditDocument, EditError};

/// Dirty-query bitflags exposed to the editor shell so untouched panels skip re-querying.
pub const DIRTY_TREE: u32 = 1 << 0;
pub const DIRTY_PROPS: u32 = 1 << 1;
pub const DIRTY_DRAW: u32 = 1 << 2;
pub const DIRTY_ASSETS: u32 = 1 << 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DirtyKind {
    Clean,
    SlotPatch(Vec<(u32, u16)>),
    Structure,
    Assets,
}

/// What the instance shows: the base values (`animation` `None`, `time` 0) or
/// `animation` (the runtime's index on the active artboard) at `time`.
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
    dirty: DirtyKind,
    file_stale: bool,
    artboard_id: Option<u32>,
    artboard_index: usize,
    file: Option<Arc<File>>,
    instance: Option<Instance>,
    /// The pose the instance was last seeked to; `None` right after a rebuild.
    posed: Option<(Option<usize>, u32)>,
    /// The live base has edits that are absent from the immutable instance file.
    patched_instance: bool,
    /// Highest path ID sent in the previous draw, independent of query-only rebuilds.
    prev_max_path_id: u32,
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
            dirty: DirtyKind::Assets,
            file_stale: true,
            artboard_id: None,
            artboard_index: 0,
            file: None,
            instance: None,
            posed: None,
            patched_instance: false,
            prev_max_path_id: 0,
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
            self.dirty = DirtyKind::Assets;
            self.file_stale = true;
        }
    }

    /// Resets replayer-side path tracking for a fresh host replayer.
    pub(crate) fn reset_draw_tracking(&mut self) {
        self.dirty = DirtyKind::Assets;
        self.file_stale = true;
        self.prev_max_path_id = 0;
    }

    /// Names can affect file lookups without changing the live pose or draw list.
    pub(crate) fn invalidate_file(&mut self) {
        self.file_stale = true;
    }

    /// Forces a full asset + instance rebuild and fresh `DEFINE_PATH`/`DEFINE_IMAGE`.
    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = DirtyKind::Assets;
        self.file_stale = true;
    }

    /// Marks structure dirty while allowing unchanged assets and `images_sent` to be reused.
    pub(crate) fn mark_structure(&mut self) {
        if self.dirty != DirtyKind::Assets {
            self.dirty = DirtyKind::Structure;
        }
        self.file_stale = true;
    }

    /// Marks specific `(id, key)` slots for in-place patching when a live base instance exists.
    pub(crate) fn mark_slot_patch(&mut self, keys: Vec<(u32, u16)>) {
        self.file_stale = true;
        match &mut self.dirty {
            DirtyKind::Clean => self.dirty = DirtyKind::SlotPatch(keys),
            DirtyKind::SlotPatch(existing_keys) => {
                for k in keys {
                    if !existing_keys.contains(&k) {
                        existing_keys.push(k);
                    }
                }
            }
            DirtyKind::Structure | DirtyKind::Assets => {}
        }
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
        let Some(index) = index else {
            // Without a key an animation belongs to no artboard yet; the runtime files it under the first.
            let keyless = doc.get(id).is_some_and(|o| o.type_key == types::ANIMATION)
                && crate::artboard::board_of_animation(doc, id).is_none();
            return match keyless {
                true => Ok(Pose::BASE),
                false => Err(EditError::NotAnimation(id)),
            };
        };
        Ok(Pose {
            animation: Some(index),
            time,
        })
    }

    /// The file the preview builds its instance from, rebuilt when dirty or stale.
    pub(crate) fn file(&mut self, doc: &Document) -> Option<Arc<File>> {
        self.refresh(doc);
        if self.file_stale || self.file.is_none() {
            let file = match &self.file {
                Some(prev) => File::from_document_reusing_assets(doc, prev),
                None => File::from_document(doc),
            };
            self.file = Some(Arc::new(file));
            self.file_stale = false;
        }
        self.file.clone()
    }

    pub(crate) fn artboard_index(&self) -> usize {
        self.artboard_index
    }

    /// The active artboard's viewport (`Fit::Contain`), refreshed when dirty.
    pub(crate) fn view(&mut self, doc: &Document) -> Viewport {
        self.refresh(doc);
        self.view
    }

    /// The active artboard at `pose`; `None` without an artboard. Seeks only after a
    /// rebuild or when the pose changes.
    pub(crate) fn instance(&mut self, doc: &Document, pose: Pose) -> Option<&mut Instance> {
        self.refresh(doc);
        if self.patched_instance && self.posed != Some(pose.key()) {
            // seek restores from Instance's immutable file, even if file() separately refreshed its Arc.
            self.rebuild(doc, false);
        }
        let inst = self.instance.as_mut()?;
        if self.posed != Some(pose.key()) {
            inst.seek(pose.animation, pose.time);
            self.posed = Some(pose.key());
        }
        Some(inst)
    }

    fn try_patch(&mut self, doc: &Document, keys: &[(u32, u16)]) -> bool {
        if self.posed != Some(Pose::BASE.key()) {
            return false;
        }
        let Some(inst) = self.instance.as_mut() else {
            return false;
        };
        if inst.has_constraints_or_skins() || inst.has_layout() || inst.has_text_guides() {
            return false;
        }
        for &(id, key) in keys {
            let Some(obj) = doc.objects.iter().find(|o| o.id() == id) else {
                return false;
            };
            if !is_slot_patchable_prop(obj.type_key, key) {
                return false;
            }
            let Some(def) = prop_def(key) else {
                return false;
            };
            let ok = match def.kind {
                Kind::Float => inst.patch_float_slot(id, key, obj.float(key)),
                Kind::Color => {
                    let c = match obj.get(key) {
                        Some(Value::Color(c)) => *c,
                        _ => match &def.default {
                            vbie_schema::DefaultValue::Color(c) => *c,
                            _ => return false,
                        },
                    };
                    inst.patch_color_slot(id, key, c)
                }
                _ => false,
            };
            if !ok {
                return false;
            }
        }
        true
    }

    fn refresh(&mut self, doc: &Document) {
        let dirty = std::mem::replace(&mut self.dirty, DirtyKind::Clean);
        match dirty {
            DirtyKind::Clean => {}
            DirtyKind::SlotPatch(keys) => {
                if self.try_patch(doc, &keys) {
                    self.patched_instance = true;
                    return;
                }
                // Fall back cleanly to a structure rebuild (still reusing assets).
                self.rebuild(doc, false);
            }
            DirtyKind::Structure => self.rebuild(doc, false),
            DirtyKind::Assets => self.rebuild(doc, true),
        }
    }

    fn rebuild(&mut self, doc: &Document, force_assets: bool) {
        let file = match (!force_assets).then_some(self.file.as_ref()).flatten() {
            Some(prev) => File::from_document_reusing_assets(doc, prev),
            None => File::from_document(doc),
        };
        let file = Arc::new(file);

        let boards: Vec<&Object> = doc
            .objects
            .iter()
            .filter(|o| o.type_key == types::ARTBOARD)
            .collect();
        let idx = self
            .artboard_id
            .and_then(|id| boards.iter().position(|b| b.id() == id))
            .unwrap_or(0);
        self.artboard_index = idx;
        let (width, height) = file.artboard_size(idx).unwrap_or_default();
        self.view = Viewport {
            width,
            height,
            fit: Fit::Contain,
        };
        let mut inst = Instance::new_on_artboard(file.clone(), idx, None).ok();
        if !force_assets
            && let Some(new_inst) = inst.as_mut()
            && let Some(previous) = self.instance.as_ref()
        {
            new_inst.reuse_sent_images_from(previous);
        }
        self.instance = inst;
        self.file = Some(file);
        self.file_stale = false;
        self.posed = None;
        self.patched_instance = false;
    }

    /// Replaces `out` with the draw list at `pose`; empty without a drawable artboard.
    /// The first draw after a rebuild defines every path and image; later ones send
    /// only what changed (Call 2).
    pub(crate) fn draw(&mut self, doc: &Document, pose: Pose, out: &mut Encoder) {
        out.clear();
        self.refresh(doc);
        let view = self.view;
        let known = self.prev_max_path_id;
        let current = if let Some(inst) = self.instance(doc, pose) {
            inst.draw(view, out);
            u32::try_from(inst.total_path_count()).unwrap_or(0)
        } else {
            0
        };
        self.prev_max_path_id = current;
        for id in current.saturating_add(1)..=known {
            out.free_path(id);
        }
    }
}

pub(crate) fn is_slot_patchable_prop(type_key: u16, prop_key: u16) -> bool {
    match type_key {
        types::GROUP | types::SHAPE | types::IMAGE | types::TEXT | types::COMPONENT_INSTANCE => {
            matches!(
                prop_key,
                props::X
                    | props::Y
                    | props::ROTATION
                    | props::SCALE_X
                    | props::SCALE_Y
                    | props::ORIGIN_X
                    | props::ORIGIN_Y
                    | props::OPACITY
                    | props::EFFECT_RADIUS
                    | props::EFFECT_COLOR
            )
        }
        types::SOLID_COLOR | types::TEXT_RUN => prop_key == props::COLOR,
        types::LINEAR_GRADIENT => matches!(
            prop_key,
            props::START_X | props::START_Y | props::END_X | props::END_Y
        ),
        types::RADIAL_GRADIENT => {
            matches!(prop_key, props::CENTER_X | props::CENTER_Y | props::RADIUS)
        }
        types::GRADIENT_STOP => matches!(prop_key, props::COLOR | props::POSITION),
        types::STROKE => matches!(prop_key, props::THICKNESS | props::MITER_LIMIT),
        types::LAYOUT_CONTAINER => matches!(
            prop_key,
            props::GAP | props::PAD_TOP | props::PAD_RIGHT | props::PAD_BOTTOM | props::PAD_LEFT
        ),
        types::LAYOUT_SIZING => matches!(
            prop_key,
            props::MIN_WIDTH
                | props::MAX_WIDTH
                | props::MIN_HEIGHT
                | props::MAX_HEIGHT
                | props::FLEX_GROW
        ),
        types::DROP_SHADOW
        | types::INNER_SHADOW
        | types::LAYER_BLUR
        | types::OUTER_GLOW
        | types::BACKGROUND_BLUR => matches!(
            prop_key,
            props::BLUR_RADIUS
                | props::OFFSET_X
                | props::OFFSET_Y
                | props::SPREAD
                | props::EFFECT_TINT
        ),
        _ => false,
    }
}
