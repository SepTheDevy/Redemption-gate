//! The Sire's Finger, the heirloom of Serena. It marks the foe that will serve.
use super::*;

pub(super) const STORY: Story = Story {
    called: "The Sire's Finger",
    steps: [
        Card {
            cue: "When the marked foe falls first",
            result: "Its body gets up and fights for you",
            rule: "It points at the strongest foe that can rise. If that one falls first, its body gets \
            up and fights for you.",
            price: "If another falls first, it sleeps until the next fight.",
        },
        Card {
            cue: "When the marked foe falls first",
            result: "Its body fights for you and the nearest foe loses a turn",
            rule: "It points at the strongest foe that can rise. If that one falls first, its body gets \
            up and fights for you. When it gets up, the nearest other foe loses its next turn.",
            price: "If another falls first, it sleeps until the next fight.",
        },
    ],
    deed: "the marked body gets up",
    needs: 3,
    grown: "When the body gets up, the nearest other foe loses its next turn.",
};

pub(in crate::gate::relics) struct Finger;
impl Part for Finger {
    fn round(&self, g: &mut Gate) {
        if g.round != 1 || g.standing().take(2).count() < 2 {
            return;
        }
        let Some(i) = (0..g.team()).find(|&i| g.relic(i, Item::Finger)) else {
            return;
        };
        let target = g
            .standing()
            .filter(|&n| mortis::body(g.units[n].kind))
            .max_by_key(|&n| {
                let f = g.profile(n);
                (
                    u16::from(f.health()) + u16::from(Attack::Strike.soak_pool(g.profile(i), f)),
                    std::cmp::Reverse(n),
                )
            });
        if let Some(n) = target {
            g.units[i].condition.relics.heirs.finger.mark = Some(g.units[n].key);
            g.log(format!("The Sire's Finger points at {}.", g.log_name(n)));
        }
    }

    fn words(&self, g: &Gate, _: tactics::Plan, to: Option<usize>, out: &mut Vec<String>) {
        if to.is_some_and(|t| t >= g.team() && t < g.units.len() && g.finger_on(t)) {
            out.push("The finger points at this one.".into());
        }
    }
}

impl Gate {
    /// The finger points at this foe.
    pub(in crate::gate) fn finger_on(&self, foe: usize) -> bool {
        let key = Some(self.units[foe].key);
        (0..self.team()).any(|i| self.units[i].condition.relics.heirs.finger.mark == key)
    }
    /// Death, surrender and escape all settle the wager, even when it was
    /// someone else's attack. Only the marked body can become a servant.
    pub(in crate::gate) fn first_to_fall(&mut self, h: &Handle, key: usize, body: bool, at: Pos) {
        for i in 0..self.team() {
            let Some(mark) = self.units[i].condition.relics.heirs.finger.mark.take() else {
                continue;
            };
            if !body || mark != key || !self.relic(i, Item::Finger) || !self.raise_marked(h, key) {
                self.log("The Sire's Finger falls still.".into());
                continue;
            }
            self.units[i].condition.relics.heirs.finger.servant = Some(key);
            self.log("The marked body rises to fight for you.".into());
            if self.grown(Item::Finger) {
                let foe = self
                    .standing()
                    .filter(|&n| distance(self.units[n].at, at) <= 5. * METRE)
                    .min_by(|&a, &b| {
                        distance(self.units[a].at, at).total_cmp(&distance(self.units[b].at, at))
                    });
                if let Some(n) = foe {
                    self.rob(n, "recoils from the dead");
                }
            }
            self.deed_done(i, Item::Finger);
        }
    }

    pub(in crate::gate) fn borrowed_servant(&self, p: Person) -> Option<usize> {
        self.units
            .iter()
            .take(self.team())
            .find(|u| u.person == Some(p))
            .and_then(|u| u.condition.relics.heirs.finger.servant)
    }

    pub(in crate::gate) fn rest_marked(&mut self, h: &Handle) {
        for i in 0..self.team() {
            if let Some(key) = self.units[i].condition.relics.heirs.finger.servant.take() {
                self.lay_servant(h, key);
            }
        }
    }
}

/// What it remembers about one fighter until the fight ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    mark: Option<usize>,
    servant: Option<usize>,
}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, round: u32, hero: bool) -> bool {
        self.empty() || hero && round > 0 && self.mark.is_some() != self.servant.is_some()
    }
}
