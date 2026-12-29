//! Noise reduction that keeps only the voice, with RNNoise.
//!
//! The full RNNoise is a library next to the program. The small, older model
//! built into the program stands in for it when it is missing: it handles
//! steady noise, but lets typing through.

use libloading::Library;
use nnnoiseless::DenoiseState;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::PathBuf;

const STEP: usize = 480;

#[cfg(target_os = "linux")]
const LIBRARY: &str = "librnnoise.so";
#[cfg(target_os = "macos")]
const LIBRARY: &str = "librnnoise.dylib";
#[cfg(windows)]
const LIBRARY: &str = "rnnoise.dll";

fn library_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENMIC_RNNOISE") {
        return Some(path.into());
    }
    let folder = std::env::current_exe().ok()?.canonicalize().ok()?.parent()?.to_owned();
    [folder.join(LIBRARY), folder.join("../lib/openmic").join(LIBRARY)].into_iter().find(|p| p.exists())
}

struct Full {
    state: *mut c_void,
    process: unsafe extern "C" fn(*mut c_void, *mut f32, *const f32) -> f32,
    destroy: unsafe extern "C" fn(*mut c_void),
    _library: Library,
}

// Safety: a state may move between threads, as long as one uses it at a time.
unsafe impl Send for Full {}

impl Full {
    fn load() -> Option<Self> {
        // Safety: these are the declarations in rnnoise.h.
        unsafe {
            let library = Library::new(library_path()?).ok()?;
            let size = *library.get::<unsafe extern "C" fn() -> i32>(b"rnnoise_get_frame_size\0").ok()?;
            let create = *library
                .get::<unsafe extern "C" fn(*const c_void) -> *mut c_void>(b"rnnoise_create\0")
                .ok()?;
            let process = *library.get(b"rnnoise_process_frame\0").ok()?;
            let destroy = *library.get(b"rnnoise_destroy\0").ok()?;
            if size() != STEP as i32 {
                return None;
            }
            let state = create(std::ptr::null());
            (!state.is_null()).then_some(Self { state, process, destroy, _library: library })
        }
    }
}

impl Drop for Full {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.state) }
    }
}

enum Model {
    Full(Full),
    Small(Box<DenoiseState<'static>>),
}

pub struct Denoiser {
    model: Model,
    /// Samples waiting for a whole step.
    waiting: Vec<f32>,
    /// The original, on its way to meet its clean self.
    original: VecDeque<f32>,
    /// Whether somebody is talking, from 0 to 1, without jumps.
    talking: f32,
    /// How loud the voice and the pauses have been, as power.
    voice: f32,
    noise: f32,
    share: f32,
}

/// How much of the original goes back in under a voice, which hides the noise
/// in it, as the model alone also scrapes off some of the voice: from this in
/// a noisy place...
const LEAST_ORIGINAL: f32 = 0.06;
/// ...to this in a quiet one, where there is little to take out.
const MOST_ORIGINAL: f32 = 0.5;
/// How far the noise is below the voice in each, in dB.
const NOISY: f32 = 15.0;
const QUIET: f32 = 40.0;

impl Denoiser {
    /// `voice_only` asks for the full model; the small one is gentler.
    pub fn new(voice_only: bool) -> Self {
        let full = if voice_only { Full::load() } else { None };
        let model = full.map_or_else(|| Model::Small(DenoiseState::new()), Model::Full);
        // How late each model is.
        let late = if matches!(model, Model::Full(_)) { STEP * 2 } else { STEP };
        let original = VecDeque::from(vec![0.0; late]);
        Self { model, waiting: Vec::with_capacity(STEP * 4), original, talking: 0.0, voice: 0.0, noise: 0.0, share: LEAST_ORIGINAL }
    }

    pub fn is_full(&self) -> bool {
        matches!(self.model, Model::Full(_))
    }

    pub fn process(&mut self, pcm: &[i16]) -> Vec<i16> {
        self.waiting.extend(pcm.iter().map(|&s| f32::from(s)));
        let mut clean = Vec::with_capacity(pcm.len() + STEP);
        let mut out = [0f32; STEP];
        let whole = self.waiting.len() / STEP * STEP;
        for step in self.waiting[..whole].as_chunks::<STEP>().0 {
            let voice = match &mut self.model {
                // Safety: both sides are STEP samples long.
                Model::Full(full) => unsafe {
                    (full.process)(full.state, out.as_mut_ptr(), step.as_ptr())
                },
                Model::Small(state) => state.process_frame(&mut out, step),
            };
            self.original.extend(step);
            let before = self.talking;
            // At once when a word starts, slowly when it ends.
            self.talking += (voice - before) * if voice > before { 0.6 } else { 0.12 };
            let power = step.iter().map(|s| s * s).sum::<f32>() / STEP as f32;
            if voice > 0.8 {
                self.voice += (power - self.voice) * 0.01; // 1 s
            } else if self.talking < 0.1 {
                // Typing counts: quick to notice, slow to forget.
                self.noise += (power - self.noise) * if power > self.noise { 0.1 } else { 0.004 };
            }
            let before = before * self.share;
            let below = 10.0 * ((self.voice + 1.0) / (self.noise + 1.0)).log10();
            let quiet = ((below - NOISY) / (QUIET - NOISY)).clamp(0.0, 1.0);
            let share = LEAST_ORIGINAL * (MOST_ORIGINAL / LEAST_ORIGINAL).powf(quiet);
            self.share += (share - self.share) * 0.02;
            let change = (self.talking * self.share - before) / STEP as f32;
            for (i, (sample, original)) in out.iter().zip(self.original.drain(..STEP)).enumerate() {
                let share = before + change * i as f32;
                clean.push((sample + (original - sample) * share) as i16); // `as` saturates
            }
        }
        self.waiting.drain(..whole);
        clean
    }
}
