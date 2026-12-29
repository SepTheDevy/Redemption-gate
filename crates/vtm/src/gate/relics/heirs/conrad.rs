//! The Hand of Conrad, the heirloom of Wilhem. It trades blow for blow.
use super::*;

pub(super) const STORY: Story = Story {
    called: "Conrad's Hand",
    steps: [
        Card {
            cue: "When a foe strikes at you first",
            result: "Take the blow and strike back at once",
            rule: "When a foe strikes at you up close before you have acted, you may trade blows: take \
            the blow without a defence and strike back at once. It cannot defend.",
            price: "This uses your action.",
        },
        Card {
            cue: "When a foe strikes at you first",
            result: "Your blow lands first, and a foe that falls never strikes",
            rule: "When a foe strikes at you up close before you have acted, you may trade blows: take \
            the blow without a defence and strike back at once. It cannot defend. Your blow \
            lands first. A foe that falls never finishes its own.",
            price: "This uses your action.",
        },
    ],
    deed: "trade blows and still stand",
    needs: 3,
    grown: "Your blow now lands first.",
};

pub(in crate::gate::relics) struct Conrad;
impl Part for Conrad {
    fn guards(&self, g: &mut Gate) {
        g.units[HERO].condition.relics.heirs.conrad.offered = None;
    }

    fn turn_over(&self, g: &mut Gate, _: usize, _: Turn) {
        for u in &mut g.units {
            u.condition.relics.heirs.conrad.offered = None;
        }
    }
}

/// Two ordinary impacts, never a new initiative. An exchange in motion is
/// not a save point. A pending question, however, must survive a reload.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Exchange {
    #[default]
    None,
    WielderFirst,
    FoeFirst,
    LastBlow,
}

impl Gate {
    fn conrad_ready(&self, h: &Handle, foe: usize) -> bool {
        let u = self.hero();
        self.relic(HERO, Item::Conrad)
            && !u.acted
            && !u.condition.prone
            && !self.held(HERO)
            && u.condition.dazed != self.round
            && self.rules.grip.is_none()
            && self.rules.extra.is_none()
            && self.rules.enemy_ambush.is_none()
            && self.rules.surprise.is_none()
            && self.guard == Defense::None
            && !self.campaign.bag.ranged
            && self
                .offense(HERO, Attack::Strike, foe)
                .attack_pool(Attack::Strike)
                > 0
            && self.can_hit(h, HERO, foe, Attack::Strike)
    }

    pub(in crate::gate) fn offer_trade(&mut self, h: &Handle, foe: usize, k: Attack) -> bool {
        let able = !k.ranged()
            && !matches!(k, Attack::Hold | Attack::Clinch | Attack::Crush)
            && self.conrad_ready(h, foe);
        self.units[HERO].condition.relics.heirs.conrad.offered =
            able.then_some(self.units[foe].key);
        able
    }

    pub(in crate::gate) fn trade_prompt(&self) -> Option<&'static str> {
        let offered = self.hero().condition.relics.heirs.conrad.offered?;
        if self.phase != Phase::React || offered != self.units[self.current()].key {
            return None;
        }
        let f = self.profile(HERO);
        Some(if f.health().saturating_sub(f.wounds) <= f.boxes(2) {
            "Defend, or trade blows. One more wound may fell you."
        } else {
            "Defend, or trade blows."
        })
    }

    pub(in crate::gate) fn trading_blows(&self) -> bool {
        self.hero().condition.relics.heirs.conrad.exchange != Exchange::None
    }

    pub(in crate::gate) fn begin_trade(&mut self, h: &Handle) -> bool {
        if self.trade_prompt().is_none() {
            return false;
        }
        let foe = self.current();
        self.units[HERO].condition.relics.heirs.conrad.offered = None;
        if !self.conrad_ready(h, foe) {
            return false;
        }
        let first = self.grown(Item::Conrad);
        self.units[HERO].condition.relics.heirs.conrad.exchange = if first {
            Exchange::WielderFirst
        } else {
            Exchange::FoeFirst
        };
        self.log(format!(
            "Conrad's Hand. {} trades blows with {}.",
            self.log_name(HERO),
            self.log_name(foe)
        ));
        if first {
            self.conrad_strike(h, foe);
        } else {
            self.enemy_swing_at(h, HERO);
        }
        true
    }

    fn conrad_strike(&mut self, h: &Handle, foe: usize) {
        self.units[HERO].acted = true;
        self.units[HERO].condition.answered = self.round;
        self.armed = None;
        self.aim = None;
        self.rules.opening = None;
        self.rules.interrupt = true;
        self.swing(h, HERO, foe, Attack::Strike);
    }

    /// Apply damage before deciding if the second combatant can still act.
    pub(in crate::gate) fn finish_trade(&mut self, h: &Handle) -> bool {
        let foe = self.current();
        let stage = std::mem::take(&mut self.units[HERO].condition.relics.heirs.conrad.exchange);
        match stage {
            Exchange::FoeFirst => {
                if self.hero().alive() && self.units[foe].alive() && self.conrad_ready(h, foe) {
                    self.units[HERO].condition.relics.heirs.conrad.exchange = Exchange::LastBlow;
                    self.conrad_strike(h, foe);
                    return true;
                }
                return false;
            }
            Exchange::WielderFirst => {
                let u = &self.units[foe];
                if u.alive()
                    && !u.acted
                    && !u.condition.prone
                    && u.condition.dazed != self.round
                    && self.hero().alive()
                    && self.can_hit(h, foe, HERO, self.maneuver())
                {
                    self.units[HERO].condition.relics.heirs.conrad.exchange = Exchange::LastBlow;
                    self.enemy_swing_at(h, HERO);
                    return true;
                }
            }
            Exchange::LastBlow => (),
            Exchange::None => return false,
        }
        if self.hero().alive() && !self.hero().condition.prone {
            self.deed_done(HERO, Item::Conrad);
        }
        false
    }
}

/// What it remembers about one fighter until the fight ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    offered: Option<usize>,
    #[serde(skip)]
    exchange: Exchange,
}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        self.empty() || hero && round > 0 && self.exchange == Exchange::None
    }
}
