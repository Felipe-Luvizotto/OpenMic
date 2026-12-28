//! One key of the person's choice, heard whatever window is in front.
//!
//! Where the system allows it the key still reaches the other programs, so a
//! game that uses it too goes on working. That is not possible on macOS nor
//! on the desktops that keep the shortcuts themselves (KDE, GNOME).

#[cfg(target_os = "linux")]
#[path = "hotkey_linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "hotkey_macos.rs"]
mod system;
#[cfg(windows)]
#[path = "hotkey_windows.rs"]
mod system;

pub use system::Listener;

#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// This desktop has no way for programs to hear keys: a shortcut made in
    /// its own settings can run `openmic mute`.
    Unsupported,
    Other(String),
}

impl From<String> for Problem {
    fn from(error: String) -> Self {
        Self::Other(error)
    }
}

/// A key that doesn't write anything.
#[derive(Debug, PartialEq)]
#[allow(dead_code)] // each system uses its own column
pub struct Named {
    pub label: &'static str,
    /// What the window gets when it is pressed.
    typed: char,
    /// Its name and number on Linux.
    pub xkb: &'static str,
    pub keysym: u32,
    pub windows: u16,
    pub mac: Option<u16>,
}

macro_rules! named {
    ($($label:literal $typed:literal $xkb:literal $keysym:literal $windows:literal $mac:expr;)*) => {
        &[$(Named { label: $label, typed: $typed, xkb: $xkb, keysym: $keysym, windows: $windows, mac: $mac }),*]
    };
}

const NAMED: &[Named] = named! {
    "F1" '\u{F704}' "F1" 0xffbe 0x70 Some(122);
    "F2" '\u{F705}' "F2" 0xffbf 0x71 Some(120);
    "F3" '\u{F706}' "F3" 0xffc0 0x72 Some(99);
    "F4" '\u{F707}' "F4" 0xffc1 0x73 Some(118);
    "F5" '\u{F708}' "F5" 0xffc2 0x74 Some(96);
    "F6" '\u{F709}' "F6" 0xffc3 0x75 Some(97);
    "F7" '\u{F70A}' "F7" 0xffc4 0x76 Some(98);
    "F8" '\u{F70B}' "F8" 0xffc5 0x77 Some(100);
    "F9" '\u{F70C}' "F9" 0xffc6 0x78 Some(101);
    "F10" '\u{F70D}' "F10" 0xffc7 0x79 Some(109);
    "F11" '\u{F70E}' "F11" 0xffc8 0x7a Some(103);
    "F12" '\u{F70F}' "F12" 0xffc9 0x7b Some(111);
    "F13" '\u{F710}' "F13" 0xffca 0x7c Some(105);
    "F14" '\u{F711}' "F14" 0xffcb 0x7d Some(107);
    "F15" '\u{F712}' "F15" 0xffcc 0x7e Some(113);
    "F16" '\u{F713}' "F16" 0xffcd 0x7f Some(106);
    "F17" '\u{F714}' "F17" 0xffce 0x80 Some(64);
    "F18" '\u{F715}' "F18" 0xffcf 0x81 Some(79);
    "F19" '\u{F716}' "F19" 0xffd0 0x82 Some(80);
    "F20" '\u{F717}' "F20" 0xffd1 0x83 Some(90);
    "F21" '\u{F718}' "F21" 0xffd2 0x84 None;
    "F22" '\u{F719}' "F22" 0xffd3 0x85 None;
    "F23" '\u{F71A}' "F23" 0xffd4 0x86 None;
    "F24" '\u{F71B}' "F24" 0xffd5 0x87 None;
    "Insert" '\u{F727}' "Insert" 0xff63 0x2d None;
    "Delete" '\u{007F}' "Delete" 0xffff 0x2e Some(117);
    "Home" '\u{F729}' "Home" 0xff50 0x24 Some(115);
    "End" '\u{F72B}' "End" 0xff57 0x23 Some(119);
    "Page Up" '\u{F72C}' "Prior" 0xff55 0x21 Some(116);
    "Page Down" '\u{F72D}' "Next" 0xff56 0x22 Some(121);
    "Scroll Lock" '\u{F72F}' "Scroll_Lock" 0xff14 0x91 None;
    "Pause" '\u{F730}' "Pause" 0xff13 0x13 None;
    "Menu" '\u{F735}' "Menu" 0xff67 0x5d None;
    "Up" '\u{F700}' "Up" 0xff52 0x26 Some(126);
    "Down" '\u{F701}' "Down" 0xff54 0x28 Some(125);
    "Left" '\u{F702}' "Left" 0xff51 0x25 Some(123);
    "Right" '\u{F703}' "Right" 0xff53 0x27 Some(124);
    "Space" ' ' "space" 0x20 0x20 Some(49);
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Named(&'static Named),
    /// In lower case.
    Letter(char),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Windows key, or Command.
    pub meta: bool,
}

impl Modifiers {
    /// Whether these are held, whatever else is: in a game, some always are.
    #[allow(dead_code)]
    fn are_in(self, held: Self) -> bool {
        (held.ctrl || !self.ctrl) && (held.alt || !self.alt) && (held.shift || !self.shift) && (held.meta || !self.meta)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Shortcut {
    /// From a key pressed in the window. `None` for what can't be used, such
    /// as a modifier that is still waiting for its key.
    pub fn from_typed(text: &str, modifiers: Modifiers) -> Option<Self> {
        let mut letters = text.chars();
        let (typed, None) = (letters.next()?, letters.next()) else { return None };
        if let Some(named) = NAMED.iter().find(|named| named.typed == typed) {
            return Some(Self { modifiers, key: Key::Named(named) });
        }
        // The others that don't write are in these ranges.
        if typed.is_control() || typed.is_whitespace() || ('\u{E000}'..='\u{F8FF}').contains(&typed) {
            return None;
        }
        Some(Self { modifiers, key: Key::Letter(typed.to_lowercase().next()?) })
    }

    /// The opposite of `to_string`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = Modifiers::default();
        let mut rest = text;
        loop {
            let (held, after) = match rest.split_once('+') {
                Some(("Ctrl", after)) => (&mut modifiers.ctrl, after),
                Some(("Alt", after)) => (&mut modifiers.alt, after),
                Some(("Shift", after)) => (&mut modifiers.shift, after),
                Some(("Super", after)) => (&mut modifiers.meta, after),
                _ => break,
            };
            *held = true;
            rest = after;
        }
        if let Some(named) = NAMED.iter().find(|named| named.label == rest) {
            return Some(Self { modifiers, key: Key::Named(named) });
        }
        Self::from_typed(rest, modifiers)
    }
}

impl std::fmt::Display for Shortcut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Modifiers { ctrl, alt, shift, meta } = self.modifiers;
        for (held, name) in [(ctrl, "Ctrl+"), (alt, "Alt+"), (shift, "Shift+"), (meta, "Super+")] {
            if held {
                f.write_str(name)?;
            }
        }
        match self.key {
            Key::Named(named) => f.write_str(named.label),
            Key::Letter(letter) => write!(f, "{}", letter.to_uppercase()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_shown_is_what_is_saved() {
        let ctrl = Modifiers { ctrl: true, ..Default::default() };
        for (typed, modifiers, shown) in [
            ("\u{F70C}", Modifiers::default(), "F9"),
            ("p", Modifiers::default(), "P"),
            ("P", Modifiers { shift: true, ..ctrl }, "Ctrl+Shift+P"),
            ("ç", Modifiers::default(), "Ç"),
            ("+", ctrl, "Ctrl++"),
            ("\u{F730}", Modifiers::default(), "Pause"),
            (" ", ctrl, "Ctrl+Space"),
        ] {
            let shortcut = Shortcut::from_typed(typed, modifiers).unwrap();
            assert_eq!(shortcut.to_string(), shown);
            assert_eq!(Shortcut::parse(shown), Some(shortcut), "{shown}");
        }
    }

    #[test]
    fn no_key_is_no_shortcut() {
        for text in ["", "Ctrl+", "Nonsense", "\u{0010}", "\u{0011}", "\n", "\u{1b}", "\u{8}"] {
            assert_eq!(Shortcut::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn other_modifiers_may_be_held_but_none_missing() {
        let shift = Modifiers { shift: true, ..Default::default() };
        assert!(Modifiers::default().are_in(shift));
        assert!(!shift.are_in(Modifiers::default()));
    }
}
