//! The combined moves the player keeps: their names, and everywhere they stand.
//! The old interface kept them without a name in the list Custom of the bar, or
//! under a key. They are found there as well.
use crate::gate::{
    Gate,
    bar::{CUSTOM, Tile},
    series::Series,
    tactics::Plan,
};

/// The tab Custom holds no more.
const MOST: usize = 128;

fn tile(s: Series) -> Tile {
    Tile::Skill(Plan::Series(s))
}

impl Gate {
    /// What the player calls it, else its steps.
    pub(in crate::gate) fn own_name(&self, s: Series) -> String {
        let s = s.template();
        let all = &self.settings.own_names;
        let own = all.iter().find(|(k, _)| *k == s);
        own.map_or_else(|| s.name(), |(_, name)| name.clone())
    }
    /// All of them, in the order of the tab Custom.
    pub(in crate::gate) fn own_moves(&self) -> Vec<Series> {
        let all = self.combined().into_iter();
        all.filter_map(|t| match t {
            Tile::Skill(Plan::Series(s)) => Some(s),
            _ => None,
        })
        .collect()
    }
    /// Why this row cannot be kept.
    pub(in crate::gate) fn keep_reason(&self, s: Series) -> Option<&'static str> {
        match s.template().structure() {
            Err(why) => Some(why),
            Ok(1) => Some("Add a second move to save it."),
            Ok(_) if s.template().valid_template() => None,
            Ok(_) => Some("These moves cannot be saved."),
        }
    }
    /// Keeps a row under a name, in place of an older one that was changed.
    pub(in crate::gate) fn keep_own(
        &mut self,
        s: Series,
        name: &str,
        old: Option<Series>,
    ) -> Result<(), &'static str> {
        if let Some(why) = self.keep_reason(s) {
            return Err(why);
        }
        let s = s.template();
        let pins = &self.settings.slots[CUSTOM - 1];
        let there = |t| pins.contains(&t);
        let free = pins.len() < MOST || there(Tile::Gap);
        if !there(tile(s)) && !old.is_some_and(|o| there(tile(o))) && !free {
            return Err("The tab Custom is full. Delete a custom move first.");
        }
        if let Some(old) = old.filter(|&o| o != s) {
            self.exchange_own(old, Some(s));
        }
        let pins = &mut self.settings.slots[CUSTOM - 1];
        if !pins.contains(&tile(s)) {
            match pins.iter().position(|&t| t == Tile::Gap) {
                Some(n) => pins[n] = tile(s),
                None => pins.push(tile(s)),
            }
        }
        self.name_own(s, name);
        Ok(())
    }
    /// An empty name gives it its steps back as a name.
    pub(in crate::gate) fn name_own(&mut self, s: Series, name: &str) {
        let s = s.template();
        let name = name.trim();
        let names = &mut self.settings.own_names;
        names.retain(|(k, _)| *k != s);
        if !name.is_empty() && name != s.name() {
            names.push((s, name.to_owned()));
        }
        self.save_interface();
    }
    pub(in crate::gate) fn forget_own(&mut self, s: Series) {
        self.exchange_own(s.template(), None);
        self.save_interface();
    }
    /// Another move, or none, wherever this one stands: in the tab Custom, on
    /// everybody's bar and under the keys of the old interface.
    fn exchange_own(&mut self, old: Series, new: Option<Series>) {
        let (from, to) = (tile(old), new.map_or(Tile::Gap, tile));
        let pins = &mut self.settings.slots[CUSTOM - 1];
        let twice = pins.contains(&to);
        for t in pins.iter_mut().filter(|t| **t == from) {
            *t = if twice { Tile::Gap } else { to };
        }
        while pins.last() == Some(&Tile::Gap) {
            pins.pop();
        }
        self.settings.own_names.retain(|(k, _)| *k != old);
        self.campaign.bars.exchange(from, to);
        let keys = self.keys.old_slots();
        for n in (0..keys.len()).filter(|&n| keys[n] == Some(Plan::Series(old))) {
            self.set_slot(n, new.map(Plan::Series));
        }
        self.hud.bar_message.clear();
    }
}
