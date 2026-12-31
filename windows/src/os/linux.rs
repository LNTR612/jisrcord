use super::Launch;
use crate::config::Paths;
use anyhow::{Context, Result};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};

/// Jisr, the library that goes into Phoenix, and the settings pages, as a release names them.
pub const FILES: [&str; 3] = ["jisr", "libjisr.so", "libjisr-pages.so"];
/// The program of the other system, which a release can hold too.
pub const OTHER: &str = "jisr.exe";
/// Phoenix in Discord's update addresses, and its program inside the package.
pub const PLATFORM: &str = "linux";
pub const PHOENIX: &str = "bin/discord-phoenix";
/// Changes inside Phoenix made by Equicord-2's code, for the plugins that need it.
pub const LOOKS: &str = "libjisr-looks.so";
/// Everything of Jisr's own that an update replaces.
pub const PARTS: &[&str] = &["jisr", "libjisr.so", "libjisr-pages.so", LOOKS];
/// How the libraries that plugins run inside Phoenix end.
pub const LIBRARY_END: &str = ".so";
pub const NO_LIBRARY: &str = "libjisr.so is missing, so the microphone stays mono";
pub const AROUND: &str = "Discord يتصل بدون Jisr، فالبلوقنات طافية. أرسل لنا اسم سطح المكتب عندك.";

/// One heap for all threads: with one each, what signing in used stays spread over all of them.
pub fn one_heap() {
    // SAFETY: called before any other thread exists
    unsafe { libc::mallopt(libc::M_ARENA_MAX, 1) };
}

/// The account in front of Discord's switcher. Where Linux keeps that was not looked up.
pub fn front_account() -> Option<String> {
    None
}

/// The file of a plugin's library. Plugins name it as it is on Linux.
pub fn library(name: &str) -> String {
    name.to_owned()
}

/// Phoenix's own log.
pub fn log_file() -> PathBuf {
    base("XDG_STATE_HOME", ".local/state").join("discord-phoenix/logs/discord-desktop.log")
}

pub fn downloads() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Downloads")
}

/// Reads a text aloud, `rate` from -100 to 100.
pub fn speak(text: &str, rate: &str) -> Result<()> {
    quietly(std::process::Command::new("spd-say").args(["-r", rate, "--", text]), || {}).context("spd-say is not installed")
}

/// Plays a sound file, and removes it afterwards.
pub fn play(file: PathBuf, volume: f64) -> Result<()> {
    quietly(std::process::Command::new("pw-play").arg(format!("--volume={volume}")).arg(&file.clone()), move || drop(std::fs::remove_file(file)))
}

fn quietly(command: &mut std::process::Command, after: impl FnOnce() + Send + 'static) -> Result<()> {
    use std::process::Stdio;
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
        after();
    });
    Ok(())
}

/// For messages printed in a terminal.
pub fn console() {}

fn base(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback))
}

/// The folders for settings, for data, and for this session.
pub fn folders() -> [PathBuf; 3] {
    let data = base("XDG_DATA_HOME", ".local/share").join("jisr");
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| data.clone()).join("jisr");
    [base("XDG_CONFIG_HOME", ".config").join("jisr"), data, runtime]
}

/// Keeps a folder from other users of this machine.
pub fn only_mine(dir: &Path) -> Result<()> {
    Ok(std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?)
}

pub fn create_mine(path: &Path) -> Result<std::fs::File> {
    Ok(std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?)
}

pub fn random(into: &mut [u8]) -> Result<()> {
    Ok(std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom")?, into)?)
}

/// The system's certificates plus Jisr's, for `SSL_CERT_FILE`.
pub fn trust(pem: &str, _der: &[u8]) -> Result<Vec<u8>> {
    let mut out = [
        "/etc/ssl/certs/ca-certificates.crt",
        "/etc/pki/tls/certs/ca-bundle.crt",
        "/etc/ssl/ca-bundle.pem",
        "/etc/ssl/cert.pem",
    ]
    .iter()
    .find_map(|path| std::fs::read(path).ok())
    .context("no system certificate bundle found")?;
    out.push(b'\n');
    out.extend_from_slice(pem.as_bytes());
    Ok(out)
}

pub fn no_window(_command: &mut tokio::process::Command) {}

/// Where Phoenix may be, best first.
/// Whoever installed a Phoenix here updates it.
pub fn alone(_program: &Path) -> bool {
    false
}

/// Its folder has the version in its name.
pub fn version(program: &Path) -> Option<String> {
    program.canonicalize().ok()?.ancestors().find_map(|dir| dir.file_name()?.to_str().filter(|name| name.starts_with(|c: char| c.is_ascii_digit())).map(str::to_owned))
}

pub fn programs(paths: &Paths) -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    vec![
        crate::phoenix::binary(paths),
        home.join(".local/opt/discord-phoenix/bin/discord-phoenix"),
        "/usr/lib/discord-phoenix/bin/discord-phoenix".into(),
        "/opt/discord-phoenix/bin/discord-phoenix".into(),
        "/usr/bin/discord-phoenix".into(),
    ]
}

/// The program at the place the user chose.
pub fn chosen(path: &Path) -> PathBuf {
    path.to_owned()
}

/// The folder of the Phoenix that `jisr phoenix` made current.
pub fn current(root: &Path) -> PathBuf {
    root.join("current")
}

pub fn make_current(root: &Path, version: &str) -> Result<()> {
    let link = root.join("current.new");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(version, &link)?;
    Ok(std::fs::rename(link, current(root))?)
}

/// Puts a downloaded part of Jisr in its place, also while the one before runs.
pub fn replace(fresh: &Path, to: &Path) -> Result<()> {
    std::fs::set_permissions(fresh, std::fs::Permissions::from_mode(0o755))?;
    Ok(std::fs::rename(fresh, to)?)
}

const CHANGED: &[&str] = &[
    "HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy", "NO_PROXY", "no_proxy",
    "SSL_CERT_FILE", "SSL_CERT_DIR", "LD_PRELOAD",
    "XDG_CURRENT_DESKTOP", "DESKTOP_SESSION", "GNOME_DESKTOP_SESSION_ID", "KDE_FULL_SESSION", "KDE_SESSION_VERSION",
];

pub fn start(launch: Launch) -> Result<tokio::process::Child> {
    let mut command = tokio::process::Command::new(&launch.program);
    // Phoenix alone sees these. libjisr.so gives every program it opens the values from before
    command.args(launch.args).env("JISR_RUN", launch.mark).envs(launch.env);
    for name in CHANGED {
        if let Some(before) = std::env::var_os(name) {
            command.env(format!("JISR_KEEP_{name}"), before);
        }
        command.env_remove(name);
    }
    let proxy = format!("http://{}", launch.gateway);
    let preload = launch.libraries.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join(":");
    command.env("HTTPS_PROXY", &proxy).env("https_proxy", &proxy).env("SSL_CERT_FILE", &launch.trust).env("LD_PRELOAD", preload);
    // On GNOME and KDE, Phoenix goes by the desktop's own proxy settings and ignores the environment
    command.env("XDG_CURRENT_DESKTOP", "Jisr");
    command.spawn().with_context(|| launch.program.display().to_string())
}

/// Comes back when the system asks Jisr to stop.
pub async fn told_to_stop() {
    let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) else { return std::future::pending().await };
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

pub fn crashed(status: std::process::ExitStatus) -> bool {
    // Told to quit is not a crash
    let quit = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGKILL];
    status.signal().is_some_and(|s| !quit.contains(&s)) || status.code().is_some_and(|c| c > 128 && !quit.contains(&(c - 128)))
}

/// Every running Phoenix, with whether it belongs to this run.
fn running(mark: &str) -> impl Iterator<Item = (u32, bool)> {
    let want = format!("JISR_RUN={mark}");
    std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(move |entry| {
        let name = std::fs::read_to_string(entry.path().join("comm")).ok()?;
        let env = std::fs::read(entry.path().join("environ")).ok()?;
        let pid = entry.file_name().to_str()?.parse().ok()?;
        name.starts_with("discord-phoeni").then(|| (pid, env.split(|b| *b == 0).any(|v| v == want.as_bytes())))
    })
}

/// Whether a Phoenix that this run did not start is open.
pub fn others(mark: &str, _child: Option<u32>) -> bool {
    running(mark).any(|(_, ours)| !ours)
}

pub fn still_running(mark: &str) -> bool {
    running(mark).any(|(_, ours)| ours)
}

/// The Phoenix this run started, and what Phoenix started itself again as.
pub fn ours(mark: &str, _child: u32) -> Vec<u32> {
    running(mark).filter(|(_, ours)| *ours).map(|(pid, _)| pid).collect()
}

/// Discords open in this session. No Jisr runs when this is asked, so none of them has one. Phoenix runs once: a second one only shows the first and ends.
pub fn in_the_way() -> Vec<u32> {
    let here = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default();
    let read = |pid: u32| std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    running("")
        .map(|(pid, _)| (pid, read(pid)))
        .filter(|(_, env)| env.split(|b| *b == 0).any(|v| v.strip_prefix(b"XDG_RUNTIME_DIR=") == Some(here.as_encoded_bytes())))
        .map(|(pid, _)| pid)
        .collect()
}

/// Closes programs. `hard` is for those that did not listen.
pub fn close(all: Vec<u32>, hard: bool) {
    for pid in all {
        // SAFETY: a signal to Discord, which the user wants closed
        unsafe { libc::kill(pid as i32, if hard { libc::SIGKILL } else { libc::SIGTERM }) };
    }
}

/// Asks the user something with a yes and a no.
pub async fn ask(text: &str) -> bool {
    let window = tokio::process::Command::new("zenity")
        .args(["--question", "--title=Jisr", "--no-markup", "--ok-label=افتح Jisr", "--cancel-label=لا", "--width=380"])
        .arg(format!("--text={text}"))
        .stderr(std::process::Stdio::null())
        .status()
        .await;
    match window {
        Ok(status) => status.success(),
        // Without zenity, a notification with buttons
        Err(_) => tokio::process::Command::new("notify-send")
            .args(["--app-name=Jisr", "--urgency=critical", "--wait", "--action=yes=افتح Jisr", "--action=no=لا", "Jisr", text])
            .output()
            .await
            .is_ok_and(|said| said.stdout.starts_with(b"yes")),
    }
}

/// Becomes a new Jisr.
pub fn again(program: &Path, args: impl Iterator<Item = String>) {
    use std::os::unix::process::CommandExt;
    let err = std::process::Command::new(program).args(args).exec();
    eprintln!("jisr: could not start again: {err}");
}

pub fn is_jisr(pid: u64) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|name| name.trim() == "jisr")
}

pub fn give_back_memory() {
    // SAFETY: malloc_trim only hands unused memory back
    unsafe { libc::malloc_trim(0) };
}

/// Waits for what is still on its way before Jisr closes.
pub fn finish() {}

/// The app menu's icon is enough here.
pub static PLUGINS_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn tray(_picked: impl Fn(super::Tray) + Send + Sync + 'static) {}

pub fn toast(title: &str, text: &str) {
    let child = std::process::Command::new("notify-send")
        .args(["--app-name=Jisr", "--", title, text])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    match child {
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(_) => eprintln!("{title}: {text}"),
    }
}

/// Memory in bytes and processor time in milliseconds, of one process.
pub fn usage(pid: u32) -> Option<(u64, u64)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let part: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    // SAFETY: these only answer with numbers
    let (tick, page) = unsafe { (libc::sysconf(libc::_SC_CLK_TCK) as u64, libc::sysconf(libc::_SC_PAGESIZE) as u64) };
    let time = part.get(11)?.parse::<u64>().ok()? + part.get(12)?.parse::<u64>().ok()?;
    Some((part.get(21)?.parse::<u64>().ok()? * page, time * 1000 / tick.max(1)))
}

pub fn show(folder: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(folder).spawn();
}

pub fn system() -> String {
    let name = std::fs::read_to_string("/etc/os-release").ok().and_then(|all| all.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|n| n.trim_matches('"').to_owned())));
    name.unwrap_or_else(|| "Linux".into())
}

pub fn booted() -> Option<std::time::SystemTime> {
    let up: f64 = std::fs::read_to_string("/proc/uptime").ok()?.split(' ').next()?.parse().ok()?;
    std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs_f64(up))
}

/// The system's own journal has it.
pub fn watch_faults(_file: &Path) {}
