//! Linux.
//!
//! On Wayland, Discord draws a window and then asks the compositor to say when
//! to draw the next frame. That answer is a `done` event, and Discord draws
//! again as soon as it comes. This keeps an early `done` back and hands it over
//! when the next frame is due, so Discord's own thread never waits and goes on
//! handling input meanwhile.
//!
//! On X11 a timer of Discord's own paces it, which nothing outside can reach, so
//! there the drawing itself waits until it is due.

use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_char, c_int, c_void},
    ptr::null_mut,
    sync::{
        Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use x11rb::{
    connection::Connection as _,
    protocol::{
        Event,
        xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask},
    },
};

use crate::{
    Api, BEHIND, FRAMES, FRONT, ON, TRIM,
    pace::{self, Seen},
};

/// What the hooks need of Sunbird's `Api` after `init`.
#[derive(Clone, Copy)]
struct Host {
    context: usize,
    log: unsafe extern "C" fn(usize, u32, *const u8, usize),
    hook: unsafe extern "C" fn(usize, *mut c_void, *mut c_void, *mut *mut c_void) -> i32,
}

impl Host {
    fn log(&self, level: u32, text: &str) {
        // SAFETY: Sunbird's own function, which copies the bytes.
        unsafe { (self.log)(self.context, level, text.as_ptr(), text.len()) };
    }

    /// Whether `target` now runs `detour`.
    ///
    /// # Safety
    /// `detour` has the signature of `target`.
    unsafe fn hook(
        &self,
        target: *mut c_void,
        detour: *const (),
        original: &AtomicPtr<c_void>,
    ) -> bool {
        // SAFETY: as documented. `original` is a static.
        !target.is_null()
            && unsafe {
                (self.hook)(
                    self.context,
                    target,
                    detour.cast_mut().cast(),
                    original.as_ptr(),
                )
            } == 0
    }
}

static HOST: Mutex<Option<Host>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// How Discord is seen.

const UNKNOWN: u8 = 0;
const FOCUSED: u8 = 1;
const AWAY: u8 = 2;
/// Whether Discord has the keyboard. Unknown until the first change after
/// loading, which counts as focused.
static FOCUS: AtomicU8 = AtomicU8::new(UNKNOWN);

fn limit() -> Option<Duration> {
    // A hidden window needs no limit of its own: the compositor and X11 windows
    // that are not shown stop drawing by themselves.
    let seen = if FOCUS.load(Ordering::Relaxed) == AWAY {
        Seen::Behind
    } else {
        Seen::Front
    };
    pace::interval(
        seen,
        FRONT.load(Ordering::Relaxed),
        BEHIND.load(Ordering::Relaxed),
    )
}

fn focus(now: u8) {
    if FOCUS.swap(now, Ordering::Relaxed) != now {
        let mut state = lock(&STATE);
        state.away = (now == AWAY).then(Instant::now);
        drop(state);
        // A frame kept back for the old limit may be due under the new one.
        WAKE.notify_all();
    }
}

// What waits, and the thread that ends the waits.

/// A `done` the compositor owes or has sent.
struct Frame {
    callback: usize,
    /// When Discord began the frame that asked for it.
    began: Instant,
    held: Option<Held>,
}

/// A `done` kept back, with all it takes to deliver it.
#[derive(Clone, Copy)]
struct Held {
    dispatcher: usize,
    implementation: usize,
    message: usize,
    time: u32,
    display: usize,
    queue: usize,
    /// When Discord's thread was asked to deliver it.
    asked: Option<Instant>,
}

struct State {
    frames: Vec<Frame>,
    /// Since when another app is in use.
    away: Option<Instant>,
    trimmed: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State {
    frames: Vec::new(),
    away: None,
    trimmed: None,
});
static WAKE: Condvar = Condvar::new();

/// A window closed before its `done` leaves its entry behind, and more windows
/// than this are never open.
const MOST: usize = 64;
/// How long Discord's thread has to deliver before it is asked again.
const AGAIN: Duration = Duration::from_millis(250);

fn work() {
    let mut state = lock(&STATE);
    loop {
        let now = Instant::now();
        let mut next = now + Duration::from_secs(60);
        let limit = limit().filter(|_| ON.load(Ordering::Relaxed));
        let mut wake = None;
        for frame in &mut state.frames {
            let Some(held) = &mut frame.held else {
                continue;
            };
            let due = match (held.asked, limit) {
                (Some(asked), _) => asked + AGAIN,
                (None, Some(limit)) => frame.began + limit,
                (None, None) => now,
            };
            if due <= now {
                held.asked = Some(now);
                wake = Some((held.display, held.queue));
                next = next.min(now + AGAIN);
            } else {
                next = next.min(due);
            }
        }
        let (mut trims, mut left) = (false, false);
        if ON.load(Ordering::Relaxed) && TRIM.load(Ordering::Relaxed) {
            // The first look counts as a trim, so starting up is over by the
            // next.
            let trimmed = *state.trimmed.get_or_insert(now);
            let away = state
                .away
                .map(|since| (now.duration_since(since), trimmed < since));
            trims = pace::trims(now.duration_since(trimmed), away);
            left = matches!(away, Some((_, true)));
            if trims {
                state.trimmed = Some(now);
            } else if let Some((since, true)) = away {
                next = next.min(now + pace::AWAY.saturating_sub(since));
            }
        }
        if wake.is_some() || trims {
            drop(state);
            if let Some((display, queue)) = wake {
                // SAFETY: both came from the call that dispatched the `done`,
                // and Discord keeps its connection until it exits.
                unsafe { poke(display as *mut c_void, queue as *mut c_void) };
            }
            if trims {
                // Apart from this thread, which frames depend on.
                std::thread::spawn(move || trim(left));
            }
            state = lock(&STATE);
            continue;
        }
        state = WAKE
            .wait_timeout(state, next.duration_since(now))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

// Wayland.

type Dispatcher =
    unsafe extern "C" fn(*const c_void, *mut c_void, u32, *const c_void, *mut Argument) -> c_int;
type Construct =
    unsafe extern "C" fn(*mut c_void, u32, *mut Argument, *const *const c_char, u32) -> *mut c_void;
type DispatchPending = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int;

/// libwayland's `wl_argument`.
#[repr(C)]
#[derive(Clone, Copy)]
union Argument {
    number: u32,
    pointer: *mut c_void,
}

/// `wl_surface.frame`.
const FRAME: u32 = 3;
/// `wl_keyboard`'s events.
const ENTER: u32 = 1;
const LEAVE: u32 = 2;

static CONSTRUCT: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static PENDING: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static DISPATCH: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
/// Where all of Discord's Wayland events arrive, once its first frame showed it.
static DISPATCHER: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// The callback `wl_surface.frame` made last, until the dispatcher is known.
    static MADE: Cell<*mut c_void> = const { Cell::new(null_mut()) };
    /// The connection and queue whose events this thread is handling.
    static HANDLING: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    /// When Discord last got a `done`.
    static PASSED: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Set around the delivery of a `done` that was kept back.
    static DELIVERING: Cell<bool> = const { Cell::new(false) };
}

fn wayland(name: &CStr) -> *mut c_void {
    // SAFETY: both take C strings. The library is only looked up, not loaded,
    // and Discord keeps it.
    unsafe {
        let library = libc::dlopen(
            c"libwayland-client.so.0".as_ptr(),
            libc::RTLD_LAZY | libc::RTLD_NOLOAD,
        );
        if library.is_null() {
            return null_mut();
        }
        let found = libc::dlsym(library, name.as_ptr());
        libc::dlclose(library);
        found
    }
}

/// The interface name of `proxy`.
unsafe fn class<'a>(proxy: *mut c_void) -> &'a CStr {
    static CLASS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    let mut function = CLASS.load(Ordering::Relaxed);
    if function.is_null() {
        function = wayland(c"wl_proxy_get_class");
        CLASS.store(function, Ordering::Relaxed);
    }
    if function.is_null() {
        return c"";
    }
    // SAFETY: the caller has a live proxy, whose name is a constant.
    unsafe {
        CStr::from_ptr(std::mem::transmute::<
            *mut c_void,
            unsafe extern "C" fn(*mut c_void) -> *const c_char,
        >(function)(proxy))
    }
}

unsafe extern "C" fn construct(
    proxy: *mut c_void,
    opcode: u32,
    arguments: *mut Argument,
    interface: *const *const c_char,
    version: u32,
) -> *mut c_void {
    let original = CONSTRUCT.load(Ordering::Acquire);
    // SAFETY: Sunbird stored the original here before the hook went live, and
    // these are the caller's own arguments. An interface starts with its name.
    unsafe {
        let made = std::mem::transmute::<*mut c_void, Construct>(original)(
            proxy, opcode, arguments, interface, version,
        );
        if !made.is_null()
            && opcode == FRAME
            && !interface.is_null()
            && CStr::from_ptr(*interface) == c"wl_callback"
        {
            asked(made as usize);
            if DISPATCHER.load(Ordering::Relaxed) == 0 {
                MADE.set(made);
            }
        }
        made
    }
}

/// Discord drew a frame and asked to be told when to draw the next.
fn asked(callback: usize) {
    /// A frame drawn this soon after a `done` was drawn because of it, and began
    /// with it. Any other began just now, for all this can tell.
    const DRAWING: Duration = Duration::from_millis(20);
    let now = Instant::now();
    let began = PASSED
        .get()
        .filter(|&passed| now.duration_since(passed) < DRAWING)
        .unwrap_or(now);
    let mut state = lock(&STATE);
    // A callback at the address of one that never came replaces it.
    state.frames.retain(|frame| frame.callback != callback);
    if state.frames.len() >= MOST {
        state.frames.remove(0);
    }
    state.frames.push(Frame {
        callback,
        began,
        held: None,
    });
}

/// Where a proxy keeps its dispatcher, found by giving one of our own a
/// dispatcher we know. libwayland has no function that tells.
///
/// # Safety
/// As for `poke`.
unsafe fn dispatcher_offset(display: *mut c_void, queue: *mut c_void) -> Option<usize> {
    type AddDispatcher =
        unsafe extern "C" fn(*mut c_void, Dispatcher, *const c_void, *mut c_void) -> c_int;
    unsafe extern "C" fn probe(
        _: *const c_void,
        callback: *mut c_void,
        _: u32,
        _: *const c_void,
        _: *mut Argument,
    ) -> c_int {
        // SAFETY: the callback made below, which has fired.
        unsafe { destroy(callback) };
        0
    }
    /// Words of a proxy before its dispatcher, with room for a few more. All
    /// versions of libwayland have more than this many in one.
    const WORDS: usize = 10;
    let add = wayland(c"wl_proxy_add_dispatcher");
    if add.is_null() {
        return None;
    }
    // SAFETY: the callback is ours and new, and a proxy is longer than what is
    // read of it.
    unsafe {
        let callback = sync(display, queue)?;
        std::mem::transmute::<*mut c_void, AddDispatcher>(add)(
            callback,
            probe,
            null_mut(),
            null_mut(),
        );
        flush(display);
        (0..WORDS).find(|&at| *callback.cast::<usize>().add(at) == probe as *const () as usize)
    }
}

/// Finds and hooks the function Discord's events arrive in, from a callback it
/// is waiting for.
fn meet(callback: *mut c_void, display: *mut c_void, queue: *mut c_void) {
    // SAFETY: called from the dispatch of this very queue. The callback's event
    // is not dispatched yet, so it is alive.
    let dispatcher = unsafe {
        dispatcher_offset(display, queue).map_or(0, |at| *callback.cast::<usize>().add(at))
    };
    // SAFETY: only looks the address up.
    let code = unsafe {
        let mut found = std::mem::zeroed::<libc::Dl_info>();
        dispatcher != 0 && libc::dladdr(dispatcher as *const c_void, &mut found) != 0
    };
    let Some(host) = *lock(&HOST) else {
        return;
    };
    // Not tried again if it fails.
    DISPATCHER.store(
        if code { dispatcher } else { usize::MAX },
        Ordering::Release,
    );
    // SAFETY: the detour has a dispatcher's signature. This is the thread that
    // runs it, so nobody is at its start meanwhile.
    let hooked =
        code && unsafe { host.hook(dispatcher as *mut c_void, dispatch as *const (), &DISPATCH) };
    if hooked {
        host.log(2, "pacing Wayland frames");
    } else {
        host.log(
            0,
            "Discord's Wayland events can't be hooked, frames are not limited",
        );
    }
}

unsafe extern "C" fn pending(display: *mut c_void, queue: *mut c_void) -> c_int {
    let made = MADE.replace(null_mut());
    if !made.is_null() && DISPATCHER.load(Ordering::Acquire) == 0 {
        meet(made, display, queue);
    }
    let outer = HANDLING.replace((display as usize, queue as usize));
    let original = PENDING.load(Ordering::Acquire);
    // SAFETY: as in `construct`.
    let handled =
        unsafe { std::mem::transmute::<*mut c_void, DispatchPending>(original)(display, queue) };
    HANDLING.set(outer);
    handled
}

/// Every Wayland event of Discord's passes here.
unsafe extern "C" fn dispatch(
    implementation: *const c_void,
    proxy: *mut c_void,
    opcode: u32,
    message: *const c_void,
    arguments: *mut Argument,
) -> c_int {
    let mut done = DELIVERING.replace(false);
    if !done && opcode <= LEAVE && !proxy.is_null() {
        // SAFETY: libwayland passes a live proxy, and `done` has one number.
        match (unsafe { class(proxy) }.to_bytes(), opcode) {
            (b"wl_callback", 0) => {
                let time = unsafe { (*arguments).number };
                if keep(implementation, proxy, message, time) {
                    return 0;
                }
                done = true;
            }
            (b"wl_keyboard", ENTER) => focus(FOCUSED),
            (b"wl_keyboard", LEAVE) => focus(AWAY),
            _ => {}
        }
    }
    if done {
        PASSED.set(Some(Instant::now()));
    }
    let original = DISPATCH.load(Ordering::Acquire);
    // SAFETY: as in `construct`.
    unsafe {
        std::mem::transmute::<*mut c_void, Dispatcher>(original)(
            implementation,
            proxy,
            opcode,
            message,
            arguments,
        )
    }
}

/// Whether this `done` came too early, and is kept back until its frame is due.
fn keep(
    implementation: *const c_void,
    callback: *mut c_void,
    message: *const c_void,
    time: u32,
) -> bool {
    let mut state = lock(&STATE);
    let Some(at) = state
        .frames
        .iter()
        .position(|frame| frame.callback == callback as usize)
    else {
        return false;
    };
    let (display, queue) = HANDLING.get();
    let early = ON.load(Ordering::Relaxed)
        // Without it nothing could deliver the event later.
        && display != 0
        && limit().is_some_and(|limit| !pace::due(state.frames[at].began.elapsed(), limit));
    if early {
        state.frames[at].held = Some(Held {
            dispatcher: DISPATCHER.load(Ordering::Relaxed),
            implementation: implementation as usize,
            message: message as usize,
            time,
            display,
            queue,
            asked: None,
        });
        drop(state);
        WAKE.notify_all();
    } else {
        state.frames.swap_remove(at);
        FRAMES.fetch_add(1, Ordering::Relaxed);
    }
    early
}

/// Has the compositor answer on `queue`, through the callback returned.
///
/// # Safety
/// `display` is a live connection and `queue` one of its queues.
unsafe fn sync(display: *mut c_void, queue: *mut c_void) -> Option<*mut c_void> {
    type Wrap = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
    type SetQueue = unsafe extern "C" fn(*mut c_void, *mut c_void);
    type Make = unsafe extern "C" fn(*mut c_void, u32, *mut Argument, *const c_void) -> *mut c_void;
    type Unwrap = unsafe extern "C" fn(*mut c_void);

    let names = [
        c"wl_proxy_create_wrapper",
        c"wl_proxy_set_queue",
        c"wl_proxy_marshal_array_constructor",
        c"wl_callback_interface",
        c"wl_proxy_wrapper_destroy",
    ]
    .map(wayland);
    if names.contains(&null_mut()) {
        return None;
    }
    let [wrap, set_queue, make, interface, unwrap] = names;
    // SAFETY: libwayland's own functions, with their signatures, which any
    // thread may call. `wl_display.sync` is request 0 and takes the new
    // callback alone.
    unsafe {
        let wrapper = std::mem::transmute::<*mut c_void, Wrap>(wrap)(display);
        if wrapper.is_null() {
            return None;
        }
        std::mem::transmute::<*mut c_void, SetQueue>(set_queue)(wrapper, queue);
        let mut arguments = [Argument {
            pointer: null_mut(),
        }];
        let callback = std::mem::transmute::<*mut c_void, Make>(make)(
            wrapper,
            0,
            arguments.as_mut_ptr(),
            interface,
        );
        std::mem::transmute::<*mut c_void, Unwrap>(unwrap)(wrapper);
        (!callback.is_null()).then_some(callback)
    }
}

/// # Safety
/// `display` is a live connection.
unsafe fn flush(display: *mut c_void) {
    let flush = wayland(c"wl_display_flush");
    if !flush.is_null() {
        // SAFETY: as documented.
        unsafe {
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> c_int>(flush)(
                display,
            );
        }
    }
}

/// # Safety
/// `callback` is ours, and nothing uses it after.
unsafe fn destroy(callback: *mut c_void) {
    let destroy = wayland(c"wl_proxy_destroy");
    if !destroy.is_null() {
        // SAFETY: as documented.
        unsafe {
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void)>(destroy)(
                callback,
            );
        }
    }
}

type Done = unsafe extern "C" fn(*mut c_void, *mut c_void, u32);

/// Has Discord's thread run `deliver`: it asks the compositor to answer, and the
/// answer arrives there like any event.
///
/// # Safety
/// `display` is a live connection and `queue` one of its queues.
unsafe fn poke(display: *mut c_void, queue: *mut c_void) {
    type Listen = unsafe extern "C" fn(*mut c_void, *const Done, *mut c_void) -> c_int;
    static LISTENER: Done = deliver;

    let listen = wayland(c"wl_proxy_add_listener");
    if listen.is_null() {
        return;
    }
    // SAFETY: as documented. An answer that comes before the listener is set is
    // lost, and `work` asks again.
    unsafe {
        if let Some(callback) = sync(display, queue) {
            std::mem::transmute::<*mut c_void, Listen>(listen)(callback, &LISTENER, null_mut());
            flush(display);
        }
    }
}

/// Hands Discord every `done` that is due, on the thread it expects them on.
unsafe extern "C" fn deliver(_: *mut c_void, callback: *mut c_void, _: u32) {
    // SAFETY: the callback `poke` made, which has fired.
    unsafe { destroy(callback) };
    let due: Vec<(usize, Held)> = lock(&STATE)
        .frames
        .extract_if(.., |frame| {
            frame.held.is_some_and(|held| held.asked.is_some())
        })
        .filter_map(|frame| Some((frame.callback, frame.held?)))
        .collect();
    for (callback, held) in due {
        FRAMES.fetch_add(1, Ordering::Relaxed);
        DELIVERING.set(DISPATCHER.load(Ordering::Relaxed) == held.dispatcher);
        let mut arguments = [Argument { number: held.time }];
        // SAFETY: this is the event libwayland dispatched, with its own
        // arguments. Its proxy lives until Discord has seen the event.
        unsafe {
            std::mem::transmute::<usize, Dispatcher>(held.dispatcher)(
                held.implementation as *const c_void,
                callback as *mut c_void,
                0,
                held.message as *const c_void,
                arguments.as_mut_ptr(),
            );
        }
        DELIVERING.set(false);
    }
}

// X11.

thread_local! {
    /// Draws running inside one another on this thread.
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    /// When each window last drew, by its renderer.
    static DREW: RefCell<Vec<(usize, Instant)>> = const { RefCell::new(Vec::new()) };
}

/// Runs around each draw, on the thread that draws.
unsafe extern "C" fn drawing(renderer: usize, entering: i32) {
    let depth = DEPTH.get();
    if entering == 0 {
        DEPTH.set(depth.saturating_sub(1));
        return;
    }
    DEPTH.set(depth + 1);
    if depth > 0 || !ON.load(Ordering::Relaxed) {
        return;
    }
    // What Discord goes by too. Wayland's frames are paced before they get here.
    if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty()) {
        return;
    }
    watch_x11();
    DREW.with_borrow_mut(|drew| {
        let at = drew
            .iter()
            .position(|&(window, _)| window == renderer)
            .unwrap_or_else(|| {
                if drew.len() >= MOST {
                    drew.remove(0);
                }
                // Long ago before the first frame.
                let long_ago = Instant::now()
                    .checked_sub(Duration::from_secs(60))
                    .unwrap_or_else(Instant::now);
                drew.push((renderer, long_ago));
                drew.len() - 1
            });
        wait(drew[at].1);
        drew[at].1 = Instant::now();
    });
    FRAMES.fetch_add(1, Ordering::Relaxed);
}

/// Returns once a frame is due after the one at `last`.
fn wait(last: Instant) {
    let since = last.elapsed();
    if limit().is_none_or(|limit| pace::due(since, limit)) {
        return;
    }
    let mut state = lock(&STATE);
    // Read again after every wake, since Discord may have come to the front.
    while ON.load(Ordering::Relaxed)
        && let Some(left) = limit().and_then(|limit| limit.checked_sub(last.elapsed()))
        && !left.is_zero()
    {
        state = WAKE
            .wait_timeout(state, left)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

/// Follows which window is in use, from a connection of its own.
fn watch_x11() {
    static WATCHING: AtomicBool = AtomicBool::new(false);
    if WATCHING.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("featherlight-x11".to_owned())
        .spawn(|| {
            if let Err(err) = follow_x11()
                && let Some(host) = *lock(&HOST)
            {
                host.log(1, &format!("can't tell which window is in use: {err}"));
            }
            focus(UNKNOWN);
        });
}

fn follow_x11() -> Result<(), Box<dyn std::error::Error>> {
    let (x11, screen) = x11rb::connect(None)?;
    let root = x11.setup().roots[screen].root;
    let active = x11.intern_atom(false, b"_NET_ACTIVE_WINDOW")?.reply()?.atom;
    let pid = x11.intern_atom(false, b"_NET_WM_PID")?.reply()?.atom;
    x11.change_window_attributes(
        root,
        &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
    )?
    .check()?;
    let number = |window, name, kind| -> Option<u32> {
        x11.get_property(false, window, name, kind, 0, 1)
            .ok()?
            .reply()
            .ok()?
            .value32()?
            .next()
    };
    loop {
        // A window manager that doesn't say leaves it unknown.
        focus(match number(root, active, AtomEnum::WINDOW) {
            None => UNKNOWN,
            Some(window)
                if window != 0
                    && number(window, pid, AtomEnum::CARDINAL) == Some(std::process::id()) =>
            {
                FOCUSED
            }
            Some(_) => AWAY,
        });
        while !matches!(x11.wait_for_event()?, Event::PropertyNotify(change) if change.atom == active)
        {
        }
    }
}

// Memory.

/// Hands back what Discord holds and does not use: first the free blocks its
/// heap keeps for later, then, when it was just `left`, the memory it is not
/// touching, compressed. Reading that back takes microseconds from compressed
/// memory. From a disk it could take long enough to be heard in a call, so
/// where there is a disk to swap to, this leaves it to Linux.
fn trim(left: bool) {
    /// Mapping memory waits while this works, so it does a little at a time.
    const STEP: usize = 2 << 20;
    // SAFETY: always safe.
    unsafe { libc::malloc_trim(0) };
    let read = |path| std::fs::read_to_string(path).unwrap_or_default();
    if !left || !pace::swaps_to_memory(&read("/proc/swaps")) {
        return;
    }
    for (start, end) in read("/proc/self/maps").lines().filter_map(pace::own_memory) {
        for at in (start..end).step_by(STEP) {
            // SAFETY: this never changes what memory holds, and fails on a
            // range that is gone.
            unsafe {
                libc::madvise(at as *mut c_void, STEP.min(end - at), libc::MADV_PAGEOUT);
            }
        }
    }
}

/// Hooks what each window system paces frames with. 0 once either is.
pub fn init(api: &Api) -> i32 {
    static WORKING: AtomicBool = AtomicBool::new(false);
    let host = Host {
        context: api.context,
        log: api.log,
        hook: api.hook,
    };
    *lock(&HOST) = Some(host);
    // Loaded again after an unload, which took every hook off.
    DISPATCHER.store(0, Ordering::Release);
    FOCUS.store(UNKNOWN, Ordering::Relaxed);
    {
        let mut state = lock(&STATE);
        state.frames.retain(|frame| frame.held.is_some());
        state.away = None;
        state.trimmed = None;
    }
    if !WORKING.swap(true, Ordering::Relaxed)
        && std::thread::Builder::new()
            .name("featherlight".to_owned())
            .spawn(work)
            .is_err()
    {
        WORKING.store(false, Ordering::Relaxed);
        return 4;
    }
    // SAFETY: each detour has the signature of the libwayland function it is for.
    let waylands = unsafe {
        host.hook(
            wayland(c"wl_display_dispatch_queue_pending"),
            pending as *const (),
            &PENDING,
        ) && host.hook(
            wayland(c"wl_proxy_marshal_array_constructor_versioned"),
            construct as *const (),
            &CONSTRUCT,
        )
    };
    // SAFETY: Sunbird's own function.
    let draws = unsafe { (api.observe_draw)(api.context, Some(drawing)) } == 0;
    host.log(
        2,
        &format!("display waits hooked: Wayland {waylands}, X11 {draws}"),
    );
    if waylands || draws { 0 } else { 3 }
}

/// The settings changed or the plugin is going away, so what is kept back may
/// be due.
pub fn changed() {
    // Taken so a thread about to wait doesn't miss this.
    drop(lock(&STATE));
    WAKE.notify_all();
}
