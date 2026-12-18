//! State machine half of the C ABI: inputs, pointer events, the event drain and reset.
//!
//! Names are nullable NUL-terminated UTF-8; a null `inst`, a null or invalid
//! name, or a panic gives `false` / an empty buffer / a no-op.

use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

use vbie_runtime::{Instance, PointerKind, events_json, inputs_json};

use crate::{EMPTY, VbieBuffer, VbieInstance};

/// A name argument as `&str`; `None` for null or invalid UTF-8.
///
/// # Safety
/// `p` must be null or a NUL-terminated string that outlives `'a`.
#[allow(unsafe_code)]
pub(crate) unsafe fn name_arg<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    // SAFETY: non-null and NUL-terminated per this function's contract.
    unsafe { CStr::from_ptr(p) }.to_str().ok()
}

/// Runs `f` on the instance and name; `T::default()` for null/invalid args or a panic.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use; `name` as for `name_arg`.
#[allow(unsafe_code)]
pub(crate) unsafe fn with_name<T: Default>(
    inst: *mut VbieInstance,
    name: *const c_char,
    f: impl FnOnce(&mut Instance, &str) -> T,
) -> T {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: null or live, with no concurrent use, per this function's contract.
        let inst = unsafe { inst.as_mut() }?;
        // SAFETY: null or NUL-terminated per this function's contract.
        let name = unsafe { name_arg(name) }?;
        Some(f(&mut inst.inner, name))
    }))
    .ok()
    .flatten()
    .unwrap_or_default()
}

/// Writes `f`'s value to `*out` and returns true; false, `*out` untouched, for
/// null/invalid args, an unknown name, another kind of input, or a panic.
///
/// # Safety
/// `inst` must be null or live, with no concurrent mutating call on it;
/// `name` as for `name_arg`; `out` null or valid for writes (any alignment).
#[allow(unsafe_code)]
pub(crate) unsafe fn read_input<T>(
    inst: *const VbieInstance,
    name: *const c_char,
    out: *mut T,
    f: impl FnOnce(&Instance, &str) -> Option<T>,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: null or live per this function's contract.
        let inst = unsafe { inst.as_ref() }?;
        // SAFETY: null or NUL-terminated per this function's contract.
        let name = unsafe { name_arg(name) }?;
        if out.is_null() {
            return None;
        }
        let v = f(&inst.inner, name)?;
        // SAFETY: non-null and valid for writes per this function's contract;
        // `write_unaligned` needs no alignment and drops no old value.
        unsafe { out.write_unaligned(v) };
        Some(())
    }))
    .is_ok_and(|r| r.is_some())
}

/// Stores `s` in the instance and lends it out.
pub(crate) fn lend(inst: &mut VbieInstance, s: String) -> VbieBuffer {
    inst.text = s;
    VbieBuffer {
        ptr: inst.text.as_ptr(),
        len: inst.text.len(),
    }
}

/// Sets bool input `name`. False for an unknown name or another kind of input.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use; `name` null or NUL-terminated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_set_bool(
    inst: *mut VbieInstance,
    name: *const c_char,
    value: bool,
) -> bool {
    // SAFETY: forwarded from this function's contract.
    unsafe { with_name(inst, name, |i, n| i.set_bool(n, value)) }
}

/// Sets number input `name`. False for an unknown name, another kind of input
/// or a non-finite `value`.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use; `name` null or NUL-terminated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_set_number(
    inst: *mut VbieInstance,
    name: *const c_char,
    value: f32,
) -> bool {
    // SAFETY: forwarded from this function's contract.
    unsafe { with_name(inst, name, |i, n| i.set_number(n, value)) }
}

/// Fires trigger input `name` for the next advance. False for an unknown name.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use; `name` null or NUL-terminated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_fire_trigger(inst: *mut VbieInstance, name: *const c_char) -> bool {
    // SAFETY: forwarded from this function's contract.
    unsafe { with_name(inst, name, |i, n| i.fire_trigger(n)) }
}

/// Reads bool input `name` into `*out_value`. False, `*out_value` untouched,
/// for an unknown name, another kind of input or a null argument.
///
/// # Safety
/// `inst` must be null or live, with no concurrent mutating call on it (a
/// read may run beside other reads); `name` null or NUL-terminated;
/// `out_value` null or valid for writing a `bool` (any alignment).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_get_bool(
    inst: *const VbieInstance,
    name: *const c_char,
    out_value: *mut bool,
) -> bool {
    // SAFETY: forwarded from this function's contract.
    unsafe { read_input(inst, name, out_value, |i, n| i.get_bool(n)) }
}

/// Reads number input `name` into `*out_value`; same rules as `vbie_get_bool`.
///
/// # Safety
/// `inst` must be null or live, with no concurrent mutating call on it (a
/// read may run beside other reads); `name` null or NUL-terminated;
/// `out_value` null or valid for writing a `float` (any alignment).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_get_number(
    inst: *const VbieInstance,
    name: *const c_char,
    out_value: *mut f32,
) -> bool {
    // SAFETY: forwarded from this function's contract.
    unsafe { read_input(inst, name, out_value, |i, n| i.get_number(n)) }
}

/// The inputs as JSON (`[]` without a state machine). The buffer is valid
/// until the next `vbie_inputs`, `vbie_events` or `vbie_instance_free` on
/// that instance. Empty for a null handle or a panic.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_inputs(inst: *mut VbieInstance) -> VbieBuffer {
    // SAFETY: null or live, with no concurrent use, per this function's contract.
    let Some(inst) = (unsafe { inst.as_mut() }) else {
        return EMPTY;
    };
    catch_unwind(AssertUnwindSafe(|| {
        let s = inputs_json(&inst.inner.inputs());
        lend(inst, s)
    }))
    .unwrap_or(EMPTY)
}

/// Drains the queued events as JSON (`[]` when none). Same buffer lifetime
/// as `vbie_inputs`. Empty for a null handle or a panic.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_events(inst: *mut VbieInstance) -> VbieBuffer {
    // SAFETY: null or live, with no concurrent use, per this function's contract.
    let Some(inst) = (unsafe { inst.as_mut() }) else {
        return EMPTY;
    };
    catch_unwind(AssertUnwindSafe(|| {
        let s = events_json(&inst.inner.drain_events());
        lend(inst, s)
    }))
    .unwrap_or(EMPTY)
}

/// Queues a pointer event at view point `(x, y)` of the last draw for the next
/// advance. `kind`: 0 down, 1 up, 2 move, 3 leave; anything else is false.
/// Also false before any draw, without a state machine, for a non-finite
/// point, or for a full queue.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_pointer(inst: *mut VbieInstance, kind: u32, x: f32, y: f32) -> bool {
    // SAFETY: null or live, with no concurrent use, per this function's contract.
    let Some(inst) = (unsafe { inst.as_mut() }) else {
        return false;
    };
    let Some(kind) = PointerKind::from_u32(kind) else {
        return false;
    };
    catch_unwind(AssertUnwindSafe(|| inst.inner.pointer(kind, x, y))).unwrap_or(false)
}

/// Delivers a keyboard event (`key_code`, `down`) to active `KeyboardListener`s.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use; `key_code` null or NUL-terminated.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_key(
    inst: *mut VbieInstance,
    key_code: *const c_char,
    down: bool,
) -> bool {
    // SAFETY: forwarded from this function's contract.
    unsafe { with_name(inst, key_code, |i, k| i.key(k, down)) }
}

/// Back to the state after `vbie_instance_new`. Null is a no-op.
///
/// # Safety
/// `inst` must be null or live, with no concurrent use.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vbie_reset(inst: *mut VbieInstance) {
    // SAFETY: null or live, with no concurrent use, per this function's contract.
    if let Some(inst) = unsafe { inst.as_mut() } {
        let _ = catch_unwind(AssertUnwindSafe(|| inst.inner.reset()));
    }
}
