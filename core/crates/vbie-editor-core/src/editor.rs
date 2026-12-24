//! The `Editor` facade: one document, commands applied in atomic batches, transactions
//! validated at commit, an undo history, and the preview it draws and queries.

use crate::edit::{Undo, apply, revert_step};
use crate::figma_import::{FigmaImportReport, MAX_FIGMA_BYTES, figma_commands};
use crate::history::{History, Transaction};
use crate::io::read_block;
use crate::keyed::{self, KeyAt};
use crate::preview::{
    DIRTY_ASSETS, DIRTY_DRAW, DIRTY_PROPS, DIRTY_TREE, Pose, Preview, is_slot_patchable_prop,
};
use crate::query::{Query, first_artboard, run};
use crate::resolve::resolve;
use crate::svg::{ImportReport, svg_commands};
use crate::{Command, EditDocument, EditError, compound, transform};
use vbie_draw::Encoder;
use vbie_format::{
    Document, MAX_BYTES, Object, Property, Value, Version, from_bytes, validate_ref,
};
use vbie_runtime::Instance;
use vbie_schema::{props, types};

#[derive(Debug, Clone, PartialEq, Eq)]
enum EditImpact {
    Metadata,
    SlotPatch {
        keys: Vec<(u32, u16)>,
        tree_dirty: bool,
    },
    Structure,
    Assets,
}

#[derive(Debug)]
pub struct Editor {
    pub(crate) doc: EditDocument,
    history: History,
    tx: Option<Transaction>,
    revision: u32,
    dirty_mask: u32,
    pub(crate) preview: Preview,
    pub(crate) out: Encoder,
    pub(crate) play: Option<crate::play::Play>,
    /// The root `"editor"` object of the opened file (see `io.rs`).
    pub(crate) block: Option<serde_json::Value>,
    /// Tags this document's clips; a paste binds outside references only to a matching one.
    clip_source: String,
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}

impl Editor {
    /// A document with one Artboard {id 1, name "Artboard", 400 × 400}.
    pub fn new() -> Editor {
        let p = |key, value| Property { key, value };
        let board = Object {
            type_key: types::ARTBOARD,
            properties: vec![
                p(props::ID, Value::Id(1)),
                p(props::NAME, Value::String("Artboard".into())),
                p(props::WIDTH, Value::Float(400.0)),
                p(props::HEIGHT, Value::Float(400.0)),
            ],
        };
        Self::with(Document {
            min_runtime: Version { major: 1, minor: 0 },
            objects: vec![board],
        })
    }

    /// Reads a `.vbie` or `.vbie.json` file.
    pub fn open(bytes: &[u8]) -> Result<Editor, EditError> {
        let (doc, _) = from_bytes(bytes).map_err(EditError::BadFile)?;
        let mut editor = Self::with(doc);
        editor.block = read_block(bytes);
        Ok(editor)
    }

    fn with(doc: Document) -> Editor {
        Editor {
            doc: EditDocument::new(doc),
            history: History::default(),
            tx: None,
            revision: 0,
            dirty_mask: DIRTY_TREE | DIRTY_PROPS | DIRTY_DRAW | DIRTY_ASSETS,
            preview: Preview::new(),
            out: Encoder::new(),
            play: None,
            block: None,
            clip_source: String::new(),
        }
    }

    pub fn document(&self) -> &Document {
        self.doc.document()
    }

    /// +1 (wrapping) on every document change.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// Bitmask of subsystems dirtied since the last [`Editor::clear_dirty_mask`].
    pub fn dirty_mask(&self) -> u32 {
        self.dirty_mask
    }

    pub fn clear_dirty_mask(&mut self) {
        self.dirty_mask = 0;
    }

    /// Applies a batch atomically: a failing command reverts the whole batch. Outside a
    /// transaction the batch is its own transaction (validated, one undo step).
    /// Returns the ids of the `create` commands, in order.
    pub fn apply(&mut self, cmds: &[Command]) -> Result<Vec<u32>, EditError> {
        self.apply_batch(
            cmds.len(),
            &mut (),
            |_, i, _| Ok(cmds[i].clone()),
            |_, _, _| Ok(()),
        )
        .map_err(|(_, e)| e)
    }

    /// Applies `count` commands produced sequentially, rolling back the whole batch on error.
    /// `on_step` receives `(state, index, created_by_step)` right after each step applies.
    pub(crate) fn apply_batch<S, F, G>(
        &mut self,
        count: usize,
        state: &mut S,
        mut next_cmd: F,
        mut on_step: G,
    ) -> Result<Vec<u32>, (usize, EditError)>
    where
        F: FnMut(&mut S, usize, &EditDocument) -> Result<Command, EditError>,
        G: FnMut(&mut S, usize, &[u32]) -> Result<(), EditError>,
    {
        let mut created = Vec::new();
        let mut last_created = Vec::new();
        let mut records = Vec::new();
        for i in 0..count {
            let cmd = match next_cmd(state, i, &self.doc) {
                Ok(cmd) => cmd,
                Err(e) => {
                    self.discard(records);
                    return Err((i, e));
                }
            };
            last_created.clear();
            if let Err(e) = self.apply_one(&cmd, None, &mut last_created, &mut records) {
                self.discard(records);
                return Err((i, e));
            }
            if let Err(e) = on_step(state, i, &last_created) {
                self.discard(records);
                return Err((i, e));
            }
            created.extend_from_slice(&last_created);
        }
        if records.is_empty() {
            return Ok(created);
        }
        let impact = classify_impact(&self.doc, &records);
        match &mut self.tx {
            Some(tx) => records.into_iter().for_each(|u| tx.push(u)),
            None => {
                let mut tx = Transaction::default();
                records.into_iter().for_each(|u| tx.push(u));
                if let Err(e) = self.check() {
                    self.discard(tx.into_records());
                    return Err((count.saturating_sub(1), e));
                }
                self.history.push(tx.into_records());
            }
        }
        self.bump_impact(impact);
        Ok(created)
    }

    /// Expands `cmd` when compound (Call 1) and applies it one command at a time, so later
    /// commands see earlier ones (an expanded compound command expands in turn, e.g. the
    /// `place` of `group` sees the new Group); `created` gets the roots (Call 3).
    /// With `key` (inside `keyed`, P2c Call 7) animatable sets become `setKeyframe`, and
    /// `transform`/`setSize` read the pose and key what they write; other compound commands
    /// expand without it, on the base pose.
    fn apply_one(
        &mut self,
        cmd: &Command,
        key: Option<KeyAt>,
        created: &mut Vec<u32>,
        records: &mut Vec<Undo>,
    ) -> Result<(), EditError> {
        if let Command::Keyed {
            animation_id,
            time,
            commands,
        } = cmd
        {
            if commands.iter().any(|c| matches!(c, Command::Keyed { .. })) {
                return Err(keyed::nested());
            }
            if !records.is_empty() {
                self.preview.mark_structure(); // earlier commands may have added the animation
            }
            let at = keyed::key_at(&self.doc, &mut self.preview, *animation_id, *time)?;
            for c in commands {
                self.apply_one(c, Some(at), created, records)?;
            }
            return Ok(());
        }
        if let Command::SetKeyframe {
            interpolation: Some(interpolation),
            ..
        } = cmd
        {
            // The keyframe first (created or updated in place), then how its segment eases.
            let mut plain = cmd.clone();
            if let Command::SetKeyframe { interpolation, .. } = &mut plain {
                *interpolation = None;
            }
            let mut made = Vec::new();
            self.apply_one(&plain, key, &mut made, records)?;
            if let Some(&keyframe) = made.first() {
                let ease = Command::SetInterpolation {
                    ids: vec![keyframe],
                    interpolation: interpolation.clone(),
                };
                self.apply_one(&ease, None, &mut Vec::new(), records)?;
            }
            created.extend(made);
            return Ok(());
        }
        if let Command::StaggerKeyframes {
            animation_id,
            ids,
            delay,
        } = cmd
        {
            crate::keyframe::finite("delay", *delay)?;
            for (index, &object_id) in ids.iter().enumerate() {
                let keys =
                    crate::keyframe_edit::object_keyframes(&self.doc, *animation_id, object_id)?;
                let delta = *delay * index as f32;
                if keys.is_empty() || delta == 0.0 {
                    continue;
                }
                let shift = Command::MoveKeyframe { ids: keys, delta };
                self.apply_one(&shift, None, &mut Vec::new(), records)?;
            }
            return Ok(());
        }
        if let Command::PasteKeyframes {
            animation_id,
            time,
            keyframes,
        } = cmd
        {
            if !records.is_empty() {
                self.preview.mark_structure();
            }
            let (duration, clamped_start) =
                crate::keyframe_edit::paste_keyframes_check(&self.doc, *animation_id, *time)?;
            for k in keyframes {
                if !k.offset.is_finite() || k.offset < 0.0 {
                    return Err(EditError::NonFinite { key: "offset" });
                }
                if self.doc.get(k.target_id).is_none() {
                    continue;
                }
                let at = crate::keyframe::clamp_time(
                    duration,
                    (f64::from(clamped_start) + f64::from(k.offset)) as f32,
                );
                let set_cmd = Command::SetKeyframe {
                    animation_id: *animation_id,
                    id: k.target_id,
                    key: crate::command::Key::Name(k.key.clone()),
                    time: at,
                    value: k.value.clone(),
                    interpolation: None,
                };
                let mut made = Vec::new();
                self.apply_one(&set_cmd, None, &mut made, records)?;
                if let Some(&kf_id) = made.first() {
                    created.push(kf_id);
                    if !matches!(k.interpolation, crate::Interpolation::Linear) {
                        let interp_cmd = Command::SetInterpolation {
                            ids: vec![kf_id],
                            interpolation: k.interpolation.clone(),
                        };
                        self.apply_one(&interp_cmd, None, &mut Vec::new(), records)?;
                    }
                }
            }
            return Ok(());
        }
        if let Command::Place {
            ids,
            parent_id,
            index,
        } = cmd
        {
            if !records.is_empty() {
                self.preview.mark_structure();
            }
            let x = crate::place::expand_with_preview(
                &self.doc,
                &mut self.preview,
                ids,
                *parent_id,
                *index,
                key,
            )?;
            for c in &x.cmds {
                self.apply_one(c, None, &mut Vec::new(), records)?;
            }
            created.extend(x.roots);
            return Ok(());
        }
        if let Some(c) = key.and_then(|at| keyed::routed(&self.doc, cmd, at)) {
            return self.apply_one(&c, None, &mut Vec::new(), records);
        }
        let pose_key = key.filter(|_| {
            matches!(
                cmd,
                Command::Transform { .. } | Command::SetSize { .. } | Command::Paste { .. }
            )
        });
        let child_key = key.filter(|_| {
            matches!(
                cmd,
                Command::Transform { .. }
                    | Command::SetSize { .. }
                    | Command::Group { .. }
                    | Command::Ungroup { .. }
            )
        });
        let mut nodes = Vec::new();
        let mut inst: Option<&Instance> = None;
        if matches!(
            cmd,
            Command::Transform { .. }
                | Command::SetSize { .. }
                | Command::BindSkin { .. }
                | Command::BooleanOp { .. }
                | Command::Paste { .. }
        ) {
            if !records.is_empty() {
                self.preview.mark_structure(); // earlier commands of this batch moved things
            }
            let pose = match pose_key {
                Some(at) => self.preview.pose(&self.doc, Some(at.animation), at.time)?,
                None => Pose::BASE,
            };
            inst = self
                .preview
                .instance(self.doc.document(), pose)
                .map(|i| &*i);
            nodes = inst.map(Instance::nodes).unwrap_or_default();
        }
        let posed = pose_key.and(inst);
        let base = |o: &_, k| keyed::posed(posed, o, k);
        if let Command::Transform { ids, matrix } = cmd {
            let puts = transform::expand(&self.doc, &nodes, ids, *matrix, &base)?;
            let Some(at) = pose_key else {
                for r in puts {
                    records.extend(apply(&mut self.doc, r, created));
                }
                return Ok(());
            };
            for c in keyed::keys(at, puts) {
                self.apply_one(&c, None, &mut Vec::new(), records)?;
            }
            return Ok(());
        }
        let Some(x) = compound::expand(&self.doc, &nodes, cmd, &self.clip_source, &base, posed)?
        else {
            let r = resolve(&self.doc, cmd)?;
            records.extend(apply(&mut self.doc, r, created));
            return Ok(());
        };
        for c in &x.cmds {
            self.apply_one(c, child_key, &mut Vec::new(), records)?;
        }
        created.extend(x.roots);
        Ok(())
    }

    /// Imports `svg` as one Group named `name` on top of the first artboard, at `at`, as one
    /// undo step. Returns the Group id (Calls 13, 21). Not inside a transaction.
    pub fn import_svg(
        &mut self,
        svg: &str,
        name: &str,
        at: [f32; 2],
    ) -> Result<(u32, ImportReport), EditError> {
        self.closed()?;
        self.apply_svg(svg, name, at)
    }

    /// Apply the import through the caller's existing undo scope, if any.
    pub(crate) fn apply_svg(
        &mut self,
        svg: &str,
        name: &str,
        at: [f32; 2],
    ) -> Result<(u32, ImportReport), EditError> {
        if svg.len() > MAX_BYTES {
            return Err(EditError::BadSvg("the file is over 16 MiB".into()));
        }
        let board = first_artboard(&self.doc).ok_or(EditError::NoArtboard)?.id();
        let id = self.doc.next_id();
        let (cmds, report) = svg_commands(svg, name, id, board, at)?;
        // A value the bake let through but a property refuses (e.g. a stroke width scaled
        // past f32) is the SVG's fault; other errors (e.g. a full document) keep their code.
        self.apply(&cmds).map_err(|e| match e {
            EditError::NonFinite { .. } | EditError::WrongKind { .. } => {
                EditError::BadSvg(e.to_string())
            }
            e => e,
        })?;
        Ok((id, report))
    }

    /// Imports Figma REST/Plugin JSON as one Group named `name` on top of the active/first
    /// artboard, at `at`, as one undo step. Returns the Group id. Not inside a transaction.
    pub fn import_figma(
        &mut self,
        json: &str,
        name: &str,
        at: [f32; 2],
    ) -> Result<(u32, FigmaImportReport), EditError> {
        self.closed()?;
        self.apply_figma(json, name, at)
    }

    /// Apply the Figma import through the caller's existing undo scope, if any.
    pub(crate) fn apply_figma(
        &mut self,
        json: &str,
        name: &str,
        at: [f32; 2],
    ) -> Result<(u32, FigmaImportReport), EditError> {
        if json.len() > MAX_FIGMA_BYTES {
            return Err(EditError::BadFigma("Figma JSON exceeds 8 MiB".into()));
        }
        let board = self.active_artboard().ok_or(EditError::NoArtboard)?;
        let default_font = self
            .doc
            .document()
            .objects
            .iter()
            .find(|o| o.type_key == types::FONT_ASSET)
            .map(Object::id);
        let id = self.doc.next_id();
        let (cmds, report) = figma_commands(json, name, id, board, at, default_font)?;
        self.apply(&cmds).map_err(|e| match e {
            EditError::NonFinite { .. } | EditError::WrongKind { .. } => {
                EditError::BadFigma(e.to_string())
            }
            e => e,
        })?;
        Ok((id, report))
    }

    pub(crate) fn in_transaction(&self) -> bool {
        self.tx.is_some()
    }

    pub fn begin(&mut self) -> Result<(), EditError> {
        if self.tx.is_some() {
            return Err(EditError::TransactionOpen);
        }
        self.tx = Some(Transaction::default());
        Ok(())
    }

    /// Validates the document; on error the transaction rolls back and `Invalid` is returned.
    pub fn commit(&mut self) -> Result<(), EditError> {
        let tx = self.tx.take().ok_or(EditError::NoTransaction)?;
        if let Err(e) = self.check() {
            self.revert(tx.into_records());
            return Err(e);
        }
        self.history.push(tx.into_records());
        Ok(())
    }

    pub fn rollback(&mut self) -> Result<(), EditError> {
        let tx = self.tx.take().ok_or(EditError::NoTransaction)?;
        self.revert(tx.into_records());
        Ok(())
    }

    /// Drop undo and redo records for hosts that do not expose history.
    pub fn clear_history(&mut self) -> Result<(), EditError> {
        self.closed()?;
        self.history = History::default();
        Ok(())
    }

    pub fn undo(&mut self) -> Result<bool, EditError> {
        self.closed()?;
        let Some(reverted) = self.history.undo_records(&mut self.doc) else {
            return Ok(false);
        };
        let impact = classify_impact(&self.doc, reverted);
        self.bump_impact(impact);
        Ok(true)
    }

    pub fn redo(&mut self) -> Result<bool, EditError> {
        self.closed()?;
        let Some(reapplied) = self.history.redo_records(&mut self.doc) else {
            return Ok(false);
        };
        let impact = classify_impact(&self.doc, reapplied);
        self.bump_impact(impact);
        Ok(true)
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Selects the active artboard for queries and drawing (`None` = first artboard).
    pub fn set_active_artboard(&mut self, id: Option<u32>) -> Result<(), EditError> {
        if let Some(target) = id {
            let obj = self.doc.get(target).ok_or(EditError::UnknownId(target))?;
            if obj.type_key != types::ARTBOARD {
                return Err(EditError::BadCommand(format!(
                    "object {target} is not an Artboard"
                )));
            }
        }
        self.preview.set_artboard(id);
        self.bump();
        Ok(())
    }

    pub fn active_artboard(&self) -> Option<u32> {
        crate::artboard::resolve_artboard(&self.doc, self.preview.artboard_id())
            .map(|(_, b)| b.id())
    }

    pub fn query(&mut self, q: &Query) -> Result<serde_json::Value, EditError> {
        run(&self.doc, &mut self.preview, q, &self.clip_source)
    }

    /// The `source` of the clips `copy` returns; a `paste` keeps references to objects
    /// outside its clip only when its `source` is this non-empty value. Empty by default.
    pub fn set_clip_source(&mut self, source: &str) {
        self.clip_source = source.to_owned();
    }

    /// Draws the first artboard in artboard units at `time` of the Animation object
    /// `animation`, or at its base values for `None` (Call 1); returns
    /// `draw_list().len()` (0 without a drawable artboard). The first list after a
    /// document change stands alone; later ones carry only updates (Call 2).
    pub fn draw(&mut self, animation: Option<u32>, time: f32) -> Result<usize, EditError> {
        let pose = self.preview.pose(&self.doc, animation, time)?;
        self.preview.draw(self.doc.document(), pose, &mut self.out);
        Ok(self.out.as_bytes().len())
    }

    /// A PNG of the first artboard at the pose, fitted (`Contain`) into `width` × `height`
    /// (Call 13). `time` is animation time, clamped to `[0, duration]`, not looped; it must
    /// be finite. Each side is in `1..=8192` and the area at most 4096 × 4096 pixels, else
    /// `render`. Drawn from a fresh instance, so the preview and the next `draw` are untouched.
    pub fn render_frame(
        &mut self,
        animation: Option<u32>,
        time: f32,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, EditError> {
        crate::render::frame(
            &self.doc,
            &mut self.preview,
            (animation, time),
            width,
            height,
        )
    }

    /// Renders 1..=16 evenly spaced frames into one PNG, separated by dark pixels.
    pub fn render_strip(
        &mut self,
        animation: Option<u32>,
        from: f32,
        to: f32,
        count: u32,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, EditError> {
        crate::render::strip(
            &self.doc,
            &mut self.preview,
            (animation, from, to),
            count,
            width,
            height,
        )
    }

    pub fn draw_list(&self) -> &[u8] {
        self.out.as_bytes()
    }

    /// Makes the next `draw` stand alone, with every `DEFINE_PATH` and `DEFINE_IMAGE`
    /// (e.g. for a fresh replayer); the preview is rebuilt.
    pub fn invalidate_draw(&mut self) {
        self.preview.reset_draw_tracking();
        self.dirty_mask |= DIRTY_DRAW;
    }

    fn closed(&self) -> Result<(), EditError> {
        match self.tx {
            Some(_) => Err(EditError::TransactionOpen),
            None => Ok(()),
        }
    }

    fn check(&self) -> Result<(), EditError> {
        validate_ref(self.doc.document()).map_err(EditError::Invalid)
    }

    /// Reverts a failed batch, which never became a document change; the preview may have
    /// been rebuilt mid-batch.
    fn discard(&mut self, records: Vec<Undo>) {
        if !records.is_empty() {
            revert_step(&mut self.doc, records);
            self.preview.mark_dirty();
        }
    }

    fn revert(&mut self, records: Vec<Undo>) {
        if !records.is_empty() {
            // A drag preview rolls back on every move: only what it touched is dirty.
            let undone = revert_step(&mut self.doc, records);
            let impact = classify_impact(&self.doc, &undone);
            self.bump_impact(impact);
        }
    }

    fn bump_impact(&mut self, impact: EditImpact) {
        self.revision = self.revision.wrapping_add(1);
        self.play = None;
        match impact {
            EditImpact::Metadata => {
                self.preview.invalidate_file();
                self.dirty_mask |= DIRTY_TREE | DIRTY_PROPS;
            }
            EditImpact::SlotPatch { keys, tree_dirty } => {
                if tree_dirty || keys.iter().any(|&(_, k)| k == props::OPACITY) {
                    self.dirty_mask |= DIRTY_TREE;
                }
                self.preview.mark_slot_patch(keys);
                self.dirty_mask |= DIRTY_PROPS | DIRTY_DRAW;
            }
            EditImpact::Structure => {
                self.preview.mark_structure();
                self.dirty_mask |= DIRTY_TREE | DIRTY_PROPS | DIRTY_DRAW;
            }
            EditImpact::Assets => {
                self.preview.mark_dirty();
                self.dirty_mask |= DIRTY_TREE | DIRTY_PROPS | DIRTY_DRAW | DIRTY_ASSETS;
            }
        }
    }

    fn bump(&mut self) {
        self.bump_impact(EditImpact::Assets);
    }
}

fn classify_impact(doc: &EditDocument, records: &[Undo]) -> EditImpact {
    let is_asset_type = |t: u16| t == types::IMAGE_ASSET || t == types::FONT_ASSET;
    let mut keys = Vec::new();
    let mut tree_dirty = false;
    let mut patch_only = true;
    for u in records {
        match u {
            Undo::Insert { object, .. } if is_asset_type(object.type_key) => {
                return EditImpact::Assets;
            }
            Undo::InsertMany { objects }
                if objects.iter().any(|(_, o)| is_asset_type(o.type_key)) =>
            {
                return EditImpact::Assets;
            }
            Undo::Insert { .. }
            | Undo::Remove { .. }
            | Undo::InsertMany { .. }
            | Undo::RemoveMany { .. } => {
                patch_only = false;
            }
            Undo::Prop { id, key, .. } => {
                let Some(obj) = doc.get(*id) else {
                    return EditImpact::Assets;
                };
                if is_asset_type(obj.type_key) {
                    return EditImpact::Assets;
                }
                if is_slot_patchable_prop(obj.type_key, *key) {
                    keys.push((*id, *key));
                } else if *key == props::NAME {
                    tree_dirty = true;
                } else {
                    patch_only = false;
                }
            }
        }
    }
    if patch_only && keys.is_empty() {
        EditImpact::Metadata
    } else if patch_only {
        EditImpact::SlotPatch { keys, tree_dirty }
    } else {
        EditImpact::Structure
    }
}
