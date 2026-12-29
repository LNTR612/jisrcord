//! Updates from GitHub: Jisr itself, the plugins it ships, and plugins the user added.
use crate::config::write_atomic;
use crate::plugins::{manifest, newer, Host};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;

/// Where updates come from, and nowhere else. A build without it could never be updated again, as
/// 0.9.3 was, so it is written here.
const FROM: &str = "LNTR612/jisrcord";
const FILES: &[&str] = &["jisr", "libjisr.so", "libjisr-pages.so", "libjisr-looks.so"];

/// When each of Jisr's own files was put there. An update, or install.sh, changes that.
pub fn installed_at() -> Vec<Option<std::time::SystemTime>> {
    let dir = crate::program_file().parent();
    FILES.iter().map(|name| dir?.join(name).metadata().ok()?.modified().ok()).collect()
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

/// Where GitHub's own program may be. The tests never ask with the sign-in of whoever runs them.
fn github() -> Vec<PathBuf> {
    if cfg!(feature = "test-upstream") {
        return std::env::var_os("JISR_TEST_GH").map(PathBuf::from).into_iter().collect();
    }
    vec!["gh".into()]
}

/// A file of the latest release. GitHub answers 404 to a stranger who asks a private repository,
/// so then the user's own GitHub program asks. It keeps its sign-in to itself.
async fn latest(host: &Host, repo: &str, name: &str) -> Result<Vec<u8>> {
    let url = format!("https://github.com/{repo}/releases/latest/download/{name}");
    match get(host, &url).await {
        Err(err) if err.to_string().ends_with("HTTP 404") => {}
        other => return other,
    }
    let mut last = None;
    for program in github() {
        let mut command = tokio::process::Command::new(&program);
        command.args(["release", "download", "--repo", repo, "--pattern", name, "--output", "-"]).env("GH_PROMPT_DISABLED", "1");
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
    match release(host, FROM).await {
        // One without Linux in it is not for here
        Ok(release) if release["sha256"]["jisr"].is_null() && release["sha256"]["jisr.exe"].is_string() => {}
        Ok(release) => {
            note("jisr", client(host, FROM, &release).await);
            note("plugins", bundled(host, FROM, &release).await);
        }
        Err(err) => note("jisr", Err(err)),
    }
    for (id, m) in host.installed() {
        if m.user && !m.update.is_empty() {
            note(&id, added(host, &id, &m.update, &m.version).await);
        }
    }
    report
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
    let version = release["version"].as_str().context("release.json has no version")?;
    let dir = installed_dir(host);
    // The number can stay the same from one release to the next, so the time it was built counts too
    let built = |v: &Value| v["built"].as_u64().unwrap_or(0);
    let have = std::fs::read(dir.join("release.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).map_or(0, |v: Value| built(&v));
    let fresh = newer(version, env!("CARGO_PKG_VERSION")) || (version == env!("CARGO_PKG_VERSION") && built(release) > have);
    // A copy run from a build folder is somebody working on it
    if !fresh || std::env::current_exe()?.parent() != Some(dir.as_path()) {
        return Ok(None);
    }
    let mut files = Vec::new();
    let natives = host.paths.data.join("native");
    for name in FILES {
        files.push((dir.join(name), asset(host, repo, release, name).await?));
    }
    // The libraries plugins run inside Phoenix
    for name in release["sha256"].as_object().into_iter().flat_map(|all| all.keys()).filter(|n| !FILES.contains(&n.as_str())) {
        if name.strip_suffix(".so").is_some_and(crate::plugins::valid_id) {
            files.push((natives.join(name), asset(host, repo, release, name).await?));
        }
    }
    std::fs::create_dir_all(&natives)?;
    use std::os::unix::fs::PermissionsExt;
    for (file, bytes) in files {
        let fresh = file.with_extension("new");
        write_atomic(&fresh, &bytes)?;
        std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&fresh, file)?;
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
    let id = name.strip_suffix(".js").context("the link has to end in .js. .tsx plugins have to be ported first")?;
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
