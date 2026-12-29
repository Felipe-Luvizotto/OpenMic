//! Looks at the key, or button, many times a second. Unlike a shortcut of the system,
//! this leaves the key to the other programs too.

use super::{Key, Modifiers, Problem, Shortcut};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VkKeyScanW, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};

pub struct Listener(Arc<AtomicBool>);

fn code(key: Key) -> Option<i32> {
    match key {
        Key::Named(named) => Some(named.windows.into()),
        Key::Modifier(key) => Some(key.windows.into()),
        Key::Mouse(button) => Some(button.windows.into()),
        Key::Letter(letter) => {
            // By this keyboard's own layout; the high byte is its modifiers.
            let found = unsafe { VkKeyScanW(u16::try_from(letter as u32).ok()?) };
            (found != -1).then_some(i32::from(found & 0xff))
        }
    }
}

impl Listener {
    pub fn start(
        shortcut: Shortcut,
        on_press: impl Fn() + Send + 'static,
        _on_problem: impl FnOnce(Problem) + Send + 'static,
    ) -> Result<Self, Problem> {
        let key = code(shortcut.key).ok_or_else(|| format!("this keyboard has no {shortcut}"))?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        std::thread::spawn(move || {
            let is_down = |key: i32| unsafe { GetAsyncKeyState(key) } < 0;
            let mut held = is_down(key);
            while !stop.load(Relaxed) {
                let down = is_down(key);
                if down && !held {
                    let modifiers = Modifiers {
                        ctrl: is_down(VK_CONTROL.0.into()),
                        alt: is_down(VK_MENU.0.into()),
                        shift: is_down(VK_SHIFT.0.into()),
                        meta: is_down(VK_LWIN.0.into()) || is_down(VK_RWIN.0.into()),
                    };
                    if shortcut.modifiers.are_in(modifiers) {
                        on_press();
                    }
                }
                held = down;
                std::thread::sleep(Duration::from_millis(12));
            }
        });
        Ok(Self(stopping))
    }

    pub fn refresh(&self) {}
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, mouse_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP,
    };

    #[test]
    fn hears_the_key_once_and_no_other() {
        if std::env::var_os("OPENMIC_TEST_CABLE").is_none() {
            return;
        }
        let (pressed, presses) = channel();
        let shortcut = Shortcut::parse("F13").unwrap();
        let listener = Listener::start(shortcut, move || pressed.send(()).unwrap(), |_| {}).unwrap();
        let tap = |key: u8| {
            for flags in [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP] {
                unsafe { keybd_event(key, 0, flags, 0) };
                std::thread::sleep(Duration::from_millis(100));
            }
        };
        std::thread::sleep(Duration::from_millis(100));
        tap(0x7d); // F14
        assert!(presses.try_recv().is_err());
        tap(0x7c);
        tap(0x7c);
        assert_eq!(presses.try_iter().count(), 2);
        drop(listener);
        std::thread::sleep(Duration::from_millis(100));
        tap(0x7c);
        assert_eq!(presses.try_iter().count(), 0);
        assert_eq!(code(Key::Letter('p')), Some(0x50));

        let (pressed, presses) = channel();
        let _listener =
            Listener::start(Shortcut::parse("Mouse back").unwrap(), move || pressed.send(()).unwrap(), |_| {}).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        for (what, side) in [(MOUSEEVENTF_XDOWN, 2), (MOUSEEVENTF_XUP, 2), (MOUSEEVENTF_XDOWN, 1), (MOUSEEVENTF_XUP, 1)] {
            unsafe { mouse_event(what, 0, 0, side, 0) };
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(presses.try_iter().count(), 1);
    }
}
