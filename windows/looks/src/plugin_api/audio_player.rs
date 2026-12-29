//! Discord's own sounds, changed the way the CustomSounds plugin's settings say.
use crate::api::settings_model;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

pub struct Sound {
    /// The name of one of Discord's, or a file.
    pub audio: String,
    pub volume: f64,
    pub speed: f64,
}

static BUNDLED: OnceLock<Vec<(String, &'static [u8])>> = OnceLock::new();

pub fn set_bundled(sounds: Vec<(String, &'static [u8])>) {
    let _ = BUNDLED.set(sounds);
}

pub fn set_soundpacks(_: Vec<(String, Vec<(String, String)>)>) {}

pub fn default_audio_names() -> Vec<&'static str> {
    BUNDLED.get().into_iter().flatten().map(|(name, _)| name.as_str()).collect()
}

pub fn bundled(name: &str) -> Option<&'static [u8]> {
    BUNDLED.get()?.iter().find(|(n, _)| n == name).map(|(_, bytes)| *bytes)
}

/// `volume` is 0 to 1 here and 0 to 100 in the answer. `None` leaves the sound alone.
pub fn process_bundled(name: &str, volume: f64) -> Option<Sound> {
    if !settings_model::get_or("plugins.CustomSounds.enabled", false) {
        return None;
    }
    let want = settings_model::value("plugins.CustomSounds.sounds")?;
    let want = want.get(name)?.as_str()?.trim();
    match want {
        "" => None,
        "off" => Some(Sound { audio: name.to_owned(), volume: 0.0, speed: 1.0 }),
        other => Some(Sound { audio: other.to_owned(), volume: volume * 100.0, speed: 1.0 }),
    }
}

/// Something that isn't one of Discord's sounds: a file of the user's.
pub fn play_for_phoenix(sound: Sound) {
    let path = match sound.audio.strip_prefix("~/") {
        Some(rest) => std::env::home_dir().unwrap_or_default().join(rest),
        None => sound.audio.into(),
    };
    if !path.is_file() {
        return crate::log(&format!("no sound at {}", path.display()));
    }
    let child = Command::new("pw-play")
        .arg(format!("--volume={}", (sound.volume / 100.0).clamp(0.0, 1.0)))
        .arg(path)
        .env_remove("LD_PRELOAD")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = child {
        std::thread::spawn(move || child.wait());
    }
}
