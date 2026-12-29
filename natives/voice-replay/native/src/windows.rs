//! Reads one source of sound into the ring until told to stop.

use std::{
    ffi::c_void,
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Media::Audio::*,
        System::{
            Com::{
                BLOB, CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree,
                StructuredStorage::{
                    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
                },
            },
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Threading::{CreateEventW, GetCurrentProcessId, WaitForSingleObject},
            SystemInformation::GetLocalTime,
            Variant::VT_BLOB,
        },
        UI::Shell::{FOLDERID_Music, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    },
    core::{HSTRING, Interface, Ref, Result, implement},
};

use crate::{
    Shared, Source, WARN,
    chosen::{self, Chosen},
    log,
    ring::{CHANNELS, Cursor, RATE, frame_at},
};

/// What a source records from now.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Target {
    /// What this process and the ones it started play, on any device.
    Process,
    /// What plays on the output device with this id.
    Output(String),
    /// The microphone with this id, or Windows' default one for calls.
    Input(Option<String>),
}

fn devices() -> Result<IMMDeviceEnumerator> {
    // SAFETY: COM runs on this thread.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn default_output() -> Result<String> {
    // SAFETY: the string is copied, then freed once.
    unsafe {
        let id = devices()?
            .GetDefaultAudioEndpoint(eRender, eConsole)?
            .GetId()?;
        let text = id.to_string();
        CoTaskMemFree(Some(id.0.cast()));
        Ok(text?)
    }
}

/// Now, on the clock WASAPI stamps packets with, in 100 ns units.
pub fn now() -> i64 {
    let (mut count, mut per_second) = (0, 1);
    // SAFETY: both write to live integers and cannot fail on Windows XP on.
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut per_second);
    }
    (i128::from(count) * 10_000_000 / i128::from(per_second)) as i64
}

/// The local time, as a file's name.
pub fn stamp() -> String {
    // SAFETY: always safe.
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// The user's music folder.
pub fn music() -> std::result::Result<PathBuf, String> {
    // SAFETY: the string is copied, then freed once.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Music, KF_FLAG_DEFAULT, None).map_err(|err| err.to_string())?;
        let folder = path.to_string().map_err(|err| err.to_string());
        CoTaskMemFree(Some(path.0.cast::<c_void>()));
        folder.map(PathBuf::from)
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _: Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Windows' loopback of one process, from Windows 10 2004 on.
fn process_client() -> Result<IAudioClient> {
    let mut asked = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                // SAFETY: always safe.
                TargetProcessId: unsafe { GetCurrentProcessId() },
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // Borrows `asked`, so it must not be dropped, which would free it.
    let params = std::mem::ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of_val(&asked) as u32,
                        pBlobData: (&raw mut asked).cast(),
                    },
                },
            }),
        },
    });
    let (done, wait) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(done).into();
    // SAFETY: `asked` and `params` outlive the activation, which is waited for.
    unsafe {
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw const *params),
            &handler,
        )?;
        let _ = wait.recv();
        let (mut result, mut client) = (Default::default(), None);
        operation.GetActivateResult(&mut result, &mut client)?;
        result.ok()?;
        client
            .ok_or_else(windows::core::Error::empty)?
            .cast::<IAudioClient>()
    }
}

fn device_client(id: Option<&str>) -> Result<IAudioClient> {
    // SAFETY: COM runs on this thread, and the id outlives the call.
    unsafe {
        let devices = devices()?;
        let device = match id {
            Some(id) => devices.GetDevice(&HSTRING::from(id))?,
            None => devices.GetDefaultAudioEndpoint(eCapture, eCommunications)?,
        };
        device.Activate(CLSCTX_ALL, None)
    }
}

struct Event(HANDLE);

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: owned, and closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Open {
    client: IAudioClient,
    reader: IAudioCaptureClient,
    ready: Event,
}

impl Source {
    /// What to record, by what is picked in Discord.
    ///
    /// Discord plays videos and clips on Windows' default output even when
    /// calls go to another. Then the call's device is recorded, which leaves
    /// those out. Where both are one device, the games and music on it are
    /// left out instead, by recording only this process.
    fn target(self, chosen: Chosen) -> Target {
        match self {
            Self::Microphone => Target::Input(chosen.input),
            Self::Discord => match chosen.output {
                Some(id) if default_output().is_ok_and(|default| default != id) => {
                    Target::Output(id)
                }
                _ => Target::Process,
            },
        }
    }
}

impl Target {
    fn open(&self) -> Result<Open> {
        let client = match self {
            Self::Process => process_client()?,
            Self::Output(id) => device_client(Some(id))?,
            Self::Input(id) => device_client(id.as_deref())?,
        };
        let block = CHANNELS as u16 * 2;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: CHANNELS as u16,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * u32::from(block),
            nBlockAlign: block,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if !matches!(self, Self::Input(_)) {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }
        // SAFETY: `format` is read during the call, and the event outlives the
        // client in `Open`.
        unsafe {
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format, None)?;
            let ready = Event(CreateEventW(None, false, false, None)?);
            client.SetEventHandle(ready.0)?;
            let reader = client.GetService()?;
            Ok(Open {
                client,
                reader,
                ready,
            })
        }
    }
}

/// Runs until `shared.stop`, opening the device again when it goes away or
/// another is picked.
pub fn run(source: Source, shared: &Arc<Shared>) {
    // SAFETY: always safe.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut told = false;
    let mut chosen = Chosen::default();
    while !shared.stopped() {
        chosen = chosen::read().unwrap_or(chosen);
        let target = source.target(chosen.clone());
        match target.open().and_then(|open| {
            told = false;
            read(source, &target, &open, shared)
        }) {
            Ok(()) => {}
            Err(err) => {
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
}

/// Reads until told to stop, or until another device is picked.
fn read(source: Source, target: &Target, open: &Open, shared: &Shared) -> Result<()> {
    let mut cursor = Cursor::default();
    // SAFETY: every packet is read before it is released, and `buffer` holds
    // `frames` frames of the format `open` asked for.
    unsafe {
        open.client.Start()?;
        let mut looked = Instant::now();
        while !shared.stopped() {
            if looked.elapsed() > Duration::from_secs(2) {
                looked = Instant::now();
                if chosen::read().is_some_and(|chosen| source.target(chosen) != *target) {
                    break;
                }
            }
            WaitForSingleObject(open.ready.0, 100);
            while open.reader.GetNextPacketSize()? > 0 {
                let mut buffer = std::ptr::null_mut();
                let (mut frames, mut flags, mut heard) = (0, 0, 0u64);
                open.reader.GetBuffer(
                    &mut buffer,
                    &mut frames,
                    &mut flags,
                    None,
                    Some(&mut heard),
                )?;
                let count = i64::from(frames);
                let ends = now();
                let mut heard = heard as i64;
                // A driver without times: it was heard just now.
                if (ends - heard).abs() > 10_000_000 {
                    heard = ends - count * 10_000_000 / RATE;
                }
                let from = cursor.place(frame_at(heard), count);
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0
                    || (source == Source::Microphone && shared.muted.load(Ordering::Acquire));
                if !silent && !buffer.is_null() && frames > 0 {
                    let samples = std::slice::from_raw_parts(
                        buffer.cast::<c_void>().cast::<i16>(),
                        frames as usize * CHANNELS,
                    );
                    shared.ring().mix(from, samples);
                }
                open.reader.ReleaseBuffer(frames)?;
            }
        }
        open.client.Stop()
    }
}
