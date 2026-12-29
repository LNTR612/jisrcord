//! Each is a file of Equicord-2, as it is there.
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/locate.rs"]
pub mod locate;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/alt_krisp_switch.rs"]
pub mod alt_krisp_switch;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/always_expand_profiles.rs"]
pub mod always_expand_profiles;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/always_expand_roles.rs"]
pub mod always_expand_roles;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/always_trust.rs"]
pub mod always_trust;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/auto_zipper.rs"]
pub mod auto_zipper;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/better_folders.rs"]
pub mod better_folders;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/better_gif_picker.rs"]
pub mod better_gif_picker;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/better_upload_button.rs"]
pub mod better_upload_button;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/bypass_pin_prompt.rs"]
pub mod bypass_pin_prompt;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/cleaner_channel_groups.rs"]
pub mod cleaner_channel_groups;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/color_sighted.rs"]
pub mod color_sighted;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/disable_call_idle.rs"]
pub mod disable_call_idle;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/force_owner_crown.rs"]
pub mod force_owner_crown;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/gif_paste.rs"]
pub mod gif_paste;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/native_audio.rs"]
pub mod native_audio;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/never_pause_previews.rs"]
pub mod never_pause_previews;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/no_mosaic.rs"]
pub mod no_mosaic;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/no_typing_animation.rs"]
pub mod no_typing_animation;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/plain_folder_icon.rs"]
pub mod plain_folder_icon;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/streaming_codec_disabler.rs"]
pub mod streaming_codec_disabler;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/unlimited_accounts.rs"]
pub mod unlimited_accounts;
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/unlocked_avatar_zoom.rs"]
pub mod unlocked_avatar_zoom;
/// Linux has one in Jisr's pages, which also holds back what gets too loud.
#[cfg(windows)]
#[path = "../../target/equicord2-source/crates/equicord-loader/src/patches/volume_booster.rs"]
pub mod volume_booster;
/// Drawn by a part that is not used here.
pub mod better_activities {
    pub unsafe fn decorate(_: *mut u8, _: usize) {}
}
