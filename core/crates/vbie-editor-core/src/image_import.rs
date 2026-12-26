//! `import_image`: a PNG or JPEG as one Image layer over its own ImageAsset.

use crate::compound::node;
use crate::raster_artwork::{asset_budget, bad, decode};
use crate::{Command, EditError, Editor};
use serde_json::json;
use vbie_format::{Value, value_to_json};
use vbie_schema::{prop_def, props};

impl Editor {
    /// Places the picture on top of the active artboard, centered on `center` (default: the middle of the
    /// artboard), at its own size or scaled down to fit the artboard. The bytes are stored as given. Returns the
    /// Image id. One undo step; joins an open transaction.
    pub fn import_image(
        &mut self,
        bytes: &[u8],
        name: &str,
        center: Option<[f32; 2]>,
    ) -> Result<u32, EditError> {
        let board = crate::query::active_artboard(&self.doc).ok_or(EditError::NoArtboard)?;
        let [board_w, board_h] =
            [props::WIDTH, props::HEIGHT].map(|key| crate::doc::float_or_default(board, key));
        let [x, y] = center.unwrap_or([board_w / 2.0, board_h / 2.0]);
        if !x.is_finite() || !y.is_finite() {
            return Err(EditError::NonFinite { key: "center" });
        }
        let image = decode(bytes)?;
        if bytes.len() > asset_budget(self.document()) {
            return Err(bad("the pictures and fonts of a document share 8 MiB"));
        }
        let (w, h) = (image.width() as f32, image.height() as f32);
        let scale = (board_w / w).min(board_h / h).min(1.0);
        let def = prop_def(props::BYTES).ok_or_else(|| bad("image bytes schema missing"))?;
        let bytes_json: serde_json::Value =
            serde_json::from_str(&value_to_json(def, &Value::Bytes(bytes.to_vec())))
                .map_err(|_| bad("could not store the picture"))?;
        let mime = if bytes.starts_with(b"\xff\xd8") {
            "jpeg"
        } else {
            "png"
        };
        let board_id = board.id();
        let asset_id = self.doc.next_id();
        let image_id = asset_id
            .checked_add(1)
            .ok_or_else(|| bad("object IDs exhausted"))?;
        let mut asset = node(
            "ImageAsset",
            json!({"mime": mime, "bytes": bytes_json}),
            Vec::new(),
        );
        asset.id = Some(asset_id);
        let mut layer = node(
            "Image",
            json!({"name": name, "assetId": asset_id, "x": x, "y": y,
                "width": w * scale, "height": h * scale}),
            Vec::new(),
        );
        layer.id = Some(image_id);
        layer.parent_id = Some(board_id);
        self.apply(&[asset, layer].map(|object| Command::Create {
            object,
            index: None,
        }))?;
        Ok(image_id)
    }
}
