//! V20 pp. 274, 277–281. The ranged weapon table is independent of the
//! calendar. A bullet supplies its own rating and does not use Strength.
use super::dark_ages::{Attack, Delivery, Location};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Gun {
    Revolver,
    Magnum,
    Pistol,
    HeavyPistol,
    Rifle,
    Compact,
    Smg,
    Assault,
    Shotgun,
    AutoShotgun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    pub damage: u8,
    pub range: u16,
    pub rate: u8,
    pub capacity: u8,
    pub chamber: bool,
    pub automatic: bool,
}
impl Gun {
    pub const ALL: [Gun; 10] = [
        Self::Revolver,
        Self::Magnum,
        Self::Pistol,
        Self::HeavyPistol,
        Self::Rifle,
        Self::Compact,
        Self::Smg,
        Self::Assault,
        Self::Shotgun,
        Self::AutoShotgun,
    ];
    pub fn profile(self) -> Profile {
        use Gun::*;
        let (damage, range, rate, capacity) = match self {
            Revolver => (4, 12, 3, 6),
            Magnum => (6, 35, 2, 6),
            Pistol => (4, 20, 4, 15),
            HeavyPistol => (5, 25, 3, 13),
            Rifle => (8, 200, 1, 3),
            Compact => (4, 20, 3, 17),
            Smg => (4, 50, 3, 30),
            Assault => (7, 150, 3, 30),
            Shotgun => (8, 20, 1, 5),
            AutoShotgun => (8, 20, 3, 6),
        };
        Profile {
            damage,
            range,
            rate,
            capacity,
            chamber: !matches!(self, Revolver | Magnum),
            automatic: matches!(self, Compact | Smg | Assault),
        }
    }
    pub fn one_hand(self) -> bool {
        matches!(
            self,
            Self::Revolver | Self::Magnum | Self::Pistol | Self::HeavyPistol | Self::Compact
        )
    }
    pub fn difficulty(self, metres: f32) -> Option<u8> {
        let r = self.profile().range as f32;
        if !(0.0..=2.0 * r).contains(&metres) {
            None
        } else if metres <= 2. {
            Some(4)
        } else if metres <= r {
            Some(6)
        } else {
            Some(8)
        }
    }
    pub fn shot(self, mode: Mode) -> Attack {
        Attack::called(
            Delivery::Bullet(Fire {
                gun: self,
                mode,
                off: false,
            }),
            Location::Body,
            false,
        )
    }
    /// Perception limits the turns, the optic only benefits the first.
    pub fn aim(self, skill: u8, perception: u8, turns: u8) -> u8 {
        if skill == 0 || perception == 0 || turns == 0 {
            return 0;
        }
        perception.min(turns) + 2 * u8::from(self == Self::Rifle)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Single,
    Burst,
    Auto,
    Strafe,
}
impl Mode {
    pub fn accuracy(self) -> u8 {
        match self {
            Self::Single => 0,
            Self::Burst => 2,
            _ => 10,
        }
    }
    pub fn recoil(self) -> u8 {
        match self {
            Self::Single => 0,
            Self::Burst => 1,
            _ => 2,
        }
    }
    pub fn spray(self) -> bool {
        matches!(self, Self::Auto | Self::Strafe)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fire {
    pub gun: Gun,
    pub mode: Mode,
    pub off: bool,
}
impl Fire {
    pub fn permits(self, location: Location, bypass: bool) -> bool {
        (self.mode == Mode::Single || self.gun.profile().automatic)
            && (!self.off || self.gun.one_hand())
            && (!self.mode.spray() || location == Location::Body && !bypass)
    }
    pub fn label(self) -> &'static str {
        match self.mode {
            Mode::Single if self.off => "Off-hand shot",
            Mode::Single => "Shoot",
            Mode::Burst => "Three-round burst",
            Mode::Auto => "Full auto",
            Mode::Strafe => "Strafe",
        }
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Load {
    pub magazine: u8,
    pub chambered: bool,
}
impl Load {
    pub fn total(self) -> u8 {
        self.magazine.saturating_add(u8::from(self.chambered))
    }
    pub fn valid(self, g: Gun) -> bool {
        let p = g.profile();
        self.magazine <= p.capacity
            && (!self.chambered || p.chamber)
            && (self.magazine == 0 || !p.chamber || self.chambered)
    }
    /// First insert fills the magazine and cycles one into an empty chamber.
    /// A later top-up can reach the listed +1. Never create or discard rounds.
    pub fn reload(&mut self, gun: Gun, reserve: u16) -> u8 {
        let p = gun.profile();
        if !self.valid(gun) {
            return 0;
        }
        let n = reserve.min(u16::from(p.capacity - self.magazine)) as u8;
        self.magazine += n;
        if p.chamber && !self.chambered && self.magazine > 0 {
            self.magazine -= 1;
            self.chambered = true;
        }
        n
    }
    pub fn cost(self, shot: Fire) -> Option<u8> {
        let p = shot.gun.profile();
        if !self.valid(shot.gun) || !shot.permits(Location::Body, false) {
            return None;
        }
        match shot.mode {
            Mode::Single if self.total() > 0 => Some(1),
            Mode::Burst if self.total() >= 3 => Some(3),
            Mode::Auto if self.magazine * 2 >= p.capacity => Some(self.total()),
            Mode::Strafe if self.magazine > 0 => Some(self.total()),
            _ => None,
        }
    }
    pub fn discharge(&mut self, shot: Fire) -> Option<u8> {
        let cost = self.cost(shot)?;
        let remaining = self.total() - cost;
        self.chambered = shot.gun.profile().chamber && remaining > 0;
        self.magazine = remaining - u8::from(self.chambered);
        Some(cost)
    }
}
/// Allocation order begins with the chosen target, then the nearest bodies
/// along the sweep. The first targets get the indivisible remainder.
pub fn sweep(successes: u8, targets: usize, index: usize) -> u8 {
    if index >= targets {
        return 0;
    }
    if targets == 1 {
        return successes / 2;
    }
    let n = usize::from(successes);
    (n / targets + usize::from(index < n % targets)) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpg::dark_ages::{Damage, Defense, KNIGHT, strike};
    #[test]
    fn round_conservation_and_ranges_across_the_table() {
        for g in Gun::ALL {
            let p = g.profile();
            let r = p.range as f32;
            for (d, expected) in [
                (0., Some(4)),
                (2., Some(4)),
                (2.01, Some(6)),
                (r, Some(6)),
                (r + 0.01, Some(8)),
                (2. * r, Some(8)),
                (2. * r + 0.01, None),
                (f32::NAN, None),
            ] {
                assert_eq!(g.difficulty(d), expected);
            }
            for stock in 0..=u16::from(p.capacity) + 4 {
                let mut l = Load::default();
                let n = l.reload(g, stock);
                assert!(l.valid(g));
                assert_eq!(l.total(), n);
                assert_eq!(n, u16::from(p.capacity).min(stock) as u8);
                let top = l.reload(g, stock - u16::from(n));
                assert_eq!(l.total(), n + top);
                assert!(top <= u8::from(p.chamber));
                for mode in [Mode::Single, Mode::Burst, Mode::Auto, Mode::Strafe] {
                    let mut after = l;
                    let spent = after.discharge(g.shot(mode).fire().unwrap());
                    assert!(after.valid(g));
                    assert_eq!(after.total() + spent.unwrap_or(0), l.total());
                    if !p.automatic && mode != Mode::Single {
                        assert_eq!(spent, None);
                    }
                    if spent.is_none() {
                        assert_eq!(after, l);
                    }
                }
            }
        }
    }
    #[test]
    fn burst_magazine_threshold_sweep_and_off_hand() {
        let mut l = Load::default();
        let g = Gun::Smg;
        assert_eq!(l.reload(g, 15), 15);
        let spray = g.shot(Mode::Auto).fire().unwrap();
        assert!(!spray.permits(Location::Eye, false));
        assert!(!spray.permits(Location::Body, true));
        assert!(l.discharge(spray).is_none());
        assert_eq!(l.reload(g, 1), 1);
        assert_eq!(l.discharge(spray), Some(16));
        assert_eq!(l.total(), 0);
        assert_eq!(l.reload(g, 5), 5);
        let burst = g.shot(Mode::Burst).fire().unwrap();
        assert_eq!(l.discharge(burst), Some(3));
        assert_eq!(l.discharge(burst), None);
        assert_eq!(l.total(), 2);
        assert_eq!(sweep(5, 1, 0), 2);
        assert_eq!([0, 1, 2].map(|i| sweep(7, 3, i)), [3, 2, 2]);
        assert_eq!([0, 1, 2].map(|i| sweep(2, 3, i)), [1, 1, 0]);
        assert_eq!(Gun::Rifle.aim(1, 3, 1), 3);
        assert_eq!(Gun::Rifle.aim(1, 3, 9), 5);
        assert_eq!(Gun::Rifle.aim(0, 3, 1), 0);
    }
    #[test]
    fn shots_keep_dark_ages_penalties_and_ignore_strength() {
        let mut a = KNIGHT;
        let mut v = KNIGHT;
        a.mods.firearms = 2;
        a.potence = 5;
        a.armor = 0;
        let shot = Gun::Smg.shot(Mode::Single);
        let burst = Gun::Smg.shot(Mode::Burst);
        let auto = Gun::Smg.shot(Mode::Auto);
        let sweep = Gun::Smg.shot(Mode::Strafe);
        assert_eq!([shot, burst, auto].map(|k| a.attack_pool(k)), [6, 8, 16]);
        assert_eq!([shot, burst, auto].map(|k| k.difficulty(a, v)), [6, 7, 8]);
        assert_eq!([shot, burst, auto].map(|k| k.damage_pool(a, 1)), [4, 4, 4]);
        assert_eq!(shot.damage_pool(a, 3), 6);
        assert_eq!(a.defense_difficulty(Defense::Dodge(0), sweep), 7);
        assert!(!v.can_defend(Defense::Parry(0), burst, a));
        assert!(!v.can_defend(Defense::Block(0), burst, a));
        assert!(v.can_defend(Defense::Dodge(0), burst, a));
        assert_eq!(shot.inflicted_damage(a, v), Damage::Lethal);
        assert_eq!(shot.soak_pool(a, v), v.armor);
        v.vampire = true;
        assert_eq!(shot.inflicted_damage(a, v), Damage::Bashing);
        let head = Attack::called(
            Delivery::Bullet(shot.fire().unwrap()),
            Location::Head,
            false,
        );
        assert_eq!(head.inflicted_damage(a, v), Damage::Lethal);
        assert_eq!(head.damage_pool(a, 1), 5);
        let t = strike(&mut a, &mut v, Defense::Parry(0), shot, || 7);
        assert_eq!(t.attack.successes, 6);
        assert!(t.defense.dice.is_empty());
        assert_eq!(t.damage.dice.len(), 9);
        assert_eq!(t.lost, 2);
        a.mods.cover = 2;
        v.mods.cover = 3;
        a.mods.ballistic = Some(4);
        assert_eq!(shot.difficulty(a, v), 8);
        a.mods.step = 1;
        assert_eq!(a.attack_pool(shot), 5);
        assert_eq!(shot.difficulty(a, v), 9);
        assert!(!burst.allowed_in_series(a, v));
        a.mods.shots = 2;
        assert_eq!(a.attack_pool(shot), 2);
        let off = Attack::called(
            Delivery::Bullet(Fire {
                gun: Gun::Pistol,
                mode: Mode::Single,
                off: true,
            }),
            Location::Body,
            false,
        );
        assert_eq!(off.difficulty(a, v), 10);
    }
}
