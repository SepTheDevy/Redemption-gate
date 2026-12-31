//! What a grid of items shows and in which order. Pure lists, no drawing.
use super::*;
use inventory::Piece;
use std::cmp::Reverse;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) enum Sort {
    #[default]
    Kind,
    Value,
    Weight,
    Newest,
    /// As the player laid them out by hand.
    Own,
}
impl Sort {
    pub const ALL: [Self; 5] = [
        Self::Kind,
        Self::Value,
        Self::Weight,
        Self::Newest,
        Self::Own,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Kind => "Kind",
            Self::Value => "Value",
            Self::Weight => "Weight",
            Self::Newest => "Newest",
            Self::Own => "By hand",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) enum Filter {
    #[default]
    All,
    Weapons,
    /// Everything worn that is not a weapon.
    Armour,
    Supplies,
    Writings,
    Other,
}
impl Filter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Weapons,
        Self::Armour,
        Self::Supplies,
        Self::Writings,
        Self::Other,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Weapons => "Weapons",
            Self::Armour => "Armour",
            Self::Supplies => "Supplies",
            Self::Writings => "Writings and quest",
            Self::Other => "Other",
        }
    }
    /// The one group a kind belongs to.
    pub fn of(i: Item) -> Self {
        use Item::*;
        match i {
            Blessed | Ainkurn => Self::Writings,
            _ if i.is_scroll() => Self::Writings,
            Minor | Elixir | Major | Remedy | Flask | Holy | Stake | Torch | Arrow => {
                Self::Supplies
            }
            _ if i.rounds() => Self::Supplies,
            _ => match i.slot() {
                Some(Slot::Main | Slot::Ranged) => Self::Weapons,
                Some(_) => Self::Armour,
                None => Self::Other,
            },
        }
    }
    /// The two blades of the story are found under weapons as well.
    pub fn shows(self, i: Item) -> bool {
        let weapon = matches!(i.slot(), Some(Slot::Main | Slot::Ranged));
        self == Self::All || self == Self::of(i) || self == Self::Weapons && weapon
    }
}

/// One field of a grid: an ordinary kind with its count, or one rolled copy.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Cell {
    pub pick: Pick,
    pub item: Item,
    pub n: u16,
    pub piece: Option<Piece>,
    /// One of these is worn, or is the dagger in the other hand.
    pub worn: bool,
    pub favourite: bool,
    pub ware: bool,
    pub new: bool,
    pub number: u32,
    pub price: Option<Price>,
    /// How many lots a merchant has left. None where there is only this one.
    pub left: Option<u8>,
}
impl Cell {
    pub fn key(&self) -> Key {
        self.pick.into()
    }
    /// How many lie here. A merchant sells them by the lot.
    pub fn held(&self) -> u16 {
        self.left.map_or(self.n, |lots| u16::from(lots) * self.n)
    }
    /// Tenths of a kilogram for the whole field.
    pub fn weight(&self) -> u32 {
        u32::from(self.item.weight()) * u32::from(self.n)
    }
    /// What the whole field is good for in silver, coins as well.
    pub fn value(&self) -> u32 {
        match (self.item, self.price) {
            (Item::Silver | Item::Gold, _) => self.worth() / 100 * u32::from(self.n),
            (_, Some(p)) => u32::from(p.paid(self.n)),
            (_, None) => 0,
        }
    }
    fn worth(&self) -> u32 {
        match (self.item, self.price) {
            (Item::Silver, _) => 100,
            (Item::Gold, _) => 2000,
            (_, Some(p)) => (p.each() * 100.) as u32,
            (_, None) => u32::MAX,
        }
    }
    /// Every word has to fit somewhere: name, text, quality, place, stones,
    /// or a plain word for the sort of thing it is. Words that stand together
    /// on the card count as one name, as in the armoury.
    pub fn found(&self, query: &str) -> bool {
        // An open bag asks for all it holds in every picture.
        if query.trim().is_empty() {
            return true;
        }
        let hay = plain_text(&format!(
            "{} {} {} {}",
            self.item.name(),
            self.item.note(),
            words(self.item),
            Filter::of(self.item).name(),
        ));
        // Both spellings find armour.
        let query = plain_text(query).replace("armor", "armour");
        let words = query.split_whitespace().collect::<Vec<_>>();
        self.fits(&words, &hay)
    }
    fn fits(&self, words: &[&str], hay: &str) -> bool {
        words.is_empty()
            || self.fit(words[0], hay) && self.fits(&words[1..], hay)
            || self.piece.is_some_and(|p| {
                (2..=words.len())
                    .any(|n| p.labelled(&words[..n].join(" ")) && self.fits(&words[n..], hay))
            })
    }
    fn fit(&self, word: &str, hay: &str) -> bool {
        hay.contains(word)
            || self.piece.is_some_and(|p| p.described(word))
            || match word {
                "favourite" | "favorite" => self.favourite,
                "ware" | "wares" => self.ware,
                "new" => self.new,
                "worn" | "equipped" => self.worn,
                _ => false,
            }
    }
}

fn plain_text(s: &str) -> String {
    let s = s.replace(['\'', '’'], "").to_lowercase();
    s.replace('-', " ")
}

/// Words a player would type that the name and the note do not hold.
fn words(i: Item) -> &'static str {
    use Item::*;
    match i {
        Minor | Elixir | Major => "potion heal healing health medicine",
        Remedy => "potion cure poison disease medicine",
        Flask => "blood drink bottle feed",
        Holy => "bottle throw blessed",
        Stake => "wood kill vampire",
        Torch => "light fire lamp",
        Arrow => "ammo ammunition bow",
        Silver | Gold => "money coin coins cash",
        Sword | Blessed | Ainkurn | Claymore => "weapon blade melee sword broadsword",
        Dagger => "weapon blade melee knife",
        Hammer | Mace | Staff => "weapon melee blunt",
        Spear | Halberd | Scythe | Axe => "weapon melee polearm",
        Bow => "weapon ranged",
        Pistol | HeavyPistol | Revolver | Magnum => "weapon gun ranged handgun firearm",
        Rifle | Assault => "weapon gun ranged firearm",
        Compact | Smg => "weapon gun ranged firearm machine",
        Shotgun | AutoShotgun => "weapon gun ranged firearm",
        Shield => "armor off hand",
        _ if i.rounds() => "ammo ammunition bullet bullets",
        _ if i.is_scroll() => "book read learn discipline",
        _ if i.is_stone() => "gem stone jewel socket",
        _ => match i.slot() {
            Some(Slot::Body) => "armor coat chest body",
            Some(Slot::Head) => "armor helmet hat head",
            Some(Slot::Hands) => "armor gloves hands jewelry",
            Some(Slot::Feet) => "armor boots shoes feet",
            Some(Slot::Neck) => "jewelry necklace amulet neck",
            Some(Slot::Ring) => "jewelry ring finger",
            _ => "",
        },
    }
}

impl Campaign {
    pub(in crate::gate) fn cell(
        &self,
        pick: Pick,
        item: Item,
        piece: Option<Piece>,
        worn: bool,
    ) -> Cell {
        let key = pick.into();
        let modern = self.modern_prices();
        Cell {
            pick,
            item,
            n: match pick {
                Pick::Kind(_, n) => n,
                Pick::Exact(_) => 1,
            },
            piece,
            worn,
            favourite: self.tags.favourite(key),
            ware: self.tags.ware(key),
            new: self.tags.unseen(key),
            number: self.tags.number(key),
            price: match &piece {
                Some(p) => price::of_piece(p, modern),
                None => price::plain(item, modern),
            },
            left: None,
        }
    }
    /// Everything a holder has, unsorted.
    pub(in crate::gate) fn cells(&self, h: Holder) -> Vec<Cell> {
        let own = self.pieces_in(h);
        let bag = match h {
            Holder::Person(p) => self.bag_of(p),
            _ => None,
        };
        let mut out = Vec::new();
        for &i in Item::ALL {
            let rolled = own.iter().filter(|p| p.item == i).count();
            let n = self.count_in(h, i).saturating_sub(rolled as u16);
            if n > 0 {
                let worn = bag.is_some_and(|b| holder::ordinary(b, i).1 < n);
                out.push(self.cell(Pick::Kind(i, n), i, None, worn));
            }
        }
        for &p in own {
            let held = bag.map_or(p.worn, |b| p.in_use(b));
            out.push(self.cell(Pick::Exact(p.mark), p.item, Some(p), held));
        }
        out
    }
    /// What the grid of this holder shows, in the order the player chose.
    pub(in crate::gate) fn grid(&self, h: Holder, filter: Filter, query: &str) -> Vec<Cell> {
        let mut v = self.cells(h);
        v.retain(|c| filter.shows(c.item) && c.found(query));
        sort(&mut v, self.tags.sort);
        if self.tags.sort == Sort::Own {
            v.sort_by_cached_key(|c| self.tags.place(c.key()));
        }
        v
    }
}

/// Equal things keep the order by kind, so a grid never jumps about.
pub(in crate::gate) fn sort(v: &mut [Cell], by: Sort) {
    v.sort_by_key(|c| {
        let group = Filter::ALL.iter().position(|&f| f == Filter::of(c.item));
        let slot = c.item.slot().map(|s| s as u8);
        let quality = c.piece.map_or(0, |p| 1 + p.quality as u8);
        (group, slot, c.item as usize, Reverse(quality), c.number)
    });
    match by {
        // What nobody has laid out yet follows by kind.
        Sort::Kind | Sort::Own => (),
        Sort::Value => v.sort_by_key(|c| Reverse(c.worth())),
        Sort::Weight => v.sort_by_key(|c| Reverse(c.weight())),
        Sort::Newest => v.sort_by_key(|c| Reverse(c.number)),
    }
}
