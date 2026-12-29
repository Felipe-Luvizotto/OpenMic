//! A shortcut of the system, or, for the mouse and for modifiers alone, which
//! can't be one, a look at them many times a second. Only hearing the key, without taking it from
//! the other programs, would need the permission that keyloggers ask for.

use super::{Key, Modifiers, Problem, Shortcut};
use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

#[repr(C)]
struct Id {
    signature: u32,
    id: u32,
}

type Handler = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void, handler: Handler, count: usize, types: *const EventType, data: *mut c_void,
        out: *mut *mut c_void,
    ) -> i32;
    fn RemoveEventHandler(handler: *mut c_void) -> i32;
    fn RegisterEventHotKey(
        key: u32, modifiers: u32, id: Id, target: *mut c_void, options: u32, out: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn CGEventSourceFlagsState(source: i32) -> u64;
    fn CGEventSourceButtonState(source: i32, button: u32) -> bool;
}

/// Everything held just now, in this session.
const SESSION: i32 = 0;

fn is_held(key: Key) -> bool {
    match key {
        Key::Modifier(key) => key.mac & unsafe { CGEventSourceFlagsState(SESSION) } != 0,
        Key::Mouse(button) => unsafe { CGEventSourceButtonState(SESSION, button.mac) },
        Key::Named(_) | Key::Letter(_) => false,
    }
}

fn watch(shortcut: Shortcut, on_press: impl Fn() + Send + 'static) -> Arc<AtomicBool> {
    let stopping = Arc::new(AtomicBool::new(false));
    let stop = stopping.clone();
    std::thread::spawn(move || {
        let mut held = is_held(shortcut.key);
        while !stop.load(Relaxed) {
            let now = is_held(shortcut.key);
            if now && !held {
                let flags = unsafe { CGEventSourceFlagsState(SESSION) };
                let has = |bit: u32| flags >> bit & 1 != 0;
                if shortcut.modifiers.are_in(Modifiers { ctrl: has(18), alt: has(19), shift: has(17), meta: has(20) }) {
                    on_press();
                }
            }
            held = now;
            std::thread::sleep(Duration::from_millis(12));
        }
    });
    stopping
}

/// Where each key is on Apple's keyboards, from 0.
const PLACES: &str = "asdfhgzxcv\0bqweryt123465=97-80]ou[ip\0lj'k;\\,/nm.";

fn code(key: Key) -> Option<u32> {
    match key {
        Key::Named(named) => named.mac.map(u32::from),
        Key::Modifier(_) | Key::Mouse(_) => None,
        Key::Letter('`') => Some(50),
        Key::Letter(letter) => PLACES.chars().position(|place| place == letter).map(|place| place as u32),
    }
}

type OnPress = Box<dyn Fn()>;

pub enum Listener {
    Registered(Registered),
    Watched(Arc<AtomicBool>),
}

pub struct Registered {
    key: *mut c_void,
    handler: *mut c_void,
    on_press: NonNull<OnPress>,
}

unsafe extern "C" fn pressed(_call: *mut c_void, _event: *mut c_void, data: *mut c_void) -> i32 {
    (*data.cast::<OnPress>())();
    0
}

impl Listener {
    /// On the main thread, where the presses then arrive too.
    pub fn start(
        shortcut: Shortcut,
        on_press: impl Fn() + Send + 'static,
        _on_problem: impl FnOnce(Problem) + Send + 'static,
    ) -> Result<Self, Problem> {
        if matches!(shortcut.key, Key::Modifier(_) | Key::Mouse(_)) {
            return Ok(Self::Watched(watch(shortcut, on_press)));
        }
        Registered::start(shortcut, on_press).map(Self::Registered)
    }

    pub fn refresh(&self) {}
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Self::Watched(stopping) = self {
            stopping.store(true, Relaxed);
        }
    }
}

impl Registered {
    fn start(shortcut: Shortcut, on_press: impl Fn() + Send + 'static) -> Result<Self, Problem> {
        let place = code(shortcut.key).ok_or_else(|| format!("this keyboard has no {shortcut}"))?;
        let held = shortcut.modifiers;
        let modifiers = u32::from(held.meta) << 8 | u32::from(held.shift) << 9 | u32::from(held.alt) << 11
            | u32::from(held.ctrl) << 12;
        let on_press: OnPress = Box::new(on_press);
        let on_press = NonNull::from(Box::leak(Box::new(on_press)));
        let mut this = Self { key: null_mut(), handler: null_mut(), on_press };
        let kind = EventType { class: u32::from_be_bytes(*b"keyb"), kind: 5 }; // pressed
        let id = Id { signature: u32::from_be_bytes(*b"OMic"), id: 1 };
        // Safety: as declared in CarbonEvents.h; the callback goes after both.
        let failed = unsafe {
            let target = GetApplicationEventTarget();
            InstallEventHandler(target, pressed, 1, &kind, on_press.as_ptr().cast(), &mut this.handler) != 0
                || RegisterEventHotKey(place, modifiers, id, target, 0, &mut this.key) != 0
        };
        if failed {
            return Err(Problem::Other(format!("{shortcut} is in use by another program")));
        }
        Ok(this)
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        // Safety: each was made by the function that these undo.
        unsafe {
            if !self.key.is_null() {
                UnregisterEventHotKey(self.key);
            }
            if !self.handler.is_null() {
                RemoveEventHandler(self.handler);
            }
            drop(Box::from_raw(self.on_press.as_ptr()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_where_apple_puts_them() {
        let places = [('a', 0), ('b', 11), ('t', 17), ('1', 18), ('p', 35), ('l', 37), ('m', 46), ('.', 47)];
        for (letter, place) in places {
            assert_eq!(code(Key::Letter(letter)), Some(place), "{letter}");
        }
        assert_eq!(code(Key::Letter('ç')), None);
    }

    #[test]
    fn the_system_takes_the_shortcut_and_gives_it_back() {
        for _ in 0..2 {
            Listener::start(Shortcut::parse("Ctrl+Alt+F18").unwrap(), || {}, |_| {}).expect("refused");
        }
        for text in ["Left Ctrl", "Mouse back"] {
            let shortcut = Shortcut::parse(text).unwrap();
            assert!(!is_held(shortcut.key), "nobody is touching this computer");
            Listener::start(shortcut, || {}, |_| {}).expect("refused");
        }
    }
}
