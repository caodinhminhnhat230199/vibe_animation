//! Golden draw lists for the bounce fixture; the contract for the TS and Dart decoders.

use std::path::PathBuf;
use std::sync::Arc;

use vbie_draw::{Encoder, debug_dump, decode};
use vbie_format::{read_json, write_binary};
use vbie_runtime::{File, Fit, Instance, Viewport};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

#[test]
fn bounce_matches_golden() {
    let file = Arc::new(
        File::from_json(&std::fs::read(fixtures().join("bounce.vbie.json")).unwrap()).unwrap(),
    );
    let update = std::env::var_os("VBIE_UPDATE_GOLDEN").is_some_and(|v| v == "1");
    let dir = fixtures().join("golden/bounce");
    let view = Viewport {
        width: 200.0,
        height: 200.0,
        fit: Fit::Contain,
    };
    for t in [0.0_f32, 0.25, 0.5, 1.0] {
        let mut inst = Instance::new(file.clone(), None, None).unwrap();
        inst.advance(t);
        let mut enc = Encoder::new();
        inst.draw(view, &mut enc);
        let bytes = enc.as_bytes();
        let text = debug_dump(&decode(bytes).unwrap());
        let stem = format!("t{:04}", (t * 1000.0).round() as u32);
        let (bin, txt) = (
            dir.join(format!("{stem}.bin")),
            dir.join(format!("{stem}.txt")),
        );
        if update {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&bin, bytes).unwrap();
            std::fs::write(&txt, &text).unwrap();
        } else {
            assert_eq!(std::fs::read_to_string(&txt).unwrap(), text, "{stem}.txt");
            assert_eq!(std::fs::read(&bin).unwrap(), bytes, "{stem}.bin");
        }
    }
}

#[test]
fn bounce_binary_matches_golden() {
    let json = std::fs::read(fixtures().join("bounce.vbie.json")).unwrap();
    let bin = write_binary(&read_json(&json).unwrap().0);
    let file = Arc::new(File::from_bytes(&bin).unwrap());
    let dir = fixtures().join("golden/bounce");
    let view = Viewport {
        width: 200.0,
        height: 200.0,
        fit: Fit::Contain,
    };
    for t in [0.0_f32, 0.25, 0.5, 1.0] {
        let mut inst = Instance::new(file.clone(), None, None).unwrap();
        inst.advance(t);
        let mut enc = Encoder::new();
        inst.draw(view, &mut enc);
        let stem = format!("t{:04}", (t * 1000.0).round() as u32);
        assert_eq!(
            std::fs::read(dir.join(format!("{stem}.bin"))).unwrap(),
            enc.as_bytes(),
            "{stem}.bin"
        );
        let text = debug_dump(&decode(enc.as_bytes()).unwrap());
        assert_eq!(
            std::fs::read_to_string(dir.join(format!("{stem}.txt"))).unwrap(),
            text,
            "{stem}.txt"
        );
    }
}
