//! Parsed, immutable animation file shared between instances.

use vbie_draw::ImageMime;

use crate::RuntimeError;
use crate::build;
use crate::model::artboard::ArtboardDef;

pub struct File {
    pub(crate) artboards: Vec<ArtboardDef>,
    /// Image assets in file order; index + 1 is the image id.
    pub(crate) assets: Vec<(ImageMime, Vec<u8>)>,
}

impl File {
    /// Alias of [`File::from_bytes`].
    pub fn from_json(bytes: &[u8]) -> Result<File, RuntimeError> {
        Self::from_bytes(bytes)
    }

    /// Parses `.vbie` binary or `.vbie.json` bytes (auto-detected).
    pub fn from_bytes(bytes: &[u8]) -> Result<File, RuntimeError> {
        let objs = vbie_format::from_bytes(bytes)?.0.objects;
        Ok(File {
            artboards: build::artboards(&objs),
            assets: build::assets(&objs),
        })
    }

    pub fn artboard_size(&self, index: usize) -> Option<(f32, f32)> {
        self.artboards.get(index).map(|a| (a.width, a.height))
    }

    pub fn artboard_names(&self) -> Vec<&str> {
        self.artboards.iter().map(|a| a.name.as_str()).collect()
    }
}
