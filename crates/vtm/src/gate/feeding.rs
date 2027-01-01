//! DA20 pp. 341, 346. Feeding and a damaging bite are distinct uses of
//! the fangs. The existing opposed attack handles misses and parries.
use super::*;
use canvas::*;
use prague::{Room, Visit};

mod hunt;
pub(super) use hunt::{Citizen, Hunt};

// Celerity can give another turn before the first legal feeding round.
pub(super) const NEXT_ROUND: &str = "Next round, stay within 1 m and choose Feed.";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Source {
    Offer(usize),
    Hunt { site: usize, seen: bool },
    Opponent(usize),
}

impl Unit {
    pub(super) fn mortal_vessel(&self) -> bool {
        use Resident::*;
        matches!(
            self.kind,
            Kind::Knight
                | Kind::Resident(
                    TeutonSword
                        | TeutonHammer
                        | TeutonMace
                        | WatchBlade
                        | WatchBow
                        | WatchPole
                        | ShockAide
                        | Incinerator
                        | LeopoldGuard
                        | StakeAide
                        | StakeHunter
                        | HolyAide
                        | Allatius
                        | LeopoldAide
                )
        )
    }
    pub(super) fn available_blood(&self) -> u8 {
        if !self.alive() {
            return 0;
        }
        if self.f.vampire || self.f.ghoul {
            return self.blood;
        }
        if self.mortal_vessel() {
            // The party stops at two points total, before mortal collapse
            // checks. A wounded vessel has one fewer point per health level.
            let lost = self.f.wounds / self.f.boxes(1);
            return 10u8
                .saturating_sub(lost)
                .min(2)
                .saturating_sub(self.condition.drained);
        }
        0
    }

    pub(super) fn kiss_control(&self) -> u8 {
        // Enemy sheets do not contain Virtues. These are local ratings,
        // independent of the attacker's level and of the combat dice.
        match self.kind {
            Kind::Ahzra
            | Kind::Resident(
                Resident::Vukodlak | Resident::Zulo | Resident::Etrius | Resident::Lucretia,
            ) => 4,
            Kind::Resident(
                Resident::Adept
                | Resident::Mercurio
                | Resident::TzimElder
                | Resident::Ardan
                | Resident::Vaclav,
            ) => 3,
            _ => 2,
        }
    }
}

impl Gate {
    pub(super) fn bite_ready(&self, to: usize) -> bool {
        if self.phase != Phase::Player
            || !self.action_free()
            || !self.hero().f.vampire
            || to < self.team()
            || !self.units.get(to).is_some_and(|u| u.engaged && u.alive())
        {
            return false;
        }
        let free = self.rules.grip.is_none_or(|g| g.foe == to);
        (self.bite_won(to) || free && self.communes(HERO))
            && self.range(to) <= Attack::Bite.range(self.hero().f.weapon) * METRE
    }
    /// A hold, a clinch or a tackle has earned the bite.
    pub(super) fn bite_won(&self, to: usize) -> bool {
        let c = &self.hero().condition;
        let own = c.bite_foe == Some(to)
            && c.bite != 0
            && (c.bite == self.round
                || c.bite < self.round
                    && self
                        .rules
                        .grip
                        .is_some_and(|g| g.foe == to && g.holder == HERO));
        own || self.shares(HERO, to)
    }

    pub(super) fn bite_reason(&self) -> Option<&'static str> {
        let dice = Some("No bite dice or action available.");
        if let Some(to) = self.prey() {
            return dice.filter(|_| !self.possible(Attack::Bite, to));
        }
        let Some(to) = self.hero().condition.bite_foe else {
            let held = (self.team()..self.units.len()).any(|i| self.shares(HERO, i));
            return Some(if self.rules.grip.is_none() && self.communes(HERO) {
                "Step within 1 m of your target to bite."
            } else if held {
                "Come within 1 m of the foe your ally holds."
            } else {
                "First hold, clinch or tackle your target."
            });
        };
        if self.hero().condition.bite > self.round {
            return Some(NEXT_ROUND);
        }
        if !self.bite_ready(to) {
            return Some("No hold or target within reach.");
        }
        if !self.possible(Attack::Bite, to) {
            return Some("No bite dice or action available.");
        }
        None
    }

    pub(super) fn drink_limit(&self, src: Source) -> u8 {
        let Some(v) = self.campaign.vitae() else {
            return 0;
        };
        let supply = match src {
            Source::Offer(i) if self.phase == Phase::Explore && self.action_free() => {
                match self.sites.get(i).filter(|s| !s.used).map(|s| s.kind) {
                    Some(SiteKind::Prague(Visit::Sire))
                        if self.campaign.journey.room == Room::Refuge && !v.accepted =>
                    {
                        1
                    }
                    Some(SiteKind::Prague(Visit::Vessel))
                        if self.campaign.journey.room == Room::Place(15)
                            && !self.campaign.journey.story.fed
                            && self.campaign.party.lead == Person::Christof =>
                    {
                        2
                    }
                    _ => 0,
                }
            }
            Source::Hunt { site, .. }
                if self.phase == Phase::Explore
                    && self.action_free()
                    && self.hunt_available(site) =>
            {
                3
            }
            Source::Opponent(i) if self.bite_ready(i) => self.units[i].available_blood(),
            _ => 0,
        };
        supply.min(3).min(v.limits().0.saturating_sub(v.pool))
    }

    pub(super) fn offer_drink(&mut self, h: &Handle, i: usize) {
        if let Some(reason) = self.blood_reason(vitae::Power::Feed) {
            self.note = reason.into();
            return;
        }
        let src = if self.hunt_available(i) {
            self.hunt_source(h, i)
        } else {
            Source::Offer(i)
        };
        if self.drink_limit(src) > 0 && self.offer_near(h, i) {
            self.panel = Panel::Feeding(src);
        } else {
            self.note = "Move closer to feed.".into();
        }
    }
    fn offer_near(&self, h: &Handle, i: usize) -> bool {
        self.sites.get(i).is_some_and(|s| {
            !s.used
                && distance(self.hero().at, s.at) <= world::USE
                && self.map.sight(h, self.hero().at, s.at)
        })
    }

    pub(super) fn choose_bite(&mut self, h: &Handle, take: Option<u8>) {
        let Panel::Feeding(src) = self.panel else {
            return;
        };
        if take.is_some_and(|n| n == 0 || n > self.drink_limit(src)) {
            self.note = "Not enough blood for that.".into();
            return;
        }
        if let Some(why) = self.blood_reason(vitae::Power::Feed) {
            self.note = why.into();
            return;
        }
        match src {
            Source::Hunt { site, seen } => {
                if let Some(n) = take {
                    self.hunt(h, site, seen, n);
                }
            }
            Source::Offer(i) => {
                let Some(n) = take else {
                    return;
                };
                if !self.offer_near(h, i) {
                    self.panel = Panel::World;
                    self.message("Feeding interrupted / Out of reach.");
                    return;
                }
                let sire = self.sites[i].kind == SiteKind::Prague(Visit::Sire);
                let Some(v) = self.campaign.journey.vitae.as_mut() else {
                    return;
                };
                let mut supply = if sire { 1 } else { 10 };
                let gain = v.receive(&mut supply, n);
                if gain == 0 {
                    return;
                }
                if sire {
                    v.accepted = true;
                } else {
                    self.campaign.journey.story.fed = true;
                }
                self.panel = Panel::World;
                self.sites[i].used = true;
                let who = if sire { "Ecaterina" } else { "Passerby spared" };
                self.message(format!("{who}   /   +{gain} blood"));
                self.save(false);
                if !sire {
                    self.passer_bitten(h);
                }
            }
            Source::Opponent(to) => {
                self.panel = Panel::World;
                let kind = take.map_or(Attack::Bite, Attack::Feed);
                if !self.possible(kind, to) || !self.can_hit(h, HERO, to, kind) {
                    self.message("Feeding interrupted / Contact lost.");
                    return;
                }
                self.target = Some(to);
                self.attack(h, kind);
            }
        }
    }

    /// Blood passes into one party member. Mortals have no pool of their
    /// own, so what they lose is counted on them. A killing blow can still
    /// drink from a body that has one.
    pub(super) fn drink(&mut self, who: usize, from: usize, n: u8) -> u8 {
        let u = &self.units[from];
        let pool = u.blood > 0 || u.f.vampire || u.f.ghoul;
        let mut available = if pool { u.blood } else { u.available_blood() };
        let Some(v) = self.vitae_mut(who) else {
            return 0;
        };
        let gain = v.receive(&mut available, n);
        let u = &mut self.units[from];
        if pool {
            u.blood = available;
        } else {
            u.condition.drained += gain;
        }
        gain
    }

    /// How much was drunk, and nothing when the bite did not hold.
    pub(super) fn finish_drink(
        &mut self,
        h: &Handle,
        who: usize,
        to: usize,
        n: u8,
        connected: bool,
    ) -> Option<u8> {
        // A mark on another foe stays when he drinks from an ally's catch.
        let shared = self.shares(who, to);
        let c = &mut self.units[who].condition;
        let shared = shared && c.bite_foe != Some(to);
        let kept = shared || c.bite_foe.take() == Some(to);
        let rules = self.rules_mut(who);
        if rules.grip.is_some_and(|g| g.foe == to && g.holder == HERO) {
            rules.grip = None;
        }
        if !connected {
            return None;
        }
        if !kept
            || !self.units[who].alive()
            || !self.units[to].alive()
            || !self.can_hit(h, who, to, Attack::Feed(n))
        {
            self.message("Feeding interrupted / No blood taken.");
            return (!self.units[to].alive()).then_some(0);
        }
        if self.units[to].f.vampire {
            let control = self.units[to].kiss_control();
            let roll = self.action_roll(to, control, 8);
            let resisted = roll.successes > 0;
            self.record_test(
                to,
                "Resist the Kiss",
                &roll,
                8,
                format!("Self-Control {control}"),
                if resisted {
                    "Broke free"
                } else {
                    "Failed to resist"
                },
            );
            if resisted {
                self.message(format!(
                    "{} resisted / No blood taken.",
                    self.units[to].name()
                ));
                return None;
            }
        }
        let starved = self.famished(who);
        let gain = self.drink(who, to, n);
        if gain == 0 {
            self.message("No blood available.");
            return Some(0);
        }
        self.pink_drank(who);
        self.slake(who, starved, to);
        let Some(v) = self.vitae_mut(who) else {
            return Some(gain);
        };
        let (left, capacity) = (v.pool, v.limits().0);
        let donor = self.units[to].name();
        let end = if shared { "stays held" } else { "released" };
        self.message(format!(
            "{donor} {end}   /   +{gain} blood   /   {left} of {capacity}"
        ));
        Some(gain)
    }

    pub(super) fn feeding_panel(&self, c: &mut Canvas, src: Source) {
        let Some(v) = self.campaign.vitae() else {
            return;
        };
        let limit = self.drink_limit(src);
        let (name, reason) = match src {
            Source::Offer(i) if self.sites[i].kind == SiteKind::Prague(Visit::Sire) => {
                ("Ecaterina", "One offered draught")
            }
            Source::Offer(_) => ("Passerby", "Stop at two to spare the vessel"),
            Source::Hunt { site, seen } => (self.sites[site].name, Hunt::warning(seen)),
            Source::Opponent(i) => {
                let u = &self.units[i];
                (
                    u.name(),
                    if u.available_blood() == 0 {
                        "No blood to take"
                    } else if limit == 0 {
                        "Blood pool full"
                    } else if u.f.vampire {
                        "Self-Control at 8 can break the Kiss"
                    } else if u.mortal_vessel() {
                        "Stop at two to spare the vessel"
                    } else if self.borrows(i) {
                        "One action. Your ally keeps the hold."
                    } else {
                        "One action, then release"
                    },
                )
            }
        };
        let combat = matches!(src, Source::Opponent(_));
        let dock = [300, 581, 680, 126];
        c.zone(dock, Action::Block);
        c.panel(dock);
        c.txt(320, 609, &format!("Feed   /   {name}"), AMBER, TITLE);
        if matches!(src, Source::Hunt { .. }) && limit >= 3 {
            c.txt(
                320,
                633,
                &format!("{reason} {}", self.overfeeding_risk()),
                AMBER,
                BODY,
            );
        } else {
            c.txt(320, 633, reason, SILVER, BODY);
        }
        c.txt(
            707,
            609,
            &format!("Blood   {} / {}", v.pool, v.limits().0),
            IVORY,
            BODY,
        );
        c.button([925, 592, 38, 27], "X", Action::Close, false);
        for n in 1..=limit {
            let r = [318 + i32::from(n - 1) * 126, 649, 120, 40];
            c.button(r, &format!("Drink +{n}"), Action::Drink(n), false);
            let mut lines = vec![
                format!("Blood   {} → {} / {}", v.pool, v.pool + n, v.limits().0),
                if matches!(src, Source::Hunt { .. }) && n > 2 {
                    self.overfeeding_risk().into()
                } else {
                    "No bite damage".into()
                },
            ];
            if let Source::Opponent(i) = src {
                let u = &self.units[i];
                lines.push(format!(
                    "{} blood available   /   Costs one action",
                    u.available_blood()
                ));
                if u.f.vampire {
                    lines.push(format!(
                        "Resists with {} Self-Control dice at 8",
                        u.kiss_control()
                    ));
                }
            }
            c.tooltip(r, format!("Drink {n}"), lines);
        }
        if combat {
            let r = [700, 649, 142, 40];
            c.button(r, "Bite to wound", Action::WoundBite, false);
            c.tooltip(
                r,
                "Bite to wound",
                vec!["Strength + 1 aggravated".into(), "No blood taken".into()],
            );
        }
        c.button([849, 649, 112, 40], "Cancel", Action::Close, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tactics::Grip;
    use vitae::{Power, Vitae};
    fn held(seed: u64, role: Resident) -> (Gate, Handle) {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = Campaign::default();
        let mut v = Vitae::christof(true);
        v.instructed = true;
        c.journey.vitae = Some(v);
        let mut g = Gate::new(seed, c, None);
        let mut hero = Unit::new(1, 1, Kind::Christof, [0.; 3], 0);
        hero.f = KNIGHT;
        hero.f.brawl = 3;
        v.apply(&mut hero.f);
        hero.engaged = true;
        hero.score = 12;
        hero.condition.bite = 2;
        hero.condition.bite_foe = Some(1);
        let mut u = Unit::new(2, 2, Kind::Resident(role), [40., 0., 0.], 0);
        u.assign(Role::Resident(role), &g.campaign);
        u.score = 7;
        u.engaged = true;
        g.units = vec![hero, u];
        g.phase = Phase::Player;
        g.round = 2;
        g.order = vec![0, 1];
        g.target = Some(1);
        g.rules.grip = Some(Grip {
            foe: 1,
            holder: HERO,
            clinch: true,
        });
        (g, h)
    }
    #[test]
    fn one_blood_mends_one_level_and_never_aggravated() {
        for double in [false, true] {
            let (mut g, h) = held(7, Resident::Adept);
            g.rules.grip = None;
            g.campaign.double_health = double;
            let f = &mut g.units[HERO].f;
            f.double_health = double;
            f.wounds = f.boxes(2);
            f.aggravated = f.boxes(1);
            let before = g.campaign.vitae().unwrap().pool;
            g.act(&h, Action::Blood(Power::Mend));
            let new = g.hero().f;
            assert_eq!(new.wounds, new.boxes(1));
            assert_eq!(new.aggravated, new.wounds);
            g.campaign.journey.vitae.as_mut().unwrap().next_turn();
            assert!(g.blood_reason(Power::Mend).is_some());
            g.act(&h, Action::Blood(Power::Mend));
            assert_eq!(g.campaign.vitae().unwrap().pool, before - 1);
        }
    }

    fn choose(g: &mut Gate, h: &Handle, n: u8) {
        g.act(h, Action::Blood(Power::Feed));
        assert_eq!(g.panel, Panel::Feeding(Source::Opponent(1)), "{}", g.note);
        g.act(h, Action::Drink(n));
        assert_eq!(g.phase, Phase::Resolve, "{}", g.note);
        assert_eq!(g.pending.as_ref().unwrap().kind, Attack::Feed(n));
    }
    #[test]
    fn feeding_rolls_a_bite_then_resistance_without_damage_or_extra_attacks() {
        let mut seen = [false; 3];
        for seed in 1..=512 {
            let (mut g, h) = held(seed, Resident::Adept);
            g.units[1].blood = 4;
            assert_eq!(g.drink_limit(Source::Opponent(1)), 3);
            let stock = g.units[1].blood;
            choose(&mut g, &h, 3);
            g.advance(&h, 1000);
            let gain = g.campaign.vitae().unwrap().pool - 5;
            assert_eq!(g.units[1].blood + gain, stock);
            assert!(g.hero().acted && g.rules.grip.is_none());
            assert_eq!(g.units[1].f.wounds, 0);
            assert!(g.hero().condition.bite_foe.is_none());
            let resisted = g.history.iter().any(|s| s.contains("resisted"));
            let state = if gain == 3 {
                0
            } else if resisted {
                1
            } else {
                2
            };
            seen[state] = true;
            if seen.iter().all(|&b| b) {
                break;
            }
        }
        assert_eq!(seen, [true; 3]);
    }
    #[test]
    fn every_drink_is_one_bite_for_worn_gear() {
        use inventory::{District, Piece};
        use wonders::{Cue, Gift, Rule};
        // Only armour from before the lists of triggers can answer a bite.
        let old = |k| Piece {
            edition: 0,
            ..Piece::roll(Item::Mail, District::Vienna, k)
        };
        let mail = (1..1_000_000)
            .map(old)
            .find(|p| {
                p.inscription()
                    == Some(Rule {
                        cue: Cue::Fang,
                        gift: Gift::Rush,
                    })
            })
            .unwrap();
        let mut seen = [false; 3];
        for seed in 1..=512 {
            let (mut g, h) = held(seed, Resident::Adept);
            let bag = &mut g.campaign.bag;
            bag.add(Item::Mail, 1);
            bag.pieces.0.push(mail);
            assert!(bag.equip(Item::Mail));
            choose(&mut g, &h, 1);
            g.advance(&h, 1000);
            let state = if g.campaign.vitae().unwrap().pool > 5 {
                0
            } else if g.history.iter().any(|s| s.contains("resisted")) {
                1
            } else {
                2
            };
            // The fangs are in even if the foe breaks free before it bleeds.
            let bonus = if state == 2 { 0 } else { 4 };
            assert_eq!(g.hero().condition.next_stride, bonus, "{:?}", g.history);
            // One drink ends the hold, so there is no second one from it.
            assert!(!g.bite_ready(1) && g.rules.grip.is_none());
            seen[state] = true;
            if seen.iter().all(|&b| b) {
                break;
            }
        }
        assert_eq!(seen, [true; 3]);
    }
    #[test]
    fn feeding_caps_each_source_and_honors_a_cancel_or_broken_hold() {
        let (mut g, h) = held(88, Resident::Adept);
        let src = Source::Opponent(1);
        g.campaign.journey.vitae.as_mut().unwrap().pool = 13;
        assert_eq!(g.drink_limit(src), 1);
        g.act(&h, Action::Blood(Power::Feed));
        g.act(&h, Action::Drink(2));
        assert_eq!(g.panel, Panel::Feeding(src));
        g.act(&h, Action::Close);
        assert_eq!(g.panel, Panel::World);
        assert!(g.action_free());
        assert_eq!(g.rng, 88);
        g.campaign.journey.vitae.as_mut().unwrap().pool = 14;
        assert_eq!(g.drink_limit(src), 0);
        g.campaign.journey.vitae.as_mut().unwrap().pool = 1;
        g.units[1].blood = 1;
        assert_eq!(g.drink_limit(src), 1);
        choose(&mut g, &h, 1);
        g.units[1].at = [400., 0., 0.];
        g.advance(&h, 1000);
        assert_eq!(g.campaign.vitae().unwrap().pool, 1);
        assert_eq!(g.units[1].blood, 1);
    }
    #[test]
    fn feeding_restrains_mortals_and_never_uses_a_skeleton() {
        let (mut g, h) = held(20, Resident::WatchBlade);
        assert_eq!(g.drink_limit(Source::Opponent(1)), 2);
        assert_eq!(g.finish_drink(&h, HERO, 1, 2, true), Some(2));
        assert_eq!(g.campaign.vitae().unwrap().pool, 7);
        let saved = serde_json::to_string(&g.units[1].condition).unwrap();
        g.units[1].condition = serde_json::from_str(&saved).unwrap();
        assert_eq!(g.units[1].available_blood(), 0);
        for body in [
            Resident::Corpse,
            Resident::BoneBow,
            Resident::BoneGreat,
            Resident::Wraith,
        ] {
            let (g, _) = held(41, body);
            assert_eq!(g.drink_limit(Source::Opponent(1)), 0);
        }
    }
    #[test]
    fn a_hungry_vampire_learns_both_steps_and_a_mortal_never_sees_them() {
        let (mut g, _) = held(31, Resident::Adept);
        g.campaign.journey.vitae.as_mut().unwrap().pool = 2;
        g.units[1].blood = 4;
        g.units[0].condition.bite_foe = None;
        g.rules.grip = None;
        g.panel = Panel::World;
        g.settings.taste.hints = true;
        let pass = |g: &mut Gate| {
            for _ in 0..20 {
                g.hint_line(100, false);
            }
            g.hint_now()
        };
        assert_eq!(pass(&mut g), Some("grapple"));
        g.units[0].condition.bite_foe = Some(1);
        for _ in 0..205 {
            g.hint_line(100, false);
        }
        assert_eq!(pass(&mut g), Some("feed"));
        g.panel = Panel::Feeding(Source::Opponent(1));
        g.hint_line(100, false);
        assert!(g.hint_learned("grapple") && g.hint_learned("feed"));
        g.show_hints_again();
        g.units[0].f.vampire = false;
        g.campaign.journey.vitae = None;
        g.panel = Panel::World;
        assert!(!matches!(pass(&mut g), Some("grapple" | "feed")));
    }

    #[test]
    fn the_menu_warns_before_spending_a_turn_on_a_bite_that_cannot_give_blood() {
        use crate::gate::ui::world::Target;
        for (role, info) in [
            (Resident::BoneBow, "No blood to take"),
            (Resident::WatchBlade, "Blood pool full"),
        ] {
            let (mut g, h) = held(33, role);
            if role == Resident::WatchBlade {
                let v = g.campaign.journey.vitae.as_mut().unwrap();
                v.pool = v.limits().0;
            }
            let feed = |g: &mut Gate| {
                g.menu_for(&h, Target::Foe(1))
                    .lines
                    .into_iter()
                    .find(|l| l.text == "Feed")
                    .unwrap()
            };
            let ready = feed(&mut g);
            assert!(ready.does.is_some() && ready.off.is_none());
            assert_eq!(ready.note, format!("Bite only · {info}"));
            assert_eq!(g.drink_limit(Source::Opponent(1)), 0);
            g.units[HERO].condition.bite_foe = None;
            g.rules.grip = None;
            let before = feed(&mut g);
            assert!(before.does.is_none());
            assert_eq!(before.off.unwrap(), format!("{info}. Hold first to bite."));
        }
    }

    #[test]
    fn foe_menu_teaches_the_grapple_and_only_offers_the_earned_bite() {
        use crate::gate::ui::world::Target;
        let (mut g, h) = held(33, Resident::Adept);
        g.units[1].blood = 4;
        let mut other = Unit::new(3, 3, Kind::Resident(Resident::Adept), [40., 10., 0.], 0);
        other.assign(Role::Resident(Resident::Adept), &g.campaign);
        other.engaged = true;
        g.units.push(other);
        let feed = |g: &mut Gate, i| {
            g.menu_for(&h, Target::Foe(i))
                .lines
                .into_iter()
                .find(|l| l.text == "Feed")
                .expect("visible even when disabled")
        };
        let ready = feed(&mut g, 1);
        assert!(ready.off.is_none() && ready.does.is_some());
        assert_eq!(ready.note, "Up to 3 blood");
        let other = feed(&mut g, 2);
        assert!(other.does.is_none());
        assert!(other.off.unwrap().contains("Hold"));
        g.units[0].condition.bite = g.round + 1;
        let after = feed(&mut g, 1);
        assert!(after.does.is_none() && after.off.as_deref() == Some(NEXT_ROUND));
        assert_eq!(g.bite_reason(), Some(NEXT_ROUND));
        assert_eq!(g.blood_tip(vitae::Power::Feed), [NEXT_ROUND]);
        g.rules.grip = None;
        g.round += 2;
        assert!(feed(&mut g, 1).does.is_none());
        g.campaign.journey.vitae = None;
        assert!(
            !g.menu_for(&h, Target::Foe(1))
                .lines
                .iter()
                .any(|l| l.text == "Feed")
        );
    }

    #[test]
    fn feeding_requires_success_on_a_prior_turn_and_a_damaging_bite_is_separate() {
        let (mut g, h) = held(33, Resident::Adept);
        g.units[0].condition.bite_foe = None;
        g.units[0].condition.bite = 0;
        g.rules.grip = None;
        assert!(!g.usable(Action::Blood(Power::Feed)));
        g.units[1].acted = true;
        g.units[1].condition.prone = true;
        g.attack(&h, Attack::Hold);
        g.advance(&h, 1000);
        assert_eq!(g.hero().condition.bite_foe, Some(1));
        assert!(!g.bite_ready(1));
        g.advance(&h, 1000);
        assert_eq!(g.phase, Phase::Player);
        g.end_turn();
        assert_eq!(
            g.round, 3,
            "{:?} turn {} timer {} {:?}",
            g.phase, g.turn, g.timer, g.history
        );
        if g.phase == Phase::Enemy {
            g.pass_enemy();
            g.advance(&h, 1);
        }
        assert!(g.bite_ready(1));
        let old = g.units[1].blood;
        g.act(&h, Action::Blood(Power::Feed));
        // A sword would come with a cry in such a round. The mouth has something else to do.
        while !(g.round + g.units[0].key as u32).is_multiple_of(3) {
            g.round += 1;
        }
        g.sound.voices = Default::default();
        g.act(&h, Action::WoundBite);
        assert_eq!(g.pending.as_ref().unwrap().kind, Attack::Bite);
        assert_eq!(g.sound.voices.waits(), None);
        g.advance(&h, 1000);
        assert_eq!(g.units[1].blood, old);
        assert_eq!(g.campaign.vitae().unwrap().pool, 5);
    }

    #[test]
    fn a_dark_hunter_has_no_blood_to_take() {
        let (g, _) = held(41, Resident::DarkHunter);
        assert_eq!(g.units[1].available_blood(), 0);
        assert_eq!(g.drink_limit(Source::Opponent(1)), 0);
    }
}
