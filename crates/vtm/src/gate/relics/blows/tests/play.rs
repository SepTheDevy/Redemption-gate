//! Two heroes who carry all of this and do whatever comes to their minds.
use super::*;
use Attack::{
    Bypass, Clinch, Crush, Disarm, Great, Head, Hold, Kick, Limb, Precise, Shot, Sweep, Tackle,
};
use series::{Series, Step};

/// Decides for the heroes, apart from the dice of the fight.
struct Mind(u64);
impl Mind {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
    fn one<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

const FINDS: [Item; 3] = [Item::Boar, Item::FineCut, Item::Mercy];
const ARMS: [Item; 6] = [
    Item::Hammer,
    Item::Claymore,
    Item::Scythe,
    Item::Halberd,
    Item::Shotgun,
    Item::AutoShotgun,
];

/// A fight with whatever these two and their foes happen to bring.
fn melee(m: &mut Mind, foes: &[Kind]) -> (Gate, Handle) {
    let (mut g, h) = hall(foes);
    g.rng = m.below(1 << 30) as u64 * 2 + 1;
    for who in [0, 1] {
        let weapon = m.one(&ARMS);
        let bag = g.kit_bag_mut(who);
        if let Some(gun) = weapon.gun() {
            bag.add(Item::Shells, 12);
            bag.add(weapon, 1);
            bag.reload(gun);
            bag.equip(weapon);
        } else {
            arm(&mut g, &h, who, weapon);
        }
        for item in FINDS {
            if m.below(3) > 0 {
                arm(&mut g, &h, who, item);
            }
        }
        g.refit(&h, who);
    }
    for i in 0..g.units.len() {
        let spot = [m.below(700) as f32 - 350., m.below(700) as f32 - 350., 0.];
        g.units[i].at = spot;
    }
    // One of them comes later.
    if foes.len() > 1 && m.below(2) == 0 {
        let last = g.units.len() - 1;
        g.units[last].at[0] += 900.;
        g.units[last].engaged = false;
        g.order.retain(|&i| i != last);
    }
    (g, h)
}

/// The dice of the fight say what a blow does, but the heroes strike hard and
/// their foes do not, or most fights would be over before anything happens.
fn brave(g: &Gate, hit: &Impact, s: &mut Strike) {
    let n = (g.rng >> 24) % 12;
    if hit.who >= g.team() {
        s.lost = s.lost.min(1);
    } else if n < 8 {
        (s.connected, s.damage_type) = (true, Damage::Lethal);
        s.lost = [1, 1, 1, 1, 2, 2, 4, 9][n as usize];
    }
}

/// One order of the hero in control.
fn input(g: &mut Gate, h: &Handle, m: &mut Mind) {
    let foes: Vec<usize> = g.standing().collect();
    let to = m.one(&foes);
    g.target = Some(to);
    let kind = m.one(&[
        Attack::Strike,
        Great,
        Great,
        Great,
        Limb,
        Limb,
        Head,
        Precise,
        Bypass,
        Sweep,
        Disarm,
        Kick,
        Tackle,
        Hold,
        Clinch,
        Crush,
        Shot,
    ]);
    match m.below(16) {
        0 | 1 => {
            let [x, y, z] = g.units[m.below(g.units.len())].at;
            let at = [
                x + m.below(300) as f32 - 150.,
                y + m.below(300) as f32 - 150.,
                z,
            ];
            g.act(h, Action::Move(at));
        }
        2 if g.usable(Action::Delay) => g.delay(),
        3 if g.usable(Action::Delay) => {
            let i = m.one(&g.order);
            g.delay_after(i);
        }
        4 => g.declare(h, Plan::Guard(Defense::Dodge(0))),
        5 => {
            let dodge = Some(Step::Guard(Defense::Dodge(0)));
            let blow = Some(Step::Attack(kind, Some(to)));
            g.declare(h, Plan::Series(Series([blow, dodge, None, None])));
        }
        6 => g.declare(
            h,
            m.one(&[Plan::Prone, Plan::Feint, Plan::Run, Plan::Release]),
        ),
        7 | 8 => g.declare(
            h,
            m.one(&[Plan::Escape, Plan::Rise(false), Plan::Reload(false)]),
        ),
        9 => g.end_turn(),
        10..=12 => {
            let gun = g.campaign.bag.gun();
            g.declare(h, Plan::Single(gun.map_or(kind, reach::blast)));
        }
        _ => g.declare(h, Plan::Single(kind)),
    }
}

/// What holds at every moment of a fight.
fn check(g: &mut Gate, lives_here: bool) {
    if g.round > 0 && g.phase != Phase::Defeat {
        for i in 0..g.units.len() {
            let u = &g.units[i];
            let due = u.alive() && u.engaged;
            let slots = g.order.iter().filter(|&&n| n == i).count();
            assert!(slots <= 1 && (slots == 1 || !due), "{i} in {:?}", g.order);
        }
    }
    assert!(sound(g));
    if lives_here && g.can_save_turn() {
        reloaded(g);
    }
}

/// Notes what must not happen twice in a round or in a fight.
fn count(g: &mut Gate, runs: &mut Vec<String>, helped: &mut Vec<String>) {
    for line in std::mem::take(&mut g.history) {
        let Some((wearer, rest)) = line.split_once(" / ") else {
            continue;
        };
        let (seen, key) = match rest.split_once(" > ") {
            Some(("Boar signet", _)) => (&mut *runs, wearer.to_owned()),
            Some(("Pilgrim's cord", _)) => (&mut *helped, line.clone()),
            _ => continue,
        };
        assert!(!seen.contains(&key), "twice: {line}");
        seen.push(key);
    }
}

/// Plays one fight and says how it ended.
fn bout(seed: u64) -> Phase {
    let mut m = Mind(seed * 7919 + 1);
    let here = [
        SWORD,
        SWORD,
        Kind::Resident(Resident::BoneGreat),
        Kind::Resident(Resident::BoneBow),
        Kind::Resident(Resident::BoneBow),
        Kind::Resident(Resident::Corpse),
        Kind::Resident(Resident::Corpse),
        Kind::Rat,
    ];
    let lives_here = !seed.is_multiple_of(4);
    let mut foes: Vec<Kind> = here.into_iter().filter(|_| m.below(3) == 0).collect();
    if !lives_here {
        foes.insert(0, m.one(&[NAMED, ELDER]));
    }
    if foes.is_empty() {
        foes.push(SWORD);
    }
    let (mut g, h) = melee(&mut m, &foes);
    let _blows = probe(Script {
        strike: Some(brave),
        ..Default::default()
    });
    let (mut runs, mut helped) = (Vec::new(), Vec::new());
    let (mut round, mut steps, mut orders) = (g.round, 0, 0);
    while g.round > 0 && g.round < 14 && g.phase != Phase::Defeat {
        check(&mut g, lives_here && steps % 23 == 0);
        if g.phase == Phase::Player && g.ready() {
            orders += 1;
            // Even somebody who never makes up his mind can end his turn.
            if orders > 60 {
                g.end_turn();
            } else {
                input(&mut g, &h, &mut m);
            }
        } else {
            step(&mut g, &h);
        }
        count(&mut g, &mut runs, &mut helped);
        steps += 1;
        if g.round != round {
            (round, steps, orders) = (g.round, 0, 0);
            runs.clear();
        }
        assert!(steps < 3000, "seed {seed}, {:?} {:?}", g.phase, g.note);
    }
    if g.phase == Phase::Explore {
        let clean = |u: &Unit| u.condition.relics.blows.empty();
        assert!(g.units.iter().all(clean), "seed {seed}");
    }
    g.phase
}

#[test]
fn whatever_the_heroes_do_a_fight_goes_on_and_ends() {
    let won = (1..=16).filter(|&seed| bout(seed) == Phase::Explore);
    assert!(won.count() > 5);
}
