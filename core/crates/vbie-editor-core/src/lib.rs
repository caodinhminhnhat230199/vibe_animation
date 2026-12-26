//! Editor core: the edit document, its validated commands, transactions, history,
//! preview draw list and queries.

mod animations;
mod artboard;
mod boolean_ops;
mod clip;
mod command;
mod compound;
mod constraints;
mod doc;
mod edit;
mod editor;
mod error;
mod figma_import;
mod figma_vector;
mod history;
mod image_import;
mod inspect;
mod inspect_ai;
mod io;
mod keyed;
mod keyframe;
mod keyframe_edit;
mod layout;
mod measure;
mod mesh_geom;
mod mesh_image;
mod mesh_triangulate;
mod mesh_weights;
mod motion_lint;
mod place;
mod play;
mod preview;
mod props;
mod psd;
mod psd_import;
mod query;
mod raster_analysis;
mod raster_artwork;
mod raster_curves;
mod raster_ink;
mod raster_joints;
mod raster_matte;
mod raster_parts;
mod raster_semantics;
mod raster_trace;
mod raster_underpaint;
mod render;
mod resolve;
mod rig;
mod rig_character;
mod rig_query;
mod schema;
mod size;
mod skin_points;
mod sm_edit;
mod sm_link;
mod sm_query;
mod structure;
mod summary;
mod svg;
mod svg_bake;
mod svg_paint;
mod text;
pub mod tools;
mod transform;
mod value;
mod viewmodel;

pub use command::{
    BooleanKind, Command, ConstraintKind, DistanceMode, InputKind, Key, ListenerAction, NewObject,
    ShapeKind, StateKind, VertexIn, WeightIn, parse_commands,
};
pub use doc::EditDocument;
pub use editor::Editor;
pub use error::EditError;
pub use figma_import::{
    FigmaImportReport, MAX_FIGMA_BYTES, MAX_FIGMA_DEPTH, MAX_FIGMA_NODES, figma_commands,
};
pub use keyframe::Interpolation;
pub use mesh_geom::MeshDensity;
pub use mesh_image::MeshSummary;
pub use preview::{DIRTY_ASSETS, DIRTY_DRAW, DIRTY_PROPS, DIRTY_TREE};
pub use psd::MAX_PSD_BYTES;
pub use psd_import::{PsdImportReport, PsdLayer};
pub use query::{Query, parse_query};
pub use raster_artwork::{
    RasterFit, RasterFitBox, RasterFitPreset, RasterImport, RasterLayer, RasterRegion,
};
pub use rig_character::{
    CharacterRigReport, PartParent, RigBoneSummary, RigMeshMode, RigPart, SkippedMesh,
};
pub use schema::command_schema;
pub use svg::{ImportReport, svg_commands};
