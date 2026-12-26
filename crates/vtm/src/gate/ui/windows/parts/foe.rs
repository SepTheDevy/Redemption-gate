//! What is known about a creature. Several can be open, and each keeps to its
//! own creature until that is gone.
use super::*;
use crate::gate::{Action, keys::Bind, ui::gesture::Ms, ui::view::bits};

mod draw;
mod facts;

/// Whether this window has taken over from the old one.
pub const READY: bool = true;

const SELECT: u16 = 6300;
const GONE: u16 = 6400;
/// How long a window says that its creature is gone before it closes.
const LINGER: Ms = 2500;

/// What it remembers between two pictures.
#[derive(Default)]
pub struct State {
    open: Vec<Open>,
}
/// Whom a window was opened for.
struct Open {
    n: u8,
    unit: i32,
    name: String,
    /// Since when the creature has been gone.
    gone: Option<Ms>,
}
impl State {
    fn of(&self, n: u8) -> Option<&Open> {
        self.open.iter().find(|o| o.n == n)
    }
    fn remember(&mut self, g: &Gate, n: u8) {
        self.open.retain(|o| o.n != n);
        let i = usize::from(n);
        if let Some(u) = g.units.get(i) {
            let (unit, name, gone) = (u.id, g.log_name(i), None);
            self.open.push(Open {
                n,
                unit,
                name,
                gone,
            });
        }
    }
}

/// Why the window has nothing to follow any more.
fn lost(g: &Gate, o: &Open) -> Option<String> {
    match g.units.get(usize::from(o.n)) {
        Some(u) if u.id == o.unit && u.unseen() => Some("You have lost sight of it.".into()),
        Some(u) if u.id == o.unit && u.alive() => None,
        Some(u) if u.id == o.unit => Some(format!("{} is down.", o.name)),
        _ => Some("It is gone.".into()),
    }
}

/// The next creature in sight after this one, if there is another.
fn next(g: &Gate, n: u8) -> Option<u8> {
    let (first, len) = (g.team(), g.units.len());
    let seen = |i: &usize| {
        let u = &g.units[*i];
        let sighted = u.engaged || g.hud.views.visible.get(*i) == Some(&true);
        u.alive() && !u.unseen() && !u.dormant() && sighted
    };
    let after = usize::from(n) + 1;
    let all = (after.max(first)..len).chain(first..after.min(len));
    let found = all.filter(|&i| i != usize::from(n)).find(seen)?;
    u8::try_from(found).ok()
}

/// The window of a creature that lies in front.
pub(in crate::gate) fn front(w: &Windows) -> Option<u8> {
    w.drawn().iter().rev().find_map(|w| match w.win {
        Win::Foe(n) if w.dies.is_none() => Some(n),
        _ => None,
    })
}

/// What it does itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Select(u8),
    Next(u8),
    Close(u8),
}
fn deed(d: Deed) -> Does {
    Does::Order(Order::Deed(super::Deed::Foe(d)))
}
pub(in crate::gate) fn run(g: &mut Gate, h: &Handle, d: Deed) {
    let now = g.ui.wire.now;
    match d {
        Deed::Select(n) if g.can_select(n.into()) => g.act(h, Action::Choose(n.into())),
        Deed::Select(_) => {}
        Deed::Next(n) => {
            if let Some(to) = next(g, n) {
                let mut mine = std::mem::take(&mut g.ui.screen.windows.foe);
                mine.remember(g, to);
                g.ui.screen.windows.foe = mine;
                g.ui.windows.close(Win::Foe(n), now);
                g.ui.windows.show(Win::Foe(to), 0, now);
            }
        }
        Deed::Close(n) => {
            g.ui.windows.close(Win::Foe(n), now);
        }
    }
}

pub struct Own;
impl Page for Own {
    fn called(&self, g: &mut Gate, old: Panel) {
        if let Panel::Examine(i) = old
            && let Ok(n) = u8::try_from(i)
        {
            let mut mine = std::mem::take(&mut g.ui.screen.windows.foe);
            mine.remember(g, n);
            g.ui.screen.windows.foe = mine;
        }
    }
    fn watch(&self, g: &mut Gate, _: &Handle) {
        let open: Vec<u8> =
            g.ui.windows
                .drawn()
                .iter()
                .filter_map(|w| match w.win {
                    Win::Foe(n) if w.dies.is_none() => Some(n),
                    _ => None,
                })
                .collect();
        if open.is_empty() && g.ui.screen.windows.foe.open.is_empty() {
            return;
        }
        let now = g.ui.wire.now;
        let mut mine = std::mem::take(&mut g.ui.screen.windows.foe);
        mine.open.retain(|o| open.contains(&o.n));
        for &n in &open {
            if mine.of(n).is_none() {
                mine.remember(g, n);
            }
        }
        for o in &mut mine.open {
            if lost(g, o).is_none() {
                o.gone = None;
            } else if now.saturating_sub(*o.gone.get_or_insert(now)) >= LINGER {
                g.ui.windows.close(Win::Foe(o.n), now);
            }
        }
        g.ui.screen.windows.foe = mine;
    }
    fn touch(&self, g: &Gate, _: &mut view::State, t: &Touch) -> Vec<Does> {
        let (Kind::Click(1), Id::Button(Button::Other(n))) = (t.kind, t.id) else {
            return vec![];
        };
        let who = |from: u16| u8::try_from(n - from).ok();
        match n {
            SELECT..GONE => who(SELECT)
                .filter(|&n| g.target != Some(n.into()))
                .map(|n| vec![deed(Deed::Select(n))]),
            _ => who(GONE).map(|n| vec![deed(Deed::Close(n))]),
        }
        .unwrap_or_default()
    }
    fn tip(&self, g: &Gate, _: &view::State, id: Id, _: bool) -> Option<Tip> {
        facts::tip(g, id)
    }
    fn press(&self, g: &Gate, _: &mut view::State, k: Dik, _: Mods) -> Option<Vec<Does>> {
        let n = front(&g.ui.windows)?;
        if k == Dik::TAB {
            return next(g, n).map(|_| vec![deed(Deed::Next(n))]);
        }
        // The key that opened it closes it, unless it points at another.
        let pointed = bits::pointed(g, g.ui.hot.map(|h| h.0));
        let other = pointed.is_some_and(|i| i != usize::from(n));
        (g.keys.lookup(k) == Some(Bind::Examine) && !other).then(|| vec![deed(Deed::Close(n))])
    }
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>, n: u8) {
    draw::show(g, p, n);
}
