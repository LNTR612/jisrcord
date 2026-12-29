//! Updates from GitHub: Jisr itself, the plugins it ships, and plugins the user added.
use crate::config::write_atomic;
use crate::os;
use crate::plugins::{manifest, newer, Host};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;

/// Where updates come from. A build without it could never be updated again, as 0.9.3 was, so it is
/// written here. `JISR_REPO` names another place while building, or none when it is empty.
const BUILT_FROM: &str = match option_env!("JISR_REPO") {
    Some(repo) => repo,
    None => "LNTR612/jisrcord",
};

/// When each of Jisr's own files was put there. An update, or install.sh, changes that.
pub fn installed_at() -> Vec<Option<std::time::SystemTime>> {
    let dir = crate::program_file().parent();
    os::PARTS.iter().map(|name| dir?.join(name).metadata().ok()?.modified().ok()).collect()
}

async fn get(host: &Host, url: &str) -> Result<Vec<u8>> {
    let mut next = url.to_owned();
    // GitHub answers a release download with redirects to its storage
    for _ in 0..5 {
        let (site, path) = next.strip_prefix("https://").and_then(|rest| rest.split_at_checked(rest.find('/')?)).context("not an https address")?;
        let (address, name) = crate::proxy::address(site, path);
        let mut request = host.hub.http.get(address).header("user-agent", "jisr").timeout(Duration::from_secs(120));
        if let Some(name) = name {
            request = request.header("host", name);
        }
        let answer = request.send().await?;
        match answer.headers().get("location").and_then(|l| l.to_str().ok()) {
            Some(to) if answer.status().is_redirection() => next = reqwest::Url::parse(&next)?.join(to)?.into(),
            _ if answer.status().is_success() => return Ok(answer.bytes().await?.to_vec()),
            _ => bail!("{url}: HTTP {}", answer.status().as_u16()),
        }
    }
    bail!("{url}: too many redirects")
}

/// Where in a repository Windows' newest release is. In the public one the latest is Linux's.
fn place(repo: &str) -> (&'static str, Option<&'static str>) {
    if cfg!(windows) && repo == "LNTR612/jisrcord" { ("download/windows-beta", Some("windows-beta")) } else { ("latest/download", None) }
}

pub fn repo(host: &Host) -> Option<String> {
    let repo = host.config.lock().unwrap().repo.clone().or_else(|| (!BUILT_FROM.is_empty()).then(|| BUILT_FROM.to_owned()))?;
    let ok = repo.split('/').count() == 2 && repo.bytes().all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b));
    ok.then_some(repo)
}

/// Looks for everything, installs what is newer, and says what happened.
pub async fn run(host: &Host) -> Vec<String> {
    let mut report = Vec::new();
    let mut note = |what: &str, result: Result<Option<String>>| match result {
        Ok(Some(text)) => report.push(text),
        Ok(None) => {}
        Err(err) => {
            host.log(what, "warn", &format!("update: {err:#}"));
            report.push(format!("{what}: {err:#}"));
        }
    };
    match repo(host) {
        Some(repo) => match release(host, &repo).await {
            // Both systems are published from the same place. One without this system in it is not for here
            Ok(release) if release["sha256"][crate::os::FILES[0]].is_null() && release["sha256"][crate::os::OTHER].is_string() => {}
            Ok(release) => {
                note("jisr", client(host, &repo, &release).await);
                note("plugins", bundled(host, &repo, &release).await);
            }
            Err(err) => note("jisr", Err(err)),
        },
        None => note("jisr", Ok(Some("No GitHub repository is set, so only plugins you added are updated.".into()))),
    }
    for (id, m) in host.installed() {
        if m.user && !m.update.is_empty() {
            note(&id, added(host, &id, &m.update, &m.version).await);
        }
    }
    report
}

/// A file of the latest release. GitHub answers 404 to a stranger who asks a private repository,
/// so then the user's own GitHub program asks. It keeps its sign-in to itself.
async fn latest(host: &Host, repo: &str, name: &str) -> Result<Vec<u8>> {
    let (at, tag) = place(repo);
    let url = format!("https://github.com/{repo}/releases/{at}/{name}");
    match get(host, &url).await {
        Err(err) if err.to_string().ends_with("HTTP 404") => {}
        other => return other,
    }
    let mut last = None;
    for program in os::github() {
        let mut command = tokio::process::Command::new(&program);
        command.args(["release", "download"]).args(tag).args(["--repo", repo, "--pattern", name, "--output", "-"]).env("GH_PROMPT_DISABLED", "1");
        os::no_window(&mut command);
        let out = match tokio::time::timeout(Duration::from_secs(300), command.stdin(std::process::Stdio::null()).kill_on_drop(true).output()).await.context("gh took too long")? {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            other => other?,
        };
        if out.status.success() {
            return Ok(out.stdout);
        }
        last = Some(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    match last {
        Some(said) => bail!("{repo} has no release you can see. GitHub CLI said: {said}"),
        None => bail!("{repo} has no public release. If it is private and you have access, install GitHub CLI and run `gh auth login`"),
    }
}

async fn release(host: &Host, repo: &str) -> Result<Value> {
    let bytes = latest(host, repo, "release.json").await?;
    serde_json::from_slice(&bytes).context("release.json")
}

async fn asset(host: &Host, repo: &str, release: &Value, name: &str) -> Result<Vec<u8>> {
    let want = release["sha256"][name].as_str().with_context(|| format!("{name} is not in the release"))?;
    let bytes = latest(host, repo, name).await?;
    let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if got != want.to_ascii_lowercase() {
        bail!("{name} does not match its checksum");
    }
    Ok(bytes)
}

pub fn installed_dir(host: &Host) -> PathBuf {
    host.paths.data.join("bin")
}

async fn client(host: &Host, repo: &str, release: &Value) -> Result<Option<String>> {
    let version = release["program"].as_str().or(release["version"].as_str()).context("release.json has no version")?;
    let dir = installed_dir(host);
    // The number stays at 0.9.0, so what was built later is newer, whatever it says
    let built = |v: &Value| v["built"].as_u64().unwrap_or(0);
    let have = std::fs::read(dir.join("release.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).map_or(0, |v: Value| built(&v));
    let fresh = if built(release) > 0 { built(release) > have } else { newer(version, env!("CARGO_PKG_VERSION")) };
    // A copy run from a build folder is somebody working on it
    if !fresh || std::env::current_exe()?.parent().and_then(|at| at.canonicalize().ok()) != dir.canonicalize().ok() {
        return Ok(None);
    }
    let mut files = Vec::new();
    let natives = host.paths.data.join("native");
    for name in os::PARTS {
        files.push((dir.join(name), asset(host, repo, release, name).await?));
    }
    // The libraries plugins run inside Phoenix
    for name in release["sha256"].as_object().into_iter().flat_map(|all| all.keys()).filter(|n| !os::PARTS.contains(&n.as_str())) {
        if name.strip_suffix(os::LIBRARY_END).is_some_and(crate::plugins::valid_id) {
            files.push((natives.join(name), asset(host, repo, release, name).await?));
        }
    }
    std::fs::create_dir_all(&natives)?;
    for (file, bytes) in files {
        let mut fresh = file.clone().into_os_string();
        fresh.push(".new");
        write_atomic(fresh.as_ref(), &bytes)?;
        os::replace(fresh.as_ref(), &file)?;
    }
    write_atomic(&dir.join("release.json"), release.to_string().as_bytes())?;
    let text = format!("Jisr {version} is ready and starts with the next launch.");
    host.toast("Jisr", &text);
    Ok(Some(text))
}

/// A plugin in `plugins.json`, by its id there.
#[derive(serde::Deserialize)]
pub struct Packed {
    code: String,
    /// The text of the file beside it.
    #[serde(default)]
    info: Option<String>,
}

async fn bundled(host: &Host, repo: &str, release: &Value) -> Result<Option<String>> {
    let want = release["sha256"]["plugins.json"].as_str().context("the release has no plugins")?;
    let mark = host.paths.data.join("plugins.sha256");
    if std::fs::read_to_string(&mark).is_ok_and(|have| have == want) {
        return Ok(None);
    }
    let pack: std::collections::BTreeMap<String, Packed> = serde_json::from_slice(&asset(host, repo, release, "plugins.json").await?)?;
    unpack(&host.paths, &pack)?;
    write_atomic(&mark, want.as_bytes())?;
    host.sync_all().await;
    // Some of them are for the other system only, and are in no list here
    let count = host.installed().values().filter(|m| !m.user).count();
    Ok(Some(format!("Updated the bundled plugins ({count}).")))
}

pub fn unpack(paths: &crate::config::Paths, pack: &std::collections::BTreeMap<String, Packed>) -> Result<usize> {
    for (id, Packed { code, .. }) in pack {
        if !crate::plugins::valid_id(id) {
            bail!("a plugin with a bad name");
        }
        manifest(id, code).with_context(|| id.clone())?;
    }
    for entry in std::fs::read_dir(&paths.bundled)?.flatten() {
        let path = entry.path();
        let kept = path.file_stem().and_then(|s| s.to_str()).is_some_and(|id| pack.contains_key(id));
        if path.extension().is_some_and(|e| e == "js" || e == "json") && !kept {
            std::fs::remove_file(path)?;
        }
    }
    for (id, Packed { code, info }) in pack {
        if let Some(info) = info {
            write_atomic(&paths.bundled.join(format!("{id}.json")), info.as_bytes())?;
        }
        write_atomic(&paths.bundled.join(format!("{id}.js")), code.as_bytes())?;
    }
    Ok(pack.len())
}

async fn added(host: &Host, id: &str, url: &str, version: &str) -> Result<Option<String>> {
    let code = String::from_utf8(get(host, url).await?)?;
    let fresh = manifest(id, &code)?;
    if !newer(&fresh.version, version) {
        return Ok(None);
    }
    let on = host.installed().get(id).is_some_and(|m| host.is_on(m));
    let info = beside(host, url).await;
    let m = host.install(id, &with_update(&code, &fresh.update, url), info.as_deref()).await?;
    let paused = on && !host.is_on(&host.installed()[id]);
    let text = if paused {
        format!("{} {} asks for more permissions, so it is off until you turn it on.", m.name, m.version)
    } else {
        format!("Updated {} to {}.", m.name, m.version)
    };
    if paused {
        host.toast("Jisr", &text);
    }
    Ok(Some(text))
}

/// The `.json` beside a plugin's `.js`, if there is one.
async fn beside(host: &Host, url: &str) -> Option<String> {
    let bytes = get(host, &format!("{}.json", url.strip_suffix(".js")?)).await.ok()?;
    String::from_utf8(bytes).ok().filter(|info| info.len() < 64 << 10)
}

fn with_update(code: &str, has: &str, url: &str) -> String {
    if has.is_empty() { format!("// @update {url}\n{code}") } else { code.to_owned() }
}

/// Turns a GitHub page address into the address of the file itself.
pub fn raw_url(url: &str) -> Result<String> {
    let url = url.trim();
    let path = url.strip_prefix("https://").context("the address has to start with https://")?;
    if let Some(rest) = path.strip_prefix("github.com/") {
        let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
        return match parts.as_slice() {
            [user, repo, "blob" | "raw", rest @ ..] if rest.len() > 1 => Ok(format!("https://raw.githubusercontent.com/{user}/{repo}/{}", rest.join("/"))),
            [user, repo] => {
                let repo = repo.trim_end_matches(".git");
                Ok(format!("https://raw.githubusercontent.com/{user}/{repo}/HEAD/{repo}.js"))
            }
            _ => bail!("link to the plugin's .js file or to its repository"),
        };
    }
    Ok(url.to_owned())
}

pub async fn install_from(host: &Host, url: &str) -> Result<()> {
    let url = raw_url(url)?;
    let name = url.split(['?', '#']).next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
    let id = name.strip_suffix(".js").context("the link has to end in .js. Vencord and Equicord .tsx plugins need tools/port.mjs first")?;
    let code = String::from_utf8(get(host, &url).await?)?;
    let m = manifest(id, &code)?;
    let info = beside(host, &url).await;
    host.forget(id)?;
    host.install(id, &with_update(&code, &m.update, &url), info.as_deref()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_links() {
        assert_eq!(raw_url("https://github.com/a/b/blob/main/x/y.js").unwrap(), "https://raw.githubusercontent.com/a/b/main/x/y.js");
        assert_eq!(raw_url("https://github.com/a/b").unwrap(), "https://raw.githubusercontent.com/a/b/HEAD/b.js");
        assert!(raw_url("http://github.com/a/b").is_err());
        assert!(raw_url("https://github.com/a/b/issues").is_err());
    }
}
