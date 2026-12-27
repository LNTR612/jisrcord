//! Everything that differs between Linux and Windows. Both sides have the same functions.
#[cfg(unix)]
#[path = "os/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "os/windows.rs"]
mod system;

pub use system::*;

use std::path::PathBuf;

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
