//! Where things live, and the settings the user can change.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Path of the discord-phoenix binary, when it is not in a usual place.
    pub phoenix: Option<PathBuf>,
    /// Stereo microphone patch.
    pub stereo: bool,
    /// The Jisr pages inside Discord's own settings.
    pub pages: bool,
    /// Set after Discord crashed with the pages on: the build they stay off for.
    pub pages_off_for: Option<String>,
    pub auto_update: bool,
    /// "owner/name" on GitHub that publishes Jisr releases and the plugin index.
    pub repo: Option<String>,
    /// Typed at the start of a message to run a plugin command.
    pub prefix: String,
    /// Extra libraries to load into Phoenix.
    pub preload: Vec<PathBuf>,
    pub enabled: BTreeMap<String, bool>,
    pub settings: BTreeMap<String, BTreeMap<String, Value>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            phoenix: None,
            stereo: true,
            pages: true,
            pages_off_for: None,
            auto_update: true,
            repo: None,
            prefix: ";".into(),
            preload: Vec::new(),
            enabled: BTreeMap::new(),
            settings: BTreeMap::new(),
        }
    }
}

pub struct Paths {
    pub config: PathBuf,
    /// Plugins the user added. They win over a bundled plugin of the same id.
    pub user_plugins: PathBuf,
    /// Plugins that ship with Jisr, replaced by updates.
    pub bundled: PathBuf,
    pub storage: PathBuf,
    pub runtime: PathBuf,
    pub data: PathBuf,
}

fn base(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(fallback))
}

impl Paths {
    pub fn new() -> Result<Self> {
        let config = base("XDG_CONFIG_HOME", ".config").join("jisr");
        let data = base("XDG_DATA_HOME", ".local/share").join("jisr");
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| data.clone()).join("jisr");
        let paths = Self {
            user_plugins: config.join("plugins"),
            storage: data.join("storage"),
            bundled: data.join("plugins"),
            config,
            runtime,
            data,
        };
        for dir in [&paths.config, &paths.user_plugins, &paths.storage, &paths.bundled, &paths.runtime] {
            std::fs::create_dir_all(dir).with_context(|| dir.display().to_string())?;
        }
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&paths.runtime, std::fs::Permissions::from_mode(0o700))?;
        Ok(paths)
    }

    pub fn load(&self) -> Config {
        let file = self.config.join("config.json");
        match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|err| {
                eprintln!("jisr: {} is not valid ({err}); kept as config.broken.json", file.display());
                let _ = std::fs::copy(&file, self.config.join("config.broken.json"));
                Config::default()
            }),
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self, config: &Config) -> Result<()> {
        write_atomic(&self.config.join("config.json"), &serde_json::to_vec_pretty(config)?)
    }
}

/// Never leaves a half-written file behind.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, bytes).with_context(|| tmp.display().to_string())?;
    std::fs::rename(&tmp, path).with_context(|| path.display().to_string())
}
