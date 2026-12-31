//! Boards and glass that fly when something breaks through them.
use super::*;

/// A physics thing with this flag hangs in the air until a script lets it go.
const HELD: i32 = 8;
/// Pieces that wait for their break are not drawn.
const HIDDEN: i32 = 2;
/// How long the pieces lie about.
const LITTER: i32 = 3_000;

#[derive(Default)]
pub(super) struct Shards {
    pieces: Vec<usize>,
    left: i32,
}

/// A number from -1 to 1 that is the same for the same piece every time.
fn spread(piece: usize, axis: u32) -> f32 {
    let n = (piece as u32 * 31 + axis * 17 + 7).wrapping_mul(2_654_435_761) >> 16;
    (n % 201) as f32 / 100. - 1.
}

impl Gate {
    /// Throws the pieces away along `push`, each a little differently.
    pub(in crate::gate) fn burst(&mut self, h: &Handle, pieces: &[usize], push: Pos, spin: f32) {
        let things = hand::things(h);
        for &key in pieces {
            let Some(id) = h.run(|r, _| {
                r.gone[key] = false;
                r.guid(key)
            }) else {
                continue;
            };
            let side = |axis: usize| {
                let own = push[axis].abs().max(60.);
                push[axis] + spread(key, axis as u32) * own * 0.6
            };
            things.set_velocity(id, Some(&[side(0), side(1), side(2)]));
            let turn = |axis| spread(key, axis) * spin;
            things.set_rot_velocity(id, Some(&[turn(3), turn(4), turn(5)]));
            things.clear_physics_flags(id, HELD);
            things.clear_render_flags(id, HIDDEN);
        }
        let shards = &mut self.story.originals.shards;
        shards.pieces.extend(pieces);
        shards.left = LITTER;
    }

    pub(super) fn sweep_shards(&mut self, h: &Handle, step: i32) {
        let shards = &mut self.story.originals.shards;
        if shards.pieces.is_empty() {
            return;
        }
        shards.left -= step;
        if shards.left <= 0 {
            let pieces = std::mem::take(&mut shards.pieces);
            clear_away(h, &pieces);
        }
    }
}

pub(super) fn clear_away(h: &Handle, pieces: &[usize]) {
    h.run(|r, _| {
        for &key in pieces {
            r.sim.stop(key);
            r.gone[key] = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_scatter_within_bounds() {
        let all: Vec<_> = (60..90).map(|k| spread(k, 0)).collect();
        assert!(all.iter().all(|v| (-1. ..=1.).contains(v)));
        assert!(all.iter().any(|v| *v > 0.3) && all.iter().any(|v| *v < -0.3));
    }
}
