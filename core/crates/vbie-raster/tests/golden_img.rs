//! Image goldens: every `t####` draw-list golden rendered at its artboard size
//! (`contract` and the `s####` frames excluded), and every scenario frame
//! `golden-scenario/<name>/NN.bin` (plan Call 12). Exact pixel equality.
//! Run with `VBIE_UPDATE_GOLDEN=1` to (re)write the PNGs.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use vbie_raster::{Pixmap, render};

/// Golden dir and the artboard size its `.bin` files were drawn at.
const SIZES: &[(&str, u32, u32)] = &[
    ("animation", 400, 400),
    ("auto-layout", 320, 160),
    ("bounce", 200, 200),
    ("button", 200, 200),
    ("clip", 320, 240),
    ("components-vm", 320, 160),
    ("effects", 400, 400),
    ("groups", 400, 400),
    ("images", 320, 160),
    ("image-minification", 96, 80),
    ("kitchen-sink", 400, 400),
    ("kitchen-sink-B", 200, 200),
    ("layer-effects", 320, 200),
    ("multi-effects", 320, 200),
    ("loading-success", 200, 200),
    ("lock-toggle", 320, 320),
    ("masks", 320, 240),
    ("mesh-rig", 320, 240),
    ("mesh-image-arm", 240, 160),
    ("paint", 320, 320),
    ("rig-ik", 360, 240),
    ("rig-skin", 360, 240),
    ("shapes", 320, 320),
    ("text", 360, 240),
    ("text-path", 360, 240),
];
const STEMS: [&str; 4] = ["t0000", "t0250", "t0500", "t1000"];

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

fn update() -> bool {
    std::env::var_os("VBIE_UPDATE_GOLDEN").is_some_and(|v| v == "1")
}

/// Renders `bin` at `w`×`h` and writes it to `png` under update, else compares.
fn check(bin: &[u8], w: u32, h: u32, png: &std::path::Path) {
    let pixmap = render(bin, w, h).unwrap();
    if update() {
        std::fs::create_dir_all(png.parent().unwrap()).unwrap();
        pixmap.save_png(png).unwrap();
    } else {
        let want = Pixmap::decode_png(&std::fs::read(png).unwrap()).unwrap();
        assert_eq!((want.width(), want.height()), (w, h), "{}", png.display());
        assert!(
            want.data() == pixmap.data(),
            "{} pixels differ",
            png.display()
        );
    }
}

/// The subdirectories of `fixtures/<dir>`.
fn dirs(dir: &str) -> BTreeSet<String> {
    std::fs::read_dir(fixtures().join(dir))
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_dir())
        .map(|e| e.file_name().into_string().unwrap())
        .collect()
}

#[test]
fn images_match_goldens() {
    for &(dir, w, h) in SIZES {
        for stem in STEMS {
            let bin = std::fs::read(fixtures().join(format!("golden/{dir}/{stem}.bin"))).unwrap();
            let png = fixtures().join(format!("golden-img/{dir}/{stem}.png"));
            check(&bin, w, h, &png);
        }
    }
    let want: BTreeSet<String> = SIZES.iter().map(|s| s.0.to_string()).collect();
    assert_eq!(dirs("golden-img"), want);
}

/// `view.width` and `view.height` of a scenario's JSON text.
fn view_size(json: &str) -> (u32, u32) {
    let v: serde_json::Value = serde_json::from_str(json).unwrap();
    let side = |key: &str| u32::try_from(v["view"][key].as_u64().unwrap()).unwrap();
    (side("width"), side("height"))
}

/// Every `golden-scenario/<name>/NN.bin` rendered at its scenario's view size.
#[test]
fn scenario_images_match_goldens() {
    let mut names = BTreeSet::new();
    for entry in std::fs::read_dir(fixtures().join("scenarios")).unwrap() {
        let path = entry.unwrap().path();
        let Some(name) = path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .strip_suffix(".json")
        else {
            continue;
        };
        let json = std::fs::read_to_string(&path).unwrap();
        let (w, h) = view_size(&json);
        let dir = fixtures().join("golden-scenario").join(name);
        let mut frames: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "bin"))
            .collect();
        frames.sort();
        assert!(!frames.is_empty(), "{name}");
        for bin in frames {
            check(
                &std::fs::read(&bin).unwrap(),
                w,
                h,
                &bin.with_extension("png"),
            );
        }
        names.insert(name.to_owned());
    }
    assert!(names.contains("button"));
    assert_eq!(dirs("golden-scenario"), names);
}
