//! What stands in the windows. Every window belongs to one part with a file of
//! its own, and nobody else draws or answers there. The frame, the screen and
//! the commands reach a part only through here.
//!
//! While it is asked, a part says what should happen and does nothing itself:
//! it hands back commands, its own ones as a `Deed`. `READY` in its file says
//! whether its window has taken over from the old one.
//!
//! While something is drawn and in `tip`, `menu` and `load`, `g.ui` is empty:
//! the interface is lent to whoever draws (`p.ui`). What a part needs there it
//! writes into its own memory in `look`.
use super::super::{
    ask::{Reply, Then},
    carry::{Load, Verdict},
    flow::Order,
    gesture::{Kind, Mods, Touch},
    look::{Foot, Head, Paint, Tab, beside_tabs},
    menu::{Does, Line},
    spot::{Button, Id, List, Rect, Traits},
    tip::Tip,
    view,
    window::{Win, Windows},
    wire::Behind,
};
use crate::{
    gate::{Gate, Panel, party::Person},
    live::Handle,
};
use vtm_platform::input::Dik;

pub mod character;
pub mod foe;
pub mod help;
pub mod journal;
pub mod loot;
pub mod map;
pub mod menus;
pub mod party;
pub mod saves;
pub mod settings;
pub mod storage;
pub mod talk;
pub mod trade;

/// What a part answers. All of it may be left out.
pub(in crate::gate) trait Page {
    /// Something happened to one of its places: a click, a wheel, a drag.
    fn touch(&self, _g: &Gate, _s: &mut view::State, _t: &Touch) -> Vec<Does> {
        vec![]
    }
    fn tip(&self, _g: &Gate, _s: &view::State, _id: Id, _long: bool) -> Option<Tip> {
        None
    }
    fn menu(&self, _g: &Gate, _s: &view::State, _id: Id) -> Option<(String, Vec<Line>)> {
        None
    }
    /// What is carried when somebody drags this row or button. A `Load::Card`
    /// or `Load::Power` finds its way to the bar by itself.
    fn load(&self, _g: &Gate, _s: &view::State, _id: Id) -> Option<Load> {
        None
    }
    /// Whether one of its places takes a load. None when it has no say there.
    fn takes(&self, _g: &Gate, _s: &view::State, _load: Load, _onto: Id) -> Option<Verdict> {
        None
    }
    /// The load was let go there. None when it has no say there.
    fn drop(&self, _g: &Gate, _s: &mut view::State, _l: Load, _onto: Id) -> Option<Vec<Does>> {
        None
    }
    /// A key while its window is in front. None lets it pass.
    fn press(&self, _g: &Gate, _s: &mut view::State, _k: Dik, _m: Mods) -> Option<Vec<Does>> {
        None
    }
    /// Before every picture in which it is seen.
    fn look(&self, _g: &mut Gate, _s: &mut view::State, _w: &Windows) {}
    /// Once in every frame, open or not, when it is ready. Must be cheap. Here
    /// a part opens and closes its own window when the game wants it.
    fn watch(&self, _g: &mut Gate, _h: &Handle) {}
    /// Its window opened in place of this old one: which chest, which creature,
    /// after which rest. What the old window did on opening happens here.
    fn called(&self, _g: &mut Gate, _old: Panel) {}
    /// The answer to a question it asked with `Then::Game(n)`.
    fn reply(&self, _g: &mut Gate, _h: &Handle, _n: u16, _reply: &Reply) {}
}

macro_rules! parts {
    ($($part:ident $field:ident $numbers:pat => $($at:ident)::+;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Part { $($part,)+ }
        /// What the parts remember between two pictures. Nothing of it is saved.
        #[derive(Default)]
        pub struct Memory { $(pub $field: $($at)::+::State,)+ }
        /// What the parts do themselves.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub enum Deed { $($part($($at)::+::Deed),)+ }
        impl Part {
            pub const ALL: &[Self] = &[$(Self::$part,)+];
            /// The part a `Button::Other(n)` or a `Then::Game(n)` belongs to.
            pub fn numbered(n: u16) -> Option<Self> {
                match n {
                    $($numbers => Some(Self::$part),)+
                    _ => None,
                }
            }
            fn page(self) -> &'static dyn Page {
                match self { $(Self::$part => &$($at)::+::Own,)+ }
            }
            pub fn ready(self) -> bool {
                match self { $(Self::$part => $($at)::+::READY,)+ }
            }
        }
        impl Deed {
            #[allow(unreachable_code, unused_variables)]
            pub(in crate::gate) fn run(self, g: &mut Gate, h: &Handle) {
                match self { $(Self::$part(d) => $($at)::+::run(g, h, d),)+ }
            }
        }
    };
}
parts! {
    Frame frame 5000..=5099 => character;
    Bag bag 5100..=5199 => character::bag;
    Sheet sheet 5200..=5399 => character::sheet;
    Powers powers 5400..=5599 => character::powers;
    Moves moves 5600..=5799 => character::moves;
    Defenses defenses 5800..=5899 => character::defenses;
    Party party 5900..=5999 => party;
    Loot loot 6000..=6099 => loot;
    Storage storage 6100..=6199 => storage;
    Trade trade 6200..=6299 => trade;
    Foe foe 6300..=6499 => foe;
    Journal journal 6500..=6699 => journal;
    Map map 6700..=6899 => map;
    Talk talk 6900..=6999 => talk;
    Settings settings 7000..=7499 => settings;
    Saves saves 7500..=7799 => saves;
    Menus menus 7800..=7899 => menus;
    Help help 7900..=7999 => help;
}

impl Part {
    /// Whom a place in a window belongs to.
    pub fn of(id: Id) -> Option<Self> {
        Some(match id {
            Id::Button(Button::Other(n)) => return Self::numbered(n),
            Id::Worn(..) => Self::Bag,
            Id::Row(list, _) => match list {
                List::Fits => Self::Bag,
                List::Traits => Self::Sheet,
                List::Creature => Self::Foe,
                List::Powers => Self::Powers,
                List::Moves => Self::Moves,
                List::Defenses => Self::Defenses,
                List::Quests | List::People | List::Lines => Self::Journal,
                List::Places => Self::Map,
                List::Answers => Self::Talk,
                List::Settings | List::Keys => Self::Settings,
                List::Saves => Self::Saves,
                List::Help => Self::Help,
                _ => return None,
            },
            _ => return None,
        })
    }
    /// The parts that are seen in a window, the frame first.
    pub fn seen(win: Win, page: u8) -> &'static [Self] {
        use super::super::window::{BAG, MOVES, POWERS, SHEET};
        match win {
            Win::Character => match page {
                BAG => &[Self::Frame, Self::Bag],
                SHEET => &[Self::Frame, Self::Sheet],
                POWERS => &[Self::Frame, Self::Powers],
                MOVES => &[Self::Frame, Self::Moves],
                _ => &[Self::Frame, Self::Defenses],
            },
            Win::Party => &[Self::Party],
            Win::Trade => &[Self::Trade],
            Win::Journal => &[Self::Journal],
            Win::Map => &[Self::Map],
            Win::Loot => &[Self::Loot],
            Win::Storage => &[Self::Storage],
            Win::Foe(_) => &[Self::Foe],
            Win::Settings => &[Self::Settings],
            Win::Saves => &[Self::Saves],
            Win::Help => &[Self::Help],
            Win::Pause | Win::End => &[Self::Menus],
            Win::Examine | Win::Tip(_) => &[],
        }
    }
    pub(in crate::gate) fn touch(self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        self.page().touch(g, s, t)
    }
    pub(in crate::gate) fn tip(self, g: &Gate, s: &view::State, id: Id, long: bool) -> Option<Tip> {
        self.page().tip(g, s, id, long)
    }
    pub(in crate::gate) fn menu(
        self,
        g: &Gate,
        s: &view::State,
        id: Id,
    ) -> Option<(String, Vec<Line>)> {
        self.page().menu(g, s, id)
    }
}

/// Whether this page of a window has taken over from the old one.
pub fn stands(win: Win, page: u8) -> bool {
    Part::seen(win, page).iter().all(|p| p.ready())
}

/// Draws an open window.
pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>, win: Win) {
    match win {
        Win::Character => character::show(g, p),
        Win::Party => party::show(g, p),
        Win::Trade => trade::show(g, p),
        Win::Journal => journal::show(g, p),
        Win::Map => map::show(g, p),
        Win::Loot => loot::show(g, p),
        Win::Storage => storage::show(g, p),
        Win::Foe(n) => foe::show(g, p, n),
        Win::Settings => settings::show(g, p),
        Win::Saves => saves::show(g, p),
        Win::Help => help::show(g, p),
        Win::Pause => menus::pause(g, p),
        Win::End => menus::end(g, p),
        // The card of a thing belongs to the grids, a kept tooltip to the kit.
        Win::Examine | Win::Tip(_) => {}
    }
}

/// The parts that are drawn without a window: the start menu and a talk.
fn loose(g: &Gate) -> &'static [Part] {
    match g.backdrop() {
        Some(Behind::Title) => &[Part::Menus],
        Some(Behind::Scene) if g.story.shop.is_none() => &[Part::Talk],
        _ => &[],
    }
}
/// Lets everything that is seen look at the game before it is drawn.
pub(in crate::gate) fn look(g: &mut Gate, s: &mut view::State, w: &Windows) {
    for window in w.drawn() {
        for part in Part::seen(window.win, window.page) {
            part.page().look(g, s, w);
        }
    }
    for part in loose(g) {
        part.page().look(g, s, w);
    }
}
pub(in crate::gate) fn called(g: &mut Gate, win: Win, page: u8, old: Panel) {
    for part in Part::seen(win, page) {
        part.page().called(g, old);
    }
}
/// Once in every frame.
pub(in crate::gate) fn watch(g: &mut Gate, h: &Handle) {
    if !g.new_screen() {
        return;
    }
    // The window of the kit's own tests stands in the place of the loot.
    #[cfg(test)]
    if g.ui.wire.probe.is_some() {
        return;
    }
    for part in Part::ALL.iter().filter(|p| p.ready()) {
        part.page().watch(g, h);
    }
}
/// A key for the window in front, its page before its frame.
pub(in crate::gate) fn press(g: &Gate, s: &mut view::State, k: Dik, m: Mods) -> Option<Vec<Does>> {
    let open = g.ui.windows.drawn().iter().rev();
    let front = open
        .filter(|w| w.dies.is_none() && !matches!(w.win, Win::Tip(_)))
        .map(|w| Part::seen(w.win, w.page))
        .next();
    let covered = front.is_some();
    let parts = front.unwrap_or_else(|| loose(g));
    let taken = parts.iter().rev().find_map(|p| p.page().press(g, s, k, m));
    // A talk behind an open window is not answered by chance.
    taken.or_else(|| (covered && talk::covered(g, k)).then(Vec::new))
}
pub(in crate::gate) fn load(g: &Gate, s: &view::State, id: Id) -> Option<Load> {
    Part::of(id)?.page().load(g, s, id)
}
pub(in crate::gate) fn takes(g: &Gate, s: &view::State, load: Load, onto: Id) -> Option<Verdict> {
    Part::of(onto)?.page().takes(g, s, load, onto)
}
pub(in crate::gate) fn dropped(
    g: &Gate,
    s: &mut view::State,
    load: Load,
    onto: Id,
) -> Option<Vec<Does>> {
    Part::of(onto)?.page().drop(g, s, load, onto)
}
pub(in crate::gate) fn reply(g: &mut Gate, h: &Handle, then: Then, reply: &Reply) {
    if let Then::Game(n) = then
        && let Some(part) = Part::numbered(n)
    {
        part.page().reply(g, h, n, reply);
    }
}
/// Whether the new parts draw what happens in the running scene. Films, credits
/// and journeys keep their own pictures.
pub(in crate::gate) fn scene(g: &Gate) -> bool {
    let s = &g.story;
    if s.film.is_some() || !s.credits.is_empty() || s.castle_ms > 0 || s.road.is_some() {
        false
    } else if s.shop.is_some() {
        trade::READY
    } else {
        // A line that the scene speaks by itself is written there as well.
        let said = s.originals.bark().is_some() || g.ui.screen.windows.talk.rests();
        (s.talk.is_some() || said) && talk::READY
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::ui::{
        older,
        screen::hand::{Owner, owner},
    };

    #[test]
    fn every_number_has_one_owner() {
        for n in 0..=u16::MAX {
            let part = Part::numbered(n);
            let of = owner(Id::Button(Button::Other(n)));
            match part {
                Some(p) => assert_eq!(of, Some(Owner::Window(p)), "{n}"),
                None => assert!(!matches!(of, Some(Owner::Window(_))), "{n}"),
            }
        }
    }

    /// An old window and the new one with the same things never both stand.
    #[test]
    fn old_and_new_windows_take_turns() {
        let single = [Win::Foe(3), Win::Pause, Win::End];
        for win in Win::NAMED.into_iter().chain(single) {
            for page in 0..5 {
                let old = older::panel(win, page);
                if stands(win, page) {
                    assert_eq!(old, None, "{win:?} {page}");
                }
                if let Some((w, n)) = old.and_then(older::newer) {
                    assert!(stands(w, n), "{win:?} {page} leads to {w:?} {n}");
                }
            }
        }
    }
}
