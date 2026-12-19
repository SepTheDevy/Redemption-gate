//! The hands variant of a player-category participant and `THING_AF2_USINGHANDS`.

use super::flags;

/// The file name of the hands variant of a model: the model's base name, `_<armour model>` when the actor wears
/// body armour whose template has a model name (modifier 79; rev 6, revision 3 said "a shield"), then `_F.nod`
/// (`christof_F.nod`, `christof_chain_F.nod`).
pub fn variant_name(model: &[u8], armour_model: Option<&[u8]>) -> Vec<u8> {
    let base = |n: &[u8]| -> Vec<u8> {
        let file = n.rsplit(|&b| b == b'/' || b == b'\\').next().unwrap_or(n);
        match file.iter().rposition(|&b| b == b'.') {
            Some(i) => file[..i].to_vec(),
            None => file.to_vec(),
        }
    };
    let mut name = base(model);
    if let Some(s) = armour_model.filter(|s| !s.is_empty()) {
        name.push(b'_');
        name.extend_from_slice(&base(s));
    }
    name.extend_from_slice(b"_F.nod");
    name
}

/// What a switch asks at a conversation start (`starting`) or end with the conversation's `CONV_XFLAG_*` word:
/// `Some(true)` = switch on, `Some(false)` = switch off, `None` = no switch. A start switches on unless
/// `CONV_XFLAG_NOREMOVEWEAPONS`, an end switches off unless `CONV_XFLAG_NORESTOREWEAPONS`.
pub fn switch_of(starting: bool, conv_flags: i32) -> Option<bool> {
    if starting {
        (conv_flags & flags::NOREMOVEWEAPONS == 0).then_some(true)
    } else {
        (conv_flags & flags::NORESTOREWEAPONS == 0).then_some(false)
    }
}

/// The result of a switch on the bit: a switch to the state the bit is in does nothing (and requests no file); a
/// switch on sets the bit only when the variant file exists (`exists` is asked only then); a switch off clears it.
/// Returns the new bit and whether the file was requested.
pub fn apply(bit: bool, switch: Option<bool>, exists: impl FnOnce() -> bool) -> (bool, bool) {
    match switch {
        None => (bit, false),
        Some(on) if on == bit => (bit, false),
        Some(true) => (exists(), true),
        Some(false) => (false, false),
    }
}
