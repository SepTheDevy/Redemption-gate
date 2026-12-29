//! Sapphire. Strike and be gone.
use super::*;
use tactics::Plan;

#[cfg(test)]
mod tests;

pub(super) const STYLE: Style = Style {
    name: "Tide",
    cue: "After your attack",
    results: &[
        "Walk on with the movement you have left",
        "End your turn 5 m clear and keep a Dodge",
    ],
    rules: &[
        "After a single attack you can still walk the movement you have left.",
        "End that turn with no foe within 5 m and you keep a Dodge for the next close blow. It counts as a second action.",
    ],
};

/// A foe this close leaves nobody the time to get ready.
const CLEAR: f32 = 5. * METRE;
const DODGE: Defense = Defense::Dodge(0);

pub(in crate::gate::relics) struct Tide;
impl Part for Tide {
    /// The walk is earned with the roll. A thrown weapon takes its stones along
    /// afterwards, and that changes nothing any more.
    fn rolled(&self, g: &mut Gate, _to: usize, _kind: Attack, alone: bool) {
        let c = &g.hero().condition;
        let given = c.powers.late || c.relics.kept == g.round;
        let r = &g.rules;
        let whole = alone && r.guard_step == 0 && g.guard == Defense::None;
        if whole
            && !given
            && !r.interrupt
            && r.ambusher() != Some((HERO, true))
            && g.own_place()
            && g.stone(HERO, Family::Sapphire).is_some()
        {
            g.units[HERO].condition.relics.styles.walk = g.round;
        }
    }
    fn turn_over(&self, g: &mut Gate, who: usize, t: Turn) {
        if who == HERO && t == Turn::Regular && g.parting() == Some(Ok(())) {
            g.units[HERO].condition.relics.styles.dodge = g.round;
            let stone = g.tide_stone();
            g.relic_log(
                HERO,
                stone,
                None,
                "Keeps a Dodge for the next close blow".into(),
            );
        }
    }
}

impl Gate {
    /// The hero in control has a place in the line, and it is his turn there.
    fn own_place(&self) -> bool {
        self.round > 0 && self.order.get(self.turn) == Some(&HERO)
    }
    /// He attacked in this turn, and nothing but walking is left of it.
    fn after_attack(&self) -> bool {
        let c = &self.hero().condition;
        self.own_place()
            && self.hero().acted
            && c.relics.styles.walk == self.round
            && c.relics.kept != self.round
            && !c.powers.late
            && self.rules.extra.is_none()
    }
    /// A thrown weapon may have been the one with the stones.
    fn tide_stone(&self) -> Item {
        if self.pelt_walk() {
            Item::Pelt
        } else {
            self.stone(HERO, Family::Sapphire).unwrap_or(Item::Rain)
        }
    }
    /// The hero in control may walk after his attack. Whoever is held, bound or
    /// without a leg to stand on is asked for in `movable`.
    pub(in crate::gate) fn walks_on(&self) -> bool {
        self.phase == Phase::Player
            && self.after_attack()
            && !self.hero().condition.grounded(self.round)
            && self.remaining > 0.5
    }
    /// The attack is done. Keeps the turn open for the rest of the movement.
    pub(in crate::gate) fn walk_on(&mut self) -> bool {
        if !self.after_attack() {
            return false;
        }
        let before = std::mem::replace(&mut self.phase, Phase::Player);
        if !self.walks_on() || !self.movable() {
            self.phase = before;
            return false;
        }
        self.note = self.tide_note();
        let line = format!("{:.1} m left to walk", self.remaining / METRE);
        self.relic_log(HERO, self.tide_stone(), None, line);
        true
    }
    fn tide_note(&self) -> String {
        format!(
            "Walk on or end your turn with {}.",
            self.keys.hint(Bind::End)
        )
    }
    /// A walk has ended. After the attack the turn ends with the last of the
    /// movement. False when it was any other walk.
    pub(in crate::gate) fn walked_on(&mut self) -> bool {
        if self.phase != Phase::Player || self.sprint || !self.after_attack() {
            return false;
        }
        if self.walks_on() && self.movable() {
            self.note = self.tide_note();
        } else {
            self.end_turn();
        }
        true
    }
    /// The hero in control begins a turn of his own. Nothing of the last one
    /// stays.
    pub(in crate::gate) fn ebb(&mut self) {
        let own = &mut self.units[HERO].condition.relics.styles;
        (own.walk, own.dodge) = (0, 0);
    }

    /// Whether the hero in control keeps a Dodge if his turn ends here, or why
    /// not. Nothing while the style is not whole or he did not attack. Foes
    /// nobody sees do not count, the forecast would betray them.
    fn parting(&self) -> Option<Result<(), &'static str>> {
        if !self.after_attack() || !self.whole(HERO, Family::Sapphire) {
            return None;
        }
        let at = self.hero().at;
        let foes = || {
            let all = self.units.iter().enumerate().skip(self.team());
            all.filter(|(_, u)| u.engaged && u.alive() && !u.unseen())
        };
        let nearest = foes().min_by(|a, b| distance(at, a.1.at).total_cmp(&distance(at, b.1.at)));
        Some(
            if self.hero().condition.grounded(self.round) || self.rules.grip.is_some() {
                Err("Down or held. You keep no Dodge.")
            } else if foes().any(|(_, u)| u.f.conscious() && distance(at, u.at) <= CLEAR) {
                Err("A foe within 5 m. You keep no Dodge.")
            } else if self.relic_refusal(Plan::Guard(DODGE), None).is_some()
                || nearest.is_some_and(|(i, _)| self.kept_dodge(i, Attack::Strike).0 == 0)
            {
                Err("You cannot dodge now. You keep no Dodge.")
            } else {
                Ok(())
            },
        )
    }
    /// What the end of the turn brings, for its tooltip.
    pub(in crate::gate) fn parting_words(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.walks_on() && self.movable() {
            lines.push(format!(
                "You can still walk {:.1} m.",
                self.remaining / METRE
            ));
        }
        lines.extend(self.parting().map(|kept| match kept {
            Ok(()) => "You keep a Dodge for the next close blow.".into(),
            Err(why) => why.into(),
        }));
        lines
    }
    /// A Dodge kept at the end of the last own turn waits for this attack. It
    /// lets shots pass, and a guard the hero took himself comes first.
    fn keeps_dodge(&self, kind: Attack) -> bool {
        let c = &self.hero().condition;
        let kept = c.relics.styles.dodge;
        kept > 0
            && (kept == self.round || kept + 1 == self.round && !self.hero().acted)
            && self.guard == Defense::None
            && !kind.ranged()
            && kind != Attack::Crush
            && !c.prone
            && self.rules.grip.is_none()
    }
    /// Dice and difficulty of that Dodge.
    fn kept_dodge(&self, who: usize, kind: Attack) -> (u8, u8) {
        let mut f = self.defending(who, HERO, DODGE);
        f.mods.step = 2;
        if f.can_defend(DODGE, kind, self.profile(who)) {
            (f.defense_pool(DODGE), f.defense_difficulty(DODGE, kind))
        } else {
            (0, 0)
        }
    }
    /// The kept Dodge becomes the guard against this one blow.
    pub(in crate::gate) fn raise_kept(&mut self, kind: Attack) {
        if self.keeps_dodge(kind) {
            self.units[HERO].condition.relics.styles.dodge = 0;
            self.guard = DODGE;
            self.rules.guard_step = 2;
            self.rules.guarded = false;
            let stone = self.tide_stone();
            let line = "The kept Dodge meets the blow";
            self.relic_log(HERO, stone, None, line.into());
        }
    }
    /// What the hero has against the blow that is coming if he takes it as it is.
    pub(in crate::gate) fn kept_words(&self) -> Option<String> {
        let (who, kind) = (self.current(), self.maneuver());
        let waits = self.phase == Phase::React && self.keeps_dodge(kind);
        waits.then(|| match self.kept_dodge(who, kind) {
            (0, _) => "The Dodge you kept does not help against it.".into(),
            (n, at) => format!("The Dodge you kept meets it. {n} dice at {at}."),
        })
    }
}
