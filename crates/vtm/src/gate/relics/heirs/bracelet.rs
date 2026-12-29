//! Lily's Silver Bracelet, her heirloom and an old item. She strikes with her
//! friends.
use super::*;

pub(super) const STORY: Story = Story {
    called: "Lily's Bracelet",
    steps: [
        Card {
            cue: "When an ally wounds a foe",
            result: "Strike it too when the round ends, once a round",
            rule: "Once a round, when an ally wounds a foe within your reach, you strike it too when \
            the round ends.",
            price: "The strike costs what a second action costs.",
        },
        Card {
            cue: "When an ally wounds a foe",
            result: "Strike it too when the round ends. It is off balance",
            rule: "Once a round, when an ally wounds a foe within your reach, you strike it too when \
            the round ends. If your strike wounds it too, it is off balance.",
            price: "The strike costs what a second action costs.",
        },
    ],
    deed: "wound a foe with this strike",
    needs: 5,
    grown: "A foe your strike wounds is now off balance.",
};

pub(in crate::gate::relics) struct Bracelet;
impl Part for Bracelet {
    fn settled(&self, g: &mut Gate, h: &Handle, b: &Blow) {
        if b.s.lost == 0 || !b.stays || b.victim() < g.team() {
            return;
        }
        let target = b.victim();
        let from = if b.s.counter { b.to } else { b.who };
        if from >= g.team() {
            return;
        }
        if b.by == Some(Item::Bracelet) && !b.s.counter {
            if g.grown(Item::Bracelet) && g.units[target].alive() {
                g.units[target].condition.unbalance(g.round);
                g.log(format!(
                    "Silver bracelet. {} is off balance.",
                    g.log_name(target)
                ));
            }
            g.deed_done(from, Item::Bracelet);
        }
        if !g.units[target].alive() {
            return;
        }
        for i in 0..g.team() {
            let u = &g.units[i];
            if i != from
                && g.relic(i, Item::Bracelet)
                && !g.held(i)
                && !u.condition.prone
                && u.condition.dazed != g.round
                && g.can_hit(h, i, target, Attack::Strike)
                && g.earn(i, Item::Bracelet, target, true)
            {
                g.log(format!(
                    "Silver bracelet. {} will strike {} at the end of the round.",
                    g.log_name(i),
                    g.log_name(target)
                ));
            }
        }
    }
}

/// What it remembers about one fighter until the fight ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, _round: u32, _hero: bool) -> bool {
        true
    }
}
