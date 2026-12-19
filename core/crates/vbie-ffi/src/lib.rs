//! C ABI over the vbie runtime. The only crate in the workspace that may use `unsafe`.
//!
//! Every function catches panics at the boundary and reports them as
//! `VBIE_ERR_PANIC` (or an empty result when there is no error out-parameter).

use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use vbie_draw::Encoder;
use vbie_format::FormatError;
use vbie_runtime::{File, Fit, Instance, RuntimeError, Viewport};

mod state_machine;
mod text;
mod viewmodel;
pub use state_machine::*;
pub use text::*;
pub use viewmodel::*;

pub const VBIE_OK: i32 = 0;
pub const VBIE_ERR_PARSE: i32 = 1;
pub const VBIE_ERR_UNSUPPORTED_VERSION: i32 = 2;
pub const VBIE_ERR_NOT_FOUND: i32 = 3;
pub const VBIE_ERR_NOT_SUPPORTED: i32 = 4;
pub const VBIE_ERR_PANIC: i32 = 5;
pub const VBIE_ERR_NULL_ARG: i32 = 6;

/// Opaque handle to a loaded file. Shared by instances, so it may be freed first.
pub struct VbieFile(Arc<File>);

/// Opaque handle to a playing instance; owns the buffers `vbie_draw_list`,
/// `vbie_inputs`, `vbie_events`, and `vbie_get_text` return.
pub struct VbieInstance {
    inner: Instance,
    out: Encoder,
    text: String,
}

/// Borrowed bytes owned by the instance. How long they stay valid is stated
/// by the function that returns them.
/// `ptr` may be NULL when `len == 0`; callers must check `len` first.
#[repr(C)]
pub struct VbieBuffer {
    pub ptr: *const u8,
    pub len: usize,
}

const EMPTY: VbieBuffer = VbieBuffer {
    ptr: std::ptr::null(),
    len: 0,
};

fn code_of(e: &RuntimeError) -> i32 {
    match e {
        RuntimeError::Format(
            FormatError::UnsupportedVersion(_) | FormatError::UnsupportedFlags(_),
        ) => VBIE_ERR_UNSUPPORTED_VERSION,
        RuntimeError::Format(_) => VBIE_ERR_PARSE,
        RuntimeError::ArtboardNotFound(_)
        | RuntimeError::StateMachineNotFound(_)
        | RuntimeError::NoArtboard => VBIE_ERR_NOT_FOUND,
        RuntimeError::NotSupported(_) => VBIE_ERR_NOT_SUPPORTED,
        RuntimeError::ComponentCycle | RuntimeError::ComponentBudget => VBIE_ERR_PARSE,
    }
}

/// # Safety
/// `out` must be null or valid for writing an `i32`.
#[allow(unsafe_code)]
unsafe fn set_error(out: *mut i32, code: i32) {
    if !out.is_null() {
        // SAFETY: non-null, and valid for writes per this function's contract.
        unsafe { *out = code };
    }
}

/// Parses `.vbie` binary or `.vbie.json` bytes (auto-detected). Returns null and sets `*out_error` on failure.
///
/// # Safety
/// `bytes` must be null or valid for reading `len` bytes; `out_error` must be null
/// or valid for writing an `i32`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_file_load(
    bytes: *const u8,
    len: usize,
    out_error: *mut i32,
) -> *mut VbieFile {
    let r = catch_unwind(|| {
        if bytes.is_null() {
            return Err(VBIE_ERR_NULL_ARG);
        }
        // SAFETY: non-null, and valid for `len` bytes per this function's contract.
        let data = unsafe { std::slice::from_raw_parts(bytes, len) };
        File::from_bytes(data)
            .map(|f| Box::into_raw(Box::new(VbieFile(Arc::new(f)))))
            .map_err(|e| code_of(&e))
    });
    let (ptr, code) = match r {
        Ok(Ok(p)) => (p, VBIE_OK),
        Ok(Err(c)) => (std::ptr::null_mut(), c),
        Err(_) => (std::ptr::null_mut(), VBIE_ERR_PANIC),
    };
    // SAFETY: `out_error` validity is this function's contract.
    unsafe { set_error(out_error, code) };
    ptr
}

/// Frees a file handle. Null is a no-op. Instances created from it stay valid.
///
/// # Safety
/// `file` must be null or a pointer from `vbie_file_load` not yet freed.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_file_free(file: *mut VbieFile) {
    if !file.is_null() {
        // SAFETY: non-null and a live `Box` allocation per this function's contract.
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(file) })));
    }
}

/// Creates an instance. `artboard` / `state_machine` are nullable NUL-terminated UTF-8.
///
/// # Safety
/// `file` must be null or live; the strings must be null or NUL-terminated;
/// `out_error` must be null or valid for writing an `i32`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_instance_new(
    file: *const VbieFile,
    artboard: *const c_char,
    state_machine: *const c_char,
    out_error: *mut i32,
) -> *mut VbieInstance {
    let r = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: non-null and live per this function's contract.
        let Some(file) = (unsafe { file.as_ref() }) else {
            return Err(VBIE_ERR_NULL_ARG);
        };
        let opt = |p: *const c_char| {
            if p.is_null() {
                return Ok(None);
            }
            // SAFETY: non-null strings are NUL-terminated per this function's contract.
            unsafe { name_arg(p) }.map(Some).ok_or(VBIE_ERR_NOT_FOUND)
        };
        let (artboard, sm) = (opt(artboard)?, opt(state_machine)?);
        Instance::new(file.0.clone(), artboard, sm)
            .map(|inner| {
                Box::into_raw(Box::new(VbieInstance {
                    inner,
                    out: Encoder::new(),
                    text: String::new(),
                }))
            })
            .map_err(|e| code_of(&e))
    }));
    let (ptr, code) = match r {
        Ok(Ok(p)) => (p, VBIE_OK),
        Ok(Err(c)) => (std::ptr::null_mut(), c),
        Err(_) => (std::ptr::null_mut(), VBIE_ERR_PANIC),
    };
    // SAFETY: `out_error` validity is this function's contract.
    unsafe { set_error(out_error, code) };
    ptr
}

/// Frees an instance and its draw buffer. Null is a no-op.
///
/// # Safety
/// `inst` must be null or a pointer from `vbie_instance_new` not yet freed.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_instance_free(inst: *mut VbieInstance) {
    if !inst.is_null() {
        // SAFETY: non-null and a live `Box` allocation per this function's contract.
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(inst) })));
    }
}

/// Advances time by `dt` seconds. Returns true when the pose changed and a redraw
/// is needed; false when nothing changed, for a null handle, or after a panic.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_advance(inst: *mut VbieInstance, dt: f32) -> bool {
    // SAFETY: non-null and live per this function's contract.
    let Some(inst) = (unsafe { inst.as_mut() }) else {
        return false;
    };
    catch_unwind(AssertUnwindSafe(|| inst.inner.advance(dt))).unwrap_or(false)
}

/// Encodes the current frame. Fit values: 0 Contain, 1 Cover, 2 Fill, and 3 Layout.
/// Out-of-range `fit` means Contain. Returns an empty
/// buffer for a null handle or a panic. The buffer is valid until the next
/// `vbie_draw_list` or `vbie_instance_free` on that instance.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use. The previous buffer from
/// this instance is invalidated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_draw_list(
    inst: *mut VbieInstance,
    width: f32,
    height: f32,
    fit: u32,
) -> VbieBuffer {
    // SAFETY: non-null and live per this function's contract.
    let Some(inst) = (unsafe { inst.as_mut() }) else {
        return EMPTY;
    };
    let fit = match fit {
        1 => Fit::Cover,
        2 => Fit::Fill,
        3 => Fit::Layout,
        _ => Fit::Contain,
    };
    let view = Viewport { width, height, fit };
    let ok = catch_unwind(AssertUnwindSafe(|| {
        inst.inner.draw(view, &mut inst.out);
    }));
    if ok.is_err() {
        // The encoder may hold a partial frame, and the host may not have
        // received the paths this frame defined.
        inst.out.clear();
        inst.inner.invalidate_paths();
        return EMPTY;
    }
    let bytes = inst.out.as_bytes();
    VbieBuffer {
        ptr: bytes.as_ptr(),
        len: bytes.len(),
    }
}

/// Makes the next draw list re-send every `DEFINE_PATH`. Null is a no-op.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_invalidate_paths(inst: *mut VbieInstance) {
    // SAFETY: non-null and live per this function's contract.
    if let Some(inst) = unsafe { inst.as_mut() } {
        let _ = catch_unwind(AssertUnwindSafe(|| inst.inner.invalidate_paths()));
    }
}

/// Static NUL-terminated description of an error code; never freed by the caller.
#[allow(unsafe_code)] // `no_mangle` is an unsafe attribute
#[unsafe(no_mangle)]
pub extern "C" fn vbie_error_message(code: i32) -> *const c_char {
    let s: &'static CStr = match code {
        VBIE_OK => c"ok",
        VBIE_ERR_PARSE => c"file could not be parsed",
        VBIE_ERR_UNSUPPORTED_VERSION => c"unsupported file version",
        VBIE_ERR_NOT_FOUND => c"artboard or state machine not found",
        VBIE_ERR_NOT_SUPPORTED => c"feature not supported",
        VBIE_ERR_PANIC => c"internal panic",
        VBIE_ERR_NULL_ARG => c"null argument",
        _ => c"unknown error",
    };
    s.as_ptr()
}
