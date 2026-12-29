//! The large map: the picture of the level fills the window, what is known
//! stands on it and in a list beside it.
use super::*;
use crate::gate::ui::look::{hue::*, lean, plain, strong, title};
use crate::gate::{
    Action, Phase,
    keys::Bind,
    ui::{Ui, ask::Ask, gesture::Ms, spot::Track, tip::Row, view::bits::Life},
};
use crate::gate::{
    METRE, Pos, distance,
    story::{
        notes::{MARKS, MarkKind},
        places::{Sign as Kind_, Spot as Place},
        view::{Flat, Frame, Glide, View},
    },
};
use std::sync::atomic::{AtomicU64, Ordering};

mod plan;
mod side;
pub(in crate::gate) use side::row_below;

/// Whether this window has taken over from the old one.
pub const READY: bool = true;
const WIN: Win = Win::Map;

const SURFACE: u16 = 6700;
const NEARER: u16 = 6701;
const FARTHER: u16 = 6702;
const CENTRE: u16 = 6703;
const NAMES: u16 = 6704;
const MARKING: u16 = 6706;
const SIGNS: u16 = 6705;
const GOAL: u16 = 6707;
const RESULTS: u16 = 6708;
/// The signs on the plan, numbered like the places.
const MARKERS: u16 = 6800;
const MOST_SIGNS: u16 = 100;
/// The question for the name of a new mark, and those for a new name.
const NEW_MARK: u16 = 6710;
const RENAME: u16 = 6720;

/// The first look has at least this many pixels for one metre.
const READABLE: f32 = 5.;
/// Pixels of the sheet that are made ready in one picture.
const CHUNK: usize = 400_000;
/// How large the plan is on a usual screen.
const USUAL: [f32; 2] = [1300., 600.];
/// Pictures between two new looks at the places.
const AGE: u8 = 12;

/// Esc ends the marking before it closes the map.
pub(in crate::gate) fn step_back(ui: &mut Ui) -> bool {
    let free = ui.ask.is_none() && ui.menu.is_none() && ui.carry.is_none();
    free && ui.windows.front() == Some(Win::Map)
        && std::mem::take(&mut ui.screen.windows.map.setting)
}
/// Whether the look is as close, or as far, as it goes.
fn ends(frame: &Frame, view: View) -> (bool, bool) {
    let near = view.scale * 1.01 >= frame.close();
    (near, view.scale <= frame.fit() * 1.01)
}

/// Which place or ground is chosen. A place keeps it while the list is made
/// again.
#[derive(Clone, Debug, PartialEq)]
enum Which {
    Spot(Key),
    Ground(Pos),
}
#[derive(Clone, Debug, PartialEq)]
struct Key {
    action: Option<Action>,
    mark: Option<usize>,
    name: String,
    /// Ways not seen yet may have the same name.
    at: Option<[i32; 2]>,
}
fn key(s: &Place) -> Key {
    Key {
        action: s.action,
        mark: s.mark,
        name: s.name.clone(),
        at: (s.sign == Kind_::Unseen).then(|| [s.at[0] as i32, s.at[1] as i32]),
    }
}

/// The goal of the chapter and where it is, when somebody has seen it.
struct Goal {
    name: String,
    at: Option<Pos>,
    far: Option<u32>,
}

/// The sheet on its way to the screen.
#[derive(Default)]
struct Sheet {
    /// Bytes made ready so far, of which version of the picture.
    job: Option<(u32, [u32; 2], Vec<u8>)>,
    /// A finished one, for the next picture to take.
    ready: Option<(u64, [u32; 2], Vec<u8>)>,
    /// What the screen holds: its number and the version of the picture.
    kept: Option<(u64, u32)>,
}

/// What it remembers between two pictures.
#[derive(Default)]
pub struct State {
    /// Where the map shall look when it opens.
    pub aim: Option<Pos>,
    open: bool,
    level: String,
    view: Option<View>,
    glide: Option<Glide>,
    /// A place to move the look to.
    go: Option<Flat>,
    /// The view when a drag began.
    grab: Option<(Ms, View)>,
    /// The plan as last drawn, its corner in pixels and the pixels of a unit.
    plan: [f32; 4],
    origin: [f32; 2],
    unit: f32,
    alt: bool,
    /// The place under the pointer.
    hot: Option<usize>,
    /// The pointer in pixels, as the last picture saw it.
    pointer: [f32; 2],
    chosen: Option<Which>,
    /// The next click sets a mark.
    setting: bool,
    no_names: bool,
    no_signs: bool,
    spots: Vec<Place>,
    far: Vec<Option<u32>>,
    /// Which of them was asked last.
    turn: usize,
    doors: Vec<crate::gate::story::places::Shut>,
    goal: Option<Goal>,
    /// The way shown to a place, and where it leads.
    way: Option<(Pos, Vec<Pos>)>,
    age: u8,
    /// The list is sorted anew with the next look.
    fresh: bool,
    /// Where the hero stood when the places were looked at.
    from: Pos,
    sheet: Sheet,
    /// Where the mark being named shall be.
    naming: Option<Pos>,
}

impl State {
    /// The view of this picture, on the way there when it moves.
    fn seen(&self, now: Ms) -> Option<View> {
        match &self.glide {
            Some(g) if !g.over(now) => Some(g.at(now)),
            _ => self.view,
        }
    }
    fn of(&self, id: Id) -> Option<usize> {
        let i = match id {
            Id::Row(List::Places, n) => n as usize,
            Id::Button(Button::Other(n)) if (MARKERS..MARKERS + MOST_SIGNS).contains(&n) => {
                usize::from(n - MARKERS)
            }
            _ => return None,
        };
        (i < self.spots.len()).then_some(i)
    }
    /// The world place under a pixel of the screen.
    fn place(&self, g: &Gate, at: [f32; 2]) -> Option<Flat> {
        let view = self.view?;
        let frame = g.map_frame([self.plan[2], self.plan[3]]);
        let pointer = [0, 1].map(|k| (at[k] - self.origin[k]) / self.unit.max(0.01));
        Some(view.place(&frame, pointer))
    }
    /// The ground that was seen under a pixel of the screen.
    fn ground(&self, g: &Gate, at: [f32; 2]) -> Option<Pos> {
        let reach = 8. / self.view?.scale.max(0.001);
        g.map_ground(self.place(g, at)?, reach)
    }
}

/// A player can double-click either the row in the list or its marker.
/// Only offer controls that correspond to a place actually revealed on this map.
/// The first paint measures the map. Only the next one has its list of places.
pub(in crate::gate) fn populated(g: &Gate) -> bool {
    let m = &g.ui.screen.windows.map;
    m.open && !m.fresh && m.view.is_some() && m.level == level_name(g)
}

/// Travel to the edge of known ground using a "Way to the …" row.
/// The real map must expose it and allow walking there.
pub(in crate::gate) fn explore_towards(g: &Gate, goal: Pos) -> Option<Id> {
    let m = &g.ui.screen.windows.map;
    let tree = g.map.tree(goal);
    m.spots
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            s.sign == Kind_::Unseen && s.walk.is_ok() && distance(g.hero().at, s.stand) > METRE
        })
        .min_by_key(|(_, s)| {
            (
                tree.cost[g.map.locate(s.stand).0],
                distance(goal, s.stand) as u32,
            )
        })
        .map(|(i, _)| Id::Row(List::Places, i as u32))
}

pub(in crate::gate) fn destinations(g: &Gate, a: Action) -> Vec<(Id, bool)> {
    let m = &g.ui.screen.windows.map;
    let button = |n| Id::Button(Button::Other(n));
    if a == Action::Route {
        return vec![(button(GOAL), true), (button(RESULTS), false)];
    }
    m.spots
        .iter()
        .enumerate()
        .filter(|(_, s)| s.action == Some(a))
        .flat_map(|(i, _)| {
            [
                (Id::Row(List::Places, i as u32), true),
                (button(MARKERS + i as u16), true),
            ]
        })
        .collect()
}

/// What the tests look at.
#[cfg(test)]
impl State {
    pub(in crate::gate) fn test_view(&self) -> Option<View> {
        self.view
    }
    pub(in crate::gate) fn test_setting(&self) -> bool {
        self.setting
    }
    pub(in crate::gate) fn test_switches(&self) -> [bool; 2] {
        [!self.no_names, !self.no_signs]
    }
    pub(in crate::gate) fn test_drawn(&self) -> bool {
        self.sheet.kept.is_some() && self.sheet.ready.is_none()
    }
    pub(in crate::gate) fn test_chosen(&self) -> bool {
        self.chosen.is_some()
    }
    pub(in crate::gate) fn test_way(&self) -> bool {
        self.way.is_some()
    }
    /// The plan in pixels.
    /// Where every place stands, and how long the way there is said to be.
    pub(in crate::gate) fn test_ways(&self) -> Vec<(Pos, Option<u32>)> {
        let stands = self.spots.iter().map(|p| p.stand);
        stands.zip(self.far.iter().copied()).collect()
    }
    pub(in crate::gate) fn test_plan(&self) -> [f32; 4] {
        let [_, _, w, h] = self.plan;
        let [x, y] = self.origin;
        [x, y, w * self.unit, h * self.unit]
    }
    pub(in crate::gate) fn test_place(&self, g: &Gate, at: [f32; 2]) -> Option<Flat> {
        self.place(g, at)
    }
    /// Two rows change places, as the list did when it sorted itself.
    pub(in crate::gate) fn test_swap(&mut self, a: usize, b: usize) {
        self.spots.swap(a, b);
        self.far.swap(a, b);
    }
    /// The places as listed: name and whether it is an own mark.
    pub(in crate::gate) fn test_places(&self) -> Vec<(String, bool)> {
        let list = self.spots.iter();
        list.map(|s| (s.name.clone(), s.mark.is_some())).collect()
    }
}

/// What it does itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Walk(Pos),
    /// Walk to a thing of the level and use it.
    Site(usize),
    /// Walk to somebody and speak.
    Unit(usize),
    Say(&'static str),
    Route,
    Mark(Pos),
    Rename(usize),
    Kind(usize, MarkKind),
    Remove(usize),
    Ping(Pos),
}
fn order(d: Deed) -> Does {
    Does::Order(Order::Deed(super::Deed::Map(d)))
}

const UNSEEN: &str = "Nobody has seen this place yet.";

/// Why nobody can set out, or the walk as the old map orders it.
fn walk(g: &mut Gate, h: &Handle, to: Pos) {
    match g.map_way(to) {
        Err(why) => g.note = why.to_owned(),
        Ok(_) => g.act(h, Action::Move(to)),
    }
}
fn close(g: &mut Gate) {
    let now = g.ui.now;
    g.ui.windows.close(WIN, now);
}

pub(in crate::gate) fn run(g: &mut Gate, h: &Handle, d: Deed) {
    match d {
        Deed::Walk(to) => walk(g, h, to),
        Deed::Site(i) => {
            close(g);
            g.act(h, Action::Site(i));
        }
        Deed::Unit(i) => {
            close(g);
            g.act(h, Action::Target(i));
        }
        Deed::Say(why) => {
            g.note = why.to_owned();
            g.hear_no();
        }
        Deed::Route => {
            close(g);
            g.act(h, Action::Route);
        }
        Deed::Mark(at) => {
            let level = g.campaign.scene().0.to_ascii_lowercase();
            let level = level.trim_end_matches(".nil");
            let many = g.campaign.notes.marks(level).len();
            if many >= MARKS {
                g.note = "There is no room for another mark.".to_owned();
                return;
            }
            g.ui.screen.windows.map.naming = Some(at);
            let name = format!("Mark {}", many + 1);
            let ask = Ask::name("Name the mark", &name, Then::Game(NEW_MARK));
            g.ui.question(ask);
        }
        Deed::Rename(i) => {
            let level = g.campaign.scene().0.to_ascii_lowercase();
            let level = level.trim_end_matches(".nil");
            let Some(name) = g.campaign.notes.marks(level).get(i) else {
                return;
            };
            let ask = Ask::name("Rename the mark", &name.name, Then::Game(RENAME + i as u16));
            g.ui.question(ask);
        }
        Deed::Kind(i, kind) => {
            let name = mark_name(g, i);
            if let Some(name) = name {
                g.change_mark(i, &name, kind);
                g.ui.screen.windows.map.age = 0;
            }
        }
        Deed::Remove(i) => {
            g.unmark(i);
            g.ui.screen.windows.map.age = 0;
            g.ui.screen.windows.map.chosen = None;
        }
        Deed::Ping(at) => g.hud.ping = Some((at, g.hud.views.elapsed + 4500)),
    }
}

fn level_name(g: &Gate) -> String {
    let name = g.campaign.scene().0.to_ascii_lowercase();
    name.trim_end_matches(".nil").to_owned()
}
fn mark_name(g: &Gate, i: usize) -> Option<String> {
    let level = level_name(g);
    let mark = g.campaign.notes.marks(&level).get(i)?;
    Some(mark.name.clone())
}

/// A number for every sheet that goes to the screen.
fn next_key() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Sheet {
    /// Makes a part of the newest sheet ready for the screen.
    fn advance(&mut self, g: &Gate) {
        let picture = &g.known.picture;
        let Some(sheet) = picture.sheet() else {
            return;
        };
        let version = picture.version();
        if self.kept.is_some_and(|k| k.1 == version) {
            self.job = None;
            return;
        }
        let size = sheet.size;
        let job = self.job.take().filter(|j| j.0 == version && j.1 == size);
        let (_, _, mut bytes) = job.unwrap_or_else(|| {
            let bytes = Vec::with_capacity(sheet.pixels.len() * 4);
            (version, size, bytes)
        });
        let done = bytes.len() / 4;
        let end = (done + CHUNK).min(sheet.pixels.len());
        bytes.extend(render::ui2d::premultiply(&sheet.pixels[done..end]));
        if end == sheet.pixels.len() {
            let key = next_key();
            self.ready = Some((key, size, bytes));
            self.kept = Some((key, version));
        } else {
            self.job = Some((version, size, bytes));
        }
    }
}

/// Lets the picture of the level grow, at the size the window wants it.
fn grow(g: &mut Gate, s: &State) {
    if g.map.faces.is_empty() {
        return;
    }
    let [w, h] = match s.plan {
        [_, _, w, h] if w > 0. && h > 0. => [w, h],
        _ => USUAL,
    };
    let frame = g.map_whole([w * s.unit, h * s.unit]);
    let scale = s.view.map_or_else(|| frame.fit(), |v| v.scale * s.unit);
    g.map_picture(crate::gate::story::picture::wanted(&frame, scale));
}

/// The look when the map is new: at everything somebody has seen. In a wide
/// town, where that would be too small to read, it is round the hero.
fn first(g: &Gate, s: &State) -> Option<View> {
    let frame = g.map_frame([s.plan[2], s.plan[3]]);
    let hero = g.units.first()?.at;
    Some(frame.on([hero[0], hero[1]], frame.fit().max(READABLE / METRE)))
}

/// How long the way to a place is.
fn length(g: &mut Gate, to: Pos) -> Option<u32> {
    g.map_path(to).map(|w| w.1)
}

/// Everything the list and the plan show, asked again. A row keeps its place
/// as long as the map is open: nothing changes below the pointer. While the
/// hero stands still the ways to the places keep their length: thirty ways in
/// one picture are what the hand would feel. `again` asks for them one by one.
fn gather(g: &mut Gate, s: &mut State, still: bool) {
    let chosen = s.chosen.clone();
    let rows: Vec<Key> = if std::mem::take(&mut s.fresh) {
        vec![]
    } else {
        s.spots.iter().map(key).collect()
    };
    let mut spots = g.map_places();
    spots.extend(g.map_unseen());
    let old = std::mem::replace(&mut s.spots, spots);
    let far = std::mem::take(&mut s.far);
    let hero = g.units.first().map_or([0.; 3], |u| u.at);
    s.from = hero;
    s.far = Vec::with_capacity(s.spots.len());
    for p in &s.spots {
        let same = |o: &Place| o.stand == p.stand && o.action == p.action;
        let known = old.iter().position(same).filter(|_| still);
        let known = known.and_then(|n| far.get(n).copied());
        s.far.push(known.unwrap_or_else(|| length(g, p.stand)));
    }
    // Order of places: by the length of the way from here, marks as set.
    let mut order: Vec<usize> = (0..s.spots.len()).collect();
    order.sort_by_key(|&i| {
        let p = &s.spots[i];
        let own = p.mark.is_some();
        let far = if own {
            p.mark.map(|m| m as u32)
        } else {
            s.far[i]
        };
        let row = rows.iter().position(|k| *k == key(p));
        (own, row.unwrap_or(usize::MAX), far.unwrap_or(u32::MAX))
    });
    s.spots = order.iter().map(|&i| s.spots[i].clone()).collect();
    s.far = order.iter().map(|&i| s.far[i]).collect();
    let aim = g.goal_at();
    s.goal = aim.map(|aim| Goal {
        name: aim.name.to_owned(),
        at: aim.at,
        far: aim.at.and_then(|at| length(g, at)),
    });
    s.doors = g.map_doors();
    s.chosen = chosen.filter(|c| match c {
        Which::Spot(k) => s.spots.iter().any(|p| key(p) == *k),
        Which::Ground(_) => true,
    });
}

/// One way after the other: a door may have opened somewhere.
fn again(g: &mut Gate, s: &mut State) {
    s.turn += 1;
    let n = s.turn % s.spots.len().max(1);
    if let (Some(p), Some(far)) = (s.spots.get(n), s.far.get_mut(n)) {
        *far = length(g, p.stand);
    }
}

/// The place the way is drawn to: what the pointer is on, else the chosen one.
fn target(s: &State) -> Option<Pos> {
    let of = |i: usize| s.spots.get(i).map(|p| p.stand);
    s.hot.and_then(of).or_else(|| match &s.chosen {
        Some(Which::Spot(k)) => s.spots.iter().find(|p| key(p) == *k).map(|p| p.stand),
        Some(Which::Ground(at)) => Some(*at),
        None => None,
    })
}

fn look(g: &mut Gate, s: &mut State) {
    let level = level_name(g);
    if s.level != level {
        let aim = s.aim.take();
        *s = State {
            level,
            aim,
            no_names: s.no_names,
            no_signs: s.no_signs,
            plan: s.plan,
            origin: s.origin,
            unit: s.unit,
            ..State::default()
        };
    }
    if !s.open {
        (s.open, s.age, s.setting, s.glide) = (true, 0, false, None);
        s.far.clear();
        s.fresh = true;
    }
    if s.plan[2] <= 0. {
        return;
    }
    g.map_measure();
    if s.view.is_none() {
        s.view = first(g, s);
    }
    if let Some(at) = s.aim.take() {
        let frame = g.map_frame([s.plan[2], s.plan[3]]);
        let scale = s.view.map_or(0., |v| v.scale).max(frame.close() * 0.4);
        s.view = Some(frame.on([at[0], at[1]], scale));
        s.chosen = Some(Which::Ground(at));
        s.age = 0;
    }
    grow(g, s);
    s.sheet.advance(g);
    let moved = g
        .units
        .first()
        .is_some_and(|u| (u.at[0] - s.from[0]).hypot(u.at[1] - s.from[1]) > METRE);
    if s.age == 0 || moved {
        gather(g, s, !moved);
    } else {
        again(g, s);
    }
    s.age = (s.age + 1) % AGE;
    let to = target(s);
    let way = s.way.as_ref().map(|w| w.0);
    if to != way || moved {
        s.way = to.and_then(|to| g.map_path(to).map(|w| (to, w.0)));
    }
}

pub struct Own;
impl Page for Own {
    fn touch(&self, g: &Gate, s: &mut view::State, t: &Touch) -> Vec<Does> {
        let m = &mut s.windows.map;
        match t.kind {
            Kind::Click(n) => click(g, m, t, n),
            Kind::Wheel(steps) => {
                if let Some(view) = m.view {
                    let frame = g.map_frame([m.plan[2], m.plan[3]]);
                    let pointer = [0, 1].map(|k| (t.at[k] - m.origin[k]) / m.unit.max(0.01));
                    m.view = Some(view.zoom(&frame, pointer, steps));
                    m.glide = None;
                }
                vec![]
            }
            // Alt and the right button ping, as on the old map.
            Kind::Menu if t.mods.alt => {
                let at = m.of(t.id).map(|i| m.spots[i].at);
                let at = at.or_else(|| m.ground(g, t.at));
                at.map(Deed::Ping).map(order).into_iter().collect()
            }
            _ => vec![],
        }
    }
    fn tip(&self, g: &Gate, s: &view::State, id: Id, _: bool) -> Option<Tip> {
        let m = &s.windows.map;
        if let Id::Button(Button::Other(n)) = id {
            // At an end the reason takes the place of the name.
            let ends = m
                .view
                .map(|v| ends(&g.map_frame([m.plan[2], m.plan[3]]), v));
            if ends.is_some_and(|(near, far)| n == NEARER && near || n == FARTHER && far) {
                return None;
            }
            let title = match n {
                NEARER => "Closer",
                FARTHER => "Farther",
                CENTRE => "Back to yourself",
                GOAL => return m.goal.as_ref().map(|goal| goal_tip(g, goal)),
                MARKING => {
                    return Some(Tip {
                        title: "Set a mark".to_owned(),
                        rows: vec![Row::Text("Then click the place on the map.".to_owned())],
                        ..Tip::default()
                    });
                }
                _ => "",
            };
            if !title.is_empty() {
                return Some(Tip {
                    title: title.to_owned(),
                    ..Tip::default()
                });
            }
        }
        let i = m.of(id)?;
        Some(place_tip(g, &m.spots[i], m.far[i]))
    }
    fn menu(&self, g: &Gate, s: &view::State, id: Id) -> Option<(String, Vec<Line>)> {
        let m = &s.windows.map;
        if m.alt {
            return None;
        }
        if let Some(i) = m.of(id) {
            return Some(place_menu(m, i));
        }
        if id == Id::Button(Button::Other(GOAL)) {
            let goal = m.goal.as_ref()?;
            let route = Line::new("Walk there", order(Deed::Route)).main();
            let route = match g.phase {
                Phase::Explore => route,
                _ => route.off("Not during a fight."),
            };
            return Some((goal.name.clone(), vec![route]));
        }
        if id != Id::Button(Button::Other(SURFACE)) {
            return None;
        }
        let ground = m.ground(g, m.pointer);
        let rows = match ground {
            Some(at) => vec![
                Line::new("Walk there", order(Deed::Walk(at))).main(),
                Line::new("Set a mark here", order(Deed::Mark(at))),
                Line::new("Ping here", order(Deed::Ping(at))).key("Alt + right-click"),
            ],
            None => vec![
                Line::new("Walk there", order(Deed::Say(UNSEEN))).off(UNSEEN),
                Line::new("Set a mark here", order(Deed::Say(UNSEEN))).off(UNSEEN),
            ],
        };
        Some(("Here".to_owned(), rows))
    }
    fn look(&self, g: &mut Gate, s: &mut view::State, _: &Windows) {
        look(g, &mut s.windows.map);
    }
    fn watch(&self, g: &mut Gate, _: &Handle) {
        if g.ui.windows.open(WIN) {
            return;
        }
        let m = &mut g.ui.screen.windows.map;
        m.open = false;
        // So that the next opening has its picture: a little, now and then.
        m.age = (m.age + 1) % (2 * AGE);
        if m.age == 0 {
            let mut m = std::mem::take(&mut g.ui.screen.windows.map);
            if m.plan[2] <= 0. {
                // Nobody has opened it yet: about the size it will have.
                m.unit = g.ui.unit.scale;
            }
            grow(g, &m);
            m.age = 1;
            g.ui.screen.windows.map = m;
        }
    }
    fn reply(&self, g: &mut Gate, _: &Handle, n: u16, reply: &Reply) {
        let Reply::Name(name) = reply else {
            return;
        };
        if n == NEW_MARK {
            let Some(at) = g.ui.screen.windows.map.naming.take() else {
                return;
            };
            match g.mark_place(at, name, MarkKind::Note) {
                Ok(i) => {
                    let name = mark_name(g, i).unwrap_or_default();
                    g.ui.screen.windows.map.chosen = Some(Which::Spot(Key {
                        action: None,
                        mark: Some(i),
                        name,
                        at: None,
                    }));
                }
                Err(why) => g.note = why.to_owned(),
            }
        } else if let Some(i) = n.checked_sub(RENAME).map(usize::from) {
            let level = level_name(g);
            let kind = g.campaign.notes.marks(&level).get(i).map(|m| m.kind);
            if let Some(kind) = kind {
                g.change_mark(i, name, kind);
            }
        }
        g.ui.screen.windows.map.age = 0;
    }
}

fn goal_tip(g: &Gate, goal: &Goal) -> Tip {
    let mut rows = vec![];
    if let Some(far) = goal.far {
        rows.push(Row::Text(format!("{far} m")));
        if g.phase == Phase::Explore {
            rows.push(Row::Key("Double-click".into(), "Walk there".into()));
        }
    } else if goal.at.is_none() {
        rows.push(Row::Text("Where it is nobody has seen.".into()));
    }
    Tip {
        title: goal.name.clone(),
        kind: "Goal".into(),
        rows,
        ..Tip::default()
    }
}

fn place_tip(g: &Gate, s: &Place, far: Option<u32>) -> Tip {
    let mut rows = vec![];
    // Whoever stands there: the same words as on the panel of the target.
    if let (Some(Action::Target(i)), Kind_::Foe) = (s.action, s.sign)
        && let Some(u) = g.units.get(i)
    {
        let life = Life::of(u);
        rows.push(Row::Text(format!("{}, {}", life.text, life.word)));
        rows.push(Row::Text(format!("{:.1} m away", g.range(i) / METRE)));
    }
    match (s.walk, far) {
        (Err(why), _) => rows.push(Row::Reason(why.to_owned())),
        (Ok(()), Some(m)) => rows.push(Row::Text(format!("{m} m, the way is free"))),
        _ => {}
    }
    if let Some(note) = &s.note {
        rows.push(Row::Text(note.clone()));
    }
    let own = s.mark.is_some();
    let walkable = s.walk.is_ok() && !matches!(s.sign, Kind_::Member);
    if walkable {
        rows.push(Row::Key("Double-click".into(), "Walk there".into()));
    }
    if s.sign == Kind_::Unseen {
        rows.push(Row::Text("Nobody has gone on from here.".into()));
    }
    let kind = if s.goal && !own {
        format!("Goal, {}", s.sign.name().to_lowercase())
    } else if own {
        format!("Your mark, {}", s.sign.name().to_lowercase())
    } else {
        s.sign.name().to_owned()
    };
    Tip {
        title: s.name.clone(),
        kind,
        rows,
        ..Tip::default()
    }
}

/// Whether the second click on a place does something, and what.
fn activate(m: &mut State, i: usize) -> Vec<Does> {
    let Some(s) = m.spots.get(i) else {
        return vec![];
    };
    if s.sign == Kind_::Member {
        m.go = Some([s.at[0], s.at[1]]);
        return vec![];
    }
    if let Err(why) = s.walk {
        return vec![order(Deed::Say(why))];
    }
    let deed = match (s.action, s.sign) {
        (Some(Action::Site(n)), _) => Deed::Site(n),
        (Some(Action::Target(n)), Kind_::Person | Kind_::Merchant) => Deed::Unit(n),
        _ => Deed::Walk(s.stand),
    };
    vec![order(deed)]
}

fn click(g: &Gate, m: &mut State, t: &Touch, n: u8) -> Vec<Does> {
    if let Some(i) = m.of(t.id) {
        let at = m.spots[i].at;
        if m.setting {
            m.setting = false;
            return vec![order(Deed::Mark(at))];
        }
        let chosen = Some(Which::Spot(key(&m.spots[i])));
        // Two clicks on two places are no double click.
        let again = n == 2 && m.chosen == chosen;
        m.chosen = chosen;
        // The list moves the look, a sign on the plan is in view already.
        if matches!(t.id, Id::Row(..)) {
            m.go = Some([at[0], at[1]]);
        }
        return if again { activate(m, i) } else { vec![] };
    }
    let Id::Button(Button::Other(b)) = t.id else {
        return vec![];
    };
    let frame = g.map_frame([m.plan[2], m.plan[3]]);
    match b {
        NEARER | FARTHER => {
            if let Some(view) = m.view {
                let middle = [m.plan[2] / 2., m.plan[3] / 2.];
                let steps = if b == NEARER { 1. } else { -1. };
                m.view = Some(view.zoom(&frame, middle, steps));
                m.glide = None;
            }
        }
        CENTRE => m.go = g.units.first().map(|u| [u.at[0], u.at[1]]),
        NAMES => m.no_names = !m.no_names,
        SIGNS => m.no_signs = !m.no_signs,
        MARKING => m.setting = !m.setting,
        RESULTS => return vec![order(Deed::Route)],
        GOAL => {
            let at = m.goal.as_ref().and_then(|g| g.at);
            if let Some(at) = at {
                m.chosen = Some(Which::Ground(at));
                m.go = Some([at[0], at[1]]);
            }
            if n == 2 {
                return vec![order(Deed::Route)];
            }
        }
        SURFACE => {
            let ground = m.ground(g, t.at);
            if std::mem::take(&mut m.setting) {
                let deed = ground.map_or(Deed::Say(UNSEEN), Deed::Mark);
                return vec![order(deed)];
            }
            if n == 2 {
                let deed = ground.map_or(Deed::Say(UNSEEN), Deed::Walk);
                return vec![order(deed)];
            }
            m.chosen = ground.map(Which::Ground);
        }
        _ => {}
    }
    vec![]
}

/// The list of everything one can do with a place.
fn place_menu(m: &State, i: usize) -> (String, Vec<Line>) {
    let s = &m.spots[i];
    let mut rows = vec![];
    let walk = match (s.action, s.sign) {
        (Some(Action::Site(n)), _) => Deed::Site(n),
        (Some(Action::Target(n)), Kind_::Person | Kind_::Merchant) => Deed::Unit(n),
        _ => Deed::Walk(s.stand),
    };
    if s.sign != Kind_::Member {
        let line = Line::new("Walk there", order(walk)).main();
        rows.push(match s.walk {
            Err(why) => line.off(why),
            Ok(()) => line,
        });
    }
    if let Some(Action::Target(n)) = s.action {
        let does = Does::Act(Action::Open(Panel::Examine(n)));
        rows.push(Line::new("Examine", does));
    }
    if let Some(n) = s.mark {
        rows.push(Line::new("Rename", order(Deed::Rename(n))).gap());
        for kind in MarkKind::ALL {
            let line = Line::new(kind.name(), order(Deed::Kind(n, kind)));
            let on = s.sign == Kind_::Mark(kind);
            rows.push(line.note(if on { "Chosen" } else { "" }));
        }
        rows.push(Line::new("Remove", order(Deed::Remove(n))).gap());
    } else {
        rows.push(Line::new("Set a mark here", order(Deed::Mark(s.at))));
    }
    rows.push(Line::new("Ping here", order(Deed::Ping(s.at))).key("Alt + right-click"));
    (s.name.clone(), rows)
}

fn head_right(g: &Gate) -> String {
    let c = &g.campaign;
    let done = c.level().defeated.len();
    let all = if c.city() {
        c.population()
    } else {
        let floor = usize::from(c.floor).saturating_sub(1);
        crate::gate::campaign::ROSTER
            .get(floor)
            .copied()
            .unwrap_or(0)
    };
    if all == 0 {
        String::new()
    } else {
        format!(
            "{done} of {all} {} defeated",
            if all == 1 { "foe" } else { "foes" }
        )
    }
}

pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    let bind = g.keys.name(Bind::Map);
    let foot: [(&str, &str); 4] = [
        ("Double-click", "Walk there"),
        ("Right-click", "Menu"),
        ("Wheel", "Closer and farther"),
        (&bind, "Close"),
    ];
    let title = g.campaign.title();
    let right = head_right(g);
    // A low window gives the hints' row to the plan; the count moves up.
    let low = p.ui.windows.place(WIN)[3] < 400.;
    let (keys, right, note) = if low {
        (&[][..], "", right.as_str())
    } else {
        // Nobody walks over the map in a fight.
        (
            &foot[usize::from(g.phase != Phase::Explore)..],
            right.as_str(),
            "",
        )
    };
    let head = Head {
        title,
        sub: note,
        foot: Foot { keys, right },
        ..Head::default()
    };
    p.window(WIN, &head, |p, [x, y, w, h]| {
        let list = (w * 0.4).clamp(240., 380.);
        let gap = 24_f32.min(w * 0.02);
        plan::show(g, p, [x, y, w - list - gap, h]);
        side::show(g, p, [x + w - list, y, list, h]);
    });
}
