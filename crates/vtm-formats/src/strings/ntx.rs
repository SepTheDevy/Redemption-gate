//! Episode texts `.ntx`: blocks with a name, a narration sound, a title and paragraphs.
//!
//! [`NtxFile::parse`] reads the line pieces of a file (2,046-byte pieces, split) into its blocks; [`EpisodeTexts`] is
//! the current set of a manifest (first definition wins).
//!
//! Implementation-defined points (none shipped; strings leaves them open): a `<TEXT` line while a block is open
//! drops the open block; VALUE and title text run up to the next `>` or, when there is none, to the line end; a
//! `<P` token without hexadecimal digits gives colour 0; paragraphs beyond 128 per block are ignored and paragraph
//! bytes beyond 8,191 are cut.

use crate::story_text::{NAME_MAX, cut, eq31, parse_dec, parse_hex, strip_line_end};

pub use crate::story_text::{Overflow, PIECE_2046 as PIECE};

/// Paragraphs per block.
pub const MAX_PARAGRAPHS: usize = 128;
/// Paragraph bytes.
pub const MAX_PARAGRAPH_BYTES: usize = 8191;
/// Title bytes.
pub const MAX_TITLE: usize = 128;

/// One paragraph: its colour and its bytes (line ends included).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paragraph {
    pub colour: u32,
    pub text: Vec<u8>,
}

/// A defined text block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextBlock {
    /// Case-folded, 31 bytes.
    pub name: Vec<u8>,
    /// Case-folded, 31 bytes.
    pub sound: Vec<u8>,
    pub value: i32,
    /// The current title when the block closed (case kept, 128 bytes).
    pub title: Vec<u8>,
    pub paragraphs: Vec<Paragraph>,
}

/// An episode-text file: its blocks closed with at least one paragraph (duplicates included), and the data lines of
/// the summary (strings §8: recognised tag lines split at SPACE/TAB, appended text lines as one token, all
/// without their line end).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NtxFile {
    pub blocks: Vec<TextBlock>,
    pub data: crate::story_text::DataLines,
}

enum Tag {
    Text,
    Close,
    P,
    Title,
}

fn tag_of(line: &[u8]) -> Option<Tag> {
    let starts = |p: &[u8]| line.len() >= p.len() && line[..p.len()].eq_ignore_ascii_case(p);
    if starts(b"</TEXT>") {
        Some(Tag::Close)
    } else if starts(b"<TEXT") {
        Some(Tag::Text)
    } else if starts(b"<TITLE") {
        Some(Tag::Title)
    } else if starts(b"<P") {
        Some(Tag::P)
    } else {
        None
    }
}

fn delim(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

/// The next token from `*p` (delimiters SPACE, TAB, CR, LF).
fn token<'a>(s: &'a [u8], p: &mut usize) -> Option<&'a [u8]> {
    while *p < s.len() && delim(s[*p]) {
        *p += 1;
    }
    let st = *p;
    while *p < s.len() && !delim(s[*p]) {
        *p += 1;
    }
    (*p > st).then(|| &s[st..*p])
}

/// The text up to the next `>` (or the line end).
fn up_to_gt(s: &[u8]) -> &[u8] {
    let s = strip_line_end(s);
    &s[..s.iter().position(|&b| b == b'>').unwrap_or(s.len())]
}

struct Open {
    name: Vec<u8>,
    sound: Vec<u8>,
    value: i32,
    paragraphs: Vec<Paragraph>,
    current: Option<Paragraph>,
}

impl Open {
    fn store_paragraph(&mut self) {
        if let Some(p) = self.current.take()
            && self.paragraphs.len() < MAX_PARAGRAPHS
        {
            self.paragraphs.push(p);
        }
    }
}

impl NtxFile {
    pub fn parse<L: AsRef<[u8]>>(lines: &[L]) -> NtxFile {
        let mut f = NtxFile::default();
        let mut title: Vec<u8> = Vec::new();
        let mut open: Option<Open> = None;
        let mut para_mode = false;
        for line in lines {
            let line = line.as_ref();
            match line.first() {
                None | Some(b' ' | b'\t' | b'\r' | b'\n') => continue,
                _ => {}
            }
            if !para_mode && (matches!(line[0], b';' | b'#') || line.starts_with(b"//")) {
                continue;
            }
            if line[0] == b'<' {
                let Some(tag) = tag_of(line) else { continue };
                let parts: Vec<&[u8]> = strip_line_end(line)
                    .split(|&b| b == b' ' || b == b'\t')
                    .filter(|t| !t.is_empty())
                    .collect();
                f.data.push(&parts);
                match tag {
                    Tag::Text => {
                        para_mode = false;
                        let folded = line.to_ascii_lowercase();
                        let mut p = 6.min(folded.len());
                        let name = token(&folded, &mut p);
                        let sound = token(&folded, &mut p);
                        while p < folded.len() && delim(folded[p]) {
                            p += 1;
                        }
                        let value = up_to_gt(&folded[p..]);
                        open = match (name, sound) {
                            (Some(n), Some(s)) if !value.is_empty() => Some(Open {
                                name: cut(n, NAME_MAX).to_vec(),
                                sound: cut(s, NAME_MAX).to_vec(),
                                value: parse_dec(value),
                                paragraphs: Vec::new(),
                                current: None,
                            }),
                            _ => None,
                        };
                    }
                    Tag::Title => {
                        if open.is_some() {
                            let mut s = &line[7.min(line.len())..];
                            while s.first() == Some(&b'>') {
                                s = &s[1..];
                            }
                            title = cut(up_to_gt(s), MAX_TITLE).to_vec();
                        }
                    }
                    Tag::P => {
                        let mut p = 3.min(line.len());
                        if let (Some(o), Some(tok)) = (open.as_mut(), token(line, &mut p)) {
                            o.store_paragraph();
                            o.current = Some(Paragraph {
                                colour: parse_hex(&tok.to_ascii_lowercase()).unwrap_or(0),
                                text: Vec::new(),
                            });
                            para_mode = true;
                        }
                    }
                    Tag::Close => {
                        para_mode = false;
                        if let Some(mut o) = open.take() {
                            o.store_paragraph();
                            if !o.paragraphs.is_empty() {
                                f.blocks.push(TextBlock {
                                    name: o.name,
                                    sound: o.sound,
                                    value: o.value,
                                    title: title.clone(),
                                    paragraphs: o.paragraphs,
                                });
                            }
                        }
                    }
                }
                continue;
            }
            if para_mode && let Some(p) = open.as_mut().and_then(|o| o.current.as_mut()) {
                let room = MAX_PARAGRAPH_BYTES.saturating_sub(p.text.len());
                p.text.extend_from_slice(cut(line, room));
                f.data.push(&[strip_line_end(line)]);
            }
        }
        f
    }
}

/// The current episode texts of a manifest.
#[derive(Clone, Debug, Default)]
pub struct EpisodeTexts {
    blocks: Vec<TextBlock>,
}

impl EpisodeTexts {
    pub fn new() -> EpisodeTexts {
        EpisodeTexts::default()
    }

    /// A manifest load begins: every episode text is discarded.
    pub fn begin_manifest(&mut self) {
        self.blocks.clear();
    }

    /// Adds the blocks of a file read for an `NTX` line; a name already defined keeps its first definition.
    pub fn add(&mut self, file: NtxFile) {
        for b in file.blocks {
            if self.get(&b.name).is_none() {
                self.blocks.push(b);
            }
        }
    }

    /// The text named `name` (ASCII case-insensitive, 31 bytes).
    pub fn get(&self, name: &[u8]) -> Option<&TextBlock> {
        self.blocks.iter().find(|b| eq31(&b.name, name))
    }

    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
}
