//! Compares what was shown with what the press then does. Used on the empty
//! floor here and in the installed rooms by the arena.
use super::*;

/// Frames a walk and a swing may take at most.
const PATIENCE: u32 = 1500;

/// Its own random numbers: a test must never draw from the combat dice.
pub(in crate::gate) struct Pick(pub u64);
impl Pick {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n
    }
    pub fn share(&mut self) -> f32 {
        self.below(10_001) as f32 / 10_000.
    }
    /// A place in the world as the pointer may name it, and the keys held.
    pub fn place(&mut self, g: &Gate) -> (Pointed, Held) {
        let on = |a| Pointed {
            on: Some(a),
            ground: None,
        };
        let at = match self.below(10) {
            0..5 => on(Action::Target(1 + self.below(g.units.len() - 1))),
            5 if !g.sites.is_empty() => on(Action::Site(self.below(g.sites.len()))),
            _ => {
                let own = g.hero().at;
                let mut p = own;
                p[0] += (self.share() - 0.5) * 18. * METRE;
                p[1] += (self.share() - 0.5) * 18. * METRE;
                Pointed {
                    on: None,
                    ground: Some((floor_below(g, p), self.below(8) > 0)),
                }
            }
        };
        let held = Held {
            walk: self.below(6) == 0,
            force: self.below(8) == 0,
            climb: false,
        };
        (at, held)
    }
}

/// The nearest place on a floor.
fn floor_below(g: &Gate, p: Pos) -> Pos {
    let near = |a: &Pos, b: &Pos| distance(*a, p).total_cmp(&distance(*b, p));
    g.map
        .faces
        .iter()
        .map(|f| f.project(p))
        .min_by(near)
        .unwrap()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(in crate::gate) enum Outcome {
    Struck,
    /// The strike came after a walk.
    WalkedAndStruck,
    Walked,
    Refused,
    /// Marked, greeted or chosen, without a movement.
    Answered,
    /// New foes joined and stopped the walk on the shown way.
    Joined,
}

/// How far a place lies from the way that was shown.
fn beside(from: Pos, points: &[Pos], p: Pos) -> f32 {
    let mut a = from;
    let mut best = distance(from, p);
    for &b in points {
        let d: Pos = std::array::from_fn(|i| b[i] - a[i]);
        let to: Pos = std::array::from_fn(|i| p[i] - a[i]);
        let dot = |a: Pos, b: Pos| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let t = (dot(to, d) / dot(d, d).max(0.001)).clamp(0., 1.);
        best = best.min(distance(nav::mix(a, b, t), p));
        a = b;
    }
    best
}

/// A walk may show itself to a group that nobody knew of. The rules stop it
/// there, and no answer could tell before. It stands on the shown way then.
fn joined(g: &Gate, aim: &Aim, from: Pos, foes: usize) -> bool {
    let way = aim.walk.as_ref();
    engaged(g) > foes
        && g.walk.is_none()
        && g.pending.is_none()
        && way.is_some_and(|w| beside(from, &w.points, g.hero().at) < 6.)
}
fn engaged(g: &Gate) -> usize {
    g.units.iter().filter(|u| u.engaged).count()
}

/// Asks, presses and lets the game run until the press is done. Panics where
/// the answer and the deed differ.
pub(in crate::gate) fn prove(
    g: &mut Gate,
    h: &Handle,
    (at, held): (Pointed, Held),
    step: &mut dyn FnMut(&mut Gate),
) -> Outcome {
    let before = g.turn_snapshot().unwrap();
    let (from, foes) = (g.hero().at, engaged(g));
    let aim = g.aim(h, at, held);
    assert!(
        before == g.turn_snapshot().unwrap(),
        "asking changed something. {aim:?}"
    );
    g.note.clear();
    g.press(h, at, held);
    if let Answer::No(why) = &aim.answer {
        assert_eq!(g.note, *why);
        assert!(!why.is_empty());
        assert!(
            before == g.turn_snapshot().unwrap(),
            "a refusal did something. {aim:?}"
        );
        return Outcome::Refused;
    }
    let stand = aim.walk.as_ref().map(|w| w.stand);
    let Deed::Strike(k) = aim.deed else {
        if g.walk.is_none() {
            assert!(!g.note.is_empty() || g.target.is_some(), "silent. {aim:?}");
            return Outcome::Answered;
        }
        for _ in 0..PATIENCE {
            if g.walk.is_none() {
                break;
            }
            step(g);
        }
        let stand = stand.expect("a walk nobody showed");
        let off = distance(g.hero().at, stand);
        if off >= 6. && joined(g, &aim, from, foes) {
            return Outcome::Joined;
        }
        assert!(
            off < 6.,
            "stands {off} from where it was shown. {} {aim:?}",
            g.note
        );
        assert!(g.pending.is_none(), "struck without saying so. {aim:?}");
        return Outcome::Walked;
    };
    let Target::Foe(i) = aim.on else {
        panic!("a strike at nobody. {aim:?}");
    };
    let own = |g: &Gate| g.pending.as_ref().is_some_and(|p| p.who == HERO);
    for _ in 0..PATIENCE {
        if own(g) || g.phase == Phase::Defeat {
            break;
        }
        if joined(g, &aim, from, foes) {
            return Outcome::Joined;
        }
        step(g);
    }
    assert!(own(g), "the strike never came. {} {aim:?}", g.note);
    let hit = g.pending.as_ref().unwrap();
    assert_eq!((hit.to, hit.kind), (i, k));
    let (f, v, guard) = g.meeting(h, hit);
    let real = odds::weigh(f, v, k, guard, g.terms(h, hit)).0.hit;
    let shown = aim.chance.expect("a strike without a chance");
    let now = (
        g.hero().at,
        g.units[i].at,
        g.units[i].condition.facing,
        g.hero().condition.moved,
    );
    assert!(
        (real - shown).abs() < 0.001,
        "shown {shown}, rolled {real} with {guard:?} from {now:?}. {aim:?}"
    );
    match stand {
        Some(p) => {
            let off = distance(g.hero().at, p);
            assert!(off < 6., "strikes {off} from where it was shown. {aim:?}");
            Outcome::WalkedAndStruck
        }
        None => Outcome::Struck,
    }
}
