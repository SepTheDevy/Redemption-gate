//! Conversations `.nco`: named events, each a list of nodes (spoken lines,
//! player answers, jumps, pauses).
//!
//! [`ConversationFile::parse`] reads the line pieces of a file (1,023-byte pieces, the rest of a longer line
//! discarded: [`Overflow::Discard`]); [`Conversations`] is the set of registered conversations with the request and
//! first-wins rules of §2 and §6.
//!
//! Implementation-defined points: a target that names no event resolves to
//! `None` and the node ends the conversation; records before the first `CONVERSATION:` line join the file's first
//! conversation (the original's result: the `CONVERSATION:` line names the conversation they started, an event they
//! opened stays open); events beyond 32 per conversation and nodes beyond 64 per event are ignored.

use crate::story_text::{
    DataLines, NAME_MAX, cut, eq31, key31, parse_dec, parse_real, space_tokens,
};

pub use crate::story_text::{Overflow, PIECE_1023 as PIECE};

/// Events per conversation.
pub const MAX_EVENTS: usize = 32;
/// Nodes per event.
pub const MAX_NODES: usize = 64;
/// Registered conversations at a time.
pub const MAX_REGISTERED: usize = 512;

/// A node of an event. Names are stored with at most 31 bytes.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// `LINE:` a spoken line.
    Line {
        key: Vec<u8>,
        speaker: Vec<u8>,
        flags: i32,
        extra_ms: i32,
    },
    /// `ANSWERGOTO:` a player answer continuing at an event.
    AnswerGoto {
        key: Vec<u8>,
        target_name: Vec<u8>,
        /// The event index the target names (the last event of that name); `None` = ends the conversation.
        target: Option<usize>,
        flags: i32,
        extra_ms: i32,
    },
    /// `ANSWERRETURN:` a player answer ending the conversation with a result.
    AnswerReturn {
        key: Vec<u8>,
        result: i32,
        flags: i32,
        extra_ms: i32,
    },
    /// `JUMP:` continue at an event.
    Jump {
        target_name: Vec<u8>,
        target: Option<usize>,
    },
    /// `DELAY:` a pause of |SECONDS| × 1000 ms, truncated toward zero.
    Delay { ms: u32 },
}

impl Node {
    /// The voice key of a line or answer node.
    pub fn key(&self) -> Option<&[u8]> {
        match self {
            Node::Line { key, .. }
            | Node::AnswerGoto { key, .. }
            | Node::AnswerReturn { key, .. } => Some(key),
            Node::Jump { .. } | Node::Delay { .. } => None,
        }
    }
}

/// An event: its name (case-folded when stored) and its nodes in file order.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: Vec<u8>,
    pub nodes: Vec<Node>,
}

/// A conversation: its name as written (31 bytes), TYPE and events (event 0 is the start).
#[derive(Clone, Debug, PartialEq)]
pub struct Conversation {
    pub name: Vec<u8>,
    pub ctype: i32,
    pub events: Vec<Event>,
}

impl Conversation {
    /// The registration key: the name case-folded and cut to 31 bytes.
    pub fn key(&self) -> Vec<u8> {
        key31(&self.name)
    }

    /// The index of the last event named `name` (case-insensitive).
    pub fn event_index(&self, name: &[u8]) -> Option<usize> {
        self.events.iter().rposition(|e| eq31(&e.name, name))
    }

    fn resolve_targets(&mut self) {
        let names: Vec<Vec<u8>> = self.events.iter().map(|e| e.name.clone()).collect();
        let find = |n: &[u8]| names.iter().rposition(|e| eq31(e, n));
        for ev in &mut self.events {
            for node in &mut ev.nodes {
                match node {
                    Node::AnswerGoto {
                        target_name,
                        target,
                        ..
                    }
                    | Node::Jump {
                        target_name,
                        target,
                    } => *target = find(target_name),
                    _ => {}
                }
            }
        }
    }
}

/// A conversation file: its conversations in file order (duplicates included) and its data lines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConversationFile {
    pub conversations: Vec<Conversation>,
    pub data: DataLines,
}

struct Building {
    conv: Conversation,
    named: bool,
    /// An event is open (nodes may be appended to the last event).
    open: bool,
}

impl ConversationFile {
    /// Reads the line pieces of a conversation file.
    pub fn parse<L: AsRef<[u8]>>(lines: &[L]) -> ConversationFile {
        let mut f = ConversationFile::default();
        let mut cur = Building {
            conv: Conversation {
                name: Vec::new(),
                ctype: 0,
                events: Vec::new(),
            },
            named: false,
            open: false,
        };
        let finish = |b: &mut Building, out: &mut Vec<Conversation>| {
            if b.named {
                let mut c = std::mem::replace(
                    &mut b.conv,
                    Conversation {
                        name: Vec::new(),
                        ctype: 0,
                        events: Vec::new(),
                    },
                );
                c.resolve_targets();
                out.push(c);
            }
        };
        for line in lines {
            let t = space_tokens(line.as_ref());
            let Some(first) = t.first() else { continue };
            if first.starts_with(b"#") || first.starts_with(b"//") {
                continue;
            }
            f.data.push(&t);
            let kw = first.to_ascii_lowercase();
            let tok = |i: usize| cut(t[i], NAME_MAX).to_vec();
            let num = |i: usize| t.get(i).map_or(0, |x| parse_dec(x));
            let node = match kw.as_slice() {
                b"conversation:" if t.len() >= 2 => {
                    if cur.named {
                        finish(&mut cur, &mut f.conversations);
                        cur.open = false;
                    }
                    cur.conv.name = tok(1);
                    cur.conv.ctype = num(2);
                    cur.named = true;
                    continue;
                }
                b"event:" if t.len() == 2 => {
                    if cur.conv.events.len() < MAX_EVENTS {
                        cur.conv.events.push(Event {
                            name: key31(t[1]),
                            nodes: Vec::new(),
                        });
                        cur.open = true;
                    } else {
                        cur.open = false;
                    }
                    continue;
                }
                b"line:" if t.len() >= 3 => Node::Line {
                    key: tok(1),
                    speaker: tok(2),
                    flags: num(3),
                    extra_ms: num(4),
                },
                b"answergoto:" if t.len() >= 3 => Node::AnswerGoto {
                    key: tok(1),
                    target_name: tok(2),
                    target: None,
                    flags: num(3),
                    extra_ms: num(4),
                },
                b"answerreturn:" if t.len() >= 3 => Node::AnswerReturn {
                    key: tok(1),
                    result: parse_dec(t[2]),
                    flags: num(3),
                    extra_ms: num(4),
                },
                b"jump:" if t.len() == 2 => Node::Jump {
                    target_name: tok(1),
                    target: None,
                },
                b"delay:" if t.len() == 2 => Node::Delay {
                    ms: (parse_real(t[1]).abs() * 1000.0)
                        .trunc()
                        .min(f64::from(u32::MAX)) as u32,
                },
                _ => continue,
            };
            if cur.open
                && let Some(ev) = cur.conv.events.last_mut()
                && ev.nodes.len() < MAX_NODES
            {
                ev.nodes.push(node);
            }
        }
        finish(&mut cur, &mut f.conversations);
        f
    }
}

/// The registered conversations: first wins, at most 512.
#[derive(Clone, Debug, Default)]
pub struct Conversations {
    list: Vec<Conversation>,
}

impl Conversations {
    pub fn new() -> Conversations {
        Conversations::default()
    }

    /// The registered conversation named `name` (ASCII case-insensitive, first 31 bytes).
    pub fn get(&self, name: &[u8]) -> Option<&Conversation> {
        self.list.iter().find(|c| eq31(&c.name, name))
    }

    /// Registers every conversation of a file; a name already registered keeps the registered one. Returns the
    /// number of conversations newly registered.
    pub fn register(&mut self, file: ConversationFile) -> usize {
        let mut n = 0;
        for c in file.conversations {
            if self.list.len() >= MAX_REGISTERED || self.get(&c.name).is_some() {
                continue;
            }
            self.list.push(c);
            n += 1;
        }
        n
    }

    /// A request: the conversation `name` from file `file`. When the name is not registered, `read` is called
    /// with the file name (the caller finds it with the conversation request family, which appends `nco`) and
    /// returns the line pieces of the file, or `None` when it is not found. The request fails (`None`) when the file
    /// is not found, registers no new conversation, or the name is still not registered.
    pub fn request(
        &mut self,
        name: &[u8],
        file: &[u8],
        read: impl FnOnce(&[u8]) -> Option<Vec<Vec<u8>>>,
    ) -> Option<&Conversation> {
        if let Some(i) = self.list.iter().position(|c| eq31(&c.name, name)) {
            return self.list.get(i);
        }
        let lines = read(file)?;
        if self.register(ConversationFile::parse(&lines)) == 0 {
            return None;
        }
        self.get(name)
    }

    /// Discards every registered conversation.
    pub fn clear(&mut self) {
        self.list.clear();
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}
