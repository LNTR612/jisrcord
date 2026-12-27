use super::Launch;
use crate::config::Paths;
use anyhow::{bail, Context, Result};
use std::ffi::OsStr;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::{Debug::WriteProcessMemory, ToolHelp::*};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{VirtualAllocEx, MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE};
use windows_sys::Win32::System::Threading::*;

pub const FILES: [&str; 3] = ["jisr.exe", "jisr.dll", "jisr-pages.dll"];
pub const PLATFORM: &str = "win";
pub const PHOENIX: &str = "Discord.exe";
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

/// Jisr has no window of its own, so what it prints goes to the terminal that started it, if any.
pub fn console() {
    // SAFETY: no arguments to get wrong; it fails without a terminal, which is fine
    unsafe { windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS) };
}

fn local() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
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

pub fn programs(paths: &Paths) -> Vec<PathBuf> {
    let mut all = vec![crate::phoenix::binary(paths)];
    all.extend(["DiscordPhoenix", "Discord", "DiscordPTB", "DiscordCanary"].iter().map(|name| chosen(&local().join(name))));
    all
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
    // A program or library in use can't be written over, but it can be moved aside
    let mut aside = to.as_os_str().to_owned();
    aside.push(".old");
    let _ = std::fs::remove_file(&aside);
    if to.exists() {
        std::fs::rename(to, &aside)?;
    }
    if let Err(err) = std::fs::rename(fresh, to) {
        let _ = std::fs::rename(&aside, to);
        return Err(err.into());
    }
    let _ = std::fs::remove_file(&aside);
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

/// jisr.dll holds a mutex of this name for as long as its Phoenix is open.
pub fn still_running(mark: &str) -> bool {
    // SAFETY: the name ends in zero and the handle is checked
    unsafe { Open::new(OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(format!("Local\\Jisr-{mark}")).as_ptr())).is_some() }
}

pub fn is_jisr(pid: u64) -> bool {
    program_of(pid as u32).is_some_and(|p| p.file_name().is_some_and(|name| name.eq_ignore_ascii_case(FILES[0])))
}

pub fn give_back_memory() {}

static TOASTS: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(Vec::new());

/// Notifications go away with the program that showed them, so they get their time first.
pub fn finish() {
    let toasts = std::mem::take(&mut *TOASTS.lock().unwrap());
    toasts.into_iter().for_each(|toast| drop(toast.join()));
}

/// A notification from the tray, for when Discord itself can't show it.
pub fn toast(title: &str, text: &str) {
    #[cfg(feature = "test-upstream")]
    if let Some(file) = std::env::var_os("JISR_TEST_TOASTS") {
        use std::io::Write;
        let file = std::fs::OpenOptions::new().append(true).create(true).open(file);
        return drop(file.and_then(|mut file| writeln!(file, "{title} {text}")));
    }
    eprintln!("{title}: {text}");
    let (title, text) = (wide(title), wide(text));
    let shown = std::thread::spawn(move || {
        use windows_sys::Win32::UI::{Shell::*, WindowsAndMessaging::*};
        // SAFETY: the window belongs to this thread, and both texts are cut to fit and end in zero
        unsafe {
            let window = CreateWindowExW(0, wide("STATIC").as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            let mut icon = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, uFlags: NIF_ICON | NIF_INFO, ..std::mem::zeroed() };
            icon.hIcon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1 as _);
            if icon.hIcon.is_null() {
                icon.hIcon = LoadIconW(std::ptr::null_mut(), IDI_INFORMATION);
            }
            for (to, from) in [(&mut icon.szInfoTitle[..], &title), (&mut icon.szInfo[..], &text)] {
                let len = from.len().min(to.len() - 1);
                to[..len].copy_from_slice(&from[..len]);
            }
            Shell_NotifyIconW(NIM_ADD, &icon);
            // The notification goes away with its icon
            std::thread::sleep(std::time::Duration::from_secs(12));
            Shell_NotifyIconW(NIM_DELETE, &icon);
            DestroyWindow(window);
        }
    });
    TOASTS.lock().unwrap().push(shown);
}
