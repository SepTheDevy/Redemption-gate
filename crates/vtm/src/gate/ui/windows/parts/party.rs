//! The party window: every member side by side, with health and blood, what
//! each wears and carries and how much more fits. The grids, the sort, the
//! search and the weight line are the item kit's; dragging anything to anybody
//! comes with them.
use super::*;
use crate::gate::{
    inventory::Slot,
    keys::Bind,
    transfer::Fitting,
    ui::{
        Ui,
        carry::Verdict,
        look::{
            self, Bar, Digits, Pour, Size, hue::*, inner, plain, sign::Sign, strong, stud::Stud,
            title,
        },
        spot::Grid,
        window::{FOOT, WING_GAP, Win, above_bar, inset},
        windows::Deal,
    },
};

pub const READY: bool = true;
const WIN: Win = Win::Party;
/// The faces, then what the head of the window has.
const FACES: u16 = 5900;
const WORN: u16 = 5930;
/// Plus the page of the character window.
const TABS: u16 = 5940;
/// Where the windows of the party, the floor and the storage have their faces.
const FACE_RANGES: [u16; 3] = [FACES, 6010, 6110];

const GAP: f32 = 22.;
/// Frame and padding left and right of the body.
const SIDES: f32 = 42.;
/// Frame, title, tabs, foot and padding above and below the body.
const AROUND: f32 = 183.;
const MOST: f32 = 736.;
/// Below this height a window of bags would show too few rows.
const LEAST: f32 = 560.;
const WEIGHT: f32 = 44.;
const LINE: f32 = 23.;
/// What the order of the things and a search field want beside the tabs.
const TOOLS: f32 = 290.;
/// The worn places as they stand: the body first, then what hands hold.
const PLACES: [Slot; 9] = [
    Slot::Head,
    Slot::Neck,
    Slot::Body,
    Slot::Hands,
    Slot::Feet,
    Slot::Main,
    Slot::Off,
    Slot::Ranged,
    Slot::Ring,
];
const STATS: [(&str, usize); 4] = [("Attack", 0), ("Soak", 5), ("Dodge", 4), ("Move", 8)];
const HINTS: [&str; 4] = [
    "Search the bag",
    "Search both bags",
    "Search all three bags",
    "Search all four bags",
];

#[derive(Default)]
pub struct State {
    /// What stands in the heads of the columns that costs something to ask.
    cards: Vec<Card>,
    /// What the cards were read from.
    key: Option<(u32, Vec<(Person, u8)>)>,
    /// Shows the worn things instead of the bags where both have no room.
    worn: bool,
    who: Option<Person>,
    /// Which of the windows with the things stood open in the last frame.
    open: [bool; 3],
}
struct Card {
    who: Person,
    clan: String,
    stats: [String; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {}
pub(in crate::gate) fn run(_: &mut Gate, _: &Handle, d: Deed) {
    match d {}
}

/// The member whose face is this button, in any of the three windows.
pub(in crate::gate) fn face(g: &Gate, n: u16) -> Option<Person> {
    let n = FACE_RANGES.into_iter().find_map(|from| {
        let n = n.checked_sub(from)?;
        (n < 10).then_some(usize::from(n))
    })?;
    g.members().get(n).copied()
}

/// The key that opens the party opens and closes this window. The old screen
/// keeps its sheet on it.
pub(in crate::gate) fn toggle_key(g: &mut Gate, k: Dik) -> bool {
    let halted = g.ui.windows.front().is_some_and(Win::halts);
    if !READY || halted || g.keys.lookup(k) != Some(Bind::PartyView) {
        return false;
    }
    let now = g.ui.wire.now;
    g.ui.windows.toggle(WIN, 0, now);
    true
}

/// What fits one column.
struct Shape {
    column: f32,
    cols: u16,
    rows: u16,
    /// Worn places in one row, 0 when they have a view of their own.
    per: usize,
    /// The numbers stand beside the worn places, not below them.
    beside: bool,
    /// Health and blood stand under the face, not beside the name.
    stacked: bool,
    head: f32,
    worn: f32,
}
impl Shape {
    fn of(cols: u16, high: f32) -> Self {
        let column = f32::from(cols) * 50. + 8.;
        let fit = ((column + 4.) / 50.).floor() as usize;
        let per = if fit >= 5 { fit.min(9) } else { 0 };
        let beside = column >= 390.;
        let stacked = column < 266.;
        let head = if stacked { 114. } else { 60. };
        let lines = 9usize.div_ceil(per.clamp(1, 5)) as f32;
        let worn = match per {
            0 => 0.,
            _ if beside => lines * 50. - 4.,
            _ => lines * 50. - 4. + 8. + 2. * LINE,
        };
        let worn = if per > 0 { worn + 10. } else { 0. };
        let rows = |worn: f32| {
            let free = high - head - 8. - worn - 8. - WEIGHT;
            ((free - 8.) / 50.).floor().clamp(1., 8.) as u16
        };
        // A bag of one row is no bag: the worn things get a view of their own.
        let (per, worn) = if per > 0 && rows(worn) < 2 {
            (0, 0.)
        } else {
            (per, worn)
        };
        let rows = rows(worn);
        Self {
            column,
            cols,
            rows,
            per,
            beside,
            stacked,
            head,
            worn,
        }
    }
    /// Height of everything in a column.
    fn high(&self) -> f32 {
        self.head + 8. + self.worn + f32::from(self.rows) * 50. + 8. + 8. + WEIGHT
    }
    /// The columns that fit a body of this width.
    fn fitting(wide: f32, members: usize) -> u16 {
        let n = members.max(1) as f32;
        let column = (wide - (n - 1.) * GAP) / n;
        ((column - 8.) / 50.).floor().clamp(3., 8.) as u16
    }
    fn wide(&self, members: usize) -> f32 {
        let n = members.max(1) as f32;
        n * self.column + (n - 1.) * GAP
    }
}

/// Top and height of a window of the party, the floor or the storage.
fn upright(windows: &Windows) -> (f32, f32) {
    let h = windows.area[1];
    // A low picture moves the window up, so that the bags keep their rows.
    let top = (h - MOST - 252.).max(128.).min((h - FOOT - 640.).max(64.));
    // A very small picture gives a large window nearly all of it.
    if h - top - FOOT < LEAST {
        return (16., MOST.min(h - 32.));
    }
    let (top, room) = above_bar(h, windows.higher, top, MOST, LEAST);
    (top, MOST.min(room))
}

/// A window with things on the left and a bag in a second frame: where it
/// stands, how wide the second frame is, and the columns of the two grids.
pub(super) struct Pair {
    pub rect: Rect,
    pub wing: f32,
    pub cols: u16,
    pub bag: u16,
}
pub(super) fn paired(windows: &Windows, most: u16) -> Pair {
    let inset = inset(windows.area);
    let w = windows.area[0] - 2. * inset;
    // Frame, padding and the scroll bar beside the well.
    let main = |c: u16| f32::from(c) * 50. + 68.;
    let wing = |c: u16| f32::from(c) * 50. + 60.;
    let wide = |c: u16, b: u16| main(c) + WING_GAP + wing(b);
    let bag = if 152. + wide(7, 7) <= w * 0.78 { 7 } else { 6 };
    let mut cols = most;
    while cols > 6 && 152. + wide(cols, bag) > w * 0.78 {
        cols -= 1;
    }
    let all = wide(cols, bag);
    let x = if 152. + all <= w - 16. {
        152.
    } else {
        ((w - all) / 2.).max(0.)
    };
    let (top, high) = upright(windows);
    Pair {
        rect: [inset + x, top, all, high],
        wing: wing(bag),
        cols,
        bag,
    }
}

/// Whose bag such a window shows.
pub(super) fn shown(g: &Gate, windows: &Windows, win: Win) -> Person {
    let open = windows.drawn().iter().find(|w| w.win == win);
    let who = open.and_then(|w| w.person).or(windows.viewed);
    who.unwrap_or(g.campaign.party.lead)
}

/// The faces at the head of a bag, numbered from `from`, and the money.
/// Returns where the money starts.
pub(super) fn faces(
    g: &Gate,
    p: &mut Paint<'_, '_>,
    [x, y, w]: [f32; 3],
    from: u16,
    who: Person,
) -> f32 {
    for (k, member) in (0u8..).zip(g.members()) {
        let id = Id::Button(Button::Other(from + u16::from(k)));
        let at = [x + 20. + f32::from(k) * 46., y + 21.];
        p.face(at, 38., id, member, member == who, None);
        face_goal(g, p, [at[0] - 19., at[1] - 19., 38., 38.], id);
    }
    let coins = Digits::new(g.campaign.bag.wealth());
    let money = match g.campaign.currency() {
        "cash" => " cash",
        _ => " silver",
    };
    let ink = strong(16., IVORY);
    let number = p.wide(&coins, ink);
    let long = number + p.wide(money, ink);
    let start = x + w - long - 21.;
    p.c.stud(Stud::Coin, [start, y + 14., 14., 14.]);
    p.say([start + 20., y + 10., number + 1., 22.], &coins, ink);
    let word = [start + 20. + number, y + 10., long - number + 1., 22.];
    p.say(word, money, ink);
    start
}

/// Where the window stands for so many members: as wide as their columns.
fn start(windows: &Windows, members: usize) -> Rect {
    let inset = inset(windows.area);
    let w = windows.area[0] - 2. * inset;
    let cols = Shape::fitting(w - 152. - 16. - SIDES, members);
    let (top, high) = upright(windows);
    let shape = Shape::of(cols, high - AROUND);
    let wide = shape.wide(members) + SIDES;
    let x = if 152. + wide <= w - 16. {
        152.
    } else {
        ((w - wide) / 2.).max(0.)
    };
    [inset + x, top, wide, (shape.high() + AROUND).min(high)]
}

fn shape_of(r: Rect, members: usize) -> Shape {
    let cols = Shape::fitting(r[2] - SIDES, members);
    Shape::of(cols, r[3] - AROUND)
}

/// One bag under the other's head: a pane each.
pub(in crate::gate) fn deals(g: &Gate, ui: &Ui, win: Win) -> Vec<Deal> {
    let members = g.members();
    let shape = shape_of(ui.windows.place(win), members.len());
    let rows = match ui.screen.windows.party.worn && shape.per == 0 {
        true => 0,
        false => shape.rows,
    };
    let own = members.into_iter().zip(0..);
    own.map(|(p, k)| {
        Deal::bag(win, p)
            .pane(k)
            .size(shape.cols, rows.max(1))
            .pale()
    })
    .collect()
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let (Kind::Click(_), Id::Button(Button::Other(n))) = (t.kind, t.id) else {
            return vec![];
        };
        if let Some(who) = face(g, n) {
            return vec![Does::Order(Order::Look(who))];
        }
        let mine = &mut s.windows.party;
        match n {
            WORN => mine.worn = !mine.worn,
            _ => {
                let who = mine.who.unwrap_or(g.campaign.party.lead);
                let page = n.checked_sub(TABS).filter(|p| *p > 0 && *p < 5);
                if let Some(page) = page {
                    let open = Order::Open(who, Win::Character, page as u8);
                    return vec![Does::Order(open)];
                }
            }
        }
        vec![]
    }
    fn tip(&self, g: &Gate, s: &view::State, id: Id, _: bool) -> Option<Tip> {
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        let who = face(g, n)?;
        let shown = s.windows.party.who == Some(who);
        Some(Tip {
            title: who.name().into(),
            kind: if shown { "Chosen" } else { "Click to choose" }.into(),
            ..Tip::default()
        })
    }
    fn look(&self, g: &mut Gate, s: &mut view::State, w: &Windows) {
        let mine = &mut s.windows.party;
        mine.who = Some(w.viewed.unwrap_or(g.campaign.party.lead));
        let members = g.members();
        let hurt = |p: &Person| {
            let unit = g.campaign.party.index(*p).and_then(|i| g.units.get(i));
            (*p, unit.map_or(0, |u| u.f.wounds))
        };
        let key = (g.items.turn, members.iter().map(hurt).collect());
        if mine.key.as_ref() == Some(&key) {
            return;
        }
        mine.key = Some(key);
        mine.cards = members.into_iter().map(|who| card(g, who)).collect();
    }
    /// The windows of the party, the floor and the storage take each other's
    /// place, and that of the other large ones.
    fn watch(&self, g: &mut Gate, _: &Handle) {
        const OWN: [Win; 3] = [Win::Party, Win::Loot, Win::Storage];
        const LARGE: [Win; 4] = [Win::Character, Win::Journal, Win::Map, Win::Trade];
        let now = g.ui.wire.now;
        let open = OWN.map(|w| g.ui.windows.open(w));
        let before = g.ui.screen.windows.party.open;
        let came = (0..3).find(|&i| open[i] && !before[i]);
        if let Some(new) = came {
            let others = OWN.into_iter().filter(|w| *w != OWN[new]);
            for win in others.chain(LARGE) {
                g.ui.windows.close(win, now);
            }
        } else if LARGE.into_iter().any(|w| g.ui.windows.open(w)) || old_large(g.panel) {
            g.ui.windows.close(Win::Loot, now);
            g.ui.windows.close(Win::Storage, now);
            if old_large(g.panel) {
                g.ui.windows.close(WIN, now);
            }
        }
        g.ui.screen.windows.party.open = OWN.map(|w| g.ui.windows.open(w));
        let members = g.members().len();
        let start = start(&g.ui.windows, members);
        g.ui.windows.want(WIN, start, 0.);
    }
}

/// An old window that fills the screen, while its new one is not there yet.
fn old_large(panel: Panel) -> bool {
    use Panel as P;
    matches!(
        panel,
        P::Inventory | P::Jewels | P::Sheet | P::Journal | P::Map | P::Maneuvers(_) | P::Planner
    )
}

fn card(g: &Gate, who: Person) -> Card {
    let index = g.campaign.party.index(who);
    let clan = index.and_then(|i| g.sheet_of(i).lineage().next());
    let figures = Fitting::new(&g.campaign, who).map(|f| f.now(g, Slot::Main));
    let stats = STATS.map(|(name, at)| match (figures, name) {
        (Some(f), "Move") => format!("{} m", f[at]),
        (Some(f), _) => format!("{} dice", f[at] as u32),
        _ => String::new(),
    });
    Card {
        who,
        clan: clan.unwrap_or_default().into(),
        stats,
    }
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let members = g.members();
    let n = members.len();
    let close = g.keys.name(Bind::PartyView);
    let (keys, says) = g.items_foot(p.ui, WIN);
    let says = says.unwrap_or_default();
    let mut foot = vec![(close.as_str(), "Close")];
    foot.extend_from_slice(keys);
    let names = [Bind::Inventory, Bind::Sheet, Bind::Powers].map(|b| g.keys.name(b));
    let pages = [
        ("Bags", true),
        ("Character", super::character::sheet::READY),
        ("Powers", super::character::powers::READY),
    ];
    let mut tabs: Vec<Tab> = (0u16..)
        .zip(pages)
        .filter(|(_, (_, ready))| *ready)
        .map(|(k, (text, _))| Tab {
            id: Id::Button(Button::Other(TABS + k)),
            text,
            key: &names[usize::from(k)],
            on: k == 0,
        })
        .collect();
    let r = p.ui.windows.place(WIN);
    let shape = shape_of(r, n);
    let used = |tabs: &[Tab]| -> f32 { tabs.iter().map(|t| 66. + 11. * t.text.len() as f32).sum() };
    // One column alone has no room for the ways to the character: there the
    // order and the search stand beside the first tab.
    if r[2] - SIDES - used(&tabs) < TOOLS {
        tabs.truncate(1);
    }
    let side = (r[2] - SIDES - used(&tabs)).clamp(150., 560.);
    let head = Head {
        title: "Party",
        purse: Some(g.campaign.bag.wealth()),
        tabs: &tabs,
        side,
        foot: Foot {
            keys: &foot,
            right: &says,
        },
        ..Head::default()
    };
    p.window(WIN, &head, |p, body| {
        tools(g, p, beside_tabs(body, side), &members, &shape);
        for (k, &who) in (0u8..).zip(&members) {
            let x = body[0] + f32::from(k) * (shape.column + GAP);
            if k > 0 {
                p.fill([x - GAP / 2., body[1] + 4., 1., body[3] - 8.], 0xff2c2a36);
            }
            column(g, p, [x, body[1], shape.column, body[3]], k, who, &shape);
        }
    });
}

/// The search over all bags, the order of the things, and the switch to the
/// worn places where they have no room of their own.
fn tools(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, _]: Rect, members: &[Person], shape: &Shape) {
    let Some(&first) = members.first() else {
        return;
    };
    let order = Id::Button(Button::Sort(Grid::Bag(first)));
    let sort = look::Button::new(order, g.campaign.tags.sort.name());
    let sort = sort.sign(Sign::Order).size(Size::Middle).list();
    let mut end = p.button_left_of([x + w, y + 3.], sort);
    if shape.per == 0 {
        let on = p.ui.screen.windows.party.worn;
        let text = if on { "Bags" } else { "Equipment" };
        let switch = Id::Button(Button::Other(WORN));
        let switch = look::Button::new(switch, text).size(Size::Middle);
        end = p.button_left_of([end - 8., y + 3.], switch);
    }
    let long = end - 8. - x;
    let hint = match HINTS.get(members.len().saturating_sub(1)) {
        Some(hint) if long >= 260. => hint,
        _ if long >= 130. => "Search",
        // The glass alone, where no word fits.
        _ => "",
    };
    p.search([x, y + 3., long, 36.], WIN, hint);
}

fn column(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, k: u8, who: Person, shape: &Shape) {
    let shown = p.ui.screen.windows.party.who == Some(who);
    let id = Id::Button(Button::Other(FACES + u16::from(k)));
    p.face([x + 28., y + 28.], 56., id, who, shown, None);
    face_goal(g, p, [x, y, 56., 56.], id);
    let cards = &p.ui.screen.windows.party.cards;
    let card = cards.iter().find(|c| c.who == who);
    let (clan, stats) = card.map_or_else(Default::default, |c| (c.clan.clone(), c.stats.clone()));
    let meter = if shape.stacked {
        [x, y + 62., w, 24.]
    } else {
        let wide = if shape.beside { 135. } else { 104. };
        [x + w - wide, y + 2., wide, 26.]
    };
    let words = if shape.stacked {
        w - 66.
    } else {
        meter[0] - x - 74.
    };
    let tint = if shown { IVORY } else { SILVER };
    // A long name in a narrow column is written smaller, not cut.
    let wide = p.wide(who.name(), title(26., tint));
    let size = (26. * words / wide.max(1.)).clamp(18., 26.);
    p.say([x + 66., y + 5., words, 28.], who.name(), title(size, tint));
    p.say([x + 66., y + 34., words, 20.], &clan, plain(16., LABEL));
    life(g, p, meter, who);
    let mut top = y + shape.head + 8.;
    let worn_view = shape.per == 0 && p.ui.screen.windows.party.worn;
    if shape.per > 0 {
        worn(g, p, [x, top], who, shape.per.min(5));
        if shape.beside {
            let sx = x + 262.;
            for (i, ((name, _), value)) in (0u8..).zip(STATS.iter().zip(&stats)) {
                let line = [sx, top + 2. + f32::from(i) * LINE, x + w - sx, 22.];
                p.say(line, name, plain(16., LABEL));
                p.say(line, value, strong(16., IVORY).right());
            }
        } else {
            let lines = 9usize.div_ceil(shape.per.min(5)) as f32;
            pairs(p, [x, top + lines * 50. + 4., w], &stats);
        }
        top += shape.worn;
    }
    if worn_view {
        let per = ((w + 4.) / 50.).floor().clamp(1., 9.) as usize;
        worn(g, p, [x, top], who, per);
        let lines = 9usize.div_ceil(per) as f32;
        pairs(p, [x, top + lines * 50. + 8., w], &stats);
    } else {
        let high = f32::from(shape.rows) * 50. + 8.;
        g.items_pane(p, [x, top, w, high], WIN, k);
    }
    g.items_weight(p, [x, y + h - WEIGHT, w], who);
}

fn worn(g: &Gate, p: &mut Paint<'_, '_>, [x, y]: [f32; 2], who: Person, per: usize) {
    for (i, slot) in PLACES.into_iter().enumerate() {
        let at = [(i % per) as f32 * 50., (i / per) as f32 * 50.];
        g.items_worn_place(p, [x + at[0], y + at[1], 46., 46.], who, slot);
    }
}

/// The four numbers in two columns.
fn pairs(p: &mut Paint<'_, '_>, [x, y, w]: [f32; 3], stats: &[String; 4]) {
    let half = (w - 12.) / 2.;
    for (i, ((name, _), value)) in (0u8..).zip(STATS.iter().zip(stats)) {
        let at = [
            x + f32::from(i % 2) * (half + 12.),
            y + f32::from(i / 2) * LINE,
        ];
        let line = [at[0], at[1], half, 22.];
        p.say(line, name, plain(15., LABEL));
        p.say(line, value, strong(15., IVORY).right());
    }
}

/// Health and, for who has it, blood.
fn life(g: &Gate, p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, who: Person) {
    let Some(i) = g.campaign.party.index(who) else {
        return;
    };
    let Some(unit) = g.units.get(i) else {
        return;
    };
    let life = view::bits::Life::of(unit);
    let part = f32::from(life.left) / f32::from(life.most.max(1));
    p.meter(
        [x, y, w, h],
        &Bar {
            part,
            text: &life.text,
            ..Bar::default()
        },
    );
    let vitality = match i {
        0 => g.campaign.vitae(),
        _ => g.campaign.party.others[i - 1].vitality,
    };
    let Some(v) = vitality else {
        return;
    };
    let (most, _) = v.limits();
    let text = format!("{} / {most}", v.pool);
    p.meter(
        [x, y + h + 2., w, h],
        &Bar {
            part: f32::from(v.pool) / f32::from(most.max(1)),
            steps: most,
            pour: Pour::Blood,
            text: &text,
            ..Bar::default()
        },
    );
}

/// A face takes what is dragged onto it: the glow says so.
pub(super) fn face_goal(g: &Gate, p: &mut Paint<'_, '_>, r: Rect, id: Id) {
    let Some(load) = p.ui.carry.as_ref().map(|c| c.load) else {
        return;
    };
    if p.feel(id).hot <= 0. {
        return;
    }
    let picked = &p.ui.picked;
    if let Some(verdict) = g.items_verdict(load, picked, id) {
        p.goal(inner(r, 2.), matches!(verdict, Verdict::Yes(_)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a very wide picture the party column stands further in. The bags
    /// open beside it, not over it.
    #[test]
    fn bags_open_beside_the_party_column_of_a_wide_picture() {
        for area in [[1920., 1080.], [3200., 900.], [3840., 1080.]] {
            let mut windows = Windows::default();
            windows.area = area;
            let left = inset(area) + 152.;
            for r in [start(&windows, 4), start(&windows, 1)] {
                assert_eq!(r[0], left, "{area:?}");
                assert!(r[0] + r[2] <= area[0] - inset(area), "{area:?}");
            }
            for most in [7, 10] {
                assert_eq!(paired(&windows, most).rect[0], left, "{area:?}");
            }
        }
    }
}
