//! Virtual microphone through PulseAudio, or PipeWire speaking its language:
//! a silent playback device takes the sound, and a recording device made from
//! it is what other apps pick.

use super::{Failure, SpeakerPackets};
use crate::bridge::{Bridge, Renderer};
use crate::protocol::{FRAME, SAMPLE_RATE};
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
/// Takes the sound that should come out only on the phone.
const PHONE: &str = "OpenMicPhone";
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

/// Removes devices left behind by a copy that was killed.
fn unload(names: &[&str]) -> Result<(), String> {
    for line in pactl(&["list", "modules", "short"])?.lines() {
        if names.iter().any(|name| line.contains(name)) {
            let _ = pactl(&["unload-module", line.split('\t').next().unwrap_or_default()]);
        }
    }
    Ok(())
}

/// Without this, a copy that was killed while the phone played this
/// computer's sound would leave the computer silent.
pub fn clean_up() {
    let _ = unload(&[&format!("sink_name={PHONE} ")]);
}

/// The devices, which go away with it.
struct Devices(Vec<String>);

impl Devices {
    fn create() -> Result<Self, String> {
        // The system may move every sound to a new device, which would put
        // music in the microphone: put the usual one back afterwards.
        let speakers = pactl(&["get-default-sink"]).ok().filter(|name| name != SINK);
        // Left behind by a copy that was killed.
        unload(&[&format!("sink_name={SINK} "), &format!("source_name={MICROPHONE} ")])?;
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
type Read = unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_int) -> c_int;
type Drain = unsafe extern "C" fn(*mut c_void, *mut c_int) -> c_int;
type Free = unsafe extern "C" fn(*mut c_void);
type StrError = unsafe extern "C" fn(c_int) -> *const c_char;

/// A connection to the audio server. The library is opened when needed, so
/// the program itself starts on systems without it.
struct Stream {
    stream: *mut c_void,
    write: Write,
    read: Read,
    drain: Drain,
    free: Free,
    strerror: StrError,
    _library: Library,
}

// Safety: moved once, to the audio thread, which is then its only user.
unsafe impl Send for Stream {}

#[derive(Clone, Copy, PartialEq)]
enum Direction {
    /// In mono.
    Play = 1,
    /// In stereo.
    Record = 2,
}

impl Stream {
    /// Without a name, plays on the speakers in use.
    fn open(direction: Direction, device: Option<&str>, label: &CStr) -> Result<Self, String> {
        let channels = if direction == Direction::Play { 1 } else { 2 };
        // Safety: these are the declarations in pulse/simple.h and error.h.
        unsafe {
            let library = Library::new("libpulse-simple.so.0").map_err(|e| e.to_string())?;
            let new: New = *library.get(b"pa_simple_new\0").map_err(|e| e.to_string())?;
            let write: Write = *library.get(b"pa_simple_write\0").map_err(|e| e.to_string())?;
            let read: Read = *library.get(b"pa_simple_read\0").map_err(|e| e.to_string())?;
            let drain: Drain = *library.get(b"pa_simple_drain\0").map_err(|e| e.to_string())?;
            let free: Free = *library.get(b"pa_simple_free\0").map_err(|e| e.to_string())?;
            let strerror: StrError = *library.get(b"pa_strerror\0").map_err(|e| e.to_string())?;
            let per_ms = SAMPLE_RATE * 2 * u32::from(channels) / 1000;
            let spec = SampleSpec { format: 3, rate: SAMPLE_RATE, channels }; // s16le
            let attr = BufferAttr {
                maxlength: u32::MAX,
                tlength: LATENCY_MS * per_ms,
                prebuf: u32::MAX,
                minreq: CHUNK_MS * per_ms,
                fragsize: CHUNK_MS * per_ms,
            };
            let device = device.map(std::ffi::CString::new).transpose().map_err(|e| e.to_string())?;
            let mut error = 0;
            let stream = new(
                null(), c"OpenMic".as_ptr(), direction as c_int,
                device.as_ref().map_or(null(), |name| name.as_ptr()), label.as_ptr(), &spec, null(), &attr, &mut error,
            );
            if stream.is_null() {
                return Err(CStr::from_ptr(strerror(error)).to_string_lossy().into_owned());
            }
            Ok(Self { stream, write, read, drain, free, strerror, _library: library })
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

    /// Waits until there is enough to fill `pcm`.
    fn read(&self, pcm: &mut [i16]) -> Result<(), String> {
        let mut error = 0;
        unsafe {
            if (self.read)(self.stream, pcm.as_mut_ptr().cast(), size_of_val(pcm), &mut error) < 0 {
                return Err(CStr::from_ptr((self.strerror)(error)).to_string_lossy().into_owned());
            }
        }
        Ok(())
    }
}

impl Drop for Stream {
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
        let playback = Stream::open(Direction::Play, Some(SINK), c"Phone microphone")?;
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

/// Says by ear that the microphone was muted, or no longer is.
pub fn play_chime(muted: bool) {
    std::thread::spawn(move || {
        // It would go into the microphone.
        if pactl(&["get-default-sink"]).is_ok_and(|name| name == SINK) {
            return;
        }
        let Ok(speakers) = Stream::open(Direction::Play, None, c"Mute") else { return };
        if speakers.write(&super::chime(muted)).is_ok() {
            unsafe { (speakers.drain)(speakers.stream, null_mut()) };
        }
    });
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
        let playback = Stream::open(Direction::Play, None, c"Microphone test")?;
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

/// Whether this system can send its own sound to the phone.
pub fn can_share() -> bool {
    true
}

/// Speakers that make no sound, in use while the phone plays it instead.
struct PhoneSpeakers {
    module: String,
    usual: String,
}

impl PhoneSpeakers {
    fn create() -> Result<Self, String> {
        unload(&[&format!("sink_name={PHONE} ")])?;
        let usual = pactl(&["get-default-sink"])?;
        let module = pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={PHONE}"),
            &format!("rate={SAMPLE_RATE}"),
            "channels=2",
            "channel_map=stereo",
            "sink_properties=device.description=OpenMic_Phone",
        ])?;
        let speakers = Self { module, usual };
        let _ = pactl(&["set-sink-mute", PHONE, "0"]);
        let _ = pactl(&["set-sink-volume", PHONE, "100%"]);
        // Programs follow the default. Moving them one by one would tie them
        // to a device, and they would ignore the next pair of headphones.
        pactl(&["set-default-sink", PHONE])?;
        Ok(speakers)
    }
}

impl Drop for PhoneSpeakers {
    fn drop(&mut self) {
        // Unless the person chose something else meanwhile.
        if pactl(&["get-default-sink"]).is_ok_and(|name| name == PHONE) {
            let _ = pactl(&["set-default-sink", &self.usual]);
        }
        let _ = pactl(&["unload-module", &self.module]);
    }
}

/// Sends what this computer plays to the phone.
pub struct Speaker {
    stopping: Arc<AtomicBool>,
    /// The device being listened to.
    sink: String,
    _phone_only: Option<PhoneSpeakers>,
}

impl Speaker {
    pub fn start(
        speakers_too: bool,
        send: impl Fn(&[u8]) + Send + 'static,
        on_lost: impl FnOnce(String) + Send + 'static,
    ) -> Result<Self, String> {
        let phone_only = if speakers_too { None } else { Some(PhoneSpeakers::create()?) };
        let sink = if speakers_too { pactl(&["get-default-sink"])? } else { PHONE.to_owned() };
        let recording = Stream::open(Direction::Record, Some(&format!("{sink}.monitor")), c"Sound for the phone")?;
        let mut packets = SpeakerPackets::new()?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        // Never waited for: with its device gone, it may be stuck reading.
        std::thread::Builder::new()
            .name("openmic-speaker".into())
            .spawn(move || {
                let mut pcm = [0i16; FRAME * 2];
                loop {
                    let result = recording.read(&mut pcm);
                    if stop.load(Relaxed) {
                        return;
                    }
                    match result {
                        Ok(()) => packets.send(&pcm, &send),
                        Err(error) => return on_lost(error),
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { stopping, sink, _phone_only: phone_only })
    }

    /// Whether the sound now comes out of another device, such as headphones
    /// that were just connected.
    pub fn is_outdated(&self) -> bool {
        self._phone_only.is_none() && pactl(&["get-default-sink"]).is_ok_and(|name| name != self.sink)
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stopping.store(true, Relaxed);
    }
}
