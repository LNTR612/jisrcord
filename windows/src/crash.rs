//! What is left behind when something goes down: one text file for each time, in `crashes` in Jisr's data folder.
//! Jisr's own errors, a Jisr that ended without a word, and a Discord that crashed. The files stay on this computer.
//! Tokens, ids, e-mail addresses, invites and the user's folder are taken out, so a file can be handed on.
use crate::plugins::Host;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, Weak};
use std::time::Duration;

/// Files kept, the newest ones.
const KEPT: usize = 20;
/// Errors written down in one run. One that comes back all the time says nothing new.
const MOST: u32 = 5;
const LOG: u64 = 512 << 10;
pub const WHERE: &str = "انحفظ السجل: أيقونة Jisr جنب الساعة، ثم Crash Logs.";

static HOST: OnceLock<Weak<Host>> = OnceLock::new();
static FOLDER: OnceLock<PathBuf> = OnceLock::new();
static SEEN: AtomicU32 = AtomicU32::new(0);
static LOGGING: Mutex<()> = Mutex::new(());

pub fn folder(data: &Path) -> PathBuf {
    data.join("crashes")
}

/// `text` without what says who somebody is, or signs them in.
pub fn plain(text: &str, tokens: &[String]) -> String {
    if crate::secrets::holds_token(text, tokens) {
        return "(hidden by Jisr: it had an account's token)".into();
    }
    let mut text = text.to_owned();
    for home in ["USERPROFILE", "HOME"].iter().filter_map(|name| std::env::var(name).ok()).filter(|home| home.len() > 3) {
        for home in [home.replace('\\', "\\\\"), home.replace('\\', "/"), home] {
            // Windows does not mind capitals. Lengths only stay the same in ASCII
            while let Some(at) = text.to_ascii_lowercase().find(&home.to_ascii_lowercase()) {
                text.replace_range(at..at + home.len(), "~");
            }
        }
    }
    let mut out = String::with_capacity(text.len());
    for word in text.split_inclusive(|c: char| c.is_whitespace() || "\"'<>()[]{},;=|".contains(c)) {
        let end = word.trim_end_matches(|c: char| c.is_whitespace() || "\"'<>()[]{},;=|".contains(c));
        if end.split_once('@').is_some_and(|(name, site)| !name.is_empty() && site.contains('.')) {
            out.push_str(":email");
        } else if let Some(at) = ["discord.gg/", "/invite/", "/invites/"].iter().find_map(|mark| end.find(mark).map(|at| at + mark.len())) {
            out.push_str(&end[..at]);
            out.push_str(":x");
        } else {
            let mut digits = String::new();
            for c in end.chars().chain(['\0']) {
                if c.is_ascii_digit() {
                    digits.push(c);
                    continue;
                }
                out.push_str(if digits.len() >= 15 { ":id" } else { &digits });
                digits.clear();
                if c != '\0' {
                    out.push(c);
                }
            }
        }
        out.push_str(&word[end.len()..]);
    }
    out
}

/// The end of a file, by whole lines.
fn last_lines(file: &Path, most: usize) -> String {
    let all = std::fs::read(file).unwrap_or_default();
    let all = String::from_utf8_lossy(&all[all.len().saturating_sub(64 << 10)..]).into_owned();
    let lines: Vec<&str> = all.lines().collect();
    lines[lines.len().saturating_sub(most)..].join("\n")
}

/// Begins a file and answers where it is. The oldest go when there are too many.
fn begin(folder: &Path, kind: &str, text: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let mut all: Vec<_> = std::fs::read_dir(folder)?.flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "txt")).collect();
    all.sort_by_key(|file| std::fs::metadata(file).and_then(|all| all.modified()).ok());
    for old in &all[..(all.len() + 1).saturating_sub(KEPT)] {
        let _ = std::fs::remove_file(old);
    }
    let at = crate::gateway::timestamp()[..19].replace(':', "-");
    let file = (1..).map(|n| folder.join(if n == 1 { format!("{at} {kind}.txt") } else { format!("{at} {kind} {n}.txt") })).find(|file| !file.exists()).unwrap_or_default();
    std::fs::write(&file, text)?;
    Ok(file)
}

fn head(what: &str) -> String {
    let ours = std::env::current_exe().ok().and_then(|exe| std::fs::read(exe.with_file_name("release.json")).ok()).and_then(|list| serde_json::from_slice::<Value>(&list).ok());
    let built = ours.and_then(|list| list["built"].as_u64()).map_or("built here".to_owned(), |at| format!("built {at}"));
    format!("{what}\n\nWhen: {} UTC\nJisr: {} ({built})\nSystem: {}\n", &crate::gateway::timestamp()[..19], env!("CARGO_PKG_VERSION"), crate::os::system())
}

/// What else helps to understand it. It takes locks, so never from the thread that failed.
fn details(host: &Host) -> String {
    let tokens = host.hub.tokens();
    let on: Vec<String> = host.installed().values().filter(|m| host.is_on(m)).map(|m| format!("{} {}{}", m.id, m.version, if m.user { " (added by the user)" } else { "" })).collect();
    let mut out = format!("Signed in: {}\n\n## Plugins that are on ({})\n{}\n", host.hub.connected(), on.len(), on.join(", "));
    let log: Vec<String> = host.whole_log().iter().rev().take(80).rev().map(|l| format!("[{}] {}: {}", l["plugin"].as_str().unwrap_or("?"), l["level"].as_str().unwrap_or("?"), l["text"].as_str().unwrap_or_default().chars().take(400).collect::<String>())).collect();
    out += &format!("\n## Jisr's log\n{}\n", log.join("\n"));
    out += &format!("\n## Last sent to Discord\n{}\n", last_lines(&host.paths.data.join("sent.log"), 30));
    let problems: Vec<String> = crate::listen::Tail::default()
        .read(1 << 20)
        .iter()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|entry| entry["level"] == "WARN" || entry["level"] == "ERROR")
        .map(|entry| format!("{} {} {}: {}", entry["timestamp"].as_str().unwrap_or_default(), entry["level"].as_str().unwrap_or_default(), entry["target"].as_str().unwrap_or_default(), entry["message"].as_str().unwrap_or_default().chars().take(300).collect::<String>()))
        .collect();
    out += &format!("\n## Discord's own warnings\n{}\n", problems[problems.len().saturating_sub(40)..].join("\n"));
    out.lines().map(|line| plain(line, &tokens) + "\n").collect()
}

fn add(file: &Path, text: &str) {
    let _ = std::fs::OpenOptions::new().append(true).open(file).and_then(|mut file| file.write_all(text.as_bytes()));
}

/// From here on every error that nothing in Jisr expects is written down.
pub fn watch(data: &Path) {
    let _ = FOLDER.set(folder(data));
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let seen = SEEN.fetch_add(1, Ordering::Relaxed);
        let Some(folder) = FOLDER.get().filter(|_| seen < MOST) else { return };
        let said = info.payload().downcast_ref::<&str>().map(|s| (*s).to_owned()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let at = info.location().map(ToString::to_string).unwrap_or_default();
        let text = head("Jisr ran into an error of its own") + &plain(&format!("Where: {at}, in {}\nWhat: {said}", std::thread::current().name().unwrap_or("a thread without a name")), &[]) + "\n";
        let Ok(file) = begin(folder, "jisr", &text) else { return };
        // This thread may hold a lock that the rest needs. If so the rest is left out
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Some(host) = HOST.get().and_then(Weak::upgrade) {
                add(&file, &details(&host));
            }
            let _ = done.send(());
        });
        let _ = wait.recv_timeout(Duration::from_secs(3));
        if seen == 0 {
            crate::os::toast("Jisr", &format!("صار خطأ داخل Jisr. {WHERE}"));
        }
    }));
}

pub fn know(host: &std::sync::Arc<Host>) {
    let _ = HOST.set(std::sync::Arc::downgrade(host));
}

/// Jisr could not start or go on, and knows why.
pub fn ended(err: &anyhow::Error) {
    if let Some(folder) = FOLDER.get() {
        let tokens = HOST.get().and_then(Weak::upgrade).map(|host| host.hub.tokens()).unwrap_or_default();
        if let Ok(file) = begin(folder, "jisr", &(head("Jisr had to stop") + &plain(&format!("Why: {err:#}"), &tokens) + "\n")) {
            if let Some(host) = HOST.get().and_then(Weak::upgrade) {
                add(&file, &details(&host));
            }
        }
    }
}

/// Discord went down. `inside` is what Jisr had in it.
pub fn discord(host: &Host, code: i32, ran: Duration, before: u64, inside: &str) {
    let places = std::fs::read(host.paths.data.join("crash.txt")).unwrap_or_default();
    // Begun anew when it was too big
    let from = usize::try_from(before).unwrap_or(0);
    let places = String::from_utf8_lossy(&places[if from <= places.len() { from } else { 0 }..]).into_owned();
    let lines: Vec<&str> = places.lines().collect();
    let text = format!("Code: {:08x}\nRan for: {} s\nJisr had in it: {inside}\n\n## Where (size of the file + place in it, the last line counts)\n{}\n\n", code as u32, ran.as_secs(), if lines.is_empty() { "not known".to_owned() } else { lines[lines.len().saturating_sub(5)..].join("\n") });
    if let Err(err) = begin(&folder(&host.paths.data), "discord", &(head("Discord crashed") + &text + &details(host))) {
        host.log("jisr", "warn", &format!("the crash could not be written down: {err}"));
    }
}

pub fn places(data: &Path) -> u64 {
    std::fs::metadata(data.join("crash.txt")).map_or(0, |all| all.len())
}

/// A line of Jisr's log, for after a run that ended without a word.
pub fn line(data: &Path, tokens: &[String], plugin: &str, level: &str, text: &str) {
    let _one = LOGGING.lock().unwrap_or_else(|e| e.into_inner());
    let file = data.join("jisr.log");
    if std::fs::metadata(&file).is_ok_and(|all| all.len() > LOG) {
        let _ = std::fs::rename(&file, data.join("jisr.old.log"));
    }
    let text = plain(&text.chars().take(1000).collect::<String>().replace(['\r', '\n'], " "), tokens);
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut file| writeln!(file, "{} [{plugin}] {level}: {text}", &crate::gateway::timestamp()[..19]));
}

/// Says that this run is alive, until it is dropped. Finding one of a run that is gone means it never got to end.
pub struct Alive(PathBuf);

impl Alive {
    pub fn begin(data: &Path, runtime: &Path) -> Self {
        let (file, fault) = (runtime.join("alive"), data.join("fault.txt"));
        let pid = std::fs::read_to_string(&file).ok().and_then(|pid| pid.trim().parse::<u32>().ok());
        let last = std::fs::metadata(&file).and_then(|all| all.modified()).ok();
        let gone = pid.is_some_and(|pid| pid != std::process::id() && !crate::os::is_jisr(pid.into()));
        let fell = std::fs::read_to_string(&fault).ok().filter(|text| !text.is_empty());
        // Turning the computer off ends everything without a word, and is no crash
        let off = last.zip(crate::os::booted()).is_some_and(|(last, booted)| booted > last);
        if gone && (fell.is_some() || !off) {
            let why = fell.as_deref().map_or("Not known. It was ended from outside, such as in Task Manager or by signing out of Windows, or fell without a trace.".to_owned(), |at| format!("It fell at (code, size of the program + place in it): {}", at.trim()));
            let text = head("Jisr ended without a word the last time") + &format!("Why: {why}\n\n## The end of its log\n{}\n\n## Last sent to Discord\n{}\n", last_lines(&data.join("jisr.log"), 60), last_lines(&data.join("sent.log"), 30));
            if begin(&folder(data), "jisr", &text).is_ok() && fell.is_some() {
                crate::os::toast("Jisr", &format!("Jisr طاح المرة اللي فاتت. {WHERE}"));
            }
        }
        let _ = std::fs::remove_file(&fault);
        crate::os::watch_faults(&fault);
        let _ = std::fs::write(&file, std::process::id().to_string());
        let beat = file.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                // Another run may have taken it over
                if std::fs::read_to_string(&beat).is_ok_and(|pid| pid == std::process::id().to_string()) {
                    let _ = std::fs::write(&beat, std::process::id().to_string());
                }
            }
        });
        Self(file)
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        // A virus scanner can hold it for a moment, and a mark left behind would be taken for a crash
        for _ in 0..40 {
            match std::fs::read_to_string(&self.0) {
                Ok(pid) if pid != std::process::id().to_string() => return,
                Err(why) if why.kind() == std::io::ErrorKind::NotFound => return,
                // Emptied too, as something that reads it can keep Windows from deleting it
                Ok(_) if std::fs::write(&self.0, "").is_ok() => return drop(std::fs::remove_file(&self.0)),
                _ => std::thread::sleep(Duration::from_millis(25)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_nothing_of_anybody() {
        let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap();
        let text = format!("at {home}\\x and {}/y, user=123456789012345678 (me@example.com) https://discord.gg/AbC, 12 s", home.replace('\\', "/").to_uppercase());
        assert_eq!(plain(&text, &[]), "at ~\\x and ~/y, user=:id (:email) https://discord.gg/:x, 12 s");
        assert_eq!(plain("so mfa.abcdefgh", &["mfa.abcdefgh".into()]), "(hidden by Jisr: it had an account's token)");
        assert_eq!(plain("سلام  a", &[]), "سلام  a");
    }

    #[test]
    fn keeps_the_newest() {
        let dir = std::env::temp_dir().join(format!("jisr-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for n in 0..KEPT + 4 {
            begin(&dir, "jisr", &n.to_string()).unwrap();
            std::thread::sleep(Duration::from_millis(15));
        }
        let mut all: Vec<usize> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| std::fs::read_to_string(f.path()).unwrap().parse().unwrap()).collect();
        all.sort_unstable();
        assert_eq!(all, (4..KEPT + 4).collect::<Vec<_>>());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
