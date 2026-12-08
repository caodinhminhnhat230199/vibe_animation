//! Calls the `extern "C"` functions directly, the way a foreign caller would.
#![allow(unsafe_code, clippy::unwrap_used)]

use std::ffi::CStr;
use std::path::PathBuf;
use std::ptr;

use vbie_ffi::*;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

fn load_bounce() -> *mut VbieFile {
    let bytes = std::fs::read(fixtures().join("bounce.vbie.json")).unwrap();
    let mut err = -1;
    // SAFETY: `bytes` is a live slice and `err` a live i32.
    let file = unsafe { vbie_file_load(bytes.as_ptr(), bytes.len(), &mut err) };
    assert!(!file.is_null());
    assert_eq!(err, VBIE_OK);
    file
}

fn new_instance(file: *const VbieFile) -> *mut VbieInstance {
    let mut err = -1;
    // SAFETY: `file` is a live handle; null names select the defaults.
    let inst = unsafe { vbie_instance_new(file, ptr::null(), ptr::null(), &mut err) };
    assert!(!inst.is_null());
    assert_eq!(err, VBIE_OK);
    inst
}

fn draw_half_second(inst: *mut VbieInstance) -> Vec<u8> {
    // SAFETY: `inst` is a live handle; the buffer is copied before the next call.
    unsafe {
        vbie_advance(inst, 0.5);
        let buf = vbie_draw_list(inst, 200.0, 200.0, 0);
        std::slice::from_raw_parts(buf.ptr, buf.len).to_vec()
    }
}

#[test]
fn load_and_draw_fixture() {
    let file = load_bounce();
    let inst = new_instance(file);
    let got = draw_half_second(inst);
    let want = std::fs::read(fixtures().join("golden/bounce/t0500.bin")).unwrap();
    assert_eq!(got, want);
    // SAFETY: handles are live and freed once.
    unsafe {
        vbie_instance_free(inst);
        vbie_file_free(file);
    }
}

#[test]
fn load_invalid_sets_error() {
    let mut err = -1;
    // SAFETY: a live 1-byte slice and a live i32.
    let file = unsafe { vbie_file_load(b"{".as_ptr(), 1, &mut err) };
    assert!(file.is_null());
    assert_eq!(err, VBIE_ERR_PARSE);
}

#[test]
fn null_input_sets_null_arg() {
    let mut err = -1;
    // SAFETY: null is the case under test; `err` is live.
    unsafe {
        assert!(vbie_file_load(ptr::null(), 4, &mut err).is_null());
        assert_eq!(err, VBIE_ERR_NULL_ARG);
        assert!(vbie_instance_new(ptr::null(), ptr::null(), ptr::null(), &mut err).is_null());
        assert_eq!(err, VBIE_ERR_NULL_ARG);
        // A null out_error is allowed.
        assert!(vbie_file_load(ptr::null(), 4, ptr::null_mut()).is_null());
    }
}

#[test]
fn unknown_artboard_sets_not_found() {
    let file = load_bounce();
    let mut err = -1;
    // SAFETY: `file` is live; the name is a NUL-terminated literal.
    unsafe {
        let inst = vbie_instance_new(file, c"nope".as_ptr(), ptr::null(), &mut err);
        assert!(inst.is_null());
        assert_eq!(err, VBIE_ERR_NOT_FOUND);
        // State machines are not supported in P0.
        let inst = vbie_instance_new(file, ptr::null(), c"sm".as_ptr(), &mut err);
        assert!(inst.is_null());
        assert_eq!(err, VBIE_ERR_NOT_SUPPORTED);
        vbie_file_free(file);
    }
}

#[test]
fn free_file_before_instance_is_safe() {
    let file = load_bounce();
    let inst = new_instance(file);
    // SAFETY: the file is freed once; the instance holds its own reference.
    unsafe { vbie_file_free(file) };
    let got = draw_half_second(inst);
    assert!(!got.is_empty());
    // SAFETY: freed once.
    unsafe { vbie_instance_free(inst) };
}

#[test]
fn null_args() {
    // SAFETY: null handles are the case under test.
    unsafe {
        assert!(!vbie_advance(ptr::null_mut(), 0.1));
        let buf = vbie_draw_list(ptr::null_mut(), 1.0, 1.0, 0);
        assert_eq!(buf.len, 0);
        vbie_invalidate_paths(ptr::null_mut());
        vbie_instance_free(ptr::null_mut());
        vbie_file_free(ptr::null_mut());
    }
}

#[test]
fn out_of_range_fit_is_contain_and_invalidate_resends_paths() {
    let file = load_bounce();
    let inst = new_instance(file);
    // SAFETY: handles are live; buffers are copied before the next call.
    unsafe {
        let a = vbie_draw_list(inst, 200.0, 200.0, 0);
        let a = std::slice::from_raw_parts(a.ptr, a.len).to_vec();
        let b = vbie_draw_list(inst, 200.0, 200.0, 99);
        let b = std::slice::from_raw_parts(b.ptr, b.len).to_vec();
        assert!(b.len() < a.len(), "second draw must omit DEFINE_PATH");
        vbie_invalidate_paths(inst);
        let c = vbie_draw_list(inst, 200.0, 200.0, 99);
        assert_eq!(std::slice::from_raw_parts(c.ptr, c.len), a.as_slice());
        vbie_instance_free(inst);
        vbie_file_free(file);
    }
}

#[test]
fn error_messages_cover_all_codes() {
    let msg = |c| {
        // SAFETY: the returned pointer is a static NUL-terminated string.
        unsafe { CStr::from_ptr(vbie_error_message(c)) }
            .to_str()
            .unwrap()
            .to_owned()
    };
    for code in 0..=6 {
        assert!(!msg(code).is_empty());
    }
    assert_eq!(msg(99), "unknown error");
}

#[test]
fn load_binary_and_draw_fixture() {
    let json = std::fs::read(fixtures().join("bounce.vbie.json")).unwrap();
    let bytes = vbie_format::write_binary(&vbie_format::read_json(&json).unwrap().0);
    let mut err = -1;
    // SAFETY: `bytes` is a live slice and `err` a live i32.
    let file = unsafe { vbie_file_load(bytes.as_ptr(), bytes.len(), &mut err) };
    assert!(!file.is_null());
    assert_eq!(err, VBIE_OK);
    let inst = new_instance(file);
    let want = std::fs::read(fixtures().join("golden/bounce/t0500.bin")).unwrap();
    assert_eq!(draw_half_second(inst), want);
    // SAFETY: handles are live and freed once.
    unsafe {
        vbie_instance_free(inst);
        vbie_file_free(file);
    }
}

#[test]
fn unsupported_flags_sets_version_error() {
    let mut bytes = b"VBIE".to_vec();
    bytes.extend_from_slice(&[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
    bytes.push(0);
    let mut err = -1;
    // SAFETY: `bytes` is a live slice and `err` a live i32.
    let file = unsafe { vbie_file_load(bytes.as_ptr(), bytes.len(), &mut err) };
    assert!(file.is_null());
    assert_eq!(err, VBIE_ERR_UNSUPPORTED_VERSION);
}
