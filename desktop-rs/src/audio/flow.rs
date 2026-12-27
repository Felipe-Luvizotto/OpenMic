//! Turns what a recording hands over, in pieces and only while something
//! plays, into the steady 20 ms frames the phone expects.

use crate::protocol::{FRAME, SAMPLE_RATE};
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub type Stereo = [i16; FRAME * 2];

const PERIOD: Duration = Duration::from_millis(20);
/// Recordings come in pieces of some 10 ms: longer without one is silence.
const STARVED: Duration = Duration::from_millis(30);
/// The computer was busy, or slept: the rest would only be delay.
const MAX_WAITING: usize = FRAME * 2 * 10;

struct Inner {
    samples: VecDeque<i16>,
    heard: Instant,
    due: Instant,
    error: Option<String>,
}

/// Between the thread that records and the one that sends.
pub struct Flow(Mutex<Inner>);

impl Flow {
    pub fn new(now: Instant) -> Self {
        Self(Mutex::new(Inner { samples: VecDeque::new(), heard: now, due: now + PERIOD, error: None }))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Left and right taking turns.
    pub fn push(&self, samples: impl IntoIterator<Item = i16>, now: Instant) {
        let mut inner = self.lock();
        inner.samples.extend(samples);
        inner.heard = now;
        if inner.samples.len() > MAX_WAITING {
            let extra = (inner.samples.len() - FRAME * 2) & !1;
            inner.samples.drain(..extra);
        }
    }

    pub fn fail(&self, error: String) {
        self.lock().error.get_or_insert(error);
    }

    pub fn take_error(&self) -> Option<String> {
        self.lock().error.take()
    }

    /// The next frame, once it is time: what was recorded, or silence.
    pub fn next(&self, now: Instant) -> Option<Stereo> {
        let mut inner = self.lock();
        let full = inner.samples.len() >= FRAME * 2;
        let silent = now.saturating_duration_since(inner.heard) > STARVED && now > inner.due + STARVED;
        if !full && !silent {
            return None;
        }
        let mut frame = [0; FRAME * 2];
        let ready = inner.samples.len().min(frame.len());
        for (sample, recorded) in frame.iter_mut().zip(inner.samples.drain(..ready)) {
            *sample = recorded;
        }
        // Never ahead of time, whatever the recording's own clock says.
        inner.due = (inner.due + PERIOD).min(now + PERIOD);
        Some(frame)
    }
}

/// Turns another sample rate into ours, well enough for music.
pub struct Resampler {
    /// Input samples per output sample.
    step: f64,
    /// Where the next output falls, counted from the start of `history`.
    at: f64,
    history: VecDeque<[f32; 2]>,
    table: Vec<f32>,
}

/// Input samples on each side of an output.
const REACH: usize = 12;
const PHASES: usize = 256;

impl Resampler {
    pub fn new(rate: f64) -> Self {
        let step = rate / f64::from(SAMPLE_RATE);
        // Nothing above what the slower of the two can carry.
        let cutoff = (1.0 / step).min(1.0) as f32 * 0.95;
        let table = (0..=PHASES)
            .flat_map(|phase| {
                let between = phase as f32 / PHASES as f32;
                let taps: Vec<f32> = (0..REACH * 2)
                    .map(|tap| {
                        let x = tap as f32 - (REACH as f32 - 1.0) - between;
                        let wave = if x.abs() < 1e-6 { 1.0 } else { (PI * x * cutoff).sin() / (PI * x * cutoff) };
                        wave * (0.5 + 0.5 * (PI * x / (REACH as f32 + 1.0)).cos())
                    })
                    .collect();
                let sum: f32 = taps.iter().sum();
                taps.into_iter().map(move |tap| tap / sum)
            })
            .collect();
        Self { step, at: 0.0, history: VecDeque::from(vec![[0.0; 2]; REACH - 1]), table }
    }

    /// Left and right taking turns, both ways.
    pub fn process(&mut self, input: impl IntoIterator<Item = [f32; 2]>, out: &mut Vec<i16>) {
        self.history.extend(input);
        while self.at as usize + REACH * 2 <= self.history.len() {
            let start = self.at as usize;
            let phase = ((self.at - start as f64) * PHASES as f64).round() as usize;
            let taps = &self.table[phase * REACH * 2..][..REACH * 2];
            let mut mixed = [0.0; 2];
            for (tap, sample) in taps.iter().zip(self.history.range(start..)) {
                mixed[0] += tap * sample[0];
                mixed[1] += tap * sample[1];
            }
            out.extend(mixed.map(|value| (value * 32767.0) as i16)); // `as` stops at the maximum
            self.at += self.step;
        }
        let used = self.at as usize;
        self.history.drain(..used.min(self.history.len()));
        self.at -= used as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn silence_fills_in_while_nothing_plays_and_never_interrupts() {
        let start = Instant::now();
        let flow = Flow::new(start);
        let (mut frames, mut broken) = (0, 0);
        // 1 s of nothing, 2 s of sound in uneven pieces, 1 s of nothing.
        for ms in 0..4000u32 {
            let now = start + MS * ms;
            let playing = (1000..3000).contains(&ms);
            let late = u32::from(ms / 10 % 3 == 0) * 7;
            if playing && ms % 10 == late {
                flow.push([1000; 960], now);
            }
            while let Some(frame) = flow.next(now) {
                frames += 1;
                broken += u32::from(frame.contains(&0) && frame.contains(&1000));
            }
        }
        assert!((196..=201).contains(&frames), "{frames} frames in 4 s");
        assert!(broken <= 2, "only where the sound starts and stops: {broken}");
    }

    #[test]
    fn a_long_pause_leaves_no_delay() {
        let start = Instant::now();
        let flow = Flow::new(start);
        for _ in 0..100 {
            flow.push([1; 960], start);
        }
        let mut waiting = 0;
        while flow.next(start).is_some() {
            waiting += 1;
        }
        assert!(waiting <= 10, "{waiting}");
    }

    #[test]
    fn another_rate_keeps_pitch_length_and_loudness() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let mut resampler = Resampler::new(rate);
            let mut out = Vec::new();
            let mut wave = (0..rate as usize).map(|n| {
                let value = (2.0 * std::f64::consts::PI * 1000.0 * n as f64 / rate).sin() as f32 * 0.5;
                [value, -value]
            });
            loop {
                let piece: Vec<_> = wave.by_ref().take(441).collect();
                if piece.is_empty() {
                    break;
                }
                resampler.process(piece, &mut out);
            }
            let left: Vec<f32> = out.chunks(2).map(|pair| f32::from(pair[0]) / 32767.0).collect();
            assert!((left.len() as i32 - 48_000).abs() < 40, "{rate}: {}", left.len());
            assert!(out.chunks(2).all(|pair| (pair[0] + pair[1]).abs() <= 1), "the sides stay apart");
            let middle = &left[1000..46_000];
            let (mut sin, mut cos, mut power) = (0.0, 0.0, 0.0);
            for (n, sample) in middle.iter().enumerate() {
                let angle = 2.0 * std::f64::consts::PI * 1000.0 * n as f64 / 48_000.0;
                sin += f64::from(*sample) * angle.sin();
                cos += f64::from(*sample) * angle.cos();
                power += f64::from(*sample).powi(2);
            }
            let purity = 2.0 * (sin * sin + cos * cos) / (power * middle.len() as f64);
            assert!(purity > 0.9999, "{rate}: {purity}");
            let loudness = (2.0 * power / middle.len() as f64).sqrt();
            assert!((loudness - 0.5).abs() < 0.01, "{rate}: {loudness}");
        }
    }
}
