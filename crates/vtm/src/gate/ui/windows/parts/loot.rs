//! What lies within reach: the things of every body, chest and pile near the
//! leader in one pane, and beside it the bag of who takes them. A click takes
//! one thing, one key takes all. The grids, their headings, sums and tooltips
//! are the item kit's, the rules of taking are `transfer.rs`.
use super::super::{drops::Room, kilos, paint::TOOLS, paint::WEIGHT};
use super::*;
use crate::gate::{
    METRE, Pos, SiteKind, distance,
    keys::Bind,
    transfer::{Cell, Holder, REACH},
    ui::{
        Ui,
        look::{self, Size, hue::*, plain, sign::Sign, strong, stud::Stud},
        spot::Grid,
        windows::Deal,
    },
};

pub const READY: bool = true;
const WIN: Win = Win::Loot;
const GIVE: u16 = 6000;
/// The cross of the bag beside.
const CROSS: u16 = 6001;
const FACES: u16 = 6010;
/// So far the leader may step from where the window opened.
const STEP: f32 = 3. * METRE;
/// The faces at the head of the bag, and the warning and the buttons below
/// the things.
const HEADS: f32 = 52.;
const WARNING: f32 = 66.;
const BUTTONS: f32 = 44.;

#[derive(Default)]
pub struct State {
    /// Where the leader stood when the window opened.
    from: Option<Pos>,
    /// What the places shown held when they were last looked at.
    held: u64,
    /// The window was opened for a place, or has shown something: only then
    /// does it go when nothing is left.
    due: bool,
    /// Whether a fight was on when last looked, while the window is open.
    fight: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Everything within reach to one member.
    All(Person),
}
pub(in crate::gate) fn run(g: &mut Gate, h: &Handle, d: Deed) {
    let Deed::All(who) = d;
    // What did not fit is left in the note of the game.
    let _ = g.take_all(h, who);
    g.answer_no();
    g.items.stale();
}

/// Everything within reach that can go at once. The reward of a boss cannot.
fn goods(g: &Gate) -> Vec<Cell> {
    let near = g.items.near.iter();
    let near = near.filter(|n| !g.keeps_one(n.place.from));
    near.flat_map(|n| n.place.goods.iter().cloned()).collect()
}
/// Why there is nothing to take at once.
fn nothing(g: &Gate) -> &'static str {
    match g.items.near.iter().any(|n| g.keeps_one(n.place.from)) {
        true => crate::gate::ground::KEEP_ONE,
        false => "Nothing to take.",
    }
}

/// A number that changes when one of the places shown does.
fn held(g: &Gate) -> u64 {
    let count = |stacks: &[(crate::gate::inventory::Item, u16)]| -> u64 {
        stacks.iter().map(|s| u64::from(s.1)).sum()
    };
    let places = g.items.near.iter().map(|n| match n.place.from {
        Holder::Site(k) => g.sites.get(k).filter(|s| !s.used).map(|s| count(&s.loot)),
        Holder::Ground(at) => {
            let pile = g.campaign.ground.iter().find(|p| p.at == at);
            pile.map(|p| count(&p.stacks) + p.pieces.0.len() as u64)
        }
        _ => None,
    });
    places.fold(0, |all, n| {
        all.wrapping_mul(1009).wrapping_add(n.map_or(0, |n| n + 1))
    })
}

/// The pane of what was found and the bag beside it.
pub(in crate::gate) fn deals(g: &mut Gate, ui: &Ui, win: Win, who: Person) -> Vec<Deal> {
    let pair = party::paired(&ui.windows, 7);
    let high = ui.windows.place(win)[3] - 117. - HEADS - TOOLS - WEIGHT - 8.;
    let rows = ((high - 8.) / 50.).floor().clamp(1., 8.) as u16;
    let found = g.loot_deals(win).into_iter();
    let mut all: Vec<Deal> = found.map(|d| d.size(pair.cols, 1)).collect();
    // A double-click on an own thing lays it down beside the others.
    let bag = Deal::bag(win, who).main(crate::gate::ui::flow::Verb::Drop);
    all.push(bag.pane(1).size(pair.bag, rows).pale());
    all
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, _: &mut view::State, t: &Touch) -> Vec<Does> {
        let (Kind::Click(_), Id::Button(Button::Other(n))) = (t.kind, t.id) else {
            return vec![];
        };
        if let Some(who) = party::face(g, n) {
            return vec![Does::Order(Order::Look(who))];
        }
        match n {
            CROSS => vec![Does::Order(Order::Close(WIN))],
            _ => vec![],
        }
    }
    fn tip(&self, g: &Gate, _: &view::State, id: Id, _: bool) -> Option<Tip> {
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        let who = party::face(g, n)?;
        Some(Tip {
            title: who.name().into(),
            kind: match g.loot_home() {
                Holder::Storage => "Shows this bag".into(),
                _ => "Takes what you click".into(),
            },
            ..Tip::default()
        })
    }
    fn menu(&self, g: &Gate, _: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
        if id != Id::Button(Button::Other(GIVE)) {
            return None;
        }
        let goods = goods(g);
        let row = |who: Person| {
            let load = g.would_carry(who, &goods);
            let deed = super::Deed::Loot(Deed::All(who));
            let note = format!("{} of {} kg", kilos(load.then), kilos(load.limit));
            let mut row = Line::new(who.name(), Does::Order(Order::Deed(deed))).note(&note);
            row.who = Some(who);
            match load.room {
                Room::None => row.off(&format!("{} cannot carry more.", who.name())),
                _ => row,
            }
        };
        let rows = g.members().into_iter().map(row).collect();
        Some(("Give all to".into(), rows))
    }
    /// The keys that went on in the old window take everything.
    fn press(&self, g: &Gate, _: &mut view::State, k: Dik, m: Mods) -> Option<Vec<Does>> {
        let take = matches!(
            g.keys.lookup(k),
            Some(Bind::Proceed | Bind::End | Bind::Slot12 | Bind::Interact)
        );
        let all = Does::Order(Order::Press(Button::TakeAll));
        let any = g.items.near.iter().any(|n| !n.place.goods.is_empty());
        (take && any && !m.ctrl && !m.alt).then(|| vec![all])
    }
    fn called(&self, g: &mut Gate, old: Panel) {
        if let Panel::Loot(i) = old {
            g.shelf.trophy = g
                .sites
                .get(i)
                .filter(|s| s.kind == SiteKind::Dropped)
                .and_then(|s| g.campaign.trophy_at(s.at).map(|p| p.at));
            g.shelf.open(i);
            g.ui.screen.windows.loot.due = true;
        }
        g.items.stale();
        g.ui.screen.windows.loot.from = None;
    }
    /// The window goes when nothing is left, when a fight begins and when the
    /// leader walks on.
    fn watch(&self, g: &mut Gate, _: &Handle) {
        let pair = party::paired(&g.ui.windows, 7);
        g.ui.windows.want(WIN, pair.rect, pair.wing);
        if !g.ui.windows.open(WIN) {
            g.shelf.trophy = None;
            if g.ui.screen.windows.loot.from.take().is_some() {
                g.ui.screen.windows.loot.due = false;
                g.ui.screen.windows.loot.fight = None;
                g.items.stale();
            }
            return;
        }
        let here = g.hero().at;
        let from = *g.ui.screen.windows.loot.from.get_or_insert(here);
        let held = held(g);
        let changed = g.ui.screen.windows.loot.held != held;
        g.ui.screen.windows.loot.held = held;
        // A fight that begins closes the window; one opened during a fight stays
        // and shows what lies there, greyed, with the reason.
        let fight = g.fighting();
        let was = g.ui.screen.windows.loot.fight.replace(fight);
        let begins = fight && was == Some(false);
        if changed || was.is_some_and(|w| w != fight) {
            g.items.stale();
        }
        let looked = !changed && g.items.looked.is_some();
        let bare = g.items.near.iter().all(|n| n.place.goods.is_empty());
        g.ui.screen.windows.loot.due |= !bare;
        let empty = looked && bare && g.ui.screen.windows.loot.due && !fight;
        if begins || distance(from, here) > STEP || empty {
            let now = g.ui.wire.now;
            g.ui.windows.close(WIN, now);
        }
    }
}

fn things(n: usize) -> String {
    format!("{n} item{}", if n == 1 { "" } else { "s" })
}

/// What all of it is worth and weighs, ending at `x`. What no shop pays for
/// (money) has no worth and leaves that part out.
fn sums(p: &mut Paint<'_, '_>, [x, y]: [f32; 2], worth: u32, weight: u32) {
    let ink = strong(15., SILVER);
    let kg = format!("{} kg", kilos(weight));
    let start = x - p.wide(&kg, ink);
    p.say([start, y, x - start + 1., 22.], &kg, ink);
    if worth == 0 {
        return;
    }
    let n = worth.to_string();
    let wide = p.wide(&n, ink);
    let from = start - 18. - wide;
    p.say([from, y, wide + 1., 22.], &n, ink);
    p.c.stud(Stud::Coin, [from - 20., y + 4., 14., 14.]);
    let word = p.wide("Worth", strong(15., LABEL));
    let at = [from - 26. - word, y, word + 1., 22.];
    p.say(at, "Worth", strong(15., LABEL));
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let who = party::shown(g, &p.ui.windows, WIN);
    let (main, _) = p.ui.windows.frames(WIN);
    let (n, weight, worth) = g.items.sum(WIN, 0);
    let says = g.items_foot(p.ui, WIN).1;
    // The rules' own reason first: a fight, or whatever else forbids moving.
    let says = g.may_move_now().err().or(says);
    let left = says.unwrap_or_else(|| things(n));
    let sub = format!("within {} m", REACH / METRE);
    let head = Head {
        title: "Loot",
        sub: &sub,
        // Blank, so the frame has its foot; the sums are drawn into it below.
        foot: Foot {
            keys: &[],
            right: " ",
        },
        ..Head::default()
    };
    p.window(WIN, &head, |p, body| {
        let at = [main[0] + 24., main[1] + main[3] - 36., main[2] * 0.5, 22.];
        p.say(at, &left, strong(15., LABEL));
        sums(p, [main[0] + main[2] - 24., at[1]], worth, weight);
        found(g, p, body);
        let name = format!("{}'s bag", who.name());
        let cross = Id::Button(Button::Other(CROSS));
        if let Some((body, foot)) = p.wing(WIN, &name, cross) {
            bag(g, p, body, who);
            let x = foot[0] + 14.;
            let middle = foot[1] + foot[3] / 2.;
            let end = x + p.cap(x, middle, "Shift + click") + 8.;
            let rest = [end, middle - 11., foot[0] + foot[2] - end - 8., 22.];
            p.say(rest, "Select more", strong(15., LABEL));
        }
    });
}

/// The things, what taking them all would do, and the two buttons.
fn found(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let pair = party::paired(&p.ui.windows, 7);
    let goods = goods(g);
    let taker = g.items_taker();
    let load = g.would_carry(taker, &goods);
    let stored = g.loot_home() == Holder::Storage;
    let heavy = !stored && !goods.is_empty() && (load.room != Room::All || load.then > load.limit);
    let warning = match () {
        _ if heavy && h > 260. => WARNING,
        _ if stored && h > 260. => 32.,
        _ => 0.,
    };
    let under = BUTTONS + 10. + warning;
    let pane = [x, y, w.min(f32::from(pair.cols) * 50. + 8.), h - under];
    g.items_pane(p, pane, WIN, 0);
    let top = y + h - under + 10.;
    if stored && warning > 0. {
        p.c.sign(Sign::Chest, [x + 2., top + 2., 18., 18.], LABEL);
        let line = "Goes to the storage, coins to the purse.";
        p.say([x + 28., top, w - 28., 22.], line, plain(15., LABEL));
    } else if warning > 0. {
        p.c.sign(Sign::Run, [x + 2., top + 2., 18., 18.], AMBER);
        let line = match load.room {
            Room::All => load.says(taker).map(|s| format!("With everything {s}")),
            _ => Some(format!("{} cannot carry all of it.", taker.name())),
        };
        let line = line.unwrap_or_default();
        p.say([x + 28., top, w - 28., 22.], &line, strong(16., IVORY));
        let others = g.members().into_iter().filter(|&o| o != taker);
        let free: u32 = others
            .map(|o| g.would_carry(o, &[]))
            .map(|l| l.limit.saturating_sub(l.now))
            .sum();
        let carried = format!("{} of {} kg.", kilos(load.then), kilos(load.limit));
        let mut more = carried.clone();
        if free > 0 {
            let room = format!("Others have room for {} kg.", kilos(free));
            more = format!("{carried} {room}");
            // Where both do not fit, the bag beside already shows the first.
            if p.wide(&more, plain(15., LABEL)) > w - 28. {
                more = room;
            }
        }
        p.say([x + 28., top + 24., w - 28., 22.], &more, plain(15., LABEL));
    }
    // The rules' own reason first: a fight, or whatever else forbids moving.
    let barred = g.may_move_now().err();
    let none = barred
        .as_deref()
        .or_else(|| goods.is_empty().then(|| nothing(g)));
    let wide = w.min(f32::from(pair.cols) * 50. + 8.);
    let row = y + h - BUTTONS;
    let all = look::Button::new(Id::Button(Button::TakeAll), "Take all");
    let all = all.key("Space").main().size(Size::Large).off(none);
    let first = ((wide - 8.) * 0.58).round();
    p.button_in([x, row, first, BUTTONS], all);
    let give = Id::Button(Button::Other(GIVE));
    let button = look::Button::new(give, "Give to").size(Size::Large);
    p.button_in(
        [x + first + 8., row, wide - first - 8., BUTTONS],
        button.list().off(none),
    );
    // A click opens the list, as the right button does.
    if let Some(s) = p.spots.list.last_mut().filter(|s| s.id == give) {
        s.traits = Traits::TIP | Traits::MENU | Traits::OPENS;
    }
}

fn bag(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, who: Person) {
    let pair = party::paired(&p.ui.windows, 7);
    let wide = w.min(f32::from(pair.bag) * 50. + 8.);
    party::faces(g, p, [x, y, wide], FACES, who);
    let y = y + HEADS;
    g.items_tools(p, [x, y, wide], WIN, Grid::Bag(who), "Search the bag");
    let pane = [x, y + TOOLS, wide, h - HEADS - TOOLS - WEIGHT - 8.];
    g.items_pane(p, pane, WIN, 1);
    g.items_weight(p, [x, y + h - HEADS - WEIGHT, wide], who);
}
