//! The requests a client sends to the host in play that the host hands to the game's world (`messages rpg`
//! §5, §6.2, §7.5, `messages thing` §5.5, `messages seq` §5.2, §6.2, §7.3, §9.3): each
//! decoded by its layout; a body shorter than its layout is `None` (the engine rule of each spec), bytes after it are
//! ignored (one exception: the use request `0x17`, whose amount is read by its body's length, `messages rpg` §5.8).

use crate::play_msg::{Field, ReadingEnd, SheetOut, Wear};

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn f32_at(b: &[u8], i: usize) -> f32 {
    f32::from_bits(u32_at(b, i))
}

/// A cast request `0x18`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cast {
    pub caster: u32,
    pub target: u32,
    /// The scroll item cast from (0 = none).
    pub scroll: u32,
    pub flags: u32,
    pub point: [f32; 3],
    /// The discipline's name (all zero bytes: the caster's current discipline).
    pub discipline: Field,
}

/// A trade message from a client `0x43`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trade {
    /// Sub-kind 0: buy the offer of this number.
    Buy { offer: u32 },
    /// Sub-kind 1: sell this item.
    Sell { item: u32 },
    /// Sub-kind 2: the trade screen closed.
    Closed,
}

/// A client's request in play, for the host's game (the session has checked the sender, `Request::actor`).
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// `0x13` wear an item in a place.
    Wear(Wear),
    /// `0x14` take an item off.
    TakeOff { actor: u32, item: u32, place: u32 },
    /// `0x15` swap a worn item.
    Swap {
        actor: u32,
        item: u32,
        old: u32,
        place: u32,
    },
    /// `0x16` stash moves: 0 = none.
    Stash { actor: u32, put: u32, take: u32 },
    /// `0x17` use an item with an amount.
    Use { actor: u32, item: u32, amount: u32 },
    /// `0x18` cast.
    Cast(Cast),
    /// `0x1a` cancel an effect of the own player.
    CancelEffect { effect: u32 },
    /// `0x1d` drop money.
    DropMoney { amount: u32 },
    /// `0x27` a reading screen closed.
    ReadingEnd(ReadingEnd),
    /// `0x2d` the end of a camera path played for the host.
    PathEnd { handle: u32 },
    /// `0x30` a conversation's progress.
    Conversation {
        action: u8,
        a: u32,
        b: u32,
        c: u32,
        d: u32,
    },
    /// `0x36` the sheet after an advancement.
    Sheet(SheetOut),
    /// `0x43` buy, sell, close.
    Trade(Trade),
    /// `0x0e` held things.
    Held {
        actor: u32,
        weapon: u32,
        armour: u32,
        shield: u32,
        utility: u32,
    },
}

impl Request {
    /// Decodes a request of type `ty`; `None` for another type or a short body.
    pub fn decode(ty: u8, b: &[u8]) -> Option<Request> {
        let need = |n: usize| (b.len() >= n).then_some(());
        Some(match ty {
            0x13 => Request::Wear(Wear::decode(b)?),
            0x14 => {
                need(12)?;
                Request::TakeOff {
                    actor: u32_at(b, 0),
                    item: u32_at(b, 4),
                    place: u32_at(b, 8),
                }
            }
            0x15 => {
                need(16)?;
                Request::Swap {
                    actor: u32_at(b, 0),
                    item: u32_at(b, 4),
                    old: u32_at(b, 8),
                    place: u32_at(b, 12),
                }
            }
            0x16 => {
                need(12)?;
                Request::Stash {
                    actor: u32_at(b, 0),
                    put: u32_at(b, 4),
                    take: u32_at(b, 8),
                }
            }
            0x17 => {
                need(9)?;
                // §5.8: the byte for 9 to 11 bytes, the u32 at offset 8 for 12 or more.
                let amount = if b.len() >= 12 {
                    u32_at(b, 8)
                } else {
                    u32::from(b[8])
                };
                Request::Use {
                    actor: u32_at(b, 0),
                    item: u32_at(b, 4),
                    amount,
                }
            }
            0x18 => {
                need(60)?;
                let mut f = [0u8; 32];
                f.copy_from_slice(&b[28..60]);
                Request::Cast(Cast {
                    caster: u32_at(b, 0),
                    target: u32_at(b, 4),
                    scroll: u32_at(b, 8),
                    flags: u32_at(b, 12),
                    point: [f32_at(b, 16), f32_at(b, 20), f32_at(b, 24)],
                    discipline: Field(f),
                })
            }
            0x1a => {
                need(4)?;
                Request::CancelEffect {
                    effect: u32_at(b, 0),
                }
            }
            0x1d => {
                need(4)?;
                Request::DropMoney {
                    amount: u32_at(b, 0),
                }
            }
            0x27 => Request::ReadingEnd(ReadingEnd::decode(b)?),
            0x2d => {
                need(5)?;
                Request::PathEnd {
                    handle: u32_at(b, 1),
                }
            }
            0x30 => {
                need(17)?;
                Request::Conversation {
                    action: b[0],
                    a: u32_at(b, 1),
                    b: u32_at(b, 5),
                    c: u32_at(b, 9),
                    d: u32_at(b, 13),
                }
            }
            0x36 => Request::Sheet(SheetOut::decode(b)?),
            0x43 => Request::Trade(match *b.first()? {
                0 => {
                    need(5)?;
                    Trade::Buy {
                        offer: u32_at(b, 1),
                    }
                }
                1 => {
                    need(5)?;
                    Trade::Sell { item: u32_at(b, 1) }
                }
                2 => Trade::Closed,
                _ => return None,
            }),
            0x0e => {
                need(20)?;
                Request::Held {
                    actor: u32_at(b, 0),
                    weapon: u32_at(b, 4),
                    armour: u32_at(b, 8),
                    shield: u32_at(b, 12),
                    utility: u32_at(b, 16),
                }
            }
            _ => return None,
        })
    }

    /// The actor a request names that an engine host requires to be the sender's own player (`messages rpg`
    /// §9: `0x13` … `0x17`, `0x18`, `0x0e`; `0x36` names no actor and is the sender's by its slot); `None` for the
    /// requests that name none.
    pub fn actor(&self) -> Option<u32> {
        match self {
            Request::Wear(w) => Some(w.actor),
            Request::TakeOff { actor, .. }
            | Request::Swap { actor, .. }
            | Request::Stash { actor, .. }
            | Request::Use { actor, .. }
            | Request::Held { actor, .. } => Some(*actor),
            Request::Cast(c) => Some(c.caster),
            _ => None,
        }
    }
}

/// The slot byte of a path-end report `0x2d` (an engine host MUST ignore one that names another slot than the
/// sender's, `messages seq` §11).
pub fn path_end_slot(b: &[u8]) -> Option<u8> {
    (b.len() >= 5).then(|| b[0])
}
