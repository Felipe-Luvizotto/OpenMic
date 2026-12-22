//! Virtual microphone on Windows and macOS, through a virtual audio cable.
//!
//! Neither system lets a normal program create an audio device: that takes a
//! signed driver. A "cable" driver provides a playback device whose sound
//! comes back out of a matching recording device, so playing the phone's
//! audio into one end makes the other a microphone any app can pick.

use super::Failure;
use crate::bridge::{Bridge, Renderer};
use crate::protocol::SAMPLE_RATE;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, StreamConfig};
use std::sync::Arc;

/// Their licences don't allow shipping them with OpenMic, so the user
/// installs one, once.
pub const CABLE_URL: &str =
    if cfg!(windows) { "https://vb-audio.com/Cable/" } else { "https://existential.audio/blackhole/" };

/// What OpenMic plays into, and what other apps should record from. Playback
/// names are matched by their start: Windows appends the driver's name.
const CABLES: [(&str, &str); 4] = [
    ("CABLE Input", "CABLE Output"),
    ("BlackHole 2ch", "BlackHole 2ch"),
    ("VB-Cable", "VB-Cable"),
    ("BlackHole 16ch", "BlackHole 16ch"),
];

/// The preferred cable among the devices with these names.
fn choose(names: &[String]) -> Option<(usize, &'static str)> {
    CABLES.iter().find_map(|(playback, microphone)| {
        names.iter().position(|name| name.starts_with(playback)).map(|index| (index, *microphone))
    })
}

pub struct Output {
    _stream: cpal::Stream,
    /// The device to pick in other apps.
    pub microphone: &'static str,
}

impl Output {
    pub fn start(bridge: Arc<Bridge>, on_lost: impl FnOnce(String) + Send + 'static) -> Result<Self, Failure> {
        let text = |error: cpal::Error| error.to_string();
        let devices: Vec<_> = cpal::default_host().output_devices().map_err(text)?.collect();
        let names: Vec<String> =
            devices.iter().map(|d| d.description().map_or(String::new(), |d| d.name().to_owned())).collect();
        let (index, microphone) = choose(&names).ok_or(Failure::CableMissing)?;

        let mut renderer = Renderer::new()?;
        let mut mono = Vec::new();
        let mut on_lost = Some(on_lost);
        // Both sides: some apps only listen to one of them.
        let config = StreamConfig { channels: 2, sample_rate: SAMPLE_RATE, buffer_size: BufferSize::Default };
        let stream = devices[index]
            .build_output_stream(
                config,
                move |out: &mut [i16], _| {
                    mono.resize(out.len() / 2, 0);
                    renderer.render(&bridge, &mut mono);
                    for (pair, sample) in out.as_chunks_mut::<2>().0.iter_mut().zip(&mono) {
                        *pair = [*sample; 2];
                    }
                },
                move |error| match error.kind() {
                    // The stream goes on by itself after these.
                    ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
                    _ => {
                        if let Some(on_lost) = on_lost.take() {
                            on_lost(error.to_string());
                        }
                    }
                },
                None,
            )
            .map_err(text)?;
        stream.play().map_err(text)?;
        Ok(Self { _stream: stream, microphone })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preferred_cable_wins() {
        let names = ["Speakers", "BlackHole 2ch", "CABLE Input (VB-Audio Virtual Cable)"].map(String::from);
        assert_eq!(choose(&names), Some((2, "CABLE Output")));
        assert_eq!(choose(&names[..2]), Some((1, "BlackHole 2ch")));
        assert_eq!(choose(&names[..1]), None);
    }
}
