//! What a hand on the bar does: clicks, the wheel and everything carried.
use super::super::super::{
    carry::Verdict,
    gesture::{Kind, Touch},
    menu::Does,
    pick::Picked,
    spot::Key,
};
use super::*;
use hotbar::Edit;
use interface::Adjust;

const USELESS: &str = "Only things that can be used go on the bar.";

/// What a gesture on a spot of the bar means.
pub fn touch(g: &Gate, s: &mut Screen, t: &Touch) -> Option<Does> {
    let act = |a| Some(Does::Act(a));
    let place = match t.id {
        Id::Bar(n) => Some(usize::from(n)),
        id => numbered(id, MORE, hotbar::CELLS),
    };
    match t.kind {
        Kind::Wheel(by) => {
            let ours = place.is_some()
                || matches!(t.id, LOCK | PLUS | MINUS | PLATE | GROUND | Id::Divider(_))
                || numbered(t.id, TAB, LISTS.len()).is_some();
            if !ours || !by.is_finite() {
                return None;
            }
            let sum = s.bar.spare + by.clamp(-9., 9.);
            s.bar.spare = sum.fract();
            let steps = sum.trunc() as i32;
            if steps == 0 {
                return None;
            }
            if t.mods.shift {
                let off = if steps > 0 {
                    words::plus_off(g.bar_sight().rows)
                } else {
                    words::minus_off(g.bar_sight().rows)
                };
                return match off {
                    None => act(Action::Adjust(Adjust::Rows(steps.signum()))),
                    Some(_) => None,
                };
            }
            // Only the player's own order has parts that scroll.
            let deck = (g.own_bar().layout().spot(place?)?).deck;
            (g.bar_arranged()).then_some(Does::Act(Action::Bar(Edit::Scroll(deck, -steps))))
        }
        Kind::Click(_) => match t.id {
            Id::Bar(n) => act(Action::Bar(Edit::Press(n.into()))),
            LOCK => act(Action::Adjust(Adjust::Lock)),
            PLUS if words::plus_off(g.bar_sight().rows).is_none() => {
                act(Action::Adjust(Adjust::Rows(1)))
            }
            MINUS if words::minus_off(g.bar_sight().rows).is_none() => {
                act(Action::Adjust(Adjust::Rows(-1)))
            }
            PLATE => {
                escape(g, s);
                None
            }
            id => {
                let (show, list) = LISTS[numbered(id, TAB, LISTS.len())?];
                if matches!(s.show, Show::Taking(_)) && list == g.settings.tab {
                    s.show = show;
                    return None;
                }
                // The tab that is open already leads back to the own order.
                (list != 0 || g.settings.tab != 0).then_some(Does::Act(Action::Tab(list)))
            }
        },
        _ => None,
    }
}
/// Takes a filter by a cost off again. False when there is none.
pub fn escape(g: &Gate, s: &mut Screen) -> bool {
    let on = matches!(s.show, Show::Taking(_));
    if on {
        s.show = listed(g.settings.tab);
    }
    on
}

/// The corner of a cell belongs to the cell: a pull on it lifts the thing.
pub fn load(id: Id) -> Option<Load> {
    numbered(id, MORE, hotbar::CELLS).map(|n| Load::Bar(n as u8))
}

/// What a carried load would put on the bar.
fn source(g: &Gate, load: Load, picked: &Picked) -> Option<Result<Source, &'static str>> {
    let window = |tile| Some(Ok(Source::Window(tile)));
    match load {
        Load::Bar(n) => Some(Ok(Source::Place(n.into()))),
        Load::Card(plan) if old::can_pin(plan) => window(Tile::Skill(plan)),
        Load::Card(_) => Some(Err(USELESS)),
        Load::Power(p) => window(Tile::Blood(p)),
        Load::Items(_) => {
            let [key] = picked.keys[..] else {
                return Some(Err("Take one thing at a time."));
            };
            let item = match key {
                Key::Kind(item) => item,
                Key::Exact(mark) => g.campaign.bag.by_mark(mark)?.item,
            };
            // The bar offers the same things by itself.
            let good = old::USABLE.contains(&item) && old::offered(&g.campaign, item) > 0;
            Some(if good {
                Ok(Source::Window(Tile::Use(item)))
            } else {
                Err(USELESS)
            })
        }
        _ => None,
    }
}
/// Remembers what the hand holds, so that the next picture shows the result.
/// `column` is where a divider would stand, from the places of the group.
pub fn hold(g: &Gate, s: &mut Screen, load: Option<(Load, &Picked, Id)>, column: Option<u8>) {
    s.bar.lifted = load.and_then(|l| {
        let known = s.bar.lifted.filter(|k| k.0 == l.0);
        known.or_else(|| Some((l.0, g.campaign.party.lead, lifted(g, l.0)?)))
    });
    s.bar.held = load.and_then(|(load, picked, onto)| {
        if let Load::Divider(which) = load {
            return Some(Held::Divider(which, column?));
        }
        let over = match onto {
            Id::Bar(n) => Some(n),
            _ => None,
        };
        match source(g, load, picked)?.ok()? {
            Source::Place(_) if g.bar_sight().locked => None,
            source => Some(Held::Thing(source, over)),
        }
    });
}
/// What a hand takes from the bar. A divider counts as an empty place.
fn lifted(g: &Gate, load: Load) -> Option<Tile> {
    match load {
        Load::Bar(n) => g.bar_picture().get(usize::from(n)).copied(),
        Load::Divider(_) => Some(Tile::Gap),
        _ => None,
    }
}
/// Another person stepped forward or another thing stands on the place since
/// the hand took it. Letting go would move something the player never touched.
pub fn strayed(g: &Gate, s: &State) -> bool {
    s.lifted.is_some_and(|(load, who, tile)| {
        who != g.campaign.party.lead || lifted(g, load) != Some(tile)
    })
}
/// Whether the thing would stand on the very place it is held over.
fn landed(g: &Gate, source: Source, next: &Picture, place: u8) -> bool {
    next.get(usize::from(place)) == Some(&held_tile(source, &g.bar_picture()))
}
/// Whether the drop is possible. None when it is no business of the bar.
pub fn verdict(g: &Gate, load: Load, picked: &Picked, onto: Id) -> Option<Verdict> {
    let no = |why: &'static str| Some(Verdict::No(why.into()));
    if let Load::Bar(n) = load
        && g.bar_picture().get(usize::from(n)) == Some(&Tile::Gap)
    {
        return no("Nothing here.");
    }
    match (onto, source(g, load, picked)?) {
        (Id::Bar(_), Err(why)) => no(why),
        (Id::Bar(place), Ok(source)) => match g.bar_preview(source, place.into()) {
            // A locked bar moves nothing to make room.
            Ok(Some(next)) if !landed(g, source, &next, place) => {
                Some(Verdict::Yes("It goes to the first free place".into()))
            }
            Ok(_) => Some(Verdict::Yes("Put it here".into())),
            Err(why) => no(why),
        },
        (Id::World, Ok(Source::Place(_))) if !g.bar_arranged() => no(hotbar::ONLY_ALL),
        (Id::World, Ok(Source::Place(_))) if g.bar_sight().locked => no(hotbar::LOCKED),
        (Id::World, Ok(Source::Place(_))) => Some(Verdict::Yes("Take it off the bar".into())),
        _ => None,
    }
}
/// What the drop does.
pub fn drop(g: &Gate, s: &State, load: Load, picked: &Picked, onto: Id) -> Option<Does> {
    if strayed(g, s) {
        return None;
    }
    let edit = match (load, onto) {
        (Load::Divider(_), _) => match s.held? {
            Held::Divider(which, column) => Edit::Divide(which.into(), column.into()),
            Held::Thing(..) => return None,
        },
        (Load::Bar(n), Id::World) => Edit::Clear(n.into()),
        (_, Id::Bar(place)) => Edit::Put(source(g, load, picked)?.ok()?, place.into()),
        _ => return None,
    };
    Some(Does::Act(Action::Bar(edit)))
}
