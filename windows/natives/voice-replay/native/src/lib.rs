//! Keeps the last seconds of what Discord plays, and of the microphone, in memory, and writes them
//! to a file when asked. Loaded by the voice-replay plugin through Jisr. Nothing touches the disk
//! until a save, and nothing ever the network.
//!
//! Jisr hands a library only the newest thing its plugin said, looks for it every 0.7 seconds, and
//! does not pass the answer on. So the plugin says how everything should be, in one line, and
//! [`Recorder::set`] does what is different from before.

pub mod ring;

#[cfg(windows)]
mod chosen;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;

use std::{
    ffi::c_void,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

use ring::{CHANNELS, RATE, Ring, frame_at};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// What you hear from Discord.
    Discord,
    /// The microphone.
    Microphone,
}

/// What every source of one recording shares.
pub struct Shared {
    ring: Mutex<Ring>,
    stop: AtomicBool,
    /// The user is muted, so the microphone's sound is left out.
    muted: AtomicBool,
}

impl Shared {
    fn ring(&self) -> MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

/// One stay in a voice channel. It can still be saved after it ends.
struct Recording {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Recording {
    fn start(told: &Told) -> Self {
        let shared = Arc::new(Shared {
            ring: Mutex::new(Ring::new(told.seconds, frame_at(system::now()))),
            stop: AtomicBool::new(false),
            muted: AtomicBool::new(told.muted),
        });
        let sources = [Some(Source::Discord), told.microphone.then_some(Source::Microphone)];
        let threads = sources
            .into_iter()
            .flatten()
            .map(|source| {
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || system::run(source, &shared))
            })
            .collect();
        Self { shared, threads }
    }

    /// Ends it, and waits for its threads: the library may be unloaded next.
    fn stop(&mut self) {
        if !self.shared.stopped() {
            self.shared.ring().advance(frame_at(system::now()));
        }
        self.shared.stop.store(true, Ordering::Release);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }

    fn save(&self, folder: &Path) -> Result<(PathBuf, usize), String> {
        let samples = {
            let mut ring = self.shared.ring();
            if !self.shared.stopped() {
                ring.advance(frame_at(system::now()));
            }
            ring.copy()
        };
        let seconds = samples.len() / CHANNELS / RATE as usize;
        if seconds == 0 {
            return Err("nothing recorded yet".to_owned());
        }
        std::fs::create_dir_all(folder).map_err(|err| err.to_string())?;
        let (name, bytes) = (system::stamp(), ring::wav(&samples));
        for copy in 1..100 {
            let path = folder.join(if copy == 1 { format!("{name}.wav") } else { format!("{name} ({copy}).wav") });
            match std::fs::File::create_new(&path) {
                Ok(mut file) => {
                    if let Err(err) = file.write_all(&bytes) {
                        // A full disk leaves half a file otherwise
                        drop(file);
                        let _ = std::fs::remove_file(&path);
                        return Err(err.to_string());
                    }
                    return Ok((path, seconds));
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(err) => return Err(err.to_string()),
            }
        }
        Err("too many files with that name".to_owned())
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stop();
    }
}

/// How the plugin wants everything to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Told {
    recording: bool,
    seconds: u32,
    microphone: bool,
    muted: bool,
    /// When the user pressed save last, 0 for never.
    save: u64,
}

impl Told {
    /// `<recording 0/1> <seconds> <microphone 0/1> <muted 0/1> <save>`
    fn read(text: &str) -> Option<Self> {
        let all: Vec<u64> = text.split(' ').map(|part| part.parse().ok()).collect::<Option<_>>()?;
        let [recording, seconds, microphone, muted, save] = all[..] else { return None };
        Some(Self { recording: recording != 0, seconds: seconds.clamp(5, 300) as u32, microphone: microphone != 0, muted: muted != 0, save })
    }
}

/// What is different between two things the plugin said.
#[derive(PartialEq, Eq, Debug)]
struct Change {
    save: bool,
    start: bool,
    stop: bool,
}

fn change(before: Option<Told>, now: Told) -> Change {
    let was = before.filter(|told| told.recording);
    Change {
        // The first thing said may still hold an old press, from before the library was loaded
        save: now.save != 0 && before.is_some_and(|told| told.save != now.save),
        start: now.recording && was.is_none_or(|told| (told.seconds, told.microphone) != (now.seconds, now.microphone)),
        stop: was.is_some() && !now.recording,
    }
}

struct Recorder {
    told: Option<Told>,
    held: Option<Recording>,
}

impl Recorder {
    fn set(&mut self, text: &str, folder: impl FnOnce() -> Result<PathBuf, String>) -> String {
        let Some(now) = Told::read(text) else { return "error: bad argument".to_owned() };
        let change = change(self.told, now);
        self.told = Some(now);
        // First of all: a start forgets what was recorded before
        let mut answer = "ok".to_owned();
        if change.save {
            let saved = self.held.as_ref().ok_or_else(|| "nothing recorded yet".to_owned()).and_then(|held| held.save(&folder()?));
            answer = match saved {
                Ok((path, seconds)) => format!("{seconds}\n{}", path.display()),
                Err(err) => format!("error: {err}"),
            };
            match answer.strip_prefix("error: ") {
                Some(err) => log(WARN, &format!("voice-replay: not saved: {err}")),
                None => log(INFO, "voice-replay: saved"),
            }
        }
        if let Some(held) = &mut self.held {
            held.shared.muted.store(now.muted, Ordering::Release);
            if change.stop {
                held.stop();
            }
        }
        if change.start {
            // Gone before the new one begins, so there is never memory for two
            self.held = None;
            self.held = Some(Recording::start(&now));
        }
        answer
    }
}

static RECORDER: Mutex<Recorder> = Mutex::new(Recorder { told: None, held: None });

fn recorder() -> MutexGuard<'static, Recorder> {
    RECORDER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the plugin says. Answers `ok`, `<seconds>\n<path>` after a save, or `error: <why>`.
pub fn set(text: &str) -> String {
    recorder().set(text, || Ok(system::music()?.join("Voice Replays")))
}

/// Stops and forgets everything.
pub fn forget() {
    let mut all = recorder();
    all.told = None;
    all.held = None;
}

/// The start of Sunbird's `Api`, version 1.
#[repr(C)]
pub struct Api {
    version: u32,
    context: usize,
    log: unsafe extern "C" fn(usize, u32, *const u8, usize),
}

type Log = (usize, unsafe extern "C" fn(usize, u32, *const u8, usize));
static LOG: Mutex<Option<Log>> = Mutex::new(None);
const INFO: u32 = 0;
const WARN: u32 = 1;

/// Into Discord's log, which Debug Dev shows.
fn log(level: u32, text: &str) {
    let to = *LOG.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((context, log)) = to {
        // SAFETY: Sunbird's own function, for the life of the process.
        unsafe { log(context, level, text.as_ptr(), text.len()) };
    }
}

/// # Safety
/// `api` is null or Sunbird's.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sunbird_native_init(api: *const Api) -> i32 {
    // SAFETY: as documented.
    let Some(api) = (unsafe { api.as_ref() }) else { return 1 };
    if api.version != 1 {
        return 2;
    }
    *LOG.lock().unwrap_or_else(PoisonError::into_inner) = Some((api.context, api.log));
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn sunbird_native_unload() {
    forget();
    *LOG.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

type Reply = unsafe extern "C" fn(*mut c_void, *const u8, usize);

/// # Safety
/// Called by Sunbird's `native.call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voice_replay_set(arg: *const u8, len: usize, reply: Reply, slot: *mut c_void) {
    let arg = if arg.is_null() {
        &[]
    } else {
        // SAFETY: Sunbird passes `len` readable bytes.
        unsafe { std::slice::from_raw_parts(arg, len) }
    };
    let text = std::panic::catch_unwind(|| set(&String::from_utf8_lossy(arg))).unwrap_or_else(|_| "error: the recorder failed".to_owned());
    // SAFETY: `reply` copies the bytes.
    unsafe { reply(slot, text.as_ptr(), text.len()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(text: &str) -> Told {
        Told::read(text).unwrap()
    }

    #[test]
    fn reads_what_the_plugin_says() {
        assert_eq!(told("1 30 1 0 1798426429082"), Told { recording: true, seconds: 30, microphone: true, muted: false, save: 1_798_426_429_082 });
        assert_eq!(told("1 9999 0 1 0").seconds, 300);
        for bad in ["", "1 30 1 0", "1 30 1 0 0 0", "1 x 1 0 0", "1 -5 1 0 0"] {
            assert_eq!(Told::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn does_only_what_is_different() {
        let does = |before: Option<&str>, now: &str| {
            let Change { save, start, stop } = change(before.map(told), told(now));
            [save, start, stop]
        };
        assert_eq!(does(None, "0 30 1 0 0"), [false, false, false]);
        assert_eq!(does(None, "1 30 1 0 0"), [false, true, false], "turned on in a call");
        assert_eq!(does(None, "1 30 1 0 7"), [false, true, false], "an old press saves nothing");
        assert_eq!(does(Some("1 30 1 0 0"), "1 30 1 1 0"), [false, false, false], "muting goes on");
        assert_eq!(does(Some("1 30 1 0 0"), "1 60 1 0 0"), [false, true, false], "another length starts over");
        assert_eq!(does(Some("1 30 1 0 0"), "1 30 0 0 0"), [false, true, false]);
        assert_eq!(does(Some("1 30 1 0 0"), "0 30 1 0 0"), [false, false, true]);
        assert_eq!(does(Some("0 30 1 0 0"), "0 30 1 0 7"), [true, false, false], "saved after leaving");
        assert_eq!(does(Some("0 30 1 0 7"), "0 30 1 0 7"), [false, false, false]);
        assert_eq!(does(Some("1 30 1 0 7"), "1 30 1 0 0"), [false, false, false], "the plugin started again");
        assert_eq!(does(Some("1 30 1 0 0"), "0 30 1 0 7"), [true, false, true], "both within one look");
    }
}
