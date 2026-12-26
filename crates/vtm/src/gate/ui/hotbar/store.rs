//! The bars in the campaign file. One entry for each person. A bar that a
//! later or an earlier build wrote is read as far as it is understood; it must
//! never keep a save from loading.
use super::*;
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(from = "Value", into = "Value")]
pub(in crate::gate) struct Bars {
    /// True for a campaign begun with this bar. Any other takes over the old
    /// arrangement first.
    started: bool,
    people: Vec<(Person, Bar)>,
    /// Costs to pick out. Not saved.
    pub filter: Option<Cost>,
}
impl Bars {
    pub fn started() -> Self {
        Self {
            started: true,
            ..Self::default()
        }
    }
    pub fn is_empty(&self) -> bool {
        !self.started && self.people.is_empty()
    }
    pub fn begun(&self) -> bool {
        self.started
    }
    pub fn of(&self, who: Person) -> Option<&Bar> {
        self.people.iter().find(|p| p.0 == who).map(|p| &p.1)
    }
    pub fn of_mut(&mut self, who: Person) -> Option<&mut Bar> {
        self.people
            .iter_mut()
            .find(|p| p.0 == who)
            .map(|p| &mut p.1)
    }
    /// Another thing wherever this one stands, on the bar of everybody.
    pub fn exchange(&mut self, old: Tile, new: Tile) {
        for (_, bar) in &mut self.people {
            bar.exchange(old, new);
        }
    }
    pub fn insert(&mut self, who: Person, bar: Bar) {
        self.people.push((who, bar));
    }
}
fn read<T: serde::de::DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}
/// A tile this build can still show, or nothing.
fn tile(value: &Value) -> Option<Tile> {
    read::<Tile>(value).filter(|t| match t {
        Tile::Gap => false,
        Tile::Skill(p) => maneuvers::entry(*p).is_some(),
        _ => true,
    })
}
fn tiles(value: &Value) -> Vec<Tile> {
    value
        .as_array()
        .map(|a| a.iter().filter_map(tile).collect())
        .unwrap_or_default()
}
impl From<Value> for Bars {
    fn from(v: Value) -> Self {
        let mut bars = Self {
            started: v["started"].as_bool().unwrap_or_default(),
            ..Self::default()
        };
        for entry in v["people"].as_array().into_iter().flatten() {
            if let Some(who) = read::<Person>(&entry["who"])
                && bars.of(who).is_none()
            {
                bars.insert(who, entry["bar"].clone().into());
            }
        }
        bars
    }
}
impl From<Bars> for Value {
    fn from(b: Bars) -> Self {
        let people: Vec<_> = b
            .people
            .into_iter()
            .map(|(who, bar)| json!({"who": who, "bar": bar}))
            .collect();
        json!({"started": b.started, "people": people})
    }
}
impl From<Value> for Bar {
    fn from(v: Value) -> Self {
        let mut bar = Self {
            fresh: tiles(&v["new"]),
            seen: tiles(&v["seen"]),
            ..Self::default()
        };
        for deck in 0..DECKS {
            for cell in 0..CELLS {
                if let Some(t) = tile(&v["cells"][deck][cell])
                    && bar.layout.find(t).is_none()
                {
                    bar.layout.set(Spot { deck, cell }, t);
                }
            }
        }
        if let Some(widths) = read::<[usize; DECKS]>(&v["widths"])
            && widths.iter().all(|w| (1..COLUMNS).contains(w))
            && widths.iter().sum::<usize>() == COLUMNS
        {
            bar.layout.widths = widths;
        }
        if let Some(first) = read::<[usize; DECKS]>(&v["first"]) {
            bar.layout.first = first.map(|c| c.min(COLUMNS - 1));
        }
        bar
    }
}
impl From<Bar> for Value {
    fn from(b: Bar) -> Self {
        // Free cells at the end of a deck need no line.
        let cells = b.layout.cells.map(|deck| {
            let end = deck.iter().rposition(|&t| t != Tile::Gap);
            deck[..end.map_or(0, |n| n + 1)].to_vec()
        });
        json!({
            "cells": cells,
            "widths": b.layout.widths,
            "first": b.layout.first,
            "new": b.fresh,
            "seen": b.seen,
        })
    }
}
