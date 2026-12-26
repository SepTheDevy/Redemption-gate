//! Keys as the interface sees them, and one line of text with a caret and a
//! selection. Places are counted in letters, not bytes.
use super::gesture::Mods;
use vtm_platform::input::Dik;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Code {
    /// Letters in upper case, digits and signs as printed on the key.
    Char(char),
    F(u8),
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
    Esc,
    Tab,
    Space,
    Back,
    Delete,
    /// The menu key of the keyboard.
    Menu,
}
impl Code {
    /// `None` for the shift keys and everything the interface does not use.
    pub fn of(key: Dik) -> Option<Self> {
        if let Some(own) = key.printed() {
            return Some(Self::Char(own));
        }
        Some(match key {
            Dik::ESCAPE => Self::Esc,
            Dik::BACK => Self::Back,
            Dik::TAB => Self::Tab,
            Dik::RETURN | Dik::NUMPADENTER => Self::Enter,
            Dik::SPACE => Self::Space,
            Dik::UP => Self::Up,
            Dik::DOWN => Self::Down,
            Dik::LEFT => Self::Left,
            Dik::RIGHT => Self::Right,
            Dik::HOME => Self::Home,
            Dik::END => Self::End,
            Dik::PRIOR => Self::PageUp,
            Dik::NEXT => Self::PageDown,
            Dik::DELETE => Self::Delete,
            Dik::APPS => Self::Menu,
            Dik::MINUS | Dik::SUBTRACT => Self::Char('-'),
            Dik::EQUALS => Self::Char('='),
            Dik::ADD => Self::Char('+'),
            Dik::COMMA => Self::Char(','),
            Dik::PERIOD | Dik::DECIMAL => Self::Char('.'),
            Dik::SLASH => Self::Char('/'),
            Dik::APOSTROPHE => Self::Char('\''),
            _ => {
                let name = key.name()?;
                let digit = name.strip_prefix("KEY").or(name.strip_prefix("NUMPAD"));
                let one = digit.unwrap_or(name);
                let mut letters = one.chars();
                match (letters.next()?, letters.as_str()) {
                    (c, "") if c.is_ascii_alphanumeric() => Self::Char(c),
                    ('F', n) => Self::F(n.parse().ok()?),
                    _ => return None,
                }
            }
        })
    }
}

/// One key going down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub code: Code,
    pub mods: Mods,
    /// The letter the key writes, if the platform knows it.
    pub text: Option<char>,
    /// Sent again because the key is held.
    pub repeat: bool,
}
impl Stroke {
    /// Fills in the letter of an English keyboard.
    pub fn new(code: Code, mods: Mods) -> Self {
        let text = match code {
            _ if mods.ctrl || mods.alt => None,
            Code::Char(c) if mods.shift => Some(c),
            Code::Char(c) => Some(c.to_ascii_lowercase()),
            Code::Space => Some(' '),
            _ => None,
        };
        Self {
            code,
            mods,
            text,
            repeat: false,
        }
    }
    /// Holding these down goes on; everything else acts once.
    pub fn repeats(&self) -> bool {
        matches!(
            self.code,
            Code::Up
                | Code::Down
                | Code::Left
                | Code::Right
                | Code::PageUp
                | Code::PageDown
                | Code::Back
                | Code::Delete
                | Code::Char('+' | '-' | '=')
        )
    }
    /// "Ctrl+A", "Shift+F10", "Esc". For tests and settings.
    pub fn parse(name: &str) -> Option<Self> {
        let mut mods = Mods::default();
        let mut rest = name;
        while let Some((head, tail)) = rest.split_once('+').filter(|(_, t)| !t.is_empty()) {
            match head {
                "Ctrl" => mods.ctrl = true,
                "Shift" => mods.shift = true,
                "Alt" => mods.alt = true,
                _ => return None,
            }
            rest = tail;
        }
        let code = match rest {
            "Up" => Code::Up,
            "Down" => Code::Down,
            "Left" => Code::Left,
            "Right" => Code::Right,
            "Home" => Code::Home,
            "End" => Code::End,
            "PageUp" => Code::PageUp,
            "PageDown" => Code::PageDown,
            "Enter" => Code::Enter,
            "Esc" => Code::Esc,
            "Tab" => Code::Tab,
            "Space" => Code::Space,
            "Back" => Code::Back,
            "Delete" => Code::Delete,
            "Menu" => Code::Menu,
            _ => {
                let mut letters = rest.chars();
                match (letters.next()?, letters.as_str()) {
                    (c, "") => Code::Char(c.to_ascii_uppercase()),
                    ('F', n) => Code::F(n.parse().ok()?),
                    _ => return None,
                }
            }
        };
        Some(Self::new(code, mods))
    }
}

/// One line of text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    text: Vec<char>,
    caret: usize,
    /// The other end of the selection.
    mark: usize,
    most: usize,
    digits: bool,
}
impl Entry {
    /// All of it is selected, so that typing replaces it.
    pub fn new(text: &str, most: usize) -> Self {
        let text: Vec<char> = text
            .chars()
            .filter(|c| !c.is_control())
            .take(most)
            .collect();
        Self {
            caret: text.len(),
            mark: 0,
            text,
            most,
            digits: false,
        }
    }
    pub fn number(n: u16) -> Self {
        Self {
            digits: true,
            ..Self::new(&n.to_string(), 5)
        }
    }
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }
    pub fn caret(&self) -> usize {
        self.caret
    }
    /// The selected letters, from and to.
    pub fn chosen(&self) -> (usize, usize) {
        (self.caret.min(self.mark), self.caret.max(self.mark))
    }
    pub fn select_all(&mut self) {
        (self.mark, self.caret) = (0, self.text.len());
    }
    /// The caret goes before this letter; with Shift the selection grows.
    pub fn go(&mut self, to: usize, grow: bool) {
        self.caret = to.min(self.text.len());
        if !grow {
            self.mark = self.caret;
        }
    }
    pub fn write(&mut self, c: char) {
        if c.is_control() || (self.digits && !c.is_ascii_digit()) {
            return;
        }
        let (a, b) = self.chosen();
        if self.text.len() - (b - a) < self.most {
            self.text.splice(a..b, [c]);
            self.go(a + 1, false);
        }
    }
    fn cut(&mut self, a: usize, b: usize) {
        self.text.drain(a..b);
        self.go(a, false);
    }
    fn word(&self, right: bool) -> usize {
        let gap = |i: usize| self.text[i].is_whitespace();
        let mut i = self.caret;
        if right {
            while i < self.text.len() && !gap(i) {
                i += 1;
            }
            while i < self.text.len() && gap(i) {
                i += 1;
            }
        } else {
            while i > 0 && gap(i - 1) {
                i -= 1;
            }
            while i > 0 && !gap(i - 1) {
                i -= 1;
            }
        }
        i
    }
    /// Whether the key belonged to the text.
    pub fn stroke(&mut self, s: Stroke) -> bool {
        let (a, b) = self.chosen();
        let grow = s.mods.shift;
        match s.code {
            Code::Left if s.mods.ctrl => self.go(self.word(false), grow),
            Code::Right if s.mods.ctrl => self.go(self.word(true), grow),
            // Without Shift a selection collapses to its end.
            Code::Left if a < b && !grow => self.go(a, false),
            Code::Right if a < b && !grow => self.go(b, false),
            Code::Left => self.go(self.caret.saturating_sub(1), grow),
            Code::Right => self.go(self.caret + 1, grow),
            Code::Home => self.go(0, grow),
            Code::End => self.go(self.text.len(), grow),
            Code::Back | Code::Delete if a < b => self.cut(a, b),
            Code::Back if s.mods.ctrl => self.cut(self.word(false), a),
            Code::Delete if s.mods.ctrl => self.cut(a, self.word(true)),
            Code::Back => self.cut(a.saturating_sub(1), a),
            Code::Delete => self.cut(a, (a + 1).min(self.text.len())),
            Code::Char('A') if s.mods.ctrl => self.select_all(),
            _ => match s.text {
                Some(c) => self.write(c),
                None => return false,
            },
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(e: &mut Entry, names: &[&str]) {
        for n in names {
            let s = Stroke::parse(n).unwrap();
            assert!(e.stroke(s), "{n}");
        }
    }

    #[test]
    fn typing_replaces_what_is_selected() {
        let mut e = Entry::new("Old name", 12);
        keys(&mut e, &["Shift+N", "e", "w"]);
        assert_eq!((e.text().as_str(), e.caret()), ("New", 3));
        keys(&mut e, &["Home", "Shift+Right", "Shift+Right", "Delete"]);
        assert_eq!((e.text().as_str(), e.caret()), ("w", 0));
        keys(&mut e, &["Back", "End", "Back", "Back", "Delete"]);
        assert_eq!(e.text(), "");
    }

    #[test]
    fn caret_words_and_all() {
        let mut e = Entry::new("iron axe old", 20);
        keys(&mut e, &["Right", "Ctrl+Left"]);
        assert_eq!(e.caret(), 9);
        keys(&mut e, &["Ctrl+Back"]);
        assert_eq!(e.text(), "iron old");
        keys(&mut e, &["Shift+Home"]);
        assert_eq!(e.chosen(), (0, 5));
        keys(&mut e, &["Left", "Ctrl+Delete"]);
        assert_eq!(e.text(), "old");
        keys(&mut e, &["Ctrl+A", "x"]);
        assert_eq!(e.text(), "x");
        assert!(!e.stroke(Stroke::parse("F1").unwrap()), "left to the game");
        assert!(!e.stroke(Stroke::parse("Ctrl+Z").unwrap()));
    }

    #[test]
    fn length_digits_and_letters_of_several_bytes() {
        let mut e = Entry::new("ab", 3);
        keys(&mut e, &["End", "c", "d"]);
        assert_eq!(e.text(), "abc");
        let mut e = Entry::number(12);
        keys(&mut e, &["x", "7"]);
        assert_eq!(e.text(), "7");
        let mut e = Entry::new("Ährenöl", 9);
        keys(&mut e, &["End", "Back", "Back", "Home", "Delete"]);
        assert_eq!(e.text(), "hren");
    }

    #[test]
    fn platform_keys_get_their_name() {
        for (key, name) in [
            (Dik::A, "A"),
            (Dik::KEY1, "1"),
            (Dik::NUMPAD7, "7"),
            (Dik::F10, "F10"),
            (Dik::F, "F"),
            (Dik::NUMPADENTER, "Enter"),
            (Dik::APPS, "Menu"),
            (Dik::ADD, "+"),
        ] {
            let code = Stroke::parse(name).unwrap().code;
            assert_eq!(Code::of(key), Some(code), "{name}");
        }
        for key in [
            Dik::LSHIFT,
            Dik::RCONTROL,
            Dik::LMENU,
            Dik::MUTE,
            Dik::NUMLOCK,
        ] {
            assert_eq!(Code::of(key), None);
        }
    }
}
