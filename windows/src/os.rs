//! Everything that differs between Linux and Windows. Both sides have the same functions.
#[cfg(unix)]
#[path = "os/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "os/windows.rs"]
mod system;

pub use system::*;

use std::path::PathBuf;

/// Where GitHub's own program may be, best first.
pub fn github() -> Vec<PathBuf> {
    // The tests never ask with the sign-in of whoever runs them
    if cfg!(feature = "test-upstream") {
        return std::env::var_os("JISR_TEST_GH").map(PathBuf::from).into_iter().collect();
    }
    let mut all = vec![PathBuf::from("gh")];
    if cfg!(windows) {
        // Its place is not in the PATH of what was already open when it was installed
        all.extend(std::env::var_os("ProgramFiles").map(|dir| PathBuf::from(dir).join("GitHub CLI").join("gh.exe")));
    }
    all
}

/// What the user picked at Jisr's icon beside the clock.
#[derive(Clone, Copy)]
pub enum Tray {
    Open,
    Restart,
    /// Every plugin off, or those that went off this way on again.
    Plugins,
    /// The folder with what was written down when something crashed.
    Crashes,
    Quit,
}

/// What Phoenix is started with, besides its own arguments.
pub struct Launch<'a> {
    pub program: PathBuf,
    pub args: &'a [String],
    /// Tells this run's Phoenix from any other.
    pub mark: &'a str,
    /// Jisr's gateway, `127.0.0.1:port`.
    pub gateway: &'a str,
    /// The file with this run's certificate authority.
    pub trust: PathBuf,
    /// Loaded into Phoenix before its own code runs.
    pub libraries: Vec<PathBuf>,
    pub env: Vec<(&'static str, std::ffi::OsString)>,
}
