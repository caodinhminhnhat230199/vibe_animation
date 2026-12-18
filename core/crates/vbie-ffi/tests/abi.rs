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
    load("bounce.vbie.json")
}

fn load(name: &str) -> *mut VbieFile {
    let bytes = std::fs::read(fixtures().join(name)).unwrap();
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
        // bounce has no state machine.
        let inst = vbie_instance_new(file, ptr::null(), c"sm".as_ptr(), &mut err);
        assert!(inst.is_null());
        assert_eq!(err, VBIE_ERR_NOT_FOUND);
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

fn button() -> (*mut VbieFile, *mut VbieInstance) {
    let file = load("button.vbie.json");
    let mut err = -1;
    // SAFETY: `file` is live; the name is a NUL-terminated literal.
    let inst = unsafe { vbie_instance_new(file, ptr::null(), c"Button".as_ptr(), &mut err) };
    assert!(!inst.is_null());
    assert_eq!(err, VBIE_OK);
    (file, inst)
}

/// Copies a buffer into a string.
///
/// # Safety
/// `buf` must come from a live instance with no call on it since.
unsafe fn text(buf: VbieBuffer) -> String {
    if buf.len == 0 {
        return String::new();
    }
    // SAFETY: non-empty buffers point to `len` live bytes per the caller's contract.
    String::from_utf8(unsafe { std::slice::from_raw_parts(buf.ptr, buf.len) }.to_vec()).unwrap()
}

fn get_bool(inst: *mut VbieInstance, name: &CStr) -> Option<bool> {
    let mut out = false;
    // SAFETY: `inst` is live, `name` NUL-terminated and `out` a live bool.
    unsafe { vbie_get_bool(inst, name.as_ptr(), &mut out) }.then_some(out)
}

#[test]
fn inputs_round_trip_through_the_c_abi() {
    let (file, inst) = button();
    let bad = [0xffu8, 0];
    // SAFETY: handles are live; names are null or NUL-terminated; buffers are read at once.
    unsafe {
        assert!(vbie_set_bool(inst, c"hover".as_ptr(), true));
        assert_eq!(get_bool(inst, c"hover"), Some(true));
        assert!(!vbie_set_bool(inst, c"nope".as_ptr(), true));
        assert!(!vbie_set_bool(inst, ptr::null(), true));
        assert!(!vbie_set_bool(inst, bad.as_ptr().cast(), true));
        let mut out = true;
        assert!(!vbie_get_bool(inst, ptr::null(), &mut out));
        assert!(!vbie_get_bool(inst, bad.as_ptr().cast(), &mut out));
        assert!(!vbie_get_bool(inst, c"hover".as_ptr(), ptr::null_mut()));
        assert!(!vbie_set_number(inst, c"hover".as_ptr(), 1.0));
        assert!(!vbie_fire_trigger(inst, c"nope".as_ptr()));
        assert!(vbie_fire_trigger(inst, c"success".as_ptr()));
        assert_eq!(
            text(vbie_inputs(inst)),
            r#"[{"name":"hover","type":"bool","value":true},{"name":"pressed","type":"bool","value":false},{"name":"success","type":"trigger"}]"#
        );
        let mut n = 7.0f32;
        assert!(!vbie_get_number(inst, c"hover".as_ptr(), &mut n));
        assert_eq!(n, 7.0, "out_value untouched");
        vbie_instance_free(inst);
        vbie_file_free(file);
    }
}

#[test]
fn set_number_refuses_a_non_finite_value() {
    let json = br#"{"format":"vbie","version":{"major":1,"minor":1},"objects":[
{"type":"Artboard","id":1,"width":10,"height":10},
{"type":"StateMachine","id":2,"name":"SM"},
{"type":"NumberInput","id":3,"parentId":2,"name":"level","value":0.5}]}"#;
    let mut err = -1;
    // SAFETY: `json` is a live slice; names are NUL-terminated literals; `n` a live float.
    unsafe {
        let file = vbie_file_load(json.as_ptr(), json.len(), &mut err);
        let inst = vbie_instance_new(file, ptr::null(), c"SM".as_ptr(), &mut err);
        assert!(!inst.is_null());
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(!vbie_set_number(inst, c"level".as_ptr(), v));
        }
        let mut n = 0.0f32;
        assert!(vbie_get_number(inst, c"level".as_ptr(), &mut n));
        assert_eq!(n, 0.5, "unchanged");
        assert!(vbie_set_number(inst, c"level".as_ptr(), 2.0));
        vbie_instance_free(inst);
        vbie_file_free(file);
    }
}

#[test]
fn events_drain_as_json() {
    let (file, inst) = button();
    // SAFETY: handles are live; buffers are read at once.
    unsafe {
        vbie_draw_list(inst, 200.0, 200.0, 0);
        assert!(vbie_pointer(inst, 2, 100.0, 100.0));
        assert!(vbie_pointer(inst, 0, 100.0, 100.0));
        vbie_advance(inst, 0.1);
        vbie_advance(inst, 0.1);
        assert!(text(vbie_events(inst)).contains(r#"{"name":"press","payload":""}"#));
        assert_eq!(text(vbie_events(inst)), "[]");
        vbie_instance_free(inst);
        vbie_file_free(file);
    }
}

#[test]
fn pointer_kinds_and_reset() {
    let (file, inst) = button();
    // SAFETY: handles are live.
    unsafe {
        vbie_draw_list(inst, 200.0, 200.0, 0);
        assert!(vbie_pointer(inst, 2, 100.0, 100.0));
        assert!(!vbie_pointer(inst, 9, 0.0, 0.0));
        vbie_advance(inst, 0.0);
        assert_eq!(get_bool(inst, c"hover"), Some(true));
        vbie_reset(inst);
        assert_eq!(get_bool(inst, c"hover"), Some(false));
        vbie_instance_free(inst);
        vbie_file_free(file);
    }
}

#[test]
fn null_instance_is_safe() {
    let null = ptr::null_mut();
    let mut b = false;
    let mut n = 0.0;
    // SAFETY: a null handle is the case under test.
    unsafe {
        assert!(!vbie_set_bool(null, c"hover".as_ptr(), true));
        assert!(!vbie_set_number(null, c"hover".as_ptr(), 1.0));
        assert!(!vbie_fire_trigger(null, c"success".as_ptr()));
        assert!(!vbie_get_bool(null, c"hover".as_ptr(), &mut b));
        assert!(!vbie_get_number(null, c"hover".as_ptr(), &mut n));
        assert!(!vbie_set_text(null, c"title".as_ptr(), c"hi".as_ptr()));
        let mut buf = VbieBuffer {
            ptr: ptr::null(),
            len: 0,
        };
        assert!(!vbie_get_text(null, c"title".as_ptr(), &mut buf));
        assert_eq!(vbie_inputs(null).len, 0);
        assert_eq!(vbie_events(null).len, 0);
        assert!(!vbie_pointer(null, 2, 1.0, 1.0));
        vbie_reset(null);
    }
}

#[test]
fn text_set_get_empty_null_and_reset() {
    let bytes = br##"{
      "format": "vbie",
      "version": { "major": 1, "minor": 2 },
      "minRuntime": { "major": 1, "minor": 2 },
      "objects": [
        { "type": "Artboard", "id": 1, "name": "Main", "width": 200, "height": 100 },
        { "type": "Text", "id": 2, "parentId": 1, "name": "Title", "width": 160, "height": 40 },
        { "type": "TextRun", "id": 3, "parentId": 2, "name": "label", "text": "Hello", "color": "#FF000000" }
      ]
    }"##;
    let mut err = -1;
    // SAFETY: `bytes` and `err` are live; NUL-terminated literals outlive calls.
    unsafe {
        let file = vbie_file_load(bytes.as_ptr(), bytes.len(), &mut err);
        assert!(!file.is_null(), "load failed with err={err}");
        assert_eq!(err, VBIE_OK);
        let inst = vbie_instance_new(file, ptr::null(), ptr::null(), &mut err);
        assert!(!inst.is_null());

        let mut buf = VbieBuffer {
            ptr: ptr::null(),
            len: 99,
        };
        assert!(!vbie_get_text(inst, c"missing".as_ptr(), &mut buf));
        assert_eq!(buf.len, 99); // untouched
        assert!(!vbie_get_text(inst, ptr::null(), &mut buf));
        assert!(!vbie_get_text(inst, c"label".as_ptr(), ptr::null_mut()));
        assert!(!vbie_set_text(inst, ptr::null(), c"x".as_ptr()));
        assert!(!vbie_set_text(inst, c"label".as_ptr(), ptr::null()));
        assert!(!vbie_set_text(inst, c"missing".as_ptr(), c"x".as_ptr()));

        assert!(vbie_get_text(inst, c"label".as_ptr(), &mut buf));
        assert_eq!(std::slice::from_raw_parts(buf.ptr, buf.len), b"Hello");

        assert!(vbie_set_text(inst, c"label".as_ptr(), c"Xin chào".as_ptr()));
        assert!(vbie_get_text(inst, c"label".as_ptr(), &mut buf));
        assert_eq!(
            std::slice::from_raw_parts(buf.ptr, buf.len),
            "Xin chào".as_bytes()
        );

        assert!(vbie_set_text(inst, c"label".as_ptr(), c"".as_ptr()));
        assert!(vbie_get_text(inst, c"label".as_ptr(), &mut buf));
        assert_eq!(buf.len, 0);

        vbie_reset(inst);
        assert!(vbie_get_text(inst, c"label".as_ptr(), &mut buf));
        assert_eq!(std::slice::from_raw_parts(buf.ptr, buf.len), b"Hello");

        vbie_instance_free(inst);
        vbie_file_free(file);
    }
}

#[test]
fn unknown_state_machine_sets_not_found() {
    let file = load("button.vbie.json");
    let mut err = -1;
    // SAFETY: `file` is live; the name is a NUL-terminated literal; the message is static.
    unsafe {
        let inst = vbie_instance_new(file, ptr::null(), c"Nope".as_ptr(), &mut err);
        assert!(inst.is_null());
        assert_eq!(err, VBIE_ERR_NOT_FOUND);
        assert_eq!(
            CStr::from_ptr(vbie_error_message(err)).to_str().unwrap(),
            "artboard or state machine not found"
        );
        vbie_file_free(file);
    }
}

#[test]
fn vm_abi_round_trip_and_null_guards() {
    let bytes = br##"{
      "format": "vbie",
      "version": { "major": 1, "minor": 8 },
      "minRuntime": { "major": 1, "minor": 8 },
      "objects": [
        { "type": "ViewModel", "id": 10, "name": "VM" },
        { "type": "ViewModelProperty", "id": 11, "parentId": 10, "name": "count", "vmKind": "number", "numberValue": 3 },
        { "type": "ViewModelProperty", "id": 12, "parentId": 10, "name": "on", "vmKind": "boolean", "boolDefault": true },
        { "type": "ViewModelProperty", "id": 13, "parentId": 10, "name": "title", "vmKind": "string", "stringValue": "Hi" },
        { "type": "ViewModelProperty", "id": 14, "parentId": 10, "name": "accent", "vmKind": "color", "colorDefault": "#FF112233" },
        { "type": "ViewModelProperty", "id": 15, "parentId": 10, "name": "go", "vmKind": "trigger" },
        { "type": "Artboard", "id": 1, "name": "Main", "width": 100, "height": 100, "viewModelId": 10 }
      ]
    }"##;
    let mut err = -1;
    // SAFETY: `bytes` and `err` are live; C literals are NUL-terminated.
    unsafe {
        let file = vbie_file_load(bytes.as_ptr(), bytes.len(), &mut err);
        assert!(!file.is_null());
        let inst = vbie_instance_new(file, ptr::null(), ptr::null(), &mut err);
        assert!(!inst.is_null());

        let props_buf = vbie_vm_properties(inst);
        let props_json =
            std::str::from_utf8(std::slice::from_raw_parts(props_buf.ptr, props_buf.len)).unwrap();
        assert!(props_json.contains("\"title\""));
        assert_eq!(vbie_vm_properties(ptr::null_mut()).len, 0);

        let mut num = 0.0_f32;
        assert!(vbie_vm_get_number(inst, c"count".as_ptr(), &mut num));
        assert_eq!(num, 3.0);
        assert!(vbie_vm_set_number(inst, c"count".as_ptr(), 7.5));
        assert!(vbie_vm_get_number(inst, c"count".as_ptr(), &mut num));
        assert_eq!(num, 7.5);
        assert!(!vbie_vm_get_number(inst, c"nope".as_ptr(), &mut num));

        let mut b = false;
        assert!(vbie_vm_get_bool(inst, c"on".as_ptr(), &mut b));
        assert!(b);
        assert!(vbie_vm_set_bool(inst, c"on".as_ptr(), false));
        assert!(vbie_vm_get_bool(inst, c"on".as_ptr(), &mut b));
        assert!(!b);

        let mut sbuf = VbieBuffer {
            ptr: ptr::null(),
            len: 0,
        };
        assert!(vbie_vm_set_string(
            inst,
            c"title".as_ptr(),
            c"Updated".as_ptr()
        ));
        assert!(vbie_vm_get_string(inst, c"title".as_ptr(), &mut sbuf));
        assert_eq!(std::slice::from_raw_parts(sbuf.ptr, sbuf.len), b"Updated");
        assert!(!vbie_vm_set_string(inst, ptr::null(), c"x".as_ptr()));

        let mut col = 0_u32;
        assert!(vbie_vm_get_color(inst, c"accent".as_ptr(), &mut col));
        assert_eq!(col, 0xFF11_2233);
        assert!(vbie_vm_set_color(inst, c"accent".as_ptr(), 0xFFFF_0000));
        assert!(vbie_vm_get_color(inst, c"accent".as_ptr(), &mut col));
        assert_eq!(col, 0xFFFF_0000);

        assert!(vbie_vm_fire_trigger(inst, c"go".as_ptr()));
        assert!(!vbie_vm_fire_trigger(inst, c"count".as_ptr()));

        vbie_instance_free(inst);
        vbie_file_free(file);
    }
}
