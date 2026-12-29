//! Limits how often Discord draws. Loaded by the featherlight plugin through
//! Sunbird.
//!
//! How Discord paces its frames differs by system, so each has its own way to
//! make it wait longer: see `windows.rs` and `linux.rs`. When a frame is due is
//! the same everywhere, and in `pace.rs`.

pub mod pace;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

/// Runs around each draw of a window, with its renderer and 1 before or 0 after.
type Draw = unsafe extern "C" fn(usize, i32);

/// The start of Sunbird's `Api`, version 1.
#[repr(C)]
pub struct Api {
    version: u32,
    context: usize,
    log: unsafe extern "C" fn(usize, u32, *const u8, usize),
    hook: unsafe extern "C" fn(usize, *mut c_void, *mut c_void, *mut *mut c_void) -> i32,
    unhook: unsafe extern "C" fn(usize, *mut c_void) -> i32,
    query: unsafe extern "C" fn(usize, *const u8, usize, Reply, *mut c_void) -> i32,
    observe_draw: unsafe extern "C" fn(usize, Option<Draw>) -> i32,
}

static ON: AtomicBool = AtomicBool::new(false);
static FRONT: AtomicU32 = AtomicU32::new(0);
static BEHIND: AtomicU32 = AtomicU32::new(0);
static TRIM: AtomicBool = AtomicBool::new(false);
/// Frames let through.
static FRAMES: AtomicU32 = AtomicU32::new(0);

/// # Safety
/// `api` is null or Sunbird's.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sunbird_native_init(api: *const Api) -> i32 {
    // SAFETY: as documented.
    let Some(api) = (unsafe { api.as_ref() }) else {
        return 1;
    };
    if api.version != 1 {
        return 2;
    }
    system::init(api)
}

#[unsafe(no_mangle)]
pub extern "C" fn sunbird_native_unload() {
    ON.store(false, Ordering::Relaxed);
    system::changed();
}

type Reply = unsafe extern "C" fn(*mut c_void, *const u8, usize);

/// `<frames in front> <frames behind> <release memory 0/1>`, 0 frames for no
/// limit. Replies how many frames were drawn so far.
///
/// # Safety
/// Called by Sunbird's `native.call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn featherlight_set(
    arg: *const u8,
    len: usize,
    reply: Reply,
    slot: *mut c_void,
) {
    let arg = if arg.is_null() {
        &[]
    } else {
        // SAFETY: Sunbird passes `len` readable bytes.
        unsafe { std::slice::from_raw_parts(arg, len) }
    };
    let numbers: Vec<u32> = std::str::from_utf8(arg)
        .unwrap_or_default()
        .split(' ')
        .filter_map(|part| part.parse().ok())
        .collect();
    if let [front, behind, trim] = numbers[..] {
        FRONT.store(front, Ordering::Relaxed);
        BEHIND.store(behind, Ordering::Relaxed);
        TRIM.store(trim != 0, Ordering::Relaxed);
        ON.store(true, Ordering::Relaxed);
        system::changed();
    }
    let text = FRAMES.load(Ordering::Relaxed).to_string();
    // SAFETY: `reply` copies the bytes.
    unsafe { reply(slot, text.as_ptr(), text.len()) };
}
