//! The storage of the haven: on the left what is stored, on the right the bag
//! of one member. It opens anywhere to look and to put in; why nothing comes
//! out is the rules' own sentence. The grids and their rules are the item kit's.
use super::super::{kilos, paint::TOOLS, paint::WEIGHT};
use super::*;
use crate::gate::ui::{
    Ui,
    flow::Verb,
    look::{self, Size, hue::*, plain, sign::Sign, strong},
    spot::Grid,
    window::BAG,
    windows::Deal,
};

pub const READY: bool = true;
const WIN: Win = Win::Storage;
/// "Put in", the cross of the bag beside and the way to the inventory.
const PUT: u16 = 6100;
const CROSS: u16 = 6101;
const INVENTORY: u16 = 6102;
const FACES: u16 = 6110;
const HEADS: f32 = 52.;
/// The box that says why nothing comes out.
const SHUT: f32 = 60.;

#[derive(Default)]
pub struct State {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {}
pub(in crate::gate) fn run(_: &mut Gate, _: &Handle, d: Deed) {
    match d {}
}

/// Columns of the storage where there is room for them.
const COLS: u16 = 9;

pub(in crate::gate) fn deals(g: &Gate, ui: &Ui, win: Win, who: Person) -> Vec<Deal> {
    let pair = party::paired(&ui.windows, COLS);
    let high = ui.windows.place(win)[3];
    let rows = |room: f32| ((room - 8.) / 50.).floor().clamp(1., 12.) as u16;
    let shut = if g.storage_shut().is_some() {
        SHUT + 8.
    } else {
        0.
    };
    // Without the tabs the frame takes 135 units, the second frame 117.
    let kept = rows(high - 135. - TOOLS - shut);
    let own = rows(high - 117. - HEADS - TOOLS - WEIGHT - 8.).min(8);
    let bag = Deal::bag(win, who).main(Verb::Store);
    vec![
        Deal::storage(win).size(pair.cols, kept),
        bag.pane(1).size(pair.bag, own).pale(),
    ]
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
        let order = match n {
            PUT => Order::Items(Verb::Store),
            CROSS => Order::Close(WIN),
            INVENTORY => {
                let who = party::shown(g, &g.ui.windows, WIN);
                Order::Open(who, Win::Character, BAG)
            }
            _ => return vec![],
        };
        vec![Does::Order(order)]
    }
    fn tip(&self, g: &Gate, _: &view::State, id: Id, _: bool) -> Option<Tip> {
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        let (title, kind) = match party::face(g, n) {
            Some(who) => (who.name(), "Shows this bag"),
            None if n == INVENTORY => ("Bag", "Leaves the storage"),
            None => return None,
        };
        Some(Tip {
            title: title.into(),
            kind: kind.into(),
            ..Tip::default()
        })
    }
    fn called(&self, g: &mut Gate, _: Panel) {
        g.items.stale();
    }
    fn watch(&self, g: &mut Gate, _: &Handle) {
        let pair = party::paired(&g.ui.windows, COLS);
        g.ui.windows.want(WIN, pair.rect, pair.wing);
    }
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let who = party::shown(g, &p.ui.windows, WIN);
    let (n, weight, _) = g.items.sum(WIN, 0);
    let says = g.items_foot(p.ui, WIN).1;
    let own = p.ui.picked.grid == Some(Grid::Bag(who));
    let left = says.filter(|_| !own);
    let left = left.unwrap_or_else(|| format!("{n} item{}", if n == 1 { "" } else { "s" }));
    let right = format!("{} kg, no limit", kilos(weight));
    let head = Head {
        title: "Storage",
        foot: Foot {
            keys: &[("", &left)],
            right: &right,
        },
        ..Head::default()
    };
    p.window(WIN, &head, |p, body| {
        kept(g, p, body);
        let name = format!("{}'s bag", who.name());
        let cross = Id::Button(Button::Other(CROSS));
        if let Some((body, foot)) = p.wing(WIN, &name, cross) {
            bag(g, p, body, who);
            put_in(p, foot, who);
        }
    });
}

fn kept(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect) {
    let pair = party::paired(&p.ui.windows, COLS);
    let wide = w.min(f32::from(pair.cols) * 50. + 8.);
    // A narrow window keeps the field, not the whole hint.
    let hint = if wide < 400. {
        "Search"
    } else {
        "Search storage and bag"
    };
    g.items_tools(p, [x, y, wide], WIN, Grid::Storage, hint);
    let mut top = y + TOOLS;
    if let Some(why) = g.storage_shut() {
        let words = wide - 56.;
        // Away from the haven things can still go in, where there is room to
        // say it. A long reason takes a second line.
        let more = !g.campaign.at_haven() && g.may_move_now().is_ok();
        let long = p.wide(&why, strong(16., IVORY)) > words;
        let line = "You can put items in from anywhere.";
        let below = more && p.wide(line, plain(15., LABEL)) <= words;
        let high = SHUT + if long && below { 20. } else { 0. };
        let r = [x, top, wide, high];
        p.fill(r, 0x66681428);
        p.border(r, 0xff8a3346);
        let middle = top + high / 2. - 10.;
        p.c.sign(Sign::Lock, [x + 14., middle, 20., 20.], RED);
        let first = match (long, below) {
            (false, false) => top + 19.,
            (true, false) => top + 9.,
            _ => top + 8.,
        };
        let reason = p.lines([x + 46., first, words], &why, 2, strong(16., IVORY));
        if below {
            let at = [x + 46., first + reason + 3., words, 20.];
            p.say(at, line, plain(15., LABEL));
        }
        top += high + 8.;
    }
    g.items_pane(p, [x, top, wide, y + h - top], WIN, 0);
}

fn bag(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, who: Person) {
    let pair = party::paired(&p.ui.windows, COLS);
    let wide = w.min(f32::from(pair.bag) * 50. + 8.);
    party::faces(g, p, [x, y, wide], FACES, who);
    let y = y + HEADS;
    // The window has its one search over the storage; in its place here stands
    // the way back to the inventory.
    g.items_tools(p, [x, y, wide], WIN, Grid::Bag(who), "");
    let back = look::Button::new(Id::Button(Button::Other(INVENTORY)), "Bag");
    p.button([x, y], back.sign(Sign::Bag).size(Size::Middle));
    let pane = [x, y + TOOLS, wide, h - HEADS - TOOLS - WEIGHT - 8.];
    g.items_pane(p, pane, WIN, 1);
    g.items_weight(p, [x, y + h - HEADS - WEIGHT, wide], who);
}

/// How much of the bag is chosen, and the button that stores it.
fn put_in(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, who: Person) {
    let own = p.ui.picked.grid == Some(Grid::Bag(who));
    let n = if own { p.ui.picked.keys.len() } else { 0 };
    let text = if n > 1 {
        format!("Put in ({n})")
    } else {
        "Put in".into()
    };
    let off = (n == 0).then_some("Select items in the bag first.");
    let put = look::Button::new(Id::Button(Button::Other(PUT)), &text);
    let put = put.key("Z").main().size(Size::Small).off(off);
    let top = y + (h - Size::Small.high()) / 2.;
    // Clear of the grip in the corner of the window.
    let start = p.button_left_of([x + w - 18., top], put);
    let count = format!("{n} selected");
    let room = start - x - 22.;
    p.say(
        [x + 14., y + h / 2. - 11., room, 22.],
        &count,
        strong(15., LABEL),
    );
}
