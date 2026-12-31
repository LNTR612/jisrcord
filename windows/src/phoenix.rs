//! Gets Discord Phoenix from Discord's own servers, into Jisr's folder.
use crate::{config::Paths, os};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};


pub fn binary(paths: &Paths) -> PathBuf {
    os::current(&paths.data.join("phoenix")).join(os::PHOENIX)
}

/// The parts of a version, to tell which is newer.
pub fn parts(version: &str) -> Vec<u32> {
    version.split('.').map(|part| part.trim().parse().unwrap_or(0)).collect()
}

fn ask(http: &reqwest::Client, url: &reqwest::Url) -> reqwest::RequestBuilder {
    let path = url.query().map_or_else(|| url.path().to_owned(), |query| format!("{}?{query}", url.path()));
    let (address, host) = crate::proxy::address(url.host_str().unwrap_or_default(), &path);
    let request = http.get(address).header("user-agent", "jisr");
    if let Some(host) = host { request.header("host", host) } else { request }
}

/// What Discord has now.
async fn latest(http: &reqwest::Client) -> Result<Value> {
    let url = format!("https://discord.com/api/updates/distributions/phoenix/manifests/latest?channel=stable&platform={}&arch=x64", os::PLATFORM);
    Ok(serde_json::from_slice(&ask(http, &url.parse()?).send().await?.error_for_status()?.bytes().await?)?)
}

fn version(latest: &Value) -> Result<String> {
    Ok(latest["full"]["host_version"].as_array().context("Discord's answer has no version")?.iter().map(Value::to_string).collect::<Vec<_>>().join("."))
}

/// Discord gives each build about two weeks and then it stops. A Phoenix that Discord's own updater looks after is
/// left to it. The others, Jisr's own and the one that stands by itself, nobody updates, so this does.
pub async fn keep_new(host: &crate::plugins::Host) {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let Ok(_one) = ONE.try_lock() else { return };
    let config = host.config.lock().unwrap().clone();
    let now = crate::program(&config, &host.paths).ok();
    let ours = |program: &Path| program.starts_with(host.paths.data.join("phoenix")) || os::alone(program);
    if !config.phoenix.as_deref().is_none_or(ours) || !now.as_deref().is_none_or(ours) {
        return;
    }
    let result = async {
        let newest = version(&latest(&host.hub.http).await?)?;
        if now.as_deref().and_then(os::version).is_some_and(|have| parts(&have) >= parts(&newest)) {
            return Ok(None);
        }
        host.log("jisr", "info", &format!("downloading Discord Phoenix {newest}"));
        install(&host.paths, &host.hub.http).await?;
        anyhow::Ok(Some(newest))
    };
    match result.await {
        Ok(None) => {}
        Ok(Some(newest)) => {
            host.fresh_phoenix.store(true, std::sync::atomic::Ordering::Relaxed);
            host.log("jisr", "info", &format!("Discord Phoenix {newest} is ready"));
            host.toast("Jisr", &format!("Discord Phoenix {newest} جاهز. يشتغل إذا سكّرت ديسكورد وفتحته."));
        }
        Err(err) => host.log("jisr", "warn", &format!("could not update Discord Phoenix: {err:#}")),
    }
}

pub async fn install(paths: &Paths, http: &reqwest::Client) -> Result<()> {
    let latest = latest(http).await?;
    let full = &latest["full"];
    let version = version(&latest)?;
    let (url, want) = (full["url"].as_str().context("no address")?, full["package_sha256"].as_str().context("no checksum")?);
    let host = reqwest::Url::parse(url)?;
    if host.scheme() != "https" || !host.host_str().is_some_and(|h| h.ends_with(".discordapp.net")) || !version.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        bail!("Discord's answer points somewhere unexpected");
    }
    let root = paths.data.join("phoenix");
    let home = root.join(&version);
    if home.join(os::PHOENIX).is_file() {
        os::make_current(&root, &version)?;
        println!("Discord Phoenix {version} is already the newest.");
        return Ok(());
    }
    std::fs::create_dir_all(&root)?;
    let package = root.join("download");
    let mut answer = ask(http, &host).send().await?.error_for_status()?;
    let total = answer.content_length().unwrap_or(0).max(1);
    println!("Discord Phoenix {version}, {} MB", total >> 20);
    let (mut out, mut hash, mut done) = (std::io::BufWriter::new(std::fs::File::create(&package)?), Sha256::new(), 0u64);
    while let Some(chunk) = answer.chunk().await? {
        out.write_all(&chunk)?;
        hash.update(&chunk);
        let before = done * 20 / total;
        done += chunk.len() as u64;
        if done * 20 / total != before {
            println!("  {}%", done * 100 / total);
        }
    }
    out.flush()?;
    drop(out);
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != want.to_ascii_lowercase() {
        std::fs::remove_file(&package)?;
        bail!("the download does not match Discord's checksum");
    }
    println!("Unpacking");
    let fresh = root.join(format!("{version}.new"));
    let _ = std::fs::remove_dir_all(&fresh);
    unpack(&package, &fresh)?;
    std::fs::remove_file(&package)?;
    if !fresh.join(os::PHOENIX).is_file() {
        bail!("the package has no Phoenix in it");
    }
    // What is left of one that lost its program is in the way
    if home.exists() {
        std::fs::remove_dir_all(&home).with_context(|| format!("{} is in use. Close Discord and try again", home.display()))?;
    }
    std::fs::rename(&fresh, &home)?;
    os::make_current(&root, &version)?;
    // The one before stays, in case the new one is worse. A running one keeps its open files either way
    let mut old: Vec<_> = std::fs::read_dir(&root)?.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name() != version.as_str()).collect();
    old.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
    for entry in old.into_iter().skip(1) {
        std::fs::remove_dir_all(entry.path())?;
    }
    println!("Discord Phoenix {version} is ready.");
    Ok(())
}

/// The package is a tar in brotli, with the program under `files/`.
fn unpack(package: &Path, into: &Path) -> Result<()> {
    let file = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(package)?);
    let mut archive = tar::Archive::new(brotli_decompressor::Decompressor::new(file, 1 << 20));
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let Ok(inside) = path.strip_prefix("files") else { continue };
        if inside.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
            continue;
        }
        let target = into.join(inside);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if entry.header().entry_type().is_file() || entry.header().entry_type().is_dir() {
            entry.unpack(target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// `JISR_TEST_DISTRO=<full.distro> cargo test -- --ignored distro`
    #[test]
    #[ignore = "needs a downloaded package"]
    fn distro() {
        let into = std::env::temp_dir().join(format!("jisr-distro-{}", std::process::id()));
        super::unpack(std::env::var("JISR_TEST_DISTRO").unwrap().as_ref(), &into).unwrap();
        let program = into.join(super::os::PHOENIX);
        #[cfg(unix)]
        use std::os::unix::fs::PermissionsExt;
        #[cfg(unix)]
        assert!(program.metadata().unwrap().permissions().mode() & 0o100 != 0);
        #[cfg(unix)]
        assert!(into.join("lib/discord-phoenix/libdiscord_media_core.so").is_file());
        assert!(program.is_file());
        std::fs::remove_dir_all(into).unwrap();
    }
}
