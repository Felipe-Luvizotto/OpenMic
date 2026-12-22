//! Noise reduction that keeps only the voice, with RNNoise.
//!
//! The full RNNoise is a library next to the program. The small, older model
//! built into the program stands in for it when it is missing: it handles
//! steady noise, but lets typing through.

use libloading::Library;
use nnnoiseless::DenoiseState;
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
}

impl Denoiser {
    /// `voice_only` asks for the full model; the small one is gentler.
    pub fn new(voice_only: bool) -> Self {
        let full = if voice_only { Full::load() } else { None };
        let model = full.map_or_else(|| Model::Small(DenoiseState::new()), Model::Full);
        Self { model, waiting: Vec::with_capacity(STEP * 4) }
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
            match &mut self.model {
                // Safety: both sides are STEP samples long.
                Model::Full(full) => unsafe {
                    (full.process)(full.state, out.as_mut_ptr(), step.as_ptr());
                },
                Model::Small(state) => {
                    state.process_frame(&mut out, step);
                }
            }
            clean.extend(out.iter().map(|&s| s as i16)); // `as` saturates
        }
        self.waiting.drain(..whole);
        clean
    }
}
