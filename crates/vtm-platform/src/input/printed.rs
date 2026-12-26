//! What stands on the keys of the player's own keyboard. The codes mean places,
//! so on a German one the key called `Z` has a Y on it. Only what a player reads
//! asks here. The file formats keep the names of the places.

use std::sync::RwLock;

use super::Dik;

/// The writing keys of an English keyboard.
#[rustfmt::skip]
const ENGLISH: [(Dik, char); 47] = [
    (Dik::GRAVE, '`'), (Dik::KEY1, '1'), (Dik::KEY2, '2'), (Dik::KEY3, '3'), (Dik::KEY4, '4'), (Dik::KEY5, '5'),
    (Dik::KEY6, '6'), (Dik::KEY7, '7'), (Dik::KEY8, '8'), (Dik::KEY9, '9'), (Dik::KEY0, '0'), (Dik::MINUS, '-'),
    (Dik::EQUALS, '='), (Dik::Q, 'Q'), (Dik::W, 'W'), (Dik::E, 'E'), (Dik::R, 'R'), (Dik::T, 'T'), (Dik::Y, 'Y'),
    (Dik::U, 'U'), (Dik::I, 'I'), (Dik::O, 'O'), (Dik::P, 'P'), (Dik::LBRACKET, '['), (Dik::RBRACKET, ']'),
    (Dik::A, 'A'), (Dik::S, 'S'), (Dik::D, 'D'), (Dik::F, 'F'), (Dik::G, 'G'), (Dik::H, 'H'), (Dik::J, 'J'),
    (Dik::K, 'K'), (Dik::L, 'L'), (Dik::SEMICOLON, ';'), (Dik::APOSTROPHE, '\''), (Dik::BACKSLASH, '\\'),
    (Dik::Z, 'Z'), (Dik::X, 'X'), (Dik::C, 'C'), (Dik::V, 'V'), (Dik::B, 'B'), (Dik::N, 'N'), (Dik::M, 'M'),
    (Dik::COMMA, ','), (Dik::PERIOD, '.'), (Dik::SLASH, '/'),
];
/// Letters the window layer has no name for, known by a letter that has moved.
const GERMAN: [(Dik, char); 5] = [
    (Dik::MINUS, 'ß'),
    (Dik::EQUALS, '´'),
    (Dik::LBRACKET, 'Ü'),
    (Dik::SEMICOLON, 'Ö'),
    (Dik::APOSTROPHE, 'Ä'),
];
const FRENCH: [(Dik, char); 2] = [(Dik::APOSTROPHE, 'Ù'), (Dik::GRAVE, '²')];

/// The keys that differ from the English ones.
static PRINTED: RwLock<Vec<(Dik, char)>> = RwLock::new(Vec::new());

fn different(at: impl Fn(Dik) -> Option<char>) -> Vec<(Dik, char)> {
    let rest: &[(Dik, char)] = match (at(Dik::Y), at(Dik::Q)) {
        (Some('Z'), _) => &GERMAN,
        (_, Some('A')) => &FRENCH,
        _ => &[],
    };
    let known = |key| rest.iter().find(|r| r.0 == key).map(|r| r.1);
    let own = ENGLISH.iter().filter_map(|&(key, english)| {
        let c = at(key).or_else(|| known(key))?;
        (c != english).then_some((key, c))
    });
    own.collect()
}
/// The window says what each key writes, as a capital letter, when it opens.
pub fn learn(at: impl Fn(Dik) -> Option<char>) {
    if let Ok(mut now) = PRINTED.write() {
        *now = different(at);
    }
}
/// The player has changed the keyboard since: this key writes something else.
pub fn stale(key: Dik, writes: Option<char>) -> bool {
    let english = ENGLISH.iter().find(|e| e.0 == key).map(|e| e.1);
    let (Some(english), Some(c)) = (english, writes) else {
        return false;
    };
    key.printed().unwrap_or(english) != c
}
impl Dik {
    /// The one sign on this key. `None` for Space, Enter, F1 and their like.
    pub fn sign(self) -> Option<char> {
        let english = || ENGLISH.iter().find(|e| e.0 == self).map(|e| e.1);
        self.printed().or_else(english)
    }
    /// What stands on this key, if not what an English keyboard has there.
    pub fn printed(self) -> Option<char> {
        let all = PRINTED.read().ok()?;
        all.iter().find(|k| k.0 == self).map(|k| k.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(changed: &'static [(Dik, Option<char>)]) -> Vec<(Dik, char)> {
        different(|key| {
            let own = changed.iter().find(|c| c.0 == key).map(|c| c.1);
            own.unwrap_or_else(|| ENGLISH.iter().find(|e| e.0 == key).map(|e| e.1))
        })
    }

    #[test]
    fn an_english_keyboard_needs_nothing() {
        assert!(on(&[]).is_empty());
        assert_eq!(Dik::Z.printed(), None);
        assert!(!stale(Dik::Z, Some('Z')) && stale(Dik::Z, Some('Y')));
        assert!(!stale(Dik::F1, Some('Y')) && !stale(Dik::Z, None));
    }

    #[test]
    fn a_german_and_a_french_keyboard_say_what_stands_on_them() {
        let german = on(&[
            (Dik::Y, Some('Z')),
            (Dik::Z, Some('Y')),
            (Dik::MINUS, None),
            (Dik::EQUALS, None),
            (Dik::SLASH, Some('-')),
        ]);
        let has = |all: &[(Dik, char)], key, c| all.contains(&(key, c));
        assert!(has(&german, Dik::Z, 'Y') && has(&german, Dik::Y, 'Z'));
        assert!(has(&german, Dik::MINUS, 'ß') && has(&german, Dik::EQUALS, '´'));
        assert_eq!(german.len(), 5);
        let french = on(&[(Dik::Q, Some('A')), (Dik::A, Some('Q')), (Dik::GRAVE, None)]);
        assert!(has(&french, Dik::A, 'Q') && has(&french, Dik::GRAVE, '²'));
        assert_eq!(french.len(), 3);
    }
}
