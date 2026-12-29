//! Plays both sides of what Discord plays evenly in both ears.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod linux;
#[cfg(windows)]
mod windows;
