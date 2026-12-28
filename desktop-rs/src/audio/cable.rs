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

/// Whether what plays there comes out of a microphone.
#[cfg(windows)]
pub(super) fn is_cable(name: &str) -> bool {
    choose(&[name.to_owned()]).is_some()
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

/// Plays the microphone on this computer's speakers, to test it.
pub struct Monitor {
    bridge: Arc<Bridge>,
    _stream: cpal::Stream,
}

impl Monitor {
    pub fn start(bridge: Arc<Bridge>, on_lost: impl FnOnce(String) + Send + 'static) -> Result<Self, String> {
        let text = |error: cpal::Error| error.to_string();
        let speakers = cpal::default_host().default_output_device().ok_or("no speakers")?;
        let name = speakers.description().map_err(text)?.name().to_owned();
        // It would go back into the microphone, round and round.
        if choose(std::slice::from_ref(&name)).is_some() {
            return Err(format!("{name} is the default output"));
        }
        // In the speakers' own rate: changing it would disturb other apps.
        let usual = speakers.default_output_config().map_err(text)?;
        let config =
            StreamConfig { channels: 2, sample_rate: usual.sample_rate(), buffer_size: BufferSize::Default };
        let mut stretch = Stretch::new(usual.sample_rate());
        let source = bridge.clone();
        let mut on_lost = Some(on_lost);
        let stream = speakers
            .build_output_stream(
                config,
                move |out: &mut [i16], _| {
                    for pair in out.as_chunks_mut::<2>().0 {
                        *pair = [stretch.next(|more| source.hear(more)); 2];
                    }
                },
                move |error| match error.kind() {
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
        bridge.set_echo(true);
        stream.play().map_err(text)?;
        Ok(Self { bridge, _stream: stream })
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.bridge.set_echo(false);
    }
}

/// Says by ear that the microphone was muted, or no longer is.
pub fn play_chime(muted: bool) {
    std::thread::spawn(move || {
        let speakers = cpal::default_host().default_output_device()?;
        // It would go into the microphone.
        if choose(&[speakers.description().ok()?.name().to_owned()]).is_some() {
            return None;
        }
        let rate = speakers.default_output_config().ok()?.sample_rate();
        let config = StreamConfig { channels: 2, sample_rate: rate, buffer_size: BufferSize::Default };
        let mut stretch = Stretch::new(rate);
        let samples = std::cell::RefCell::new(super::chime(muted).into_iter());
        let stream = speakers
            .build_output_stream(
                config,
                move |out: &mut [i16], _| {
                    let refill = |more: &mut [i16]| {
                        let mut samples = samples.borrow_mut();
                        more.iter_mut().for_each(|sample| *sample = samples.next().unwrap_or(0));
                    };
                    for pair in out.as_chunks_mut::<2>().0 {
                        *pair = [stretch.next(refill); 2];
                    }
                },
                |_| {},
                None,
            )
            .ok()?;
        stream.play().ok()?;
        std::thread::sleep(std::time::Duration::from_millis(400));
        Some(())
    });
}

/// Turns the app's sample rate into another, in straight lines between
/// samples, which is plenty to check a voice.
struct Stretch {
    step: f32,
    at: f32,
    last: f32,
    piece: [i16; 240],
    next: usize,
}

impl Stretch {
    fn new(rate: u32) -> Self {
        Self { step: SAMPLE_RATE as f32 / rate as f32, at: 0.0, last: 0.0, piece: [0; 240], next: 240 }
    }

    fn next(&mut self, refill: impl Fn(&mut [i16])) -> i16 {
        if self.next == self.piece.len() {
            refill(&mut self.piece);
            self.next = 0;
        }
        let ahead = f32::from(self.piece[self.next]);
        let value = self.last + (ahead - self.last) * self.at;
        self.at += self.step;
        while self.at >= 1.0 {
            self.at -= 1.0;
            self.last = f32::from(self.piece[self.next]);
            self.next += 1;
            if self.next == self.piece.len() {
                refill(&mut self.piece);
                self.next = 0;
            }
        }
        value as i16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretching_keeps_the_shape() {
        let from = std::cell::Cell::new(0i16);
        let ramp = |piece: &mut [i16]| {
            piece.iter_mut().for_each(|sample| {
                *sample = from.get();
                from.set(from.get() + 1);
            });
        };
        let mut stretch = Stretch::new(44_100);
        let out: Vec<i16> = (0..4410).map(|_| stretch.next(ramp)).collect();
        assert!(out.windows(2).all(|pair| (0..=2).contains(&(pair[1] - pair[0]))));
        assert!((i32::from(out[4409]) - 4800).abs() < 5, "{}", out[4409]);
    }

    #[test]
    fn the_preferred_cable_wins() {
        let names = ["Speakers", "BlackHole 2ch", "CABLE Input (VB-Audio Virtual Cable)"].map(String::from);
        assert_eq!(choose(&names), Some((2, "CABLE Output")));
        assert_eq!(choose(&names[..2]), Some((1, "BlackHole 2ch")));
        assert_eq!(choose(&names[..1]), None);
    }
}
