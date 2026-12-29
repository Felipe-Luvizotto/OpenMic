//! Every kind of desktop has its own way: Hyprland takes a shortcut from
//! outside, X11 lets anyone hear the keyboard, and the others on Wayland ask
//! the person through a "portal", where they have one.

use super::{Key, Modifiers, Problem, Shortcut};
use std::collections::HashMap;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use x11rb::connection::Connection as _;
use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask, XIEventMask};
use x11rb::protocol::xproto::ConnectionExt as _;
use x11rb::protocol::Event;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

pub enum Listener {
    Hyprland(Hyprland),
    X11(Arc<AtomicBool>),
    Portal(Portal),
}

impl Listener {
    /// `on_problem` is for what only comes up later.
    pub fn start(
        shortcut: Shortcut,
        on_press: impl Fn() + Send + 'static,
        on_problem: impl FnOnce(Problem) + Send + 'static,
    ) -> Result<Self, Problem> {
        let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        if is_set("HYPRLAND_INSTANCE_SIGNATURE") {
            return Hyprland::start(shortcut).map(Self::Hyprland);
        }
        if is_set("WAYLAND_DISPLAY") {
            return Portal::start(shortcut, on_press, on_problem).map(Self::Portal);
        }
        listen_on_x11(shortcut, on_press).map(Self::X11)
    }

    /// Now and then: some desktops forget it.
    pub fn refresh(&self) {
        if let Self::Hyprland(hyprland) = self {
            let shortcut = hyprland.shortcut;
            std::thread::spawn(move || Hyprland::set(shortcut));
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        match self {
            Self::Hyprland(hyprland) => hyprland.remove(),
            Self::X11(stopping) => stopping.store(true, Relaxed),
            Self::Portal(portal) => portal.close(),
        }
    }
}

/// As xkbcommon calls it, and so all of Linux.
fn xkb_name(key: Key) -> String {
    match key {
        Key::Named(named) => named.xkb.into(),
        // These two are Hyprland's own. By name, it would not hear a modifier
        // while another key is held, as when walking in a game.
        Key::Modifier(key) => format!("code:{}", key.keycode),
        Key::Mouse(button) => format!("mouse:{}", button.linux),
        Key::Letter(letter) if letter.is_ascii_alphanumeric() => letter.into(),
        Key::Letter(letter) => format!("U{:04X}", letter as u32),
    }
}

fn keysyms(key: Key) -> Vec<u32> {
    match key {
        Key::Named(named) => vec![named.keysym],
        Key::Modifier(key) => key.keysyms.into(),
        Key::Mouse(_) => vec![],
        // Latin letters are their own number; the rest came later.
        Key::Letter(letter) if (letter as u32) < 0x100 => vec![letter as u32],
        Key::Letter(letter) => vec![0x0100_0000 | letter as u32],
    }
}

// --------------------------------------------------------------- Hyprland

/// The shortcut runs `openmic mute`, which reaches this same program.
pub struct Hyprland {
    shortcut: Shortcut,
}

fn hyprctl(arguments: &[&str]) -> Result<String, String> {
    let output = Command::new("hyprctl").args(arguments).output().map_err(|error| format!("hyprctl: {error}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// What `openmic mute` is for the shell that Hyprland uses.
fn mute_command() -> String {
    let program = std::env::current_exe().map_or("openmic".into(), |path| path.to_string_lossy().into_owned());
    format!("'{}' mute", program.replace('\'', r"'\''"))
}

fn hyprland_modifiers(modifiers: Modifiers) -> Vec<&'static str> {
    let Modifiers { ctrl, alt, shift, meta } = modifiers;
    [(meta, "SUPER"), (ctrl, "CTRL"), (alt, "ALT"), (shift, "SHIFT")]
        .into_iter()
        .filter_map(|(held, name)| held.then_some(name))
        .collect()
}

/// For Hyprland 0.55 and newer, set up in Lua. It keeps hold of the shortcut
/// it makes: removing by key could take one of the person's own.
fn lua(shortcut: Shortcut, command: &str) -> String {
    let mut keys = hyprland_modifiers(shortcut.modifiers);
    let name = xkb_name(shortcut.key);
    keys.push(&name);
    // In a game some modifier is often held.
    let any = shortcut.modifiers == Modifiers::default();
    format!(
        "if not (openmic_mute and openmic_mute.enabled) then \
         openmic_mute = hl.bind(\"{}\", hl.dsp.exec_cmd([==[{command}]==]), \
         {{ non_consuming = true, locked = true, ignore_mods = {any}, description = \"OpenMic\" }}) end",
        keys.join(" + ")
    )
}

impl Hyprland {
    fn start(shortcut: Shortcut) -> Result<Self, Problem> {
        let this = Self { shortcut };
        this.remove(); // left by a copy that was killed, maybe with another key
        Self::set(shortcut)?;
        Ok(this)
    }

    /// Does nothing if it is there already. Reloading the settings, which
    /// Hyprland does at every change of them, drops it.
    fn set(shortcut: Shortcut) -> Result<(), String> {
        let command = mute_command();
        let answer = hyprctl(&["eval", &lua(shortcut, &command)])?;
        if answer == "ok" {
            return Ok(());
        }
        if !speaks_no_lua(&answer) {
            return Err(answer);
        }
        let (modifiers, key) = (hyprland_modifiers(shortcut.modifiers).join(" "), xkb_name(shortcut.key));
        match find_bind(&hyprctl(&["-j", "binds"])?, shortcut) {
            Bind::Ours => return Ok(()),
            Bind::Taken => return Err(format!("{shortcut} is already a shortcut in Hyprland")),
            Bind::Free => {}
        }
        let flags = if modifiers.is_empty() { "bindlnid" } else { "bindlnd" };
        let answer = hyprctl(&["keyword", flags, &format!("{modifiers},{key},OpenMic,exec,{command}")])?;
        if answer == "ok" { Ok(()) } else { Err(answer) }
    }

    fn remove(&self) {
        let answer = hyprctl(&["eval", "if openmic_mute then openmic_mute:remove() openmic_mute = nil end"]);
        if !answer.is_ok_and(|answer| speaks_no_lua(&answer)) {
            return;
        }
        let ours = hyprctl(&["-j", "binds"]).is_ok_and(|binds| find_bind(&binds, self.shortcut) == Bind::Ours);
        if ours {
            let modifiers = hyprland_modifiers(self.shortcut.modifiers).join(" ");
            let _ = hyprctl(&["keyword", "unbind", &format!("{modifiers},{}", xkb_name(self.shortcut.key))]);
        }
    }
}

fn speaks_no_lua(answer: &str) -> bool {
    answer.contains("lua config manager") || answer.contains("unknown request")
}

#[derive(Debug, PartialEq)]
enum Bind {
    Free,
    Ours,
    Taken,
}

/// Older versions can only remove all that a key does, so it must do nothing
/// else.
fn find_bind(binds: &str, shortcut: Shortcut) -> Bind {
    let Modifiers { ctrl, alt, shift, meta } = shortcut.modifiers;
    let mask = u64::from(shift) | u64::from(ctrl) << 2 | u64::from(alt) << 3 | u64::from(meta) << 6;
    let key = xkb_name(shortcut.key);
    let binds: Vec<serde_json::Value> = serde_json::from_str(binds).unwrap_or_default();
    let mut found = binds.iter().filter(|bind| {
        let named = bind["key"].as_str().is_some_and(|name| name.eq_ignore_ascii_case(&key));
        let numbered = bind["keycode"].as_u64().is_some_and(|code| code != 0 && key == format!("code:{code}"));
        bind["modmask"].as_u64() == Some(mask) && (named || numbered)
    });
    match found.next() {
        None => Bind::Free,
        Some(bind) if bind["description"] == "OpenMic" => Bind::Ours,
        Some(_) => Bind::Taken,
    }
}

// -------------------------------------------------------------------- X11

fn listen_on_x11(shortcut: Shortcut, on_press: impl Fn() + Send + 'static) -> Result<Arc<AtomicBool>, Problem> {
    fn text(error: impl std::fmt::Display) -> String {
        error.to_string()
    }
    let (connection, screen) = x11rb::connect(None).map_err(text)?;
    let root = connection.setup().roots[screen].root;
    connection.xinput_xi_query_version(2, 2).map_err(text)?.reply().map_err(text)?;
    let mask = XIEventMask::RAW_KEY_PRESS
        | XIEventMask::RAW_KEY_RELEASE
        | XIEventMask::RAW_BUTTON_PRESS
        | XIEventMask::RAW_BUTTON_RELEASE;
    connection
        .xinput_xi_select_events(root, &[EventMask { deviceid: Device::ALL_MASTER.into(), mask: vec![mask] }])
        .map_err(text)?
        .check()
        .map_err(text)?;
    let (first, last) = (connection.setup().min_keycode, connection.setup().max_keycode);
    let mapping = connection.get_keyboard_mapping(first, last - first + 1).map_err(text)?.reply().map_err(text)?;
    let codes_of = |wanted: &[u32]| -> Vec<u32> {
        mapping
            .keysyms
            .chunks(mapping.keysyms_per_keycode.max(1).into())
            .zip(u32::from(first)..)
            .filter_map(|(symbols, code)| symbols.iter().any(|symbol| wanted.contains(symbol)).then_some(code))
            .collect()
    };
    let codes = codes_of(&keysyms(shortcut.key));
    let button = if let Key::Mouse(button) = shortcut.key { Some(button.x11) } else { None };
    // Left and right, in the order of `Modifiers`.
    let modifiers = [[0xffe3, 0xffe4], [0xffe9, 0xffea], [0xffe1, 0xffe2], [0xffeb, 0xffec]].map(|both| codes_of(&both));
    if codes.is_empty() && button.is_none() {
        return Err(Problem::Other(format!("this keyboard has no {shortcut}")));
    }

    let stopping = Arc::new(AtomicBool::new(false));
    let stop = stopping.clone();
    std::thread::spawn(move || {
        let mut held = false; // a key held down repeats
        // Kept track of: asked later, they may have been let go already.
        let mut down = Vec::new();
        while !stop.load(Relaxed) {
            match connection.poll_for_event() {
                Ok(Some(event)) if is_press(&event, &codes, button) => {
                    let [ctrl, alt, shift, meta] =
                        modifiers.each_ref().map(|codes| codes.iter().any(|code| down.contains(code)));
                    if !held && shortcut.modifiers.are_in(Modifiers { ctrl, alt, shift, meta }) {
                        on_press();
                    }
                    held = true;
                }
                Ok(Some(Event::XinputRawKeyPress(event))) => {
                    if modifiers.iter().flatten().any(|code| *code == event.detail) {
                        down.push(event.detail);
                    }
                }
                Ok(Some(Event::XinputRawKeyRelease(event))) => {
                    held &= !codes.contains(&event.detail);
                    down.retain(|code| *code != event.detail);
                }
                Ok(Some(Event::XinputRawButtonRelease(event))) => held &= button != Some(event.detail),
                Ok(Some(_)) => {}
                Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                Err(_) => return,
            }
        }
    });
    Ok(stopping)
}

fn is_press(event: &Event, codes: &[u32], button: Option<u32>) -> bool {
    match event {
        Event::XinputRawKeyPress(event) => codes.contains(&event.detail),
        Event::XinputRawButtonPress(event) => button == Some(event.detail),
        _ => false,
    }
}

// ----------------------------------------------------------------- Portal

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

type Options<'a> = HashMap<&'a str, Value<'a>>;

/// The desktop shows its own question, and may let the person pick another
/// key there.
pub struct Portal(Option<Connection>);

impl Portal {
    fn start(
        shortcut: Shortcut,
        on_press: impl Fn() + Send + 'static,
        on_problem: impl FnOnce(Problem) + Send + 'static,
    ) -> Result<Self, Problem> {
        let connection = Connection::session().map_err(|error| error.to_string())?;
        let shortcuts = Proxy::new(&connection, PORTAL, PORTAL_PATH, SHORTCUTS).map_err(|error| error.to_string())?;
        if shortcuts.get_property::<u32>("version").is_err() {
            return Err(Problem::Unsupported);
        }
        if matches!(shortcut.key, Key::Modifier(_) | Key::Mouse(_)) {
            return Err(Problem::OnlyKeys);
        }
        let ours = connection.clone();
        std::thread::spawn(move || {
            if let Err(error) = listen_to_portal(&ours, shortcut, on_press) {
                on_problem(Problem::Other(error));
            }
        });
        Ok(Self(Some(connection)))
    }

    /// Which also ends the thread, and the shortcut with it.
    fn close(&mut self) {
        if let Some(connection) = self.0.take() {
            let _ = connection.close();
        }
    }
}

/// Calls a method that answers later, with a signal of its own.
fn ask(
    connection: &Connection,
    token: &str,
    call: impl FnOnce(&Proxy) -> zbus::Result<OwnedObjectPath>,
) -> Result<HashMap<String, OwnedValue>, String> {
    let text = |error: zbus::Error| error.to_string();
    let us = connection.unique_name().map(|name| name.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    let path = format!("{PORTAL_PATH}/request/{us}/{token}");
    let request = Proxy::new(connection, PORTAL, path, "org.freedesktop.portal.Request").map_err(text)?;
    let mut answers = request.receive_signal("Response").map_err(text)?; // before it can come
    let shortcuts = Proxy::new(connection, PORTAL, PORTAL_PATH, SHORTCUTS).map_err(text)?;
    call(&shortcuts).map_err(text)?;
    let answer = answers.next().ok_or("the desktop did not answer")?;
    let (code, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize().map_err(text)?;
    if code == 0 { Ok(results) } else { Err("the desktop did not allow the shortcut".into()) }
}

fn listen_to_portal(connection: &Connection, shortcut: Shortcut, on_press: impl Fn()) -> Result<(), String> {
    let text = |error: zbus::Error| error.to_string();
    // So that the desktop remembers the answer; older ones have no such thing.
    if let Ok(registry) = Proxy::new(connection, PORTAL, PORTAL_PATH, "org.freedesktop.host.portal.Registry") {
        let _ = registry.call_method("Register", &("openmic", Options::new()));
    }
    let results = ask(connection, "openmic_session", |shortcuts| {
        let options: Options =
            HashMap::from([("handle_token", "openmic_session".into()), ("session_handle_token", "openmic".into())]);
        shortcuts.call("CreateSession", &(options,))
    })?;
    let session = results.get("session_handle").and_then(|handle| handle.downcast_ref::<&str>().ok());
    let session = ObjectPath::try_from(session.ok_or("the desktop gave no session")?).map_err(|e| e.to_string())?;

    let shortcuts = Proxy::new(connection, PORTAL, PORTAL_PATH, SHORTCUTS).map_err(text)?;
    let presses = shortcuts.receive_signal("Activated").map_err(text)?;
    ask(connection, "openmic_bind", |shortcuts| {
        let trigger = portal_trigger(shortcut);
        let mute: Options =
            HashMap::from([("description", "OpenMic: mute".into()), ("preferred_trigger", trigger.into())]);
        let options: Options = HashMap::from([("handle_token", "openmic_bind".into())]);
        shortcuts.call("BindShortcuts", &(&session, [("mute", mute)], "", options))
    })?;
    for press in presses {
        let body = press.body();
        if let Ok((from, _, _, _)) = body.deserialize::<(ObjectPath, &str, u64, HashMap<&str, Value>)>() {
            if from == session {
                on_press();
            }
        }
    }
    Ok(())
}

fn portal_trigger(shortcut: Shortcut) -> String {
    let Modifiers { ctrl, alt, shift, meta } = shortcut.modifiers;
    let held = [(ctrl, "CTRL+"), (alt, "ALT+"), (shift, "SHIFT+"), (meta, "LOGO+")];
    let held: String = held.into_iter().filter_map(|(held, name)| held.then_some(name)).collect();
    held + &xkb_name(shortcut.key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hyprland_gets_a_shortcut_that_leaves_the_others_alone() {
        let made = lua(Shortcut::parse("F9").unwrap(), "'/a b/openmic' mute");
        assert!(made.contains(r#"hl.bind("F9", hl.dsp.exec_cmd([==['/a b/openmic' mute]==]), { non_consuming = true"#));
        assert!(made.contains("ignore_mods = true"));
        let made = lua(Shortcut::parse("Ctrl+Super+P").unwrap(), "x");
        assert!(made.contains(r#"hl.bind("SUPER + CTRL + p""#) && made.contains("ignore_mods = false"), "{made}");
        assert_eq!(xkb_name(Key::Letter('ç')), "U00E7");
        assert!(lua(Shortcut::parse("Mouse back").unwrap(), "x").contains(r#"hl.bind("mouse:275""#));
        assert!(lua(Shortcut::parse("Left Ctrl").unwrap(), "x").contains(r#"hl.bind("code:37""#));
    }

    #[test]
    fn older_hyprland_keeps_what_the_key_already_does() {
        let binds = r#"[{"modmask": 64, "key": "P", "description": ""}, {"modmask": 0, "key": "F9", "description": "OpenMic"},
            {"modmask": 0, "key": "", "keycode": 37, "description": "OpenMic"}]"#;
        let find = |text| find_bind(binds, Shortcut::parse(text).unwrap());
        assert_eq!([find("Super+P"), find("P"), find("F9")], [Bind::Taken, Bind::Free, Bind::Ours]);
        assert_eq!([find("Left Ctrl"), find("Middle click")], [Bind::Ours, Bind::Free]);
    }

    #[test]
    fn portals_have_their_own_spelling() {
        assert_eq!(portal_trigger(Shortcut::parse("Ctrl+Super+Page Up").unwrap()), "CTRL+LOGO+Prior");
    }
}
