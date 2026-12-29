//! Gem triggers run after all damage in a tied action, never on a preview,
//! burn tick or their own effects. Limits belong to the wearer, not the
//! socket, so changing weapons cannot reset them.
use super::*;
use inventory::gems::Echo;
use tactics::Start;

impl Echo {
    pub(in crate::gate) fn budget(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Bind | Self::Crack | Self::Hobble | Self::Shock | Self::Pin | Self::Dread => 1,
            Self::Drain | Self::Mend | Self::Kin => 2,
            Self::Answer | Self::Rescue | Self::Cadence | Self::Rally => 4,
            Self::Wind | Self::Flow => 8,
            Self::Mark => 16,
        }
    }
    pub(in crate::gate) fn limit(self) -> &'static str {
        match self.budget() {
            1 => "Disruption",
            2 => "Recovery",
            4 => "Resolve",
            8 => "Movement",
            16 => "Mark",
            _ => "",
        }
    }
    fn matches(self, e: &Effect, defense: bool, kill: bool) -> bool {
        let s = &e.s;
        let k = if s.counter { Attack::Riposte } else { e.kind };
        let wound = s.connected && s.lost > 0;
        let zone = k.aimed().map(|(_, z, _)| z);
        if defense {
            return matches!(self, Self::Bind | Self::Flow | Self::Rally)
                && s.attack.successes > 0
                && s.defense.successes >= s.attack.successes;
        }
        match self {
            Self::Drain => wound && !k.ranged(),
            Self::Mark => wound && zone == Some(Location::Heart),
            Self::Crack => k == Attack::Disarm && s.disarmed > 0,
            Self::Answer => wound && k == Attack::Riposte,
            Self::Cadence | Self::Wind => wound && e.follow && !s.counter,
            Self::Mend | Self::Kin => kill,
            Self::Hobble => wound && zone == Some(Location::Leg),
            Self::Shock => wound && k == Attack::Great,
            Self::Rescue => {
                s.connected && matches!(k, Attack::Clinch | Attack::Hold | Attack::Tackle)
            }
            Self::Pin => wound && k.fire().is_some(),
            Self::Dread => s.connected && matches!(k, Attack::Bite | Attack::Feed(_)),
            _ => false,
        }
    }
}
pub(super) struct Trigger {
    wearer: usize,
    target: usize,
    stone: Item,
    echo: Echo,
}
impl Condition {
    // Movement effects are spent on an actual opportunity to move.
    pub(in crate::gate) fn travel_budget(&mut self, metres: f32, pinned: bool) -> f32 {
        if pinned || self.prone || metres <= 0. {
            return 0.;
        }
        let speed = if std::mem::take(&mut self.hobbled) {
            0.5
        } else {
            1.
        };
        (metres + f32::from(std::mem::take(&mut self.next_stride))) * speed * METRE
    }

    /// The allowance for a new turn, and what it used up.
    pub(super) fn set_out(&mut self, metres: f32, pinned: bool) -> (f32, Start) {
        let (stride, hobbled) = (self.next_stride, self.hobbled);
        let allowance = self.travel_budget(metres, pinned);
        let start = Start {
            moved: self.moved,
            stride: stride - self.next_stride,
            hobbled: hobbled && !self.hobbled,
        };
        (allowance, start)
    }

    /// A delayed turn begins again later. Give back what it used up, unless
    /// it has already been walked on.
    pub(super) fn step_back(&mut self, start: Start) {
        if self.moved <= start.moved {
            self.next_stride = self.next_stride.max(start.stride);
            self.hobbled |= start.hobbled;
        }
    }
}

impl Gate {
    pub(super) fn find_triggers(&self, e: &Effect, out: &mut Vec<Trigger>) {
        let (source, victim) = if e.s.counter {
            (e.to, e.who)
        } else {
            (e.who, e.to)
        };
        let kill = self.units[victim].ended(&e.s, self.round);
        for (wearer, target, defense) in [(source, victim, false), (e.to, e.who, true)] {
            if wearer >= self.team() || target < self.team() {
                continue;
            }
            let bag = self.kit_bag(wearer);
            let u = &self.units[wearer];
            for &p in bag
                .pieces
                .0
                .iter()
                .filter(|p| p.active(bag, u.wild().in_form()))
            {
                for stone in p.stones.into_iter().flatten() {
                    let Some(cut) = stone.cut() else { continue };
                    let echo = cut.echo;
                    if echo != Echo::None
                        && u.condition.echoes & echo.budget() == 0
                        && echo.matches(e, defense, kill)
                    {
                        out.push(Trigger {
                            wearer,
                            target,
                            stone,
                            echo,
                        });
                    }
                }
            }
        }
    }
    pub(in crate::gate) fn mend_one(&mut self, i: usize) -> Option<String> {
        let u = &mut self.units[i];
        let n = (u.f.wounds.saturating_sub(u.f.aggravated)).min(u.f.boxes(1));
        if n == 0 || !u.alive() {
            return None;
        }
        u.f.heal(n);
        u.condition.mend(n);
        Some(format!("{} heals {n} HP", u.name()))
    }
    pub(in crate::gate) fn echo_effect(
        &mut self,
        i: usize,
        target: usize,
        echo: Echo,
    ) -> Option<String> {
        match echo {
            Echo::None => None,
            Echo::Mark | Echo::Crack => {
                let dice = if echo == Echo::Mark { 2 } else { 1 };
                let u = &mut self.units[target];
                if !u.alive() || u.condition.powers.opening >= dice {
                    return None;
                }
                u.condition.powers.opening = dice;
                Some(format!("Next attack against {}   /   +{dice}d", u.name()))
            }
            Echo::Hobble => {
                let u = &mut self.units[target];
                if !u.alive() || u.condition.hobbled {
                    return None;
                }
                u.condition.hobbled = true;
                Some(format!("{} moves at half speed next turn", u.name()))
            }
            Echo::Shock => {
                let u = &mut self.units[target];
                if !u.alive() || u.condition.still_unbalanced(self.round) {
                    return None;
                }
                u.condition.unbalance(self.round);
                Some(format!(
                    "{} off balance   /   +1 attack and defense difficulty next round",
                    u.name()
                ))
            }
            Echo::Bind | Echo::Pin | Echo::Dread => {
                let u = &mut self.units[target];
                if !u.alive() || u.condition.stumble {
                    return None;
                }
                u.condition.stumble = true;
                Some(format!("{} loses one die on the next attack", u.name()))
            }
            Echo::Drain => (self.drink(i, target, 1) > 0)
                .then(|| format!("{} drains 1 blood", self.units[i].name())),
            Echo::Answer | Echo::Rescue | Echo::Cadence | Echo::Rally => {
                let k = if echo == Echo::Rally {
                    (0..self.team())
                        .filter(|&j| self.units[j].alive())
                        .min_by_key(|&j| self.resolve_left(j))?
                } else {
                    i
                };
                let wp = self.resolve_mut(k);
                if *wp >= 6 {
                    return None;
                }
                *wp += 1;
                Some(format!("{} regains 1 Willpower", self.units[k].name()))
            }
            Echo::Flow | Echo::Wind => {
                let n = if echo == Echo::Flow { 3 } else { 4 };
                self.gift_stride(i, n)
                    .then(|| format!("{} gains {n} m on the next move", self.units[i].name()))
            }
            Echo::Mend => self.mend_one(i),
            Echo::Kin => {
                let k = (0..self.team())
                    .filter(|&j| j != i && self.units[j].alive())
                    .max_by_key(|&j| {
                        let f = self.units[j].f;
                        f.wounds.saturating_sub(f.aggravated)
                    })?;
                self.mend_one(k)
            }
        }
    }
    pub(super) fn trigger_stones(&mut self, events: Vec<Trigger>) {
        for Trigger {
            wearer,
            target,
            stone,
            echo,
        } in events
        {
            let u = &self.units[wearer];
            if !u.alive() || u.condition.echoes & echo.budget() != 0 {
                continue;
            }
            if let Some(message) = self.echo_effect(wearer, target, echo) {
                self.units[wearer].condition.echoes |= echo.budget();
                self.log(format!("{}  /  {message}", stone.name()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory::Piece;
    fn scene(stone: Item) -> Gate {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.campaign.bag.add(Item::Mail, 1);
        g.campaign
            .bag
            .pieces
            .0
            .push(Piece::example(Item::Mail, 77, stone));
        g.campaign.bag.equip(Item::Mail);
        g.campaign.journey.vitae = Some(vitae::Vitae::christof(false));
        g.campaign.journey.vitae.as_mut().unwrap().pool = 5;
        g.campaign.willpower = 4;
        for (i, k) in [Kind::Christof, Kind::Leader, Kind::Szlachta]
            .into_iter()
            .enumerate()
        {
            let mut u = Unit::new((i + 1) as i32, i, k, [40. * i as f32, 0., 0.], 0);
            u.engaged = true;
            u.blood = 3;
            u.f.wounds = 3;
            g.units.push(u);
        }
        g
    }
    fn blow(echo: Echo) -> Effect {
        let defense = matches!(echo, Echo::Flow | Echo::Bind | Echo::Rally);
        let kind = match echo {
            Echo::Mark => Attack::called(Delivery::Melee, Location::Heart, false),
            Echo::Hobble => Attack::called(Delivery::Melee, Location::Leg, false),
            Echo::Crack => Attack::Disarm,
            Echo::Pin => Attack::called(
                Delivery::Bullet(Fire {
                    gun: Gun::Pistol,
                    mode: FireMode::Single,
                    off: false,
                }),
                Location::Body,
                false,
            ),
            Echo::Answer => Attack::Riposte,
            Echo::Shock => Attack::Great,
            Echo::Dread => Attack::Bite,
            Echo::Rescue => Attack::Clinch,
            _ => Attack::Strike,
        };
        let mut s = Strike {
            connected: !defense,
            disarmed: u8::from(echo == Echo::Crack),
            lost: if defense {
                0
            } else if matches!(echo, Echo::Mend | Echo::Kin) {
                7
            } else {
                1
            },
            ..Default::default()
        };
        s.attack.successes = 1;
        s.defense.successes = u8::from(defense);
        Effect {
            reeled: false,
            who: usize::from(defense),
            to: usize::from(!defense),
            kind,
            s,
            follow: true,
        }
    }
    #[test]
    fn every_grapple_wakes_the_war_drum() {
        for (kind, lost) in [(Attack::Clinch, 1), (Attack::Hold, 0), (Attack::Tackle, 1)] {
            let mut g = scene(Item::WarDrum);
            let mut e = blow(Echo::Rescue);
            e.kind = kind;
            e.s.lost = lost;
            e.s.connected = false;
            let mut calls = Vec::new();
            g.find_triggers(&e, &mut calls);
            assert!(calls.is_empty(), "{kind:?} missed");
            e.s.connected = true;
            g.find_triggers(&e, &mut calls);
            g.trigger_stones(calls);
            assert_eq!(g.campaign.willpower, 5, "{kind:?}");
        }
    }

    #[test]
    fn a_movement_gem_answers_only_when_it_adds_metres() {
        for (stone, echo, waiting, then) in [
            (Item::Gale, Echo::Flow, 4, 4),
            (Item::Gale, Echo::Flow, 3, 3),
            (Item::Gale, Echo::Flow, 2, 3),
            (Item::Flurry, Echo::Wind, 4, 4),
            (Item::Flurry, Echo::Wind, 3, 4),
        ] {
            let mut g = scene(stone);
            g.units[HERO].condition.next_stride = waiting;
            let mut calls = Vec::new();
            g.find_triggers(&blow(echo), &mut calls);
            assert_eq!(calls.len(), 1);
            g.trigger_stones(calls);
            let c = &g.hero().condition;
            assert_eq!(c.next_stride, then, "{stone:?} with {waiting} m waiting");
            assert_eq!(c.echoes != 0, then > waiting, "{stone:?} keeps its charge");
        }
    }

    #[test]
    fn a_bite_that_drinks_also_wakes_the_night_court() {
        for (kind, lost) in [(Attack::Bite, 1), (Attack::Feed(1), 0)] {
            let mut g = scene(Item::NightCourt);
            let mut e = blow(Echo::Dread);
            e.kind = kind;
            e.s.lost = lost;
            e.s.connected = false;
            let mut calls = Vec::new();
            g.find_triggers(&e, &mut calls);
            assert!(calls.is_empty(), "{kind:?} missed");
            e.s.connected = true;
            g.find_triggers(&e, &mut calls);
            g.trigger_stones(calls);
            assert!(g.units[1].condition.stumble, "{kind:?}");
        }
    }

    #[test]
    fn a_kill_gem_waits_until_the_foe_really_falls() {
        use vtm_game::rpg::dark_ages::Damage;
        let mut g = scene(Item::Sacrament);
        let f = &mut g.units[1].f;
        f.vampire = true;
        f.wounds = f.health() - 1;
        f.bashing = f.wounds;
        let kills = |g: &Gate, damage_type, lost, staked| {
            let mut e = blow(Echo::Mend);
            e.s.damage_type = damage_type;
            e.s.lost = lost;
            e.s.connected = lost > 0;
            e.s.staked = staked;
            let mut calls = Vec::new();
            g.find_triggers(&e, &mut calls);
            calls.len() == 1
        };
        // Bruises that only just fill the track leave a vampire standing.
        assert!(!kills(&g, Damage::Bashing, 1, false));
        assert!(kills(&g, Damage::Bashing, 2, false));
        assert!(kills(&g, Damage::Lethal, 1, false));
        g.units[1].f.injure(Damage::Bashing, 1);
        assert!(g.units[1].alive());
        assert!(!kills(&g, Damage::Lethal, 0, false), "a miss");
        assert!(kills(&g, Damage::Bashing, 1, false));
        g.units[1].f.wounds = 0;
        g.units[1].f.bashing = 0;
        assert!(!kills(&g, Damage::Lethal, 3, false));
        assert!(kills(&g, Damage::Lethal, 3, true), "a stake");
    }

    #[test]
    fn a_leeching_wound_draws_from_a_mortal_too() {
        let mut g = scene(Item::Hunger);
        let u = &mut g.units[1];
        u.kind = Kind::Knight;
        u.f.vampire = false;
        u.f.ghoul = false;
        u.f.wounds = 0;
        u.blood = 0;
        assert!(g.units[1].available_blood() > 0);
        assert!(g.echo_effect(HERO, 1, Echo::Drain).is_some());
        assert_eq!(g.units[1].condition.drained, 1);
    }

    #[test]
    fn armoury_all_sixteen_event_types_trigger_at_most_once() {
        let mut seen = std::collections::HashSet::new();
        for &gem in Item::STONES {
            let echo = gem.cut().unwrap().echo;
            if echo == Echo::None {
                continue;
            }
            let mut g = scene(gem);
            if echo == Echo::Kin {
                g.campaign.recruit_wilhem();
                g.units[1].f.wounds = 3;
            }
            let mut e = blow(echo);
            if echo == Echo::Kin {
                e.to = 2;
            }
            let mut calls = Vec::new();
            for _ in 0..2 {
                g.find_triggers(&e, &mut calls);
            }
            assert_eq!(calls.len(), 2, "{gem:?}");
            let before = g.history.len();
            g.trigger_stones(calls);
            assert_eq!(g.history.len(), before + 1, "{gem:?}");
            assert_eq!(g.hero().condition.echoes, echo.budget());
            match echo {
                Echo::Answer | Echo::Cadence | Echo::Rally | Echo::Rescue => {
                    assert_eq!(g.campaign.willpower, 5)
                }
                Echo::Flow => assert_eq!(g.hero().condition.next_stride, 3),
                Echo::Wind => assert_eq!(g.hero().condition.next_stride, 4),
                Echo::Drain => {
                    assert_eq!((g.units[1].blood, g.campaign.vitae().unwrap().pool), (2, 6))
                }
                Echo::Kin => assert_eq!(g.units[1].f.wounds, 2),
                Echo::Mend => assert_eq!(g.hero().f.wounds, 2),
                Echo::Mark => assert_eq!(g.units[1].condition.powers.opening, 2),
                Echo::Crack => assert_eq!(g.units[1].condition.powers.opening, 1),
                Echo::Shock => {
                    let before = g.profile(1).mods.difficulty;
                    g.round += 1;
                    assert_eq!(g.profile(1).mods.difficulty, before + 1);
                    g.round += 1;
                    assert_eq!(g.profile(1).mods.difficulty, before);
                }
                Echo::Hobble => {
                    let c = &mut g.units[1].condition;
                    assert_eq!(c.travel_budget(12., true), 0.);
                    assert_eq!(c.travel_budget(12., false), 6. * METRE);
                    assert_eq!(c.travel_budget(12., false), 12. * METRE);
                }
                _ => assert!(g.units[1].condition.stumble),
            }
            let mut next = Vec::new();
            g.find_triggers(&e, &mut next);
            assert!(next.is_empty());
            seen.insert(echo);
        }
        assert_eq!(seen.len(), 16);
    }
    #[test]
    fn tackles_in_consecutive_rounds_keep_both_fighters_off_balance() {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = scene(Item::Sacrament);
        g.round = 1;
        g.units[1].f.wounds = 0;
        let tackle = |g: &mut Gate| {
            let mut e = blow(Echo::Rescue);
            e.kind = Attack::Tackle;
            g.rules.effects.push(e);
            g.apply_effects(&h);
        };
        let both = |g: &Gate| [HERO, 1].map(|i| g.profile(i).mods.difficulty);
        tackle(&mut g);
        assert_eq!(both(&g), [0, 0]);
        g.round += 1;
        assert_eq!(both(&g), [1, 1]);
        tackle(&mut g);
        assert_eq!(both(&g), [1, 1], "the first one lasts the whole round");
        g.round += 1;
        assert_eq!(both(&g), [1, 1], "the second one follows");
        g.round += 1;
        assert_eq!(both(&g), [0, 0]);
    }

    /// Rolls for the footing of that fighter until it ends as asked.
    fn stagger(g: &mut Gate, i: usize, falls: bool) {
        let (condition, acted) = (g.units[i].condition.clone(), g.units[i].acted);
        for seed in 1..200 {
            g.rng = seed;
            g.knockdown(i);
            if falls == (g.units[i].condition.rise_slow == condition.rise_slow) {
                return;
            }
            g.units[i].condition = condition.clone();
            g.units[i].acted = acted;
        }
        panic!("no such roll");
    }
    /// The first round of a fight in which the hero wears a Reaping hook.
    fn reaper() -> Gate {
        let mut g = scene(Item::Hook);
        g.round = 1;
        g.units[HERO].f.mods.kit = g.kit_bag(HERO).kit(g.campaign.rounds, false);
        g
    }

    #[test]
    fn gear_against_prone_foes_counts_a_foe_that_lost_its_footing() {
        let mut g = reaper();
        let bonus = |g: &Gate| {
            let f = g.offense(HERO, Attack::Strike, 1);
            let mut upright = f;
            upright.mods.kit.enemy_prone = false;
            f.attack_gear(Attack::Strike) - upright.attack_gear(Attack::Strike)
        };
        assert_eq!((bonus(&g), g.caption(1).as_str()), (0, "Rat Leader"));

        // It fell before its action. That action is lost, then it stands.
        stagger(&mut g, 1, true);
        assert!(g.units[1].acted && g.units[1].condition.dazed == 0);
        assert_eq!(
            (bonus(&g), g.caption(1).as_str()),
            (1, "Rat Leader   Prone")
        );
        g.round += 1;
        assert_eq!((bonus(&g), g.caption(1).as_str()), (0, "Rat Leader"));

        // It fell after its action. The next one is lost.
        stagger(&mut g, 1, true);
        assert_eq!(g.units[1].condition.dazed, 3);
        for _ in 0..2 {
            let shown = "Rat Leader   Dazed, prone";
            assert_eq!((bonus(&g), g.caption(1).as_str()), (1, shown));
            g.round += 1;
        }
        assert_eq!((bonus(&g), g.caption(1).as_str()), (0, "Rat Leader"));

        // Whoever keeps its footing is not on the ground.
        stagger(&mut g, 1, false);
        for _ in 0..2 {
            assert_eq!((bonus(&g), g.caption(1).as_str()), (0, "Rat Leader"));
            g.round += 1;
        }
    }

    #[test]
    fn a_lost_footing_changes_nothing_but_the_gear_against_prone_foes() {
        let mut g = scene(Item::Mail);
        g.round = 1;
        g.units[1].acted = true;
        let rules = |g: &Gate| {
            let (a, v) = (g.offense(HERO, Attack::Strike, 1), g.profile(1));
            (
                (
                    a.mods.attack_bonus,
                    a.mods.attack_penalty,
                    a.mods.difficulty,
                ),
                (v.mods.difficulty, v.mods.cover, v.mods.attack_penalty),
                Attack::Strike.hit_chance(a, v),
                Attack::Shot.hit_chance(a, v),
            )
        };
        let before = rules(&g);
        stagger(&mut g, 1, true);
        assert_eq!(rules(&g), before);
        assert!(!g.units[1].condition.prone);
        let mut c = g.units[1].condition.clone();
        assert_eq!(c.travel_budget(12., false), 12. * METRE);
    }

    #[test]
    fn the_spear_card_names_exactly_what_a_drawn_spear_costs_the_foes() {
        let against = |weapon| {
            let mut g = scene(Item::Mail);
            g.round = 1;
            g.campaign.bag.add(weapon, 1);
            g.campaign.bag.equip(weapon);
            g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
            g.units[1].f.wounds = 0;
            g.rng = 7;
            let initiative = g.roll_initiative(1).0;
            let pool = |k| g.offense(1, k, HERO).attack_pool(k);
            (initiative, pool(Attack::Strike), pool(Attack::Throw))
        };
        let (mace, spear) = (against(Item::Mace), against(Item::Spear));
        assert!(spear.1 > 0 && spear.2 > 0, "the foe can attack at all");
        assert_eq!(mace.2, spear.2, "a throw does not mind the spear");
        let cost = format!(
            "Foes: -{} initiative, -{} die to hit you in melee.",
            mace.0 - spear.0,
            mace.1 - spear.1
        );
        let card = Item::Spear.note();
        assert!(card.contains(&cost), "{card}   /   {cost}");
    }

    #[test]
    fn a_fight_saved_without_the_newer_marks_loads_as_it_was() {
        let was = tactics::Condition {
            unbalanced: 3,
            distracted: 3,
            ..Default::default()
        };
        let mut saved = serde_json::to_value(was).unwrap();
        for key in ["stood", "unbalanced_now", "distracted_now", "floored"] {
            assert!(saved.as_object_mut().unwrap().remove(key).is_some());
        }
        let c: tactics::Condition = serde_json::from_value(saved).unwrap();
        for round in 0..6 {
            assert_eq!(c.unbalanced_in(round), round == 3);
            assert_eq!(c.distracted_in(round), round == 3);
            assert!(!c.just_stood(round) && !c.grounded(round));
        }
    }

    #[test]
    fn the_dice_line_names_the_bonus_against_a_prone_foe() {
        let mut g = reaper();
        let line = |g: &Gate, k| dice::attack_source(k, g.offense(HERO, k, 1));
        for k in [Attack::Strike, Attack::Kick] {
            assert!(!line(&g, k).contains("prone"), "{}", line(&g, k));
        }
        g.units[1].condition.prone = true;
        for k in [Attack::Strike, Attack::Kick] {
            assert!(line(&g, k).contains(" +1 vs prone"), "{}", line(&g, k));
        }
        g.units[1].condition.prone = false;
        stagger(&mut g, 1, true);
        let text = line(&g, Attack::Strike);
        assert!(text.contains(" +1 vs prone"), "{text}");
    }

    #[test]
    fn armoury_gem_recovery_never_returns_aggravated_health_or_revives_on_a_tie() {
        let h = Handle(crate::live::Live::new(Default::default()));
        for double in [false, true] {
            let mut g = scene(Item::Sacrament);
            g.campaign.double_health = double;
            g.units[0].f.double_health = double;
            g.units[0].f.aggravated = 1;
            g.rules.effects.push(blow(Echo::Mend));
            g.apply_effects(&h);
            assert_eq!(g.hero().f.wounds, if double { 1 } else { 2 });
            assert_eq!(g.hero().f.aggravated, 1);
            let mut g = scene(Item::Sacrament);
            g.units[0].f.aggravated = 3;
            assert!(g.mend_one(0).is_none());
            g.rules.effects.push(blow(Echo::Mend));
            let mut e = blow(Echo::Mend);
            e.who = 2;
            e.to = HERO;
            g.rules.effects.push(e);
            g.apply_effects(&h);
            assert!(!g.hero().alive());
            assert_eq!(g.hero().condition.echoes, 0);
        }
    }
    #[test]
    fn armoury_cannot_pay_for_two_kills_or_gain_willpower_from_failed_dodges() {
        let mut g = scene(Item::WardenGem);
        let mut e = blow(Echo::Rally);
        e.s.defense.successes = 0;
        let mut calls = Vec::new();
        g.find_triggers(&e, &mut calls);
        assert!(calls.is_empty());
        g.campaign.willpower = 6;
        g.find_triggers(&blow(Echo::Rally), &mut calls);
        g.trigger_stones(calls);
        assert_eq!(g.hero().condition.echoes, 0);
        let mut g = scene(Item::Hunger);
        let mut calls = Vec::new();
        g.find_triggers(&blow(Echo::Drain), &mut calls);
        g.trigger_stones(calls);
        g.campaign.bag.reclaim(77, 0);
        g.campaign.bag.add(Item::Sacrament, 1);
        g.campaign.bag.socket(77, Item::Sacrament);
        let mut calls = Vec::new();
        g.find_triggers(&blow(Echo::Mend), &mut calls);
        assert!(calls.is_empty());
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    use Edge::*;
    use vtm_game::rpg::dark_ages::{Damage, Edge, KNIGHT, Kit};

    #[test]
    #[ignore = "Uses a disposable VTM_DATA install"]
    fn armoury_equipment_models() {
        use vtm_game::{rpg::items::ItemData, world::Install};
        let root = std::env::var_os("VTM_DATA").unwrap();
        let data = Install::open(std::path::Path::new(&root)).unwrap();
        let mut missing = Vec::new();
        let mut count = 0;
        for &i in Item::ALL
            .iter()
            .filter(|i| matches!(i.slot(), Some(Slot::Main | Slot::Ranged)))
        {
            let id = i.template().unwrap();
            count += 1;
            if data.tables.item_template(id.as_bytes()).is_none() {
                missing.push((i, id));
            }
        }
        println!("{count} weapon templates. Missing {missing:?}");
        assert!(missing.is_empty());
    }
    #[test]
    fn armoury_every_stat_has_a_witness_in_the_rules() {
        let mut witness = Vec::new();
        let mut used = std::collections::HashSet::new();
        for &i in Item::ALL {
            used.extend(i.pool().iter().copied());
            if let Some(c) = i.cut() {
                used.extend(c.stats.iter().map(|p| p.0));
            }
        }
        let gun = |mode| {
            Attack::called(
                Delivery::Bullet(Fire {
                    gun: vtm_game::rpg::firearms::Gun::Smg,
                    mode,
                    off: false,
                }),
                Location::Body,
                false,
            )
        };
        for &stat in &used {
            let mut k = Kit::EMPTY;
            k.add(stat, 5);
            k.first = true;
            k.near = true;
            k.far = true;
            k.surprise = true;
            k.aimed = true;
            k.enemy_hurt = stat != Fresh;
            k.enemy_prone = true;
            k.enemy_vampire = true;
            let mut f = KNIGHT;
            f.mods.kit = k;
            f.mods.cover = 1;
            f.outnumbered = 1;
            f.mods.step = 2;
            if matches!(stat, Reprisal | Last | BloodiedGuard) {
                f.wounds = 4;
            }
            let mut base = f;
            base.mods.kit = Kit::EMPTY;
            let defense = [Defense::Block(1), Defense::Dodge(1), Defense::Parry(1)]
                .into_iter()
                .any(|d| f.defense_gear(d) > base.defense_gear(d));
            let attack = [
                Attack::Strike,
                Attack::Great,
                Attack::Head,
                Attack::Sweep,
                Attack::Disarm,
                Attack::Kick,
                Attack::Bite,
                Attack::Tackle,
                Attack::Punch,
                Attack::Clinch,
                Attack::Hold,
                Attack::Throw,
                Attack::Bypass,
                Attack::Riposte,
                Attack::Shot,
                gun(FireMode::Single),
                gun(FireMode::Burst),
                Attack::called(Delivery::Melee, Location::Arm, false),
                Attack::called(Delivery::Melee, Location::Leg, false),
                Attack::called(Delivery::Melee, Location::Heart, false),
            ]
            .into_iter()
            .any(|a| {
                f.attack_gear(a) > base.attack_gear(a)
                    || a.rated_damage(f) > a.rated_damage(base)
                    || a.piercing(f) > a.piercing(base)
            });
            let mut wolf = f;
            wolf.weapon = Weapon::Feral;
            let mut bare = wolf;
            bare.mods.kit = Kit::EMPTY;
            let power = [
                training::AUSPEX,
                training::BONE,
                training::ANIMALISM,
                training::FLAMES,
                training::PRESENCE,
            ]
            .into_iter()
            .any(|i| discipline::focus(f, i) > 0);
            let mut mail = f;
            mail.armor = 3;
            let mut plain = mail;
            plain.mods.kit = Kit::EMPTY;
            let soak = [Damage::Bashing, Damage::Lethal]
                .into_iter()
                .any(|d| mail.soak(d, 0, false) > plain.soak(d, 0, false));
            if !(attack
                || defense
                || soak
                || power
                || wolf.attack_gear(Attack::Strike) > bare.attack_gear(Attack::Strike)
                || f.movement() > base.movement()
                || f.initiative(2).0 > base.initiative(2).0)
            {
                witness.push(stat);
            }
        }
        println!(
            "{} rolled properties checked. Inactive {witness:?}",
            used.len()
        );
        assert!(witness.is_empty());
    }
    #[test]
    fn armoury_matched_dice_keep_penalties_at_the_limit_and_honour_mortal_soak() {
        let mut base = KNIGHT;
        base.armor = 3;
        let mut wearer = base;
        wearer.mods.kit.add(Heavy, 5);
        assert_eq!(wearer.soak(Damage::Lethal, 0, false), 4);
        assert_eq!(wearer.soak(Damage::Lethal, 3, false), 0);
        assert_eq!(wearer.soak(Damage::Lethal, 0, true), 0);
        assert_eq!(wearer.soak(Damage::Aggravated, 0, true), 0);
        wearer.mods.kit.add(Heavy, 10);
        assert_eq!(wearer.soak(Damage::Lethal, 0, false), 4);
        for stat in [
            Blade, Body, Opening, Vigor, Quick, Stride, Dodge, Duel, FirstGuard,
        ] {
            wearer.mods.kit.add(stat, 15);
        }
        wearer.mods.kit.first = true;
        assert_eq!(wearer.attack_gear(Attack::Strike), 2);
        assert_eq!(wearer.defense_gear(Defense::Dodge(0)), 2);
        assert_eq!(wearer.initiative(7).0 - base.initiative(7).0, 2);
        assert_eq!(wearer.movement() - base.movement(), 2.);
        wearer.mods.kit.add(Body, -5);
        wearer.mods.kit.add(Quick, -10);
        wearer.mods.kit.add(FirstGuard, -10);
        assert_eq!(wearer.attack_gear(Attack::Strike), 1);
        assert_eq!(wearer.defense_gear(Defense::Dodge(0)), 0);
        assert_eq!(wearer.initiative(7), base.initiative(7));
        let strike_once = |mut a: Fighter| {
            let mut v = KNIGHT;
            v.armor = 0;
            strike(&mut a, &mut v, Defense::None, Attack::Strike, || 9)
        };
        let before = strike_once(base);
        let after = strike_once(wearer);
        assert_eq!(before.attack.successes + 1, after.attack.successes);
        assert!(after.lost > before.lost);
        let mut f = base;
        f.mods.kit.add(HeavyBlow, 10);
        assert_eq!(
            Attack::Great.rated_damage(f),
            Attack::Great.rated_damage(base) + 1
        );
        assert_eq!(
            Attack::Strike.rated_damage(f),
            Attack::Strike.rated_damage(base)
        );
    }
}
