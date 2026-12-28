//! OpenMic: the phone as this computer's microphone.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;

use openmic::{system, updater};
use std::net::{Ipv4Addr, UdpSocket};
use std::time::Duration;

/// Held by the copy that is running; a message here brings its window back.
const DOORBELL: (Ipv4Addr, u16) = (Ipv4Addr::LOCALHOST, 45_821);

/// Tells the copy that is running to do something. False if there is none.
fn ring(message: &[u8]) -> bool {
    let Ok(socket) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) else { return false };
    let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));
    let mut answer = [0; 16];
    socket.send_to(message, DOORBELL).is_ok()
        && socket.recv(&mut answer).is_ok_and(|size| &answer[..size] == b"openmic-ok")
}

fn answer_the_door(socket: UdpSocket) {
    std::thread::spawn(move || {
        let mut message = [0; 32];
        loop {
            match socket.recv_from(&mut message) {
                Ok((size, from)) => {
                    let action = match &message[..size] {
                        b"openmic-show" => app::App::show,
                        b"openmic-mute" => app::App::toggle_mute,
                        _ => continue,
                    };
                    let _ = socket.send_to(b"openmic-ok", from);
                    app::later(action);
                }
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    });
}

/// What the `openmic` command does besides opening the app.
fn command(name: &str) -> Result<(), String> {
    match name {
        "update" => {
            if !updater::is_managed() {
                return Err("this copy was not installed by OpenMic's installer; update it the way you installed it".into());
            }
            println!("{}", if updater::update()? { "Updated." } else { "OpenMic is already up to date." });
            Ok(())
        }
        "mute" if ring(b"openmic-mute") => Ok(()),
        "mute" => Err("OpenMic is not open".into()),
        "check" => system::check(),
        "integrate" => system::integrate().map_err(|error| error.to_string()),
        "uninstall" => updater::uninstall(),
        _ => Err("usage: openmic [mute | update | uninstall]".into()),
    }
}

fn main() -> Result<(), slint::PlatformError> {
    if let Some(name) = std::env::args().nth(1).filter(|argument| !argument.starts_with('-')) {
        if let Err(error) = command(&name) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    // After an update, the old copy may still be closing.
    for _ in 0..50 {
        if !std::env::args().any(|argument| argument == "--restarted") || UdpSocket::bind(DOORBELL).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    match UdpSocket::bind(DOORBELL) {
        Ok(socket) => answer_the_door(socket),
        Err(_) if ring(b"openmic-show") => return Ok(()),
        Err(_) => {} // some other program has the port: do without
    }
    let hidden = std::env::args().any(|argument| argument == "--hidden");
    app::run(hidden)
}
