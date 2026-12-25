//! Separate lanes leave all previous stat, quality, gem, curse and socket rolls intact.
use super::*;

/// How many triggers and gifts gear of edition 0 draws from. Its rules follow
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

    /// The original piece mark travels with this exact copy, even through a trade.
    /// The lines written on the piece itself. The first one is the old draw.
    pub(in crate::gate) fn inscriptions(self) -> impl Iterator<Item = Rule> {
        self.inscription().into_iter()
    }
    pub(in crate::gate) fn inscription(self) -> Option<Rule> {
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
        use Gift::*;
        let group = match cut.family {
            Family::Emerald => [Stitch, Aid, Set, Brace, Courage],
            Family::Ruby => [Edge, Again, Recoil, Check, Fault],
            Family::Sapphire => [Rush, Tempo, Rally, Vow, Lead],
            Family::Diamond => [Read, Breath, Shale, Brace, Flare],
            Family::Bloodstone => [Center, Snag, Again, Edge, Stitch],
        };
        let seed = mix(stone as u64 ^ 0x6ab4);
        let host = mix(self.mark ^ seed ^ 0x35bb);
        let innate = self.inscription().map(|r| r.gift);
        let gift = pick(&group, seed, |g| g.fits(self) && Some(g) != innate);
        Some(self.keyed(gift, host))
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
