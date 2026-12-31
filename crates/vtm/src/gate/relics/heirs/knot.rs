//! Anezka's Knot, the heirloom of Christof. It binds one foe to him.
use super::*;

pub(super) const STORY: Story = Story {
    called: "Anezka's Knot",
    steps: [
        Card {
            cue: "On your first attack in a fight",
            result: "That foe is sworn to you and goes for you alone",
            rule: "The first foe you attack in a fight is sworn to you. It goes for you alone while it \
            can reach you.",
            price: "2 dice fewer against anyone else until it falls.",
        },
        Card {
            cue: "On your first attack in a fight",
            result: "That foe goes for you alone. When it falls, the next one",
            rule: "The first foe you attack in a fight is sworn to you. It goes for you alone while it \
            can reach you. When it falls, the next foe you attack takes its place.",
            price: "2 dice fewer against anyone else until it falls.",
        },
    ],
    deed: "a sworn foe falls while Christof stands",
    needs: 5,
    grown: "When a sworn foe falls, the next foe you attack takes its place.",
};

pub(in crate::gate::relics) struct Knot;
impl Part for Knot {
    fn rolled(&self, g: &mut Gate, to: usize, k: Attack, _: bool) {
        if !g.swears(to, k) {
            return;
        }
        let name = g.log_name(to);
        let tag = g.units[to].key;
        g.units[HERO].condition.relics.heirs.knot = Memory {
            sworn: Some(tag),
            spent: true,
        };
        g.log(format!("{name} is sworn to Christof."));
    }

    fn dice(&self, g: &Gate, a: &Aimed, d: &mut Dice) {
        if a.who < g.team()
            && g.burdened(a.who, Item::Knot)
            && g.oath_foe(a.who).is_some_and(|i| i != a.to)
        {
            d.attack(STORY.called, -2);
        }
    }

    fn words(&self, g: &Gate, p: tactics::Plan, to: Option<usize>, out: &mut Vec<String>) {
        if let (tactics::Plan::Single(k), Some(t)) = (p, to)
            && g.swears(t, k)
        {
            out.push(format!("Swears {} to you.", g.log_name(t)));
        }
    }

    fn settled(&self, g: &mut Gate, _: &Handle, b: &Blow) {
        if b.killed && b.victim() >= g.team() {
            for i in 0..g.team() {
                if g.units[i].condition.relics.heirs.knot.sworn == Some(g.units[b.victim()].key) {
                    g.release_knot(i, true);
                }
            }
        }
    }

    fn turn_over(&self, g: &mut Gate, _: usize, _: Turn) {
        // A surrender, retreat or disappearance also ends the price.
        for i in 0..g.team() {
            if g.units[i].condition.relics.heirs.knot.sworn.is_some() && g.oath_foe(i).is_none() {
                let key = g.units[i].condition.relics.heirs.knot.sworn;
                let fell = g.units[g.team()..]
                    .iter()
                    .any(|u| Some(u.key) == key && !u.alive());
                g.release_knot(i, fell);
            }
        }
    }
}

impl Gate {
    fn swears(&self, to: usize, k: Attack) -> bool {
        let knot = &self.hero().condition.relics.heirs.knot;
        self.round > 0
            && to >= self.team()
            && self.units.get(to).is_some()
            && self.relic(HERO, Item::Knot)
            && !knot.spent
            && knot.sworn.is_none()
            && !matches!(k, Attack::Suppress | Attack::Feed(_))
            && !k.strafing()
    }

    fn release_knot(&mut self, i: usize, fell: bool) {
        let renew = self.grown(Item::Knot);
        let m = &mut self.units[i].condition.relics.heirs.knot;
        m.sworn = None;
        m.spent = !renew;
        if fell && self.deed_done(i, Item::Knot) && self.grown(Item::Knot) {
            self.units[i].condition.relics.heirs.knot.spent = false;
        }
    }

    /// The foe this hero has bound to himself, as long as it stands.
    pub(in crate::gate) fn oath_foe(&self, i: usize) -> Option<usize> {
        let key = self.units[i].condition.relics.heirs.knot.sworn?;
        self.standing()
            .find(|&n| self.units[n].key == key && self.giving_way(n).is_none())
    }

    pub(in crate::gate) fn sworn_to(&self, n: usize) -> Option<Person> {
        (0..self.team())
            .find(|&i| self.oath_foe(i) == Some(n) && self.relic(i, Item::Knot))
            .and_then(|i| self.units[i].person)
    }
}

/// What it remembers about one fighter until the fight ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::gate) struct Memory {
    /// Scene keys, unlike the order of the fighters, survive a change of lead.
    sworn: Option<usize>,
    spent: bool,
}

impl Memory {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }
    /// For a save, see `State::valid`.
    pub(super) fn valid(&self, _round: u32, hero: bool) -> bool {
        self.empty() || hero && self.spent
    }
}
