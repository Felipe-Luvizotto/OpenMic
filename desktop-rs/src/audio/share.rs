//! This computer's sound for the phone, on Windows and macOS.

use super::flow::Flow;
use super::SpeakerPackets;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
#[path = "share_macos.rs"]
mod system;
#[cfg(windows)]
#[path = "share_windows.rs"]
mod system;

pub use system::{can_share, clean_up};

/// Sends what this computer plays, except OpenMic itself, to the phone.
pub struct Speaker {
    stopping: Arc<AtomicBool>,
    recording: Shared,
}

/// Empty until the system lets it start.
type Shared = Arc<Mutex<Option<system::Recording>>>;

fn lock(recording: &Shared) -> MutexGuard<'_, Option<system::Recording>> {
    recording.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Speaker {
    /// Doesn't wait: macOS first asks the person for permission.
    pub fn start(
        speakers_too: bool,
        send: impl Fn(&[u8]) + Send + 'static,
        on_lost: impl FnOnce(String) + Send + 'static,
    ) -> Result<Self, String> {
        let flow = Arc::new(Flow::new(Instant::now()));
        let recording = Shared::default();
        let mut packets = SpeakerPackets::new()?;
        let stopping = Arc::new(AtomicBool::new(false));
        let (stop, started) = (stopping.clone(), recording.clone());
        std::thread::Builder::new()
            .name("openmic-speaker".into())
            .spawn(move || {
                match system::Recording::start(flow.clone(), !speakers_too) {
                    Err(error) => {
                        if !stop.load(Relaxed) {
                            on_lost(error);
                        }
                        return;
                    }
                    Ok(recording) => {
                        let mut started = lock(&started);
                        if stop.load(Relaxed) {
                            return; // which ends the recording too
                        }
                        *started = Some(recording);
                    }
                }
                while !stop.load(Relaxed) {
                    if let Some(error) = flow.take_error() {
                        return on_lost(error);
                    }
                    while let Some(frame) = flow.next(Instant::now()) {
                        packets.send(&frame, &send);
                    }
                    std::thread::sleep(Duration::from_millis(4));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { stopping, recording })
    }

    /// Whether the sound now comes out of another device, such as headphones
    /// that were just connected.
    pub fn is_outdated(&self) -> bool {
        lock(&self.recording).as_ref().is_some_and(system::Recording::is_outdated)
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stopping.store(true, Relaxed);
        // Here, not in the thread: the program may be about to end, and the
        // speakers have to be turned back on.
        *lock(&self.recording) = None;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::codec::Decoder;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::f32::consts::TAU;
    use std::process::{Command, Stdio};
    use std::sync::mpsc::channel;

    const OTHERS_HZ: f32 = 1000.0;
    const OURS_HZ: f32 = 600.0;

    /// How loud one pitch is, from 0 to 1.
    fn loudness(samples: &[i16], hz: f32) -> f32 {
        let (mut sin, mut cos) = (0.0, 0.0);
        for (n, sample) in samples.iter().enumerate() {
            let angle = TAU * hz * (n % 48_000) as f32 / 48_000.0;
            sin += f32::from(*sample) / 32768.0 * angle.sin();
            cos += f32::from(*sample) / 32768.0 * angle.cos();
        }
        2.0 * (sin * sin + cos * cos).sqrt() / samples.len().max(1) as f32
    }

    /// A program of the system playing a tone, for as long as this exists.
    struct Player {
        child: std::process::Child,
        wave: std::path::PathBuf,
    }

    impl Drop for Player {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.wave);
            let _ = self.child.kill();
            let _ = self.child.wait();
            std::thread::sleep(Duration::from_secs(1)); // to notice the file is gone
        }
    }

    fn other_program() -> Player {
        let data: Vec<u8> = (0..48_000 * 20)
            .flat_map(|n| (((TAU * OTHERS_HZ * (n % 48_000) as f32 / 48_000.0).sin() * 9000.0) as i16).to_le_bytes())
            .collect();
        let mut wave = b"RIFF".to_vec();
        wave.extend((36 + data.len() as u32).to_le_bytes());
        wave.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wave.extend(48_000u32.to_le_bytes());
        wave.extend(96_000u32.to_le_bytes());
        wave.extend(b"\x02\0\x10\0data");
        wave.extend((data.len() as u32).to_le_bytes());
        wave.extend(data);
        let path = std::env::temp_dir().join(format!("openmic-tone-{:?}.wav", std::thread::current().id()));
        std::fs::write(&path, wave).unwrap();
        let mut command = if cfg!(windows) {
            // Through one that ends at once: Windows leaves out not only this
            // program but whatever it opened.
            let mut command = Command::new("cmd");
            command.args(["/c", "start", "/b", "powershell", "-NoProfile", "-Command"]);
            let file = path.display();
            command.arg(format!(
                "(New-Object Media.SoundPlayer '{file}').PlayLooping(); while (Test-Path '{file}') {{ Start-Sleep -m 100 }}"
            ));
            command
        } else {
            let mut command = Command::new("afplay");
            command.arg(&path);
            command
        };
        Player { child: command.stdout(Stdio::null()).spawn().unwrap(), wave: path }
    }

    /// Our own sound, which must stay out.
    fn own_sound() -> cpal::Stream {
        let speakers = cpal::default_host().default_output_device().unwrap();
        let config = speakers.default_output_config().unwrap();
        let (rate, channels) = (config.sample_rate() as f32, config.channels() as usize);
        let mut n = 0u32;
        let stream = speakers
            .build_output_stream(
                config.into(),
                move |out: &mut [f32], _| {
                    for frame in out.chunks_mut(channels) {
                        frame.fill((TAU * OURS_HZ * (n % rate as u32) as f32 / rate).sin() * 0.3);
                        n += 1;
                    }
                },
                |error| eprintln!("{error}"),
                None,
            )
            .unwrap();
        stream.play().unwrap();
        stream
    }

    /// The tests share the speakers.
    pub static SPEAKERS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// How loud other programs and this one are in what the phone would get.
    pub fn heard(seconds: u64) -> (f32, f32) {
        let _ours = own_sound();
        let _player = other_program();
        let (sender, packets) = channel();
        let speaker = Speaker::start(
            true,
            move |packet: &[u8]| {
                let _ = sender.send((Instant::now(), packet.to_vec()));
            },
            |error| panic!("{error}"),
        )
        .expect("could not record");
        let start = Instant::now();
        let mut decoder = Decoder::new().unwrap();
        let (mut heard, mut next, mut best) = (Vec::new(), 0, (0.0, 0.0));
        while start.elapsed() < Duration::from_secs(seconds) {
            let Ok((_, packet)) = packets.recv_timeout(Duration::from_secs(10)) else { panic!("no packets") };
            let sequence = u32::from_be_bytes(packet[1..5].try_into().unwrap());
            if sequence != next {
                continue; // the second copy
            }
            next += 1;
            heard.extend(decoder.decode(&packet[5..]).unwrap());
            if heard.len() >= 48_000 {
                best = (loudness(&heard, OTHERS_HZ), loudness(&heard, OURS_HZ));
                eprintln!("others {:.3}, ours {:.3}, {next} frames in {:?}", best.0, best.1, start.elapsed());
                if best.0 > 0.1 {
                    break;
                }
                heard.clear();
            }
        }
        drop(speaker);
        best
    }

    #[test]
    fn other_programs_are_heard_and_this_one_is_not() {
        if std::env::var_os("OPENMIC_TEST_CABLE").is_none() {
            return eprintln!("skipped: set OPENMIC_TEST_CABLE with a virtual cable installed");
        }
        let _alone = SPEAKERS.lock().unwrap_or_else(|e| e.into_inner());
        assert!(can_share());
        let (others, ours) = heard(15);
        assert!(others > 0.1, "the other program was not heard: {others}");
        assert!(ours < 0.01, "this program heard itself: {ours}");
    }
}
