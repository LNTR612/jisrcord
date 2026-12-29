//! Windows. Discord's `VSyncProvider` thread waits for each refresh of the
//! display and then has every window draw what changed, so a 240 Hz display
//! makes it draw up to 240 times a second. The wait is a Windows function, and
//! holding that one thread in it longer is all this does.

use std::{
    cell::Cell,
    ffi::c_void,
    ptr::null_mut,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, AtomicPtr, Ordering},
    },
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryW},
            Memory::{HeapOptimizeResources, HeapSetInformation},
            ProcessStatus::EmptyWorkingSet,
            Threading::{
                GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, GetThreadDescription,
            },
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        },
    },
    core::{BOOL, s, w},
};

use crate::{
    Api, BEHIND, FRAMES, FRONT, ON, TRIM,
    pace::{self, Seen},
};

static FLUSH: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static CLOCK: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
type Flush = unsafe extern "system" fn() -> i32;
type Clock = unsafe extern "system" fn(u32, *const c_void, u32) -> u32;

fn of_this_process(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: a window that is gone leaves 0.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        process == GetCurrentProcessId()
    }
}

/// Whether any window of Discord's is open and not minimized.
fn shown() -> bool {
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the `bool` below.
        unsafe {
            if of_this_process(window)
                && IsWindowVisible(window).as_bool()
                && !IsIconic(window).as_bool()
            {
                *(found.0 as *mut bool) = true;
                return false.into();
            }
        }
        true.into()
    }
    let mut found = false;
    // SAFETY: `found` outlives the call. It fails when `each` stops it.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut found as isize));
    }
    found
}

/// How Discord is seen, and when it last gave memory back. Listing windows is the
/// slow part, so it is done twice a second.
struct Watch {
    listed: Option<Instant>,
    shown: bool,
    /// Since when another app is in use.
    away: Option<Instant>,
    trimmed: Option<Instant>,
}

static WATCH: Mutex<Watch> = Mutex::new(Watch {
    listed: None,
    shown: true,
    away: None,
    trimmed: None,
});

fn seen() -> Seen {
    // SAFETY: always safe.
    let front = unsafe { GetForegroundWindow() };
    let mut watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
    // Minimizing can leave a window in front of nothing
    // SAFETY: as above.
    let used = of_this_process(front) && !unsafe { IsIconic(front) }.as_bool();
    let seen = if used {
        watch.listed = None;
        watch.away = None;
        Seen::Front
    } else {
        watch.away.get_or_insert_with(Instant::now);
        if watch
            .listed
            .is_none_or(|at| at.elapsed() > Duration::from_millis(500))
        {
            watch.listed = Some(Instant::now());
            watch.shown = shown();
        }
        if watch.shown { Seen::Behind } else { Seen::Hidden }
    };
    // The first look counts as a trim, so starting up is over by the next.
    let trimmed = *watch.trimmed.get_or_insert_with(Instant::now);
    let away = watch.away.map(|since| (since.elapsed(), trimmed < since));
    if TRIM.load(Ordering::Relaxed) && pace::trims(trimmed.elapsed(), away) {
        watch.trimmed = Some(Instant::now());
        // Apart from this thread, which would miss frames meanwhile.
        std::thread::spawn(trim);
    }
    seen
}

/// Hands back what Discord holds and does not use: first the free blocks its
/// heaps keep for later, then every page it has not touched since. Windows
/// keeps those pages while memory is plenty, so touching one again is quick.
fn trim() {
    // `HEAP_OPTIMIZE_RESOURCES_INFORMATION`: version 1, no flags.
    let asked = [1_u32, 0];
    // SAFETY: no heap means all of them, and `asked` has the size given.
    unsafe {
        let _ = HeapSetInformation(
            None,
            HeapOptimizeResources,
            Some((&raw const asked).cast()),
            size_of_val(&asked),
        );
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

thread_local! {
    /// Whether this is the thread that paces drawing, once known.
    static PACES: Cell<Option<bool>> = const { Cell::new(None) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn paces() -> bool {
    PACES.get().unwrap_or_else(|| {
        // SAFETY: the name is only read. Windows keeps the few bytes, once a
        // thread.
        let named = unsafe {
            GetThreadDescription(GetCurrentThread())
                .ok()
                .and_then(|name| name.to_string().ok())
        };
        let paces = named.as_deref() == Some("VSyncProvider");
        PACES.set(Some(paces));
        paces
    })
}

/// Runs `wait`, one refresh of the display, until a frame is due.
fn hold<T>(wait: impl Fn() -> T) -> T {
    loop {
        let began = Instant::now();
        let ticked = wait();
        if !ON.load(Ordering::Relaxed) || !paces() {
            return ticked;
        }
        let limit = pace::interval(
            seen(),
            FRONT.load(Ordering::Relaxed),
            BEHIND.load(Ordering::Relaxed),
        );
        // Long ago before the first frame.
        let since = LAST.get().map_or(Duration::from_secs(60), |last| last.elapsed());
        let Some(limit) = limit.filter(|&limit| !pace::due(since, limit)) else {
            LAST.set(Some(Instant::now()));
            FRAMES.fetch_add(1, Ordering::Relaxed);
            return ticked;
        };
        if let Some(nap) = pace::nap(since, limit) {
            std::thread::sleep(nap);
        } else if began.elapsed() < Duration::from_millis(1) {
            // The display is off, and the wait returns at once.
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

unsafe extern "system" fn flush() -> i32 {
    let original = FLUSH.load(Ordering::Acquire);
    // SAFETY: Sunbird stored the original here before the hook went live.
    hold(|| unsafe { std::mem::transmute::<*mut c_void, Flush>(original)() })
}

unsafe extern "system" fn clock(count: u32, handles: *const c_void, timeout: u32) -> u32 {
    let original = CLOCK.load(Ordering::Acquire);
    // SAFETY: as above, with the caller's own arguments.
    hold(|| unsafe {
        std::mem::transmute::<*mut c_void, Clock>(original)(count, handles, timeout)
    })
}

/// Looks now and then by itself. Minimized, Discord draws nothing and so never
/// gets to [`hold`], which is when it has the most to give back.
fn watch() {
    static WATCHING: AtomicBool = AtomicBool::new(false);
    if WATCHING.swap(true, Ordering::Relaxed) {
        return;
    }
    // Sunbird never unloads a library, so the thread always has its code.
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(3));
            if ON.load(Ordering::Relaxed) && TRIM.load(Ordering::Relaxed) {
                seen();
            }
        }
    });
}

/// Hooks the waits. 0 once at least one is.
pub fn init(api: &Api) -> i32 {
    // SAFETY: both functions have the signature of their detour, and their
    // libraries are Windows' own and stay loaded.
    let hooked = unsafe {
        let hook = |target: Option<unsafe extern "system" fn() -> isize>,
                    detour: *mut c_void,
                    original: &AtomicPtr<c_void>| {
            target.map(|target| {
                (api.hook)(
                    api.context,
                    target as *mut c_void,
                    detour,
                    original.as_ptr(),
                )
            })
        };
        let from = |library| LoadLibraryW(library).ok();
        [
            hook(
                from(w!("dwmapi.dll")).and_then(|dll| GetProcAddress(dll, s!("DwmFlush"))),
                flush as *mut c_void,
                &FLUSH,
            ),
            // What Discord waits with instead from Windows 11 on.
            hook(
                from(w!("dcomp.dll"))
                    .and_then(|dll| GetProcAddress(dll, s!("DCompositionWaitForCompositorClock"))),
                clock as *mut c_void,
                &CLOCK,
            ),
        ]
    };
    let text = format!("display waits hooked: DwmFlush {:?}, compositor clock {:?}", hooked[0], hooked[1]);
    // SAFETY: Sunbird's own function.
    unsafe { (api.log)(api.context, 2, text.as_ptr(), text.len()) };
    watch();
    if hooked.contains(&Some(0)) { 0 } else { 3 }
}

/// Nothing is kept waiting longer than one refresh, so there is nothing to
/// let go.
pub fn changed() {}
