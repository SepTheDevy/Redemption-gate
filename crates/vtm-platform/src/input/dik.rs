//! DirectInput key codes and their mapping from SDL scancodes.
//!
//! The game's key bindings are stored as DirectInput key codes (the `DIK_*` values of the public `dinput.h`): the PC
//! set-1 scan code of the key, with bit 7 set for keys whose scan code carries the `E0` prefix. SDL reports keys as
//! scancodes, which are USB HID keyboard usage ids (public HID Usage Tables, page 7, plus SDL's own numbers from 257 on
//! for consumer keys). This module defines every DIK code and maps the scancodes onto them.

use std::fmt;

/// A DirectInput key code (`DIK_*`). Index into the 256-entry keyboard state.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Dik(pub u8);

macro_rules! dik_codes {
    ($($name:ident = $code:literal),* $(,)?) => {
        impl Dik {
            $(pub const $name: Dik = Dik($code);)*
        }

        /// Every DIK code defined by `dinput.h`, with its name (without the `DIK_` prefix), in code order.
        pub const ALL_CODES: &[(Dik, &str)] = &[$((Dik::$name, stringify!($name)),)*];
    };
}

#[rustfmt::skip]
dik_codes! {
    ESCAPE = 0x01,
    KEY1 = 0x02, KEY2 = 0x03, KEY3 = 0x04, KEY4 = 0x05, KEY5 = 0x06,
    KEY6 = 0x07, KEY7 = 0x08, KEY8 = 0x09, KEY9 = 0x0A, KEY0 = 0x0B,
    MINUS = 0x0C, EQUALS = 0x0D, BACK = 0x0E, TAB = 0x0F,
    Q = 0x10, W = 0x11, E = 0x12, R = 0x13, T = 0x14, Y = 0x15, U = 0x16, I = 0x17, O = 0x18, P = 0x19,
    LBRACKET = 0x1A, RBRACKET = 0x1B, RETURN = 0x1C, LCONTROL = 0x1D,
    A = 0x1E, S = 0x1F, D = 0x20, F = 0x21, G = 0x22, H = 0x23, J = 0x24, K = 0x25, L = 0x26,
    SEMICOLON = 0x27, APOSTROPHE = 0x28, GRAVE = 0x29, LSHIFT = 0x2A, BACKSLASH = 0x2B,
    Z = 0x2C, X = 0x2D, C = 0x2E, V = 0x2F, B = 0x30, N = 0x31, M = 0x32,
    COMMA = 0x33, PERIOD = 0x34, SLASH = 0x35, RSHIFT = 0x36, MULTIPLY = 0x37, LMENU = 0x38, SPACE = 0x39,
    CAPITAL = 0x3A,
    F1 = 0x3B, F2 = 0x3C, F3 = 0x3D, F4 = 0x3E, F5 = 0x3F, F6 = 0x40, F7 = 0x41, F8 = 0x42, F9 = 0x43, F10 = 0x44,
    NUMLOCK = 0x45, SCROLL = 0x46,
    NUMPAD7 = 0x47, NUMPAD8 = 0x48, NUMPAD9 = 0x49, SUBTRACT = 0x4A,
    NUMPAD4 = 0x4B, NUMPAD5 = 0x4C, NUMPAD6 = 0x4D, ADD = 0x4E,
    NUMPAD1 = 0x4F, NUMPAD2 = 0x50, NUMPAD3 = 0x51, NUMPAD0 = 0x52, DECIMAL = 0x53,
    OEM_102 = 0x56, F11 = 0x57, F12 = 0x58,
    F13 = 0x64, F14 = 0x65, F15 = 0x66,
    KANA = 0x70, ABNT_C1 = 0x73, CONVERT = 0x79, NOCONVERT = 0x7B, YEN = 0x7D, ABNT_C2 = 0x7E,
    NUMPADEQUALS = 0x8D, PREVTRACK = 0x90, AT = 0x91, COLON = 0x92, UNDERLINE = 0x93, KANJI = 0x94,
    STOP = 0x95, AX = 0x96, UNLABELED = 0x97, NEXTTRACK = 0x99, NUMPADENTER = 0x9C, RCONTROL = 0x9D,
    MUTE = 0xA0, CALCULATOR = 0xA1, PLAYPAUSE = 0xA2, MEDIASTOP = 0xA4, VOLUMEDOWN = 0xAE, VOLUMEUP = 0xB0,
    WEBHOME = 0xB2, NUMPADCOMMA = 0xB3, DIVIDE = 0xB5, SYSRQ = 0xB7, RMENU = 0xB8, PAUSE = 0xC5,
    HOME = 0xC7, UP = 0xC8, PRIOR = 0xC9, LEFT = 0xCB, RIGHT = 0xCD, END = 0xCF, DOWN = 0xD0, NEXT = 0xD1,
    INSERT = 0xD2, DELETE = 0xD3, LWIN = 0xDB, RWIN = 0xDC, APPS = 0xDD, POWER = 0xDE, SLEEP = 0xDF,
    WAKE = 0xE3, WEBSEARCH = 0xE5, WEBFAVORITES = 0xE6, WEBREFRESH = 0xE7, WEBSTOP = 0xE8,
    WEBFORWARD = 0xE9, WEBBACK = 0xEA, MYCOMPUTER = 0xEB, MAIL = 0xEC, MEDIASELECT = 0xED,
}

impl Dik {
    /// The raw code (index into the keyboard state).
    pub const fn code(self) -> u8 {
        self.0
    }

    /// The `dinput.h` name without the `DIK_` prefix (digits as `KEY0`..`KEY9`), `None` for an undefined code.
    pub fn name(self) -> Option<&'static str> {
        ALL_CODES.iter().find(|(d, _)| *d == self).map(|(_, n)| *n)
    }

    /// True for the keys whose set-1 scan code has the `E0` prefix (bit 7 of the code).
    pub const fn is_extended(self) -> bool {
        self.0 & 0x80 != 0
    }

    /// The canonical SDL scancode of this key (inverse of [`from_scancode`]); `None` when SDL has no key for it.
    pub fn to_scancode(self) -> Option<u32> {
        SCANCODE_TO_DIK
            .iter()
            .find(|(_, d)| *d == self)
            .map(|(sc, _)| *sc)
    }

    /// A key named as in the scenario format: `A`..`Z`, `0`..`9`, `F1`..`F12`,
    /// `ESCAPE`, `ENTER`, `SPACE`, `TAB`, `GRAVE`, `MINUS`, `EQUALS`, `LEFT_BRACKET`, `RIGHT_BRACKET`, `UP`, `DOWN`,
    /// `LEFT`, `RIGHT`, `NUMPAD0`..`NUMPAD9`. Also accepts every [`Dik::name`]. Case-sensitive, like the format.
    pub fn from_key_name(name: &str) -> Option<Dik> {
        let scenario = match name {
            "ENTER" => Some(Dik::RETURN),
            "LEFT_BRACKET" => Some(Dik::LBRACKET),
            "RIGHT_BRACKET" => Some(Dik::RBRACKET),
            _ => None,
        };
        if scenario.is_some() {
            return scenario;
        }
        if name.len() == 1 && name.as_bytes()[0].is_ascii_digit() {
            let key = format!("KEY{name}");
            return ALL_CODES.iter().find(|(_, n)| *n == key).map(|(d, _)| *d);
        }
        ALL_CODES.iter().find(|(_, n)| *n == name).map(|(d, _)| *d)
    }
}

impl fmt::Debug for Dik {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(n) => write!(f, "Dik::{n}"),
            None => write!(f, "Dik({:#04x})", self.0),
        }
    }
}

impl fmt::Display for Dik {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(n) => f.write_str(n),
            None => write!(f, "{:#04x}", self.0),
        }
    }
}

#[rustfmt::skip]
/// SDL scancode -> DIK code, one row per scancode that has a DirectInput code. The first row of a code is the canonical
/// scancode for [`Dik::to_scancode`]. Scancode numbers: USB HID usage ids (keyboard page) as SDL3 defines them.
const SCANCODE_TO_DIK: &[(u32, Dik)] = &[
    // letters
    (4, Dik::A), (5, Dik::B), (6, Dik::C), (7, Dik::D), (8, Dik::E), (9, Dik::F), (10, Dik::G), (11, Dik::H),
    (12, Dik::I), (13, Dik::J), (14, Dik::K), (15, Dik::L), (16, Dik::M), (17, Dik::N), (18, Dik::O), (19, Dik::P),
    (20, Dik::Q), (21, Dik::R), (22, Dik::S), (23, Dik::T), (24, Dik::U), (25, Dik::V), (26, Dik::W), (27, Dik::X),
    (28, Dik::Y), (29, Dik::Z),
    // digit row
    (30, Dik::KEY1), (31, Dik::KEY2), (32, Dik::KEY3), (33, Dik::KEY4), (34, Dik::KEY5), (35, Dik::KEY6),
    (36, Dik::KEY7), (37, Dik::KEY8), (38, Dik::KEY9), (39, Dik::KEY0),
    // editing and punctuation
    (40, Dik::RETURN), (41, Dik::ESCAPE), (42, Dik::BACK), (43, Dik::TAB), (44, Dik::SPACE),
    (45, Dik::MINUS), (46, Dik::EQUALS), (47, Dik::LBRACKET), (48, Dik::RBRACKET), (49, Dik::BACKSLASH),
    // non-US "#" (ISO key left of Return) produces the same scan code as the US backslash key
    (50, Dik::BACKSLASH),
    (51, Dik::SEMICOLON), (52, Dik::APOSTROPHE), (53, Dik::GRAVE), (54, Dik::COMMA), (55, Dik::PERIOD),
    (56, Dik::SLASH), (57, Dik::CAPITAL),
    // function keys
    (58, Dik::F1), (59, Dik::F2), (60, Dik::F3), (61, Dik::F4), (62, Dik::F5), (63, Dik::F6), (64, Dik::F7),
    (65, Dik::F8), (66, Dik::F9), (67, Dik::F10), (68, Dik::F11), (69, Dik::F12),
    // print screen, scroll lock, pause, navigation block, arrows
    (70, Dik::SYSRQ), (71, Dik::SCROLL), (72, Dik::PAUSE), (73, Dik::INSERT), (74, Dik::HOME), (75, Dik::PRIOR),
    (76, Dik::DELETE), (77, Dik::END), (78, Dik::NEXT), (79, Dik::RIGHT), (80, Dik::LEFT), (81, Dik::DOWN),
    (82, Dik::UP),
    // keypad
    (83, Dik::NUMLOCK), (84, Dik::DIVIDE), (85, Dik::MULTIPLY), (86, Dik::SUBTRACT), (87, Dik::ADD),
    (88, Dik::NUMPADENTER), (89, Dik::NUMPAD1), (90, Dik::NUMPAD2), (91, Dik::NUMPAD3), (92, Dik::NUMPAD4),
    (93, Dik::NUMPAD5), (94, Dik::NUMPAD6), (95, Dik::NUMPAD7), (96, Dik::NUMPAD8), (97, Dik::NUMPAD9),
    (98, Dik::NUMPAD0), (99, Dik::DECIMAL),
    // ISO key between left Shift and Z, the context-menu key, power, keypad "="
    (100, Dik::OEM_102), (101, Dik::APPS), (102, Dik::POWER), (103, Dik::NUMPADEQUALS),
    (104, Dik::F13), (105, Dik::F14), (106, Dik::F15),
    (120, Dik::STOP), (127, Dik::MUTE), (128, Dik::VOLUMEUP), (129, Dik::VOLUMEDOWN),
    (133, Dik::NUMPADCOMMA),
    // international keys: Ro (Brazilian / Japanese "/"), Katakana/Hiragana, Yen, Henkan, Muhenkan
    (135, Dik::ABNT_C1), (136, Dik::KANA), (137, Dik::YEN), (138, Dik::CONVERT), (139, Dik::NOCONVERT),
    // modifiers
    (224, Dik::LCONTROL), (225, Dik::LSHIFT), (226, Dik::LMENU), (227, Dik::LWIN),
    (228, Dik::RCONTROL), (229, Dik::RSHIFT), (230, Dik::RMENU), (231, Dik::RWIN),
    // SDL's consumer-page keys
    (258, Dik::SLEEP), (259, Dik::WAKE), (267, Dik::NEXTTRACK), (268, Dik::PREVTRACK), (269, Dik::MEDIASTOP),
    (271, Dik::PLAYPAUSE), (272, Dik::MEDIASELECT), (280, Dik::WEBSEARCH), (281, Dik::WEBHOME),
    (282, Dik::WEBBACK), (283, Dik::WEBFORWARD), (284, Dik::WEBSTOP), (285, Dik::WEBREFRESH),
    (286, Dik::WEBFAVORITES),
];

/// The DIK code of an SDL scancode; `None` for a key DirectInput has no code for.
pub fn from_scancode(scancode: u32) -> Option<Dik> {
    SCANCODE_TO_DIK
        .iter()
        .find(|(sc, _)| *sc == scancode)
        .map(|(_, d)| *d)
}

/// Every (scancode, DIK) pair of the map, for tests and tools.
pub fn scancode_map() -> &'static [(u32, Dik)] {
    SCANCODE_TO_DIK
}
