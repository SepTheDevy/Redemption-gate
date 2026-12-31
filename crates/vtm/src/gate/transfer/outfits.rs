//! Outfits: what somebody wore and held, kept under three marks for every
//! person. An outfit only names things. They may have been sold, given away or
//! broken since, so each of them is looked for again when it goes on.
use super::*;
use inventory::Bag;
use serde::Deserializer;

/// So many for every person, and what stands on their medals.
pub(in crate::gate) const OUTFITS: usize = 3;
pub(in crate::gate) const NUMERALS: [&str; OUTFITS] = ["I", "II", "III"];

/// The hands come last, the blade before what is held beside it.
const ORDER: [Slot; 9] = [
    Slot::Head,
    Slot::Neck,
    Slot::Body,
    Slot::Hands,
    Slot::Feet,
    Slot::Ring,
    Slot::Ranged,
    Slot::Main,
    Slot::Off,
];

/// One thing of an outfit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) struct Part {
    pub item: Item,
    /// The mark of a rolled copy, 0 for an ordinary one.
    #[serde(default)]
    pub mark: u64,
}
impl Part {
    /// The copy of this kind that is worn or held.
    fn shown(b: &Bag, item: Item) -> Self {
        let mark = b.displayed(item).map_or(0, |p| p.mark);
        Self { item, mark }
    }
    fn pick(self) -> Pick {
        match self.mark {
            0 => Pick::Kind(self.item, 1),
            m => Pick::Exact(m),
        }
    }
}

/// A thing that does not go on, with the reason.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Lack {
    pub part: Part,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) struct Outfit {
    /// One thing for a place at most, in the order of the places.
    #[serde(default, deserialize_with = "known")]
    worn: Vec<Part>,
    /// The mark of the dagger in the other hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    second: Option<u64>,
    /// The bow or the gun is drawn and not the blade.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ranged: bool,
}
/// Things this build does not know are left out, and so is a second one for
/// the same place.
fn known<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Part>, D::Error> {
    let all = <Vec<serde_json::Value> as serde::Deserialize>::deserialize(d)?;
    let own = all
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok());
    let mut worn: Vec<Part> = own.filter(|x: &Part| x.item.slot().is_some()).collect();
    let place = |x: &Part| x.item.slot().map(|s| s as usize);
    worn.sort_by_key(place);
    worn.dedup_by_key(|x| place(x));
    Ok(worn)
}
impl Outfit {
    pub fn of(b: &Bag) -> Self {
        let worn = Slot::ALL.into_iter().filter_map(|s| b.get(s));
        Self {
            worn: worn.map(|i| Part::shown(b, i)).collect(),
            second: b.dual.then(|| Part::shown(b, Item::Dagger).mark),
            ranged: b.ranged,
        }
    }
    /// What belongs to this place. The second dagger is held where a shield
    /// would be.
    pub fn at(&self, s: Slot) -> Option<Part> {
        let own = self.worn.iter().find(|x| x.item.slot() == Some(s));
        let second = self.second.filter(|_| s == Slot::Off);
        own.copied().or(second.map(|mark| Part {
            item: Item::Dagger,
            mark,
        }))
    }
    pub fn parts(&self) -> impl Iterator<Item = Part> + '_ {
        Slot::ALL.into_iter().filter_map(|s| self.at(s))
    }
    pub fn is_empty(&self) -> bool {
        self.parts().next().is_none()
    }
    /// The same things in the same places, whichever weapon is drawn.
    pub fn same(&self, b: &Bag) -> bool {
        let now = Self::of(b);
        Slot::ALL.into_iter().all(|s| self.at(s) == now.at(s))
    }
    /// Putting it on would change nothing at all.
    pub fn exact(&self, b: &Bag) -> bool {
        self.same(b) && self.ranged == b.ranged
    }
    /// What the hands hold, and which of it is drawn.
    fn hands(&self) -> ([Option<Part>; 3], bool) {
        let held = [Slot::Main, Slot::Off, Slot::Ranged].map(|s| self.at(s));
        (held, self.ranged)
    }

    /// Everything that is in the bag goes on, and a place this outfit leaves
    /// empty is emptied. Where a thing is missing, the old one stays. Without
    /// the blade of the outfit the other hand keeps what it has as well.
    fn put_on(&self, b: &mut Bag, lacks: &mut Vec<Lack>) {
        let (drawn, sheathed, old) = (b.ranged, b.sheathed, Self::of(b).hands());
        let gone = |lacks: &[Lack], s: Slot| {
            let part = self.at(s);
            part.is_some_and(|x| lacks.iter().any(|l| l.part == x))
        };
        for s in ORDER {
            match self.at(s) {
                _ if gone(lacks, s) => {}
                Some(part) => {
                    if let Err(why) = try_on(b, part, s) {
                        let reason = why.into();
                        lacks.push(Lack { part, reason });
                    }
                }
                None if s == Slot::Off && gone(lacks, Slot::Main) => {}
                None => holder::take_off(b, s),
            }
        }
        let bow = if gone(lacks, Slot::Ranged) {
            drawn
        } else {
            self.ranged
        };
        b.ranged = bow && b.get(Slot::Ranged).is_some();
        b.sheathed = sheathed && Self::of(b).hands() == old;
    }
}
/// The bag only changes when it goes on.
fn try_on(b: &mut Bag, part: Part, s: Slot) -> Result<(), &'static str> {
    if s == Slot::Off && b.get(Slot::Main).is_some_and(Item::two_hands) {
        return Err("There is no free hand for it.");
    }
    let mut next = b.clone();
    wear::put_on(&mut next, part.pick(), s)?;
    *b = next;
    Ok(())
}
/// The first missing thing by name, and how many more there are.
fn remark(lacks: &[Lack]) -> String {
    let Some(first) = lacks.first() else {
        return String::new();
    };
    let mut s = format!("{}: {}", first.part.item.name(), first.reason);
    match lacks.len() - 1 {
        0 => {}
        1 => s += " One more is missing.",
        n => s += &format!(" {n} more are missing."),
    }
    s
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Entry {
    who: Person,
    at: u8,
    outfit: Outfit,
}
/// The outfits of every person who ever kept one, also of those who left.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub(in crate::gate) struct Wardrobe(Vec<Entry>);
/// An outfit this build cannot read is dropped. The rest of the save counts.
impl<'de> serde::Deserialize<'de> for Wardrobe {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        let mut all = Self::default();
        for v in v.as_array().into_iter().flatten() {
            let Ok(e) = serde_json::from_value::<Entry>(v.clone()) else {
                continue;
            };
            let at = usize::from(e.at);
            if at < OUTFITS && !e.outfit.is_empty() && all.get(e.who, at).is_none() {
                all.0.push(e);
            }
        }
        Ok(all)
    }
}
impl Wardrobe {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn get(&self, who: Person, at: usize) -> Option<&Outfit> {
        let own = |e: &&Entry| e.who == who && usize::from(e.at) == at;
        self.0.iter().find(own).map(|e| &e.outfit)
    }
    fn set(&mut self, who: Person, at: usize, o: Option<Outfit>) {
        self.0.retain(|e| e.who != who || usize::from(e.at) != at);
        self.0.extend(o.map(|outfit| Entry {
            who,
            at: at as u8,
            outfit,
        }));
    }
}

/// Where a thing of an outfit is now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) enum Spot {
    /// In the bag of this person, worn or not.
    Here,
    /// Free to take: another bag, or the storage in a haven.
    With(Holder),
    /// This member wears it or holds it.
    On(Person),
    /// In the storage, and this is no haven.
    Stored,
    Gone,
}

impl Campaign {
    /// An ordinary thing is any ordinary copy of its kind, a rolled one only
    /// itself.
    pub(in crate::gate) fn spot_of(&self, p: Person, part: Part) -> Spot {
        let Part { item, mark } = part;
        let copy = |b: &Bag| b.by_mark(mark).filter(|c| c.item == item);
        let has = |b: &Bag| match mark {
            0 => ordinary(b, item).0 > 0,
            _ => copy(b).is_some(),
        };
        let free = |b: &Bag| match mark {
            0 => ordinary(b, item).1 > 0,
            _ => copy(b).is_some_and(|c| !c.in_use(b)),
        };
        if self.bag_of(p).is_some_and(has) {
            return Spot::Here;
        }
        let others = || self.people().into_iter().filter(|&o| o != p);
        if let Some(o) = others().find(|&o| self.bag_of(o).is_some_and(free)) {
            return Spot::With(Holder::Person(o));
        }
        let mut own = self.stored.0.iter().filter(|c| c.item == item);
        let stored = match mark {
            0 => usize::from(self.stash[item as usize]) > own.count(),
            _ => own.any(|c| c.mark == mark),
        };
        if stored && self.at_haven() {
            Spot::With(Holder::Storage)
        } else if stored {
            Spot::Stored
        } else {
            let on = others().find(|&o| self.bag_of(o).is_some_and(has));
            on.map_or(Spot::Gone, Spot::On)
        }
    }
    /// Into the bag of this person, wherever it lies free.
    fn bring(&mut self, p: Person, part: Part) -> Result<(), String> {
        let from = match self.spot_of(p, part) {
            Spot::Here => return Ok(()),
            Spot::With(h) => h,
            Spot::On(o) => return Err(format!("{} is using it.", o.name())),
            Spot::Stored => return Err("It is in the storage.".into()),
            Spot::Gone => return Err("It is no longer there.".into()),
        };
        let mut next = self.clone();
        let moved = next.move_items(&[part.pick()], from, Holder::Person(p))?;
        if let Some(r) = moved.refused.first() {
            return Err(r.reason.clone());
        }
        if next.spot_of(p, part) != Spot::Here {
            return Err("It is no longer there.".into());
        }
        *self = next;
        Ok(())
    }
    /// The company once this person has changed, and what does not go on.
    fn changed(&self, p: Person, o: &Outfit) -> (Campaign, Vec<Lack>) {
        let mut next = self.clone();
        let mut lacks = Vec::new();
        for part in o.parts() {
            if let Err(reason) = next.bring(p, part) {
                lacks.push(Lack { part, reason });
            }
        }
        if let Some(b) = next.bag_of_mut(p) {
            o.put_on(b, &mut lacks);
        }
        (next, lacks)
    }
    /// What this outfit lacks for this person, here and now.
    pub(in crate::gate) fn lacks(&self, p: Person, o: &Outfit) -> Vec<Lack> {
        self.changed(p, o).1
    }
    /// The bag of this person with this outfit on, as far as it goes.
    pub(in crate::gate) fn bag_in(&self, p: Person, o: &Outfit) -> Option<Bag> {
        self.changed(p, o).0.bag_of(p).cloned()
    }
    /// Put an outfit on in one step. What is missing comes back by name.
    /// Without any of its things nothing changes at all.
    pub(in crate::gate) fn dress(&mut self, p: Person, o: &Outfit) -> Result<Vec<Lack>, String> {
        let (next, lacks) = self.changed(p, o);
        if lacks.len() >= o.parts().count() {
            return Err(remark(&lacks));
        }
        if !next.bag_of(p).is_some_and(Bag::valid) {
            return Err("That does not fit there.".into());
        }
        *self = next;
        Ok(lacks)
    }
}

/// What is heard of a change: the coat before the blade, the blade before the
/// boots, and what goes on before what comes off.
fn heard(old: &Outfit, new: &Outfit) -> Option<(Item, bool)> {
    use Slot::*;
    let all = [Body, Main, Off, Head, Ranged, Hands, Feet, Neck, Ring];
    let on = all.map(|s| new.at(s).filter(|&x| old.at(s) != Some(x)));
    let off = all.map(|s| old.at(s).filter(|_| new.at(s).is_none()));
    let first = |list: [Option<Part>; 9]| list.into_iter().flatten().next();
    let on = first(on).map(|x| (x.item, true));
    on.or_else(|| first(off).map(|x| (x.item, false)))
}

impl Gate {
    /// Changing everything at once takes a quiet moment, for the leader too.
    pub(in crate::gate) fn may_dress(&self, p: Person) -> Result<(), String> {
        if self.campaign.bag_of(p).is_none() {
            return Err(format!("{} is not with you.", p.name()));
        }
        self.may_move_now()?;
        // An open shop counts as a scene, but trying things on belongs to it.
        let shop = self.story.shop.is_some() && !self.rules.stepping;
        if !shop && let Some((_, why)) = self.bench_lock() {
            return Err(why.into());
        }
        if !self.can_drop() {
            return Err("Wait for a free action.".into());
        }
        Ok(())
    }
    /// Put one of the kept outfits on: one move, one save, one step back.
    pub(in crate::gate) fn wear_outfit(
        &mut self,
        h: &Handle,
        p: Person,
        at: usize,
    ) -> Result<(), String> {
        if !self.fighting() && self.walk.is_some() {
            self.stop_player(h);
        }
        let kept = self.campaign.wardrobe.get(p, at).cloned();
        let kept = kept.ok_or_else(|| "Nothing is kept there.".to_string());
        let before = Kept::of(&self.campaign);
        let old = self.campaign.bag_of(p).map(Outfit::of).unwrap_or_default();
        let lacks = kept
            .and_then(|o| {
                self.may_dress(p)?;
                self.campaign.dress(p, &o)
            })
            .inspect_err(|e| self.note = e.clone())?;
        if before == Kept::of(&self.campaign) {
            self.note = match lacks[..] {
                [] => format!("{} is wearing it already.", p.name()),
                _ => remark(&lacks),
            };
            return Ok(());
        }
        if p == self.campaign.party.lead {
            self.spend_action();
        }
        let to = Holder::Person(p);
        self.shelf.last = Some(Last::new(before, &self.campaign, Vec::new(), to, to));
        let new = self.campaign.bag_of(p).map(Outfit::of).unwrap_or_default();
        if let Some((i, on)) = heard(&old, &new) {
            self.ui.sounds.dressed(Some(i), on);
        }
        let mut text = format!("{}   /   Outfit {}", p.name(), NUMERALS[at]);
        if !lacks.is_empty() {
            text += &format!(".   {}", remark(&lacks));
        }
        self.settle(h, text);
        Ok(())
    }
    /// Keep what this person has on. It takes the place of an older outfit.
    pub(in crate::gate) fn keep_outfit(&mut self, p: Person, at: usize) -> Result<(), String> {
        let now = self.campaign.bag_of(p).map(Outfit::of);
        let now = now.filter(|o| at < OUTFITS && !o.is_empty());
        let now = self
            .may_move_now()
            .and_then(|()| now.ok_or_else(|| format!("{} is not wearing anything.", p.name())))
            .inspect_err(|e| self.note = e.clone())?;
        self.campaign.wardrobe.set(p, at, Some(now));
        self.message(format!("{}   /   Outfit {} saved", p.name(), NUMERALS[at]));
        self.save(false);
        Ok(())
    }
    /// The things stay where they are.
    pub(in crate::gate) fn forget_outfit(&mut self, p: Person, at: usize) -> Result<(), String> {
        let known = self.campaign.wardrobe.get(p, at).is_some();
        self.may_move_now()
            .and_then(|()| known.then_some(()).ok_or("Nothing is kept there.".into()))
            .inspect_err(|e| self.note = e.clone())?;
        self.campaign.wardrobe.set(p, at, None);
        self.message(format!(
            "{}   /   Outfit {} cleared",
            p.name(),
            NUMERALS[at]
        ));
        self.save(false);
        Ok(())
    }
}
