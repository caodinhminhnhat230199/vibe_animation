//! Image goldens: every `t####` draw-list golden rendered at its artboard size
//! (`contract` and the `s####` frames excluded). Exact pixel equality.
//! Run with `VBIE_UPDATE_GOLDEN=1` to (re)write the PNGs.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use vbie_raster::{Pixmap, render};

/// Golden dir and the artboard size its `.bin` files were drawn at.
const SIZES: &[(&str, u32, u32)] = &[
    ("animation", 400, 400),
    ("bounce", 200, 200),
    ("clip", 320, 240),
    ("effects", 400, 400),
    ("groups", 400, 400),
    ("images", 320, 160),
    ("kitchen-sink", 400, 400),
    ("kitchen-sink-B", 200, 200),
    ("loading-success", 200, 200),
    ("paint", 320, 320),
    ("shapes", 320, 320),
];
const STEMS: [&str; 4] = ["t0000", "t0250", "t0500", "t1000"];

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

#[test]
fn images_match_goldens() {
    let update = std::env::var_os("VBIE_UPDATE_GOLDEN").is_some_and(|v| v == "1");
    for &(dir, w, h) in SIZES {
        let out = fixtures().join("golden-img").join(dir);
        for stem in STEMS {
            let bin = std::fs::read(fixtures().join(format!("golden/{dir}/{stem}.bin"))).unwrap();
            let pixmap = render(&bin, w, h).unwrap();
            let png = out.join(format!("{stem}.png"));
            if update {
                std::fs::create_dir_all(&out).unwrap();
                pixmap.save_png(&png).unwrap();
            } else {
                let want = Pixmap::decode_png(&std::fs::read(&png).unwrap()).unwrap();
                assert_eq!((want.width(), want.height()), (w, h), "{dir}/{stem}");
                assert!(want.data() == pixmap.data(), "{dir}/{stem} pixels differ");
            }
        }
    }
    let dirs: BTreeSet<String> = std::fs::read_dir(fixtures().join("golden-img"))
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_dir())
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    let want: BTreeSet<String> = SIZES.iter().map(|s| s.0.to_string()).collect();
    assert_eq!(dirs, want);
}
