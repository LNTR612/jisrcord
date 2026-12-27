//! Updates from GitHub: Jisr itself, the plugins it ships, and plugins the user added.
use crate::config::write_atomic;
use crate::plugins::{manifest, newer, Host};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;

/// Set by the release workflow, so a published build knows where it came from.
const BUILT_FROM: Option<&str> = option_env!("JISR_REPO");
const FILES: &[&str] = &["jisr", "libjisr.so", "libjisr-pages.so"];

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

pub fn repo(host: &Host) -> Option<String> {
    let repo = host.config.lock().unwrap().repo.clone().or(BUILT_FROM.filter(|r| !r.is_empty()).map(str::to_owned))?;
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

async fn release(host: &Host, repo: &str) -> Result<Value> {
    let bytes = get(host, &format!("https://github.com/{repo}/releases/latest/download/release.json")).await?;
    serde_json::from_slice(&bytes).context("release.json")
}

async fn asset(host: &Host, repo: &str, release: &Value, name: &str) -> Result<Vec<u8>> {
    let want = release["sha256"][name].as_str().with_context(|| format!("{name} is not in the release"))?;
    let bytes = get(host, &format!("https://github.com/{repo}/releases/latest/download/{name}")).await?;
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
    // A copy run from a build folder is somebody working on it
    if !newer(version, env!("CARGO_PKG_VERSION")) || std::env::current_exe()?.parent() != Some(dir.as_path()) {
        return Ok(None);
    }
    let mut files = Vec::new();
    for name in FILES {
        files.push((name, asset(host, repo, release, name).await?));
    }
    use std::os::unix::fs::PermissionsExt;
    for (name, bytes) in files {
        let fresh = dir.join(format!("{name}.new"));
        write_atomic(&fresh, &bytes)?;
        std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&fresh, dir.join(name))?;
    }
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
    let count = unpack(&host.paths, &pack)?;
    write_atomic(&mark, want.as_bytes())?;
    host.sync_all().await;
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
