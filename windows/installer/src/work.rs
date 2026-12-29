//! What the buttons do: finding Discord, and putting Jisr in its place or taking it away.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const REPO: &str = "LNTR612/jisrcord";
/// In the public repository the latest release is Linux's, and Windows has one of its own.
// A constant can't compare texts, and the names differ in length
const TAG: Option<&str> = if REPO.len() == "LNTR612/jisrcord".len() { Some("windows-beta") } else { None };
const FILES: [&str; 3] = ["jisr.exe", "jisr.dll", "jisr-pages.dll"];
const PLUGINS: &str = "plugins.json";
const NO_WINDOW: u32 = 0x0800_0000;
const ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Jisr";

fn folder(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).unwrap_or_default())
}

/// Where Jisr goes. The same folders as in Jisr's `src/os/windows.rs`.
pub fn home() -> PathBuf {
    folder("LOCALAPPDATA").join("Jisr")
}

pub fn settings() -> PathBuf {
    folder("APPDATA").join("Jisr")
}

/// Writes down what went wrong, where Jisr keeps its own crashes. Nothing in it says whose computer it is.
pub fn note(why: &str) {
    let (folder, user) = (home().join("crashes"), folder("USERPROFILE").display().to_string());
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |at| at.as_secs());
    let mut text = format!("The installer stopped\n\nWhen: {at} (seconds since 1970)\nInstaller: {}\nJisr there: {}\nWhy: {why}\n", env!("CARGO_PKG_VERSION"), installed().unwrap_or_else(|| "none".into()));
    while let Some(at) = text.to_ascii_lowercase().find(&user.to_ascii_lowercase()).filter(|_| user.len() > 3) {
        text.replace_range(at..at + user.len(), "~");
    }
    let _ = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(folder.join(format!("installer {at}.txt")), text));
}

fn bin() -> PathBuf {
    home().join("bin")
}

pub fn program() -> PathBuf {
    bin().join(FILES[0])
}

// ---- Discord ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Phoenix,
    Stable,
    Ptb,
    Canary,
    /// The one Jisr downloads for itself.
    Own,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Phoenix => "Phoenix",
            Self::Stable => "Stable",
            Self::Ptb => "Ptb",
            Self::Canary => "Canary",
            Self::Own => "Jisr's own Phoenix",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Install {
    pub kind: Kind,
    pub path: PathBuf,
}

/// Whether `dir` holds Phoenix itself. The classic Discord has no voice engine of this name beside it.
fn is_phoenix(dir: &Path) -> bool {
    dir.join("discord_media_core.dll").is_file()
        && ["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe", "DiscordDevelopment.exe"].iter().any(|name| dir.join(name).is_file())
}

/// Whether Jisr can start Phoenix from `path`: its program, its folder, or the folder of a Discord
/// that keeps every version in a folder of its own.
pub fn has_phoenix(path: &Path) -> bool {
    if path.is_file() {
        return path.parent().is_some_and(is_phoenix) && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    }
    let build = |entry: std::fs::DirEntry| entry.file_name().to_string_lossy().starts_with("phoenix-") && is_phoenix(&entry.path());
    is_phoenix(path) || is_phoenix(&path.join("app")) || std::fs::read_dir(path).is_ok_and(|all| all.flatten().any(build))
}

/// The Phoenix installs on this computer, best first.
pub fn installs() -> Vec<Install> {
    let local = folder("LOCALAPPDATA");
    let own = home().join("phoenix");
    let mut all: Vec<_> = [(Kind::Phoenix, "DiscordPhoenix"), (Kind::Stable, "Discord"), (Kind::Ptb, "DiscordPTB"), (Kind::Canary, "DiscordCanary")]
        .into_iter()
        .map(|(kind, name)| Install { kind, path: local.join(name) })
        .filter(|install| has_phoenix(&install.path))
        .collect();
    if own.join("current.txt").is_file() {
        all.push(Install { kind: Kind::Own, path: own });
    }
    all
}

/// The Phoenix chosen last time.
pub fn chosen() -> Option<PathBuf> {
    read_settings()["phoenix"].as_str().map(PathBuf::from)
}

fn read_settings() -> Value {
    std::fs::read(settings().join("config.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

fn choose(phoenix: Option<&Path>) -> Result<()> {
    let file = settings().join("config.json");
    let mut all = read_settings();
    if file.is_file() && all.as_object().is_none_or(|all| all.is_empty()) && std::fs::metadata(&file)?.len() > 2 {
        // Jisr itself keeps a damaged file under this name too
        std::fs::copy(&file, settings().join("config.broken.json"))?;
    }
    all["phoenix"] = json!(phoenix);
    std::fs::create_dir_all(settings())?;
    let fresh = file.with_extension("new");
    std::fs::write(&fresh, serde_json::to_vec_pretty(&all)?)?;
    Ok(std::fs::rename(fresh, file)?)
}

// ---- releases ----

/// Where a release comes from: beside the installer, for one that was unpacked or built here, or GitHub.
fn beside() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_owned();
    // The copy Windows' list of apps starts sits in Jisr's own folder, and that is no release
    (dir != bin() && dir.join("release.json").is_file()).then_some(dir)
}

fn address(name: &str) -> String {
    let at = TAG.map_or("latest/download".to_owned(), |tag| format!("download/{tag}"));
    format!("https://github.com/{REPO}/releases/{at}/{name}")
}

/// A file of the release, telling `progress` how much of it is here.
fn get(name: &str, mut progress: impl FnMut(f32)) -> Result<Vec<u8>> {
    if let Some(dir) = beside() {
        progress(1.0);
        return std::fs::read(dir.join(name)).with_context(|| format!("{name} is not beside the installer"));
    }
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(tls).https_only(true).timeout_connect(Some(std::time::Duration::from_secs(20))).build().into();
    let answer = agent.get(address(name)).header("user-agent", "jisr-installer").call();
    let mut answer = match answer {
        Err(ureq::Error::StatusCode(404)) => {
            let bytes = private(name)?;
            progress(1.0);
            return Ok(bytes);
        }
        other => other.context("GitHub could not be reached")?,
    };
    let total = answer.body().content_length().unwrap_or(0).max(1);
    let mut body = answer.body_mut().with_config().limit(256 << 20).reader();
    let (mut out, mut part) = (Vec::new(), vec![0; 64 << 10]);
    loop {
        let len = body.read(&mut part).context("the download stopped")?;
        if len == 0 {
            return Ok(out);
        }
        out.extend_from_slice(&part[..len]);
        progress((out.len() as f32 / total as f32).min(1.0));
    }
}

/// GitHub answers 404 to a stranger who asks a private repository, so then the user's own GitHub
/// program asks. It keeps its sign-in to itself. The same as in Jisr's `src/update.rs`.
fn private(name: &str) -> Result<Vec<u8>> {
    let mut last = None;
    for program in [PathBuf::from("gh"), folder("ProgramFiles").join("GitHub CLI").join("gh.exe")] {
        let mut command = Command::new(program);
        command.args(["release", "download"]).args(TAG).args(["--repo", REPO, "--pattern", name, "--output", "-"]).env("GH_PROMPT_DISABLED", "1");
        match command.creation_flags(NO_WINDOW).stdin(Stdio::null()).output() {
            Ok(out) if out.status.success() => return Ok(out.stdout),
            Ok(out) => last = Some(String::from_utf8_lossy(&out.stderr).trim().to_owned()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(err).context("GitHub CLI did not start"),
        }
    }
    match last {
        Some(said) => bail!("There is no release of Jisr you can see. GitHub CLI said: {said}"),
        None => bail!("Jisr's repository is private. If you have access, install GitHub CLI and run: gh auth login"),
    }
}

/// The libraries in a release that plugins run inside Discord.
fn natives(release: &Value) -> Vec<&str> {
    let plain = |name: &&str| name.strip_suffix(".dll").is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'));
    release["sha256"].as_object().into_iter().flat_map(|all| all.keys()).map(String::as_str).filter(plain).filter(|name| !FILES.contains(name)).collect()
}

fn release() -> Result<Value> {
    let release: Value = serde_json::from_slice(&get("release.json", |_| {})?).context("release.json is damaged")?;
    if !release["sha256"][FILES[0]].is_string() {
        bail!("the latest release of Jisr has no Windows version");
    }
    Ok(release)
}

/// The number of the program in it. `version` can be higher, for a Jisr that still goes by numbers.
fn number(release: &Value) -> Option<&str> {
    release["program"].as_str().or(release["version"].as_str())
}

pub fn latest() -> Result<String> {
    Ok(number(&release()?).context("release.json has no version")?.to_owned())
}

/// The version that is installed, from Jisr itself.
pub fn installed() -> Option<String> {
    let out = Command::new(program()).arg("version").creation_flags(NO_WINDOW).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    Some(text.trim().strip_prefix("jisr ")?.to_owned())
}

fn check(release: &Value, name: &str, bytes: &[u8]) -> Result<()> {
    let want = release["sha256"][name].as_str().with_context(|| format!("{name} is not in the release"))?;
    let got: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    if !got.eq_ignore_ascii_case(want) {
        bail!("{name} does not match its checksum, so nothing was changed. Try again");
    }
    Ok(())
}

// ---- install ----

/// The names a file in use may have been moved to.
fn asides(to: &Path) -> Vec<PathBuf> {
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    (0..20).map(|n| to.with_file_name(if n == 0 { format!("{name}.old") } else { format!("{name}.old{n}") })).collect()
}

/// Puts a file in its place. One in use can't be written over, but it can be moved aside.
fn put(to: &Path, bytes: &[u8]) -> Result<()> {
    let fresh = to.with_file_name(format!("{}.new", to.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::write(&fresh, bytes).with_context(|| fresh.display().to_string())?;
    let old = asides(to);
    old.iter().for_each(|old| drop(std::fs::remove_file(old)));
    let old = old.iter().find(|old| !old.exists()).context("Jisr is open. Quit Discord from its tray icon, then try again")?;
    if to.exists() {
        std::fs::rename(to, old).with_context(|| to.display().to_string())?;
    }
    if let Err(err) = std::fs::rename(&fresh, to) {
        let _ = std::fs::rename(old, to);
        return Err(err).with_context(|| to.display().to_string());
    }
    let _ = std::fs::remove_file(old);
    Ok(())
}

/// `phoenix` is the Discord to use, or nothing to have Jisr download one from Discord.
pub fn install(phoenix: Option<&Path>, tell: &dyn Fn(String, f32)) -> Result<String> {
    if let Some(path) = phoenix {
        if path != home().join("phoenix") && !has_phoenix(path) {
            bail!("There is no Discord Phoenix in {}", path.display());
        }
    }
    let own = phoenix.is_none_or(|path| path == home().join("phoenix"));
    // The program is a small part of the way when Phoenix, about 340 MB, comes after it
    let share = if phoenix.is_none() { 0.25 } else { 1.0 };
    tell("Looking for the latest version".into(), 0.0);
    let release = release()?;
    let names: Vec<&str> = FILES.into_iter().chain([PLUGINS]).chain(natives(&release)).collect();
    let mut files = Vec::new();
    for (at, name) in names.iter().enumerate() {
        let bytes = get(name, |part| tell(format!("Downloading {name}"), (at as f32 + part) / names.len() as f32 * 0.9 * share))?;
        check(&release, name, &bytes)?;
        files.push(bytes);
    }

    tell("Installing".into(), 0.9 * share);
    std::fs::create_dir_all(bin()).with_context(|| bin().display().to_string())?;
    for (name, bytes) in FILES.iter().zip(&files) {
        put(&bin().join(name), bytes)?;
    }
    std::fs::create_dir_all(home().join("native"))?;
    for (name, bytes) in names.iter().zip(&files).skip(FILES.len() + 1) {
        put(&home().join("native").join(name), bytes)?;
    }
    let pack = home().join(PLUGINS);
    std::fs::write(&pack, &files[FILES.len()])?;
    let unpacked = run(&["unpack", &pack.to_string_lossy()], |_| {});
    let _ = std::fs::remove_file(&pack);
    unpacked.context("The plugins could not be unpacked")?;
    // What Jisr's own update compares with, so it does not download the same again
    put(&bin().join("release.json"), release.to_string().as_bytes())?;
    std::fs::write(home().join("plugins.sha256"), release["sha256"][PLUGINS].as_str().unwrap_or_default())?;
    choose(phoenix.filter(|_| !own))?;

    let me = std::env::current_exe()?;
    let copy = bin().join("jisr-installer.exe");
    if me != copy {
        put(&copy, &std::fs::read(&me)?)?;
    }
    let version = number(&release).unwrap_or_default();
    shortcuts()?;
    list(version, &copy)?;

    if phoenix.is_none() {
        tell("Downloading Discord Phoenix from Discord".into(), share);
        run(&["phoenix"], |line| {
            if let Some(percent) = line.trim().strip_suffix('%').and_then(|n| n.parse::<f32>().ok()) {
                tell(format!("Downloading Discord Phoenix from Discord, {percent}%"), share + percent / 100.0 * (0.97 - share));
            } else if line.starts_with("Unpacking") {
                tell("Unpacking Discord Phoenix".into(), 0.97);
            }
        })
        .context("Jisr is installed, but Discord Phoenix could not be downloaded")?;
    }
    Ok(format!("Jisr {version} is installed. Quit Discord from its tray icon, then start Jisr."))
}

/// Runs the installed Jisr to its end, handing on each line it prints.
fn run(args: &[&str], mut line: impl FnMut(&str)) -> Result<()> {
    let mut child = Command::new(program()).args(args).creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("Jisr did not start")?;
    let errors = child.stderr.take().context("no output")?;
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = BufReader::new(errors).read_to_string(&mut text);
        text
    });
    for text in BufReader::new(child.stdout.take().context("no output")?).lines() {
        line(&text?);
    }
    let status = child.wait()?;
    let errors = errors.join().unwrap_or_default();
    if !status.success() {
        bail!("{}", errors.trim().trim_start_matches("Error: "));
    }
    Ok(())
}

pub fn launch() -> Result<()> {
    Command::new(program()).current_dir(bin()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().context("Jisr did not start")?;
    Ok(())
}

// ---- uninstall ----

/// Removes the program and the Phoenix it downloaded. Plugins and settings stay.
pub fn uninstall(tell: &dyn Fn(String, f32)) -> Result<String> {
    tell("Removing Jisr".into(), 0.1);
    // A library that Discord has loaded, or a running program, can't be deleted. Find out before
    // anything is gone
    for name in FILES {
        let (file, trial) = (bin().join(name), bin().join(format!("{name}.gone")));
        if !file.exists() {
            continue;
        }
        let free = std::fs::OpenOptions::new().write(true).open(&file);
        if free.is_err() {
            bail!("Jisr is open. Quit Discord from its tray icon, then try again");
        }
        drop(free);
        let _ = std::fs::remove_file(trial);
    }
    for name in FILES {
        for file in [bin().join(name)].into_iter().chain(asides(&bin().join(name))) {
            if file.exists() {
                std::fs::remove_file(&file).with_context(|| file.display().to_string())?;
            }
        }
    }
    tell("Removing Discord Phoenix that Jisr downloaded".into(), 0.4);
    for dir in ["phoenix", "pages", "run", "native"] {
        let dir = home().join(dir);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).with_context(|| dir.display().to_string())?;
        }
    }
    for link in links()? {
        let _ = std::fs::remove_file(link);
    }
    let _ = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).delete_subkey_all(ENTRY);
    let _ = std::fs::remove_file(bin().join("release.json"));
    let _ = std::fs::remove_file(home().join("plugins.sha256"));
    // The copy of this installer can't delete itself while it runs. It is small, and the next install replaces it
    let _ = std::fs::remove_file(bin().join("jisr-installer.exe"));
    let _ = std::fs::remove_dir(bin());
    Ok(format!("Jisr is removed. Your plugins and settings are still in {}", settings().display()))
}

// ---- Windows ----

fn links() -> Result<[PathBuf; 2]> {
    Ok([known(&windows::Win32::UI::Shell::FOLDERID_Programs)?.join("Jisr.lnk"), known(&windows::Win32::UI::Shell::FOLDERID_Desktop)?.join("Jisr.lnk")])
}

/// One of the user's own folders. The desktop is often in OneDrive, so it is not where one would guess.
fn known(id: &windows::core::GUID) -> Result<PathBuf> {
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT}};
    // SAFETY: the text Windows gives ends in zero, and is freed once after it was copied
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let path = PathBuf::from(text.to_string()?);
        CoTaskMemFree(Some(text.0 as _));
        Ok(path)
    }
}

/// Jisr in the Start menu and on the desktop.
fn shortcuts() -> Result<()> {
    if std::env::var_os("JISR_NO_SHORTCUTS").is_some() {
        return Ok(()); // for the tests
    }
    use windows::core::{Interface, HSTRING};
    use windows::Win32::{System::Com::*, UI::Shell::{IShellLinkW, ShellLink}};
    // SAFETY: plain COM on this thread, and every text outlives its call
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(program().as_path()))?;
        link.SetWorkingDirectory(&HSTRING::from(bin().as_path()))?;
        link.SetDescription(&HSTRING::from("Discord Phoenix with plugins"))?;
        link.SetIconLocation(&HSTRING::from(program().as_path()), 0)?;
        let file: IPersistFile = link.cast()?;
        for to in links()? {
            file.Save(&HSTRING::from(to.as_path()), true).with_context(|| to.display().to_string())?;
        }
    }
    Ok(())
}

/// Jisr in Windows' own list of apps, whose Uninstall opens this installer.
fn list(version: &str, installer: &Path) -> Result<()> {
    if std::env::var_os("JISR_NO_SHORTCUTS").is_some() {
        return Ok(());
    }
    let (key, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(ENTRY)?;
    key.set_value("DisplayName", &"Jisr")?;
    key.set_value("DisplayVersion", &version)?;
    key.set_value("Publisher", &"LNTR612, 9at00")?;
    key.set_value("DisplayIcon", &program().as_os_str())?;
    key.set_value("InstallLocation", &home().as_os_str())?;
    key.set_value("URLInfoAbout", &format!("https://github.com/{REPO}"))?;
    key.set_value("UninstallString", &format!("\"{}\"", installer.display()))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    Ok(())
}
