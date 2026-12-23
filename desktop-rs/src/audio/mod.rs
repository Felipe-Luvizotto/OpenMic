//! Where the phone's sound goes so that other apps see a microphone.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(target_os = "linux"))]
mod cable;
#[cfg(not(target_os = "linux"))]
pub use cable::*;

mod listeners;
pub use listeners::{listeners, Listener};

#[derive(Debug, PartialEq)]
pub enum Failure {
    /// Windows and macOS need a virtual cable, and none is installed.
    CableMissing,
    Other(String),
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self::Other(error)
    }
}
