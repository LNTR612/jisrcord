//! Windows' own sound system hands a program a piece of memory to fill, and gets it back to play it. Between
//! the two this mixes left and right. The functions are the same for every stream in the program, so they are
//! changed once, in the tables Windows itself calls them by. Discord's files and other programs stay as they are.
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use windows::core::{Interface, GUID, HRESULT};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Media::Audio::{eConsole, eRender, IAudioClient, IAudioClient2, IAudioClient3, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, WAVEFORMATEX};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN};
use windows::Win32::System::Memory::{VirtualProtect, PAGE_PROTECTION_FLAGS, PAGE_READWRITE};

#[repr(C)]
pub struct Api {
    version: u32,
    context: usize,
    log: unsafe extern "C" fn(context: usize, level: u32, text: *const u8, len: usize),
}

type Reply = unsafe extern "C" fn(slot: *mut c_void, bytes: *const u8, len: usize);

static MONO: AtomicBool = AtomicBool::new(false);
static INSTALLED: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
static MIXED: AtomicUsize = AtomicUsize::new(0);

/// How samples lie in a stream's memory.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Float,
    Int16,
    Int32,
}

#[derive(Clone, Copy, Debug)]
struct Format {
    kind: Kind,
    channels: usize,
}

impl Format {
    /// None for one that has no two sides, or that is not known here. It is left alone then.
    unsafe fn read(format: *const WAVEFORMATEX) -> Option<Self> {
        let format = unsafe { format.as_ref()? };
        let (tag, bits, channels) = (format.wFormatTag, format.wBitsPerSample, usize::from(format.nChannels));
        // The longer form says the kind at the start of a GUID behind it
        let kind = if tag == 0xFFFE && format.cbSize >= 22 { unsafe { std::ptr::from_ref(format).cast::<u8>().add(24).cast::<u16>().read_unaligned() } } else { tag };
        let kind = match (kind, bits) {
            (3, 32) => Kind::Float,
            (1, 16) => Kind::Int16,
            (1, 32) => Kind::Int32,
            _ => return None,
        };
        (channels >= 2 && usize::from(format.nBlockAlign) == channels * usize::from(bits / 8)).then_some(Self { kind, channels })
    }

    /// Mixes the first two channels, which are left and right in every layout.
    unsafe fn mix(self, data: *mut u8, frames: usize) {
        macro_rules! each {
            ($sample:ty, $half:expr) => {{
                let data = data.cast::<$sample>();
                for frame in 0..frames {
                    unsafe {
                        let (left, right) = (data.add(frame * self.channels), data.add(frame * self.channels + 1));
                        let both = $half(left.read_unaligned(), right.read_unaligned());
                        left.write_unaligned(both);
                        right.write_unaligned(both);
                    }
                }
            }};
        }
        match self.kind {
            Kind::Float => each!(f32, |a: f32, b: f32| f32::midpoint(a, b)),
            Kind::Int16 => each!(i16, |a: i16, b: i16| ((i32::from(a) + i32::from(b)) / 2) as i16),
            Kind::Int32 => each!(i32, |a: i32, b: i32| ((i64::from(a) + i64::from(b)) / 2) as i32),
        }
        #[cfg(test)]
        MIXED.fetch_add(frames, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Streams {
    /// By the client that was set up, and by what fills its memory.
    clients: HashMap<usize, Option<Format>>,
    fillers: HashMap<usize, (Option<Format>, usize)>,
}

static STREAMS: LazyLock<Mutex<Streams>> = LazyLock::new(Mutex::default);

fn streams<T>(run: impl FnOnce(&mut Streams) -> T) -> T {
    run(&mut STREAMS.lock().unwrap_or_else(|e| e.into_inner()))
}

type Initialize = unsafe extern "system" fn(*mut c_void, i32, u32, i64, i64, *const WAVEFORMATEX, *const GUID) -> HRESULT;
type InitializeShared = unsafe extern "system" fn(*mut c_void, u32, u32, *const WAVEFORMATEX, *const GUID) -> HRESULT;
type GetService = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
type GetBuffer = unsafe extern "system" fn(*mut c_void, u32, *mut *mut u8) -> HRESULT;
type ReleaseBuffer = unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT;

/// Windows' own functions. The tables of the three kinds of client may hold different ones for the same thing.
static TABLES: LazyLock<Mutex<HashMap<usize, HashMap<usize, usize>>>> = LazyLock::new(Mutex::default);
static GET_BUFFER: AtomicUsize = AtomicUsize::new(0);
static RELEASE_BUFFER: AtomicUsize = AtomicUsize::new(0);

/// What was at `slot` in the table of `this`.
unsafe fn original(this: *mut c_void, slot: usize) -> usize {
    let table = unsafe { this.cast::<usize>().read() };
    TABLES.lock().unwrap_or_else(|e| e.into_inner()).get(&table).and_then(|all| all.get(&slot)).copied().unwrap_or(0)
}

const FAILED: HRESULT = HRESULT(0x8000_4005_u32 as i32);

unsafe extern "system" fn initialize(this: *mut c_void, mode: i32, flags: u32, long: i64, period: i64, format: *const WAVEFORMATEX, session: *const GUID) -> HRESULT {
    let next = unsafe { original(this, 3) };
    if next == 0 {
        return FAILED;
    }
    let done = unsafe { std::mem::transmute::<usize, Initialize>(next)(this, mode, flags, long, period, format, session) };
    if done.is_ok() {
        let format = unsafe { Format::read(format) };
        streams(|all| all.clients.insert(this as usize, format));
    }
    done
}

unsafe extern "system" fn initialize_shared(this: *mut c_void, flags: u32, period: u32, format: *const WAVEFORMATEX, session: *const GUID) -> HRESULT {
    let next = unsafe { original(this, 20) };
    if next == 0 {
        return FAILED;
    }
    let done = unsafe { std::mem::transmute::<usize, InitializeShared>(next)(this, flags, period, format, session) };
    if done.is_ok() {
        let format = unsafe { Format::read(format) };
        streams(|all| all.clients.insert(this as usize, format));
    }
    done
}

unsafe extern "system" fn get_service(this: *mut c_void, what: *const GUID, out: *mut *mut c_void) -> HRESULT {
    let next = unsafe { original(this, 14) };
    if next == 0 {
        return FAILED;
    }
    let done = unsafe { std::mem::transmute::<usize, GetService>(next)(this, what, out) };
    if done.is_ok() && !out.is_null() && unsafe { what.as_ref() } == Some(&IAudioRenderClient::IID) {
        let filler = unsafe { *out } as usize;
        streams(|all| {
            let format = all.clients.get(&(this as usize)).copied().flatten();
            all.fillers.insert(filler, (format, 0));
        });
    }
    done
}

unsafe extern "system" fn get_buffer(this: *mut c_void, frames: u32, out: *mut *mut u8) -> HRESULT {
    let done = unsafe { std::mem::transmute::<usize, GetBuffer>(GET_BUFFER.load(Ordering::Acquire))(this, frames, out) };
    if MONO.load(Ordering::Relaxed) && done.is_ok() && !out.is_null() {
        streams(|all| {
            if let Some(stream) = all.fillers.get_mut(&(this as usize)) {
                stream.1 = unsafe { *out } as usize;
            }
        });
    }
    done
}

unsafe extern "system" fn release_buffer(this: *mut c_void, frames: u32, flags: u32) -> HRESULT {
    const SILENT: u32 = 2;
    if MONO.load(Ordering::Relaxed) && frames > 0 {
        let stream = streams(|all| all.fillers.get_mut(&(this as usize)).map(|stream| (stream.0, std::mem::take(&mut stream.1))));
        if let Some((Some(format), data)) = stream.filter(|(_, data)| *data != 0 && flags & SILENT == 0) {
            unsafe { format.mix(data as *mut u8, frames as usize) };
        }
    }
    unsafe { std::mem::transmute::<usize, ReleaseBuffer>(RELEASE_BUFFER.load(Ordering::Acquire))(this, frames, flags) }
}

/// Puts `ours` at `slot` of a table and answers what was there.
unsafe fn swap(table: usize, slot: usize, ours: usize) -> windows::core::Result<usize> {
    let place = (table as *mut usize).wrapping_add(slot);
    let mut was = PAGE_PROTECTION_FLAGS::default();
    unsafe {
        VirtualProtect(place.cast(), size_of::<usize>(), PAGE_READWRITE, &mut was)?;
        let old = AtomicUsize::from_ptr(place).swap(ours, Ordering::AcqRel);
        let _ = VirtualProtect(place.cast(), size_of::<usize>(), was, &mut was);
        Ok(old)
    }
}

fn install() -> windows::core::Result<()> {
    if INSTALLED.load(Ordering::Acquire) {
        return Ok(());
    }
    unsafe {
        // The tables point here from now on, so this library has to stay
        let mut own = HMODULE::default();
        GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, windows::core::PCWSTR(install as *const () as *const u16), &mut own)?;
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let ready = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, format, None);
        CoTaskMemFree(Some(format.cast_const().cast()));
        ready?;
        let filler: IAudioRenderClient = client.GetService()?;
        let table = |object: *mut c_void| object.cast::<usize>().read();
        let fill = table(filler.as_raw());
        // First where they go on to: a stream may play already
        GET_BUFFER.store((fill as *const usize).add(3).read(), Ordering::Release);
        RELEASE_BUFFER.store((fill as *const usize).add(4).read(), Ordering::Release);
        swap(fill, 3, get_buffer as *const () as usize)?;
        swap(fill, 4, release_buffer as *const () as usize)?;
        let mut clients = vec![(table(client.as_raw()), false)];
        clients.extend(device.Activate::<IAudioClient2>(CLSCTX_ALL, None).ok().map(|c| (table(c.as_raw()), false)));
        clients.extend(device.Activate::<IAudioClient3>(CLSCTX_ALL, None).ok().map(|c| (table(c.as_raw()), true)));
        for (table, third) in clients {
            for (slot, ours) in [(3, initialize as *const () as usize), (14, get_service as *const () as usize), (20, initialize_shared as *const () as usize)] {
                if slot == 20 && !third {
                    continue;
                }
                let now = (table as *const usize).add(slot).read();
                if now != ours {
                    TABLES.lock().unwrap_or_else(|e| e.into_inner()).entry(table).or_default().insert(slot, now);
                    swap(table, slot, ours)?;
                }
            }
        }
    }
    INSTALLED.store(true, Ordering::Release);
    Ok(())
}

/// COM belongs to a thread, and the one that asks is Discord's.
fn install_apart() -> Result<(), String> {
    let done = std::thread::spawn(|| unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let done = install();
        CoUninitialize();
        done
    });
    done.join().map_err(|_| "it stopped early".to_owned())?.map_err(|err| err.to_string())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sunbird_native_init(api: *const Api) -> i32 {
    let Some(api) = (unsafe { api.as_ref() }) else { return 1 };
    match install_apart() {
        Ok(()) => 0,
        Err(why) => {
            let text = format!("the sound could not be reached: {why}");
            unsafe { (api.log)(api.context, 0, text.as_ptr(), text.len()) };
            1
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn sunbird_native_unload() {
    MONO.store(false, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mono_voices_set(arg: *const u8, len: usize, _reply: Reply, _slot: *mut c_void) {
    if len == 1 {
        MONO.store(unsafe { *arg } == 1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_are_even() {
        let mut float = [0.5_f32, 0.0, 9.0, -0.5, 0.5, 9.0];
        unsafe { Format { kind: Kind::Float, channels: 3 }.mix(float.as_mut_ptr().cast(), 2) };
        assert_eq!(float, [0.25, 0.25, 9.0, 0.0, 0.0, 9.0], "a third channel is left alone");
        let mut short = [i16::MAX, i16::MAX, 100, -300];
        unsafe { Format { kind: Kind::Int16, channels: 2 }.mix(short.as_mut_ptr().cast(), 2) };
        assert_eq!(short, [i16::MAX, i16::MAX, -100, -100]);
    }

    /// Through Windows' real sound system, too quiet to hear.
    #[test]
    fn a_real_stream_is_mixed() {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let Ok(device) = all.GetDefaultAudioEndpoint(eRender, eConsole) else { return println!("no speakers here") };
            install_apart().unwrap();
            install_apart().unwrap();
            for third in [false, true] {
                let client: IAudioClient = if third { device.Activate::<IAudioClient3>(CLSCTX_ALL, None).unwrap().cast().unwrap() } else { device.Activate(CLSCTX_ALL, None).unwrap() };
                let format = client.GetMixFormat().unwrap();
                let known = Format::read(format).unwrap();
                assert_eq!(known.kind, Kind::Float);
                if third {
                    let client: IAudioClient3 = client.cast().unwrap();
                    let (mut normal, mut step, mut least, mut most) = (0, 0, 0, 0);
                    client.GetSharedModeEnginePeriod(format, &mut normal, &mut step, &mut least, &mut most).unwrap();
                    client.InitializeSharedAudioStream(0x0004_0000, normal, format, None).unwrap();
                } else {
                    client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, format, None).unwrap();
                }
                let filler: IAudioRenderClient = client.GetService().unwrap();
                for (on, want) in [(0_u8, [0.0002_f32, 0.0]), (1, [0.0001, 0.0001])] {
                    mono_voices_set(&on, 1, nothing, std::ptr::null_mut());
                    let before = MIXED.load(Ordering::Relaxed);
                    let data = filler.GetBuffer(16).unwrap().cast::<f32>();
                    for frame in 0..16 {
                        for channel in 0..known.channels {
                            data.add(frame * known.channels + channel).write(if channel == 0 { 0.0002 } else { 0.0 });
                        }
                    }
                    filler.ReleaseBuffer(16, 0).unwrap();
                    assert_eq!(MIXED.load(Ordering::Relaxed) - before, if on == 1 { 16 } else { 0 });
                    // Nothing plays yet, so what was handed over is still there
                    assert_eq!([data.read(), data.add(1).read()], want, "third: {third}");
                }
                CoTaskMemFree(Some(format.cast_const().cast()));
            }
        }
    }

    unsafe extern "C" fn nothing(_: *mut c_void, _: *const u8, _: usize) {}
}
