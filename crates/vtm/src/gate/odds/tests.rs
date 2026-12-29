//! What this file says against what the dice do: thousands of blows as the
//! rules strike them, between fighters drawn at random.
use super::*;
use vtm_game::rpg::{
    dark_ages::{Delivery, KNIGHT, Location, strike, strike_share},
    firearms::{Gun, Mode},
};

const THROWS: u32 = 5000;

#[test]
fn tactical_estimate_uses_automatic_damage_against_an_immobile_target() {
    let mut victim = KNIGHT;
    victim.mods.immobile = true;
    victim.armor = 0;
    let kind = Attack::Strike;
    let estimate = blow(KNIGHT, victim, kind, None);
    let shown = weigh(KNIGHT, victim, kind, None, Terms::PLAIN).0;
    assert_eq!(estimate.hit, 1.);
    assert!((estimate.harm - shown.harm).abs() < 0.001);
}

/// Dice that fall the same way in every run.
struct Dice(u64);
impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) % n
    }
    fn upto(&mut self, n: u8) -> u8 {
        self.below(u64::from(n) + 1) as u8
    }
    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }
    fn die(&mut self) -> u8 {
        self.below(10) as u8 + 1
    }
    fn roll(&mut self, t: Throw) -> u8 {
        let r = Roll::action(t.dice, t.difficulty, t.twice, false, t.bursts, &mut || {
            self.die()
        });
        r.successes.saturating_add_signed(t.sure)
    }
}

const WEAPONS: [Weapon; 12] = [
    Weapon::Sword,
    Weapon::Dagger,
    Weapon::Halberd,
    Weapon::Morningstar,
    Weapon::Hammer,
    Weapon::Feral,
    Weapon::Unarmed,
    Weapon::Talons,
    Weapon::Staff,
    Weapon::Greatsword,
    Weapon::Longbow,
    Weapon::Crossbow,
];

fn anybody(r: &mut Dice) -> Fighter {
    let mut f = Fighter {
        dex: 1 + r.upto(5),
        strength: 1 + r.upto(4),
        stamina: 1 + r.upto(4),
        skill: r.upto(5),
        brawl: r.upto(4),
        athletics: r.upto(4),
        archery: r.upto(4),
        damage: 2 + r.upto(6),
        weapon: WEAPONS[r.below(12) as usize],
        armor: r.upto(5),
        helmet: r.one_in(3),
        shield: r.one_in(3),
        vampire: r.one_in(2),
        wounds: r.upto(5),
        ..KNIGHT
    };
    if r.one_in(3) {
        (f.potence, f.fortitude) = (r.upto(3), r.upto(3));
    }
    if f.vampire {
        f.bashing = r.upto(f.wounds);
    }
    f.mods.firearms = r.upto(4);
    f.mods.exploding = r.one_in(2);
    f.mods.willpower = r.one_in(4);
    f.mods.active_potence = r.one_in(2);
    f.mods.active_fortitude = r.one_in(2);
    f.mods.dodge_specialty = r.one_in(2);
    f.mods.serpent_skin = r.one_in(6);
    let charm = &mut f.mods.charm;
    charm.attack = r.upto(2) as i8 - 1;
    charm.guard = u8::from(r.one_in(4));
    charm.ward = u8::from(r.one_in(4)) * r.upto(3);
    charm.reprieve = r.one_in(6);
    charm.damage = u8::from(r.one_in(6)) * 2;
    charm.dispel = r.one_in(8);
    charm.daybreak = r.one_in(6);
    charm.ignite = r.one_in(8);
    charm.harden = r.one_in(8);
    charm.soften = r.one_in(8);
    charm.halo = r.one_in(8);
    charm.bypass = r.one_in(8);
    f
}

/// Two who may meet like this, and what the second one does about it.
fn pair(r: &mut Dice, k: Attack) -> (Fighter, Fighter, Defense) {
    loop {
        let (a, mut v) = (anybody(r), anybody(r));
        v.mods.immobile = r.one_in(6);
        let d = [
            Defense::None,
            Defense::Parry(r.upto(1)),
            Defense::Dodge(r.upto(1)),
            Defense::Block(r.upto(1)),
        ][r.below(4) as usize];
        if lands(a, v, k) {
            return (a, v, d);
        }
    }
}

fn kinds() -> Vec<Attack> {
    use Attack::*;
    let far = |how, zone| Attack::called(how, zone, false);
    vec![
        Strike,
        Head,
        Great,
        Stake,
        Shot,
        Water,
        Limb,
        Precise,
        Bypass,
        Kick,
        Punch,
        Tackle,
        Sweep,
        Clinch,
        Hold,
        Bite,
        Riposte,
        Impale,
        Throw,
        Suppress,
        Crush,
        Disarm,
        Jet,
        Vial,
        StakeBolt,
        Grenade,
        Feed(2),
        far(Delivery::Melee, Location::Heart),
        far(Delivery::Bow, Location::Eye),
        far(Delivery::Throw, Location::Arm),
        Gun::Pistol.shot(Mode::Single),
        Gun::Smg.shot(Mode::Auto),
    ]
}

/// What so many blows did.
#[derive(Default)]
struct Seen {
    hit: u32,
    kill: u32,
    daze: u32,
    lost: [u32; MOST],
}
impl Seen {
    fn add(&mut self, s: &Strike, v: Fighter) {
        if !s.connected || s.counter {
            self.lost[0] += 1;
            return;
        }
        let falls = s.fells(v);
        self.hit += 1;
        self.kill += u32::from(falls);
        self.daze += u32::from(s.dazed && !falls);
        self.lost[usize::from(s.lost).min(MOST - 1)] += 1;
    }
    /// As near as so many throws can tell.
    fn proves(&self, (told, wounds): (Blow, Odds), v: Fighter, what: &str) {
        close(told.hit, self.hit, &format!("{what}, hit"));
        close(told.kill, self.kill, &format!("{what}, kill"));
        close(told.daze, self.daze, &format!("{what}, daze"));
        for (n, (&p, &seen)) in wounds.iter().zip(&self.lost).enumerate() {
            close(p, seen, &format!("{what}, {n} wounds"));
        }
        let left = usize::from(v.health().saturating_sub(v.wounds)).max(1);
        let all = wounds.iter().enumerate();
        let harm: f32 = all.map(|(n, p)| n.min(left) as f32 * p).sum();
        assert!((told.harm - harm).abs() < 1e-3, "{what}, harm");
        let deep: f32 = wounds[3..].iter().sum();
        assert!((told.deep - deep).abs() < 1e-3, "{what}, deep");
    }
}
fn close(told: f32, seen: u32, what: &str) {
    let seen = seen as f32 / THROWS as f32;
    let spread = 4.5 * (told * (1. - told) / THROWS as f32).max(0.).sqrt() + 0.002;
    let far = (told - seen).abs();
    assert!(far < spread, "{what}: told {told}, seen {seen}");
}

#[test]
fn the_numbers_are_what_the_dice_give() {
    let mut r = Dice(1);
    let (mut met, mut held, mut stood) = (0, 0, 0);
    for k in kinds() {
        for _ in 0..2 {
            let (a, v, d) = pair(&mut r, k);
            let guard = Throw::guard(v, d, k, a);
            let told = weigh(a, v, k, guard, Terms::PLAIN);
            let what = format!("{k:?} against {d:?}\n{a:?}\n{v:?}\n");
            assert!((hit(a, v, k, guard) - told.0.hit).abs() < 1e-5, "{what}");
            let mut seen = Seen::default();
            for _ in 0..THROWS {
                let (mut x, mut y) = (a, v);
                seen.add(&strike(&mut x, &mut y, d, k, || r.die()), v);
            }
            seen.proves(told, v, &what);
            met += 1;
            held += u32::from(guard.is_some());
            stood += u32::from(told.0.kill < 0.99);
            // The rules tell the chance before a defence themselves.
            let open = hit(a, v, k, None) * 100.;
            let rules = f32::from(k.hit_chance(a, v));
            assert!((open - rules).abs() < 0.51, "{what}: {open}, rules {rules}");
        }
    }
    assert!(met == 64 && held > 15 && stood > 40, "{met} {held} {stood}");
}

#[test]
fn a_strafe_gives_each_its_part_of_one_roll() {
    let mut r = Dice(2);
    let k = Gun::Smg.shot(Mode::Strafe);
    for group in [1, 1, 2, 3, 4, 5] {
        let (a, v, d) = pair(&mut r, k);
        let on = Terms {
            group,
            ..Terms::PLAIN
        };
        let told = weigh(a, v, k, Throw::guard(v, d, k, a), on);
        let mut seen = Seen::default();
        for _ in 0..THROWS {
            let (n, at) = (a.attack_pool(k), k.difficulty(a, v));
            let (paid, bursts) = (a.mods.willpower, a.mods.exploding);
            let mut roll = Roll::action(n, at, false, paid, bursts, &mut || r.die());
            roll.successes = firearms::sweep(roll.successes, group, 0);
            let (mut x, mut y) = (a, v);
            let s = strike_share(&mut x, &mut y, d, k, Some(roll), || r.die());
            seen.add(&s, v);
        }
        seen.proves(told, v, &format!("{group} bodies\n{a:?}\n{v:?}\n"));
    }
}

#[test]
fn two_rolls_against_each_other_and_one_against_a_number() {
    let mut r = Dice(3);
    for _ in 0..24 {
        let [own, foe] = [(); 2].map(|()| Throw {
            dice: r.upto(9),
            difficulty: 3 + r.upto(7),
            sure: r.upto(2) as i8 - 1,
            bursts: r.one_in(2),
            twice: r.one_in(3),
        });
        let least = 1 + r.upto(4);
        let (mut wins, mut enough) = (0, 0);
        for _ in 0..THROWS {
            let n = r.roll(own);
            wins += u32::from(n > r.roll(foe));
            enough += u32::from(n >= least);
        }
        close(beats(own, foe), wins, &format!("{own:?} beats {foe:?}"));
        let told = reaches(own, usize::from(least));
        close(told, enough, &format!("{own:?} reaches {least}"));
        assert!((own.odds().iter().sum::<f32>() - 1.).abs() < 1e-4);
    }
}

#[test]
fn a_guarded_boss_loses_half_and_a_moved_heart_is_missed() {
    let mut r = Dice(4);
    let mut moved = 0;
    for _ in 0..20 {
        let (a, mut v, _) = pair(&mut r, Attack::Stake);
        v.mods.charm.reprieve = false;
        let of = |share, heart| {
            let on = Terms {
                share,
                heart,
                ..Terms::PLAIN
            };
            weigh(a, v, Attack::Stake, None, on)
        };
        let (whole, wounds) = of(1., true);
        let (half, kept) = of(0.5, true);
        for (n, p) in kept.iter().enumerate().take(MOST / 2 - 1) {
            let from = if n == 0 {
                wounds[0]
            } else {
                wounds[2 * n - 1] + wounds[2 * n]
            };
            assert!((p - from).abs() < 1e-4, "{n}: {p} from {from}");
        }
        assert!(half.hit == whole.hit && half.harm <= whole.harm + 1e-5);
        // Three wounds stake a heart that is where it should be.
        let missed = of(1., false).0;
        assert!(whole.kill >= whole.deep - 1e-5 && missed.kill <= whole.kill);
        moved += u32::from(missed.kill + 0.01 < whole.kill);
    }
    assert!(moved > 5, "{moved}");
}
