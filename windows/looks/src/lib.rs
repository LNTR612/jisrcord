//! Changes inside Discord Phoenix itself, made by Equicord-2's own patches (GPL-3.0-or-later).
//! Jisr loads this only while a plugin that needs it is on, and only that plugin's part is put in.
#![allow(dead_code, unused_imports, unsafe_op_in_unsafe_fn)]


pub mod utils;

pub mod patches;

/// What the patches ask the rest of Equicord-2 for, answered from Jisr's file.
pub mod api {
    pub mod settings_model;
    pub mod state {
        pub fn is_guild_owner(guild: u64, user: u64) -> bool {
            super::settings_model::value("owners").is_some_and(|all| all[guild.to_string()].as_str() == Some(&user.to_string()))
        }
    }
}
pub mod components {
    pub mod gpui {
        use crate::utils::image::{Image, Slots};
        use iced_x86::{Instruction, Mnemonic};
        pub fn call_target(image: &Image, ins: &Instruction) -> Option<usize> {
            (ins.mnemonic() == Mnemonic::Call).then(|| image.branch_target(ins, Slots::InCode))?
        }
    }
}
pub mod plugin_api {
    pub mod audio_player;
    pub mod extensions {
        pub fn is_snowflake(id: u64) -> bool {
            id >= (1u64 << 50) && id != u64::MAX
        }
    }
    pub mod member_list_decorators {
        pub enum Row {
            Member { guild: u64, user: u64, owner: bool },
        }
        pub mod rows {
            pub fn enter(_: super::Row) {}
        }
    }
    pub mod profile_sections {
        pub fn install_roles(_: &crate::utils::image::Image, _: usize) -> Result<(), String> {
            Ok(())
        }
    }
}

pub fn log(text: &str) {
    eprintln!("jisr looks: {text}");
    // Discord on Windows has nowhere to say it
    #[cfg(windows)]
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(home().join("looks.log")).and_then(|mut file| std::io::Write::write_all(&mut file, format!("{text}\n").as_bytes()));
}

fn install() {
    use patches::*;
    let Some(image) = utils::image::Image::host() else { return log("Phoenix could not be read") };
    let on = |name: &str| api::settings_model::get_or(&format!("plugins.{name}.enabled"), false);
    macro_rules! put_in {
        ($($name:literal $patch:ident)*) => { $(if on($name) { for line in Status::from($patch::install(&image)).0 { log(&line); } })* };
    }
    put_in! {
        "AltKrispSwitch" alt_krisp_switch "AlwaysExpandProfiles" always_expand_profiles "AlwaysExpandRoles" always_expand_roles
        "AlwaysTrust" always_trust "AutoZipper" auto_zipper "BetterFolders" better_folders "BetterGifPicker" better_gif_picker
        "BetterUploadButton" better_upload_button "BypassPinPrompt" bypass_pin_prompt
        "CleanerChannelGroups" cleaner_channel_groups "ColorSighted" color_sighted "DisableCallIdle" disable_call_idle
        "ForceOwnerCrown" force_owner_crown "GifPaste" gif_paste "NeverPausePreviews" never_pause_previews "NoMosaic" no_mosaic
        "NoTypingAnimation" no_typing_animation "PlainFolderIcon" plain_folder_icon
        "StreamingCodecDisabler" streaming_codec_disabler "UnlimitedAccounts" unlimited_accounts
        "UnlockedAvatarZoom" unlocked_avatar_zoom "CustomSounds" native_audio
    }
    #[cfg(windows)]
    put_in! { "VolumeBooster" volume_booster }
}

/// A patch answers with one line or several.
struct Status(Vec<String>);
impl From<String> for Status {
    fn from(line: String) -> Self {
        Self(vec![line])
    }
}
impl From<Vec<String>> for Status {
    fn from(lines: Vec<String>) -> Self {
        Self(lines)
    }
}
impl<const N: usize> From<[String; N]> for Status {
    fn from(lines: [String; N]) -> Self {
        Self(lines.into())
    }
}

/// Before Phoenix's own code runs. Its helper programs start without this library.
extern "C" fn start() {
    let phoenix = std::env::current_exe().is_ok_and(|exe| exe.file_name().is_some_and(|name| name == "discord-phoenix" || cfg!(windows) && name.eq_ignore_ascii_case("Discord.exe")));
    if phoenix && api::settings_model::open() {
        if std::panic::catch_unwind(install).is_err() {
            log("stopped early");
        }
        api::settings_model::watch();
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn DllMain(_: *mut std::ffi::c_void, reason: u32, _: *mut std::ffi::c_void) -> i32 {
    // `jisr.dll` loads this before Discord's own code runs. What sends crash reports is the same program
    if reason == 1 && std::env::var_os("DISCORD_DESKTOP_CRASH_REPORTER").is_none() {
        let _ = std::fs::remove_file(home().join("looks.log"));
        start();
    }
    1
}

#[cfg(not(windows))]
#[used]
#[unsafe(link_section = ".init_array")]
static START: extern "C" fn() = start;

/// Where the patches keep files they make for a while.
pub fn home() -> std::path::PathBuf {
    std::env::var_os("JISR_LOOKS").map(std::path::PathBuf::from).and_then(|file| Some(file.parent()?.to_owned())).unwrap_or_else(std::env::temp_dir)
}
