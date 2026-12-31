use super::{Launch, Tray};
use crate::config::Paths;
use anyhow::{bail, Context, Result};
use std::ffi::OsStr;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::{Debug::WriteProcessMemory, ToolHelp::*};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{VirtualAllocEx, MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE};
use windows_sys::Win32::System::Threading::*;

pub const FILES: [&str; 3] = ["jisr.exe", "jisr.dll", "jisr-pages.dll"];
/// The program of the other system, which a release can hold too.
pub const OTHER: &str = "jisr";
pub const PLATFORM: &str = "win";
pub const PHOENIX: &str = "Discord.exe";
/// Not made for Windows yet, so it is never there.
pub const LOOKS: &str = "jisr-looks.dll";
pub const PARTS: &[&str] = &FILES;
pub const LIBRARY_END: &str = ".dll";
pub const NO_LIBRARY: &str = "jisr.dll is missing, and without it Discord can't reach Jisr. Run the installer again and choose Reinstall / Repair";
pub const AROUND: &str = "Discord يتصل بدون Jisr، فالبلوقنات طافية. افتح الانستولر واضغط Reinstall / Repair.";

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// A handle that closes itself.
struct Open(HANDLE);
impl Open {
    fn new(handle: HANDLE) -> Option<Self> {
        (!handle.is_null() && handle != INVALID_HANDLE_VALUE).then_some(Self(handle))
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and is closed once
        unsafe { CloseHandle(self.0) };
    }
}

pub fn one_heap() {}

/// `libname.so` on Linux is `name.dll` here.
pub fn library(name: &str) -> String {
    let name = name.strip_suffix(".so").unwrap_or(name);
    format!("{}.dll", name.strip_prefix("lib").unwrap_or(name))
}

pub fn log_file() -> PathBuf {
    let own = std::env::var_os("LIBDISCORD_DATA_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from);
    own.unwrap_or_else(|| local().join("DiscordPhoenix")).join("logs").join("discord-desktop.log")
}

pub fn downloads() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Downloads")
}

/// Runs a script of ours in Windows PowerShell. What it works on goes in through the environment,
/// so no text from Discord is ever part of a command.
fn script(code: &str, env: &[(&str, &OsStr)], after: impl FnOnce() + Send + 'static) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    let program = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut child = std::process::Command::new(program)
        .args(["-NoProfile", "-NonInteractive", "-Command", code])
        .envs(env.iter().copied())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
        after();
    });
    Ok(())
}

pub fn speak(text: &str, rate: &str) -> Result<()> {
    let code = "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = [Math]::Max(-10, [Math]::Min(10, [int]([double]$env:JISR_RATE / 10))); $s.Speak($env:JISR_TEXT)";
    script(code, &[("JISR_TEXT", text.as_ref()), ("JISR_RATE", rate.as_ref())], || {})
}

pub fn play(file: PathBuf, volume: f64) -> Result<()> {
    let code = "Add-Type -AssemblyName PresentationCore; $p = New-Object System.Windows.Media.MediaPlayer; $p.Volume = [double]::Parse($env:JISR_VOLUME, [Globalization.CultureInfo]::InvariantCulture); $p.Open([Uri]$env:JISR_SOUND); for ($i = 0; $i -lt 50 -and !$p.NaturalDuration.HasTimeSpan; $i++) { Start-Sleep -Milliseconds 100 }; $p.Play(); if ($p.NaturalDuration.HasTimeSpan) { Start-Sleep -Milliseconds ([Math]::Min(30000, $p.NaturalDuration.TimeSpan.TotalMilliseconds + 200)) }; $p.Close()";
    let (sound, volume) = (file.clone(), volume.to_string());
    script(code, &[("JISR_SOUND", sound.as_os_str()), ("JISR_VOLUME", volume.as_ref())], move || drop(std::fs::remove_file(file)))
}

/// Jisr has no window of its own, so what it prints goes to the terminal that started it, if any.
pub fn console() {
    // SAFETY: no arguments to get wrong; it fails without a terminal, which is fine
    unsafe { windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS) };
}

fn local() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
}

/// The account in front of Discord's switcher. It writes that down each time the user changes it.
pub fn front_account() -> Option<String> {
    static KNOWN: std::sync::Mutex<Option<(std::time::SystemTime, Option<String>)>> = std::sync::Mutex::new(None);
    let own = std::env::var_os("LIBDISCORD_ROAMING_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from);
    let file = own.unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("DiscordPhoenix")).join("roaming_prefs.json");
    let written = std::fs::metadata(&file).ok()?.modified().ok()?;
    let mut known = KNOWN.lock().unwrap();
    if let Some((at, account)) = known.as_ref().filter(|(at, _)| *at == written) {
        let _ = at;
        return account.clone();
    }
    // Nothing else in it is read. While it is being written, what was there before still holds
    let Ok(all) = serde_json::from_slice::<serde_json::Value>(&std::fs::read(&file).ok()?) else { return known.as_ref().and_then(|(_, account)| account.clone()) };
    let account = all["desktop.main_account"].as_str().filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).map(str::to_owned);
    *known = Some((written, account.clone()));
    account
}

pub fn folders() -> [PathBuf; 3] {
    let data = local().join("Jisr");
    [PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Jisr"), data.clone(), data.join("run")]
}

// Windows already keeps other users out of everything under a user's AppData
pub fn only_mine(_dir: &Path) -> Result<()> {
    Ok(())
}

pub fn create_mine(path: &Path) -> Result<std::fs::File> {
    Ok(std::fs::OpenOptions::new().write(true).create_new(true).open(path)?)
}

pub fn random(into: &mut [u8]) -> Result<()> {
    use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
    // SAFETY: the pointer and length are those of `into`
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), into.as_mut_ptr(), into.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status != 0 {
        bail!("Windows gave no random numbers ({status:#x})");
    }
    Ok(())
}

/// jisr.dll adds this one certificate to what Windows trusts, inside Phoenix only.
pub fn trust(_pem: &str, der: &[u8]) -> Result<Vec<u8>> {
    Ok(der.to_vec())
}

/// The newest `phoenix-<version>` in the folder of Discord, Discord PTB or Discord Canary.
fn newest_build(root: &Path) -> Option<PathBuf> {
    let version = |name: &str| name.strip_prefix("phoenix-")?.split('.').map(|part| part.parse().ok()).collect::<Option<Vec<u32>>>();
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|entry| Some((version(entry.file_name().to_str()?)?, program_in(&entry.path())?)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, program)| program)
}

/// Phoenix itself, and not the classic Discord, which has no voice engine of this name beside it.
fn program_in(dir: &Path) -> Option<PathBuf> {
    if !dir.join("discord_media_core.dll").is_file() {
        return None;
    }
    [PHOENIX, "DiscordPTB.exe", "DiscordCanary.exe", "DiscordDevelopment.exe"].iter().map(|name| dir.join(name)).find(|p| p.is_file())
}

/// The program at a place the user chose: Phoenix itself, its folder, or the folder of a Discord
/// that updates itself, where every version has a folder of its own.
pub fn chosen(path: &Path) -> PathBuf {
    if !path.is_dir() {
        return path.to_owned();
    }
    program_in(path).or_else(|| program_in(&path.join("app"))).or_else(|| newest_build(path)).unwrap_or_else(|| path.join(PHOENIX))
}

/// Keeps a terminal from flashing up for a program that has one.
pub fn no_window(command: &mut tokio::process::Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

pub fn programs(paths: &Paths) -> Vec<PathBuf> {
    // These two keep their sign-ins in the same place, so the newer one can take over from the other
    let mut all = vec![crate::phoenix::binary(paths), chosen(&local().join("DiscordPhoenix"))];
    all.retain(|program| program.is_file());
    all.sort_by_key(|program| std::cmp::Reverse(crate::phoenix::parts(&version(program).unwrap_or_default())));
    all.extend(["Discord", "DiscordPTB", "DiscordCanary"].iter().map(|name| chosen(&local().join(name))));
    all
}

/// The Phoenix that was installed by itself, which nothing updates.
pub fn alone(program: &Path) -> bool {
    program.starts_with(local().join("DiscordPhoenix"))
}

/// What a program says its version is, such as 2.0.102170.
pub fn version(program: &Path) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
    let name: Vec<u16> = program.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the buffer is as big as Windows said, and what is found in it is read before it goes.
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), std::ptr::null_mut());
        let mut all = vec![0_u32; (size as usize).div_ceil(4)];
        let (mut at, mut len) = (std::ptr::null_mut(), 0);
        if size == 0 || GetFileVersionInfoW(name.as_ptr(), 0, size, all.as_mut_ptr().cast()) == 0 || VerQueryValueW(all.as_ptr().cast(), [92_u16, 0].as_ptr(), &raw mut at, &raw mut len) == 0 || (len as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let info = at.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let (high, low) = (info.dwFileVersionMS, info.dwFileVersionLS);
        Some(format!("{}.{}.{}.{}", high >> 16, high & 0xffff, low >> 16, low & 0xffff))
    }
}

/// A symbolic link would need administrator rights, so the version is in a small file.
pub fn current(root: &Path) -> PathBuf {
    let version = std::fs::read_to_string(root.join("current.txt")).unwrap_or_default();
    root.join(if version.is_empty() { "current" } else { version.trim() })
}

pub fn make_current(root: &Path, version: &str) -> Result<()> {
    crate::config::write_atomic(&root.join("current.txt"), version.as_bytes())
}

pub fn replace(fresh: &Path, to: &Path) -> Result<()> {
    // A program or library in use can't be written over or deleted, but it can be moved aside
    let aside = |n: usize| {
        let mut name = to.as_os_str().to_owned();
        name.push(if n == 0 { ".old".to_owned() } else { format!(".old{n}") });
        PathBuf::from(name)
    };
    // What an update before this one moved aside may still run
    let old: Vec<PathBuf> = (0..20).map(aside).collect();
    old.iter().for_each(|old| drop(std::fs::remove_file(old)));
    let aside = old.iter().find(|old| !old.exists()).context("too many old copies are still in use. Restart the computer")?;
    if to.exists() {
        std::fs::rename(to, aside)?;
    }
    if let Err(err) = std::fs::rename(fresh, to) {
        let _ = std::fs::rename(aside, to);
        return Err(err.into());
    }
    let _ = std::fs::remove_file(aside);
    Ok(())
}

pub fn start(launch: Launch) -> Result<tokio::process::Child> {
    let mut command = tokio::process::Command::new(&launch.program);
    let load = launch.libraries.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("|");
    // Phoenix alone sees these. jisr.dll takes them away from every program it opens
    command.args(launch.args).envs(launch.env).env("JISR_RUN", launch.mark);
    command.env("JISR_PROXY", launch.gateway).env("JISR_CA", &launch.trust).env("JISR_LOAD", load);
    if let Some(dir) = launch.program.parent() {
        command.current_dir(dir);
    }
    let mut child = command.creation_flags(CREATE_SUSPENDED).spawn().with_context(|| launch.program.display().to_string())?;
    if let Err(err) = load_and_go(&child, &launch.libraries) {
        let _ = child.start_kill();
        return Err(err.context("Jisr could not get into Discord"));
    }
    Ok(child)
}

/// Phoenix takes libraries from Windows' own folder only. This has its first thread load Jisr's
/// as soon as Windows is done preparing the process, before any code of Phoenix's runs.
fn load_and_go(child: &tokio::process::Child, libraries: &[PathBuf]) -> Result<()> {
    let (pid, process) = (child.id().context("it closed at once")?, child.raw_handle().context("it closed at once")?);
    // SAFETY: plain calls with valid arguments; every handle is checked
    unsafe {
        let threads = Open::new(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)).context("no list of threads")?;
        let mut entry = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..std::mem::zeroed() };
        let mut more = Thread32First(threads.0, &mut entry);
        while more != 0 && entry.th32OwnerProcessID != pid {
            more = Thread32Next(threads.0, &mut entry);
        }
        if more == 0 {
            bail!("it has no thread");
        }
        let thread = Open::new(OpenThread(THREAD_SET_CONTEXT | THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID)).context("its thread is closed to us")?;
        // kernel32 sits at the same address in every process of a boot
        let load = GetProcAddress(GetModuleHandleW(wide("kernel32.dll").as_ptr()), c"LoadLibraryW".as_ptr().cast()).context("no LoadLibraryW")?;
        for library in libraries {
            let text = wide(library);
            let size = size_of_val(text.as_slice());
            let there = VirtualAllocEx(process, std::ptr::null(), size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            if there.is_null()
                || WriteProcessMemory(process, there, text.as_ptr().cast(), size, std::ptr::null_mut()) == 0
                || QueueUserAPC(Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(usize)>(load)), thread.0, there as usize) == 0
            {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        if ResumeThread(thread.0) == u32::MAX {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}

pub async fn told_to_stop() {
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending().await
    }
}

/// Opens a folder in Explorer.
pub fn show(folder: &Path) {
    // SAFETY: both texts end in zero and outlive the call
    unsafe { windows_sys::Win32::UI::Shell::ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(folder).as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
}

/// The name and build of the system.
pub fn system() -> String {
    let mut version = windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW>() as u32, ..unsafe { std::mem::zeroed() } };
    // SAFETY: the size is set, and unlike GetVersionEx this one tells the truth
    unsafe { windows_sys::Wdk::System::SystemServices::RtlGetVersion(&mut version) };
    format!("Windows {}.{}.{}", version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber)
}

/// When the computer was turned on.
pub fn booted() -> Option<std::time::SystemTime> {
    // SAFETY: it takes nothing and always answers
    std::time::SystemTime::now().checked_sub(std::time::Duration::from_millis(unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }))
}

static FAULT: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();

/// Writes down where this program falls, should it.
pub fn watch_faults(file: &Path) {
    use windows_sys::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
    /// Text in a place of its own, as a program that falls may have no working memory left.
    struct Line([u8; 200], usize);
    impl std::fmt::Write for Line {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            let len = text.len().min(self.0.len() - self.1);
            self.0[self.1..self.1 + len].copy_from_slice(&text.as_bytes()[..len]);
            self.1 += len;
            Ok(())
        }
    }
    unsafe extern "system" fn fell(what: *const EXCEPTION_POINTERS) -> i32 {
        use std::fmt::Write;
        use windows_sys::Win32::Storage::FileSystem::{CreateFileW, WriteFile, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE};
        let record = &*(*what).ExceptionRecord;
        let (at, base) = (record.ExceptionAddress as usize, GetModuleHandleW(std::ptr::null()) as usize);
        let mut line = Line([0; 200], 0);
        let _ = writeln!(line, "{:08x} jisr+{:x}", record.ExceptionCode as u32, at.wrapping_sub(base));
        if let Some(path) = FAULT.get() {
            let file = CreateFileW(path.as_ptr(), FILE_GENERIC_WRITE, 0, std::ptr::null(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, std::ptr::null_mut());
            let mut wrote = 0;
            WriteFile(file, line.0.as_ptr(), line.1 as u32, &mut wrote, std::ptr::null_mut());
        }
        0 // Windows goes on as it would have
    }
    if FAULT.set(wide(file)).is_ok() {
        // SAFETY: the function stays for as long as the program runs
        unsafe { SetUnhandledExceptionFilter(Some(fell)) };
    }
}

pub fn crashed(status: std::process::ExitStatus) -> bool {
    // Windows' own errors start with C. Ctrl+C is one of them and is no crash, and neither is the -1
    // some tools close a program with
    status.code().is_some_and(|code| code as u32 >> 28 == 0xC && code as u32 != 0xC000_013A)
}

fn program_of(pid: u32) -> Option<PathBuf> {
    // SAFETY: the buffer and its length go together, and the handle is checked
    unsafe {
        let process = Open::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))?;
        let (mut path, mut len) = ([0u16; 1024], 1024);
        (QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut len) != 0)
            .then(|| PathBuf::from(std::ffi::OsString::from_wide(&path[..len as usize])))
    }
}

/// Every open Phoenix, as its process and the one that started it.
fn phoenixes() -> Vec<(u32, u32)> {
    let mut found = Vec::new();
    // SAFETY: the entry has its size set, and the snapshot is checked
    unsafe {
        let Some(all) = Open::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)) else { return found };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..std::mem::zeroed() };
        let mut more = Process32FirstW(all.0, &mut entry);
        while more != 0 {
            let pid = entry.th32ProcessID;
            let name = String::from_utf16_lossy(&entry.szExeFile).to_lowercase();
            if name.starts_with("discord") && program_of(pid).is_some_and(|p| p.parent().and_then(program_in).is_some_and(|it| it.file_name().map(OsStr::to_ascii_lowercase) == p.file_name().map(OsStr::to_ascii_lowercase))) {
                found.push((pid, entry.th32ParentProcessID));
            }
            more = Process32NextW(all.0, &mut entry);
        }
    }
    found
}

pub fn others(_mark: &str, child: Option<u32>) -> bool {
    let all = phoenixes();
    // Phoenix starts itself again for some of its work, so one started by another is not a second Discord
    all.iter().any(|(pid, parent)| Some(*pid) != child && !all.iter().any(|(other, _)| other == parent))
}

/// The jisr.dll a program has in it.
fn jisr_in(pid: u32) -> Option<PathBuf> {
    // SAFETY: the entry has its size set, and the snapshot is checked
    unsafe {
        let Some(all) = Open::new(CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid)) else { return None };
        let mut entry = MODULEENTRY32W { dwSize: size_of::<MODULEENTRY32W>() as u32, ..std::mem::zeroed() };
        let mut more = Module32FirstW(all.0, &mut entry);
        while more != 0 {
            if String::from_utf16_lossy(&entry.szModule).split('\0').next().is_some_and(|name| name.eq_ignore_ascii_case(FILES[1])) {
                let len = entry.szExePath.iter().position(|c| *c == 0).unwrap_or(entry.szExePath.len());
                return Some(std::ffi::OsString::from_wide(&entry.szExePath[..len]).into());
            }
            more = Module32NextW(all.0, &mut entry);
        }
    }
    None
}

/// The Phoenix this run started, and what Phoenix started itself again as. Another copy of Jisr, such as
/// one being tested, can have a Discord of its own open: only those with the jisr.dll beside this program are ours.
pub fn ours(_mark: &str, child: u32) -> Vec<u32> {
    let beside = std::env::current_exe().and_then(|it| it.with_file_name(FILES[1]).canonicalize()).ok();
    let mine = |pid| beside.is_some() && jisr_in(pid).and_then(|it| it.canonicalize().ok()) == beside;
    let mut all: Vec<u32> = phoenixes().into_iter().map(|(pid, _)| pid).filter(|pid| *pid != child && mine(*pid)).collect();
    if child != 0 {
        all.push(child);
    }
    all
}

/// Discords that are open. No Jisr runs when this is asked, so none of them has one. Phoenix runs once: a second one only shows the first and ends.
pub fn in_the_way() -> Vec<u32> {
    // The tests leave the Discord of whoever runs them alone
    if cfg!(feature = "test-upstream") { Vec::new() } else { phoenixes().into_iter().map(|(pid, _)| pid).collect() }
}

/// Closes programs. Closing its window only puts Discord in the tray, so there is no softer way.
pub fn close(all: Vec<u32>, _hard: bool) {
    for pid in all {
        // SAFETY: the handle is checked, and closing Discord is what the user asked for
        unsafe {
            if let Some(process) = Open::new(OpenProcess(PROCESS_TERMINATE, 0, pid)) {
                TerminateProcess(process.0, 0);
            }
        }
    }
}

pub async fn ask(text: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let text = wide(text);
    let style = MB_YESNO | MB_ICONQUESTION | MB_TOPMOST | MB_SETFOREGROUND | MB_RTLREADING | MB_RIGHT;
    // SAFETY: both texts end in zero and outlive the call
    tokio::task::spawn_blocking(move || unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), wide("Jisr").as_ptr(), style) == IDYES }).await.unwrap_or(false)
}

/// Starts a new Jisr, which waits for this one to end.
pub fn again(program: &Path, args: impl Iterator<Item = String>) {
    if let Err(err) = std::process::Command::new(program).args(args).spawn() {
        eprintln!("jisr: could not start again: {err}");
    }
}

/// jisr.dll holds a mutex of this name for as long as its Phoenix is open.
pub fn still_running(mark: &str) -> bool {
    // SAFETY: the name ends in zero and the handle is checked
    unsafe { Open::new(OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(format!("Local\\Jisr-{mark}")).as_ptr())).is_some() }
}

pub fn is_jisr(pid: u64) -> bool {
    // An update moved the program of one that still runs aside, to `jisr.exe.old`
    program_of(pid as u32).and_then(|p| p.file_name().map(|name| name.to_string_lossy().to_ascii_lowercase()))
        .is_some_and(|name| name.strip_prefix(FILES[0]).is_some_and(|rest| rest.is_empty() || rest.starts_with(".old")))
}

pub fn give_back_memory() {}

static TOASTS: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(Vec::new());

/// Notifications go away with the program that showed them, so they get their time first. The icon beside
/// the clock would stay behind without its program, until the mouse passes over it.
pub fn finish() {
    let toasts = std::mem::take(&mut *TOASTS.lock().unwrap());
    toasts.into_iter().for_each(|toast| drop(toast.join()));
    let window = TRAY.swap(0, Relaxed);
    if window != 0 {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        // SAFETY: it only waits for the window's own thread, and not for long
        unsafe { SendMessageTimeoutW(window as _, WM_CLOSE, 0, 0, SMTO_ABORTIFHUNG, 1000, std::ptr::null_mut()) };
    }
}

/// The window behind the icon beside the clock, or 0.
static TRAY: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// Whether the icon's menu turned the plugins off, so it offers them back.
pub static PLUGINS_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PICKED: std::sync::OnceLock<Box<dyn Fn(Tray) + Send + Sync>> = std::sync::OnceLock::new();
const CLICKED: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 1;

/// Jisr has no window, so this icon is how the user sees that it runs, and closes it.
pub fn tray(picked: impl Fn(Tray) + Send + Sync + 'static) {
    // The tests start many of them
    if cfg!(feature = "test-upstream") && std::env::var_os("JISR_TEST_TRAY").is_none() || PICKED.set(Box::new(picked)).is_err() {
        return;
    }
    std::thread::spawn(|| {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let name = wide("JisrTray");
        // SAFETY: the window and its messages belong to this thread, and the class name outlives both
        unsafe {
            let program = GetModuleHandleW(std::ptr::null());
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(tray_window), hInstance: program, lpszClassName: name.as_ptr(), ..std::mem::zeroed() });
            // Never shown, and a tool window: the taskbar gives any other a button once its menu opens. A message-only window would not hear that the taskbar started again
            let window = CreateWindowExW(WS_EX_TOOLWINDOW, name.as_ptr(), wide("Jisr").as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), program, std::ptr::null());
            if window.is_null() {
                return;
            }
            tray_icon(window);
            TRAY.store(window as isize, Relaxed);
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        }
    });
}

fn tray_data(window: windows_sys::Win32::Foundation::HWND) -> windows_sys::Win32::UI::Shell::NOTIFYICONDATAW {
    // SAFETY: all of it may be zero
    windows_sys::Win32::UI::Shell::NOTIFYICONDATAW { cbSize: size_of::<windows_sys::Win32::UI::Shell::NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, ..unsafe { std::mem::zeroed() } }
}

unsafe fn tray_icon(window: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::{Shell::*, WindowsAndMessaging::*};
    let mut icon = tray_data(window);
    (icon.uFlags, icon.uCallbackMessage) = (NIF_ICON | NIF_MESSAGE | NIF_TIP, CLICKED);
    icon.hIcon = LoadImageW(GetModuleHandleW(std::ptr::null()), 1 as _, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_SHARED) as _;
    let tip = wide("Jisr");
    icon.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(NIM_ADD, &icon);
}

unsafe extern "system" fn tray_window(window: windows_sys::Win32::Foundation::HWND, message: u32, w: usize, l: isize) -> isize {
    use windows_sys::Win32::UI::{Shell::*, WindowsAndMessaging::*};
    static TASKBAR: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let taskbar = *TASKBAR.get_or_init(|| RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
    let picked = |what| PICKED.get().into_iter().for_each(|tell| tell(what));
    match message {
        CLICKED if l as u32 == WM_LBUTTONUP => picked(Tray::Open),
        CLICKED if l as u32 == WM_RBUTTONUP => {
            let menu = CreatePopupMenu();
            for (id, what, label) in [(1, MF_STRING, "Open Discord"), (4, MF_STRING, if PLUGINS_OFF.load(Relaxed) { "Turn Plugins Back On" } else { "Turn Off All Plugins" }), (2, MF_STRING, "Restart"), (5, MF_STRING, "Crash Logs"), (0, MF_SEPARATOR, ""), (3, MF_STRING, "Quit Jisr and Discord")] {
                AppendMenuW(menu, what, id, wide(label).as_ptr());
            }
            SetMenuDefaultItem(menu, 1, 0);
            let mut at = std::mem::zeroed();
            GetCursorPos(&mut at);
            // Without this the menu stays open when something else is clicked
            SetForegroundWindow(window);
            TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, at.x, at.y, 0, window, std::ptr::null());
            PostMessageW(window, WM_NULL, 0, 0);
            DestroyMenu(menu);
        }
        WM_COMMAND => match w & 0xffff {
            1 => picked(Tray::Open),
            2 => picked(Tray::Restart),
            3 => picked(Tray::Quit),
            4 => picked(Tray::Plugins),
            5 => picked(Tray::Crashes),
            _ => {}
        },
        WM_CLOSE => {
            Shell_NotifyIconW(NIM_DELETE, &tray_data(window));
            DestroyWindow(window);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ if message == taskbar => tray_icon(window),
        _ => return DefWindowProcW(window, message, w, l),
    }
    0
}

fn fill(icon: &mut windows_sys::Win32::UI::Shell::NOTIFYICONDATAW, title: &[u16], text: &[u16]) {
    for (to, from) in [(&mut icon.szInfoTitle[..], title), (&mut icon.szInfo[..], text)] {
        let len = from.len().min(to.len() - 1);
        to[..len].copy_from_slice(&from[..len]);
    }
}

/// A notification from the tray, for when Discord itself can't show it.
pub fn toast(title: &str, text: &str) {
    #[cfg(feature = "test-upstream")]
    if let Some(file) = std::env::var_os("JISR_TEST_TOASTS") {
        use std::io::Write;
        let file = std::fs::OpenOptions::new().append(true).create(true).open(file);
        return drop(file.and_then(|mut file| file.write_all(format!("{title} {text}\n").as_bytes()))); // in one go, as two may come at once
    }
    eprintln!("{title}: {text}");
    let (title, text) = (wide(title), wide(text));
    let shown = std::thread::spawn(move || {
        use windows_sys::Win32::UI::{Shell::*, WindowsAndMessaging::*};
        // SAFETY: the window belongs to this thread, and both texts are cut to fit and end in zero
        unsafe {
            let tray = TRAY.load(Relaxed);
            if tray != 0 {
                let mut icon = tray_data(tray as _);
                icon.uFlags = NIF_INFO;
                fill(&mut icon, &title, &text);
                Shell_NotifyIconW(NIM_MODIFY, &icon);
                return std::thread::sleep(std::time::Duration::from_secs(12));
            }
            let window = CreateWindowExW(0, wide("STATIC").as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            let mut icon = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, uFlags: NIF_ICON | NIF_INFO, ..std::mem::zeroed() };
            icon.hIcon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1 as _);
            if icon.hIcon.is_null() {
                icon.hIcon = LoadIconW(std::ptr::null_mut(), IDI_INFORMATION);
            }
            fill(&mut icon, &title, &text);
            Shell_NotifyIconW(NIM_ADD, &icon);
            // The notification goes away with its icon
            std::thread::sleep(std::time::Duration::from_secs(12));
            Shell_NotifyIconW(NIM_DELETE, &icon);
            DestroyWindow(window);
        }
    });
    TOASTS.lock().unwrap().push(shown);
}

/// Only looks. A Discord that is open while the tests run belongs to whoever runs them.
#[test]
fn leaves_other_discords_alone() {
    let open: Vec<_> = phoenixes().into_iter().filter(|(pid, _)| jisr_in(*pid).is_some()).collect();
    println!("{} open with a Jisr", open.len());
    assert_eq!(ours("", 0), Vec::<u32>::new());
}

/// Memory in bytes and processor time in milliseconds, of one process.
pub fn usage(pid: u32) -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::{GetProcessTimes, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: the handle is checked, and both write into what is given them, of the size they are told
    unsafe {
        let process = Open::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid))?;
        let mut memory: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        let mut times: [FILETIME; 4] = std::mem::zeroed();
        let [made, ended, kernel, user] = &mut times;
        if GetProcessMemoryInfo(process.0, &mut memory, size_of::<PROCESS_MEMORY_COUNTERS>() as u32) == 0 || GetProcessTimes(process.0, made, ended, kernel, user) == 0 {
            return None;
        }
        let ticks = |t: &FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64; // of 100 ns
        Some((memory.WorkingSetSize as u64, (ticks(kernel) + ticks(user)) / 10_000))
    }
}
