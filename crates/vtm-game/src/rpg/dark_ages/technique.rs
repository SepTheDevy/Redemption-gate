//! Optional scenario equipment. The same signed adjustment feeds previews,
//! declarations, opposed rolls and breakdowns. It never grants trait dots,
//! removes an action's difficulty cost or adds to damage or soak directly.
use super::parts::{Ledger, Tally};
use super::{Attack, Defense, Fighter, Location};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Technique {
    Weapon,
    Bow,
    Body,
    Called,
    Head,
    Gap,
    Throw,
    Grapple,
    Control,
    Great,
    Counter,
    Brawl,
    Follow,
    Dodge,
    Block,
    Parry,
}

impl Technique {
    fn gear(self) -> &'static str {
        match self {
            Self::Weapon => "Gear: Armed melee",
            Self::Bow => "Gear: Bow shots",
            Self::Body => "Gear: Body strikes",
            Self::Called => "Gear: Called shots",
            Self::Head => "Gear: Head or eye",
            Self::Gap => "Gear: Armour gaps",
            Self::Throw => "Gear: Thrown attacks",
            Self::Grapple => "Gear: Grappling",
            Self::Control => "Gear: Disarm and sweep",
            Self::Great => "Gear: Great Blow",
            Self::Counter => "Gear: Riposte",
            Self::Brawl => "Gear: Brawling",
            Self::Follow => "Gear: Follow-ups",
            Self::Dodge => "Gear: Dodge",
            Self::Block => "Gear: Block",
            Self::Parry => "Gear: Parry",
        }
    }
    fn attack(self, k: Attack, f: Fighter) -> bool {
        use Attack as A;
        match self {
            Self::Weapon => !k.ranged() && !k.unarmed(f.weapon),
            Self::Bow => k.bow(),
            Self::Body => matches!(k.aimed(), Some((_, Location::Body, false))),
            Self::Called => k.aimed().is_some_and(|(_, zone, _)| zone != Location::Body),
            Self::Head => k.hits_helmet(),
            Self::Gap => k.bypass(),
            Self::Throw => k.ranged() && !k.bow() && k.fire().is_none(),
            Self::Grapple => matches!(k, A::Clinch | A::Hold | A::Tackle),
            Self::Control => matches!(k, A::Disarm | A::Sweep),
            Self::Great => k == A::Great,
            Self::Counter => k == A::Riposte,
            Self::Brawl => k.unarmed(f.weapon),
            Self::Follow => f.mods.step >= 2,
            Self::Dodge | Self::Block | Self::Parry => false,
        }
    }
    fn defense(self, d: Defense) -> bool {
        matches!(
            (self, d),
            (Self::Dodge, Defense::Dodge(_))
                | (Self::Block, Defense::Block(_))
                | (Self::Parry, Defense::Parry(_))
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trade {
    pub dice: i8,
    pub gain: Technique,
    pub cost: Technique,
}

impl Fighter {
    fn gear_dice<L: Ledger>(
        self,
        matches: impl Fn(Technique) -> bool,
        t: &mut Tally<L>,
    ) -> (i8, i8) {
        // Keep the price of named equipment separate until all bonuses are capped.
        self.gear.iter().flatten().fold((0, 0), |(gain, cost), g| {
            let (more, less) = (
                i8::from(matches(g.gain)) * g.dice,
                i8::from(matches(g.cost)),
            );
            t.add(g.gain.gear(), more).less(g.cost.gear(), less);
            (gain + more, cost - less)
        })
    }
    pub fn attack_gear(self, k: Attack) -> i8 {
        self.attack_gear_in(k, &mut ())
    }
    /// Only attack properties take part in this preview. Damage, defense
    /// and other independent rolls have their own limits.
    pub fn attack_property(
        self,
        k: Attack,
        stat: super::Edge,
        rank: u8,
    ) -> Option<super::Contribution> {
        if k == Attack::Crush {
            return None;
        }
        let (gain, _) = self.gear_dice(|x| x.attack(k, self), &mut Tally::new(&mut ()));
        self.mods.kit.contribution(k, self, gain, stat, rank)
    }
    /// Breakdown of just the equipment on this attack, including the shared
    /// limit and the costs that still apply after it.
    pub fn attack_gear_in(self, k: Attack, book: &mut impl Ledger) -> i8 {
        let mut t = Tally::new(book);
        self.tell_attack_gear(k, &mut t);
        t.count() as i8
    }
    pub(super) fn tell_attack_gear<L: Ledger>(self, k: Attack, t: &mut Tally<L>) {
        if k != Attack::Crush {
            let other = self.gear_dice(|x| x.attack(k, self), t);
            self.mods.kit.attack(k, self, other, t);
        }
    }
    pub fn defense_gear(self, def: Defense) -> i8 {
        let mut book = ();
        let mut t = Tally::new(&mut book);
        self.tell_defense_gear(def, &mut t);
        t.count() as i8
    }
    pub(super) fn tell_defense_gear<L: Ledger>(self, def: Defense, t: &mut Tally<L>) {
        let other = self.gear_dice(|x| x.defense(def), t);
        self.mods.kit.defend(def, self, other, t);
    }
}
