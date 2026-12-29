//! Where things live, and the settings the user can change.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The choices of Phoenix Stereo.
pub const BITRATES: [u32; 5] = [128, 256, 384, 448, 510];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Path of the discord-phoenix binary, when it is not in a usual place. On Windows also the
    /// folder of a Discord, whose newest Phoenix is used.
    pub phoenix: Option<PathBuf>,
    /// Stereo microphone patch.
    pub stereo: bool,
    /// What it sends, in kbps: one of [`BITRATES`].
    pub stereo_bitrate: u32,
    /// Without echo cancellation, noise suppression, Krisp and automatic gain.
    pub stereo_raw: bool,
    /// The font family Discord is written in, empty for its own.
    pub font: String,
    /// The file `font` is read from, for one the user brought: a copy of theirs in `fonts`.
    pub font_file: Option<PathBuf>,
    /// The Jisr pages inside Discord's own settings.
    pub pages: bool,
    /// Set after Discord crashed with the pages on: the build they stay off for.
    pub pages_off_for: Option<String>,
    /// The same for the plugins that change Discord itself.
    pub looks_off_for: Option<String>,
    /// The same for the buttons on people's rows, which show while the pointer is there.
    pub hover_off_for: Option<String>,
    /// The same for the buttons beside people in voice.
    pub people_off_for: Option<String>,
    pub auto_update: bool,
    /// "owner/name" on GitHub that publishes Jisr releases and the plugin index.
    pub repo: Option<String>,
    /// Typed at the start of a message to run a plugin command.
    pub prefix: String,
    /// Extra libraries to load into Phoenix.
    pub preload: Vec<PathBuf>,
    pub enabled: BTreeMap<String, bool>,
    /// The plugins that were on when all were turned off beside the clock.
    pub put_off: Vec<String>,
    pub settings: BTreeMap<String, BTreeMap<String, Value>>,
    /// The buttons (`plugin/button`) the user wants beside Mute, the newest last, and behind the arrow there.
    pub bar: Vec<String>,
    pub aside: Vec<String>,
    /// Plugin -> the code from outside its own file the user let it run.
    pub allowed: BTreeMap<String, std::collections::BTreeSet<String>>,
}

impl Config {
    /// The stereo microphone as `jisr.dll` reads it: bits per second, and 1 for raw. None while it is off.
    pub fn stereo_how(&self) -> Option<String> {
        let kbps = if BITRATES.contains(&self.stereo_bitrate) { self.stereo_bitrate } else { 448 };
        self.stereo.then(|| format!("{} {}", kbps * 1000, u8::from(self.stereo_raw)))
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            phoenix: None,
            stereo: true,
            stereo_bitrate: 448,
            stereo_raw: true,
            font: String::new(),
            font_file: None,
            pages: true,
            pages_off_for: None,
            looks_off_for: None,
            hover_off_for: None,
            people_off_for: None,
            auto_update: true,
            repo: None,
            prefix: ";".into(),
            preload: Vec::new(),
            enabled: BTreeMap::new(),
            put_off: Vec::new(),
            settings: BTreeMap::new(),
            bar: Vec::new(),
            aside: Vec::new(),
            allowed: BTreeMap::new(),
        }
    }
}

pub struct Paths {
    pub config: PathBuf,
    /// Plugins the user added. They win over a bundled plugin of the same id.
    pub user_plugins: PathBuf,
    /// Themes the user wrote or added. Which one is on is in `themes.json` beside the folder.
    pub themes: PathBuf,
    /// Plugins that ship with Jisr, replaced by updates.
    pub bundled: PathBuf,
    pub storage: PathBuf,
    pub downloads: PathBuf,
    pub runtime: PathBuf,
    pub data: PathBuf,
}

impl Paths {
    /// The library that changes Discord itself. On Windows it comes with the ones plugins run, in their folder.
    pub fn changer(&self) -> PathBuf {
        let beside = crate::program_file().with_file_name(crate::os::LOOKS);
        if beside.is_file() { beside } else { self.data.join("native").join(crate::os::LOOKS) }
    }

    pub fn new() -> Result<Self> {
        let [config, data, runtime] = crate::os::folders();
        let paths = Self {
            user_plugins: config.join("plugins"),
            themes: config.join("themes"),
            storage: data.join("storage"),
            downloads: crate::os::downloads(),
            bundled: data.join("plugins"),
            config,
            runtime,
            data,
        };
        for dir in [&paths.config, &paths.user_plugins, &paths.themes, &paths.storage, &paths.bundled, &paths.runtime] {
            std::fs::create_dir_all(dir).with_context(|| dir.display().to_string())?;
        }
        crate::os::only_mine(&paths.runtime)?;
        Ok(paths)
    }

    /// Keeps a copy of a font file, so Discord still finds it when the user moves theirs.
    pub fn keep_font(&self, file: &Path) -> Result<PathBuf> {
        let dir = self.config.join("fonts");
        if file.starts_with(&dir) {
            return Ok(file.to_owned());
        }
        let is_font = file.extension().is_some_and(|end| ["ttf", "otf", "ttc"].iter().any(|one| end.eq_ignore_ascii_case(one)));
        anyhow::ensure!(is_font, "{} is not a font file", file.display());
        std::fs::create_dir_all(&dir)?;
        let kept = dir.join(file.file_name().context("no file name")?);
        write_atomic(&kept, &std::fs::read(file).with_context(|| file.display().to_string())?)?;
        Ok(kept)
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
    // Windows refuses for as long as something reads the old file, such as a virus scanner
    for _ in 0..if cfg!(windows) { 40 } else { 0 } {
        if std::fs::rename(&tmp, path).is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    std::fs::rename(&tmp, path).with_context(|| path.display().to_string())
}
