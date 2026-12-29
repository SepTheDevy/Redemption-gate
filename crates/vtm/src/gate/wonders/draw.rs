//! Separate lanes leave all previous stat, quality, gem, curse and socket rolls intact.
use super::*;
use inventory::{District, forge::Writing};
#[cfg(test)]
mod tests;

/// How many triggers and gifts gear of editions 0 and 1 draws from. Its rules follow
/// from its mark and the length of these lists, so they stay as they are.
pub(super) const OLD_CUES: usize = Cue::Ambushed as usize + 1;
pub(super) const OLD_GIFTS: usize = Gift::Feast as usize;

impl Cue {
    fn fits(self, p: Piece) -> bool {
        use Cue::*;
        let s = p.item.slot();
        let melee = matches!(s, Some(Slot::Main | Slot::Off));
        let ranged = s == Some(Slot::Ranged);
        match self {
            Shot | Long => !melee,
            Grab | Kick | Punch | Fang => !melee && !ranged,
            Counter | Sweep | Great | Parry | Block => !ranged,
            _ => true,
        }
    }
}

impl Gift {
    pub(super) fn needs_foe(self) -> bool {
        matches!(
            self,
            Self::Flare
                | Self::Snag
                | Self::Fault
                | Self::Toll
                | Self::Jinx
                | Self::Check
                | Self::Recoil
                | Self::Daze
                | Self::Quench
                | Self::Scarlet
                | Self::Feast
                | Self::Borrow
                | Self::Vendetta
                | Self::Face
                | Self::Taunt
                | Self::Spread
        )
    }

    fn fits(self, p: Piece) -> bool {
        use Gift::*;
        let slot = p.item.slot();
        // Neither gift can turn a bruise into an aggravated wound.
        let blunt = matches!(p.item, Item::Hammer | Item::Staff | Item::Femur);
        match self {
            Sun => slot == Some(Slot::Main) && !blunt,
            Again => slot == Some(Slot::Main),
            Shale | Temper => slot != Some(Slot::Ranged),
            Brand => !blunt,
            // Nobody walks the mines beside him.
            Lead | Aid | Gifted | Rescue | Passage | Scarlet | Face | Relay | Taunt | Fade => {
                p.district != inventory::District::Mines
            }
            _ => true,
        }
    }

    fn takes(self, cue: Cue) -> bool {
        use Cue::*;
        if cue == Finish && self.needs_foe() {
            return false;
        }
        match self {
            Self::Sun => cue == Clean,
            Self::Again => matches!(
                cue,
                Touch | Clean | Cut | Great | Head | Ten | Charge | Behind | Narrow | Fresh
            ),
            Self::Twins => !matches!(cue, Finish | Duel),
            Self::Stitch | Self::Breath => cue != Pure,
            Self::Fault => cue != Break,
            // The diversion has already distracted that foe.
            Self::Daze => cue != Ruse,
            // Whoever is held or drunk from turns to nobody.
            Self::Face => !matches!(cue, Grab | Pinned | Fang),
            // It could not walk that far in one turn.
            Self::Taunt => !matches!(cue, Grab | Pinned | Fang | Long),
            // A turn can only be handed on inside the wearer's own.
            Self::Relay => {
                cue == Ruse || cue.side() == Side::Attack && !matches!(cue, Counter | Second)
            }
            // It takes a second foe.
            Self::Spread => cue != Duel,
            _ => true,
        }
    }
}

fn pick<T: Copy>(options: &[T], mut seed: u64, accepts: impl Fn(T) -> bool) -> T {
    // Every pool contains a legal fallback. Bound random rejection even on custom gear.
    for _ in 0..12 {
        let v = options[(seed % options.len() as u64) as usize];
        if accepts(v) {
            return v;
        }
        seed = mix(seed);
    }
    options
        .iter()
        .copied()
        .find(|&v| accepts(v))
        .expect("nonempty gear pool")
}

/// One of these, each as likely as the next.
fn deal<T: Copy>(options: impl Iterator<Item = T>, seed: u64) -> Option<T> {
    let all: Vec<T> = options.collect();
    let n = seed.checked_rem(all.len() as u64)?;
    Some(all[n as usize])
}

/// The gifts a stone of this colour can bring.
fn style(family: Family) -> [Gift; 5] {
    use Gift::*;
    match family {
        Family::Emerald => [Stitch, Aid, Set, Brace, Courage],
        Family::Ruby => [Edge, Again, Recoil, Check, Fault],
        Family::Sapphire => [Rush, Tempo, Rally, Vow, Lead],
        Family::Diamond => [Read, Breath, Shale, Brace, Flare],
        Family::Bloodstone => [Center, Snag, Again, Edge, Stitch],
    }
}

// From here to `old_line` stands what only gear since edition 2 draws from.
impl Item {
    /// What can wake a line on it: the list of its slot, then what this weapon adds.
    fn triggers(self) -> [&'static [Cue]; 2] {
        use Cue::*;
        let slot: &[Cue] = match self.slot() {
            None => &[],
            Some(Slot::Head) => &[
                First, Brink, Soak, Turn, Ambushed, Ranged, Steel, Draw, Brave, Head, Spend, Ruse,
                Wait, Start,
            ],
            Some(Slot::Neck) => &[
                Spend, Hurt, Brink, Ten, Undead, Mortal, Power, Ruse, Joined, Bleed, First, Pure,
                Finish, Fang,
            ],
            Some(Slot::Body) => &[
                Soak, Resist, Bruised, Bleed, Steel, Claws, Ranged, First, Brink, Brave, Ambushed,
                Twice, Hurt, Turn,
            ],
            Some(Slot::Hands) => &[
                Grab, Punch, Hand, Arm, Parry, Block, Counter, Pinned, Turn, Joined, Ten, Second,
                Clean,
            ],
            Some(Slot::Feet) => &[
                Kick, Sweep, Leg, Charge, Still, Dodge, Behind, Reel, Crowd, Turn, Start, Ambushed,
                Ranged, Draw,
            ],
            Some(Slot::Ring) => &[
                Ten, One, Spend, Narrow, Rebuff, Ruse, Wait, Power, Finish, Undead, Mortal, Duel,
                Last, Hurt, Draw,
            ],
            Some(Slot::Off) => &[
                Block, Soak, Turn, Twice, Ranged, Steel, Claws, First, Draw, Brave, Rebuff, Near,
                Ambushed, Counter,
            ],
            Some(Slot::Main) if self.two_hands() => &[
                Great, Crush, Sweep, Strong, Break, Crowd, Reel, Cut, Finish, Near, Clean, Duel,
                Leg,
            ],
            Some(Slot::Main) => &[
                Touch, Cut, Clean, Parry, Counter, Arm, Hand, Duel, Head, Fresh, Chase, Ten,
                Behind, Near, Charge, Rebuff,
            ],
            Some(Slot::Ranged) if self.gun().is_some() => &[
                Shot, Joined, Still, Crowd, Crush, Second, Chase, Leg, Arm, Ten, Start, Late,
                Rebuff,
            ],
            Some(Slot::Ranged) => &[
                Shot, Long, Still, Fresh, Clean, Head, Heart, Wait, Joined, Ten, Eye, Leg, Pure,
                Start, Chase,
            ],
        };
        let own: &[Cue] = match self {
            Item::Staff => &[Twice, Parry],
            // The second blade of a pair is this same item.
            Item::Dagger => &[Gap, Eye, Heart, Pinned, Second],
            Item::Spear => &[Wait, Pinned],
            Item::Shotgun | Item::AutoShotgun => &[Near],
            Item::Rifle | Item::Assault => &[Long],
            _ => &[],
        };
        [slot, own]
    }
}

impl Cue {
    /// Whether the foes and friends of this region ever give the occasion.
    fn happens(self, region: District) -> bool {
        use {Cue::*, District::*};
        match self {
            Break | Gap => matches!(region, Mines | Castle),
            // Nobody walks the mines beside him, and he is still mortal there.
            Fang | Power | Joined | Pinned | Ruse => region != Mines,
            // Down there it is all claws and teeth.
            Steel => region != Mines,
            Ranged => !matches!(region, Mines | Castle),
            // The watch of Prague is mortal, but it never joins a fight. Nobody
            // else there wears armour.
            Mortal => matches!(region, Vienna | London),
            Strong => matches!(region, Mines | Vienna | Castle),
            _ => true,
        }
    }
}

impl Gift {
    /// Whether the foes of this region ever let it do anything.
    fn serves(self, region: District) -> bool {
        use District::*;
        match self {
            Self::Fault => matches!(region, Mines | Vienna | Castle),
            // No wound is aggravated to a mortal.
            Self::Halo => region != Mines,
            Self::Shell => !matches!(region, Mines | Castle),
            _ => true,
        }
    }
}

impl Piece {
    fn cues(self) -> impl Iterator<Item = Cue> {
        self.item
            .triggers()
            .into_iter()
            .flatten()
            .copied()
            .filter(move |&c| c.fits(self) && c.happens(self.district) && !self.torn_by(c))
    }
    /// Whether a blow that wakes this trigger always breaks the coat as well.
    /// Two damage are enough for the lightest one, and a bruise has to be that
    /// strong to hurt somebody of the blood.
    fn torn_by(self, cue: Cue) -> bool {
        self.item.class() == 1
            && (cue == Cue::Resist || cue == Cue::Bruised && self.district != District::Mines)
    }

    /// Whether this gift can follow this trigger here. Some foes who give the
    /// occasion have nothing that the gift could take.
    fn joins(self, cue: Cue, gift: Gift) -> bool {
        use {Cue::*, District::*};
        gift.takes(cue)
            && !match gift {
                Gift::Knit => self.district == Mines && cue == Pure,
                // Neither the dead nor the armed of these regions wear armour.
                Gift::Fault => match self.district {
                    Mines => cue == Undead,
                    Castle => matches!(cue, Undead | Steel),
                    Vienna => matches!(cue, Claws | Ranged),
                    _ => false,
                },
                // Only bones shoot in Prague.
                Gift::Scarlet => self.district == Prague && cue == Ranged,
                _ => false,
            }
    }
    /// The gifts that can follow this trigger on this piece.
    fn gifts(self, wonder: bool, cue: Cue) -> impl Iterator<Item = Gift> {
        self.kinds(wonder).filter(move |&g| self.joins(cue, g))
    }
    fn kinds(self, wonder: bool) -> impl Iterator<Item = Gift> {
        Gift::ALL.iter().copied().filter(move |g| {
            !g.bond() && g.rare() == wonder && g.fits(self) && g.serves(self.district)
        })
    }

    /// The spheres of the region where it was found come up three times as often.
    fn favoured(self, gifts: impl Iterator<Item = Gift>, seed: u64) -> Option<Gift> {
        let home = self.district.spheres();
        let weigh = |g: Gift| if home.contains(&g.sphere()) { 3 } else { 1 };
        deal(gifts.flat_map(|g| std::iter::repeat_n(g, weigh(g))), seed)
    }

    fn line(self, wonder: bool, seed: u64) -> Option<Rule> {
        let cues = self
            .cues()
            .filter(|&c| self.gifts(wonder, c).next().is_some());
        let cue = deal(cues, mix(seed ^ 1))?;
        let gift = self.favoured(self.gifts(wonder, cue), mix(seed ^ 2))?;
        Some(Rule { cue, gift })
    }

    /// What a gift makes easier in the round after it.
    fn links(self, gift: Gift) -> &'static [Cue] {
        use {Cue::*, Gift::*};
        match gift {
            Edge => &[Crush, Finish],
            Rush => &[Charge, Behind],
            Shale => &[Block, Parry, Turn, Counter],
            Vow => &[Dodge, Turn],
            Read => &[Head, Leg, Arm, Hand, Heart, Eye],
            // It wards after the soak, so a blow it stops was never soaked whole.
            Brace => &[Steel, Ranged, Claws],
            Check if self.item.slot() == Some(Slot::Ranged) => &[Still, Long],
            Breath => &[Hurt],
            Fault if matches!(self.district, District::Mines | District::Castle) => &[Crush],
            Flare => &[Clean, Joined],
            Recoil => &[Turn, Clean],
            Taunt => &[Block, Parry, Counter, Turn, Steel, Twice, Dodge],
            Fade => &[Behind, Joined],
            Face | Lead => &[Joined],
            Daze => &[Clean],
            Veil => &[Turn, Block, Parry, Dodge],
            Hound => &[Chase, Clean],
            Echo => &[Turn, Counter, Block, Parry, Dodge],
            Return => &[Clean, Hurt],
            Twins => &[Turn, Crowd],
            _ => &[],
        }
    }
    /// The triggers that can wake the first line of a pair that ends on `end`.
    fn openings(self, gift: Gift, end: Cue) -> impl Iterator<Item = Cue> {
        self.cues().filter(move |&c| {
            c != end
                && self.joins(c, gift)
                // Whoever wounds the last foe has nobody left to kill afterwards.
                && !matches!((c, end), (Cue::Duel, Cue::Finish) | (Cue::Pure, Cue::Hurt))
        })
    }
    /// The gifts that can end a pair. Two of them would need something to clear.
    fn prizes(self, gift: Gift, end: Cue, wonder: bool) -> impl Iterator<Item = Gift> {
        self.gifts(wonder, end)
            .filter(move |&g| g != gift && !matches!(g, Gift::Set | Gift::Courage))
    }
    /// The triggers on which this gift can hand over to a second line.
    fn ends(self, gift: Gift, wonder: bool) -> impl Iterator<Item = Cue> {
        self.cues().filter(move |&end| {
            self.links(gift).contains(&end)
                && self.openings(gift, end).next().is_some()
                && self.prizes(gift, end, wonder).next().is_some()
        })
    }
    /// The gifts that can start a pair which ends on a gift of the other kind.
    fn openers(self, wonder: bool, prize: bool) -> impl Iterator<Item = Gift> {
        self.kinds(wonder)
            .filter(move |&g| self.ends(g, prize).next().is_some())
    }

    /// Two lines over two rounds. The first one helps the second to its trigger.
    fn pair(self, wonder: bool, seed: u64) -> Option<[Rule; 2]> {
        let [gift, end, start, prize] = [1, 2, 3, 4].map(|n| mix(seed ^ n));
        let early = wonder && seed.is_multiple_of(2) && self.openers(true, false).next().is_some();
        let late = wonder && !early;
        let gift = self.favoured(self.openers(early, late), gift)?;
        let end = deal(self.ends(gift, late), end)?;
        let start = deal(self.openings(gift, end), start)?;
        let prize = self.favoured(self.prizes(gift, end, late), prize)?;
        let rule = |cue, gift| Rule { cue, gift };
        Some([rule(start, gift), rule(end, prize)])
    }

    fn written(self) -> [Option<Rule>; 2] {
        if self.edition < 2 {
            return [self.old_line(), None];
        }
        if self.item.slot().is_none() || self.item.relic() || self.bargain().is_some() {
            return [None; 2];
        }
        let seed = mix(self.mark ^ 0x22_7a11_5e0d);
        let one = |wonder| [self.line(wonder, seed), None];
        match self.writing() {
            Writing::Nothing => [None; 2],
            Writing::Line { wonder } => one(wonder),
            Writing::Pair { wonder } => self
                .pair(wonder, seed)
                .map_or_else(|| one(wonder), |lines| lines.map(Some)),
        }
    }

    /// The lines written on the piece itself. Of a pair the first one helps the
    /// second. They follow from the mark of this exact copy, even through a trade.
    pub(in crate::gate) fn inscriptions(self) -> impl Iterator<Item = Rule> {
        self.written().into_iter().flatten()
    }
    /// The first of them.
    pub(in crate::gate) fn inscription(self) -> Option<Rule> {
        self.inscriptions().next()
    }
    /// Whether two lines on it belong together.
    pub(in crate::gate) fn paired(self) -> bool {
        self.written()[1].is_some()
    }
}

impl Piece {
    fn keyed(self, gift: Gift, seed: u64) -> Rule {
        use Cue::*;
        let common = match self.item.slot() {
            Some(Slot::Main | Slot::Off) => [Touch, Near, Charge, Clean, Cut, Great, Chase, Ten],
            Some(Slot::Ranged) => [Shot, Touch, Still, Clean, Long, Ten, Fresh, Chase],
            _ => [First, Soak, Dodge, Pure, Cut, Brave, Hurt, Touch],
        };
        let pool = if gift == Gift::Sun {
            &[Clean][..]
        } else if gift == Gift::Again && seed.is_multiple_of(2) {
            &[Touch][..]
        } else if seed % 4 == 1 {
            &common[..]
        } else {
            &Cue::ALL[..OLD_CUES]
        };
        let cue = pick(pool, mix(seed ^ 0x7dc0), |c| c.fits(self) && gift.takes(c));
        Rule { cue, gift }
    }

    /// The line of gear from before edition 2.
    fn old_line(self) -> Option<Rule> {
        self.item.slot()?;
        // A named relic has its own rule and no hidden technique beside it.
        if self.item.relic() {
            return None;
        }
        let seed = mix(self.mark ^ 0x7740_f93e);
        let roll = seed % 1000;
        if roll >= 380 {
            return None;
        }
        let arcane = roll < 7 + 4 * u64::from(self.district.tier());
        let force = mix(seed ^ 0xf104);
        let gift = if arcane
            && Gift::Sun.fits(self)
            && (force.is_multiple_of(5) || self.item == Item::Axe && force.is_multiple_of(2))
        {
            Gift::Sun
        } else if !arcane && Gift::Again.fits(self) && force.is_multiple_of(9) {
            Gift::Again
        } else {
            pick(&Gift::ALL[..OLD_GIFTS], mix(seed ^ 0x6ad2), |g| {
                g.rare() == arcane && g.fits(self)
            })
        };
        Some(self.keyed(gift, mix(seed ^ 0xbaad)))
    }

    /// The hue favours a style. Set the same cut into different pieces for different triggers.
    pub(in crate::gate) fn setting(self, stone: Item) -> Option<Rule> {
        let cut = stone.cut()?;
        if !cut.fits(self.item) {
            return None;
        }
        let group = style(cut.family);
        let seed = mix(stone as u64 ^ 0x6ab4);
        let host = mix(self.mark ^ seed ^ 0x35bb);
        let own = self.written().map(|line| line.map(|r| r.gift));
        let free = |g: Gift| g.fits(self) && !own.contains(&Some(g));
        if self.edition < 2 {
            return Some(self.keyed(pick(&group, seed, free), host));
        }
        // Two lines never use up a whole group, so every cut finds a gift.
        let cues = |g: Gift| self.cues().filter(move |&c| self.joins(c, g));
        let gift = pick(&group, seed, |g| {
            free(g) && g.serves(self.district) && cues(g).next().is_some()
        });
        let cue = deal(cues(gift), host)?;
        Some(Rule { cue, gift })
    }

    pub(in crate::gate) fn rules(self) -> impl Iterator<Item = (Option<Item>, Rule)> {
        self.inscriptions()
            .chain(self.bond())
            .map(|r| (None, r))
            .chain(
                self.stones
                    .into_iter()
                    .flatten()
                    .filter_map(move |stone| Some((Some(stone), self.setting(stone)?))),
            )
    }
}

// The first two occupied sockets are visible and reversible. Reordering
// a pair never changes its meaning, and a third stone never hides it.
impl Piece {
    pub(in crate::gate) fn bond(self) -> Option<Rule> {
        let mut cuts = self.stones.into_iter().flatten().filter_map(Item::cut);
        let a = cuts.next()?;
        let b = cuts.next()?;
        if !a.cursed() && !b.cursed() {
            return None;
        }
        use Family::*;
        use Gift::*;
        let pair = (a.family, b.family);
        let (cue, gift) = match pair {
            (Emerald, Ruby) | (Ruby, Emerald) => (Cue::Clean, Feast),
            (Emerald, Sapphire) | (Sapphire, Emerald) => (Cue::Dodge, Spring),
            (Emerald, Diamond) | (Diamond, Emerald) => (Cue::Brink, Root),
            (Emerald, Bloodstone) | (Bloodstone, Emerald) => (Cue::Finish, Knell),
            (Ruby, Sapphire) | (Sapphire, Ruby) => (Cue::Duel, Duelist),
            (Ruby, Diamond) | (Diamond, Ruby) => (Cue::Strong, Hammerfall),
            (Ruby, Bloodstone) | (Bloodstone, Ruby) => (Cue::Bleed, Ash),
            (Sapphire, Diamond) | (Diamond, Sapphire) => (Cue::Turn, Borrow),
            (Sapphire, Bloodstone) | (Bloodstone, Sapphire) => (Cue::Rebuff, Vendetta),
            (Diamond, Bloodstone) | (Bloodstone, Diamond) => (Cue::Soak, Mercy),
            _ => return None,
        };
        Some(Rule { cue, gift })
    }

    pub(in crate::gate) fn next_bond(mut self, gem: Item) -> Option<Rule> {
        if self.bond().is_some() || self.stones.contains(&Some(gem)) || !gem.cut()?.fits(self.item)
        {
            return None;
        }
        *self.stones[..self.slots as usize]
            .iter_mut()
            .find(|s| s.is_none())? = Some(gem);
        self.bond()
    }
}
