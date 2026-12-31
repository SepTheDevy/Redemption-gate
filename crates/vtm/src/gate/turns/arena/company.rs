//! Who stands in the party and what they carry when they reach a fight.
//!
//! The story is played on paper from the first night on. Every recruit,
//! reward, lesson and piece of kit comes from the game's own functions, so a
//! party is exactly as strong as its journey allows.
use super::*;
use party::Person::{self, *};

mod growth;
mod kit;
mod route;
#[cfg(test)]
mod tests;

/// A script that skips ahead still has to meet every normal checkpoint rule.
/// Use the actual party, journal, training and prior victories for that leg.
pub(in crate::gate) fn chapter(n: u8) -> Option<Campaign> {
    let room = prague::Room::Place(n);
    let mut branch = None;
    let direct = route::play(|c, _| {
        if c.journey.room == room && c.valid() {
            return true;
        }
        // The abbreviated route jumps across connecting streets. Walk the
        // actual links to optional rooms without crossing a sealed door.
        if branch.is_none()
            && let prague::Room::Place(at) = c.journey.room
        {
            let story = &c.journey.story;
            let mut queue = std::collections::VecDeque::from([at]);
            let mut seen = std::collections::BTreeSet::from([at]);
            'search: while let Some(from) = queue.pop_front() {
                for (_, to, entry) in prague::Room::Place(from).exits() {
                    let prague::Room::Place(to) = to else {
                        continue;
                    };
                    if story.sealed(from, to).is_some() || !seen.insert(to) {
                        continue;
                    }
                    if to == n {
                        let visit = c.clone().enter(room, entry);
                        if visit.valid() {
                            branch = Some(visit);
                        }
                        break 'search;
                    }
                    queue.push_back(to);
                }
            }
        }
        false
    });
    direct.or(branch)
}

/// The campaign as it stands when this scene begins by itself, or where it waits for the company.
pub(in crate::gate) fn before(cue: prague::dialogue::Cue) -> Option<Campaign> {
    let at = |c: &Campaign, ready: &dyn Fn(&chronicle::Story, u8) -> bool| match c.journey.room {
        prague::Room::Place(n) => ready(&c.journey.story, n) && c.valid(),
        _ => false,
    };
    route::play(|c, _| at(c, &|s, n| s.entry(n) == Some(cue)))
        .or_else(|| at_court(cue))
        .or_else(|| route::play(|c, _| at(c, &|s, n| s.awaits(n, cue))))
}

/// From the nightmare to the last errand nobody fights, so the short route skips it.
fn at_court(cue: prague::dialogue::Cue) -> Option<Campaign> {
    use chronicle::Commission::{Audience, Carrying, Delivered, Missing, Window};
    use prague::{Room::Place, dialogue::Cue};
    let (room, now) = match cue {
        Cue::MissingWindow => (20, Window),
        Cue::Missing => (6, Missing),
        Cue::Brandl => (23, Audience),
        Cue::Exchange => (21, Carrying),
        Cue::ReturnArm => (23, Delivered),
        _ => return None,
    };
    let mut c = route::play(|c, _| c.party.has(Serena) && c.journey.room == Place(17))?;
    let story = &mut c.journey.story;
    story.court.progress = now;
    if cue == Cue::ReturnArm {
        (story.tunnels.met, story.tunnels.aftermath) = (true, true);
        story.tunnels.arm = true;
        // Václav, who kept it.
        story.floors.entry(38).or_default().defeated.push(211);
    }
    let c = c.enter(Place(room), 0);
    c.valid().then_some(c)
}

/// Christof, Wilhem and Serena at their haven, as the save check wants them.
#[cfg(test)]
pub(in crate::gate) fn at_home() -> Campaign {
    route::play(|c, _| c.party.has(Serena) && c.journey.room == prague::Room::Place(17))
        .unwrap_or_default()
}

/// The party of an ordinary player at the door of this fight. Its room is
/// untouched: nobody there is beaten and nothing has been earned yet.
#[cfg(test)]
pub(super) fn campaign(e: &Encounter) -> Campaign {
    // Some groups never stand together in the story. Take whoever is first.
    let mut c = route::walk(e, |open| e.foes.iter().all(|k| open.contains(k)))
        .or_else(|| route::walk(e, |open| e.foes.iter().any(|k| open.contains(k))))
        .unwrap_or_else(|| panic!("{} is not on the way", e.id));
    arrive(&mut c);
    c
}

/// The campaign at the first beat of the story that a test asks for.
#[cfg(test)]
pub(in crate::gate) fn story(suits: impl Fn(&Campaign) -> bool) -> Campaign {
    route::play(|c, _| suits(c)).expect("a beat of the story")
}
/// The whole story. `visit` may have a hand in it before every beat.
#[cfg(test)]
pub(in crate::gate) fn retell(mut visit: impl FnMut(&mut Campaign)) {
    route::play(|c, _| {
        visit(c);
        false
    });
}

/// Party slot of each member. The lead is always Christof.
fn members(c: &Campaign) -> Vec<Person> {
    let others = c.party.others.iter().map(|m| m.person);
    std::iter::once(c.party.lead).chain(others).collect()
}

/// Do something with one member's own sheet, bag and blood.
fn with<T>(c: &mut Campaign, who: Person, f: impl FnOnce(&mut Campaign) -> T) -> T {
    let i = c
        .party
        .index(who)
        .unwrap_or_else(|| panic!("{who:?} is away"));
    c.swap_sheet(i);
    let out = f(c);
    c.swap_sheet(i);
    out
}

/// How the party looks when the group sees it. The saved standard runs start
/// their legs with one or two open wounds and a third to half of their blood,
/// but with four to twenty flasks. Here the flasks are few and the blood is
/// three quarters full.
#[cfg(test)]
fn arrive(c: &mut Campaign) {
    // The game itself sets the first night, and the morning heals all of it.
    if c.journey.room == prague::Room::Night
        || c.journey.room == prague::Room::Mines && c.floor == 1
    {
        return;
    }
    let (wounds, blood) = match c.journey.room {
        // From the Teutons' cells the only way is up and out.
        prague::Room::Place(49..=52) => (2, 3),
        // Christof wakes with half his blood gone and nobody at his side.
        prague::Room::Place(75..=77) => (1, 2),
        _ => (1, 3),
    };
    for who in members(c) {
        with(c, who, |c| {
            c.wounds = wounds;
            c.bashing = 0;
            c.willpower = c.willpower.min(5);
            c.bag.sheathed = false;
            if let Some(v) = &mut c.journey.vitae {
                v.pool = v.limits().0 * blood / 4;
                v.spent = 0;
                v.aggravated = 0;
            }
        });
    }
}

/// Old finds and plain weapons for each member in party order. Nobody has to be
/// there for the last sets.
#[cfg(test)]
pub(super) fn gear(c: &mut Campaign, sets: &[Vec<Item>]) {
    for (who, items) in members(c).into_iter().zip(sets) {
        kit::gear(c, who, items);
    }
}

#[cfg(test)]
/// Everything they own follows the rules from before edition 1, so a report
/// stays comparable with those of earlier versions.
pub(super) fn old_gear(c: &mut Campaign) {
    for who in members(c) {
        with(c, who, |c| {
            for p in &mut c.bag.pieces.0 {
                p.edition = 0;
            }
        });
    }
    for p in &mut c.stored.0 {
        p.edition = 0;
    }
}

/// The same party deep into a long stretch without a haven. Aggravated wounds
/// do not close on the road. Nothing else changes, so a fight that goes worse
/// goes worse for the wounds.
#[cfg(test)]
pub(super) fn wear(c: &mut Campaign) {
    for who in members(c) {
        with(c, who, |c| {
            c.wounds = 3;
            c.bashing = 0;
            if let Some(v) = &mut c.journey.vitae {
                v.aggravated = 2;
            }
        });
    }
}
