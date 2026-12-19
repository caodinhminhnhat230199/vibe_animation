//! Fixture draw lists shared by the parity and hardware tests.
#![allow(clippy::expect_used, dead_code)]

use std::path::PathBuf;
use std::sync::Arc;
use vbie_draw::Encoder;
use vbie_runtime::{File, Fit, Instance, Viewport};

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures")
        .join(format!("{name}.vbie.json"))
}

pub fn render_fixture_draw_list(name: &str, time: f32) -> (Vec<u8>, u32, u32) {
    let bytes = std::fs::read(fixture_path(name)).expect("read fixture");
    let file = Arc::new(File::from_bytes(&bytes).expect("parse fixture"));
    let (width, height) = file.artboard_size(0).expect("artboard size");
    let mut inst = Instance::new(file, None, None).expect("instance");
    inst.advance(time);
    let mut enc = Encoder::new();
    inst.draw(
        Viewport {
            width,
            height,
            fit: Fit::Contain,
        },
        &mut enc,
    );
    (
        enc.as_bytes().to_vec(),
        width.max(1.0) as u32,
        height.max(1.0) as u32,
    )
}
