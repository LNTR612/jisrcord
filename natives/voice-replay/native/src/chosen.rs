//! The devices picked in Discord's voice settings, from the file it keeps them
//! in.

use std::path::PathBuf;

use windows::Win32::{
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_LocalAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
};

/// Windows' ids of the two devices, `None` where Discord follows the default.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Chosen {
    pub output: Option<String>,
    pub input: Option<String>,
}

/// The id after `key`. The settings may be JSON inside a JSON string, whose
/// quotes are escaped, so this looks for the id's own shape instead.
fn id(settings: &str, key: &str) -> Option<String> {
    let (_, rest) = settings.split_once(key)?;
    let value = rest.trim_start_matches(['\\', '"', ':', ' ']);
    let end = value.find(['\\', '"', ','])?;
    value.starts_with("{0.0.").then(|| value[..end].to_owned())
}

pub fn parse(file: &str) -> Chosen {
    let Some((_, settings)) = file.split_once("libdiscord.voice.preferences") else {
        return Chosen::default();
    };
    Chosen {
        output: id(settings, "output_device"),
        input: id(settings, "input_device"),
    }
}

fn path() -> Option<PathBuf> {
    // For trying a change of device without touching Discord's settings.
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("VOICE_REPLAY_PREFS") {
        return Some(path.into());
    }
    // SAFETY: the string is copied, then freed once.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None).ok()?;
        let folder = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        Some(PathBuf::from(folder?).join(r"DiscordPhoenix\device_prefs.json"))
    }
}

/// `None` while the file cannot be read, as when Discord is writing it.
pub fn read() -> Option<Chosen> {
    let file = std::fs::read_to_string(path()?).ok()?;
    file.trim_end().ends_with('}').then(|| parse(&file))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUT: &str = "{0.0.0.00000000}.{44572492-c3f4-40de-bd1c-c952760492b8}";
    const IN: &str = "{0.0.1.00000000}.{cc92fcde-987f-4811-a7e2-100a76fe266f}";

    #[test]
    fn reads_both_plain_and_nested() {
        let plain = format!(
            r#"{{"a":{{"output_device":"no"}},"libdiscord.voice.preferences":{{"input_device":"{IN}","output_device":"{OUT}"}}}}"#
        );
        let nested = format!(
            r#"{{"libdiscord.voice.preferences": "{{\"input_device\": \"{IN}\",\"output_device\": \"{OUT}\"}}"}}"#
        );
        let both = Chosen { output: Some(OUT.into()), input: Some(IN.into()) };
        assert_eq!(parse(&plain), both);
        assert_eq!(parse(&nested), both);
    }

    #[test]
    fn anything_else_is_the_default() {
        let file = r#"{"libdiscord.voice.preferences":{"input_device":null,"output_device":"default","x":1}}"#;
        assert_eq!(parse(file), Chosen::default());
        assert_eq!(parse("{}"), Chosen::default());
    }
}
