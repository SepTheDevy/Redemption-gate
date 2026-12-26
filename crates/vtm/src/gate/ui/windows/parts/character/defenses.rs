//! How a member answers an attack: one row for each kind of attack, with what
//! happens when it comes and how often it hits through each answer. What is
//! asked of the game is asked in `look`.
use super::*;
use crate::gate::{
    bar::{Tile, plan_icon},
    canvas::RUBY,
    figures::guard::Faced,
    inventory::Item,
    keys::{Habit, Reaction, kinds::Against},
    tactics::Plan,
    ui::{
        look::{BAR, Button as Knob, Edge, Size, plain, sign::Sign, strong},
        spot::{Track, Traits},
    },
};
use vtm_game::rpg::dark_ages::Defense;

mod words;

/// Whether this window has taken over from the old one.
pub const READY: bool = true;

/// Three numbers for what happens and four for the answers of each kind.
const TAB: u16 = 5800;
const BOX: u16 = 5820;
const KIND: u16 = 5840;
const WILL: u16 = 5850;
const PAIN: u16 = 5851;
const TABS: [&str; 3] = ["Ask me", "By itself", "Never"];
const FIRST: [Reaction; 3] = [Reaction::Parry, Reaction::Dodge, Reaction::Block];
/// The heart beside the three defenses: nothing is done.
const TAKE: usize = 3;

const HEAD: f32 = 37.;
const HIGH: f32 = 112.;
const LEAST: f32 = 88.;
const SMALL: f32 = 140.;
const LOW: f32 = 70.;
/// The three columns of a wide window: the kind, what happens, the answers.
const COLUMNS: [f32; 2] = [232., 509.];
const TABS_WIDE: f32 = 249.;
const GAP: f32 = 8.;

struct Side {
    to: Against,
    habit: Habit,
    first: Reaction,
    faced: Faced,
    /// Whose attack it is.
    by: String,
}
#[derive(Default)]
pub struct State {
    who: Person,
    /// The leading member is shown. Only that one spends willpower.
    leads: bool,
    alone: bool,
    /// The foe of the numbers, empty without one.
    foe: String,
    sides: Vec<Side>,
    icons: [&'static str; 3],
    /// A ten on this defense counts twice.
    twice: [bool; 3],
    will: String,
    comes_back: String,
    /// The defenses that wait for the next attacks, in their order.
    ready: String,
    spend: [(String, Option<&'static str>); 2],
}
impl State {
    /// The answer that stands out: the first choice, or taking the hit.
    fn chosen(&self, s: &Side) -> usize {
        match s.habit {
            Habit::Never => TAKE,
            _ => FIRST.iter().position(|&r| r == s.first).unwrap_or(1),
        }
    }
}
fn tab_of(h: Habit) -> usize {
    match h {
        Habit::Ask => 0,
        Habit::Auto(_) => 1,
        Habit::Never => 2,
    }
}
/// The row and the place in it a number belongs to.
fn part(n: u16, from: u16, many: u16) -> Option<(usize, usize)> {
    let n = n.checked_sub(from).filter(|&n| n < 4 * many)?;
    Some((usize::from(n / many), usize::from(n % many)))
}
fn id(n: u16) -> Id {
    Id::Button(Button::Other(n))
}

/// What it does itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Ask, by itself or never, for one kind of attack.
    Happens(Against, Habit),
    First(Against, Reaction),
    /// The row of one kind counts for all kinds.
    Everywhere(Against),
}
pub(in crate::gate) fn run(g: &mut Gate, _: &Handle, d: Deed) {
    match d {
        Deed::Happens(to, habit) => g.choose_habit_for(to, habit),
        Deed::First(to, first) => g.choose_first(to, first),
        Deed::Everywhere(to) => g.same_for_all(to),
    }
}
fn deed(d: Deed) -> Does {
    Does::Order(Order::Deed(super::super::Deed::Defenses(d)))
}
fn happens(s: &Side, tab: usize) -> Does {
    let habit = [Habit::Ask, Habit::Auto(s.first), Habit::Never][tab];
    deed(Deed::Happens(s.to, habit))
}
fn answer(s: &Side, n: usize) -> Does {
    match FIRST.get(n) {
        Some(&first) => deed(Deed::First(s.to, first)),
        None => happens(s, 2),
    }
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let mine = &s.windows.defenses;
        let (Kind::Click(_), Id::Button(Button::Other(n))) = (t.kind, t.id) else {
            return vec![];
        };
        if let Some(k) = [WILL, PAIN].iter().position(|&at| at == n) {
            let plan = [Plan::Will, Plan::Pain][k];
            if !mine.leads || mine.spend[k].1.is_some() {
                return vec![];
            }
            return vec![Does::Act(g.face(Tile::Skill(plan)).3)];
        }
        if let Some((row, tab)) = part(n, TAB, 3) {
            return mine
                .sides
                .get(row)
                .map(|s| happens(s, tab))
                .into_iter()
                .collect();
        }
        let Some((row, k)) = part(n, BOX, 4) else {
            return vec![];
        };
        let side = mine.sides.get(row);
        let side = side.filter(|s| k == TAKE || s.faced.stands[k].why.is_none());
        side.map(|s| answer(s, k)).into_iter().collect()
    }
    fn tip(&self, g: &Gate, s: &view::State, id: Id, long: bool) -> Option<Tip> {
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        words::tip(g, &s.windows.defenses, n, long)
    }
    fn menu(&self, _: &Gate, s: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
        let mine = &s.windows.defenses;
        let Id::Button(Button::Other(n)) = id else {
            return None;
        };
        let (row, tab) = part(n, TAB, 3)
            .or_else(|| part(n, BOX, 4))
            .or_else(|| part(n, KIND, 1))?;
        let side = mine.sides.get(row)?;
        let mut lines = Vec::new();
        if n < BOX {
            let on = tab_of(side.habit) == tab;
            let line = Line::new(TABS[tab], happens(side, tab));
            lines.push(if on { line.sign(Sign::Check) } else { line });
        } else if n < KIND {
            let why = side.faced.stands.get(tab).and_then(|s| s.why);
            let line = Line::new(words::click(tab), answer(side, tab));
            lines.push(match why {
                Some(why) => line.off(why),
                None => line,
            });
        }
        let all = deed(Deed::Everywhere(side.to));
        lines.push(Line::new("The same for every kind of attack", all));
        Some((side.to.label().into(), lines))
    }
    fn look(&self, g: &mut Gate, s: &mut view::State, _: &Windows) {
        let who = s.windows.frame.who;
        refresh(g, &mut s.windows.defenses, who);
    }
}

/// The foe whose turn is next, else the target.
fn foe(g: &Gate) -> Option<usize> {
    let of = |i: &usize| *i >= g.team() && g.units.get(*i).is_some_and(|u| u.alive());
    let round = g.order.iter().cycle().skip(g.turn).take(g.order.len());
    let next = round.copied().filter(of).find(|&i| g.units[i].engaged);
    next.or_else(|| g.plan_target().filter(of))
}
/// What the question offers first as long as the player chose nothing.
fn safest(f: &Faced) -> Reaction {
    let hits = |n: &usize| f.through[*n].unwrap_or(1.);
    let free = (0..FIRST.len()).filter(|&n| f.stands[n].why.is_none());
    let best = free.min_by(|a, b| hits(a).total_cmp(&hits(b)));
    best.map_or(Reaction::Dodge, |n| FIRST[n])
}
/// Reads everything the page shows from the game.
fn refresh(g: &Gate, mine: &mut State, who: Person) {
    mine.sides.clear();
    let Some(i) = g.campaign.party.index(who).filter(|&i| i < g.units.len()) else {
        return;
    };
    let lead = g.campaign.party.lead;
    (mine.who, mine.leads) = (who, who == lead);
    mine.alone = g.team() == 1;
    let foe = foe(g);
    mine.foe = foe.map(|i| g.log_name(i)).unwrap_or_default();
    for to in Against::ALL {
        let faced = g.faced(i, foe, to);
        let first = g.keys.wished(to).unwrap_or_else(|| safest(&faced));
        mine.sides.push(Side {
            to,
            habit: g.keys.habit_for(to),
            first,
            by: faced.by.map(|i| g.log_name(i)).unwrap_or_default(),
            faced,
        });
    }
    let guards = [Defense::Parry(0), Defense::Dodge(0), Defense::Block(0)];
    let f = g.profile(i);
    mine.twice = guards.map(|d| !f.mods.exploding && f.defense_specialty(d));
    mine.icons = guards.map(|d| plan_icon(Plan::Guard(d), Item::Sword));
    mine.will = g.willpower_figure(i).value();
    mine.comes_back = format!(
        "One back for all after 3 foes, {} so far",
        g.campaign.willpower_progress
    );
    let waiting = std::iter::once(g.guard).chain(g.rules.guards.iter().map(|w| w.0));
    let waiting = waiting.filter(|_| mine.leads);
    let names: Vec<_> = waiting.filter_map(words::name).collect();
    mine.ready = names.join(", then ").to_lowercase();
    mine.spend = [Plan::Will, Plan::Pain].map(|plan| {
        let tile = Tile::Skill(plan);
        (g.face(tile).1.to_owned(), g.tile_reason(tile))
    });
}

/// The keys that work here and one remark, for the lower edge.
pub(in crate::gate) fn foot(_: &Gate, ui: &Ui) -> Low {
    let mine = &ui.screen.windows.defenses;
    let click = ("Click".into(), "Make it the first choice");
    Low {
        keys: vec![click],
        right: if mine.foe.is_empty() {
            "Chances against a plain knight".into()
        } else {
            format!("Chances against {}", mine.foe)
        },
    }
}

pub(in crate::gate) fn show(_: &Gate, p: &mut Paint<'_, '_>, body: Rect, who: Person) {
    let mine = std::mem::take(&mut p.ui.screen.windows.defenses);
    let [x, y, w, h] = body;
    if mine.sides.is_empty() {
        p.nothing(body, &format!("{} is not here.", who.name()));
    } else {
        let wide = w >= 900.;
        let head = if wide { HEAD } else { 0. };
        let row = if wide {
            ((h - head - LOW) / 4.).clamp(LEAST, HIGH)
        } else {
            SMALL
        };
        let tall = head + 4. * row + LOW;
        let full = [x, y, w, h];
        p.scroll(Track::List(List::Defenses), full, tall, |p, r, seen| {
            let w = if tall > h { r[2].min(w - BAR) } else { r[2] };
            let [x, y] = [r[0], r[1]];
            if wide {
                heads(p, [x, y, w, head], &mine);
            }
            for (n, side) in mine.sides.iter().enumerate() {
                let r = [x, y + head + n as f32 * row, w, row];
                if r[1] + row < seen[0] || r[1] > seen[1] {
                    continue;
                }
                line(p, r, n, side, &mine);
                p.hair_line(x, r[1] + row, w);
            }
            let end = y + head + 4. * row;
            if end + LOW > seen[0] && end < seen[1] {
                low(p, [x, end, w, LOW], &mine);
            }
        });
    }
    p.ui.screen.windows.defenses = mine;
}
fn heads(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, mine: &State) {
    let ink = strong(16., IVORY);
    let [at, boxes] = COLUMNS;
    p.say([x, y - 4., at - 10., 28.], "Someone attacks with", ink);
    let answers = format!("{} answers", mine.who.name());
    p.say([x + at, y - 4., boxes - at - 10., 28.], &answers, ink);
    p.say([x + boxes, y - 4., 160., 28.], "First choice", ink);
    let note = plain(16., LABEL).right();
    p.say([x + w - 200., y - 4., 200., 28.], "Chance to be hit", note);
    p.rule(x, y + h - 6., w);
}
/// One kind of attack. In a narrow window the answers stand below the name.
fn line(p: &mut Paint<'_, '_>, r: Rect, n: usize, side: &Side, mine: &State) {
    let [x, y, w, h] = r;
    let wide = w >= 880.;
    let middle = if wide { y + h / 2. } else { y + 36. };
    let from = if wide {
        x + COLUMNS[0]
    } else {
        x + w - TABS_WIDE
    };
    let name = [x, middle - 26., from - x - 10., 52.];
    p.put(name, id(KIND + n as u16), Traits::TIP | Traits::MENU);
    p.disc([x + 22., middle], 22., [0xff2b2834, 0xff15131b], 0.);
    let sign = words::sign(side.to);
    p.c.sign(sign, [x + 10., middle - 12., 24., 24.], IVORY);
    let text = [x + 58., middle - 25., name[2] - 58., 25.];
    p.say(text, side.to.label(), strong(18., IVORY));
    let about = [text[0], middle + 1., text[2], 22.];
    p.say(about, words::examples(side.to), plain(16., LABEL));
    tabs(p, [from, middle - 17., TABS_WIDE, 34.], n, side);
    let (left, top, high) = if wide {
        (x + COLUMNS[1], y + (h - 74.) / 2., 74.)
    } else {
        (x, y + 68., 62.)
    };
    let each = (x + w - left - 3. * GAP) / 4.;
    for k in 0..4 {
        let r = [left + k as f32 * (each + GAP), top, each, high];
        choice(p, r, n, k, side, mine);
    }
}
/// Ask me, by itself, never: three blocks side by side.
fn tabs(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, n: usize, side: &Side) {
    let long = TABS.map(|s| p.wide(s, strong(16., IVORY)));
    let free = (w - long.iter().sum::<f32>()) / 3.;
    let mut at = x;
    for (k, text) in TABS.iter().enumerate() {
        let r = [at, y, long[k] + free, h];
        let on = tab_of(side.habit) == k;
        let id = id(TAB + (3 * n + k) as u16);
        p.choice(r, id, text, on, None);
        at += long[k] + free;
    }
}
/// One answer with how often the attack still hits.
fn choice(p: &mut Paint<'_, '_>, r: Rect, n: usize, k: usize, side: &Side, mine: &State) {
    let id = id(BOX + (4 * n + k) as u16);
    let stand = side.faced.stands.get(k);
    let why = stand.and_then(|s| s.why);
    let on = mine.chosen(side) == k;
    let feel = p.feel(id);
    p.put(r, id, Traits::TIP | Traits::MENU).off = why.map(Into::into);
    let name = stand.map_or("Take it", |s| s.name);
    let [x, y, w, h] = r;
    let middle = y + h / 2.;
    if let (Some(stand), Some(why)) = (stand, why) {
        p.fill(r, 0x70100e15);
        p.dashes(r, if on { SILVER } else { 0xff57546a });
        if on {
            corner(p, r);
        }
        p.say(
            [x + 10., middle - 25., w - 24., 24.],
            name,
            plain(16., LABEL),
        );
        let brief = words::brief(stand.defense, why);
        p.say([x + 10., middle, w - 14., 22.], brief, plain(15., OFF));
        return;
    }
    let edge = Edge {
        hot: feel.hot,
        sunk: feel.sunk,
        on,
        off: false,
    };
    p.slab(r, edge);
    if on {
        let one = p.one();
        p.fill([x + one, y + h - 3. - one, w - 2. * one, 3.], RUBY);
        corner(p, r);
    }
    match mine.icons.get(k) {
        Some(icon) => p.c.icon(icon, [x + 10., middle - 16., 32., 32.], 1.),
        None => {
            let at = [x + 14., middle - 12., 24., 24.];
            p.c.sign(Sign::Heart, at, edge.text());
        }
    }
    let hit = match side.faced.through.get(k) {
        Some(through) => through.unwrap_or(side.faced.open),
        None => side.faced.open,
    };
    let ink = if on { IVORY } else { SILVER };
    p.say([x + 52., middle - 25., w - 66., 24.], name, plain(16., ink));
    let chance = crate::gate::figures::percent(hit);
    p.say(
        [x + 52., middle - 2., w - 56., 26.],
        &chance,
        strong(19., IVORY),
    );
}
/// The white corner of the first choice, so that its colour is not alone.
fn corner(p: &mut Paint<'_, '_>, [x, y, w, _]: Rect) {
    let one = p.one();
    let side = (14. / one).round().max(1.);
    for n in 0..side as usize {
        let n = n as f32;
        let long = (side - n) * one;
        p.fill([x + w - long, y + n * one, long, one], IVORY);
    }
}
/// Willpower, the defenses that wait and what a point of it does.
fn low(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, mine: &State) {
    let top = y + (h - 46.) / 2. + 2.;
    let mut end = x + w;
    if mine.leads {
        for (k, number) in [(1, PAIN), (0, WILL)] {
            let (name, off) = &mine.spend[k];
            let knob = Knob::new(id(number), name).size(Size::Middle).off(*off);
            let long = p.button_wide(&knob);
            end -= long;
            p.button_in([end, top + 4., long, 38.], knob);
            end -= GAP;
        }
    }
    let words = [
        ("Willpower  ", strong(16., IVORY)),
        (&mine.will, strong(16., IVORY)),
    ];
    let mut left = p.mixed([x, top, (end - x).min(300.), 24.], &words);
    let hint = plain(15., LABEL);
    let long = p.wide(&mine.comes_back, hint).min(end - x - 10.);
    p.say([x, top + 23., long + 1., 22.], &mine.comes_back, hint);
    left = left.max(x + long) + 28.;
    let room = end - left - 10.;
    if room < 120. {
        return;
    }
    if !mine.ready.is_empty() {
        p.say([left, top, room, 24.], "Ready now", strong(16., IVORY));
        p.say([left, top + 23., room, 22.], &mine.ready, hint);
    } else if !mine.alone {
        p.say([left, top, room, 24.], "Answers", strong(16., IVORY));
        let text = "One setting for the whole party";
        p.say([left, top + 23., room, 22.], text, hint);
    }
}
