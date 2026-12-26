//! Records every program but this one and those it opened, before the volume of the speakers:
//! they can then be muted while the phone plays instead.

use crate::audio::flow::Flow;
use crate::protocol::SAMPLE_RATE;
use crate::store::config_dir;
use std::mem::ManuallyDrop;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{implement, IUnknown, Interface, Ref, Result, HRESULT, HSTRING};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, BLOB, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;

/// Windows 10 from May 2020 on.
pub fn can_share() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|key| key.get_value::<String, _>("CurrentBuild"))
        .is_ok_and(|build| build.parse().is_ok_and(|build: u32| build >= 19041))
}

/// Uses COM on this thread, whatever mode someone may have chosen before.
fn with_com<T>(action: impl FnOnce() -> T) -> T {
    // Safety: undone only if done here.
    unsafe {
        let started = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let result = action();
        if started {
            CoUninitialize();
        }
        result
    }
}

// ------------------------------------------------------------ the speakers

fn devices() -> Result<IMMDeviceEnumerator> {
    // Safety: called inside `with_com`.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn id_of(device: &IMMDevice) -> Result<String> {
    // Safety: the text is ours to free.
    unsafe {
        let text = device.GetId()?;
        let id = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        Ok(id)
    }
}

fn default_speakers() -> Result<IMMDevice> {
    unsafe { devices()?.GetDefaultAudioEndpoint(eRender, eConsole) }
}

fn name_of(device: &IMMDevice) -> String {
    let read = || -> Result<String> {
        unsafe { Ok(device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string()) }
    };
    read().unwrap_or_default()
}

fn volume_of(device: &IMMDevice) -> Result<IAudioEndpointVolume> {
    unsafe { device.Activate(CLSCTX_ALL, None) }
}

/// Says which speakers to turn back on, should this program be killed.
fn reminder() -> PathBuf {
    config_dir().join("muted-speakers")
}

fn unmute(id: &str) -> Result<()> {
    unsafe {
        let device = devices()?.GetDevice(&HSTRING::from(id))?;
        volume_of(&device)?.SetMute(false, std::ptr::null())
    }
}

pub fn clean_up() {
    if let Ok(id) = std::fs::read_to_string(reminder()) {
        if let Err(error) = with_com(|| unmute(&id)) {
            eprintln!("Could not turn the speakers back on: {error}");
        }
        let _ = std::fs::remove_file(reminder());
    }
}

/// The speakers in use, silent while this exists.
struct Muted {
    id: String,
    /// They were not silent already.
    ours: bool,
}

impl Muted {
    fn start(device: &IMMDevice) -> Result<Self> {
        let id = id_of(device)?;
        let volume = volume_of(device)?;
        let ours = unsafe { !volume.GetMute()?.as_bool() };
        if ours {
            let _ = std::fs::create_dir_all(config_dir());
            let _ = std::fs::write(reminder(), &id);
            unsafe { volume.SetMute(true, std::ptr::null())? };
        }
        Ok(Self { id, ours })
    }
}

impl Drop for Muted {
    fn drop(&mut self) {
        if self.ours {
            clean_up();
        }
    }
}

/// `None` if the sound goes into the virtual cable: that is the microphone.
fn mute_speakers() -> Result<Option<Muted>> {
    let speakers = default_speakers()?;
    if crate::audio::cable::is_cable(&name_of(&speakers)) {
        return Ok(None);
    }
    Muted::start(&speakers).map(Some)
}

// ----------------------------------------------------------- the recording

pub struct Recording {
    stopping: Arc<AtomicBool>,
    muted: Option<Muted>,
}

impl Recording {
    pub fn start(flow: Arc<Flow>, phone_only: bool) -> std::result::Result<Self, String> {
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let (started, wait) = channel();
        std::thread::Builder::new()
            .name("openmic-recording".into())
            .spawn(move || {
                with_com(|| {
                    // Safety: COM is ready, and the interfaces stay in here.
                    if let Err(error) = unsafe { record(&flow, &started, &stop) } {
                        let error = error.to_string();
                        // Whoever is still waiting hears it from there.
                        if started.send(Err(error.clone())).is_err() {
                            flow.fail(error);
                        }
                    }
                });
            })
            .map_err(|e| e.to_string())?;
        // First the recording: if it fails, the speakers must go on.
        let mut recording = Self { stopping, muted: None };
        wait.recv_timeout(Duration::from_secs(5)).map_err(|_| "Windows did not answer".to_owned())??;
        if phone_only {
            recording.muted = with_com(mute_speakers).map_err(|e| e.to_string())?;
        }
        Ok(recording)
    }

    pub fn is_outdated(&self) -> bool {
        self.muted.as_ref().is_some_and(|muted| {
            with_com(|| default_speakers().and_then(|device| id_of(&device))).is_ok_and(|id| id != muted.id)
        })
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stopping.store(true, Relaxed);
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(Sender<Result<IUnknown>>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, operation: Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let result = operation.ok().and_then(|operation| {
            let (mut result, mut interface) = (HRESULT::default(), None);
            unsafe { operation.GetActivateResult(&mut result, &mut interface)? };
            result.ok()?;
            interface.ok_or_else(|| AUDCLNT_E_DEVICE_INVALIDATED.into())
        });
        let _ = self.0.send(result);
        Ok(())
    }
}

/// All that is played on this computer, leaving this program out: the voice
/// from the phone would otherwise go back to it.
unsafe fn open() -> Result<IAudioClient> {
    let mut wanted = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: std::process::id(),
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // Never dropped: that would free `wanted`, which is not Windows' memory.
    let parameters = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB { cbSize: size_of_val(&wanted) as u32, pBlobData: (&raw mut wanted).cast() },
                },
                ..Default::default()
            }),
        },
    });
    let (sender, answer) = channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(sender).into();
    let _operation = ActivateAudioInterfaceAsync(
        VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        &IAudioClient::IID,
        Some(&*parameters),
        &handler,
    )?;
    // The handler above holds the sender, so there is always an answer.
    answer.recv().map_err(|_| windows::core::Error::from(AUDCLNT_E_DEVICE_INVALIDATED))??.cast()
}

unsafe fn record(flow: &Flow, started: &Sender<std::result::Result<(), String>>, stop: &AtomicBool) -> Result<()> {
    let client = open()?;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * 4,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM;
    client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 200_000, 0, &format, None)?; // 20 ms
    let ready = CreateEventW(None, false, false, None)?;
    let result = (|| {
        client.SetEventHandle(ready)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let _ = started.send(Ok(()));
        while !stop.load(Relaxed) {
            if WaitForSingleObject(ready, 100) != WAIT_OBJECT_0 {
                continue; // nothing is playing
            }
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let count = frames as usize * 2;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    flow.push(std::iter::repeat_n(0, count), Instant::now());
                } else {
                    flow.push(std::slice::from_raw_parts(data.cast::<i16>(), count).iter().copied(), Instant::now());
                }
                capture.ReleaseBuffer(frames)?;
            }
        }
        client.Stop()
    })();
    let _ = CloseHandle(ready);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look_around() {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
        for device in cpal::default_host().output_devices().unwrap() {
            eprintln!("DIAG speakers: {:?}", device.description().map(|d| d.name().to_owned()));
        }
        let volume = || with_com(|| volume_of(&default_speakers()?)).unwrap();
        for what in ["usual", "muted", "volume 0", "usual again"] {
            with_com(|| unsafe {
                let _ = volume().SetMute(what == "muted", std::ptr::null());
                let _ = volume().SetMasterVolumeLevelScalar(if what == "volume 0" { 0.0 } else { 1.0 }, std::ptr::null());
            });
            let peak = Arc::new(std::sync::Mutex::new(0f32));
            let sink = peak.clone();
            let speakers = cpal::default_host().default_output_device().unwrap();
            let stream = speakers.build_input_stream(
                speakers.default_output_config().unwrap().into(),
                move |data: &[f32], _| {
                    let mut peak = sink.lock().unwrap();
                    *peak = data.iter().fold(*peak, |peak, sample| peak.max(sample.abs()));
                },
                |error| eprintln!("{error}"),
                None,
            );
            if let Ok(stream) = &stream {
                let _ = stream.play();
            }
            let heard = crate::audio::share::tests::heard(5);
            let meter = with_com(|| unsafe {
                let meter: IAudioMeterInformation = default_speakers()?.Activate(CLSCTX_ALL, None)?;
                meter.GetPeakValue()
            });
            eprintln!("DIAG {what}: by program {heard:?}, by speakers {:?}, meter {meter:?}", peak.lock().unwrap());
        }
    }

    /// The only speakers of the machine that tests are the virtual cable, so
    /// this part is on its own.
    #[test]
    fn muted_speakers_come_back() {
        if std::env::var_os("OPENMIC_TEST_CABLE").is_none() {
            return;
        }
        let _alone = crate::audio::share::tests::SPEAKERS.lock().unwrap_or_else(|e| e.into_inner());
        look_around();
        let is_muted = || with_com(|| unsafe { volume_of(&default_speakers()?)?.GetMute() }).unwrap().as_bool();
        assert!(!is_muted());
        let muted = with_com(|| Muted::start(&default_speakers()?)).unwrap();
        assert!(is_muted());
        assert!(crate::audio::share::tests::heard(15).0 > 0.1, "muted for the phone too");
        drop(muted);
        assert!(!is_muted());

        std::mem::forget(with_com(|| Muted::start(&default_speakers()?)).unwrap()); // killed
        assert!(is_muted());
        clean_up();
        assert!(!is_muted());
    }
}
