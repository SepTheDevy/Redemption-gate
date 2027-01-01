//! The powers of a member: every discipline with its ranks, and beside them
//! everything about the one the pointer rests on. What is asked of the game is
//! asked in `look`; the drawing only arranges it.
use super::*;
use crate::gate::{
    Action,
    bar::Tile,
    discipline::Art,
    figures::{Figure, Worth, powers::Craft, powers::path},
    training,
    ui::{
        hotbar::Edit,
        look::{BAR, Button as Knob, Edge, Points, Size, inner, plain, sign::Sign, strong, title},
        spot::{Track, Traits},
        tip::{Cost, Row},
    },
    vitae::Power,
};

mod leaf;
mod words;
use leaf::{Piece, leaf, sheet};

pub const READY: bool = true;

/// The filters, the two buttons of the sheet, the fold and the ranks.
const ONLY: u16 = 5400;
const USE: u16 = 5410;
const PUT: u16 = 5411;
const FOLD: u16 = 5412;
const RANK: u16 = 5420;
/// The sheet follows the pointer when it has rested for so long, so that the
/// way to its buttons leads over other cards.
const REST: u64 = 180;

const HIGH: f32 = 56.;
const PITCH: f32 = 64.;
const HEAD: f32 = 37.;
const SHEET: f32 = 340.;
const GAP: f32 = 14.;
/// Below this height a page scrolls as a whole. The filters take `TOP`.
pub(super) const LOW: f32 = 300.;
pub(super) const TOP: f32 = 50.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Only {
    #[default]
    All,
    Known,
    Ready,
}
const FILTERS: [(Only, &str); 3] = [
    (Only::All, "All"),
    (Only::Known, "Known"),
    (Only::Ready, "Ready now"),
];

struct Card {
    craft: Craft,
    /// The next one of its discipline.
    next: bool,
    costs: Vec<Cost>,
    why: Option<&'static str>,
    /// Its key, if it stands on the bar.
    bar: Option<String>,
}
impl Card {
    fn tile(&self) -> Tile {
        Tile::Blood(self.craft.power)
    }
    /// "Presence 2" and what it takes to get there.
    fn needs(&self) -> Option<(&str, &str)> {
        self.craft.needs.as_deref()?.split_once("   /   ")
    }
    fn found(&self, word: &str) -> bool {
        let k = &self.craft;
        let path = k.path.map_or("Blood", |p| p.0);
        [k.name, path, &k.effect, words::brief(k.power)]
            .iter()
            .any(|s| s.to_lowercase().contains(word))
    }
}
struct Group {
    name: &'static str,
    /// None for the blood itself.
    dots: Option<u8>,
    cards: std::ops::Range<usize>,
}
impl Group {
    fn own(&self) -> bool {
        self.dots != Some(0)
    }
}

#[derive(Default)]
pub struct State {
    only: Only,
    /// The disciplines without a dot are unfolded.
    open: bool,
    pick: Option<Power>,
    cards: Vec<Card>,
    groups: Vec<Group>,
    who: Person,
    /// The leading member is shown. Only that one can act and has a bar here.
    leads: bool,
    exploring: bool,
    /// Why another one cannot act.
    idle: String,
    /// The sheet stands beside the list.
    beside: bool,
    sheet: Vec<Piece>,
    ranks: Vec<(String, bool)>,
    rank_off: Option<&'static str>,
    put_off: Option<&'static str>,
}
impl State {
    fn picked(&self) -> Option<usize> {
        let at = self.pick?;
        self.cards.iter().position(|c| c.craft.power == at)
    }
    fn at(&self, id: Id) -> Option<&Card> {
        match id {
            Id::Row(List::Powers, n) => self.cards.get(n as usize),
            Id::Button(Button::Other(USE | PUT)) => self.cards.get(self.picked()?),
            _ => None,
        }
    }
    /// Why the shown member cannot use it now.
    fn off(&self, card: &Card) -> Option<String> {
        if let Some(needs) = &card.craft.needs {
            let (what, _) = card.needs().unwrap_or((needs, ""));
            return Some(format!("Needs {what}."));
        }
        if !self.leads {
            return Some(self.idle.clone());
        }
        card.why.map(str::to_owned)
    }
    fn shown(&self, card: &Card, word: &str) -> bool {
        let fits = match self.only {
            Only::All => true,
            Only::Known => card.craft.known,
            Only::Ready => self.off(card).is_none(),
        };
        fits && (word.is_empty() || card.found(word))
    }
}
/// Why a member who does not lead cannot act.
pub(super) fn acts(g: &Gate, who: Person) -> String {
    let party = &g.campaign.party;
    let down = |i: usize| g.units.get(i).is_some_and(|u| !u.alive());
    match party.index(who) {
        Some(i) if down(i) => format!("{} is down.", who.name()),
        _ => format!("{} leads now. Only the leader acts.", party.lead.name()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {}
pub(in crate::gate) fn run(_: &mut Gate, _: &Handle, d: Deed) {
    match d {}
}

/// Uses a move or a power as a press on the bar does, after the window went.
pub(super) fn use_now(action: Action) -> Vec<Does> {
    vec![Does::Order(Order::Close(WIN)), Does::Act(action)]
}
pub(super) fn put(tile: Tile) -> Does {
    Does::Act(Action::Bar(Edit::Add(tile)))
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let mine = &mut s.windows.powers;
        if !matches!(t.kind, Kind::Click(_)) {
            return vec![];
        }
        match t.id {
            Id::Button(Button::Other(n)) if (ONLY..ONLY + 3).contains(&n) => {
                mine.only = FILTERS[usize::from(n - ONLY)].0;
            }
            Id::Button(Button::Other(FOLD)) => mine.open ^= true,
            Id::Button(Button::Other(n)) if (RANK..RANK + 5).contains(&n) => {
                return vec![Does::Act(Action::FlameRank((n - RANK + 1) as u8))];
            }
            Id::Button(Button::Other(PUT)) => {
                return mine.at(t.id).map(|c| put(c.tile())).into_iter().collect();
            }
            _ => {
                let Some(card) = mine.at(t.id) else {
                    return vec![];
                };
                let (power, tile, able) = (card.craft.power, card.tile(), card.craft.known);
                mine.pick = Some(power);
                if able && mine.leads {
                    return use_now(g.face(tile).3);
                }
            }
        }
        vec![]
    }
    fn tip(&self, _: &Gate, s: &view::State, id: Id, _: bool) -> Option<Tip> {
        let mine = &s.windows.powers;
        if let Id::Button(Button::Other(n)) = id {
            let n = usize::from(n.checked_sub(RANK)?);
            let (name, on) = mine.ranks.get(n)?;
            return Some(Tip {
                title: name.clone(),
                kind: if *on { "Used now" } else { "Click to use" }.into(),
                ..Tip::default()
            });
        }
        // The sheet beside the list says all of it and hides no other card.
        if mine.beside {
            return None;
        }
        let card = mine.at(id)?;
        let k = &card.craft;
        let mut rows = vec![Row::Text(k.effect.to_string())];
        let big = k.roll.as_ref().and_then(|roll| bigs(roll, k.casts));
        rows.extend(big.into_iter().flatten());
        let area = if k.area == k.reach {
            String::new()
        } else {
            format!("{}. ", k.area)
        };
        // Some effects end with their length, once is enough.
        let lasts = match k.effect.contains(k.lasts) {
            true => String::new(),
            false => format!(" {}.", k.lasts),
        };
        let reach = format!("{}. {area}", k.reach);
        rows.push(Row::Text(format!("{}{lasts}", reach.trim_end())));
        if !card.costs.is_empty() {
            rows.push(Row::Cost(card.costs.clone()));
        }
        if let Some((what, more)) = card.needs() {
            rows.push(Row::Reason(format!("Needs {what}: {}", spelled(more))));
        } else if let Some(why) = mine.off(card) {
            rows.push(Row::Reason(why));
        }
        if let Some(key) = card.bar.as_ref().filter(|k| !k.is_empty()) {
            rows.push(Row::Key(key.clone(), "Use".into()));
        }
        Some(Tip {
            icon: Some(k.icon),
            title: k.name.into(),
            kind: kind(k),
            rows,
            ..Tip::default()
        })
    }
    fn menu(&self, g: &Gate, s: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
        let mine = &s.windows.powers;
        let card = mine.at(id)?;
        let tile = card.tile();
        let mut first = Line::new("Use now", use_now(g.face(tile).3)[1]).main();
        first.off = mine.off(card);
        first.key = card.bar.clone().unwrap_or_default();
        let mut rows = vec![first];
        let ways = view::bar::variants(g, tile);
        if mine.leads && card.craft.known && !ways.is_empty() {
            let ways = ways.into_iter().map(|v| {
                let mut line = Line::new(&v.name, Does::Act(v.action));
                (line.strong, line.icon) = (v.now, Some(v.icon));
                line.off = v.off.map(str::to_owned);
                line
            });
            rows.push(Line::more("Level", ways.collect()));
        }
        let mut bar = Line::new("Put on the bar", put(tile)).gap();
        bar.off = put_off(g, mine, card);
        rows.push(bar);
        Some((card.craft.name.into(), rows))
    }
    fn load(&self, _: &Gate, s: &view::State, id: Id) -> Option<Load> {
        let mine = &s.windows.powers;
        let card = mine.at(id)?;
        (mine.leads && card.craft.known).then_some(Load::Power(card.craft.power))
    }
    fn look(&self, g: &mut Gate, s: &mut view::State, _: &Windows) {
        let who = s.windows.frame.who;
        refresh(g, &mut s.windows.powers, who);
    }
}

/// Reads everything the page shows from the game.
fn refresh(g: &Gate, mine: &mut State, who: Person) {
    let Some(i) = g.campaign.party.index(who).filter(|&i| i < g.units.len()) else {
        mine.cards.clear();
        mine.groups.clear();
        return;
    };
    let lead = g.campaign.party.lead;
    if mine.who != who {
        (mine.who, mine.pick) = (who, None);
    }
    (mine.leads, mine.idle) = (who == lead, acts(g, who));
    mine.exploring = !g.fighting();
    let c = g.sheet_of(i);
    let mut all = g.crafts(i);
    // The disciplines stay in one order, whatever is learned.
    all.sort_by_key(|k| {
        let at = path(k.power);
        let own = at.is_none_or(|(slot, _)| c.has_dots(slot) > 0);
        (!own, at.map_or((0, 0), |(slot, dot)| (slot + 1, dot)))
    });
    mine.groups.clear();
    mine.cards.clear();
    for craft in all {
        let n = mine.cards.len();
        let at = path(craft.power);
        let (name, dots) = match at {
            Some((slot, _)) => (training::lesson_name(slot), Some(c.has_dots(slot))),
            None => ("Blood", None),
        };
        match mine.groups.last_mut().filter(|g| g.name == name) {
            Some(group) => group.cards.end = n + 1,
            None => mine.groups.push(Group {
                name,
                dots,
                cards: n..n + 1,
            }),
        }
        let tile = Tile::Blood(craft.power);
        let next = !craft.known && at.is_some_and(|(_, dot)| Some(dot) == dots.map(|d| d + 1));
        mine.cards.push(Card {
            next,
            costs: view::bar::prices(g, tile),
            why: (mine.leads && craft.known)
                .then(|| g.tile_reason(tile))
                .flatten(),
            bar: on_bar(g, who, tile),
            craft,
        });
    }
    if mine.picked().is_none() {
        mine.pick = mine.cards.first().map(|c| c.craft.power);
    }
    mine.ranks.clear();
    mine.sheet.clear();
    let Some(card) = mine.picked().map(|n| &mine.cards[n]) else {
        return;
    };
    mine.sheet = sheet(card, mine.off(card));
    if card.craft.power == Power::Art(Art::Flame) && mine.leads {
        let ranks = view::bar::variants(g, card.tile());
        mine.ranks
            .extend(ranks.into_iter().map(|v| (v.name, v.now)));
    }
}
/// The key of a tile on the bar of a member, empty for a place without one.
pub(super) fn on_bar(g: &Gate, who: Person, tile: Tile) -> Option<String> {
    let layout = g.campaign.bars.of(who)?.layout();
    let spot = layout.find(tile)?;
    let sight = g.bar_sight();
    let place = layout.place(spot).filter(|&n| n < sight.places());
    Some(place.map_or(String::new(), |n| g.keys.place_key(n)))
}
fn put_off(g: &Gate, mine: &State, card: &Card) -> Option<String> {
    if !card.craft.known || !mine.leads {
        return mine.off(card);
    }
    let why = g.own_bar().add_reason(card.tile(), g.bar_sight());
    why.map(str::to_owned)
}

/// A price ends like a sentence.
fn spelled(price: &str) -> String {
    match price.ends_with(" XP") {
        true => format!("{price}."),
        false => price.to_owned(),
    }
}
fn kind(k: &Craft) -> String {
    match k.path {
        Some((name, dot)) => format!("{name} {dot}, {}", k.timing.to_lowercase()),
        None => format!("Blood, {}", k.timing.to_lowercase()),
    }
}
/// The dice of a roll, large.
fn bigs(roll: &Figure, casts: bool) -> Option<Vec<Row>> {
    let Worth::Dice {
        dice,
        difficulty,
        sure,
    } = roll.worth
    else {
        return None;
    };
    let from = match (difficulty, sure) {
        (0, _) => "to roll".into(),
        (n, 0) => format!("at difficulty {n}"),
        (n, sure) => format!("at difficulty {n}, {sure} sure"),
    };
    let mut rows = vec![Row::Big(dice.to_string(), "dice".into(), from)];
    if let Some(chance) = roll.percent() {
        let n = chance.trim_end_matches('%').to_owned();
        let what = if casts { "to cast it" } else { "chance" };
        rows.push(Row::Big(n, "%".into(), what.into()));
    }
    Some(rows)
}

pub(in crate::gate) fn foot(_: &Gate, ui: &Ui) -> Low {
    let mine = &ui.screen.windows.powers;
    let known = mine.cards.iter().filter(|c| c.craft.known).count();
    Low {
        keys: if mine.cards.is_empty() {
            vec![]
        } else if mine.leads {
            vec![
                ("Drag".into(), "Put on the bar"),
                ("Click".into(), "Use"),
                ("Right-click".into(), "Menu"),
            ]
        } else {
            vec![("Right-click".into(), "Menu")]
        },
        right: match known {
            0 => String::new(),
            n => format!("{n} known"),
        },
    }
}

/// Filters side by side. Returns where they end.
pub(super) fn filters(
    p: &mut Paint<'_, '_>,
    [x, y]: [f32; 2],
    from: u16,
    all: &[(&str, bool)],
) -> f32 {
    let mut at = x;
    for (n, (text, on)) in (from..).zip(all) {
        let w = (p.wide(text, strong(16., LABEL)) + 32.).ceil();
        p.choice(
            [at, y, w, 36.],
            Id::Button(Button::Other(n)),
            text,
            *on,
            None,
        );
        at += w - 1.;
    }
    at + 1.
}
/// The heading of a group and a quiet remark at its right end.
pub(super) fn heading(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, text: &str, note: &str) {
    let ink = plain(16., LABEL).right();
    let long = if note.is_empty() {
        0.
    } else {
        (p.wide(note, ink) + 12.).min(w * 0.6)
    };
    p.heading([x, y, w - long, h], text);
    p.say([x + w - long, y, long, h], note, ink);
}
/// What a card of a power or a move shows.
pub(super) struct Look<'t> {
    pub icon: &'t str,
    pub name: &'t str,
    pub line: &'t str,
    /// Not learned: grey, with a broken edge.
    pub shut: bool,
    pub off: Option<&'t str>,
    pub on: bool,
    /// The room kept free at the right end of both lines.
    pub right: [f32; 2],
}
/// A card with its picture and two lines. The right end is up to the caller.
pub(super) fn card(p: &mut Paint<'_, '_>, r: Rect, id: Id, look: &Look) {
    let feel = p.feel(id);
    let traits = Traits::TIP | Traits::MENU | Traits::LIFT;
    p.put(r, id, traits).off = look.off.map(|w| w.to_owned().into());
    let dim = look.off.is_some() || look.shut;
    if look.shut {
        p.fill(r, 0x70100e15);
        p.dashes(r, 0xff57546a);
        if feel.hot > 0. {
            p.border(r, crate::gate::ui::look::faint(SILVER, feel.hot));
        }
    } else {
        let edge = Edge {
            hot: if dim { feel.hot * 0.35 } else { feel.hot },
            sunk: feel.sunk && !dim,
            on: look.on,
            off: dim && !look.on,
        };
        p.slab(r, edge);
    }
    let light = if look.shut {
        0.32
    } else if dim {
        0.55
    } else {
        1.
    };
    p.c.icon(look.icon, [r[0] + 11., r[1] + 8., 40., 40.], light);
    let (name, line) = if dim { (LABEL, OFF) } else { (IVORY, LABEL) };
    let [w, low] = look.right.map(|free| r[2] - 62. - free - 8.);
    p.say(
        [r[0] + 62., r[1] + 6., w, 22.],
        look.name,
        strong(16., name),
    );
    p.say(
        [r[0] + 62., r[1] + 29., low, 21.],
        look.line,
        plain(15., line),
    );
}

/// Where the groups and cards stand in a list of this width.
enum Put {
    Head(usize),
    Card(usize),
    Fold,
}
fn plan(mine: &State, word: &str, w: f32) -> (Vec<(Rect, Put)>, f32) {
    let mut all = Vec::with_capacity(mine.cards.len() + mine.groups.len());
    let columns = if w >= 560. { 2 } else { 1 };
    let wide = (w - GAP * (columns - 1) as f32) / columns as f32;
    let x = |n: usize| (n % columns) as f32 * (wide + GAP);
    let mut y = 0.;
    let mut half = false;
    let mut folded = false;
    for (n, group) in mine.groups.iter().enumerate() {
        let cards = group.cards.clone();
        let seen: Vec<usize> = cards
            .filter(|&c| mine.shown(&mine.cards[c], word))
            .collect();
        if seen.is_empty() {
            continue;
        }
        if !group.own() && word.is_empty() && mine.only == Only::All {
            if !folded {
                folded = true;
                half = false;
                all.push(([0., y + 6., w, 36.], Put::Fold));
                y += 36. + 18.;
            }
            if !mine.open {
                continue;
            }
        }
        // Two small disciplines share a row.
        let small = columns == 2 && seen.len() == 1 && group.dots.is_some();
        if half && small {
            let at = x(1);
            all.push(([at, y - HEAD - PITCH - 10., wide, 28.], Put::Head(n)));
            all.push(([at, y - PITCH - 10., wide, HIGH], Put::Card(seen[0])));
            half = false;
            continue;
        }
        all.push(([0., y, if small { wide } else { w }, 28.], Put::Head(n)));
        y += HEAD;
        for (k, &c) in seen.iter().enumerate() {
            let at = [x(k), y + (k / columns) as f32 * PITCH, wide, HIGH];
            all.push((at, Put::Card(c)));
        }
        y += seen.len().div_ceil(columns) as f32 * PITCH + 10.;
        half = small;
    }
    (all, (y - 18.).max(0.))
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>, body: Rect, who: Person) {
    // The sheet follows a pointer that rests on a card.
    let old = p.ui.screen.windows.powers.pick;
    if let Some((id @ Id::Row(List::Powers, _), since)) = p.ui.hot
        && p.now.saturating_sub(since) >= REST
        && let Some(power) = p.ui.screen.windows.powers.at(id).map(|c| c.craft.power)
    {
        p.ui.screen.windows.powers.pick = Some(power);
    }
    let mut mine = std::mem::take(&mut p.ui.screen.windows.powers);
    let word = p.ui.search(WIN).text().trim().to_lowercase();
    // It never tells of a card that the filter took away.
    let fits = |c: &&Card| mine.shown(c, &word);
    if !mine.picked().is_some_and(|n| fits(&&mine.cards[n]))
        && let Some(first) = mine.cards.iter().find(fits)
    {
        mine.pick = Some(first.craft.power);
    }
    if mine.pick != old {
        refresh(g, &mut mine, who);
    }
    let beside = body[2] >= 900. && body[3] >= 300.;
    mine.beside = beside;
    let list = [
        body[0],
        body[1],
        if beside {
            body[2] - SHEET - 28.
        } else {
            body[2]
        },
        body[3],
    ];
    // In a low window the filters scroll away with the list.
    let low = body[3] < LOW;
    let top = if low { TOP } else { 0. };
    // Without a power there is nothing to filter and no sheet to read.
    if mine.cards.is_empty() {
        p.nothing(body, &format!("{} has no powers of the blood.", who.name()));
        p.ui.screen.windows.powers = mine;
        return;
    }
    if !low {
        above(p, list, &mine);
    }
    let area = [list[0], list[1] + TOP - top, list[2], list[3] - TOP + top];
    {
        let tall = plan(&mine, &word, area[2]).1 + top;
        let bar = if tall > area[3] { BAR } else { 0. };
        let (all, tall) = plan(&mine, &word, area[2] - bar);
        let none = all.is_empty();
        p.scroll(
            Track::List(List::Powers),
            area,
            tall + top,
            |p, r, [from, to]| {
                if low {
                    above(p, r, &mine);
                }
                if none {
                    let why = match mine.only == Only::Ready && !mine.leads {
                        true => mine.idle.clone(),
                        false => "Nothing here fits.".into(),
                    };
                    p.nothing([r[0], r[1] + top, r[2], 60.], &why);
                }
                for (at, what) in all {
                    let r = [r[0] + at[0], r[1] + top + at[1], at[2], at[3]];
                    if r[1] + r[3] < from - 4. || r[1] > to + 4. {
                        continue;
                    }
                    match what {
                        Put::Head(n) => head(p, r, &mine.groups[n]),
                        Put::Fold => fold(p, r, &mine, who),
                        Put::Card(n) => power(p, r, n, &mine),
                    }
                }
            },
        );
    }
    if beside {
        let r = [body[0] + body[2] - SHEET, body[1], SHEET, body[3]];
        if let Some(n) = mine.picked() {
            leaf(g, p, r, &mine, &mine.cards[n]);
        }
    }
    p.ui.screen.windows.powers = mine;
}
/// The filters and the search field.
fn above(p: &mut Paint<'_, '_>, [x, y, w, _]: Rect, mine: &State) {
    let tabs = FILTERS.map(|(only, text)| (text, only == mine.only));
    let from = filters(p, [x, y], ONLY, &tabs) + GAP;
    p.search([from, y, x + w - from, 36.], WIN, "Search the powers");
}
fn head(p: &mut Paint<'_, '_>, r: Rect, group: &Group) {
    let Some(have) = group.dots else {
        return heading(p, r, group.name, "Every vampire");
    };
    const WIDE: f32 = 90.;
    p.heading([r[0], r[1], r[2] - WIDE - 6., r[3]], group.name);
    let dots = Points {
        have,
        most: 5,
        ..Points::default()
    };
    p.dots([r[0] + r[2] - WIDE + 1., r[1] + 7.], 14., dots);
}
fn fold(p: &mut Paint<'_, '_>, r: Rect, mine: &State, who: Person) {
    let id = Id::Button(Button::Other(FOLD));
    let text = format!("Unknown to {}", who.name());
    let room = p.fold(r, id, &text, mine.open);
    let names: Vec<_> = (mine.groups.iter().filter(|g| !g.own()))
        .map(|g| g.name)
        .collect();
    p.say(room, &names.join(", "), plain(16., LABEL).right());
}
fn power(p: &mut Paint<'_, '_>, r: Rect, n: usize, mine: &State) {
    let card = &mine.cards[n];
    let k = &card.craft;
    let off = mine.off(card);
    let line = match (card.needs(), &k.needs) {
        (Some((what, _)), _) if card.next => format!("Next: {what}"),
        (Some((what, _)), _) => format!("Needs {what}"),
        (None, Some(needs)) => needs.clone(),
        _ if k.power == Power::Feed && mine.exploring => "Find a vessel to feed on".to_owned(),
        _ => words::brief(k.power).to_owned(),
    };
    let right = 26. + 28. * card.costs.len() as f32;
    let look = Look {
        icon: k.icon,
        name: k.name,
        line: &line,
        shut: !k.known,
        // Of somebody who does not lead the powers are only looked at.
        off: off.as_deref().filter(|_| mine.leads || !k.known),
        on: mine.pick == Some(k.power) || k.lit,
        right: [if k.known { right } else { 34. }; 2],
    };
    self::card(p, r, Id::Row(List::Powers, n as u32), &look);
    let (end, middle) = (r[0] + r[2] - 14., r[1] + HIGH / 2.);
    if !k.known {
        let (sign, tint) = if card.next {
            (Sign::Up, AMBER)
        } else {
            (Sign::Lock, 0xffb7b4c3)
        };
        p.c.sign(sign, [end - 20., middle - 10., 20., 20.], tint);
        return;
    }
    let y = if card.bar.is_some() {
        r[1] + 7.
    } else {
        middle - 10.
    };
    cost_marks(p, [end, y], &card.costs);
    if let Some(key) = &card.bar {
        bar_mark(p, [end, r[1] + 30.], key);
    }
}
/// What it costs, ending at a point, 20 high.
pub(super) fn cost_marks(p: &mut Paint<'_, '_>, [end, y]: [f32; 2], costs: &[Cost]) -> f32 {
    let mut x = end;
    for cost in costs.iter().rev() {
        let wide = match cost {
            Cost::Blood(_) => 36.,
            Cost::Will(_) => 12.,
            Cost::Action(_) => 17.,
            Cost::Arrows(_) => 38.,
            Cost::Move(_) => 20.,
        };
        x -= wide;
        if let Cost::Move(_) = cost {
            p.c.sign(Sign::Run, [x, y, 20., 20.], LABEL);
        } else {
            p.costs([x, y], 20., std::slice::from_ref(cost), false);
        }
        x -= 8.;
    }
    x
}
/// It stands on the bar, and under which key.
fn bar_mark(p: &mut Paint<'_, '_>, [end, y]: [f32; 2], key: &str) {
    let ink = strong(15., MINT);
    let w = p.wide(key, ink).min(60.);
    p.say([end - w - 1., y, w + 1., 20.], key, ink);
    p.c.sign(Sign::Bar, [end - w - 22., y + 1., 18., 18.], MINT);
}
