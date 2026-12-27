//! Records every program but this one with a "process tap", which can also
//! keep them silent here for as long as it lasts, even if this one is killed.

use crate::audio::flow::{Flow, Resampler};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::AnyThread;
use objc2_core_audio::{
    kAudioAggregateDeviceIsPrivateKey, kAudioAggregateDeviceNameKey, kAudioAggregateDeviceTapAutoStartKey,
    kAudioAggregateDeviceTapListKey, kAudioAggregateDeviceUIDKey, kAudioHardwarePropertyTranslatePIDToProcessObject,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
    kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey, kAudioTapPropertyFormat, AudioDeviceCreateIOProcID,
    AudioDeviceDestroyIOProcID, AudioDeviceIOProcID, AudioDeviceStart, AudioDeviceStop,
    AudioHardwareCreateAggregateDevice, AudioHardwareDestroyAggregateDevice, AudioObjectGetPropertyData,
    AudioObjectID, AudioObjectPropertyAddress, CATapDescription, CATapMuteBehavior,
};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use std::ffi::{c_void, CStr};
use std::ptr::{null, NonNull};
use std::sync::Arc;
use std::time::Instant;

type CreateTap = unsafe extern "C-unwind" fn(*const CATapDescription, *mut AudioObjectID) -> i32;
type DestroyTap = unsafe extern "C-unwind" fn(AudioObjectID) -> i32;

/// Looked up while running: naming them would keep the whole program from
/// opening before macOS 14.2.
fn tap_functions() -> Option<(CreateTap, DestroyTap)> {
    AnyClass::get(c"CATapDescription")?;
    // Safety: a part of the system that is always there, with the
    // declarations in AudioHardwareTapping.h.
    unsafe {
        let library = libloading::Library::new("/System/Library/Frameworks/CoreAudio.framework/CoreAudio").ok()?;
        let functions = (
            *library.get(b"AudioHardwareCreateProcessTap\0").ok()?,
            *library.get(b"AudioHardwareDestroyProcessTap\0").ok()?,
        );
        std::mem::forget(library); // the functions stay in use
        Some(functions)
    }
}

/// cpal names this function too, for a kind of recording that isn't used
/// here. Taking its place keeps the program opening before macOS 14.2.
#[no_mangle]
extern "C-unwind" fn AudioHardwareDestroyProcessTap(_tap: AudioObjectID) -> i32 {
    0
}

pub fn can_share() -> bool {
    tap_functions().is_some()
}

/// The system undoes everything when this program ends.
pub fn clean_up() {}

fn check(what: &str, status: i32) -> Result<(), String> {
    if status == 0 { Ok(()) } else { Err(format!("{what}: error {status}")) }
}

/// # Safety
/// `T` must be what that property holds.
unsafe fn property<T: Default>(object: AudioObjectID, what: u32, about: Option<i32>) -> Result<T, String> {
    let address = AudioObjectPropertyAddress {
        mSelector: what,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut value = T::default();
    let mut size = size_of::<T>() as u32;
    let status = AudioObjectGetPropertyData(
        object,
        NonNull::from(&address),
        about.map_or(0, |_| 4),
        about.as_ref().map_or(null(), |about| (about as *const i32).cast()),
        NonNull::from(&mut size),
        NonNull::from(&mut value).cast(),
    );
    check("sound property", status).map(|()| value)
}

fn text(key: &CStr) -> Retained<NSString> {
    NSString::from_str(&key.to_string_lossy())
}

struct Tap {
    id: AudioObjectID,
    destroy: DestroyTap,
}

impl Drop for Tap {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.id) };
    }
}

/// The device the tap is recorded through; only this program sees it.
struct Device(AudioObjectID);

impl Drop for Device {
    fn drop(&mut self) {
        unsafe { AudioHardwareDestroyAggregateDevice(self.0) };
    }
}

struct State {
    flow: Arc<Flow>,
    resampler: Resampler,
    out: Vec<i16>,
}

pub struct Recording {
    callback: AudioDeviceIOProcID,
    // Dropped in this order, after the callback has stopped.
    device: Device,
    _tap: Tap,
    state: *mut State,
}

// Safety: whoever owns it is its only user, and the system's functions work
// from any thread.
unsafe impl Send for Recording {}

impl Recording {
    /// Waits until the person has answered macOS's question.
    pub fn start(flow: Arc<Flow>, phone_only: bool) -> Result<Self, String> {
        let (create, destroy) = tap_functions().ok_or("needs macOS 14.2 or newer")?;
        // Safety: as documented for each function; the state outlives the
        // callback, which `drop` stops first.
        unsafe {
            let own: AudioObjectID = property(
                kAudioObjectSystemObject as AudioObjectID,
                kAudioHardwarePropertyTranslatePIDToProcessObject,
                Some(std::process::id() as i32),
            )?;
            // The voice from the phone would otherwise go back to it.
            let others: Vec<Retained<NSNumber>> =
                (own != 0).then(|| NSNumber::new_u32(own)).into_iter().collect();
            let wanted = CATapDescription::initStereoGlobalTapButExcludeProcesses(
                CATapDescription::alloc(),
                &NSArray::from_retained_slice(&others),
            );
            wanted.setName(&NSString::from_str("OpenMic"));
            wanted.setPrivate(true);
            wanted.setMuteBehavior(if phone_only {
                CATapMuteBehavior::MutedWhenTapped
            } else {
                CATapMuteBehavior::Unmuted
            });
            let mut id = 0;
            check("sound recording", create(&*wanted, &mut id))?;
            let tap = Tap { id, destroy };
            let format: AudioStreamBasicDescription = Format::read(id)?;

            let entry: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::from_slices(
                &[&*text(kAudioSubTapUIDKey), &*text(kAudioSubTapDriftCompensationKey)],
                &[&**wanted.UUID().UUIDString() as &AnyObject, &**NSNumber::new_bool(true) as &AnyObject],
            );
            let taps = NSArray::from_retained_slice(&[entry]);
            let yes = NSNumber::new_bool(true);
            let settings: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::from_slices(
                &[
                    &*text(kAudioAggregateDeviceNameKey),
                    &*text(kAudioAggregateDeviceUIDKey),
                    &*text(kAudioAggregateDeviceTapListKey),
                    &*text(kAudioAggregateDeviceTapAutoStartKey),
                    &*text(kAudioAggregateDeviceIsPrivateKey),
                ],
                &[
                    &**NSString::from_str("OpenMic") as &AnyObject,
                    &**wanted.UUID().UUIDString() as &AnyObject,
                    &**taps as &AnyObject,
                    &**yes as &AnyObject,
                    &**yes as &AnyObject,
                ],
            );
            let mut id = 0;
            // The two kinds of dictionary are one and the same.
            let settings: &CFDictionary = &*Retained::as_ptr(&settings).cast();
            check("sound device", AudioHardwareCreateAggregateDevice(settings, NonNull::from(&mut id)))?;
            let device = Device(id);

            let state = State { flow, resampler: Resampler::new(format.mSampleRate), out: Vec::new() };
            let mut recording = Self { callback: None, device, _tap: tap, state: Box::into_raw(Box::new(state)) };
            check("sound callback", AudioDeviceCreateIOProcID(
                recording.device.0, Some(on_sound), recording.state.cast(), NonNull::from(&mut recording.callback),
            ))?;
            check("sound start", AudioDeviceStart(recording.device.0, recording.callback))?;
            Ok(recording)
        }
    }

    /// Follows the speakers by itself.
    pub fn is_outdated(&self) -> bool {
        false
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // Safety: once destroyed, the callback is over and the state unused.
        unsafe {
            if self.callback.is_some() {
                AudioDeviceStop(self.device.0, self.callback);
                AudioDeviceDestroyIOProcID(self.device.0, self.callback);
            }
            drop(Box::from_raw(self.state));
        }
    }
}

struct Format;

impl Format {
    unsafe fn read(tap: AudioObjectID) -> Result<AudioStreamBasicDescription, String> {
        let numbers: [u64; 5] = property(tap, kAudioTapPropertyFormat, None)?;
        const { assert!(size_of::<AudioStreamBasicDescription>() == size_of::<[u64; 5]>()) };
        let format: AudioStreamBasicDescription = std::mem::transmute(numbers);
        if format.mSampleRate < 8000.0 || format.mBitsPerChannel != 32 {
            return Err(format!("unknown sound format: {} Hz, {} bits", format.mSampleRate, format.mBitsPerChannel));
        }
        Ok(format)
    }
}

unsafe extern "C-unwind" fn on_sound(
    _device: AudioObjectID,
    _now: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    _input_time: NonNull<AudioTimeStamp>,
    _output: NonNull<AudioBufferList>,
    _output_time: NonNull<AudioTimeStamp>,
    state: *mut c_void,
) -> i32 {
    let state = &mut *state.cast::<State>();
    let list = input.as_ptr();
    let buffers: &[AudioBuffer] =
        std::slice::from_raw_parts((&raw const (*list).mBuffers).cast(), (*list).mNumberBuffers as usize);
    // Both channels in one buffer, or one in each.
    let samples = |buffer: &AudioBuffer| -> &'static [f32] {
        if buffer.mData.is_null() {
            return &[];
        }
        std::slice::from_raw_parts(buffer.mData.cast(), buffer.mDataByteSize as usize / 4)
    };
    state.out.clear();
    match buffers {
        [both] if both.mNumberChannels >= 2 => {
            let frames = samples(both).chunks_exact(both.mNumberChannels as usize).map(|frame| [frame[0], frame[1]]);
            state.resampler.process(frames, &mut state.out);
        }
        [one] => state.resampler.process(samples(one).iter().map(|&sample| [sample; 2]), &mut state.out),
        [left, right, ..] => {
            let frames = samples(left).iter().zip(samples(right)).map(|(&left, &right)| [left, right]);
            state.resampler.process(frames, &mut state.out);
        }
        [] => {}
    }
    state.flow.push(state.out.iter().copied(), Instant::now());
    0
}
