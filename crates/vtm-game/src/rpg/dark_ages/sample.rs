//! Random fighters for the tests of the rules, from a fixed seed.
use super::*;
use crate::rpg::firearms::{Fire, Gun, Mode};

pub struct Dice(pub u64);
impl Dice {
    pub fn below(&mut self, n: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as u32) % n
    }
    pub fn upto(&mut self, n: u8) -> u8 {
        self.below(u32::from(n) + 1) as u8
    }
    pub fn rarely(&mut self) -> bool {
        self.below(6) == 0
    }
    pub fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u32) as usize]
    }
}

const WEAPONS: [Weapon; 16] = [
    Weapon::Sword,
    Weapon::Dagger,
    Weapon::Spear,
    Weapon::Halberd,
    Weapon::Battleaxe,
    Weapon::Morningstar,
    Weapon::Hammer,
    Weapon::Feral,
    Weapon::Unarmed,
    Weapon::Bite,
    Weapon::Talons,
    Weapon::Staff,
    Weapon::Scythe,
    Weapon::Greatsword,
    Weapon::Longbow,
    Weapon::Crossbow,
];

pub fn attacks() -> Vec<Attack> {
    use Attack::*;
    let mut all = vec![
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
    ];
    let mut how = vec![Delivery::Melee, Delivery::Bow, Delivery::Throw];
    for gun in [Gun::Pistol, Gun::Rifle, Gun::Smg, Gun::Shotgun] {
        for mode in [Mode::Single, Mode::Burst, Mode::Auto, Mode::Strafe] {
            for off in [false, true] {
                how.push(Delivery::Bullet(Fire { gun, mode, off }));
            }
        }
    }
    for d in how {
        for z in Location::ALL {
            for gap in [false, true] {
                all.push(Called(d, z, gap));
            }
        }
    }
    all
}

pub fn fighter(d: &mut Dice) -> Fighter {
    let mut f = KNIGHT;
    f.dex = 1 + d.upto(6);
    f.strength = 1 + d.upto(6);
    f.stamina = 1 + d.upto(5);
    f.wits = 1 + d.upto(4);
    f.potence = d.upto(4);
    f.celerity = d.upto(4);
    f.brawl = d.upto(5);
    f.skill = d.upto(5);
    f.athletics = d.upto(5);
    f.archery = d.upto(5);
    f.weapon = d.pick(&WEAPONS);
    f.damage = (f.strength + d.upto(6)).saturating_sub(1);
    f.armor = d.upto(5);
    f.bone_plates = d.rarely();
    f.helmet = d.below(2) == 0;
    f.shield = d.below(3) == 0;
    f.innate_soak = d.upto(2);
    f.fortitude = d.upto(4);
    f.vampire = d.below(2) == 0;
    f.ghoul = !f.vampire && d.below(2) == 0;
    f.track = d.pick(&[
        HealthTrack::Standard,
        HealthTrack::Standard,
        HealthTrack::Extra,
        HealthTrack::Rat,
        HealthTrack::Wolf,
        HealthTrack::Alligator,
        HealthTrack::Viper,
        HealthTrack::Vozhd,
    ]);
    f.double_health = d.rarely();
    f.wounds = d.upto(f.health());
    f.outnumbered = d.upto(5);
    if d.below(3) == 0 {
        f.gear[0] = Some(Trade {
            dice: 1 + d.upto(1) as i8,
            gain: Technique::Weapon,
            cost: Technique::Dodge,
        });
        f.gear[1] = Some(Trade {
            dice: 2,
            gain: Technique::Parry,
            cost: Technique::Weapon,
        });
    }
    for _ in 0..d.upto(6) {
        let stat = d.pick(Edge::ALL);
        f.mods.kit.add(stat, d.upto(16) as i8 - 5);
    }
    let m = &mut f.mods;
    m.kit.beat = d.upto(4);
    m.kit.first = d.rarely();
    m.kit.again = d.rarely();
    m.kit.near = d.rarely();
    m.kit.far = d.rarely();
    m.kit.surprise = d.rarely();
    m.kit.aimed = d.rarely();
    m.kit.enemy_hurt = d.below(2) == 0;
    m.kit.enemy_prone = d.rarely();
    m.kit.enemy_vampire = d.below(2) == 0;
    m.charm.swift = d.rarely();
    m.charm.guard_dice = 3 * u8::from(d.rarely());
    m.charm.attack = d.upto(2) as i8 - 1;
    m.charm.damage = 2 * u8::from(d.rarely());
    m.charm.bypass = d.rarely();
    m.firearms = d.upto(4);
    m.ballistic = d.pick(&[None, Some(4), Some(6), Some(8)]);
    m.shots = d.upto(3);
    m.step = d.upto(3);
    m.difficulty = d.upto(3);
    m.attack_bonus = d.upto(4);
    m.attack_penalty = d.upto(4);
    m.blinded = d.rarely();
    m.immobile = d.below(20) == 0;
    m.ignore_pain = d.rarely();
    m.willpower = d.rarely();
    m.parrying_dagger = d.rarely();
    m.active_celerity = d.rarely();
    m.active_fortitude = d.rarely();
    m.active_potence = d.rarely();
    m.serpent_skin = d.rarely();
    m.shadow_play = d.rarely();
    m.cover = d.upto(2);
    m.overburdened = d.rarely();
    m.speed_divisor = d.pick(&[1, 1, 1, 2, 0]);
    f
}
