//! Where the phone's sound goes so that other apps see a microphone.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(target_os = "linux"))]
mod cable;
#[cfg(not(target_os = "linux"))]
pub use cable::*;

#[cfg(any(not(target_os = "linux"), test))]
#[allow(dead_code)] // each system uses only a part of it
mod flow;
#[cfg(not(target_os = "linux"))]
mod share;
#[cfg(not(target_os = "linux"))]
pub use share::{can_share, clean_up, Speaker};

mod listeners;
pub use listeners::{listeners, Listener};

#[derive(Debug, PartialEq)]
pub enum Failure {
    /// Windows and macOS need a virtual cable, and none is installed.
    CableMissing,
    Other(String),
}

/// What the phone plays, packed and ready to send. Every packet goes twice,
/// the copy together with the next one, as the phone does with the voice.
struct SpeakerPackets {
    encoder: crate::codec::Encoder,
    sequence: u32,
    previous: Option<Vec<u8>>,
}

impl SpeakerPackets {
    fn new() -> Result<Self, String> {
        Ok(Self { encoder: crate::codec::Encoder::new()?, sequence: 0, previous: None })
    }

    fn send(&mut self, pcm: &[i16; crate::protocol::FRAME * 2], send: impl Fn(&[u8])) {
        let Some(frame) = self.encoder.encode(pcm) else { return };
        let packet = crate::protocol::speaker(self.sequence, &frame);
        self.sequence = self.sequence.wrapping_add(1);
        send(&packet);
        if let Some(previous) = self.previous.replace(packet) {
            send(&previous);
        }
    }
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self::Other(error)
    }
}
