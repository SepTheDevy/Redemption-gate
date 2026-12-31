//! The drawing half of the main screen.
//!
//! `gate/ui/view` says what a part shows and what a hand on it does. Here every
//! part has one file with one function `show`: it asks for the view and puts it
//! on the picture with the blocks of `gate/ui/look`. Only [`place`] decides
//! where a part stands, and only [`dock::lay`] where something stands in the
//! group at the lower edge.
use super::{gesture::Ms, look::Paint, spot::overlap, tip::DELAYS};
use crate::gate::{Gate, Phase};
use place::{LogSize, Part, Place, Screen, Wish};
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeStruct};

pub(in crate::gate) mod called;
pub(in crate::gate) mod chain;
pub mod choice;
pub mod dock;
pub mod goal;
pub mod hand;
pub mod log;
pub mod map;
pub mod party;
pub mod place;
#[cfg(test)]
pub mod shots;
pub mod target;
pub mod turns;
pub mod word;

/// Off until every part is drawn here. Then the old screen goes in one step.
pub const READY: bool = false;

/// How the player has arranged the main screen, a part of `interface.json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wishes {
    /// Parts the player does not want to see. Never the question box.
    pub hidden: Vec<Part>,
    /// Portrait on the right and End Turn on the left.
    pub swapped: bool,
    pub log: LogSize,
    /// How long the pointer rests until a tooltip comes up, one of [`DELAYS`].
    pub tip_delay: Ms,
}
impl Default for Wishes {
    fn default() -> Self {
        Self {
            hidden: Vec::new(),
            swapped: false,
            log: LogSize::default(),
            tip_delay: DELAYS[1],
        }
    }
}
impl Wishes {
    pub fn shows(&self, part: Part) -> bool {
        !self.hidden.contains(&part)
    }
    /// Hides a part or brings it back. A question must always be seen.
    pub fn toggle(&mut self, part: Part) {
        if !self.shows(part) {
            self.hidden.retain(|p| *p != part);
        } else if part != Part::Choice {
            self.hidden.push(part);
        }
    }
}
impl Serialize for Wishes {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let names: Vec<_> = self.hidden.iter().map(|p| p.name()).collect();
        let mut s = s.serialize_struct("Wishes", 4)?;
        s.serialize_field("hidden", &names)?;
        s.serialize_field("swapped", &self.swapped)?;
        s.serialize_field("log", self.log.name())?;
        s.serialize_field("tip_delay", &self.tip_delay)?;
        s.end()
    }
}
impl<'de> Deserialize<'de> for Wishes {
    /// Takes what it knows. A word from another version of the game never costs
    /// the player the rest of the settings.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let file = serde_json::Value::deserialize(d)?;
        let usual = Self::default();
        let mut wishes = Self {
            hidden: Vec::new(),
            swapped: file["swapped"].as_bool().unwrap_or(usual.swapped),
            log: file["log"]
                .as_str()
                .and_then(LogSize::find)
                .unwrap_or(usual.log),
            tip_delay: file["tip_delay"]
                .as_u64()
                .filter(|n| DELAYS.contains(n))
                .unwrap_or(usual.tip_delay),
        };
        let names = file["hidden"].as_array().into_iter().flatten();
        for part in names.filter_map(|n| Part::find(n.as_str()?)) {
            if wishes.shows(part) {
                wishes.toggle(part);
            }
        }
        Ok(wishes)
    }
}

impl Gate {
    /// Where every part of the main screen stands in a picture of this size.
    pub(in crate::gate) fn arranged(&self, pixels: (u32, u32)) -> Screen {
        let screen = place::lay(&Wish {
            size: [pixels.0 as f32, pixels.1 as f32],
            scale: self.settings.interface_size as f32 / 100.,
            heads: self.team().clamp(1, 4) as u8,
            log: self.settings.screen.log,
            rows: self.bar_sight().rows as u8,
        });
        // Outside a fight there is no order of the turns to leave room for.
        if self.phase == Phase::Explore {
            screen.without_turns()
        } else {
            screen
        }
    }
}

/// What the cards of the party have to know about the rest of the screen: whom
/// the windows show, and whether a second column of effects has a free place.
fn around_the_cards(g: &Gate, p: &mut Paint<'_, '_>, screen: &Screen) {
    let place = party::second(screen.at(Part::Party), g.team());
    let mut others = Part::ALL.into_iter().filter(|part| *part != Part::Party);
    let taken =
        others.any(|part| g.settings.screen.shows(part) && overlap(screen.at(part).rect, place));
    let place = p.ui.unit.design_rect(place);
    let below = p.ui.windows.over(place, 0., p.now, p.ui.motion) > 0.;
    p.ui.screen.party.wide = !taken && !below;
    p.ui.screen.party.viewed = p.ui.windows.viewed;
}

/// Draws the main screen. The first unit of a part is its upper left corner.
/// Parts never overlap, only the question box may cover something.
pub fn show(g: &Gate, p: &mut Paint<'_, '_>, screen: &Screen) {
    around_the_cards(g, p, screen);
    let seen = |part: &Part| g.settings.screen.shows(*part);
    for part in Part::ALL.into_iter().filter(seen) {
        let at = screen.at(part);
        if part == Part::Target {
            p.ui.screen.hover = super::view::bits::pointed(g, p.ui.hot.map(|h| h.0));
        }
        let by = below(part).map_or(0., |share| {
            let place = p.ui.unit.design_rect(at.rect);
            p.ui.windows.over(place, share, p.now, p.ui.motion)
        });
        let whole = |p: &mut Paint<'_, '_>| one(part)(g, p, at);
        match by {
            0. => p.part(at.rect, at.unit, whole),
            by if by < 1. => p.part(at.rect, at.unit, |p| p.faded(1. - by, whole)),
            _ => {}
        }
    }
}
/// How much of a part a window may cover before the part goes away, as half a
/// line looking out below a frame only disturbs. `None` for what stays.
fn below(part: Part) -> Option<f32> {
    match part {
        Part::Target | Part::Goal | Part::Log => Some(0.1),
        // On a low picture a large window takes the place of the bar too.
        Part::Turns | Part::Map | Part::Dock => Some(0.25),
        Part::Party | Part::Word | Part::Choice => None,
    }
}
/// A part that draws itself into its place.
type Show = fn(&Gate, &mut Paint<'_, '_>, Place);
fn one(part: Part) -> Show {
    match part {
        Part::Party => party::show,
        Part::Turns => turns::show,
        Part::Target => target::show,
        Part::Map => map::show,
        Part::Goal => goal::show,
        Part::Log => log::show,
        Part::Word => word::show,
        Part::Choice => choice::show,
        Part::Dock => dock::show,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> Wishes {
        serde_json::from_str(json).unwrap()
    }
    #[test]
    fn a_foreign_word_costs_only_itself() {
        let odd = r#"{"hidden":["map","moon",7,"map","choice"],"swapped":"no","log":"huge","tip_delay":3,"x":1}"#;
        let w = read(odd);
        assert_eq!(w.hidden, [Part::Map]);
        assert_eq!(
            (w.swapped, w.log, w.tip_delay),
            (false, LogSize::Small, 200)
        );
        for odd in ["{}", "[]", "null", "3"] {
            assert_eq!(read(odd), Wishes::default(), "{odd}");
        }
    }
    #[test]
    fn wishes_come_back_from_the_file() {
        for part in Part::ALL {
            for log in LogSize::ALL {
                let mut w = Wishes {
                    swapped: true,
                    log,
                    tip_delay: 500,
                    ..Wishes::default()
                };
                w.toggle(part);
                assert_eq!(w.shows(part), part == Part::Choice, "{part:?}");
                let file = serde_json::to_string(&w).unwrap();
                assert_eq!(read(&file), w, "{file}");
                w.toggle(part);
                assert!(w.shows(part), "{part:?}");
            }
        }
    }
}
