#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixture(p: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures")
        .join(p)
}

fn tmp(test: &str, ext: &str) -> PathBuf {
    std::env::temp_dir().join(format!("vbie-{}-{test}{ext}", std::process::id()))
}

fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vbie"))
        .args(args)
        .output()
        .unwrap()
}

fn runs(args: &[&str]) -> Output {
    let a: Vec<&std::ffi::OsStr> = args.iter().map(|s| s.as_ref()).collect();
    run(&a)
}

fn convert(input: &Path, out: &Path) {
    let o = run(&["convert".as_ref(), input.as_os_str(), out.as_os_str()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(o.stdout.is_empty());
}

#[test]
fn convert_json_to_binary_matches_fixture() {
    let out = tmp("j2b", ".vbie");
    convert(&fixture("bounce.vbie.json"), &out);
    assert_eq!(
        std::fs::read(&out).unwrap(),
        std::fs::read(fixture("bounce.vbie")).unwrap()
    );
}

#[test]
fn convert_binary_to_json_matches_fixture() {
    let out = tmp("b2j", ".vbie.json");
    convert(&fixture("bounce.vbie"), &out);
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        std::fs::read_to_string(fixture("bounce.vbie.json")).unwrap()
    );
}

#[test]
fn convert_p0_migrates() {
    let out = tmp("p0", ".vbie.json");
    convert(&fixture("legacy/bounce-0.1.vbie.json"), &out);
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        std::fs::read_to_string(fixture("bounce.vbie.json")).unwrap()
    );
}

#[test]
fn dump_matches_golden() {
    let golden = std::fs::read_to_string(fixture("golden/bounce/t0500.txt")).unwrap();
    for f in ["bounce.vbie", "bounce.vbie.json"] {
        let p = fixture(f);
        for extra in [&[][..], &["--size", "200x200"][..]] {
            let mut a: Vec<&std::ffi::OsStr> = vec![
                "dump".as_ref(),
                p.as_os_str(),
                "--time".as_ref(),
                "0.5".as_ref(),
            ];
            a.extend(extra.iter().map(|s| -> &std::ffi::OsStr { s.as_ref() }));
            let o = run(&a);
            assert!(o.status.success());
            assert_eq!(String::from_utf8(o.stdout).unwrap(), golden);
        }
    }
}

#[test]
fn validate_reports_ok() {
    let p = fixture("bounce.vbie");
    let o = run(&["validate".as_ref(), p.as_os_str()]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "ok: 13 objects, format 1.0\n"
    );
    assert!(o.stderr.is_empty());
}

#[test]
fn validate_warns_on_unknowns() {
    let p = tmp("warn", ".vbie.json");
    std::fs::write(
        &p,
        r#"{"format":"vbie","version":{"major":1,"minor":0},"objects":[
{"type":"Artboard","id":1,"width":10,"height":10,"bogus":1},
{"type":"Teleporter","id":2,"parentId":1},
{"type":"Shape","id":3,"parentId":2}]}"#,
    )
    .unwrap();
    let o = run(&["validate".as_ref(), p.as_os_str()]);
    assert_eq!(o.status.code(), Some(0));
    let e = String::from_utf8_lossy(&o.stderr);
    for w in [
        "warning: 1 unknown types skipped",
        "warning: 1 unknown properties skipped",
        "warning: 1 orphaned objects dropped",
    ] {
        assert!(e.contains(w), "{e}");
    }
}

#[test]
fn validate_warns_on_dropped_events() {
    let p = tmp("event", ".vbie.json");
    let json = r#"{"format":"vbie","version":{"major":1,"minor":1},"objects":[
{"type":"Artboard","id":1,"width":10,"height":10},
{"type":"Event","id":2,"name":"%N%"}]}"#;
    std::fs::write(&p, json.replace("%N%", &"n".repeat(1025))).unwrap();
    let o = run(&["validate".as_ref(), p.as_os_str()]);
    assert_eq!(o.status.code(), Some(0));
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(
        e.contains("warning: 1 events dropped (name over 1 KiB or payload over 64 KiB)"),
        "{e}"
    );
}

#[test]
fn validate_warns_on_rejected_images() {
    // A 30000 × 30000 PNG header: over the 4096 px cap.
    let p = tmp("bomb", ".vbie.json");
    std::fs::write(
        &p,
        r#"{"format":"vbie","version":{"major":1,"minor":0},"objects":[
{"type":"Artboard","id":1,"width":10,"height":10},
{"type":"ImageAsset","id":2,"mime":"png","bytes":"%B64%"}]}"#
            .replace("%B64%", "iVBORw0KGgoAAAANSUhEUgAAdTAAAHUwCAYAAAAAAAAA"),
    )
    .unwrap();
    let o = run(&["validate".as_ref(), p.as_os_str()]);
    assert_eq!(o.status.code(), Some(0));
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(
        e.contains("warning: 1 image assets rejected (unreadable header or a side over 4096 px)"),
        "{e}"
    );
}

#[test]
fn invalid_file_exits_1() {
    let p = tmp("bad", ".vbie");
    std::fs::write(&p, "nope").unwrap();
    let o = run(&["validate".as_ref(), p.as_os_str()]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        "error: not a vbie file\n"
    );
}

#[test]
fn bad_usage_exits_2() {
    for a in [
        &[][..],
        &["convert", "a.vbie", "b.txt"],
        &["dump", "f", "--time", "x"],
    ] {
        let o = runs(a);
        assert_eq!(o.status.code(), Some(2), "{a:?}");
        assert!(String::from_utf8_lossy(&o.stderr).starts_with("usage: "));
    }
}

#[test]
fn dump_rejects_non_finite_or_non_positive_args() {
    let p = fixture("bounce.vbie");
    for extra in [
        &["--time", "nan"][..],
        &["--time", "inf"],
        &["--time", "0", "--size", "0x10"],
        &["--time", "0", "--size", "-5x5"],
        &["--time", "0", "--size", "infx5"],
    ] {
        let mut a: Vec<&std::ffi::OsStr> = vec!["dump".as_ref(), p.as_os_str()];
        a.extend(extra.iter().map(|s| -> &std::ffi::OsStr { s.as_ref() }));
        let o = run(&a);
        assert_eq!(o.status.code(), Some(2), "{extra:?}");
        assert!(String::from_utf8_lossy(&o.stderr).starts_with("usage: "));
    }
}

#[test]
fn oversized_input_is_refused_before_reading_it_all() {
    // A sparse file reports its real size; an endless stream stops at the limit.
    let p = tmp("huge", ".vbie");
    let f = std::fs::File::create(&p).unwrap();
    f.set_len(1 << 30).unwrap();
    let o = run(&["validate".as_ref(), p.as_os_str()]);
    std::fs::remove_file(&p).unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&o.stderr),
        "error: input is too large (1073741824 bytes)\n"
    );
    #[cfg(unix)]
    for cmd in [
        &["validate", "/dev/zero"][..],
        &["convert", "/dev/zero", "x.vbie"],
    ] {
        let o = runs(cmd);
        assert_eq!(o.status.code(), Some(1), "{cmd:?}");
        assert!(
            String::from_utf8_lossy(&o.stderr).starts_with("error: input is too large"),
            "{cmd:?}"
        );
    }
}

#[test]
fn kitchen_sink_round_trips() {
    let (bin, json) = (
        fixture("kitchen-sink.vbie"),
        fixture("kitchen-sink.vbie.json"),
    );
    let out = tmp("ks-j2b", ".vbie");
    convert(&json, &out);
    assert_eq!(std::fs::read(&out).unwrap(), std::fs::read(&bin).unwrap());
    let out = tmp("ks-b2j", ".vbie.json");
    convert(&bin, &out);
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        std::fs::read_to_string(&json).unwrap()
    );
    let o = run(&["validate".as_ref(), bin.as_os_str()]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "ok: 259 objects, format 1.0\n"
    );
    assert!(o.stderr.is_empty());
}

#[test]
fn dump_kitchen_sink_matches_golden() {
    let golden = std::fs::read_to_string(fixture("golden/kitchen-sink/t0500.txt")).unwrap();
    let p = fixture("kitchen-sink.vbie");
    let o = runs_path(&p);
    assert!(o.status.success());
    assert_eq!(String::from_utf8(o.stdout).unwrap(), golden);
}

fn runs_path(p: &Path) -> Output {
    run(&[
        "dump".as_ref(),
        p.as_os_str(),
        "--time".as_ref(),
        "0.5".as_ref(),
    ])
}

#[test]
fn render_png_matches_golden() {
    let out = tmp("render", ".png");
    let p = fixture("bounce.vbie.json");
    let o = run(&[
        "render-png".as_ref(),
        p.as_os_str(),
        "--time".as_ref(),
        "0.5".as_ref(),
        "--size".as_ref(),
        "200x200".as_ref(),
        "--out".as_ref(),
        out.as_os_str(),
    ]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let got = vbie_raster::Pixmap::decode_png(&std::fs::read(&out).unwrap()).unwrap();
    let want = vbie_raster::Pixmap::decode_png(
        &std::fs::read(fixture("golden-img/bounce/t0500.png")).unwrap(),
    )
    .unwrap();
    assert_eq!((got.width(), got.height()), (200, 200));
    assert!(got.data() == want.data());
}

#[test]
fn render_png_rejects_bad_size() {
    let p = fixture("bounce.vbie.json")
        .into_os_string()
        .into_string()
        .unwrap();
    for size in ["0x10", "10", "8193x1", "axb"] {
        let o = runs(&[
            "render-png",
            &p,
            "--time",
            "0.5",
            "--size",
            size,
            "--out",
            "x.png",
        ]);
        assert_eq!(o.status.code(), Some(2), "{size}");
        assert!(String::from_utf8_lossy(&o.stderr).starts_with("usage: "));
    }
}

fn svg(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../vbie-editor-core/tests/svg")
        .join(name)
}

#[test]
fn import_svg_writes_a_valid_document() {
    let out = tmp("svg", ".vbie.json");
    let o = run(&[
        "import-svg".as_ref(),
        svg("basic.svg").as_os_str(),
        out.as_os_str(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(o.stdout.is_empty());
    assert!(o.stderr.is_empty());
    let v = run(&["validate".as_ref(), out.as_os_str()]);
    assert!(v.status.success());
    assert!(String::from_utf8_lossy(&v.stdout).starts_with("ok: "));
    let text = std::fs::read_to_string(&out).unwrap();
    let board = r#"{ "type": "Artboard", "id": 1, "name": "basic", "width": 200, "height": 120 }"#;
    assert!(text.contains(board), "{text}");
}

#[test]
fn import_svg_warns_on_skipped() {
    let out = tmp("svg-skip", ".vbie.json");
    let o = run(&[
        "import-svg".as_ref(),
        svg("unsupported.svg").as_os_str(),
        out.as_os_str(),
    ]);
    assert!(o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("warning: skipped 1 mask\n"), "{err}");
    assert!(err.contains("warning: skipped 1 text\n"), "{err}");
}
