//! Dynamic text run getters/setters on `VbieInstance`.

use std::ffi::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::{VbieBuffer, VbieInstance, lend, name_arg};

/// Sets every `TextRun` named `name` to `value` (UTF-8) and updates text paths.
/// False for null/invalid UTF-8 args, an empty `name`, or an unknown run name.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use; `name` and `value` must
/// be null or NUL-terminated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_set_text(
    inst: *mut VbieInstance,
    name: *const c_char,
    value: *const c_char,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: null or live, with no concurrent use, per this function's contract.
        let inst = unsafe { inst.as_mut() }?;
        // SAFETY: null or NUL-terminated per this function's contract.
        let name = unsafe { name_arg(name) }?;
        // SAFETY: null or NUL-terminated per this function's contract.
        let value = unsafe { name_arg(value) }?;
        Some(inst.inner.set_text(name, value))
    }))
    .ok()
    .flatten()
    .unwrap_or(false)
}

/// Writes the current string of `TextRun` `name` as UTF-8 bytes into `*out_buf`
/// and returns true. False (`*out_buf` untouched) for null/invalid args or an
/// unknown run name. The buffer is owned by the instance and valid until the
/// next `vbie_get_text`, `vbie_inputs`, `vbie_events`, or `vbie_instance_free`.
/// Callers must check `len == 0` before dereferencing `ptr`.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use; `name` null or
/// NUL-terminated; `out_buf` null or valid for writing a `VbieBuffer`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_get_text(
    inst: *mut VbieInstance,
    name: *const c_char,
    out_buf: *mut VbieBuffer,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: null or live, with no concurrent use, per this function's contract.
        let inst = unsafe { inst.as_mut() }?;
        // SAFETY: null or NUL-terminated per this function's contract.
        let name = unsafe { name_arg(name) }?;
        if out_buf.is_null() {
            return None;
        }
        let s = inst.inner.get_text(name)?.to_owned();
        let buf = lend(inst, s);
        // SAFETY: non-null and valid for writes per this function's contract.
        unsafe { out_buf.write_unaligned(buf) };
        Some(())
    }))
    .is_ok_and(|r| r.is_some())
}
