//! Which programs are recording, and from what: a call app left on another
//! microphone looks just like OpenMic not working.

#[derive(Clone, Debug, PartialEq)]
pub struct Listener {
    /// The program, as a person would call it.
    pub app: String,
    /// The microphone it records from.
    pub device: String,
    /// Whether that is the one from OpenMic.
    pub ours: bool,
}

/// `discord.exe` or `.Discord-wrapped` to `Discord`.
fn tidy(name: &str) -> String {
    let name = name.trim_start_matches('.');
    let name = ["-wrapped", ".exe", " input"].iter().fold(name, |name, end| name.strip_suffix(end).unwrap_or(name));
    let mut letters = name.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

#[cfg(target_os = "linux")]
pub use linux::listeners;

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod linux {
    use super::{tidy, Listener};

    #[cfg(target_os = "linux")]
    pub fn listeners(microphone: &str) -> Option<Vec<Listener>> {
        use crate::audio::linux::pactl;
        let sources = pactl(&["list", "sources"]).ok()?;
        Some(parse(&sources, &pactl(&["list", "source-outputs"]).ok()?, microphone))
    }

    /// The value of the first `Key: value` or `key = "value"` line.
    fn field<'a>(block: &'a str, key: &str) -> Option<&'a str> {
        block.lines().find_map(|line| {
            let rest = line.trim_start().strip_prefix(key)?.trim_start();
            Some(rest.strip_prefix([':', '='])?.trim().trim_matches('"')).filter(|value| !value.is_empty())
        })
    }

    pub fn parse(sources: &str, outputs: &str, microphone: &str) -> Vec<Listener> {
        let blocks = |text: &'static str| move |all: &str| -> Vec<String> {
            format!("\n{all}").split(text).skip(1).map(str::to_owned).collect()
        };
        let sources = blocks("\nSource #")(sources);
        let mut found = Vec::new();
        for output in blocks("\nSource Output #")(outputs) {
            // Volume meters listen too, and a paused program doesn't.
            let meter = field(&output, "media.name") == Some("Peak detect")
                || field(&output, "stream.monitor") == Some("true")
                || field(&output, "application.id") == Some("org.PulseAudio.pavucontrol");
            if meter || field(&output, "Corked") == Some("yes") {
                continue;
            }
            let Some(source) = field(&output, "Source")
                .and_then(|id| sources.iter().find(|source| source.lines().next() == Some(id)))
            else {
                continue;
            };
            let name = field(source, "Name").unwrap_or_default();
            if name.ends_with(".monitor") {
                continue; // what the speakers play, not a microphone
            }
            let binary = field(&output, "application.process.binary").map(tidy);
            let app = match field(&output, "application.name") {
                // What Discord calls itself.
                Some("WEBRTC VoiceEngine") => {
                    binary.filter(|binary| binary != "Electron").unwrap_or_else(|| "Discord".into())
                }
                Some(name) => tidy(name),
                None => match binary {
                    Some(binary) => binary,
                    None => continue,
                },
            };
            let ours = name == microphone;
            let device = field(source, "Description").unwrap_or(name).to_owned();
            found.push(Listener { app, device, ours });
        }
        found
    }
}

#[cfg(windows)]
pub fn listeners(microphone: &str) -> Option<Vec<Listener>> {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    // Safety: undone only if done here.
    unsafe {
        // Refused where someone already chose the other mode, which works too.
        let started = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let found = windows_sessions(microphone);
        if started {
            CoUninitialize();
        }
        found.inspect_err(|error| eprintln!("Could not see who is listening: {error}")).ok()
    }
}

/// # Safety
/// COM must be initialised on this thread.
#[cfg(windows)]
unsafe fn windows_sessions(microphone: &str) -> windows::core::Result<Vec<Listener>> {
    use windows::core::{Interface, PWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Media::Audio::{
        eCapture, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL, STGM_READ};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let mut found = Vec::new();
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let devices = all.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
    for n in 0..devices.GetCount()? {
        let device = devices.Item(n)?;
        let name = device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string();
        let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
        let sessions = manager.GetSessionEnumerator()?;
        for n in 0..sessions.GetCount()? {
            let session = sessions.GetSession(n)?;
            if session.GetState()? != AudioSessionStateActive {
                continue;
            }
            let id = session.cast::<IAudioSessionControl2>()?.GetProcessId()?;
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { continue };
            let mut path = [0u16; 1024];
            let mut length = path.len() as u32;
            let read =
                QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
            let _ = CloseHandle(process);
            if read.is_ok() {
                let path = String::from_utf16_lossy(&path[..length as usize]);
                let app = tidy(path.rsplit('\\').next().unwrap_or_default());
                found.push(Listener { app, ours: name.starts_with(microphone), device: name.clone() });
            }
        }
    }
    Ok(found)
}

/// Only macOS 14 and newer tell.
#[cfg(target_os = "macos")]
pub fn listeners(microphone: &str) -> Option<Vec<Listener>> {
    use std::ffi::{c_char, c_int, c_void, CStr};
    use std::ptr::null;

    #[repr(C)]
    struct Address {
        what: u32,
        scope: u32,
        element: u32,
    }
    #[link(name = "CoreAudio", kind = "framework")]
    extern "C" {
        fn AudioObjectGetPropertyDataSize(id: u32, at: *const Address, n: u32, q: *const c_void, size: *mut u32) -> i32;
        fn AudioObjectGetPropertyData(
            id: u32, at: *const Address, n: u32, q: *const c_void, size: *mut u32, data: *mut c_void,
        ) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringGetCString(text: *const c_void, out: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(object: *const c_void);
    }
    extern "C" {
        fn proc_pidpath(pid: c_int, out: *mut c_void, size: u32) -> c_int;
    }
    const GLOBAL: &[u8; 4] = b"glob";
    const INPUT: &[u8; 4] = b"inpt";

    /// A property made of 32-bit numbers.
    fn numbers(id: u32, what: &[u8; 4], scope: &[u8; 4]) -> Option<Vec<u32>> {
        let at = Address { what: u32::from_be_bytes(*what), scope: u32::from_be_bytes(*scope), element: 0 };
        let mut size = 0;
        // Safety: the buffer is as long as the system is told.
        unsafe {
            if AudioObjectGetPropertyDataSize(id, &at, 0, null(), &mut size) != 0 {
                return None;
            }
            let mut values = vec![0u32; size as usize / 4];
            size = values.len() as u32 * 4;
            let failed = AudioObjectGetPropertyData(id, &at, 0, null(), &mut size, values.as_mut_ptr().cast()) != 0;
            values.truncate(size as usize / 4);
            (!failed).then_some(values)
        }
    }

    fn device_name(id: u32) -> Option<String> {
        let at = Address { what: u32::from_be_bytes(*b"lnam"), scope: u32::from_be_bytes(*GLOBAL), element: 0 };
        let mut text: *const c_void = null();
        let mut size = size_of::<*const c_void>() as u32;
        let mut out = [0 as c_char; 256];
        // Safety: the name is a string that is ours to release.
        unsafe {
            if AudioObjectGetPropertyData(id, &at, 0, null(), &mut size, (&raw mut text).cast()) != 0 || text.is_null() {
                return None;
            }
            let read = CFStringGetCString(text, out.as_mut_ptr(), out.len() as isize, 0x0800_0100); // UTF-8
            CFRelease(text);
            (read != 0).then(|| CStr::from_ptr(out.as_ptr()).to_string_lossy().into_owned())
        }
    }

    fn program(pid: u32) -> Option<String> {
        let mut out = [0u8; 4096];
        // Safety: the buffer is as long as the system is told.
        let length = unsafe { proc_pidpath(pid as c_int, out.as_mut_ptr().cast(), out.len() as u32) };
        let path = String::from_utf8_lossy(out.get(..usize::try_from(length).ok()?)?).into_owned();
        // Helpers live inside the app the person knows.
        let app = path.split('/').find_map(|part| part.strip_suffix(".app")).or(path.rsplit('/').next());
        app.filter(|app| !app.is_empty()).map(tidy)
    }

    let mut found = Vec::new();
    for process in numbers(1, b"prs#", GLOBAL)? {
        if numbers(process, b"piri", GLOBAL).is_none_or(|running| running.first().is_none_or(|&on| on == 0)) {
            continue;
        }
        let Some(app) = numbers(process, b"ppid", GLOBAL).and_then(|pid| program(*pid.first()?)) else { continue };
        for device in numbers(process, b"pdv#", INPUT).unwrap_or_default() {
            if let Some(device) = device_name(device) {
                found.push(Listener { app: app.clone(), ours: device == microphone, device });
            }
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: &str = "Source #1\n\tName: alsa_input.usb\n\tDescription: ME6P Mono\n\n\
        Source #2\n\tName: OpenMicSink.monitor\n\tDescription: Monitor of OpenMicSink\n\n\
        Source #3\n\tName: OpenMic_Microphone\n\tDescription: OpenMic_Microphone\n";

    fn output(source: u32, more: &str) -> String {
        format!("Source Output #9\n\tDriver: PipeWire\n\tSource: {source}\n\tCorked: no\n\tProperties:\n{more}\n")
    }

    #[test]
    fn names_the_program_and_its_microphone() {
        let discord = "\t\tapplication.name = \"WEBRTC VoiceEngine\"\n\t\tapplication.process.binary = \"Discord\"\n";
        let browser = "\t\tapplication.name = \"Google Chrome input\"\n";
        let all = format!("{}\n{}", output(3, discord), output(1, browser));
        let found = linux::parse(SOURCES, &all, "OpenMic_Microphone");
        let listener = |app: &str, device: &str, ours| Listener { app: app.into(), device: device.into(), ours };
        assert_eq!(found, [listener("Discord", "OpenMic_Microphone", true), listener("Google Chrome", "ME6P Mono", false)]);
    }

    #[test]
    fn leaves_out_what_is_not_a_program_listening() {
        let named = "\t\tapplication.name = \"Recorder\"\n";
        let all = [
            output(3, ""),                                                      // the system itself
            output(2, named),                                                   // records the speakers
            output(3, &format!("{named}\t\tmedia.name = \"Peak detect\"\n")),  // a volume meter
            output(3, named).replace("Corked: no", "Corked: yes"),              // paused
            output(7, named),                                                   // gone already
        ];
        assert_eq!(linux::parse(SOURCES, &all.join("\n"), "OpenMic_Microphone"), []);
    }

    #[test]
    fn program_names_are_readable() {
        assert_eq!(["discord.exe", ".Discord-wrapped", "obs", ""].map(tidy), ["Discord", "Discord", "Obs", ""]);
    }
}
