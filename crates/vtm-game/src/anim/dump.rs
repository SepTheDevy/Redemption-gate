//! The dump's `anim` field: the base layer's clip when it has one, and the action
//! layer's clip only while a cross-fade runs (w ≠ 0); `frame` is the layer's frame, `len` the clip length of §2.

use vtm_trace::dump::AnimEntry;
use vtm_trace::json::round_dec;

use super::player::{Layer, Player};

fn entry(l: &Layer) -> AnimEntry {
    AnimEntry {
        clip: l.clip.dump_name(),
        frame: f64::from(l.frame),
        len: l.clip.dump_len(),
    }
}

/// The `anim` entries of a thing with a player, in the dump's order (by clip name, then rounded frame). An empty list
/// for a player with no listed clip (`anim: []`).
pub fn anim_entries(p: &Player) -> Vec<AnimEntry> {
    let mut v: Vec<AnimEntry> = p.base.iter().map(entry).collect();
    if p.weight != 0.0
        && let Some(a) = &p.action
    {
        v.push(entry(a));
    }
    v.sort_by(|x, y| {
        x.clip.as_bytes().cmp(y.clip.as_bytes()).then(
            round_dec(x.frame, 2)
                .partial_cmp(&round_dec(y.frame, 2))
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    v
}
