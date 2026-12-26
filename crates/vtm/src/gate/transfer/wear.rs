//! Wearing for any member, and everything that would fit a place.
use super::*;
use inventory::Bag;
use vtm_game::rpg::dark_ages::Damage;

/// The numbers a choice changes, asked from the fighter the rules build.
pub(in crate::gate) const FIGURES: [&str; 10] = [
    "Attack dice",
    "Damage",
    "Parry",
    "Block",
    "Dodge",
    "Soak",
    "Soak, bashing",
    "Initiative",
    "Movement",
    "Weight",
];
pub(in crate::gate) type Figures = [f32; FIGURES.len()];

/// One thing for a place, wherever it is now.
#[derive(Clone, Debug)]
pub(in crate::gate) struct Choice {
    pub owner: Holder,
    pub cell: Cell,
    /// This very thing is in the place already.
    pub on: bool,
    pub now: Figures,
    pub then: Figures,
    /// Why it cannot be put on right now.
    pub reason: Option<String>,
}
impl Choice {
    /// What changes, in the order of `FIGURES`. Weight is in kilograms.
    pub fn change(&self) -> impl Iterator<Item = (&'static str, f32)> + '_ {
        let by = self.then.iter().zip(&self.now).map(|(a, b)| a - b);
        FIGURES.into_iter().zip(by).filter(|c| c.1.abs() > 0.01)
    }
}

/// The dagger is the one thing with a second place, beside a broadsword.
pub(in crate::gate) fn fits(i: Item, s: Slot) -> bool {
    i.slot() == Some(s) || s == Slot::Off && i == Item::Dagger
}

/// Put on what the bag already holds, by the rules of the bag. What is on
/// already stays on, so a second press never takes it off.
pub(super) fn put_on(b: &mut Bag, pick: Pick, s: Slot) -> Result<(), &'static str> {
    const GONE: &str = "That item is no longer there.";
    let i = match pick {
        Pick::Kind(i, _) => i,
        Pick::Exact(m) => b.by_mark(m).ok_or(GONE)?.item,
    };
    if b.count(i) == 0 {
        return Err(GONE);
    }
    if !fits(i, s) {
        return Err("That does not fit there.");
    }
    let shown = b.displayed(i).map_or(0, |p| p.mark);
    let mark = match pick {
        Pick::Exact(m) => m,
        // A kind means the ordinary copy as long as there is one.
        Pick::Kind(..) if holder::ordinary(b, i).0 > 0 => 0,
        Pick::Kind(..) => shown,
    };
    let second = i.slot() != Some(s);
    let on = if second { b.dual } else { b.worn(i) };
    if on && shown == mark {
        return Ok(());
    }
    if !second {
        return if b.put_on(i, mark) { Ok(()) } else { Err(GONE) };
    }
    b.clear_slot(Slot::Off);
    if !b.dagger_fits() {
        return Err("A second blade needs a broadsword in the other hand.");
    }
    b.hold_copy(mark);
    (b.ranged, b.sheathed) = (false, false);
    Ok(())
}

/// Hold the weapon of this place, so that its numbers are the ones shown. A
/// coat leaves the hands as they are.
pub(super) fn ready_for(b: &mut Bag, s: Slot) {
    if matches!(s, Slot::Main | Slot::Off | Slot::Ranged) {
        b.sheathed = false;
        b.ranged = s == Slot::Ranged && b.get(s).is_some();
    }
}

/// The plain attack with what this bag has in hand.
pub(in crate::gate) fn plain_attack(b: &Bag) -> Attack {
    if b.ranged && !b.sheathed {
        b.gun().map_or(Attack::Shot, |g| g.shot(FireMode::Single))
    } else {
        Attack::Strike
    }
}
/// The numbers of a fighter as the rules give them, in the order of `FIGURES`
/// and without the weight. The armoury's comparison shows the same ones. It
/// leaves out what the Ring of Manipulation takes from an attack.
pub(in crate::gate) fn numbers(f: Fighter, a: Attack) -> [f32; FIGURES.len() - 1] {
    let f = Gate::untargeted(f, a);
    [
        f.attack_pool(a) as f32,
        a.base_damage(f) as f32,
        f.defense_pool(Defense::Parry(0)) as f32,
        f.defense_pool(Defense::Block(0)) as f32,
        f.defense_pool(Defense::Dodge(0)) as f32,
        f.soak(Damage::Lethal, 0, false) as f32,
        f.soak(Damage::Bashing, 0, false) as f32,
        f.initiative(0).0 as f32,
        f.movement(),
    ]
}
pub(super) fn figures(f: Fighter, b: &Bag) -> Figures {
    // Paws strike, whatever the bag has in hand.
    let paws = f.weapon == Weapon::Feral;
    let a = if paws {
        Attack::Strike
    } else {
        plain_attack(b)
    };
    let mut all = [b.weight(); FIGURES.len()];
    all[..FIGURES.len() - 1].copy_from_slice(&numbers(f, a));
    all
}

impl Campaign {
    /// Put on something that is in the bag of this person.
    pub(in crate::gate) fn equip_for(
        &mut self,
        p: Person,
        pick: Pick,
        s: Slot,
    ) -> Result<(), String> {
        let b = self.bag_of(p).ok_or("Nobody there.")?;
        let mut next = b.clone();
        put_on(&mut next, pick, s)?;
        self.dressed(p, next)
    }
    pub(in crate::gate) fn take_off_for(&mut self, p: Person, s: Slot) -> Result<(), String> {
        let b = self.bag_of(p).ok_or("Nobody there.")?;
        if b.get(s).is_none() && !(s == Slot::Off && b.dual) {
            return Err("Nothing is equipped there.".into());
        }
        let mut next = b.clone();
        holder::take_off(&mut next, s);
        self.dressed(p, next)
    }
    fn dressed(&mut self, p: Person, next: Bag) -> Result<(), String> {
        if !next.valid() {
            return Err("That does not fit there.".into());
        }
        *self.bag_of_mut(p).ok_or("Nobody there.")? = next;
        Ok(())
    }

    /// Take it from its owner first when it is somebody else's.
    fn fetch_and_wear(
        &mut self,
        owner: Holder,
        pick: Pick,
        p: Person,
        s: Slot,
    ) -> Result<Moved, String> {
        if owner == Holder::Person(p) {
            self.equip_for(p, pick, s)?;
            return Ok(Moved::default());
        }
        let one = match pick {
            Pick::Kind(i, _) => Pick::Kind(i, 1),
            exact => exact,
        };
        let mut next = self.clone();
        let moved = next.move_items(&[one], owner, Holder::Person(p))?;
        let Some(came) = moved.done.first() else {
            let why = moved.refused.first();
            return Err(why.map_or("Nothing was moved.".into(), |r| r.reason.clone()));
        };
        next.equip_for(p, came.pick, s)?;
        *self = next;
        Ok(moved)
    }

    /// The same without anybody on the map: the first round of the next fight.
    pub(in crate::gate) fn choices_for(&self, p: Person, s: Slot, wounds: u8) -> Vec<Choice> {
        self.choices_by(p, s, &|sheet, b| {
            let mut f = Gate::fighter_with_gear(sheet, b, wounds);
            f.mods.kit.first = true;
            f.mods.kit.beat = (sheet.rounds.wrapping_add(1) % 5) as u8;
            Gate::unfooled_profile(None, b, f)
        })
    }
    /// Everything that fits a place, from every member and the storage, with
    /// what it would change for this person. What is on comes first. `fighter`
    /// makes the wearer out of the sheet and a bag.
    fn choices_by(
        &self,
        p: Person,
        s: Slot,
        fighter: &dyn Fn(&Campaign, &Bag) -> Fighter,
    ) -> Vec<Choice> {
        let (Some(b), Some(i)) = (self.bag_of(p), self.party.index(p)) else {
            return Vec::new();
        };
        let sheet = self.sheet(i);
        let mut held = b.clone();
        ready_for(&mut held, s);
        let now = figures(fighter(&sheet, &held), &held);
        let mine = Holder::Person(p);
        let others = self.people().into_iter().filter(|&o| o != p);
        let owners = std::iter::once(mine)
            .chain(others.map(Holder::Person))
            .chain([Holder::Storage]);
        let mut out = Vec::new();
        for owner in owners {
            let mut cells = self.cells(owner);
            cells.retain(|c| fits(c.item, s));
            view::sort(&mut cells, Sort::Kind);
            for cell in cells {
                // With a second blade out, the dagger is in that hand alone.
                let main = cell.item.slot() == Some(s);
                let on = owner == mine && cell.worn && main == b.worn(cell.item);
                let mut trial = b.clone();
                if owner != mine {
                    trial.add(cell.item, 1);
                    let own = cell.piece.map(|p| inventory::Piece { worn: false, ..p });
                    trial.pieces.0.extend(own);
                }
                let worn = put_on(&mut trial, cell.pick, s);
                ready_for(&mut trial, s);
                let reason = if let Err(e) = worn {
                    Some(e.into())
                } else if owner != mine && self.room_for(mine, cell.item) == 0 {
                    Some(format!("{} cannot carry more.", p.name()))
                } else if owner == Holder::Storage && !self.at_haven() {
                    Some(AWAY.into())
                } else {
                    None
                };
                let then = match worn {
                    Ok(()) => figures(fighter(&sheet, &trial), &trial),
                    Err(_) => now,
                };
                out.push(Choice {
                    owner,
                    cell,
                    on,
                    now,
                    then,
                    reason,
                });
            }
        }
        // What is better in every way comes next, what cannot go on last.
        let better = |c: &Choice| {
            let (now, then) = (c.now, c.then);
            super::fitting::Tried { now, then }.better() == Some(true)
        };
        out.sort_by_cached_key(|c| (!c.on, c.reason.is_some(), !better(c)));
        out
    }
}

impl Gate {
    /// The choices with the figures of the fight that runs, or of the first
    /// round of the next one, wounds and all.
    pub(in crate::gate) fn wearable(&self, p: Person, s: Slot) -> Vec<Choice> {
        let c = &self.campaign;
        let Some(i) = c.party.index(p).filter(|&i| i < self.units.len()) else {
            return c.choices_for(p, s, 0);
        };
        c.choices_by(p, s, &|sheet, b| {
            let f = self.profile_in(i, self.clothed(i, sheet, b), Some(b));
            Gate::unfooled_profile(self.units.get(i), b, f)
        })
    }
    /// In a fight only the leader changes gear, from the own bag, for the
    /// action of the turn. Outside of one everybody does.
    pub(in crate::gate) fn may_wear(
        &self,
        owner: Holder,
        i: Option<Item>,
        p: Person,
    ) -> Result<(), String> {
        let (mine, lead) = (owner == Holder::Person(p), p == self.campaign.party.lead);
        if self.campaign.bag_of(p).is_none() {
            return Err(format!("{} is not with you.", p.name()));
        }
        if self.fighting() && !(mine && lead) {
            return Err("Not during a fight.".into());
        }
        if lead
            && mine
            && let Some(why) = i.and_then(|i| self.item_reason(i))
        {
            return Err(why.into());
        }
        if self.fighting() {
            return Ok(());
        }
        // An open shop counts as a scene, but trying things on belongs to it.
        let shop = self.story.shop.is_some() && !self.rules.stepping;
        if !lead
            && !shop
            && let Some((_, why)) = self.bench_lock()
        {
            return Err(why.into());
        }
        if mine {
            return self.may_move_now();
        }
        let loose = matches!(owner, Holder::Site(_) | Holder::Ground(_));
        if (lead || loose) && !self.can_drop() {
            return Err("Wait for a free action.".into());
        }
        let to = Holder::Person(p);
        match owner {
            Holder::Merchant(_) => return Err("Buy it first.".into()),
            Holder::Site(_) => self.may_move_now()?,
            _ => self.may_move(owner, to)?,
        }
        // A chest gives a stack as a whole.
        let least = |i| match owner {
            Holder::Site(k) => {
                let mut loot = self.sites.get(k).into_iter().flat_map(|s| &s.loot);
                loot.find(|l| l.0 == i).map_or(1, |l| l.1)
            }
            _ => 1,
        };
        match i {
            Some(i) if self.campaign.room_for(to, i) < least(i) => {
                Err(format!("{} cannot carry more.", p.name()))
            }
            _ => Ok(()),
        }
    }
    /// Wear this here, whoever has it: one move, one save.
    pub(in crate::gate) fn wear(
        &mut self,
        h: &Handle,
        owner: Holder,
        pick: Pick,
        p: Person,
        s: Slot,
    ) -> Result<(), String> {
        if let Holder::Site(_) = owner {
            // From a body or a chest it passes through the bag.
            let (i, one) = match pick {
                Pick::Kind(i, _) => (Some(i), Pick::Kind(i, 1)),
                Pick::Exact(_) => (self.campaign.item_of(owner, pick), pick),
            };
            (self.may_wear(owner, i, p)).inspect_err(|e| self.note = e.clone())?;
            let moved = self.take(h, &[(owner, one)], p)?;
            let came = moved.done.first().ok_or_else(|| self.note.clone())?.pick;
            self.wear(h, Holder::Person(p), came, p, s)?;
            // Neither takes anything back.
            self.shelf.last = None;
            return Ok(());
        }
        let i = self.campaign.item_of(owner, pick);
        self.change(h, owner, i, (p, "Equipped"), |c| {
            c.fetch_and_wear(owner, pick, p, s)
        })?;
        Ok(())
    }
    pub(in crate::gate) fn take_off(
        &mut self,
        h: &Handle,
        p: Person,
        s: Slot,
    ) -> Result<(), String> {
        let b = self.campaign.bag_of(p);
        let i = b.and_then(|b| {
            b.get(s)
                .or((s == Slot::Off && b.dual).then_some(Item::Dagger))
        });
        self.change(h, Holder::Person(p), i, (p, "Removed"), |c| {
            c.take_off_for(p, s).map(|()| Moved::default())
        })
    }
    fn change(
        &mut self,
        h: &Handle,
        owner: Holder,
        i: Option<Item>,
        (p, did): (Person, &str),
        f: impl FnOnce(&mut Campaign) -> Result<Moved, String>,
    ) -> Result<(), String> {
        if !self.fighting() && self.walk.is_some() {
            self.stop_player(h);
        }
        let before = Kept::of(&self.campaign);
        let moved = self
            .may_wear(owner, i, p)
            .and_then(|()| f(&mut self.campaign))
            .inspect_err(|e| self.note = e.clone())?;
        if before == Kept::of(&self.campaign) {
            return Ok(());
        }
        // Bending down for it takes the action as well.
        if p == self.campaign.party.lead || matches!(owner, Holder::Ground(_)) {
            self.spend_action();
        }
        let to = Holder::Person(p);
        self.shelf.last =
            (!self.fighting()).then(|| Last::new(before, &self.campaign, moved.done, owner, to));
        let what = i.map_or("", Item::name);
        self.ui.sounds.dressed(i, did == "Equipped");
        self.settle(h, format!("{}   /   {did} {what}", p.name()));
        Ok(())
    }
}
