//! The Warren Hood, the heirloom of Samuel. He begins a fight unseen.
use super::*;

pub(super) const STORY: Story = Story {
    called: "The Warren Hood",
    steps: [
        Card {
            cue: "When a fight begins",
            result: "You are unseen, and your first blow meets no defence",
            rule: "If a fight begins and another hero is seen, you begin it unseen. Your first blow \
            from hiding cannot be defended.",
            price: "",
        },
        Card {
            cue: "When a fight begins",
            result: "You are unseen, and a kill can keep you so",
            rule: "If a fight begins and another hero is seen, you begin it unseen. Your first blow \
            from hiding cannot be defended. After a kill you stay unseen when no other foe is \
            within 3 m of you.",
            price: "",
        },
    ],
    deed: "fell a foe with a blow from hiding",
    needs: 3,
    grown: "After a kill you now stay unseen when no other foe is within 3 m of you.",
};

pub(in crate::gate::relics) struct Hood;
impl Part for Hood {
    fn round(&self, g: &mut Gate) {
        if g.round != 1 {
            return;
        }
        for i in 0..g.team() {
            if !g.relic(i, Item::Hood) || g.rules_of(i).enemy_ambush.is_some() {
                continue;
            }
            if (0..g.team())
                .any(|j| i != j && g.units[j].alive() && g.units[j].thought().hidden.is_none())
            {
                g.draw_hood(i);
            }
        }
    }
    fn settled(&self, g: &mut Gate, _: &Handle, b: &Blow) {
        let i = b.who;
        if i >= g.team() || !std::mem::take(&mut g.units[i].condition.relics.heirs.hood.striking) {
            return;
        }
        if b.killed && !b.s.counter && b.to >= g.team() && g.relic(i, Item::Hood) {
            let alone = !g
                .standing()
                .any(|n| distance(g.units[i].at, g.units[n].at) <= 3. * METRE);
            if alone && g.grown(Item::Hood) {
                g.draw_hood(i);
            }
            g.deed_done(i, Item::Hood);
        }
    }
    fn words(&self, g: &Gate, p: tactics::Plan, _: Option<usize>, out: &mut Vec<String>) {
        if g.hooded(HERO) && matches!(p, tactics::Plan::Single(_)) {
            out.push("The Warren Hood. This attack cannot be defended.".into());
        }
    }
}

impl Gate {
    fn draw_hood(&mut self, i: usize) {
        let who = self.called(i);
        self.units[i].thought_mut().hidden = Some(who);
        self.units[i].condition.relics.heirs.hood.hidden = true;
        self.log(format!("The Warren Hood hides {}.", who.name()));
    }
    pub(in crate::gate) fn hooded(&self, i: usize) -> bool {
        let m = &self.units[i].condition.relics.heirs.hood;
        self.relic(i, Item::Hood)
            && (m.striking || m.hidden && self.units[i].thought().hidden.is_some())
    }
    pub(in crate::gate) fn strike_from_shadows(&mut self, i: usize) {
        if i < self.team() {
            let striking = self.hooded(i);
            self.units[i].condition.relics.heirs.hood = Memory {
                hidden: false,
                striking,
            };
        }
    }
}

/// What it remembers about one fighter until the fight ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    hidden: bool,
    striking: bool,
}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, _round: u32, hero: bool) -> bool {
        self.empty() || hero && !(self.hidden && self.striking)
    }
}
