//! Runtime for vbie animations.

pub mod animation;
mod build;
mod component;
mod emit;
mod error;
mod file;
mod fit;
mod geom;
pub mod hit;
mod instance;
mod layout;
mod model;
mod path_cache;
mod state_machine;
pub mod text;
mod viewmodel;

// Lets unit tests share `tests/common` (written against the public paths).
#[cfg(test)]
extern crate self as vbie_runtime;

pub use component::{MAX_COMPONENT_DEPTH, MAX_COMPONENT_INSTANCES};
pub use error::RuntimeError;
pub use file::File;
pub use fit::{Fit, Viewport, fit_matrix};
pub use geom::sample_points;
pub use instance::{Instance, NodeView};
pub use state_machine::{
    Event, InputInfo, InputValue, LayerDebugState, MAX_EVENT_NAME, MAX_EVENT_PAYLOAD, MAX_EVENTS,
    MAX_LISTENERS, MAX_POINTER_EVENTS, MAX_STATES, PointerKind, events_json, inputs_json,
};
pub use viewmodel::{VmPropInfo, vm_properties_json};
