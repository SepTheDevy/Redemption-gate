//! Optional campaign gear. The combat RNG is never consulted while inspecting gear.
//! Five pips guarantee a die. Each incomplete group is active on that many of
//! the next five rounds. A single saved round counter drives preview and play.
use super::parts::{Ledger, Tally};
use super::{Attack, Damage, Defense, Fighter, Location, Weapon};
use crate::rpg::firearms::Mode;
macro_rules! edges {
    ($($tag:ident => $text:literal),+ $(,)?)=>{
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Hash,serde::Serialize,serde::Deserialize)]
        pub enum Edge { $($tag),+ }
        impl Edge {
            pub const ALL:&[Self]=&[$(Self::$tag),+];
            pub fn label(self)->&'static str { match self { $(Self::$tag=>$text),+ } }
            /// The same line inside a sum.
            #[inline(always)] pub fn gear(self)->&'static str { match self { $(Self::$tag=>concat!("Gear: ",$text)),+ } }
        }
    }
}
edges! {
    Blade=>"Armed melee", Bow=>"Bow shots", Gun=>"Gunfire", Single=>"Single shots",
    Burst=>"Burst or spray", Body=>"Body strikes", Skull=>"Head or eye",
    Heart=>"Heart shots", Limb=>"Arm or hand", Knee=>"Leg shots", Gap=>"Armour gaps",
    Called=>"Called shots", Throw=>"Thrown attacks", Sweep=>"Sweep", Clinch=>"Grappling",
    Disarm=>"Disarm", Great=>"Great Blow", Counter=>"Riposte", Fists=>"Brawling",
    Feed=>"Bite or feed", Claws=>"Feral strikes", Follow=>"Follow-ups",
    Dodge=>"Dodge", Block=>"Block", Parry=>"Parry", Brace=>"Repeated defense",
    Stride=>"Move (m)", Quick=>"Initiative", Close=>"Within 3 m", Far=>"Beyond 10 m",
    Ambush=>"From surprise", Opening=>"First round", Quarry=>"Hurt target", Fresh=>"Unhurt target",
    Reprisal=>"Hurt attacker", Last=>"Half health or less", Surrounded=>"Outnumbered defense",
    Covered=>"Shots from cover", Sighted=>"Aimed shots", Duel=>"Full-health defense",
    Maul=>"Versus prone foes", Vigor=>"Unhurt attacker", Hunter=>"Versus vampires",
    Bone=>"Bone Path", Voice=>"Presence", Mind=>"Auspex & Obfuscate", Beast=>"Animalism",
    Sorcery=>"Blood sorcery", Light=>"Bashing soak", Heavy=>"Lethal soak", Shear=>"Weapon piercing",
    HeavyBlow=>"Great Blow damage", Return=>"Riposte damage", Arrow=>"Bow damage",
    Fangs=>"Bite damage", Crossfire=>"Gun damage", KillShot=>"Head damage",
    Tackle=>"Tackle", Kick=>"Kick", Pressure=>"Start a hold", BloodiedGuard=>"Hurt defense",
    FirstGuard=>"First round defense",
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kit {
    ranks: [i8; Edge::ALL.len()],
    pub beat: u8,
    pub first: bool,
    /// A reserved guard of the same turn has already answered an attack.
    pub again: bool,
    pub near: bool,
    pub far: bool,
    pub surprise: bool,
    pub aimed: bool,
    pub enemy_hurt: bool,
    pub enemy_prone: bool,
    pub enemy_vampire: bool,
    costs: [i8; Edge::ALL.len()],
}
impl Default for Kit {
    fn default() -> Self {
        Self::EMPTY
    }
}
/// How a property on an equipped item affects the attack being inspected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contribution {
    Counts,
    AtLimit,
    OffRound,
    Condition,
}

impl Kit {
    pub const EMPTY: Self = Self {
        ranks: [0; Edge::ALL.len()],
        beat: 0,
        first: false,
        again: false,
        near: false,
        far: false,
        surprise: false,
        aimed: false,
        enemy_hurt: false,
        enemy_prone: false,
        enemy_vampire: false,
        costs: [0; Edge::ALL.len()],
    };
    pub fn add(&mut self, stat: Edge, pips: i8) {
        let s = if pips < 0 {
            &mut self.costs[stat as usize]
        } else {
            &mut self.ranks[stat as usize]
        };
        *s = s.saturating_add(pips);
    }
    pub fn pips(self, stat: Edge) -> i8 {
        self.ranks[stat as usize] + self.costs[stat as usize]
    }
    /// Spacing two steps apart avoids making all partial lines dormant at once.
    pub fn active(beat: u8, stat: Edge, rank: u8) -> bool {
        (beat % 5 * 2 + (stat as u8) % 5) % 5 < rank
    }
    fn amount(self, stat: Edge, n: i8) -> i8 {
        n / 5 + n.signum() * i8::from(Self::active(self.beat, stat, n.unsigned_abs() % 5))
    }
    pub fn value(self, stat: Edge) -> i8 {
        let mut book = ();
        let mut t = Tally::new(&mut book);
        self.tell_value(stat, &mut t);
        t.count() as i8
    }
    pub(super) fn tell_value<L: Ledger>(self, stat: Edge, t: &mut Tally<L>) {
        self.sum((0, 0), &[(stat, true)], 2, t);
    }
    // Apply the price *after* limiting benefits. A third bonus cannot
    // silently cancel the cost of a cursed stone or a heavy pair of boots.
    // `t` already holds what the trades of worn gear give and cost.
    #[inline]
    fn sum<L: Ledger>(
        self,
        (mut gain, mut cost): (i8, i8),
        tests: &[(Edge, bool)],
        limit: i8,
        t: &mut Tally<L>,
    ) {
        for &(stat, on) in tests {
            if !on {
                continue;
            }
            let (more, less) = (
                self.amount(stat, self.ranks[stat as usize]),
                self.amount(stat, self.costs[stat as usize]),
            );
            gain = gain.saturating_add(more);
            cost = cost.saturating_add(less);
            t.add(stat.gear(), i32::from(more) + i32::from(less));
        }
        let real = (gain.min(2) + cost).clamp(-2, 2).clamp(-limit, limit);
        t.add(
            "Gear limit",
            i32::from(real) - i32::from(gain) - i32::from(cost),
        );
    }
    pub(super) fn attack<L: Ledger>(
        self,
        k: Attack,
        f: Fighter,
        other: (i8, i8),
        t: &mut Tally<L>,
    ) {
        self.sum(other, self.attack_checks(k, f).as_ref(), 2, t);
    }

    // Attribute the capped pool in roll order. Matching dots are pooled
    // first. Count this particular line only if its dots add a die on this
    // beat. The curse's five extra dots stay on the item for that test.
    pub(super) fn contribution(
        self,
        k: Attack,
        f: Fighter,
        mut gain: i8,
        stat: Edge,
        rank: u8,
    ) -> Option<Contribution> {
        for &(edge, applies) in self.attack_checks(k, f).as_ref() {
            let pips = self.ranks[edge as usize];
            let dice = self.amount(edge, pips);
            if edge == stat {
                let without = self.amount(edge, (pips - rank.min(5) as i8).max(0));
                return Some(if !applies {
                    Contribution::Condition
                } else if dice == without {
                    Contribution::OffRound
                } else if gain.saturating_add(without) >= 2 {
                    Contribution::AtLimit
                } else {
                    Contribution::Counts
                });
            }
            if applies {
                gain = gain.saturating_add(dice);
            }
        }
        None
    }

    fn attack_checks(self, k: Attack, f: Fighter) -> impl AsRef<[(Edge, bool)]> {
        use Attack as A;
        use Edge::*;
        let zone = k.aimed().map(|(_, z, _)| z);
        let unarmed = k.unarmed(f.weapon);
        [
            (Blade, !k.ranged() && !unarmed),
            (Bow, k.bow()),
            (Gun, k.fire().is_some()),
            (Single, k.fire().is_some_and(|s| s.mode == Mode::Single)),
            (
                Burst,
                k.fire().is_some_and(|s| s.mode != Mode::Single) || k == A::Suppress,
            ),
            (Body, zone == Some(Location::Body) && !k.bypass()),
            (Skull, k.hits_helmet()),
            (Heart, zone == Some(Location::Heart)),
            (Limb, matches!(zone, Some(Location::Hand | Location::Arm))),
            (Knee, zone == Some(Location::Leg)),
            (Gap, k.bypass()),
            (Called, zone.is_some_and(|z| z != Location::Body)),
            (Throw, k.ranged() && !k.bow() && k.fire().is_none()),
            (Sweep, k == A::Sweep),
            (Clinch, matches!(k, A::Clinch | A::Hold | A::Tackle)),
            (Disarm, k == A::Disarm),
            (Great, k == A::Great),
            (Counter, k == A::Riposte),
            (Fists, unarmed && !k.ranged()),
            (Feed, matches!(k, A::Bite | A::Feed(_))),
            (Claws, f.weapon == Weapon::Feral && !k.ranged()),
            (Follow, f.mods.step >= 2),
            (Close, self.near),
            (Far, self.far && k.ranged()),
            (Ambush, self.surprise),
            (Opening, self.first),
            (Quarry, self.enemy_hurt),
            (Fresh, !self.enemy_hurt),
            (Reprisal, f.wounds > 0),
            (Last, f.wounds * 2 >= f.health()),
            (Vigor, f.wounds == 0),
            (Covered, k.ranged() && f.mods.cover > 0),
            (Sighted, k.ranged() && self.aimed),
            (Maul, self.enemy_prone),
            (Hunter, self.enemy_vampire),
            (Tackle, k == A::Tackle),
            (Kick, k == A::Kick),
            (Pressure, k == A::Hold),
        ]
    }
    pub(super) fn defend<L: Ledger>(
        self,
        d: Defense,
        f: Fighter,
        other: (i8, i8),
        t: &mut Tally<L>,
    ) {
        use Edge::*;
        let dodge = matches!(d, Defense::Dodge(_));
        let parry = matches!(d, Defense::Parry(_));
        let block = matches!(d, Defense::Block(_));
        let repeated = matches!(
            d,
            Defense::Dodge(1..) | Defense::Block(1..) | Defense::Parry(1..)
        );
        self.sum(
            other,
            &[
                (Dodge, dodge),
                (Parry, parry),
                (Block, block),
                (Brace, repeated || self.again),
                (Surrounded, f.outnumbered > 0),
                (Duel, f.wounds == 0),
                (BloodiedGuard, f.wounds > 0),
                (FirstGuard, self.first),
            ],
            2,
            t,
        );
    }
    pub fn damage(self, k: Attack) -> i8 {
        let mut book = ();
        let mut t = Tally::new(&mut book);
        self.tell_damage(k, &mut t);
        t.count() as i8
    }
    pub fn protection(self, dt: Damage) -> i8 {
        let mut book = ();
        let mut t = Tally::new(&mut book);
        self.tell_protection(dt, &mut t);
        t.count() as i8
    }
    pub(super) fn tell_damage<L: Ledger>(self, k: Attack, t: &mut Tally<L>) {
        use Edge::*;
        self.sum(
            (0, 0),
            &[
                (HeavyBlow, k == Attack::Great),
                (Return, k == Attack::Riposte),
                (Arrow, k.bow()),
                (Fangs, k == Attack::Bite),
                (Crossfire, k.fire().is_some()),
                (KillShot, k.hits_helmet()),
            ],
            1,
            t,
        );
    }
    pub(super) fn tell_protection<L: Ledger>(self, dt: Damage, t: &mut Tally<L>) {
        let stat = match dt {
            Damage::Bashing => Edge::Light,
            Damage::Lethal => Edge::Heavy,
            Damage::Aggravated => return,
        };
        self.sum((0, 0), &[(stat, true)], 1, t);
    }
}
