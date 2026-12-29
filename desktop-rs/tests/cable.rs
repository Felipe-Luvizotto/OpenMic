//! What is played reaches the microphone other apps record from, through a
//! real virtual cable. Needs one installed, so only runs when asked to.
#![cfg(not(target_os = "linux"))]

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use openmic::audio::{listeners, Output};
use openmic::bridge::{Bridge, Frame};
use std::f32::consts::TAU;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HZ: f32 = 440.0;

/// How much of the sound is the tone, from 0 to 1.
fn purity(samples: &[f32], rate: f32) -> f32 {
    let (mut sin, mut cos, mut power) = (0.0, 0.0, 0.0);
    for (n, sample) in samples.iter().enumerate() {
        let angle = TAU * HZ * n as f32 / rate;
        sin += sample * angle.sin();
        cos += sample * angle.cos();
        power += sample * sample;
    }
    if power < samples.len() as f32 * 1e-4 {
        return 0.0; // silence
    }
    2.0 * (sin * sin + cos * cos) / (power * samples.len() as f32)
}

#[test]
fn a_tone_reaches_the_microphone() {
    if std::env::var_os("OPENMIC_TEST_CABLE").is_none() {
        return eprintln!("skipped: set OPENMIC_TEST_CABLE with a virtual cable installed");
    }
    let bridge = Arc::new(Bridge::default());
    bridge.denoise.store(false, Relaxed);
    bridge.studio.store(false, Relaxed);
    let output = Output::start(bridge.clone(), |error| panic!("{error}")).expect("could not play");

    let microphone = cpal::default_host()
        .input_devices()
        .unwrap()
        .find(|device| device.description().is_ok_and(|d| d.name().starts_with(output.microphone)))
        .expect("no microphone");
    let config = microphone.default_input_config().unwrap();
    let (rate, channels) = (config.sample_rate() as f32, config.channels() as usize);
    let (heard, listen) = channel();
    let stream = microphone
        .build_input_stream(
            config.into(),
            move |data: &[f32], _| {
                let _ = heard.send(data.iter().step_by(channels).copied().collect::<Vec<_>>());
            },
            |error| eprintln!("{error}"),
            None,
        )
        .unwrap();
    stream.play().unwrap();

    let (start, mut sent, mut recorded) = (Instant::now(), 0u32, Vec::new());
    while start.elapsed() < Duration::from_secs(15) {
        while u128::from(sent) * 20 < start.elapsed().as_millis() + 60 {
            let pcm = (0..960).flat_map(|n| {
                // A whole number of waves per second, so the angle can restart.
                let t = ((sent * 960 + n) % 48_000) as f32 / 48_000.0;
                (((TAU * HZ * t).sin() * 8000.0) as i16).to_le_bytes()
            });
            bridge.push(sent, Frame::Pcm(pcm.collect::<Vec<u8>>().into()));
            sent += 1;
        }
        match listen.recv_timeout(Duration::from_millis(5)) {
            Ok(more) => recorded.extend(more),
            Err(RecvTimeoutError::Timeout) => {}
            Err(error) => panic!("{error}"),
        }
        let piece = rate as usize / 2;
        if recorded.len() >= piece {
            if purity(&recorded[recorded.len() - piece..], rate) > 0.9 {
                let found = listeners(output.microphone).expect("this system can tell who is listening");
                assert!(found.iter().any(|listener| listener.ours), "this test is listening: {found:?}");
                return eprintln!("{found:?}");
            }
            recorded.clear();
        }
    }
    panic!("the tone never reached the microphone");
}
