//! The script instance block and the way a reader finds the end of the script bytes.
//!
//! The values a script wrote in its `save` callback carry no length; the game finds their end by running the class's
//! `restore` callback (contract §7.5). A reader that has no scripts at hand uses [`ScanForEnd`], the informative
//! method of save §5: the first `1D 00 00 00` after which what the layout expects next follows. The engine can
//! supply its own [`ScriptDataLen`] (for example a dry run of `restore` over the bytes).

use super::SaveError;
use super::io::{Name32, Reader, Writer};

/// Mark 28: script instance block start.
pub const MARK_SCRIPT_BLOCK: u32 = 28;
/// Mark 29: script data start and end.
pub const MARK_SCRIPT_DATA: u32 = 29;

/// The argument type of a string: `u32` length and that many bytes follow.
pub const ARG_STRING: u32 = 7;
/// The argument type of a vector: three `f32` in the 12 bytes.
pub const ARG_VECTOR: u32 = 6;

/// The most constructor arguments considered (contract §4.2).
pub const MAX_ARGS: u32 = 16;

/// One stored constructor argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptArg {
    /// Type 7: the stored bytes (the shipped files include the terminating zero in them).
    Text(Vec<u8>),
    /// Any other type: the type and its 12 bytes (the value in the first 4, thing-like values as thing ids; a vector
    /// as three `f32`; the remaining bytes zero in every file).
    Value { ty: u32, raw: [u8; 12] },
}

impl ScriptArg {
    /// The type word.
    pub fn ty(&self) -> u32 {
        match self {
            ScriptArg::Text(_) => ARG_STRING,
            ScriptArg::Value { ty, .. } => *ty,
        }
    }

    /// The first 4 bytes of a non-string value as an integer (thing ids, integers).
    pub fn int(&self) -> Option<i32> {
        match self {
            ScriptArg::Text(_) => None,
            ScriptArg::Value { raw, .. } => {
                Some(i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
            }
        }
    }

    /// A non-string value whose first 4 bytes hold `v`, the rest zero.
    pub fn from_int(ty: u32, v: i32) -> ScriptArg {
        let mut raw = [0; 12];
        raw[..4].copy_from_slice(&v.to_le_bytes());
        ScriptArg::Value { ty, raw }
    }
}

/// A script instance block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptBlock {
    /// 0 for a thing, effect or discipline script, 1 for a chronicle script; the parameter of `save` / `restore`.
    pub flags: u32,
    /// The constructor arguments (at most 16).
    pub args: Vec<ScriptArg>,
    /// The bytes the script wrote in its `save` callback, without any length.
    pub data: Vec<u8>,
}

/// Who owns a script block: decides what the layout expects right after the block's closing mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptOwner {
    /// The script of a thing record of this thing type (the type-specific part follows, save §4.1).
    Thing { thing_type: u32 },
    /// The script of an effect instance; `last` = the last effect of the actor (mark 41 follows), else the next
    /// effect's name.
    Effect { last: bool },
    /// A chronicle script; `last` = the last one (mark 8 follows), else the next class name and mark 28.
    Chronicle { last: bool },
}

/// Finds the length of the script bytes of one block.
pub trait ScriptDataLen {
    /// `rest` starts right after the opening mark 29. Returns the number of script bytes, so that the closing mark
    /// 29 is at `rest[len..len + 4]`; `None` when no end can be found.
    fn data_len(&mut self, class: &[u8], owner: ScriptOwner, rest: &[u8]) -> Option<usize>;
}

/// The scan of save §5 (informative): the first `1D 00 00 00` after which the layout's next expected content
/// follows.
#[derive(Clone, Copy, Debug, Default)]
pub struct ScanForEnd;

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Whether `b` starts with a plausible Name32: a non-empty printable text and a terminator within 32 bytes.
fn plausible_name(b: &[u8]) -> bool {
    let Some(f) = b.get(..32) else {
        return false;
    };
    match f.iter().position(|&c| c == 0) {
        Some(0) | None => false,
        Some(n) => f[..n].iter().all(|&c| (0x20..0x7f).contains(&c)),
    }
}

/// The mark that opens the type-specific part of a thing record of this type, `None` for a type
/// without one.
pub fn part_mark(thing_type: u32) -> Option<u32> {
    match thing_type {
        0 | 7 => Some(super::thing::MARK_ACTOR),
        1 | 5 | 6 => Some(super::thing::MARK_ITEM),
        2 => Some(super::thing::MARK_PROP),
        3 => Some(super::thing::MARK_REGION),
        8 => Some(super::thing::MARK_CONTAINER),
        _ => None,
    }
}

impl ScanForEnd {
    fn follows(owner: ScriptOwner, after: &[u8]) -> bool {
        match owner {
            ScriptOwner::Thing { thing_type } => match part_mark(thing_type) {
                Some(m) => u32_at(after, 0) == Some(m),
                None => true,
            },
            ScriptOwner::Effect { last: true } => {
                u32_at(after, 0) == Some(super::thing::MARK_INVENTORY)
            }
            ScriptOwner::Effect { last: false } => plausible_name(after),
            ScriptOwner::Chronicle { last: true } => {
                u32_at(after, 0) == Some(super::main_file::MARK_TELEPORTERS)
            }
            ScriptOwner::Chronicle { last: false } => {
                plausible_name(after) && u32_at(after, 32) == Some(MARK_SCRIPT_BLOCK)
            }
        }
    }
}

impl ScriptDataLen for ScanForEnd {
    fn data_len(&mut self, _class: &[u8], owner: ScriptOwner, rest: &[u8]) -> Option<usize> {
        let end = MARK_SCRIPT_DATA.to_le_bytes();
        (0..rest.len().saturating_sub(3))
            .find(|&i| rest[i..i + 4] == end && Self::follows(owner, &rest[i + 4..]))
    }
}

impl ScriptBlock {
    /// Reads a block (mark 28 first) of a script of class `class`.
    pub fn read(
        r: &mut Reader<'_>,
        class: &Name32,
        owner: ScriptOwner,
        len: &mut dyn ScriptDataLen,
    ) -> Result<ScriptBlock, SaveError> {
        r.mark(MARK_SCRIPT_BLOCK)?;
        let flags = r.u32()?;
        let n = r.count("constructor argument count", MAX_ARGS)?;
        let mut args = Vec::with_capacity(n);
        for _ in 0..n {
            let ty = r.u32()?;
            if ty == ARG_STRING {
                let l = r.count("string argument length", 1 << 16)?;
                args.push(ScriptArg::Text(r.bytes(l)?.to_vec()));
            } else {
                args.push(ScriptArg::Value {
                    ty,
                    raw: r.array()?,
                });
            }
        }
        r.mark(MARK_SCRIPT_DATA)?;
        let at = r.pos();
        let n = len
            .data_len(class.text(), owner, r.rest())
            .ok_or(SaveError::ScriptEnd { at })?;
        let data = r.bytes(n)?.to_vec();
        r.mark(MARK_SCRIPT_DATA)?;
        Ok(ScriptBlock { flags, args, data })
    }

    pub fn write(&self, w: &mut Writer) {
        w.u32(MARK_SCRIPT_BLOCK);
        w.u32(self.flags);
        w.count(self.args.len());
        for a in &self.args {
            match a {
                ScriptArg::Text(t) => {
                    w.u32(ARG_STRING);
                    w.count(t.len());
                    w.bytes(t);
                }
                ScriptArg::Value { ty, raw } => {
                    w.u32(*ty);
                    w.bytes(raw);
                }
            }
        }
        w.u32(MARK_SCRIPT_DATA);
        w.bytes(&self.data);
        w.u32(MARK_SCRIPT_DATA);
    }
}

/// A script attached to a thing or an effect: class name, instance id and block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstanceScript {
    pub class: Name32,
    pub instance: u32,
    pub block: ScriptBlock,
}
