//! A shortcut of the system. Only hearing the key, without taking it from
//! the other programs, would need the permission that keyloggers ask for.

use super::{Key, Problem, Shortcut};
use std::ffi::c_void;
use std::ptr::{null_mut, NonNull};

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

/// Where each key is on Apple's keyboards, from 0.
const PLACES: &str = "asdfhgzxcv\0bqweryt123465=97-80]ou[ip\0lj'k;\\,/nm.";

fn code(key: Key) -> Option<u32> {
    match key {
        Key::Named(named) => named.mac.map(u32::from),
        Key::Letter('`') => Some(50),
        Key::Letter(letter) => PLACES.chars().position(|place| place == letter).map(|place| place as u32),
    }
}

type OnPress = Box<dyn Fn()>;

pub struct Listener {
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

    pub fn refresh(&self) {}
}

impl Drop for Listener {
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
    }
}
