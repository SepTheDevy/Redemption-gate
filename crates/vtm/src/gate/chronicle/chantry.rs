use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Chantry {
    pub entered: bool,
    pub tree: u8,
    pub prisoners: bool,
    pub erik: bool,
    pub challenged: bool,
    pub done: bool,
}
impl Chantry {
    pub fn reward(&self) -> u32 {
        50 * u32::from(self.prisoners) + 100 * u32::from(self.erik) + 1500 * u32::from(self.done)
    }
}
impl Story {
    pub fn chantry_valid(&self, i: u8) -> bool {
        let a = &self.chantry;
        let boss = self.floor(35).defeated.contains(&30);
        (self.tunnels.reported
            || (!matches!(i, 32..=35)
                && a == &Chantry::default()
                && !(32..=35).any(|n| self.floors.contains_key(&n))))
            && a.tree <= 7
            && (!a.erik || self.floor(34).defeated.contains(&34))
            && (a.erik || i != 35 && !a.challenged)
            && (!boss || a.challenged)
            && (!a.done || boss)
    }
    pub fn chantry_entry(&self, i: u8) -> Option<Cue> {
        let a = &self.chantry;
        match i {
            32 if !a.entered => Some(Cue::ChantryIntro),
            35 if !a.done && self.floor(35).defeated.contains(&30) => Some(Cue::ArdanDeath),
            _ => None,
        }
    }
    pub fn chantry_goal(&self, i: u8) -> (&'static str, Visit) {
        let a = &self.chantry;
        if a.done {
            return (
                "Report to Ecaterina at the University.",
                if i == 6 { Mentor } else { self.toward(i, 6) },
            );
        }
        match i {
            32 => ("Descend through the chantry.", Door(P(33))),
            33 => ("Find Erik below the cells.", Door(P(34))),
            34 if !a.erik => (
                if self.floor(34).defeated.contains(&34) {
                    "Free Erik from the ward."
                } else {
                    "Defeat the gargoyle guarding Erik."
                },
                Event(37),
            ),
            34 => ("Enter Ardan’s sanctum.", Door(P(35))),
            35 => ("Confront Ardan.", Event(30)),
            _ => ("Enter the chantry beneath Golden Lane.", self.toward(i, 32)),
        }
    }
}
impl Gate {
    pub(super) fn free_erik(&mut self, h: &Handle) {
        let s = &self.campaign.journey.story;
        if s.chantry.erik {
            return;
        }
        if s.floor(34).defeated.contains(&34) {
            self.opening_sound("disciplineCast_crystalWind", self.hero().at, 0.32);
            self.start_talk(h, Cue::ErikFreed);
        } else if let Some(i) = self
            .units
            .iter()
            .position(|u| u.kind == Kind::Resident(Resident::Gargoyle) && u.alive())
        {
            self.act(h, Action::Target(i));
            self.message("The gargoyle sustains the ward.");
        }
    }
    pub(super) fn end_chantry(&mut self, h: &Handle, cue: Cue) -> bool {
        let a = &mut self.campaign.journey.story.chantry;
        match cue {
            Cue::ChantryIntro => a.entered = true,
            Cue::LivingTree => a.tree |= 1,
            Cue::TreeSecond => a.tree |= 2,
            Cue::Laboratory => a.tree |= 4,
            Cue::Prisoners if !a.prisoners => {
                a.prisoners = true;
                if let Some(s) = self.sites.iter_mut().find(|s| s.key == 217) {
                    s.used = true
                }
                self.log("Prisoners freed".into());
            }
            Cue::ErikFreed if !a.erik => {
                a.erik = true;

                let mut c = self.snapshot();
                c.recruit_erik();
                self.reload = Some(c);
                self.log("Erik joined you. The ward is broken.".into());
                return true;
            }
            Cue::Ardan if !a.challenged => a.challenged = true,
            Cue::ArdanDeath if !a.done => {
                a.done = true;
                self.log("Chantry defeated".into());
                self.reload = Some(self.snapshot().enter(P(6), 0));
                return true;
            }
            _ => return false,
        }
        self.note = self.campaign.objective().into();
        self.save(false);
        if cue == Cue::Ardan {
            if let Some((to, k)) = self.story.opener.take() {
                self.open_attack(h, to, k)
            } else {
                self.detect(h);
            }
        }
        true
    }
}
// Dark Ages pp. 297, 299. The AI allocates one point to Strength,
// two to Stamina. Declining to extend or recast is a tactical choice.
impl Unit {
    pub(in crate::gate) fn earth_dice(&self) -> Option<u8> {
        match self.kind {
            Kind::Resident(Resident::Sorcerer) => Some(5),
            Kind::Resident(Resident::Virstania | Resident::Regent) => Some(6),
            Kind::Resident(Resident::Etrius) => Some(8),
            Kind::Resident(Resident::Ardan) => Some(7),
            _ => None,
        }
    }
    pub(in crate::gate) fn apply_earth(f: &mut Fighter) {
        f.strength += 1;
        f.damage += 1;
        f.stamina += 2;
    }
    pub(in crate::gate) fn tick_earth(&mut self) -> bool {
        if self.condition.earth == 0 {
            return false;
        }
        self.condition.earth -= 1;
        if self.condition.earth > 0 {
            return false;
        }
        self.f.strength -= 1;
        self.f.damage -= 1;
        self.f.stamina -= 2;
        true
    }
}
impl Gate {
    pub(in crate::gate) fn invoke_earth(&mut self, i: usize) -> bool {
        let u = &self.units[i];
        let Some(pool) = u.earth_dice() else {
            return false;
        };
        if u.condition.invoked || u.blood == 0 || u.condition.earth > 0 {
            return false;
        }
        let roll = self.action_roll(i, pool, 4);
        let u = &mut self.units[i];
        u.blood -= 1;
        u.condition.invoked = true;
        u.condition.earth = roll.successes;
        if u.condition.earth > 0 {
            Unit::apply_earth(&mut u.f);
        }
        let name = u.name();
        let at = u.at;
        self.record_test(
            i,
            "Strength of the Earth",
            &roll,
            4,
            format!("Willpower {pool}"),
            "Spent 1 blood.",
        );
        self.trace(format!(
            "{name}   /   Strength of the Earth   −1 blood   /   Willpower {pool}   /   {}",
            dice::action(&roll, 4)
        ));
        if roll.successes > 0 {
            self.log(format!(
                "Strength of the Earth: +1 Strength and +2 Stamina for {}.",
                bench::plural(roll.successes.into(), "turn")
            ));
            self.opening_sound("disciplineCast_crystalWind", at, 0.28);
        }
        self.pass_enemy();
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use vtm_game::rpg::dark_ages::Damage;
    #[test]
    fn earth_expires_once_with_original_rolled_duration() {
        let mut u = Unit::new(1, 30, Kind::Resident(Resident::Ardan), [0.; 3], 0);
        u.f = Resident::Ardan.fighter();
        let base = u.f;
        u.condition.earth = 3;
        u.condition.invoked = true;
        Unit::apply_earth(&mut u.f);
        assert_eq!(
            (u.f.strength, u.f.stamina),
            (base.strength + 1, base.stamina + 2)
        );
        for n in [2, 1] {
            assert!(!u.tick_earth());
            assert_eq!(u.condition.earth, n);
        }
        assert!(u.tick_earth());
        assert!(!u.tick_earth());
        assert_eq!(
            (u.f.strength, u.f.stamina, u.f.damage),
            (base.strength, base.stamina, base.damage)
        );
    }

    #[test]
    fn erik_joins_wounded_party_with_full_pack_without_transferring_gear() {
        let mut c = Campaign::default();
        c.journey.story.joined = true;
        c.recruit_wilhem();
        c.journey.story.north.shem = Shem::Garinol;
        c.recruit_serena();
        c.journey.room = P(34);
        c.journey.vitae = Some(vitae::Vitae {
            instructed: true,
            ..vitae::Vitae::christof(true)
        });
        c.wounds = 3;
        c.bashing = 1;
        for &i in Item::ALL {
            if c.bag.count(i) == 0 {
                c.bag.add(i, 1);
            }
        }
        let saved = c.clone();
        c.recruit_erik();
        assert_eq!(saved.party, c.party);
        c.journey.story.tunnels.reported = true;
        c.journey.story.chantry.erik = true;
        assert!(!c.journey.story.chantry_valid(34));
        c.journey
            .story
            .floors
            .entry(34)
            .or_default()
            .defeated
            .push(34);
        assert!(c.journey.story.chantry_valid(34));
        c.recruit_erik();
        c.recruit_erik();
        assert_eq!(c.party.size(), 4);
        assert_eq!(c.bag, saved.bag);
        let mut e = c.sheet(c.party.index(Person::Erik).unwrap());
        assert_eq!(e.bag.count(Item::Hammer), 1);
        let hammer = Gate::equipped_fighter(&e, 0);
        assert_eq!(Attack::Strike.damage_type(hammer), Damage::Bashing);
        assert_eq!(hammer.damage, hammer.strength + 4);
        let v = e.journey.vitae.as_mut().unwrap();
        assert!(v.pay(1));
        v.feral = true;
        e.bag.sheathed = true;
        let f = Gate::equipped_fighter(&e, 0);
        assert_eq!(Attack::Strike.damage_type(f), Damage::Aggravated);
        assert_eq!(f.damage, f.strength + 1);
        let e = e.enter(P(35), 0);
        assert_eq!((e.wounds, e.bashing), (3, 1));
        assert_eq!(e.bag, saved.bag);
        assert!(
            !e.sheet(e.party.index(Person::Erik).unwrap())
                .vitae()
                .unwrap()
                .feral
        );
    }

    #[test]
    fn a_single_turn_of_earth_is_not_called_turns() {
        let mut told = None;
        for seed in 1..500 {
            let mut g = Gate::new(seed, Campaign::default(), None);
            g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
            let kind = Kind::Resident(Resident::Sorcerer);
            let mut u = Unit::new(2, 30, kind, [60., 0., 0.], 0);
            u.f = Resident::Sorcerer.fighter();
            (u.blood, u.engaged) = (3, true);
            g.units.push(u);
            (g.order, g.round, g.turn, g.phase) = (vec![0, 1], 1, 1, Phase::Enemy);
            assert!(g.invoke_earth(1));
            if g.units[1].condition.earth == 1 {
                told = Some(serde_json::to_string(&g.feed).unwrap());
                break;
            }
        }
        let told = told.unwrap();
        assert!(
            told.contains("1 turn") && !told.contains("1 turns"),
            "{told}"
        );
    }
}
