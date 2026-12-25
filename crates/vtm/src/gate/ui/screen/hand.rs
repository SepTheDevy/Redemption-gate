//! The hand on the main screen: which part a spot belongs to, and what that
//! part answers. The parts know themselves what a gesture on them means, here
//! they are only asked. Every part has numbers of its own for its spots, so
//! the number is enough to find it.
use super::{
    super::{
        carry::{Load, Verdict},
        gesture::Touch,
        look::Held,
        menu::{Does, Line},
        pick::Picked,
        spot::{Button, Id, Point},
        tip::{Tip, Tone},
        view::{
            State, arms, bar, bits, choice, close, cost, goal, line, log, map, party, portrait,
            target, turns,
        },
    },
    dock::lay::Group,
    place::Part,
};
use crate::gate::{Action, Gate, bar::Tile};
use vtm_platform::input::Dik;

/// Who answers for a spot. The group at the lower edge has several owners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Party,
    Turns,
    Target,
    Map,
    Goal,
    Log,
    Choice,
    Bar,
    Portrait,
    Arms,
    Cost,
    Line,
    Close,
}

/// None for the world, for windows and for everything above them.
pub fn owner(id: Id) -> Option<Owner> {
    Some(match id {
        Id::Face(_) | Id::Button(Button::Party | Button::Sneak | Button::Group) => Owner::Party,
        Id::Actor(_) => Owner::Turns,
        Id::Log(_) => Owner::Log,
        Id::Bar(_) | Id::Divider(_) => Owner::Bar,
        close::ID => Owner::Close,
        Id::Button(Button::Other(n)) => match n {
            // With the corners of all 56 places.
            700..=799 => Owner::Bar,
            1000..=1099 => Owner::Portrait,
            1100..=1199 => Owner::Arms,
            1200..=1299 => Owner::Cost,
            1300..=1399 => Owner::Line,
            1400..=1499 => Owner::Close,
            1500..=1599 => Owner::Choice,
            2000..=2999 => Owner::Turns,
            3000..=3099 => Owner::Target,
            3100..=3199 => Owner::Map,
            3200..=3299 => Owner::Goal,
            3300..=3999 => Owner::Party,
            4000..=4999 => Owner::Log,
            _ => return None,
        },
        _ => return None,
    })
}

/// As many lines as the log has room for in the picture.
fn room(g: &Gate) -> usize {
    let [_, high] = g.arranged(g.layout().pixels).at(Part::Log).units();
    (high / 27.).ceil().max(1.) as usize
}

/// What the player did there. One click can mean more than one thing.
pub fn touch(g: &Gate, s: &mut State, t: &Touch) -> Vec<Does> {
    match owner(t.id) {
        Some(Owner::Party) => party::touch(g, &party::view(g, s), t),
        Some(owner) => one(g, s, t, owner).into_iter().collect(),
        None => Vec::new(),
    }
}
fn one(g: &Gate, s: &mut State, t: &Touch, owner: Owner) -> Option<Does> {
    match owner {
        Owner::Party => None,
        Owner::Turns => turns::touch(g, &turns::view(g, s)?, &mut s.turns, t),
        Owner::Target => target::touch(&target::view(g, s)?, t),
        Owner::Map => map::touch(&map::view(g, s), t),
        Owner::Goal => goal::touch(&goal::view(g), t),
        Owner::Log => log::touch(&log::view(g, s, room(g)), s, t),
        Owner::Choice => choice::touch(&choice::view(g, s)?, s, t),
        Owner::Bar => bar::touch(g, s, t),
        Owner::Portrait => portrait::touch(&portrait::view(g, s), s, t),
        Owner::Arms => arms::touch(&arms::view(g, s), s, t),
        Owner::Cost => cost::touch(&cost::view(g, s), s, t),
        Owner::Line => line::touch(&line::view(g, s), s, t),
        Owner::Close => close::touch(&close::view(g, s), s, t),
    }
}
/// The tooltip of a spot. `long` asks for everything there is to say.
pub fn tip(g: &Gate, s: &State, id: Id, long: bool) -> Option<Tip> {
    match owner(id)? {
        Owner::Party => party::view(g, s).tip(id).cloned(),
        Owner::Turns => turns::view(g, s)?.tip(id).cloned(),
        Owner::Target => target::view(g, s)?.tip(id).cloned(),
        Owner::Map => map::view(g, s).tip(id).cloned(),
        Owner::Goal => goal::view(g).tip(id).cloned(),
        Owner::Log => log::view(g, s, room(g)).tip(g, id),
        Owner::Choice => choice::tip(g, &choice::view(g, s)?, id),
        Owner::Bar => bar::tip(g, id, long),
        Owner::Portrait => portrait::tip(g, &portrait::view(g, s), id),
        Owner::Arms => arms::tip(g, &arms::view(g, s), id),
        Owner::Cost => cost::tip(g, &cost::view(g, s), id),
        Owner::Line => line::tip(g, &line::view(g, s), id),
        Owner::Close => close::tip(g, &close::view(g, s), id),
    }
}
/// The menu of the right button, with its title.
pub fn menu(g: &Gate, s: &State, id: Id) -> Option<(String, Vec<Line>)> {
    if let Id::Act(Action::Target(i)) = id {
        // With Alt the right button marks the place instead.
        let here = g.offers_menu(i) && !g.keys.alt();
        return here.then(|| (g.units[i].name().into(), bits::foe_menu(g, i)));
    }
    match owner(id)? {
        Owner::Party => party::view(g, s).menu(id),
        Owner::Turns => turns::view(g, s)?.menu(id),
        Owner::Target => target::view(g, s)?.menu(id),
        Owner::Map => map::view(g, s).menu(id),
        Owner::Goal => goal::view(g).menu(id),
        Owner::Log => log::view(g, s, room(g)).menu(id),
        Owner::Bar => bar::menu(g, id),
        Owner::Portrait => portrait::menu(g, &portrait::view(g, s), id),
        Owner::Arms => arms::menu(&arms::view(g, s), id),
        Owner::Choice | Owner::Cost | Owner::Line | Owner::Close => None,
    }
}

/// Whether a part takes a load. None when no part has a say in it.
pub fn verdict(g: &Gate, load: Load, picked: &Picked, onto: Id) -> Option<Verdict> {
    bar::verdict(g, load, picked, onto)
}
/// What letting go of a load does. None when no part has a say in it.
pub fn drop(
    g: &Gate,
    s: &mut State,
    load: Load,
    picked: &Picked,
    onto: Id,
    at: Point,
) -> Option<Does> {
    bar::hold(g, s, Some((load, picked, onto)), column(g, load, at));
    let does = bar::drop(g, &s.bar, load, picked, onto);
    bar::hold(g, s, None, None);
    does
}
/// Whether the bar changed under a carried thing. The hand lets go then.
pub fn strayed(g: &Gate, s: &State) -> bool {
    bar::strayed(g, &s.bar)
}
/// The column a carried divider would stand in front of.
fn column(g: &Gate, load: Load, at: Point) -> Option<u8> {
    let Load::Divider(which) = load else {
        return None;
    };
    let sight = g.bar_sight();
    let place = g.arranged(g.layout().pixels).at(Part::Dock);
    let cuts = g.own_bar().layout().dividers().map(|c| c as u8);
    let group = Group::new(place, sight.rows as u8, cuts, g.settings.screen.swapped);
    // The group takes the pointer in real pixels and finds its own units.
    Some(group.cut(which, at))
}

/// How a load from the bar or a book looks at the pointer.
pub fn held(g: &Gate, load: Load) -> Held {
    let tile = match load {
        Load::Bar(n) => g.bar_picture().get(usize::from(n)).copied(),
        Load::Card(plan) => Some(Tile::Skill(plan)),
        Load::Power(p) => Some(Tile::Blood(p)),
        _ => None,
    };
    let tile = tile.filter(|t| *t != Tile::Gap);
    let mut held = Held::default();
    held.icons[0] = tile.map(|t| (g.face(t).2, Tone::Plain));
    held
}

/// Before every picture: the parts that remember something look at the game
/// once more. `hot` is the spot under the pointer.
pub fn prepare(
    g: &mut Gate,
    s: &mut State,
    hot: Option<Id>,
    load: Option<(Load, &Picked, Id)>,
    at: Point,
) {
    bar::settle(g, s, hot);
    let g = &*g;
    let column = load.and_then(|l| column(g, l.0, at));
    bar::hold(g, s, load, column);
    map::refresh(g, &mut s.map);
    s.hover = bits::pointed(g, hot);
    if let Some(v) = choice::view(g, s) {
        choice::point(&v, s, hot);
    }
}
/// Esc, when nothing above the screen wants it. False when no part does.
pub fn escape(g: &Gate, s: &mut State) -> bool {
    bar::escape(g, s)
}
/// A key while the question box waits. None when the key is none of its own.
pub fn press(g: &Gate, s: &mut State, key: Dik) -> Option<Option<Does>> {
    let v = choice::view(g, s)?;
    if !v.kind.asks() {
        return None;
    }
    let does = choice::press(&v, s, key);
    (does.is_some() || matches!(key, Dik::UP | Dik::DOWN)).then_some(does)
}
