//! Books and tablets of the Prague chapters that somebody reads aloud.
//!
//! The first numbers of [`Cue::Document`](super::Cue::Document) belong to the later chapters.

pub const GARINOL: u8 = 100;
pub const MERCURIO: u8 = 101;
/// The first of the tablets in the labyrinth.
pub const CAINE: u8 = 102;

/// The recording that carries the words of each page, and the title over it.
const PAGES: [(&str, &str); 7] = [
    ("Garinol_8_2_369", "Garinol's Journal"),
    ("Mercurio_8_3_384", "Mercurio's Journal"),
    ("Narrator_15_1_560", "The Chronicle of Caine"),
    ("Narrator_15_1_561", "The Chronicle of Caine"),
    ("Narrator_15_1_562", "The Chronicle of Caine"),
    ("Narrator_15_1_563", "The Chronicle of Caine"),
    ("Narrator_15_1_564", "The Chronicle of Caine"),
];

/// The tablets in the order in which they tell the story.
const TABLETS: [usize; 5] = [205, 203, 204, 202, 206];

/// The page that stands on this tablet.
pub fn tablet(key: usize) -> Option<u8> {
    let at = TABLETS.iter().position(|t| *t == key)?;
    Some(CAINE + at as u8)
}

fn page(n: u8) -> Option<&'static (&'static str, &'static str)> {
    PAGES.get(usize::from(n.checked_sub(GARINOL)?))
}

pub fn file(n: u8) -> &'static str {
    page(n).map_or("", |p| p.0)
}

pub fn title(n: u8) -> &'static str {
    page(n).map_or("Journal", |p| p.1)
}

/// Whether one of the pages is read in this recording.
pub fn read_in(sound: &[u8]) -> bool {
    PAGES
        .iter()
        .any(|p| p.0.as_bytes().eq_ignore_ascii_case(sound))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tablet_has_its_own_page() {
        let files: Vec<_> = TABLETS.iter().map(|k| file(tablet(*k).unwrap())).collect();
        for (i, name) in files.iter().enumerate() {
            assert_eq!(*name, format!("Narrator_15_1_{}", 560 + i));
        }
        assert_eq!(tablet(209), None);
        assert_eq!(title(0), "Journal");
        assert_eq!(file(200), "");
        assert!(read_in(b"garinol_8_2_369"));
    }
}
