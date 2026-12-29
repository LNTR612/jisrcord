//! Gets Discord Phoenix from Discord's own servers, into Jisr's folder.
use crate::config::Paths;
use anyhow::{bail, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

const LATEST: &str = "https://discord.com/api/updates/distributions/phoenix/manifests/latest?channel=stable&platform=linux&arch=x64";

pub fn binary(paths: &Paths) -> PathBuf {
    paths.data.join("phoenix/current/bin/discord-phoenix")
}

/// The account in front of Discord's switcher, which it writes down once there is more than one.
pub fn front_account() -> Option<String> {
    static KNOWN: std::sync::Mutex<Option<(std::time::SystemTime, Option<String>)>> = std::sync::Mutex::new(None);
    let named = |var: &str| std::env::var_os(var).filter(|dir| !dir.is_empty()).map(PathBuf::from);
    let data = || named("XDG_DATA_HOME").or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")));
    let file = named("LIBDISCORD_DATA_DIR").or_else(|| Some(data()?.join("discord-phoenix")))?.join("device_prefs.json");
    let written = std::fs::metadata(&file).ok()?.modified().ok()?;
    let mut known = KNOWN.lock().unwrap();
    if let Some((_, account)) = known.as_ref().filter(|(at, _)| *at == written) {
        return account.clone();
    }
    // Nothing else in it is kept. While it is being written, what was there before still holds
    let Ok(all) = serde_json::from_slice::<Value>(&std::fs::read(&file).ok()?) else { return known.as_ref().and_then(|(_, account)| account.clone()) };
    let account = all["desktop.main_account"].as_str().filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).map(str::to_owned);
    *known = Some((written, account.clone()));
    account
}

pub async fn install(paths: &Paths, http: &reqwest::Client) -> Result<()> {
    let latest: Value = serde_json::from_slice(&http.get(LATEST).header("user-agent", "jisr").send().await?.error_for_status()?.bytes().await?)?;
    let full = &latest["full"];
    let version = full["host_version"].as_array().context("Discord's answer has no version")?.iter().map(Value::to_string).collect::<Vec<_>>().join(".");
    let (url, want) = (full["url"].as_str().context("no address")?, full["package_sha256"].as_str().context("no checksum")?);
    let host = reqwest::Url::parse(url)?;
    if host.scheme() != "https" || !host.host_str().is_some_and(|h| h.ends_with(".discordapp.net")) || !version.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        bail!("Discord's answer points somewhere unexpected");
    }
    let root = paths.data.join("phoenix");
    let home = root.join(&version);
    if home.join("bin/discord-phoenix").is_file() {
        point(&root, &version)?;
        println!("Discord Phoenix {version} is already the newest.");
        return Ok(());
    }
    std::fs::create_dir_all(&root)?;
    let package = root.join("download");
    let mut answer = http.get(url).header("user-agent", "jisr").send().await?.error_for_status()?;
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
    if !fresh.join("bin/discord-phoenix").is_file() {
        bail!("the package has no discord-phoenix in it");
    }
    std::fs::rename(&fresh, &home)?;
    point(&root, &version)?;
    // The one before stays, in case the new one is worse. A running one keeps its open files either way
    let mut old: Vec<_> = std::fs::read_dir(&root)?.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name() != version.as_str()).collect();
    old.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
    for entry in old.into_iter().skip(1) {
        std::fs::remove_dir_all(entry.path())?;
    }
    println!("Discord Phoenix {version} is ready.");
    Ok(())
}

fn point(root: &Path, version: &str) -> Result<()> {
    let link = root.join("current.new");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(version, &link)?;
    Ok(std::fs::rename(link, root.join("current"))?)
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
        let program = into.join("bin/discord-phoenix");
        use std::os::unix::fs::PermissionsExt;
        assert!(program.metadata().unwrap().permissions().mode() & 0o100 != 0);
        assert!(into.join("lib/discord-phoenix/libdiscord_media_core.so").is_file());
        std::fs::remove_dir_all(into).unwrap();
    }
}
