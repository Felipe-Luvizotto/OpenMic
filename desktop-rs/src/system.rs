//! This computer: its addresses, language, and what starts with it.

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::Command;

/// Networks that exist only inside this computer; no phone can reach them.
const VIRTUAL: [&str; 21] = [
    "docker", "br-", "veth", "virbr", "vmnet", "podman", "tun", "tap", "virtual", "vmware",
    "hyper-v", "vethernet", "wsl", "wireguard", "tailscale", "zerotier", "bluetooth", "utun",
    "bridge", "awdl", "llw",
];

/// Where the phone can reach this computer, the likeliest first: WiFi, then
/// the network used for the internet.
pub fn addresses() -> Vec<Ipv4Addr> {
    let internet = internet_address();
    let mut found: Vec<(bool, bool, Ipv4Addr)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| {
            let name = interface.name.to_lowercase();
            let std::net::IpAddr::V4(address) = interface.ip() else { return None };
            let reachable = !address.is_loopback()
                && !address.is_link_local()
                && !VIRTUAL.iter().any(|word| name.starts_with(word));
            let wifi = name.starts_with("wl") || name.contains("wi-fi");
            reachable.then_some((!wifi, Some(address) != internet, address))
        })
        .collect();
    found.sort();
    found.dedup();
    if found.is_empty() {
        return internet.into_iter().collect();
    }
    found.into_iter().map(|(_, _, address)| address).collect()
}

/// Makes the menu and startup entries open this program, not an older one.
pub fn integrate() -> std::io::Result<()> {
    if is_enabled() {
        set_enabled(true)?;
    }
    install_launcher()
}

/// Fails with the name of a library the window needs and this system lacks.
/// They are only opened once the window is, too late to say so nicely.
pub fn check() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty());
        let needed: &[&str] = if wayland {
            &["libxkbcommon.so.0", "libwayland-client.so.0"]
        } else {
            &[
                "libxkbcommon.so.0",
                "libxkbcommon-x11.so.0",
                "libX11.so.6",
                "libX11-xcb.so.1",
                "libXcursor.so.1",
                "libXi.so.6",
            ]
        };
        for name in ["libpulse-simple.so.0"].iter().chain(needed) {
            // Safety: well-known system libraries, which the app itself opens.
            unsafe { libloading::Library::new(name) }.map_err(|_| format!("missing {name}"))?;
        }
    }
    Ok(())
}

fn internet_address() -> Option<Ipv4Addr> {
    let probe = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    probe.connect("8.8.8.8:80").ok()?; // UDP: nothing is sent
    match probe.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(address) => Some(address),
        std::net::IpAddr::V6(_) => None,
    }
}

pub fn speaks_portuguese() -> bool {
    ["OPENMIC_LANG", "LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .chain(system_language())
        .map(|value| value.to_lowercase())
        .find(|value| value.starts_with("pt") || value.starts_with("en"))
        .is_some_and(|value| value.starts_with("pt"))
}

/// Windows and macOS keep the language somewhere else.
fn system_language() -> Option<String> {
    #[cfg(windows)]
    return winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Control Panel\International")
        .and_then(|key| key.get_value("LocaleName"))
        .ok();
    #[cfg(target_os = "macos")]
    return Command::new("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    #[cfg(not(any(windows, target_os = "macos")))]
    None
}

pub fn open_link(url: &str) {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" })
    };
    if let Err(error) = command.arg(url).spawn() {
        eprintln!("Could not open {url}: {error}");
    }
}

/// Whether there is somewhere to show a tray icon. Without one, a hidden
/// window could never be brought back.
#[cfg(target_os = "linux")]
pub fn has_tray() -> bool {
    let ask = || -> zbus::Result<bool> {
        let bus = zbus::blocking::Connection::session()?;
        let watcher = "org.kde.StatusNotifierWatcher";
        let proxy = zbus::blocking::Proxy::new(&bus, watcher, "/StatusNotifierWatcher", watcher)?;
        proxy.get_property("IsStatusNotifierHostRegistered")
    };
    ask().unwrap_or(false)
}

#[cfg(not(target_os = "linux"))]
pub fn has_tray() -> bool {
    true
}

#[cfg(not(windows))]
fn home() -> PathBuf {
    std::env::var_os("HOME").unwrap_or_default().into()
}

/// The file that opens this program again. Inside an AppImage, the program
/// itself is on a disk that vanishes when it closes.
fn program() -> PathBuf {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| "openmic".into())
}

#[cfg(target_os = "linux")]
mod startup {
    use super::{home, program};
    use std::path::PathBuf;

    fn autostart() -> PathBuf {
        home().join(".config/autostart/openmic.desktop")
    }

    fn icon() -> PathBuf {
        home().join(".local/share/icons/openmic.png")
    }

    /// The `Exec` key has its own quoting rules.
    fn quoted(path: &str) -> String {
        let mut out = String::from("\"");
        for c in path.chars() {
            match c {
                '"' | '`' | '$' | '\\' => out.extend(['\\', '\\', c]),
                '%' => out.push_str("%%"),
                _ => out.push(c),
            }
        }
        out + "\""
    }

    fn entry(arguments: &str) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nName=OpenMic\n\
             Comment=Use your phone as a wireless microphone\nExec={}{arguments}\nIcon={}\n\
             Categories=AudioVideo;Audio;\nTerminal=false\nStartupWMClass=openmic\n",
            quoted(&program().to_string_lossy()),
            icon().display()
        )
    }

    fn write(path: PathBuf, contents: &[u8]) -> std::io::Result<()> {
        if std::fs::read(&path).is_ok_and(|old| old == contents) {
            return Ok(());
        }
        std::fs::create_dir_all(path.parent().unwrap_or(&path))?;
        std::fs::write(path, contents)
    }

    pub fn install_launcher() -> std::io::Result<()> {
        // A system package brings its own, and takes it away when removed.
        if program().starts_with("/usr") {
            return Ok(());
        }
        write(icon(), include_bytes!("../assets/icon.png"))?;
        write(home().join(".local/share/applications/openmic.desktop"), entry("").as_bytes())
    }

    pub fn is_enabled() -> bool {
        autostart().exists()
    }

    pub fn set_enabled(enabled: bool) -> std::io::Result<()> {
        if enabled {
            write(autostart(), entry(" --hidden").as_bytes())
        } else {
            std::fs::remove_file(autostart())
        }
    }

    #[cfg(test)]
    #[test]
    fn awkward_paths_are_quoted() {
        assert_eq!(quoted("/home/a b/$x"), r#""/home/a b/\\$x""#);
        assert_eq!(quoted("/a/100%"), r#""/a/100%%""#);
    }
}

#[cfg(target_os = "macos")]
mod startup {
    use super::{home, program};
    use std::path::PathBuf;

    fn autostart() -> PathBuf {
        home().join("Library/LaunchAgents/dev.openmic.desktop.plist")
    }

    /// The installer makes the entry in Applications. Older ones didn't say
    /// what recording the computer's sound is for, and macOS then refuses it.
    pub fn install_launcher() -> std::io::Result<()> {
        let path = home().join("Applications/OpenMic.app/Contents/Info.plist");
        let Ok(old) = std::fs::read_to_string(&path) else { return Ok(()) };
        let key = "<key>NSAudioCaptureUsageDescription</key>";
        let ours = include_str!("../packaging/Info.plist");
        if let (false, Some(line)) = (old.contains(key), ours.lines().find(|line| line.starts_with(key))) {
            std::fs::write(path, old.replacen("</dict>", &format!("{line}\n</dict>"), 1))?;
        }
        Ok(())
    }

    pub fn is_enabled() -> bool {
        autostart().exists()
    }

    pub fn set_enabled(enabled: bool) -> std::io::Result<()> {
        let path = autostart();
        if !enabled {
            return std::fs::remove_file(path);
        }
        let program = program().to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
        std::fs::create_dir_all(path.parent().unwrap_or(&path))?;
        std::fs::write(
            &path,
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>dev.openmic.desktop</string>
<key>ProgramArguments</key><array><string>{program}</string><string>--hidden</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
            ),
        )
    }
}

#[cfg(windows)]
mod startup {
    use super::program;
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    /// The installer makes the entry in the Start menu.
    pub fn install_launcher() -> std::io::Result<()> {
        Ok(())
    }

    pub fn is_enabled() -> bool {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN).is_ok_and(|key| key.get_raw_value("OpenMic").is_ok())
    }

    pub fn set_enabled(enabled: bool) -> std::io::Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
        if enabled {
            key.set_value("OpenMic", &format!("\"{}\" --hidden", program().display()))
        } else {
            key.delete_value("OpenMic")
        }
    }
}

pub use startup::*;
