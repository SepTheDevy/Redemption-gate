//! Player-facing history. An action is recorded once at resolution, using the
//! very same Roll objects as combat. Diagnostic strings remain in the trace.
use super::*;
use serde::{Deserialize, Serialize};
use vtm_game::rpg::dark_ages::Damage;

pub(super) mod initiative;
mod legacy;
mod read;
pub(super) mod say;
#[cfg(test)]
mod tests;
mod view;
pub(super) use legacy::restore;
pub(super) use read::{Kind, Mood, Rolled, Told};
pub(super) use view::{Peek, page_spot};
pub(super) const ROW: i32 = 26;
pub(super) const PAGE: usize = 10;
const LIMIT: usize = 160;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) enum Stage {
    Attack,
    Defense,
    Damage,
    Soak,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Check {
    stage: Stage,
    label: String,
    roll: Roll,
    difficulty: u8,
    source: String,
    // Passive bonuses are separate from rolled successes.
    automatic: u8,
}

impl Check {
    fn new(
        stage: Stage,
        label: &str,
        roll: &Roll,
        difficulty: u8,
        source: impl Into<String>,
    ) -> Self {
        Self {
            stage,
            label: label.into(),
            roll: roll.clone(),
            difficulty,
            source: source.into(),
            automatic: 0,
        }
    }

    fn result(&self) -> String {
        if self.roll.botch {
            "Botch".into()
        } else {
            successes(self.roll.successes)
        }
    }
}

/// What to call a hit which costs no health.
pub(super) fn unhurt(s: &Strike) -> &'static str {
    if s.damage.successes == 0 {
        "No damage"
    } else if s.soak.successes.saturating_add(s.automatic_soak) >= s.damage.successes {
        "Soaked"
    } else {
        "No wounds"
    }
}

fn successes(n: u8) -> String {
    format!("{n} {}", if n == 1 { "success" } else { "successes" })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
enum Tone {
    #[default]
    Note,
    Round,
    Outgoing,
    Incoming,
    Guard,
    Miss,
    Reward,
    Danger,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub(super) struct Entry {
    round: u32,
    actor: String,
    friendly: bool,
    target: String,
    action: String,
    outcome: String,
    tone: Tone,
    checks: Vec<Check>,
    notes: Vec<String>,
}

impl Entry {
    pub(in crate::gate) fn round(&self) -> u32 {
        self.round
    }
    /// Actor, action, target and outcome of a deed. Headings have none.
    pub(in crate::gate) fn deed(&self) -> Option<[&str; 4]> {
        let words = [&*self.actor, &*self.action, &*self.target, &*self.outcome];
        (!self.is_round() && !self.actor.is_empty()).then_some(words)
    }
    /// Dice and difficulty of the attack and of the defense.
    #[cfg(test)]
    pub(in crate::gate) fn rolled(&self) -> Option<[Option<(u8, u8)>; 2]> {
        let find = |stage| {
            let c = self.checks.iter().find(|c| c.stage == stage)?;
            let n = c.roll.dice.len() as u8 - c.roll.extra_dice;
            (n > 0).then_some((n, c.difficulty))
        };
        (!self.checks.is_empty()).then(|| [find(Stage::Attack), find(Stage::Defense)])
    }
    pub(in crate::gate) fn is_round(&self) -> bool {
        self.tone == Tone::Round
    }
    pub(in crate::gate) fn full_sequence(&self) -> bool {
        self.checks.iter().map(|check| check.stage).eq([
            Stage::Attack,
            Stage::Defense,
            Stage::Damage,
            Stage::Soak,
        ])
    }

    fn action(actor: String, friendly: bool, action: &str, target: String) -> Self {
        Self {
            actor,
            friendly,
            action: action.into(),
            target,
            ..Self::default()
        }
    }

    // A kill and its XP are one event, even when an old save recorded
    // them on consecutive lines. Keep the reward breakdown on hover.
    fn append(self, feed: &mut Vec<Self>) -> bool {
        if self.tone == Tone::Reward
            && self.outcome.starts_with('+')
            && let Some(previous) = feed.last_mut()
            && previous.tone == Tone::Reward
            && previous.outcome == "Defeated"
            && previous.round == self.round
            && previous.action == self.action
        {
            previous.action.push_str(" defeated");
            previous.outcome = self.outcome;
            previous.notes = self.notes;
            return false;
        }
        feed.push(self);
        true
    }

    fn roller(&self, stage: Stage) -> &str {
        let counter = self
            .checks
            .iter()
            .any(|c| c.stage == Stage::Damage && c.label == "Counter");
        let actor = match stage {
            Stage::Attack => !counter,
            Stage::Defense => counter,
            Stage::Damage => true,
            Stage::Soak => false,
        };
        if actor { &self.actor } else { &self.target }
    }

    fn finish(&mut self, tone: Tone, result: impl Into<String>) {
        self.tone = tone;
        self.outcome = result.into();
    }

    pub(in crate::gate) fn torch(target: String, hit: &Roll, pool: u8) -> Self {
        let mut row = Self::action("Anezka".into(), true, "Torch", target);
        row.checks.push(Check::new(
            Stage::Attack,
            "Attack",
            hit,
            6,
            if pool < 3 {
                "Dexterity 2 + Melee 1 - 1 stumble"
            } else {
                "Dexterity 2 + Melee 1"
            },
        ));
        if hit.botch {
            row.finish(Tone::Danger, "Botch");
            row.notes
                .push("Anezka stumbles. One fewer die next time.".into());
        } else if hit.successes == 0 {
            row.finish(Tone::Miss, "Miss");
        }
        row
    }

    pub(in crate::gate) fn torch_dodge(&mut self, dodge: &Roll, difficulty: u8, source: String) {
        self.checks.push(Check::new(
            Stage::Defense,
            "Dodge",
            dodge,
            difficulty,
            source,
        ));
        if dodge.successes >= self.checks[0].roll.successes {
            self.finish(Tone::Guard, "Dodged");
        }
    }

    pub(in crate::gate) fn fire(&mut self, soak: Option<&Roll>, lost: u8) {
        self.checks.push(Check::new(
            Stage::Damage,
            "Fire",
            &Roll {
                successes: 1,
                ..Default::default()
            },
            0,
            "Torch contact inflicts one level of fire damage.",
        ));
        if let Some(r) = soak {
            self.checks.push(Check::new(
                Stage::Soak,
                "Fortitude",
                r,
                5,
                "Only Fortitude can soak fire.",
            ));
        } else {
            self.notes.push("No Fortitude to soak fire.".into());
        }
        if lost == 0 {
            self.finish(Tone::Guard, "Resisted");
        } else {
            self.finish(Tone::Outgoing, format!("{lost} aggravated"));
        }
    }

    fn resolve(&mut self, k: Attack, d: Defense, attacker: Fighter, defender: Fighter, s: &Strike) {
        let hit = &s.attack;
        if s.charm.attack != 0 {
            self.notes.push(format!(
                "Equipment: {:+} success on the attack.",
                s.charm.attack
            ));
        }
        if s.charm.guard > 0 {
            self.notes
                .push("Afterimage: +1 success on the defense.".into());
        }
        if s.charm.dispelled {
            self.notes.push("Equipment: the guard is gone.".into());
        }
        if attacker.mods.charm.swift {
            self.notes
                .push("Borrowed Hour: several moves cost no dice.".into());
        }
        let attack = if k.strafing() {
            "Allocated"
        } else if hit.dice.is_empty() && hit.successes > 0 {
            "Automatic"
        } else {
            "Attack"
        };
        let mut check = Check::new(
            Stage::Attack,
            attack,
            hit,
            s.difficulty,
            dice::attack_source(k, attacker),
        );
        if k.strafing() {
            // The common strafe pool was rolled once. Each victim has a share.
            check.roll.dice.clear();
            check.roll.extra_dice = 0;
            check.roll.cancelled = 0;
            check.roll.willpower = false;
            check.source = "Share of the strafe roll assigned to this target.".into();
        } else if k == Attack::Grenade && hit.dice.is_empty() && hit.successes > 0 {
            check.source = "Caught in the blast. No roll to hit.".into();
        } else if hit.dice.is_empty() && hit.successes > 0 {
            // A crush, or a victim that cannot move. There is no pool to name.
            check.source.clear();
        }
        if hit.dice.is_empty() || k.strafing() {
            check.difficulty = 0;
        } else if s.difficulty != 6 {
            let modifiers = dice::difficulty_source(k, attacker, defender);
            check.source.push_str("   /   ");
            check.source.push_str(&modifiers);
        }
        self.checks.push(check);
        if !s.defense.dice.is_empty() {
            self.checks.push(Check::new(
                Stage::Defense,
                Step::Guard(d).label(),
                &s.defense,
                s.defense_difficulty,
                dice::defense_traits(d, defender),
            ));
        }
        if !s.connected {
            let (tone, result) = if hit.botch {
                (Tone::Danger, "Botch")
            } else if hit.dice.is_empty() && !k.strafing() {
                (Tone::Miss, "No roll")
            } else if hit.successes == 0 {
                (Tone::Miss, "Miss")
            } else {
                (
                    Tone::Guard,
                    match d {
                        Defense::Dodge(_) => "Dodged",
                        Defense::Block(_) => "Blocked",
                        Defense::Parry(_) => "Parried",
                        Defense::None => "Miss",
                    },
                )
            };
            self.finish(tone, result);
            if hit.successes > 0 && s.defense.successes >= hit.successes {
                self.notes
                    .push("Defense matched or beat the attack.".into());
            }
            return;
        }
        if !s.counter && matches!(k, Attack::Feed(_)) {
            self.finish(Tone::Note, "Bite connected");
            self.notes.push("Feed / No damage or soak roll.".into());
            return;
        }
        let (action, a, v) = if s.counter {
            // The arrow always points towards the recipient of damage. The
            // original attack still opens the sequence of checks.
            self.action = format!("Parried {}'s {}", self.actor, self.action);
            std::mem::swap(&mut self.actor, &mut self.target);
            self.friendly = !self.friendly;
            (Attack::Strike, defender.parry_weapon(), attacker)
        } else {
            (k, attacker, defender)
        };
        if action == Attack::Hold {
            self.finish(Tone::Guard, "Held");
            self.notes
                .push("Hold restrains the target without damage.".into());
            return;
        }
        if action.drives(a) {
            self.finish(Tone::Guard, "No damage");
            self.notes.push(format!(
                "This {} does no damage.",
                dice::attack_name(action, a.weapon).to_lowercase()
            ));
            return;
        }
        let net = s.attack.successes.abs_diff(s.defense.successes);
        let mut damage = action.inflicted_damage(a, v);
        for (gift, made) in wonders::conversions(action, a, v, s) {
            self.notes.push(format!(
                "{} / {} to {} before soak",
                gift.name(),
                damage.label(),
                made.label()
            ));
            damage = made;
        }
        if s.charm.bypass {
            self.notes.push("Hairline bypassed the armour.".into());
        }
        if s.charm.stopped > 0 {
            self.notes
                .push(format!("Ward stopped {} after soak.", s.charm.stopped));
        }
        if s.charm.saved_armor {
            self.notes
                .push("Blacksmith's Oath saved the armour.".into());
        }
        if a.mods.charm.brittle && s.broken {
            self.notes
                .push("Stress Fracture weakened the armour.".into());
        }
        if s.charm.rescued {
            // A vampire can still stand on a track full of bruises, at 0 HP.
            self.notes.push(
                if v.wounds < v.health() {
                    "False Death left 1 HP."
                } else {
                    "False Death stopped the whole blow."
                }
                .into(),
            );
        }
        let source = if action == Attack::Jet {
            "Fire inflicts one automatic level.".to_owned()
        } else {
            dice::damage_terms(action, a, v, net)
        };
        let label = if s.counter {
            "Counter"
        } else if action == Attack::Jet {
            "Fire"
        } else if action == Attack::Disarm {
            "Disarm"
        } else {
            "Damage"
        };
        self.checks.push(Check::new(
            Stage::Damage,
            label,
            &s.damage,
            if s.damage.dice.is_empty() { 0 } else { 6 },
            source,
        ));
        if action == Attack::Disarm {
            self.notes.push(format!(
                "Beat Strength {} to knock the weapon away.",
                v.strength
            ));
            if s.disarmed == 0 {
                self.finish(Tone::Miss, "Resisted")
            } else {
                self.finish(Tone::Guard, "Weapon lost for this fight")
            }
            return;
        }
        if s.damage.successes > 0 {
            let (source, diff) = if action == Attack::Jet {
                ("Only Fortitude can soak fire.".to_owned(), 5)
            } else {
                (
                    dice::soak_breakdown(action, a, v, s.damage_type),
                    action.soak_difficulty(v),
                )
            };
            if !s.soak.dice.is_empty() || s.automatic_soak > 0 {
                let mut soak = Check::new(Stage::Soak, "Soak", &s.soak, diff, source);
                soak.automatic = s.automatic_soak;
                self.checks.push(soak);
            } else {
                self.notes.push(
                    if action == Attack::Water {
                        "Holy water cannot be soaked."
                    } else if action == Attack::Jet {
                        "No Fortitude to soak fire."
                    } else if dice::bypassed(action, a, v) {
                        "Armour bypassed. No soak dice."
                    } else if action.armor_rating(v) > 0 {
                        "Armour pierced. No soak dice."
                    } else if !v.vampire && s.damage_type == Damage::Lethal {
                        "No armour. Mortals cannot soak lethal with Stamina."
                    } else {
                        "No soak dice available."
                    }
                    .into(),
                );
            }
            if action.halved(a, v, s.damage_type) {
                self.notes
                    .push("Vampires halve bashing after soak, rounded down.".into());
            }
        }
        if s.broken {
            self.notes.push(format!(
                "{} broke on this hit (rating {}).",
                if action.hits_helmet() {
                    "Helmet"
                } else {
                    "Armour"
                },
                action.armor_rating(v)
            ));
        }
        if s.staked {
            self.notes.push("Staked and immobilized.".into());
        }
        let result = if s.counter {
            if s.lost == 0 {
                "Counter stopped".into()
            } else {
                format!("Counter  {} {}", s.lost, s.damage_type.label())
            }
        } else if s.lost > 0 {
            format!("{} {}", s.lost, s.damage_type.label())
        } else if action == Attack::Clinch {
            "Grappled".into()
        } else {
            unhurt(s).into()
        };
        self.finish(
            if s.lost == 0 {
                Tone::Guard
            } else if self.friendly {
                Tone::Outgoing
            } else {
                Tone::Incoming
            },
            result,
        );
    }
}

impl Gate {
    pub(super) fn record(&mut self, mut entry: Entry) {
        entry.round = self.round;
        self.book.follow(&self.feed, &entry);
        if !entry.append(&mut self.feed) {
            return;
        }
        // Keep the currently inspected section still as new actions resolve.
        if self.hud.log_scroll > 0 {
            self.hud.log_scroll += 1;
        }
        if self.panel == Panel::Log && self.hud.scroll > 0 {
            self.hud.scroll += 1;
        }
        if self.feed.len() > LIMIT {
            self.feed.remove(0);
        }
        self.hud.log_scroll = self
            .hud
            .log_scroll
            .min(self.feed.len().saturating_sub(self.log_lines()));
        if self.panel == Panel::Log {
            self.hud.scroll = self
                .hud
                .scroll
                .min(self.feed.len().saturating_sub(PAGE) as i32);
        }
    }

    pub(super) fn recover_party_willpower(&mut self) {
        let restored = self.campaign.recover_after_defeat();
        if restored.is_empty() {
            return;
        }
        let mut entry = Entry::action(String::new(), true, "3 foes defeated", String::new());
        entry.finish(Tone::Reward, "+1 Willpower");
        entry.notes = restored;
        self.trace(format!(
            "Party +1 Willpower   /   {}",
            entry.notes.join("   /   ")
        ));
        self.record(entry);
    }

    /// A named relic did its work, or the style of a gem colour. One entry with
    /// its name, what woke it and what came of it.
    pub(super) fn relic_log(&mut self, i: usize, item: Item, foe: Option<usize>, line: String) {
        self.rule_log(i, (item.rule_name(), item.rule_cue()), foe, line);
    }
    /// The same for a bargain.
    pub(super) fn bargain_log(
        &mut self,
        i: usize,
        b: relics::Bargain,
        foe: Option<usize>,
        line: String,
    ) {
        self.rule_log(i, (b.name(), Some(b.card().cue)), foe, line);
    }
    fn rule_log(
        &mut self,
        i: usize,
        (name, cue): (&'static str, Option<&'static str>),
        foe: Option<usize>,
        line: String,
    ) {
        let actor = self.log_name(i);
        let target = foe.map_or_else(String::new, |t| self.log_name(t));
        let mut row = Entry::action(actor.clone(), true, name, target);
        if let Some(cue) = cue {
            row.notes.push(format!("When / {cue}"));
        }
        row.notes.push(line.clone());
        row.finish(Tone::Guard, line.clone());
        self.trace(format!("{actor} / {name} > {line}"));
        self.record(row);
    }

    pub(super) fn gear_log(&mut self, i: usize, item: Item, r: wonders::Rule, line: String) {
        let actor = self.log_name(i);
        let mut row = Entry::action(actor.clone(), true, r.gift.name(), String::new());
        row.notes.push(format!("{} / {}", item.name(), r.kind()));
        row.notes.push(format!("When / {}", r.cue.label()));
        row.notes.push(line.clone());
        row.finish(Tone::Guard, line.clone());
        self.trace(format!(
            "{} / {} / {} / {} > {line}",
            actor,
            item.name(),
            r.gift.name(),
            r.cue.label()
        ));
        self.record(row);
    }

    pub(super) fn log(&mut self, line: String) {
        if !legacy::diagnostic(&line) {
            self.record(Entry::notice(&line));
        }
        self.trace(line);
    }

    // Auxiliary checks get their pool from the same fighter snapshot and
    // difficulty used for resolution, even if the actor has since moved.
    pub(super) fn record_test(
        &mut self,
        who: usize,
        action: &str,
        r: &Roll,
        difficulty: u8,
        source: String,
        effect: &str,
    ) {
        let mut row = Entry::action(self.log_name(who), who < self.team(), action, String::new());
        let check = Check::new(Stage::Attack, "Roll", r, difficulty, source);
        row.finish(
            if r.botch { Tone::Danger } else { Tone::Note },
            check.result(),
        );
        row.checks.push(check);
        if !effect.is_empty() {
            row.notes.push(effect.to_string());
        }
        self.record(row);
    }

    pub(super) fn opposed(
        &mut self,
        action: &str,
        first: (usize, &Roll, u8, String),
        second: (usize, &Roll, u8, String),
        result: &str,
        effect: &str,
    ) {
        let mut row = Entry::action(
            self.log_name(first.0),
            first.0 < self.team(),
            action,
            self.log_name(second.0),
        );
        row.checks
            .push(Check::new(Stage::Attack, action, first.1, first.2, first.3));
        row.checks.push(Check::new(
            Stage::Defense,
            "Resistance",
            second.1,
            second.2,
            second.3,
        ));
        row.finish(Tone::Guard, result);
        if !effect.is_empty() {
            row.notes.push(effect.into());
        }
        self.record(row);
    }

    pub(super) fn hazard(
        &mut self,
        label: &str,
        damage: Damage,
        hit: Option<&Roll>,
        resistance: (&Roll, u8),
        f: Fighter,
        lost: u8,
    ) {
        let mut row = Entry::action(
            label.into(),
            false,
            "Environmental damage",
            self.log_name(HERO),
        );
        if let Some(hit) = hit {
            row.checks.push(Check::new(
                Stage::Damage,
                "Damage",
                hit,
                6,
                "Electrical contact",
            ));
            row.notes.push("Vampires halve bashing after soak.".into());
        } else {
            row.notes.push(format!(
                "One level of {} damage before soak.",
                damage.label()
            ));
        }
        let (roll, difficulty) = resistance;
        let mut traits = Vec::new();
        if damage == Damage::Aggravated {
            traits.push(format!("Fortitude {}", f.fortitude));
        } else {
            if damage == Damage::Bashing || f.vampire || f.ghoul {
                traits.push(format!("Stamina {}", f.stamina));
            }
            if damage == Damage::Lethal && f.armor > 0 {
                traits.push(format!("armour {}", f.armor));
            }
            if !f.mods.active_fortitude && f.fortitude > 0 {
                traits.push(format!("Fortitude {}", f.fortitude));
            }
            if f.innate_soak > 0 {
                traits.push(format!("innate {}", f.innate_soak));
            }
        }
        if roll.dice.is_empty() {
            row.notes.push("No soak dice available.".into());
        } else {
            row.checks.push(Check::new(
                Stage::Soak,
                "Soak",
                roll,
                difficulty,
                traits.join(" + "),
            ));
        }
        if lost > 0 {
            row.finish(Tone::Incoming, format!("{lost} {}", damage.label()));
        } else {
            row.finish(Tone::Guard, "No wounds");
        }
        self.record(row);
    }

    /// What marked ground did to a hero.
    pub(super) fn omen_entry(
        &mut self,
        label: &str,
        (who, to): (usize, usize),
        kind: Damage,
        (hit, soak): (&Roll, &Roll),
        lost: u8,
    ) {
        let mut row = Entry::action(self.log_name(who), false, label, self.log_name(to));
        row.checks
            .push(Check::new(Stage::Damage, "Damage", hit, 6, "Marked ground"));
        if soak.dice.is_empty() {
            row.notes.push("No soak dice available.".into());
        } else {
            row.checks
                .push(Check::new(Stage::Soak, "Soak", soak, 6, kind.label()));
        }
        if lost > 0 {
            row.finish(Tone::Incoming, format!("{lost} {}", kind.label()));
        } else {
            row.finish(Tone::Guard, "No wounds");
        }
        self.record(row);
    }

    pub(super) fn trace_message(&mut self, line: String) {
        self.note = line.clone();
        self.trace(line);
    }

    pub(super) fn log_name(&self, i: usize) -> String {
        if self.units[i].unseen() {
            return "Unseen".into();
        }
        let name = self.units[i].name();
        match self.same_name(i) {
            Some(n) => format!("{name} {n}"),
            None => name.to_string(),
        }
    }
    /// The number that tells this foe from others of the same name.
    pub(super) fn same_name(&self, i: usize) -> Option<usize> {
        let name = self.units[i].name();
        // Keep equal names distinct even after one of the combatants falls.
        let same = |j: usize| {
            self.units[j].name() == name
                && (self.units[j].engaged || self.order.contains(&j) || j == i)
        };
        if i >= self.team() && (self.team()..self.units.len()).any(|j| j != i && same(j)) {
            Some((self.team()..=i).filter(|&j| same(j)).count())
        } else {
            None
        }
    }

    pub(super) fn strike_entry(
        &mut self,
        hit: &Impact,
        before: (Fighter, Fighter),
        s: &Strike,
        summon: Option<&str>,
    ) {
        let actor = summon.map_or_else(|| self.log_name(hit.who), str::to_owned);
        let action = match (hit.kind, before.0.weapon) {
            (Attack::Strike, Weapon::Unarmed) => "Unarmed strike".to_owned(),
            (Attack::Strike, Weapon::Feral)
                if summon.is_none()
                    && self.units[hit.who].hostile().raised(discipline::Gift::Maw) =>
            {
                "Typhonic Maw".to_owned()
            }
            (Attack::Strike, w) if !w.natural() => format!("{w:?} strike"),
            (k, w) => dice::attack_name(k, w).to_owned(),
        };
        let mut row = Entry::action(
            actor,
            summon.is_some() || hit.who < self.team(),
            &action,
            self.log_name(hit.to),
        );
        row.resolve(hit.kind, hit.defense, before.0, before.1, s);
        self.record(row);
    }

    /// Whether a blow stuns is only settled when its wounds apply, after the
    /// others of a tie. Its card has been written by then.
    pub(super) fn daze_entry(&mut self, s: &Strike, note: &str) {
        let dice = |e: &Entry, stage| {
            let c = e.checks.iter().find(|c| c.stage == stage);
            c.map_or(vec![], |c| c.roll.dice.clone())
        };
        let same = |e: &&mut Entry| {
            dice(e, Stage::Damage) == s.damage.dice && dice(e, Stage::Soak) == s.soak.dice
        };
        if let Some(row) = self.feed.iter_mut().rev().find(same) {
            // A tie saved by an older version has the note already.
            row.notes.retain(|n| !n.starts_with("Dazed"));
            row.notes.push(note.into());
        }
    }

    pub(super) fn initiative_entry(&mut self) {
        let mut order = Vec::new();
        let mut notes = Vec::new();
        for (n, &i) in self.order.iter().enumerate() {
            let u = &self.units[i];
            let name = self.log_name(i);
            if n == 0 && self.rules.ambusher() == Some((i, true)) {
                order.push(format!("{name} ambush"));
                notes.push(format!("{name} gets one free action before initiative."));
                continue;
            }
            let status = if self.burnt_out(i) {
                " (no turn)"
            } else if u.acted {
                " (dazed)"
            } else if n > 0 && self.tied(n - 1, n) {
                " (tied)"
            } else if n == 0 && self.rules.ambusher().is_some() {
                " (ambush)"
            } else {
                ""
            };
            order.push(format!("{name} {}", u.score));
            let record = u
                .condition
                .initiative
                .strip_prefix(u.name())
                .unwrap_or(&u.condition.initiative);
            notes.push(format!("{name}{status}{record}"));
        }
        if let (Some(slot), Some(a)) = (self.torch_slot(), &self.ally) {
            order.insert(slot, format!("Anezka {}", a.score));
            notes.insert(slot, a.initiative_note());
        }
        let mut turn = Entry::action(
            String::new(),
            false,
            &format!("Round {}", self.round),
            String::new(),
        );
        turn.notes = notes;
        turn.finish(Tone::Round, order.join("  /  "));
        self.record(turn);
    }
}
