//! Light and darkness that clings to a body for longer than a cast: Obtenebration worn as a cloak,
//! flames on whoever burns, the end of a vampire, and a slow breath of dark around the strongest
//! foes. The fight says in every frame what clings to whom. What nobody mentions any more dies away.
use super::*;
use crate::scene3d::atmosphere::magic::{Nature, Source};

const LIMIT: usize = 12;
/// Milliseconds without a word after which something counts as over.
const PAUSE: u64 = 120;
/// The slowest of them has died away by then.
const GONE: u64 = 1800;

/// A foe worth this much experience is one of the strongest, and at most two of them breathe.
const MIGHTY: u32 = 300;
const BREATHING: usize = 2;
/// Units from the hero within which the breath can be seen.
const NEAR: f32 = 1300.;

struct Kept {
    key: usize,
    nature: Nature,
    since: u64,
    last: u64,
    /// Share of the size that a grown man has.
    size: f32,
}

#[derive(Default)]
pub(in crate::gate) struct Auras {
    kept: Vec<Kept>,
    /// Vampires on their feet, and when that was last seen.
    alive: Vec<(usize, u64)>,
}

impl Auras {
    pub fn keep(&mut self, key: usize, nature: Nature, size: f32, now: u64) {
        let same = |k: &&mut Kept| k.key == key && k.nature == nature && now < k.last + PAUSE;
        if let Some(k) = self.kept.iter_mut().find(same) {
            k.last = now;
        } else if self.kept.len() < LIMIT {
            self.kept.push(Kept {
                key,
                nature,
                since: now,
                last: now,
                size,
            });
        }
    }

    /// A vampire who stood a moment ago and has fallen now turns to ash.
    pub fn watch(&mut self, key: usize, stands: bool, size: f32, now: u64) {
        let before = self.alive.iter().position(|a| a.0 == key);
        match (before, stands) {
            (Some(i), true) => self.alive[i].1 = now,
            (None, true) => self.alive.push((key, now)),
            (Some(i), false) => {
                let (_, last) = self.alive.swap_remove(i);
                if (last..last + PAUSE).contains(&now) {
                    self.keep(key, Nature::Passing, size, now);
                }
            }
            (None, false) => (),
        }
    }

    /// What clings to anybody at this moment. `place` knows where they are, if they can be seen.
    pub fn sources(
        &mut self,
        now: u64,
        eye: Pos,
        place: impl Fn(usize) -> Option<Pos>,
        out: &mut Vec<Source>,
    ) {
        // A loaded game can lie before what is remembered here.
        self.kept
            .retain(|k| (k.since..k.last + GONE).contains(&now));
        for k in &self.kept {
            let Some(feet) = place(k.key) else {
                continue;
            };
            let at = match k.nature {
                Nature::Burning => stage::before(stage::height(feet, 58. * k.size), eye),
                _ => stage::height(feet, 40. * k.size),
            };
            out.push(Source {
                reach: k.size,
                seed: (k.key % 97) as f32 * 1.7,
                held: (k.last - k.since) as f32,
                ..Source::new(k.nature, at, (now - k.since) as f32)
            });
        }
    }
}

impl Gate {
    /// Tells the stage what clings to whom. Nobody hidden is ever given away.
    pub(super) fn keep_auras(&self, r: &mut Running) {
        let now = r.scene.game_ms;
        let place = self.campaign.journey.room;
        let mut mighty = Vec::new();
        for (i, u) in self.units.iter().enumerate() {
            if u.unseen() || u.dormant() || r.scene.unseen.contains(&u.key) {
                continue;
            }
            let size = (u.kind.height() / 132.).clamp(0.6, 1.7);
            let auras = &mut r.scene.casting.auras;
            if u.f.vampire {
                auras.watch(u.key, u.alive(), size, now);
            }
            if !u.alive() {
                continue;
            }
            if u.rites().burn > 0 {
                auras.keep(u.key, Nature::Burning, size, now);
            }
            if u.hostile().active(Gift::Shadow) {
                auras.keep(u.key, Nature::Shroud, size, now);
            }
            let worth = match place {
                prague::Room::Place(n) if i >= self.team() => chronicle::reward(n, u.key),
                _ => 0,
            };
            let far = distance(u.at, self.hero().at);
            if (worth >= MIGHTY || u.kind == Kind::Ahzra) && far < NEAR {
                mighty.push((far, u.key, size));
            }
        }
        mighty.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, key, size) in mighty.into_iter().take(BREATHING) {
            r.scene.casting.auras.keep(key, Nature::Breath, size, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(a: &mut Auras, now: u64) -> Vec<(Nature, f32, f32)> {
        let mut out = Vec::new();
        a.sources(now, [0.; 3], |_| Some([0.; 3]), &mut out);
        out.iter().map(|s| (s.nature, s.age, s.held)).collect()
    }

    #[test]
    fn an_aura_lasts_as_long_as_it_is_kept_and_then_dies_away() {
        let mut a = Auras::default();
        for now in (1000..2000).step_by(20) {
            a.keep(7, Nature::Shroud, 1., now);
        }
        assert_eq!(shown(&mut a, 1980), [(Nature::Shroud, 980., 980.)]);
        assert_eq!(shown(&mut a, 2400), [(Nature::Shroud, 1400., 980.)]);
        assert!(shown(&mut a, 1980 + GONE).is_empty());
    }

    #[test]
    fn only_a_fall_that_was_seen_turns_a_vampire_to_ash() {
        let mut a = Auras::default();
        a.watch(1, false, 1., 100);
        assert!(shown(&mut a, 100).is_empty(), "dead all along");
        a.watch(1, true, 1., 200);
        a.watch(2, true, 1., 200);
        a.watch(1, false, 1., 216);
        assert_eq!(shown(&mut a, 216), [(Nature::Passing, 0., 0.)]);
        a.watch(2, false, 1., 9000);
        assert!(
            shown(&mut a, 9000).is_empty(),
            "it happened while nobody looked"
        );
    }

    #[test]
    fn nothing_is_left_when_time_jumps_back() {
        let mut a = Auras::default();
        a.keep(3, Nature::Breath, 1., 5000);
        assert!(shown(&mut a, 40).is_empty());
    }
}
