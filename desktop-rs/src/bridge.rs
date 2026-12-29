//! Turns received packets into a steady stream for the virtual microphone.
//!
//! The network thread only files packets into the jitter buffer; decoding
//! happens in `render`, on the audio thread, when the sound is needed.

use crate::codec::Decoder;
use crate::denoise::Denoiser;
use crate::jitter::{Counters, JitterBuffer, Playout};
use crate::protocol::{FRAME, FRAME_MS, SHARE_STARTING};
use crate::studio::Studio;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Opus invents a convincing 100 ms, then starts to drone.
const MAX_CONCEALED: u32 = 5;
const STATS_WINDOW: Duration = Duration::from_secs(2);

pub enum Frame {
    Pcm(Box<[u8]>),
    Opus(Box<[u8]>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub receiving: bool,
    pub lost: u64,
    pub loss_percent: f64,
    pub jitter_ms: f64,
    pub bitrate_kbps: f64,
    pub buffer_ms: u32,
}

#[derive(Default)]
struct Arrivals {
    recent: VecDeque<(Instant, usize)>,
    jitter_ms: f64,
}

impl Arrivals {
    fn record(&mut self, size: usize, now: Instant) {
        if let Some((last, _)) = self.recent.back() {
            let late = (now - *last).as_secs_f64() * 1000.0 - f64::from(FRAME_MS);
            self.jitter_ms += (late.abs() - self.jitter_ms) / 16.0; // RFC 3550
        }
        self.recent.push_back((now, size));
        self.trim(now);
    }

    fn trim(&mut self, now: Instant) {
        while self.recent.front().is_some_and(|(at, _)| now - *at > STATS_WINDOW) {
            self.recent.pop_front();
        }
    }
}

/// Whether the voice is kept from other apps, and how often that changed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mute {
    pub version: u32,
    pub on: bool,
}

pub struct Bridge {
    mute: Mutex<Mute>,
    incoming: Mutex<JitterBuffer<Frame>>,
    arrivals: Mutex<Arrivals>,
    gain_percent: AtomicU32,
    phone_percent: AtomicU8,
    pub denoise: AtomicBool,
    /// Remove everything but speech, not only steady noise.
    pub voice_only: AtomicBool,
    /// Treat the voice as a studio would.
    pub studio: AtomicBool,
    level: AtomicU32,
    /// How it is going with this computer's sound, for the phone to know.
    pub sharing: AtomicU8,
    /// Set while the microphone is being tested.
    echo: Mutex<Option<Echo>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Default for Bridge {
    fn default() -> Self {
        Self {
            mute: Mutex::default(),
            incoming: Mutex::default(),
            arrivals: Mutex::default(),
            gain_percent: AtomicU32::new(100),
            phone_percent: AtomicU8::new(100),
            denoise: AtomicBool::new(true),
            voice_only: AtomicBool::new(true),
            studio: AtomicBool::new(true),
            sharing: AtomicU8::new(SHARE_STARTING),
            echo: Mutex::default(),
            level: AtomicU32::new(0),
        }
    }
}

impl Bridge {
    pub fn set_gain(&self, percent: u32) {
        self.gain_percent.store(percent.min(500), Relaxed);
    }

    /// Peak of what is being played, 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Relaxed))
    }

    pub fn mute(&self) -> Mute {
        *lock(&self.mute)
    }

    /// The person changed it here.
    pub fn toggle_mute(&self) -> bool {
        let mut mute = lock(&self.mute);
        *mute = Mute { version: mute.version.wrapping_add(1), on: !mute.on };
        mute.on
    }

    /// The phone says how it is there. Returns whether that is news.
    pub fn adopt_mute(&self, theirs: Mute) -> bool {
        let mut mute = lock(&self.mute);
        let newer = theirs.version > mute.version;
        let changed = newer && theirs.on != mute.on;
        if newer {
            *mute = theirs;
        }
        changed
    }

    /// The volume chosen on the phone, already in the sound it sends.
    pub fn set_phone_volume(&self, percent: u8) {
        self.phone_percent.store(percent.clamp(20, 200), Relaxed);
    }

    pub fn phone_volume(&self) -> f32 {
        f32::from(self.phone_percent.load(Relaxed)) / 100.0
    }

    /// What only that phone had chosen.
    pub fn forget_phone(&self) {
        *lock(&self.mute) = Mute::default();
        self.phone_percent.store(100, Relaxed);
    }

    /// A phone just connected: its counter starts over.
    pub fn begin_stream(&self) {
        lock(&self.incoming).reset();
    }

    pub fn push(&self, sequence: u32, frame: Frame) {
        let size = match &frame {
            Frame::Pcm(data) | Frame::Opus(data) => data.len(),
        };
        lock(&self.arrivals).record(size, Instant::now());
        lock(&self.incoming).push(sequence, frame);
    }

    pub fn stats(&self) -> Stats {
        let (pending, counters): (usize, Counters) = {
            let incoming = lock(&self.incoming);
            (incoming.pending(), incoming.counters)
        };
        let mut arrivals = lock(&self.arrivals);
        arrivals.trim(Instant::now());
        let bytes: usize = arrivals.recent.iter().map(|(_, size)| size).sum();
        Stats {
            receiving: !arrivals.recent.is_empty(),
            lost: counters.lost,
            loss_percent: counters.loss_percent(),
            jitter_ms: arrivals.jitter_ms,
            bitrate_kbps: bytes as f64 * 8.0 / 1000.0 / STATS_WINDOW.as_secs_f64(),
            buffer_ms: pending as u32 * FRAME_MS,
        }
    }

    pub fn clear(&self) {
        *lock(&self.incoming) = JitterBuffer::default();
        *lock(&self.arrivals) = Arrivals::default();
        self.forget_phone();
        self.level.store(0, Relaxed);
    }
}

/// What the microphone just said, on its way to the person's own ears.
#[derive(Default)]
struct Echo {
    samples: VecDeque<i16>,
    playing: bool,
}

/// How much is kept at hand, since two sound devices never take turns evenly.
const ECHO_RESERVE: usize = FRAME * 2; // 40 ms
/// The devices' clocks differ, so it would otherwise pile up.
const ECHO_LIMIT: usize = FRAME * 10;

impl Bridge {
    /// Whether to keep the sound for [`Self::hear`].
    pub fn set_echo(&self, on: bool) {
        *lock(&self.echo) = on.then(Echo::default);
    }

    /// The microphone exactly as other apps get it, a moment later.
    pub fn hear(&self, out: &mut [i16]) {
        out.fill(0);
        if let Some(echo) = lock(&self.echo).as_mut() {
            let needed = if echo.playing { out.len() } else { out.len().max(ECHO_RESERVE) };
            echo.playing = echo.samples.len() >= needed;
            if echo.playing {
                for (sample, heard) in out.iter_mut().zip(std::iter::from_fn(|| echo.samples.pop_front())) {
                    *sample = heard;
                }
            }
        }
    }

    fn feed_echo(&self, said: &[i16]) {
        if let Some(echo) = lock(&self.echo).as_mut() {
            echo.samples.extend(said);
            if echo.samples.len() > ECHO_LIMIT.max(said.len() * 2) {
                let extra = echo.samples.len() - ECHO_RESERVE;
                echo.samples.drain(..extra);
            }
        }
    }
}

/// The audio thread's side.
pub struct Renderer {
    decoder: Decoder,
    /// And whether it was made for the voice only.
    denoiser: Option<(bool, Denoiser)>,
    studio: Option<Studio>,
    ready: VecDeque<i16>,
    concealed: u32,
}

impl Renderer {
    pub fn new() -> Result<Self, String> {
        Ok(Self { decoder: Decoder::new()?, denoiser: None, studio: None, ready: VecDeque::new(), concealed: 0 })
    }

    pub fn render(&mut self, bridge: &Bridge, out: &mut [i16]) {
        while self.ready.len() < out.len() {
            let Some(mut pcm) = self.next_frame(bridge) else { break };
            if bridge.denoise.load(Relaxed) {
                let voice_only = bridge.voice_only.load(Relaxed);
                self.denoiser.take_if(|(made_for, _)| *made_for != voice_only);
                let (_, denoiser) = self.denoiser.get_or_insert_with(|| (voice_only, Denoiser::new(voice_only)));
                pcm = denoiser.process(&pcm);
            } else {
                self.denoiser = None;
            }
            if bridge.studio.load(Relaxed) {
                self.studio.get_or_insert_default().process(&mut pcm, bridge.phone_volume());
            } else {
                self.studio = None;
            }
            self.ready.extend(pcm);
        }
        let gain = if bridge.mute().on { 0.0 } else { bridge.gain_percent.load(Relaxed) as f32 / 100.0 };
        let mut peak = 0;
        for sample in out.iter_mut() {
            *sample = louder(self.ready.pop_front().unwrap_or(0), gain);
            peak = peak.max(sample.unsigned_abs());
        }
        bridge.feed_echo(out);
        // Up at once, down over some 200 ms.
        let level = (f32::from(peak) / 32768.0).max(bridge.level() * 0.85);
        bridge.level.store(level.to_bits(), Relaxed);
    }

    /// `None` while there is no stream.
    fn next_frame(&mut self, bridge: &Bridge) -> Option<Vec<i16>> {
        let slot = lock(&bridge.incoming).pop();
        let decoded = match slot {
            Playout::Idle => return None,
            Playout::Missing => None,
            Playout::Frame(frame, following) => self.decode(&frame).map(|pcm| {
                match following.and_then(|frame| self.decode(&frame)) {
                    Some(following) => crossfade(&pcm, &following),
                    None => pcm,
                }
            }),
        };
        if decoded.is_some() {
            self.concealed = 0;
            return decoded;
        }
        self.concealed += 1;
        let guess = if self.concealed <= MAX_CONCEALED { self.decoder.conceal() } else { None };
        Some(guess.unwrap_or_else(|| vec![0; FRAME]))
    }

    fn decode(&mut self, frame: &Frame) -> Option<Vec<i16>> {
        match frame {
            Frame::Opus(data) => self.decoder.decode(data),
            Frame::Pcm(data) if data.len() < 2 => None,
            Frame::Pcm(data) => {
                Some(data.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b)).collect())
            }
        }
    }
}

/// Rounds off what would go past the maximum: cutting it there crackles. The
/// phone does the same with its own volume.
fn louder(sample: i16, gain: f32) -> i16 {
    const KNEE: f32 = 0.8;
    let value = f32::from(sample) / 32768.0 * gain;
    let over = (value.abs() - KNEE) / (1.0 - KNEE);
    if gain <= 1.0 || over <= 0.0 {
        return (value * 32768.0) as i16;
    }
    ((KNEE + (1.0 - KNEE) * over.tanh()).copysign(value) * 32767.0) as i16
}

/// Two consecutive frames in the time of one. Starts like the first and ends
/// like the second, so both neighbours still join without a click.
fn crossfade(first: &[i16], second: &[i16]) -> Vec<i16> {
    let length = first.len().min(second.len());
    let tail = &second[second.len() - length..];
    let last = length.max(2) as f32 - 1.0;
    first[..length]
        .iter()
        .zip(tail)
        .enumerate()
        .map(|(i, (&a, &b))| {
            let fade = i as f32 / last;
            (f32::from(a) * (1.0 - fade) + f32::from(b) * fade) as i16
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm(value: i16) -> Frame {
        Frame::Pcm(value.to_le_bytes().repeat(FRAME).into())
    }

    fn quiet_bridge() -> Bridge {
        let bridge = Bridge::default();
        bridge.denoise.store(false, Relaxed);
        bridge.studio.store(false, Relaxed);
        bridge
    }

    #[test]
    fn plays_what_arrives_then_silence() {
        let bridge = quiet_bridge();
        let mut renderer = Renderer::new().unwrap();
        for n in 0..4 {
            bridge.push(n, pcm(1000));
        }
        let mut out = [1i16; 480];
        for _ in 0..8 {
            renderer.render(&bridge, &mut out);
            assert!(out.iter().all(|&s| s == 1000));
        }
        for _ in 0..200 {
            renderer.render(&bridge, &mut out);
        }
        assert!(out.iter().all(|&s| s == 0));
        assert!(bridge.level() < 0.001);
    }

    #[test]
    fn gain_never_wraps_around() {
        let bridge = quiet_bridge();
        bridge.set_gain(500);
        let mut renderer = Renderer::new().unwrap();
        bridge.push(0, pcm(-20000));
        bridge.push(1, pcm(-20000));
        let mut out = [0i16; 480];
        renderer.render(&bridge, &mut out);
        assert!(out.iter().all(|&s| s < -32_000));
    }

    #[test]
    fn loud_sounds_are_rounded_not_cut() {
        assert_eq!([(1000, 2.0), (-1000, 2.0), (i16::MIN, 1.0), (i16::MAX, 1.0)].map(|(s, g)| louder(s, g)), [2000, -2000, i16::MIN, i16::MAX]);
        let rising: Vec<i16> = (0..=20_000).step_by(1000).map(|sample| louder(sample, 2.0)).collect();
        assert!(rising.windows(2).all(|pair| pair[0] < pair[1]), "still a wave at the top: {rising:?}");
    }

    #[test]
    fn muted_is_silent_at_once_and_goes_on_from_now() {
        let bridge = quiet_bridge();
        let mut renderer = Renderer::new().unwrap();
        let mut out = [1i16; 960];
        for n in 0..30 {
            bridge.push(n, pcm(1000));
            if n == 10 || n == 20 {
                bridge.toggle_mute();
            }
            renderer.render(&bridge, &mut out);
            if n > 2 {
                assert!(out.iter().all(|&s| s == if (10..20).contains(&n) { 0 } else { 1000 }), "{n}");
            }
        }
    }

    #[test]
    fn the_latest_change_of_the_mute_wins() {
        let bridge = Bridge::default();
        assert!(bridge.toggle_mute());
        assert!(!bridge.adopt_mute(Mute { version: 1, on: false }), "no newer than ours");
        assert!(bridge.mute().on);
        assert!(bridge.adopt_mute(Mute { version: 2, on: false }));
        assert!(!bridge.adopt_mute(Mute { version: 3, on: false }), "nothing new to say");
        assert_eq!(bridge.mute(), Mute { version: 3, on: false });
    }

    #[test]
    fn a_test_plays_what_others_hear() {
        let bridge = quiet_bridge();
        bridge.set_gain(200);
        let mut renderer = Renderer::new().unwrap();
        let (mut said, mut heard) = ([0i16; 480], [1i16; 480]);
        bridge.hear(&mut heard);
        assert!(heard.iter().all(|&s| s == 0), "not testing: silence");
        bridge.set_echo(true);
        for n in 0..6 {
            bridge.push(n, pcm(1000));
        }
        for _ in 0..4 {
            renderer.render(&bridge, &mut said);
        }
        bridge.hear(&mut heard);
        assert!(heard.iter().all(|&s| s == 2000), "the volume counts too");
        bridge.set_echo(false);
        bridge.hear(&mut heard);
        assert!(heard.iter().all(|&s| s == 0));
    }

    #[test]
    fn a_slow_speaker_does_not_fall_behind() {
        let bridge = quiet_bridge();
        bridge.set_echo(true);
        for _ in 0..1000 {
            bridge.feed_echo(&[1; 480]);
            assert!(lock(&bridge.echo).as_ref().unwrap().samples.len() <= ECHO_LIMIT);
        }
    }

    #[test]
    fn corrupt_opus_is_hidden() {
        let bridge = quiet_bridge();
        let mut renderer = Renderer::new().unwrap();
        for n in 0..5 {
            bridge.push(n, Frame::Opus(vec![0xff; 7].into()));
        }
        let mut out = [1i16; 480];
        renderer.render(&bridge, &mut out);
        assert!(out.iter().all(|&s| s == 0));
    }

    #[test]
    fn crossfade_joins_both_neighbours() {
        let mixed = crossfade(&[0; 960], &[1000; 960]);
        assert_eq!((mixed[0], mixed[959], mixed.len()), (0, 1000, 960));
    }
}
