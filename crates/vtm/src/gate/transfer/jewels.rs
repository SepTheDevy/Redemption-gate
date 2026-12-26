//! Setting and taking out jewels, reading a scroll and using things, for any
//! member. The rules are those of the armoury. Each is one save.
use super::*;
use crate::gate::ui::sounds::{Sound as Heard, Stuff};
use inventory::Piece;

/// Why this gem does not go into this piece.
pub(in crate::gate) fn refuses(p: &Piece, gem: Item) -> Option<&'static str> {
    let Some(cut) = gem.cut() else {
        return Some("Only gems go into a socket.");
    };
    let holds = p.stones.contains(&Some(gem));
    if p.slots == 0 {
        Some("It has no sockets.")
    } else if !cut.fits(p.item) {
        Some("This gem does not fit it.")
    } else if holds {
        Some("It already holds this gem.")
    } else if p.stones.iter().flatten().count() >= usize::from(p.slots) {
        Some("Every socket is filled.")
    } else {
        None
    }
}

impl Gate {
    /// Same moments as in the armoury: never in a fight, never in turns.
    pub(in crate::gate) fn may_rework(&self) -> Result<(), String> {
        self.may_move_now()?;
        if self.rules.stepping {
            Err("Leave turns first.".into())
        } else if !self.bench_ready() {
            Err("Wait a moment.".into())
        } else {
            Ok(())
        }
    }
    /// Try it on a copy. Only a valid result counts.
    pub(in crate::gate) fn rework(
        &mut self,
        h: &Handle,
        f: impl FnOnce(&mut Campaign) -> Result<String, String>,
    ) -> Result<(), String> {
        let mut trial = self.campaign.clone();
        let done = self.may_rework().and_then(|()| f(&mut trial));
        let text = done.and_then(|text| {
            let same = Kept::of(&trial) == Kept::of(&self.campaign);
            match trial.bags_valid() && !same {
                true => Ok(text),
                false => Err("Nothing was changed.".into()),
            }
        });
        let text = text.inspect_err(|e| self.note = e.clone())?;
        if self.walk.is_some() {
            self.stop_player(h);
        }
        self.campaign = trial;
        self.shelf.last = None;
        self.blood_bar();
        self.settle(h, text);
        Ok(())
    }
    /// The jewel may come from anybody. It goes through the bag of the owner.
    pub(in crate::gate) fn set_gem(
        &mut self,
        h: &Handle,
        (owner, mark): (Person, u64),
        from: Holder,
        gem: Item,
    ) -> Result<(), String> {
        let to = Holder::Person(owner);
        if from != to {
            let way = self.may_move(from, to);
            way.inspect_err(|e| self.note = e.clone())?;
        }
        self.rework(h, |c| {
            let piece = c.exact(to, mark).ok_or("That item is no longer there.")?;
            if let Some(why) = refuses(&piece, gem) {
                return Err(why.into());
            }
            if from != to {
                let moved = c.move_items(&[Pick::Kind(gem, 1)], from, to)?;
                if let Some(r) = moved.refused.first() {
                    return Err(r.reason.clone());
                }
            }
            let b = c.bag_of_mut(owner).ok_or("Nobody there.")?;
            if !b.socket(mark, gem) {
                return Err("That gem is no longer there.".into());
            }
            Ok(format!("{} set into {}.", gem.name(), piece.item.name()))
        })?;
        self.hear(Heard::Put(Stuff::of(gem)));
        Ok(())
    }
    pub(in crate::gate) fn lift_gem(
        &mut self,
        h: &Handle,
        (owner, mark): (Person, u64),
        slot: usize,
    ) -> Result<(), String> {
        self.rework(h, |c| {
            let piece = c.exact(Holder::Person(owner), mark);
            let piece = piece.ok_or("That item is no longer there.")?;
            let gem = piece.stones.get(slot).copied().flatten();
            let gem = gem.ok_or("This socket is empty.")?;
            let b = c.bag_of_mut(owner).ok_or("Nobody there.")?;
            if !b.reclaim(mark, slot) {
                return Err("No room for the gem.".into());
            }
            Ok(format!("{} taken out.", gem.name()))
        })?;
        self.hear(Heard::Pick(Stuff::Ring));
        Ok(())
    }
    pub(in crate::gate) fn read_scroll(
        &mut self,
        h: &Handle,
        p: Person,
        scroll: Item,
        path: usize,
    ) -> Result<(), String> {
        self.rework(h, |c| {
            let k = c.party.index(p).ok_or("Nobody there.")?;
            c.swap_sheet(k);
            let read = c.learn_scroll(scroll, path);
            c.swap_sheet(k);
            read?;
            let power = training::lesson_name(path);
            Ok(format!("{} learned {power}. 1 blood spent.", p.name()))
        })?;
        self.hear(Heard::Learned);
        Ok(())
    }

    /// Why this member cannot use the thing now. The leader is asked the way
    /// the bar asks.
    pub(in crate::gate) fn use_reason(&self, p: Person, i: Item) -> Option<String> {
        if i.is_scroll() || i.is_stone() {
            return self.may_rework().err();
        }
        if p == self.campaign.party.lead {
            return self.item_reason(i).map(String::from);
        }
        let Some(k) = self.campaign.party.index(p) else {
            return Some(format!("{} is not with you.", p.name()));
        };
        if self.fighting() {
            return Some("Only the leader acts in a fight.".into());
        }
        if self.rules.stepping {
            return Some("Leave turns first.".into());
        }
        if let Err(why) = self.may_move_now() {
            return Some(why);
        }
        let wounds = self.units.get(k).map_or(0, |u| u.f.wounds);
        self.campaign
            .sheet(k)
            .cannot_use(i, wounds)
            .map(String::from)
    }
    /// Drink, heal or light it. For another member the leader steps aside for
    /// this one moment, so that the same rule serves both.
    pub(in crate::gate) fn use_for(
        &mut self,
        h: &Handle,
        p: Person,
        i: Item,
    ) -> Result<(), String> {
        if let Some(why) = self.use_reason(p, i) {
            self.note = why.clone();
            return Err(why);
        }
        self.shelf.last = None;
        let k = self.campaign.party.index(p).unwrap_or(0);
        if k == 0 {
            self.use_item(h, i);
            return Ok(());
        }
        self.shelf.lent = true;
        self.take_control(k);
        self.use_item(h, i);
        self.take_control(k);
        self.shelf.lent = false;
        self.note = format!("{}   /   {}", p.name(), self.note);
        self.save(false);
        Ok(())
    }
}
