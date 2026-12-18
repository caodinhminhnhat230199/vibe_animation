//! C ABI for ViewModel properties and live data binding on `VbieInstance`.

use std::ffi::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};

use vbie_runtime::vm_properties_json;

use crate::{EMPTY, VbieBuffer, VbieInstance, lend, name_arg, read_input, with_name};

/// ViewModel properties metadata + current values as JSON (owned by `inst`).
///
/// # Safety
/// `inst` must be null or live, with no concurrent use.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_vm_properties(inst: *mut VbieInstance) -> VbieBuffer {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: null or live, with no concurrent use, per this function's contract.
        let Some(inst) = (unsafe { inst.as_mut() }) else {
            return EMPTY;
        };
        let props = inst.inner.vm_properties();
        lend(inst, vm_properties_json(&props))
    }))
    .unwrap_or(EMPTY)
}

/// Sets ViewModel number or enum-index property `name`.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use; `name` null or NUL-terminated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_vm_set_number(
    inst: *mut VbieInstance,
    name: *const c_char,
    value: f32,
) -> bool {
    // SAFETY: forwarded from caller under the same preconditions.
    unsafe { with_name(inst, name, |i, n| i.vm_set_number(n, value)) }
}

/// Reads ViewModel number or enum-index property `name` into `*out`.
///
/// # Safety
/// `inst` null/live; `name` null/NUL-terminated; `out` null or valid for writes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_vm_get_number(
    inst: *const VbieInstance,
    name: *const c_char,
    out: *mut f32,
) -> bool {
    // SAFETY: forwarded from caller under the same preconditions.
    unsafe { read_input(inst, name, out, |i, n| i.vm_get_number(n)) }
}

/// Sets ViewModel bool property `name`.
///
/// # Safety
/// `inst` null/live, no concurrent use; `name` null/NUL-terminated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_vm_set_bool(
    inst: *mut VbieInstance,
    name: *const c_char,
    value: bool,
) -> bool {
    // SAFETY: forwarded from caller under the same preconditions.
    unsafe { with_name(inst, name, |i, n| i.vm_set_bool(n, value)) }
}

/// Reads ViewModel bool property `name` into `*out`.
///
/// # Safety
/// `inst` null/live; `name` null/NUL-terminated; `out` null or valid for writes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_vm_get_bool(
    inst: *const VbieInstance,
    name: *const c_char,
    out: *mut bool,
) -> bool {
    // SAFETY: forwarded from caller under the same preconditions.
    unsafe { read_input(inst, name, out, |i, n| i.vm_get_bool(n)) }
}

/// Sets ViewModel string or enum-label property `name`.
///
/// # Safety
/// `inst` null/live, no concurrent use; `name` and `value` null or NUL-terminated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_vm_set_string(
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
        Some(inst.inner.vm_set_string(name, value))
    }))
    .ok()
    .flatten()
    .unwrap_or(false)
}

/// Reads ViewModel string or enum-label property `name` into `*out_buf` (owned by `inst`).
///
/// # Safety
/// `inst` null/live, no concurrent use; `name` null/NUL-terminated; `out_buf` null or writable.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_vm_get_string(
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
        let s = inst.inner.vm_get_string(name)?.to_owned();
        let buf = lend(inst, s);
        // SAFETY: non-null and valid for writes per this function's contract.
        unsafe { out_buf.write_unaligned(buf) };
        Some(())
    }))
    .is_ok_and(|r| r.is_some())
}

/// Sets ViewModel ARGB color property `name`.
///
/// # Safety
/// `inst` null/live, no concurrent use; `name` null/NUL-terminated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_vm_set_color(
    inst: *mut VbieInstance,
    name: *const c_char,
    value: u32,
) -> bool {
    // SAFETY: forwarded from caller under the same preconditions.
    unsafe { with_name(inst, name, |i, n| i.vm_set_color(n, value)) }
}

/// Reads ViewModel ARGB color property `name` into `*out`.
///
/// # Safety
/// `inst` null/live; `name` null/NUL-terminated; `out` null or valid for writes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_vm_get_color(
    inst: *const VbieInstance,
    name: *const c_char,
    out: *mut u32,
) -> bool {
    // SAFETY: forwarded from caller under the same preconditions.
    unsafe { read_input(inst, name, out, |i, n| i.vm_get_color(n)) }
}

/// Fires ViewModel trigger property `name`.
///
/// # Safety
/// `inst` null/live, no concurrent use; `name` null/NUL-terminated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_vm_fire_trigger(
    inst: *mut VbieInstance,
    name: *const c_char,
) -> bool {
    // SAFETY: forwarded from caller under the same preconditions.
    unsafe { with_name(inst, name, |i, n| i.vm_fire_trigger(n)) }
}
