use super::Launch;
use crate::config::Paths;
use anyhow::{Context, Result};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};

/// Jisr, the library that goes into Phoenix, and the settings pages, as a release names them.
pub const FILES: [&str; 3] = ["jisr", "libjisr.so", "libjisr-pages.so"];
/// Phoenix in Discord's update addresses, and its program inside the package.
pub const PLATFORM: &str = "linux";
pub const PHOENIX: &str = "bin/discord-phoenix";
pub const NO_LIBRARY: &str = "libjisr.so is missing, so the microphone stays mono";
pub const AROUND: &str = "Discord يتصل بدون Jisr، فالبلوقنات طافية. أرسل لنا اسم سطح المكتب عندك.";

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

/// Where Phoenix may be, best first.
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
fn running(mark: &str) -> impl Iterator<Item = bool> {
    let want = format!("JISR_RUN={mark}");
    std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(move |entry| {
        let name = std::fs::read_to_string(entry.path().join("comm")).ok()?;
        let env = std::fs::read(entry.path().join("environ")).ok()?;
        name.starts_with("discord-phoeni").then(|| env.split(|b| *b == 0).any(|v| v == want.as_bytes()))
    })
}

/// Whether a Phoenix that this run did not start is open.
pub fn others(mark: &str, _child: Option<u32>) -> bool {
    running(mark).any(|ours| !ours)
}

pub fn still_running(mark: &str) -> bool {
    running(mark).any(|ours| ours)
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
