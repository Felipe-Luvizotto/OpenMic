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
    /// This desktop only offers keys that aren't Ctrl, Shift or Alt alone.
    OnlyKeys,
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

/// Ctrl, Shift or Alt, on its own.
#[derive(Debug, PartialEq)]
#[allow(dead_code)]
pub struct ModifierKey {
    pub label: &'static str,
    pub portuguese: &'static str,
    typed: char,
    pub keysyms: &'static [u32],
    /// Where it is on every keyboard, as Linux counts.
    pub keycode: u32,
    pub windows: u16,
    /// Its bit among the keys being held.
    pub mac: u64,
}

const MODIFIER_KEYS: &[ModifierKey] = &[
    ModifierKey { label: "Left Ctrl", portuguese: "Ctrl esquerdo", typed: '\u{11}', keysyms: &[0xffe3], keycode: 37, windows: 0xa2, mac: 0x1 },
    ModifierKey { label: "Right Ctrl", portuguese: "Ctrl direito", typed: '\u{16}', keysyms: &[0xffe4], keycode: 105, windows: 0xa3, mac: 0x2000 },
    ModifierKey { label: "Left Shift", portuguese: "Shift esquerdo", typed: '\u{10}', keysyms: &[0xffe1], keycode: 50, windows: 0xa0, mac: 0x2 },
    ModifierKey { label: "Right Shift", portuguese: "Shift direito", typed: '\u{15}', keysyms: &[0xffe2], keycode: 62, windows: 0xa1, mac: 0x4 },
    ModifierKey { label: "Left Alt", portuguese: "Alt esquerdo", typed: '\u{12}', keysyms: &[0xffe9], keycode: 64, windows: 0xa4, mac: 0x20 },
    // Alt Gr on many keyboards, which has a symbol of its own.
    ModifierKey { label: "Right Alt", portuguese: "Alt direito", typed: '\u{13}', keysyms: &[0xffea, 0xfe03], keycode: 108, windows: 0xa5, mac: 0x40 },
];

/// Left and right would leave the computer without a mouse.
#[derive(Debug, PartialEq)]
#[allow(dead_code)]
pub struct MouseButton {
    pub label: &'static str,
    pub portuguese: &'static str,
    /// What the window calls it.
    typed: &'static str,
    pub linux: u32,
    pub x11: u32,
    pub windows: u16,
    pub mac: u32,
}

const MOUSE_BUTTONS: &[MouseButton] = &[
    MouseButton { label: "Middle click", portuguese: "Clique do scroll", typed: "middle", linux: 274, x11: 2, windows: 4, mac: 2 },
    MouseButton { label: "Mouse back", portuguese: "Mouse: voltar", typed: "back", linux: 275, x11: 8, windows: 5, mac: 3 },
    MouseButton { label: "Mouse forward", portuguese: "Mouse: avançar", typed: "forward", linux: 276, x11: 9, windows: 6, mac: 4 },
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Named(&'static Named),
    Modifier(&'static ModifierKey),
    Mouse(&'static MouseButton),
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

    /// From a modifier let go before any other key was pressed.
    pub fn from_modifier(text: &str) -> Option<Self> {
        let key = MODIFIER_KEYS.iter().find(|key| text.chars().eq([key.typed]))?;
        Some(Self { modifiers: Modifiers::default(), key: Key::Modifier(key) })
    }

    pub fn from_mouse(button: &str, modifiers: Modifiers) -> Option<Self> {
        let button = MOUSE_BUTTONS.iter().find(|known| known.typed == button)?;
        Some(Self { modifiers, key: Key::Mouse(button) })
    }

    /// For people, who may not speak English.
    pub fn describe(&self, portuguese: bool) -> String {
        let (label, local) = match self.key {
            Key::Modifier(key) if portuguese => (key.label, key.portuguese),
            Key::Mouse(button) if portuguese => (button.label, button.portuguese),
            _ => return self.to_string(),
        };
        self.to_string().replace(label, local)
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
        if let Some(key) = MODIFIER_KEYS.iter().find(|key| key.label == rest) {
            return Some(Self { modifiers, key: Key::Modifier(key) });
        }
        if let Some(button) = MOUSE_BUTTONS.iter().find(|button| button.label == rest) {
            return Some(Self { modifiers, key: Key::Mouse(button) });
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
            Key::Modifier(key) => f.write_str(key.label),
            Key::Mouse(button) => f.write_str(button.label),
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
    fn modifiers_alone_and_the_mouse_count_too() {
        let ctrl = Shortcut::from_modifier("\u{11}").unwrap();
        assert_eq!((ctrl.to_string(), ctrl.describe(true)), ("Left Ctrl".into(), "Ctrl esquerdo".into()));
        assert_eq!(Shortcut::parse("Left Ctrl"), Some(ctrl));
        let shift = Modifiers { shift: true, ..Default::default() };
        let side = Shortcut::from_mouse("back", shift).unwrap();
        assert_eq!((side.to_string(), side.describe(true)), ("Shift+Mouse back".into(), "Shift+Mouse: voltar".into()));
        assert_eq!(Shortcut::parse("Shift+Mouse back"), Some(side));
        assert_eq!((Shortcut::from_modifier("a"), Shortcut::from_mouse("left", shift)), (None, None));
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
