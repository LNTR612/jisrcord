//! Reads one source of sound from PulseAudio, or from PipeWire, which speaks the same language.
//!
//! libpulse is opened as it runs, so Discord starts without it too. Everything is asked for in
//! turn, with no callbacks, and never waits longer than a moment: a thread has to end when told to.

use std::{
    ffi::{CStr, c_char, c_int, c_void},
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{Arc, OnceLock, atomic::Ordering},
    time::Duration,
};

use crate::{
    Shared, Source, WARN, log,
    ring::{CHANNELS, Cursor, RATE, frame_at},
};

/// Now, in 100 ns units.
pub fn now() -> i64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: writes to a live struct.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec * 10_000_000 + t.tv_nsec / 100
}

/// The local time, as a file's name.
pub fn stamp() -> String {
    // SAFETY: both write to live structs.
    let t = unsafe {
        let (at, mut t) = (libc::time(null_mut()), std::mem::zeroed::<libc::tm>());
        libc::localtime_r(&at, &mut t);
        t
    };
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec)
}

/// The user's music folder, which can have another name in their language.
pub fn music() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute()).ok_or("no home folder")?;
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|dir| dir.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let named = std::fs::read_to_string(config.join("user-dirs.dirs")).ok().and_then(|text| {
        let line = text.lines().find_map(|line| line.trim().strip_prefix("XDG_MUSIC_DIR=").map(|v| v.trim_matches('"').to_owned()))?;
        Some(match line.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(line),
        })
    });
    // A folder that was turned off is named as the home folder itself
    Ok(named.filter(|dir| dir.is_absolute() && *dir != home).unwrap_or_else(|| home.join("Music")))
}

#[repr(C)]
struct Spec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct Buffers {
    most: u32,
    target: u32,
    before: u32,
    least: u32,
    piece: u32,
}

type P = *mut c_void;

macro_rules! pulse {
    ($($name:ident($($arg:ty),*) $(-> $out:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Pulse { $($name: unsafe extern "C" fn($($arg),*) $(-> $out)?,)* }

        impl Pulse {
            fn open() -> Option<Self> {
                // SAFETY: libpulse's functions have had these signatures since 1.0. It stays open.
                unsafe {
                    let library = libc::dlopen(c"libpulse.so.0".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
                    if library.is_null() {
                        return None;
                    }
                    Some(Self { $($name: {
                        let at = libc::dlsym(library, concat!("pa_", stringify!($name), "\0").as_ptr().cast());
                        if at.is_null() {
                            return None;
                        }
                        std::mem::transmute::<P, unsafe extern "C" fn($($arg),*) $(-> $out)?>(at)
                    },)* })
                }
            }
        }
    };
}

pulse! {
    mainloop_new() -> P;
    mainloop_free(P);
    mainloop_get_api(P) -> P;
    mainloop_prepare(P, c_int) -> c_int;
    mainloop_poll(P) -> c_int;
    mainloop_dispatch(P) -> c_int;
    context_new(P, *const c_char) -> P;
    context_connect(P, *const c_char, c_int, *const c_void) -> c_int;
    context_get_state(P) -> c_int;
    context_errno(P) -> c_int;
    context_disconnect(P);
    context_unref(P);
    stream_new(P, *const c_char, *const Spec, *const c_void) -> P;
    stream_connect_record(P, *const c_char, *const Buffers, c_int) -> c_int;
    stream_get_state(P) -> c_int;
    stream_readable_size(P) -> usize;
    stream_peek(P, *mut *const c_void, *mut usize) -> c_int;
    stream_drop(P) -> c_int;
    stream_disconnect(P) -> c_int;
    stream_unref(P);
    strerror(c_int) -> *const c_char;
}

fn pulse() -> Option<&'static Pulse> {
    static PULSE: OnceLock<Option<Pulse>> = OnceLock::new();
    PULSE.get_or_init(Pulse::open).as_ref()
}

/// A connection, taken down in the right order however reading ends.
struct Link {
    pulse: &'static Pulse,
    main: P,
    context: P,
    stream: P,
}

impl Drop for Link {
    fn drop(&mut self) {
        // SAFETY: each was made by libpulse and is let go once.
        unsafe {
            if !self.stream.is_null() {
                (self.pulse.stream_disconnect)(self.stream);
                (self.pulse.stream_unref)(self.stream);
            }
            if !self.context.is_null() {
                (self.pulse.context_disconnect)(self.context);
                (self.pulse.context_unref)(self.context);
            }
            if !self.main.is_null() {
                (self.pulse.mainloop_free)(self.main);
            }
        }
    }
}

impl Link {
    fn why(&self) -> String {
        // SAFETY: the context is live, and the text is libpulse's own.
        unsafe { CStr::from_ptr((self.pulse.strerror)((self.pulse.context_errno)(self.context))).to_string_lossy().into_owned() }
    }

    /// Lets libpulse work for a tenth of a second at most.
    fn turn(&self) -> Result<(), String> {
        // SAFETY: the loop is live and used on this thread only.
        let fine = unsafe { (self.pulse.mainloop_prepare)(self.main, 100_000) >= 0 && (self.pulse.mainloop_poll)(self.main) >= 0 && (self.pulse.mainloop_dispatch)(self.main) >= 0 };
        if fine { Ok(()) } else { Err("the sound server went away".to_owned()) }
    }

    /// Turns until `state` is `ready`. False when the recording was stopped meanwhile.
    fn wait(&self, state: impl Fn() -> c_int, ready: c_int, shared: &Shared) -> Result<bool, String> {
        loop {
            match state() {
                s if s == ready => return Ok(true),
                s if s > ready => return Err(self.why()),
                _ if shared.stopped() => return Ok(false),
                _ => self.turn()?,
            }
        }
    }
}

/// Runs until `shared.stop`, connecting again when the sound server goes away.
pub fn run(source: Source, shared: &Arc<Shared>) {
    let mut told = false;
    while !shared.stopped() {
        if let Err(err) = read(source, shared, &mut told) {
            if !std::mem::replace(&mut told, true) {
                log(WARN, &format!("voice-replay: {source:?} stopped, trying again: {err}"));
            }
            for _ in 0..20 {
                if shared.stopped() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

fn read(source: Source, shared: &Shared, told: &mut bool) -> Result<(), String> {
    const S16LE: c_int = 3;
    // Pieces as long as asked for
    const FLAGS: c_int = 0x2000;
    let pulse = pulse().ok_or("there is no libpulse")?;
    let device = match source {
        Source::Discord => c"@DEFAULT_MONITOR@",
        Source::Microphone => c"@DEFAULT_SOURCE@",
    };
    let block = CHANNELS * 2;
    let spec = Spec { format: S16LE, rate: RATE as u32, channels: CHANNELS as u8 };
    let buffers = Buffers { most: u32::MAX, target: u32::MAX, before: u32::MAX, least: u32::MAX, piece: (RATE as usize / 50 * block) as u32 };
    let mut link = Link { pulse, main: null_mut(), context: null_mut(), stream: null_mut() };
    // SAFETY: every pointer comes from libpulse and lives in `link`; `spec` and `buffers` are read
    // during the calls; what `stream_peek` shows is copied before `stream_drop`.
    unsafe {
        link.main = (pulse.mainloop_new)();
        if link.main.is_null() {
            return Err("no loop".to_owned());
        }
        link.context = (pulse.context_new)((pulse.mainloop_get_api)(link.main), c"Voice Replay".as_ptr());
        // 1: never starts a sound server of its own
        if link.context.is_null() || (pulse.context_connect)(link.context, null(), 1, null()) < 0 {
            return Err("no sound server".to_owned());
        }
        if !link.wait(|| (pulse.context_get_state)(link.context), 4, shared)? {
            return Ok(());
        }
        link.stream = (pulse.stream_new)(link.context, c"Voice Replay".as_ptr(), &spec, null());
        if link.stream.is_null() || (pulse.stream_connect_record)(link.stream, device.as_ptr(), &buffers, FLAGS) < 0 {
            return Err(link.why());
        }
        if !link.wait(|| (pulse.stream_get_state)(link.stream), 2, shared)? {
            return Ok(());
        }
        *told = false;
        let mut cursor = Cursor::default();
        while !shared.stopped() {
            link.turn()?;
            if (pulse.stream_get_state)(link.stream) != 2 {
                return Err(link.why());
            }
            loop {
                let (mut data, mut len) = (null::<c_void>(), 0);
                if (pulse.stream_peek)(link.stream, &mut data, &mut len) < 0 {
                    return Err(link.why());
                }
                if len == 0 {
                    break;
                }
                let count = (len / block) as i64;
                // The last of what waits here was heard just now. The server's own times jump about
                let waiting = ((pulse.stream_readable_size)(link.stream) / block) as i64;
                let from = cursor.place(frame_at(now()) - waiting.max(count), count);
                let silent = data.is_null() || source == Source::Microphone && shared.muted.load(Ordering::Acquire);
                if !silent {
                    // Copied, as nothing says the server's memory is aligned
                    let bytes = std::slice::from_raw_parts(data.cast::<u8>(), count as usize * block);
                    let samples: Vec<i16> = bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
                    shared.ring().mix(from, &samples);
                }
                (pulse.stream_drop)(link.stream);
            }
        }
    }
    Ok(())
}
