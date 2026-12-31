//! Combat traits for the mortal chapter. Each role comes from a placed actor,
//! never from Christof's XP, loot seed or a die roll at spawn time.
//! See BESTIARY.md for printed examples, local rulings and encounter counts.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Role {
    Hero,
    Knight,
    Resident(Resident),
    Rat,
    FeverRat,
    Leader,
    FeverLeader,
    Convent,
    Revenant,
    Feeder,
    Guard,
    Scout,
    Sentry,
    Hunter,
    Carrier,
    Captain,
    FeverCaptain,
    WarGhoul,
    Ahzra,
}

/// The three groups below follow the attribute order on the character sheet.
/// Mental traits only include those used for initiative and resisting ambushes.
#[derive(Clone, Copy)]
struct Dots {
    physical: [u8; 3],
    senses: [u8; 2],
    talents: [u8; 3],
}

impl Role {
    pub(super) fn ordinary(kind: Kind, floor: u8) -> Self {
        match kind {
            Kind::Knight => Self::Knight,
            Kind::Resident(r) => Self::Resident(r),
            Kind::Christof => Self::Hero,
            Kind::Rat => Self::Rat,
            Kind::Leader => Self::Leader,
            Kind::Szlachta => match floor {
                0 => Self::Convent,
                1 => Self::Guard,
                _ => Self::Sentry,
            },
            Kind::Captain => Self::Captain,
            Kind::WarGhoul => Self::WarGhoul,
            Kind::Ahzra => Self::Ahzra,
        }
    }

    /// Keep the scene script's role. ClassInfectious is also present on five
    /// human-shaped ghouls. A weapon name alone doesn't make a rat a carrier.
    pub(super) fn from_scene(kind: Kind, floor: u8, template: &str, class: &[u8]) -> Self {
        match (kind, class) {
            (Kind::Rat, b"ClassInfectious") => Self::FeverRat,
            (Kind::Leader, b"ClassInfectious") => Self::FeverLeader,
            (Kind::Captain, b"ClassInfectious") => Self::FeverCaptain,
            (Kind::Szlachta, _) if template.starts_with("premyslconvent") => Self::Revenant,
            (Kind::Szlachta, _) if template == "szlachtaconvent" => Self::Convent,
            (Kind::Szlachta, _) if template == "szlachtaeating" => Self::Feeder,
            (Kind::Szlachta, b"ClassInfectious") => Self::Carrier,
            (Kind::Szlachta, b"WalkCycle") if floor == 1 => Self::Scout,
            (Kind::Szlachta, b"WalkCycle") => Self::Hunter,
            _ => Self::ordinary(kind, floor),
        }
    }

    pub(super) fn name(self, kind: Kind) -> &'static str {
        match self {
            Self::FeverRat => "Fever Rat",
            Self::FeverLeader => "Fever Leader",
            Self::Revenant => "Premysl Revenant",
            Self::Feeder => "Feeding Szlachta",
            Self::Scout => "Szlachta Scout",
            Self::Sentry => "Szlachta Sentry",
            Self::Hunter => "Szlachta Hunter",
            Self::Carrier => "Fever Szlachta",
            Self::FeverCaptain => "Fever Captain",
            _ => kind.name(),
        }
    }

    pub(super) fn infectious(self) -> bool {
        matches!(
            self,
            Self::FeverRat | Self::FeverLeader | Self::Carrier | Self::FeverCaptain
        )
    }

    /// Spendable healing budget for a fight, not total blood capacity.
    pub(super) fn reserve(self) -> u8 {
        match self {
            Self::Hero
            | Self::Knight
            | Self::Rat
            | Self::FeverRat
            | Self::Leader
            | Self::FeverLeader
            | Self::Convent => 0,
            Self::Ahzra => 2,
            Self::Resident(r) => r.blood(),
            _ => 1,
        }
    }

    fn dots(self) -> Dots {
        //                Str Dex Sta    Per Wits    Alert Athletics Brawl
        let (physical, senses, talents) = match self {
            Self::Knight => ([3, 3, 3], [2, 2], [2, 2, 2]),
            Self::Resident(r) => {
                let f = r.fighter();
                let (perception, alertness) = r.senses();
                (
                    [f.strength, f.dex, f.stamina],
                    [perception, f.wits],
                    [alertness, f.athletics, f.brawl],
                )
            }
            Self::Hero => unreachable!("Christof uses his equipment and training"),
            // Individual animals (DA20 pp. 396, 398–400), not swarm totals.
            Self::Rat => ([1, 2, 3], [2, 1], [2, 3, 1]),
            Self::FeverRat => ([1, 2, 2], [2, 2], [2, 3, 1]),
            Self::Leader => ([2, 3, 3], [2, 2], [3, 3, 2]),
            Self::FeverLeader => ([2, 2, 2], [2, 3], [3, 3, 2]),
            // Rank and file use vassal creation (G&R pp. 116–119).
            Self::Convent => ([1, 2, 3], [2, 1], [1, 1, 1]),
            // The Premysl actors carry scimitars. DA20 p. 349 saber, G&R p. 119 Potence.
            Self::Revenant => ([3, 2, 2], [2, 2], [2, 1, 1]),
            Self::Feeder => ([2, 2, 2], [1, 1], [1, 1, 1]),
            Self::Guard => ([1, 2, 3], [2, 2], [2, 1, 1]),
            Self::Scout => ([1, 3, 2], [3, 3], [3, 2, 1]),
            Self::Sentry => ([2, 2, 3], [2, 2], [2, 2, 1]),
            Self::Hunter => ([2, 3, 2], [3, 2], [3, 2, 2]),
            Self::Carrier => ([2, 2, 2], [2, 2], [1, 1, 2]),
            Self::Captain => ([3, 3, 3], [3, 3], [3, 2, 2]),
            Self::FeverCaptain => ([2, 3, 2], [3, 2], [2, 2, 2]),
            // The lone Szlachta2 is closest to the G&R p. 178 example.
            Self::WarGhoul => ([4, 3, 4], [3, 2], [3, 2, 3]),
            // Physical primary 3/3/4, then 10 freebies for Str and Dex,
            // 2 for Brawl 4. A local sheet, not a published NPC.
            Self::Ahzra => ([4, 4, 4], [3, 2], [3, 2, 4]),
        };
        Dots {
            physical,
            senses,
            talents,
        }
    }

    pub(super) fn ambush_traits(self) -> (u8, u8) {
        // The party has the sheet's Perception and two trained dots.
        if self == Self::Hero {
            return (3, 2);
        }
        let d = self.dots();
        (d.senses[0], d.talents[0])
    }

    pub(super) fn fighter(self) -> Fighter {
        if let Self::Resident(r) = self {
            return r.fighter();
        }
        if self == Self::Knight {
            return Fighter {
                weapon: Weapon::Halberd,
                damage: 7,
                skill: 2,
                dex: 3,
                armor: 2,
                ..KNIGHT
            };
        }
        if self == Self::Hero {
            return KNIGHT;
        }
        let Dots {
            physical: [strength, dex, stamina],
            senses: [_, wits],
            talents: [_, athletics, brawl],
        } = self.dots();
        let track = match self {
            Self::Rat | Self::FeverRat | Self::Leader | Self::FeverLeader => HealthTrack::Rat,
            Self::Convent | Self::Revenant => HealthTrack::Extra,
            _ => HealthTrack::Standard,
        };
        let rat = track == HealthTrack::Rat;
        let war = self == Self::WarGhoul;
        let vampire = self == Self::Ahzra;
        Fighter {
            strength,
            dex,
            stamina,
            wits,
            athletics,
            brawl,
            track,
            vampire,
            skill: u8::from(self == Self::Revenant),
            archery: 0,
            ghoul: !vampire,
            potence: u8::from(!vampire), // DA20 pp. 234, 396, 400, added at roll time.
            celerity: u8::from(matches!(self, Self::FeverRat | Self::FeverLeader)),
            fortitude: u8::from(war),
            // Preserve the published eight body soak dice. Redemption also
            // assigns Fortitude, so only three dice come from bone plates.
            armor: match self {
                Self::Captain | Self::FeverCaptain => 2,
                Self::WarGhoul => 3,
                _ => 0,
            },
            bone_plates: war,
            weapon: if rat {
                Weapon::Bite
            } else if self == Self::Revenant {
                Weapon::Sword
            } else {
                Weapon::Talons
            },
            damage: strength + u8::from(!rat) + u8::from(self == Self::Revenant), // DA20 p. 268, Strength + 1 claws.
            mods: vtm_game::rpg::dark_ages::Modifiers {
                speed_divisor: 1,
                ..Default::default()
            },
            ..KNIGHT
        }
    }
}

impl Unit {
    pub(super) fn assign(&mut self, role: Role, campaign: &Campaign) {
        self.role = role;
        self.f = Gate::tune_fighter(campaign, role.fighter());
        self.blood = role.reserve();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vtm_game::rpg::dark_ages::Damage;

    #[test]
    fn individual_rats_use_animal_levels_and_one_potence_die() {
        for role in [Role::Rat, Role::FeverRat, Role::Leader, Role::FeverLeader] {
            let f = role.fighter();
            assert!(f.ghoul && !f.vampire);
            assert_eq!(f.potence, 1);
            assert_eq!(Attack::Strike.damage_pool(f, 0), f.strength + 1);
            assert_eq!(Attack::Strike.inflicted_damage(f, KNIGHT), Damage::Bashing);
            assert_eq!(
                Attack::Strike.soak_pool(f, KNIGHT),
                KNIGHT.stamina + KNIGHT.armor
            );
            assert_eq!(role.reserve(), 0);
            for double_health in [false, true] {
                let mut animal = Fighter { double_health, ..f };
                for step in 0..=animal.health() {
                    animal.wounds = step;
                    assert_eq!(
                        animal.penalty(),
                        [0, 0, 1, 5, 5][(step / animal.boxes(1)) as usize]
                    );
                    assert_eq!(animal.conscious(), step < animal.health());
                }
            }
        }
        let fast = Role::FeverRat.fighter();
        assert_eq!(
            (
                fast.celerity,
                fast.initiative(4),
                fast.attack_pool(Attack::Strike)
            ),
            (1, (9, 5), 4)
        );
        let rat = Role::Rat.fighter();
        assert_eq!(
            (
                rat.celerity,
                rat.initiative(4),
                rat.attack_pool(Attack::Strike)
            ),
            (0, (7, 3), 3)
        );
        assert_eq!(
            Attack::Bite.damage_type(Role::Ahzra.fighter()),
            Damage::Aggravated
        );
    }

    #[test]
    fn a_companion_can_be_examined() {
        assert_eq!(Role::Hero.ambush_traits(), (3, 2));
    }

    #[test]
    fn natural_plates_leave_fortitude_and_stamina_on_a_gap_or_head_strike() {
        let war = Role::WarGhoul.fighter();
        assert_eq!((war.armor, war.armor_penalty(), war.fortitude), (3, 0, 1));
        assert_eq!(war.attack_pool(Attack::Strike), 6);
        assert_eq!(Attack::Strike.damage_pool(war, 0), 6);
        assert_eq!(Attack::Strike.soak_pool(KNIGHT, war), 8);
        for attack in [
            Attack::Bypass,
            Attack::called(Delivery::Melee, Location::Head, false),
        ] {
            assert_eq!(attack.soak_pool(KNIGHT, war), 5);
        }
        assert_eq!(
            Attack::Strike.soak_pool(KNIGHT, Fighter { armor: 0, ..war }),
            5
        );
        let captain = Role::Captain.fighter();
        assert_eq!((captain.armor, captain.armor_penalty()), (2, 1));
        assert_eq!(Attack::Strike.soak_pool(KNIGHT, captain), 5);
        assert_eq!(
            Attack::Strike.soak_pool(war, Fighter { armor: 0, ..KNIGHT }),
            0
        );
        let boss = Role::Ahzra.fighter();
        assert!(boss.vampire && !boss.ghoul);
        assert_eq!(Attack::Water.soak_pool(KNIGHT, boss), 0);
    }

    #[test]
    fn lookouts_detect_ambushes_and_scene_classes_select_carriers() {
        for (role, watch) in [
            (Role::Feeder, 2),
            (Role::Guard, 4),
            (Role::Scout, 6),
            (Role::Hunter, 6),
        ] {
            let (per, alert) = role.ambush_traits();
            assert_eq!(role.fighter().pool_for(per + alert, false), watch);
        }
        for kind in [Kind::Rat, Kind::Leader, Kind::Szlachta, Kind::Captain] {
            assert!(Role::from_scene(kind, 2, "szlachta", b"ClassInfectious").infectious());
            assert!(!Role::from_scene(kind, 2, "szlachta", b"WalkCycle").infectious());
            assert!(!Role::from_scene(kind, 2, "szlachta", b"").infectious());
        }
    }
}
