//! Virtual microphone through PulseAudio, or PipeWire speaking its language:
//! a silent playback device takes the sound, and a recording device made from
//! it is what other apps pick.

use super::Failure;
use crate::bridge::{Bridge, Renderer};
use crate::protocol::SAMPLE_RATE;
use libloading::Library;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::thread::JoinHandle;

const SINK: &str = "OpenMicSink";
/// Only Windows and macOS need a virtual cable.
pub const CABLE_URL: &str = "";
const MICROPHONE: &str = "OpenMic_Microphone";
/// Below some 20 ms a busy computer starts to skip.
const LATENCY_MS: u32 = 20;
const CHUNK_MS: u32 = 10;
/// Mono on purpose: with stereo, some apps hear a silent second channel.
const MONO: [&str; 2] = ["channels=1", "channel_map=mono"];

pub(super) fn pactl(args: &[&str]) -> Result<String, String> {
    let output = Command::new("pactl")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|error| format!("pactl: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// The devices, which go away with it.
struct Devices(Vec<String>);

impl Devices {
    fn create() -> Result<Self, String> {
        // The system may move every sound to a new device, which would put
        // music in the microphone: put the usual one back afterwards.
        let speakers = pactl(&["get-default-sink"]).ok().filter(|name| name != SINK);
        // Left behind by a copy that was killed.
        for line in pactl(&["list", "modules", "short"])?.lines() {
            if line.contains(&format!("sink_name={SINK}")) || line.contains(&format!("source_name={MICROPHONE}")) {
                let _ = pactl(&["unload-module", line.split('\t').next().unwrap_or_default()]);
            }
        }
        let mut devices = Self(Vec::new());
        let (sink, sink_label) = (format!("sink_name={SINK}"), format!("sink_properties=device.description={SINK}"));
        devices.load("module-null-sink", &[&sink, &sink_label])?;
        let source = format!("source_name={MICROPHONE}");
        let master = format!("master={SINK}.monitor");
        let label = format!("source_properties=device.description={MICROPHONE}");
        devices.load("module-remap-source", &[&master, &source, &label])?;
        // The system remembers a volume per name: one accidental scroll would
        // otherwise leave the microphone quiet for good.
        for (kind, name) in [("sink", SINK), ("source", MICROPHONE)] {
            let _ = pactl(&[&format!("set-{kind}-mute"), name, "0"]);
            let _ = pactl(&[&format!("set-{kind}-volume"), name, "100%"]);
        }
        if let Some(name) = speakers {
            let _ = pactl(&["set-default-sink", &name]);
        }
        Ok(devices)
    }

    fn load(&mut self, module: &str, args: &[&str]) -> Result<(), String> {
        self.0.push(pactl(&[&["load-module", module], args, &MONO].concat())?);
        Ok(())
    }
}

impl Drop for Devices {
    fn drop(&mut self) {
        for module in self.0.iter().rev() {
            let _ = pactl(&["unload-module", module]);
        }
    }
}

#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

type New = unsafe extern "C" fn(
    *const c_char, *const c_char, c_int, *const c_char, *const c_char,
    *const SampleSpec, *const c_void, *const BufferAttr, *mut c_int,
) -> *mut c_void;
type Write = unsafe extern "C" fn(*mut c_void, *const c_void, usize, *mut c_int) -> c_int;
type Free = unsafe extern "C" fn(*mut c_void);
type StrError = unsafe extern "C" fn(c_int) -> *const c_char;

/// A connection to the audio server. The library is opened when needed, so
/// the program itself starts on systems without it.
struct Playback {
    stream: *mut c_void,
    write: Write,
    free: Free,
    strerror: StrError,
    _library: Library,
}

// Safety: moved once, to the audio thread, which is then its only user.
unsafe impl Send for Playback {}

impl Playback {
    /// Without a name, plays on the speakers in use.
    fn open(device: Option<&str>, label: &CStr) -> Result<Self, String> {
        // Safety: these are the declarations in pulse/simple.h and error.h.
        unsafe {
            let library = Library::new("libpulse-simple.so.0").map_err(|e| e.to_string())?;
            let new: New = *library.get(b"pa_simple_new\0").map_err(|e| e.to_string())?;
            let write: Write = *library.get(b"pa_simple_write\0").map_err(|e| e.to_string())?;
            let free: Free = *library.get(b"pa_simple_free\0").map_err(|e| e.to_string())?;
            let strerror: StrError = *library.get(b"pa_strerror\0").map_err(|e| e.to_string())?;
            let per_ms = SAMPLE_RATE * 2 / 1000;
            let spec = SampleSpec { format: 3, rate: SAMPLE_RATE, channels: 1 }; // s16le
            let attr = BufferAttr {
                maxlength: u32::MAX,
                tlength: LATENCY_MS * per_ms,
                prebuf: u32::MAX,
                minreq: CHUNK_MS * per_ms,
                fragsize: u32::MAX,
            };
            let sink = device.map(std::ffi::CString::new).transpose().map_err(|e| e.to_string())?;
            let mut error = 0;
            let stream = new(
                null(), c"OpenMic".as_ptr(), 1, sink.as_ref().map_or(null(), |name| name.as_ptr()), label.as_ptr(),
                &spec, null(), &attr, &mut error,
            );
            if stream.is_null() {
                return Err(CStr::from_ptr(strerror(error)).to_string_lossy().into_owned());
            }
            Ok(Self { stream, write, free, strerror, _library: library })
        }
    }

    /// Waits until the server has room, which is what sets the pace.
    fn write(&self, pcm: &[i16]) -> Result<(), String> {
        let mut error = 0;
        unsafe {
            if (self.write)(self.stream, pcm.as_ptr().cast(), size_of_val(pcm), &mut error) < 0 {
                return Err(CStr::from_ptr((self.strerror)(error)).to_string_lossy().into_owned());
            }
        }
        Ok(())
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        unsafe { (self.free)(self.stream) }
        self.stream = null_mut();
    }
}

pub struct Output {
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    _devices: Devices,
    /// The device to pick in other apps.
    pub microphone: &'static str,
}

impl Output {
    pub fn start(bridge: Arc<Bridge>, on_lost: impl FnOnce(String) + Send + 'static) -> Result<Self, Failure> {
        let devices = Devices::create()?;
        let playback = Playback::open(Some(SINK), c"Phone microphone")?;
        let mut renderer = Renderer::new()?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let thread = std::thread::Builder::new()
            .name("openmic-audio".into())
            .spawn(move || {
                let mut pcm = [0i16; (SAMPLE_RATE * CHUNK_MS / 1000) as usize];
                while !stop.load(Relaxed) {
                    renderer.render(&bridge, &mut pcm);
                    if let Err(error) = playback.write(&pcm) {
                        if !stop.load(Relaxed) {
                            on_lost(error);
                        }
                        return;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { stopping, thread: Some(thread), _devices: devices, microphone: MICROPHONE })
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        self.stopping.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Plays the microphone on this computer's speakers, to test it.
pub struct Monitor {
    bridge: Arc<Bridge>,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Monitor {
    pub fn start(bridge: Arc<Bridge>, on_lost: impl FnOnce(String) + Send + 'static) -> Result<Self, String> {
        // It would go back into the microphone, round and round.
        if pactl(&["get-default-sink"])? == SINK {
            return Err(format!("{SINK} is the default output"));
        }
        let playback = Playback::open(None, c"Microphone test")?;
        bridge.set_echo(true);
        let stopping = Arc::new(AtomicBool::new(false));
        let (stop, source) = (stopping.clone(), bridge.clone());
        let thread = std::thread::Builder::new()
            .name("openmic-test".into())
            .spawn(move || {
                let mut pcm = [0i16; (SAMPLE_RATE * CHUNK_MS / 1000) as usize];
                while !stop.load(Relaxed) {
                    source.hear(&mut pcm);
                    if let Err(error) = playback.write(&pcm) {
                        return on_lost(error);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { bridge, stopping, thread: Some(thread) })
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stopping.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.bridge.set_echo(false);
    }
}
