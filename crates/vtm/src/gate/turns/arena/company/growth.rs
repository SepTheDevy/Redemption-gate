//! What an ordinary player learns, and in which order.
use super::*;
use training::{AUSPEX, BONE, FORTITUDE, OBFUSCATE, POWER, PROTEAN, SPEED};

const MELEE: usize = 0;
const FIREARMS: usize = 4;
const STRENGTH: usize = 5;
const DEXTERITY: usize = 6;
const STAMINA: usize = 7;

/// At most this part of the experience is spent. Christof ended the recorded
/// Explore and Clear runs with 52, 57, 74 and 83 percent of his gone, which is
/// two thirds on average.
const SPENT: (u32, u32) = (3, 4);

/// Each one's own weapon first, then what the clan teaches and the body.
fn plan(who: Person, modern: bool) -> &'static [usize] {
    match who {
        Christof if modern => &[SPEED, STAMINA, FIREARMS, DEXTERITY, POWER, MELEE, STRENGTH],
        Christof => &[MELEE, SPEED, STAMINA, POWER, DEXTERITY, STRENGTH],
        Wilhem => &[MELEE, POWER, STAMINA, SPEED, DEXTERITY, STRENGTH],
        Serena => &[MELEE, FORTITUDE, DEXTERITY, BONE, STAMINA, AUSPEX],
        Erik => &[MELEE, FORTITUDE, DEXTERITY, STAMINA, PROTEAN, STRENGTH],
        Pink => &[FIREARMS, SPEED, STAMINA, DEXTERITY, POWER],
        Lily => &[FIREARMS, SPEED, DEXTERITY, STAMINA, AUSPEX],
        Samuel => &[FIREARMS, OBFUSCATE, DEXTERITY, STAMINA, POWER],
    }
}

/// An evening of lessons for everybody. The game's own purchase decides what
/// may be learned and what it costs.
pub(super) fn study(c: &mut Campaign) {
    let modern = c.journey.story.legacy.is_some();
    for who in members(c) {
        with(c, who, |c| {
            for &i in plan(who, modern) {
                let saved = c.clone();
                learn(c, i);
                if c.spent_xp() * SPENT.1 > c.xp() * SPENT.0 {
                    *c = saved;
                }
            }
        });
    }
}

/// Ask for a lesson at the sarcophagus.
fn learn(c: &mut Campaign, i: usize) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut g = Gate::new(1, std::mem::take(c), None);
    g.map = nav::Map::practice_floor();
    let mut u = Unit::new(1, 1, Kind::Christof, [0.; 3], 0);
    u.person = Some(g.campaign.party.lead);
    g.units.push(u);
    g.sites.push(sarcophagus());
    g.train(&h, i);
    *c = g.campaign;
}

pub(super) fn sarcophagus() -> Site {
    Site {
        stand: None,
        container: false,
        key: 1,
        id: 1,
        at: [0.; 3],
        cell: 0,
        kind: SiteKind::Prague(prague::Visit::Coffin),
        name: "Sarcophagus",
        loot: Vec::new(),
        used: false,
    }
}

/// The names say the same as the game's own list of lessons.
#[test]
fn lessons_keep_their_places() {
    let own = [MELEE, FIREARMS, STRENGTH, DEXTERITY, STAMINA];
    let names = ["Melee", "Firearms", "Strength", "Dexterity", "Stamina"];
    assert_eq!(own.map(training::lesson_name), names);
}
