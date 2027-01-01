//! The places the group knows on this level: what was seen, what is there and
//! whether somebody can walk to it now.
use super::super::{
    prague::{Room, Visit},
    *,
};
use super::{
    goals,
    notes::MarkKind,
    picture::{self, Picture},
    view::{Flat, Frame},
};
use crate::gate::ui::window::Win;
use std::time::{Duration, Instant};

/// Looks along the ground for one picture of the game.
const LOOKS: usize = 6;
/// The hero has to walk this far before the list of floors is made anew.
const MOVED: f32 = 40.;
/// The map never shows less than this many metres.
const ROOM_FOR: f32 = 24.;
/// One picture of the game gives the map this much time.
const PIECE: Duration = Duration::from_micros(1500);
/// As long as there is no picture of the level at all, nobody waits longer
/// than needed.
const FIRST: Duration = Duration::from_micros(5000);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(in crate::gate) enum Sign {
    Goal,
    Member,
    Foe,
    /// Somebody who does not fight.
    Person,
    Merchant,
    Exit,
    Door,
    Lever,
    Chest,
    /// Something that lies on the ground.
    Thing,
    /// A place of the story.
    Place,
    /// A way that nobody has gone to its end.
    Unseen,
    Mark(MarkKind),
}
impl Sign {
    pub fn name(self) -> &'static str {
        match self {
            Self::Goal => "Goal",
            Self::Member => "Your group",
            Self::Foe => "Foe",
            Self::Person => "Person",
            Self::Merchant => "Merchant",
            Self::Exit => "Way out",
            Self::Door => "Door",
            Self::Lever => "Lever",
            Self::Chest => "Chest",
            Self::Thing => "On the ground",
            Self::Place => "Place",
            Self::Unseen => "Not seen yet",
            Self::Mark(k) => k.name(),
        }
    }
}

/// One line of the list and one sign on the map.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Spot {
    pub sign: Sign,
    pub name: String,
    pub at: Pos,
    /// Where a walk to it ends. A lever may be used from another floor.
    pub stand: Pos,
    /// The goal of the chapter is here.
    pub goal: bool,
    /// What a click does. None when there is nothing to do: for the hero, an
    /// empty chest and own marks. Then a click only walks there.
    pub action: Option<Action>,
    /// Which own mark this is.
    pub mark: Option<usize>,
    /// Why nobody can set out for it now. `map_way` knows the whole way.
    pub walk: Result<(), &'static str>,
    /// Something keeps it shut. A place out of reach is not locked.
    pub locked: bool,
    /// What else is known about it, like a closed gate or an empty chest.
    pub note: Option<String>,
}

/// A closed door, drawn as a line across its opening.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Shut {
    pub from: Pos,
    pub to: Pos,
    /// It opens by itself when somebody walks up to it.
    pub easy: bool,
}
impl Shut {
    pub fn name(&self) -> &'static str {
        if self.easy {
            "Closed door"
        } else {
            "Locked door"
        }
    }
}

/// The goal of the chapter, for the first line of the list.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Aim {
    pub name: &'static str,
    /// None while nobody has seen the place.
    pub at: Option<Pos>,
}

/// What the map keeps while the group is on one level. Nothing of it is saved.
#[derive(Default)]
pub(in crate::gate) struct Known {
    pub picture: Picture,
    level: Option<String>,
    /// Near floors nobody has seen yet, the next one to look at last.
    ahead: Vec<usize>,
    /// How often each floor was looked for in vain behind these doors.
    tries: Vec<u8>,
    from: Option<Pos>,
    /// Closed doors and how far the eyes reach, when the list was made.
    view: (u64, u32),
    pub(super) ways: Option<(Ground, nav::Tree)>,
    pub(super) unseen: Option<super::unseen::Found>,
    /// How many floors were seen when this was measured, and their corners.
    extent: Option<(usize, Flat, Flat)>,
}
/// What the ways through the level depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ground {
    cell: usize,
    doors: u64,
    wet: u64,
}

pub(super) fn metres(v: f32) -> u32 {
    (v / METRE).round() as u32
}
fn merchant(room: Room, v: Visit) -> bool {
    use Visit::*;
    matches!(
        (room, v),
        (_, Smith | Unorna)
            | (Room::Place(47), Event(37))
            | (Room::Place(79), Event(65))
            | (Room::Place(90), Event(53))
            | (Room::Place(91), Event(45))
            | (Room::Place(109), Event(55))
            | (Room::Place(111), Event(33))
    )
}
/// People of the story who stand at their place and never fight there.
const PERSONS: [&str; 33] = [
    "Alexandra",
    "Ardan",
    "Bartender",
    "Confront Allatius",
    "Count Orsi",
    "Dev Null",
    "Ecaterina",
    "Emelia",
    "Erik",
    "Factory guards",
    "Fred Varney",
    "George",
    "George Thorne",
    "Hank",
    "Ilig",
    "Interpol",
    "Josef",
    "Kazi",
    "Kazi and her sisters",
    "Libussa",
    "Lily",
    "Lucretia",
    "Luther Black",
    "Mendel",
    "Mercurio",
    "Mugger",
    "Pink",
    "Prince Brandl",
    "Rebels",
    "Samuel",
    "Serena, the fallen",
    "Triplets",
    "Woman",
];
const BOXES: [&str; 8] = [
    "Blood reserve",
    "Chest",
    "Flesh coffer",
    "Footlocker",
    "Medical case",
    "Suitcase",
    "Supplies",
    "Supply crate",
];
const THINGS: [&str; 24] = [
    "Ainkurn",
    "Blood palette",
    "Bone key",
    "Cash",
    "Hands of Destruction",
    "Ledger",
    "Lure of Flames",
    "Magazine",
    "Maqqabah",
    "Mortis",
    "Pistol",
    "Plasma",
    "Potence",
    "Relic",
    "Reliquary",
    "Skull of Lamia",
    "Submachine gun",
    "Vitae",
    "Lucretia’s heart",
    "Worker's pistol",
    "Erik’s things",
    "Ruby, for the diamond",
    "Sapphire, for the square",
    "Emerald, for the triangle",
];
/// The story calls people, chests and levers all the same, so the name tells
/// them apart.
fn by_name(name: &str) -> Sign {
    let low = name.to_ascii_lowercase();
    let last = low.rsplit(' ').next().unwrap_or_default();
    if PERSONS.contains(&name) {
        Sign::Person
    } else if BOXES.contains(&name) {
        Sign::Chest
    } else if THINGS.contains(&name)
        || matches!(last, "clip" | "rounds" | "journal" | "notes" | "log")
        || low.starts_with("printout")
    {
        Sign::Thing
    } else if matches!(last, "lever" | "switch" | "breaker" | "brake") {
        Sign::Lever
    } else if matches!(last, "gate" | "door" | "doors" | "shutter") {
        Sign::Door
    } else if matches!(last, "passage" | "portal") {
        Sign::Exit
    } else {
        Sign::Place
    }
}
fn sign(room: Room, s: &Site) -> Sign {
    use Visit::*;
    match s.kind {
        SiteKind::Prague(Door(_)) | SiteKind::Gate { .. } => Sign::Exit,
        SiteKind::Prague(v) if merchant(room, v) => Sign::Merchant,
        _ if s.container || s.name == "Chest" => Sign::Chest,
        SiteKind::Prague(
            Sire | Mentor | Scholar | Vessel | Hunt(_) | Anezka | Knights | Stranger | Keeper
            | Guards | Archbishop,
        ) => Sign::Person,
        SiteKind::Prague(Passage(_)) => Sign::Exit,
        SiteKind::Prague(Event(_)) => by_name(s.name),
        SiteKind::Prague(_) => Sign::Place,
        SiteKind::Mechanism if s.name.to_ascii_lowercase().contains("door") => Sign::Door,
        SiteKind::Mechanism | SiteKind::Lever => Sign::Lever,
        SiteKind::Loot | SiteKind::Dropped => Sign::Thing,
    }
}

impl Gate {
    /// The name under which this level is remembered.
    pub(in crate::gate) fn level_name(&self) -> String {
        let name = self.campaign.scene().0.to_ascii_lowercase();
        name.trim_end_matches(".nil").to_owned()
    }
    /// The hero looks round: the floor under the feet at once, and a few more
    /// floors with every picture. Doors and walls are in the way as for eyes.
    pub(in crate::gate) fn learn_floor(&mut self, h: &Handle) {
        let mut known = std::mem::take(&mut self.known);
        self.look_with(&mut known, |g, a, b| g.map.sight(h, a, b));
        self.known = known;
    }
    fn look_with(&mut self, known: &mut Known, sight: impl Fn(&Self, Pos, Pos) -> bool) {
        if self.units.is_empty() || self.map.faces.is_empty() {
            return;
        }
        let at = self.hero().at;
        let level = known.level.get_or_insert_with(|| self.level_name());
        let far = self.sight_radius();
        let view = (self.closed_doors(), far as u32);
        if known.view != view || known.from.is_none_or(|p| distance(p, at) > MOVED) {
            if known.view != view || known.tries.len() != self.map.faces.len() {
                known.tries = vec![0; self.map.faces.len()];
            }
            known.from = Some(at);
            known.view = view;
            let here = self.map.locate(at).0;
            self.campaign.notes.see(level, here);
            let seen = self.campaign.notes.seen(level);
            known.ahead = (0..self.map.faces.len())
                .filter(|&i| {
                    let f = &self.map.faces[i];
                    !f.corners.is_empty()
                        && !seen.is_some_and(|s| s.has(i))
                        && f.beside(at) < far
                        && distance(f.project(at), at) < far
                })
                .collect();
            // Somebody who runs gets a new list before the old one is done.
            // So the floors that never had a look come first, near ones first.
            let near = |i: usize| self.map.faces[i].beside(at) as i32;
            let tries = &known.tries;
            known
                .ahead
                .sort_by_cached_key(|&i| std::cmp::Reverse((tries[i], near(i))));
        }
        for _ in 0..LOOKS {
            let Some(i) = known.ahead.pop() else { return };
            let f = &self.map.faces[i];
            let near = f.project(at);
            // Not the very rim, which often belongs to a wall.
            let aim = nav::mix(near, f.centre, 0.3);
            if sight(self, at, aim) || sight(self, at, f.centre) {
                self.campaign.notes.see(level, i);
            } else {
                known.tries[i] = known.tries[i].saturating_add(1);
            }
        }
    }
    fn closed_doors(&self) -> u64 {
        picture::finger(self.map.doors.iter().map(|d| d.handle))
    }
    pub(in crate::gate) fn has_seen(&self, cell: usize) -> bool {
        self.campaign
            .notes
            .seen(&self.level_name())
            .is_some_and(|s| s.has(cell))
    }
    /// Every floor of this level that somebody has seen.
    pub(in crate::gate) fn floors_seen(&self) -> super::notes::Seen {
        let seen = self.campaign.notes.seen(&self.level_name());
        seen.cloned().unwrap_or_default()
    }
    fn seen_at(&self, at: Pos) -> bool {
        self.has_seen(self.map.locate(at).0)
    }
    /// Part of the level that the map shows, for a window of this size: what
    /// somebody has seen. How far the level goes on stays a secret.
    pub(in crate::gate) fn map_frame(&self, size: Flat) -> Frame {
        let (_, lo, hi) = self.known.extent.unwrap_or_else(|| {
            let (lo, hi) = picture::floor(&self.map);
            (0, lo, hi)
        });
        Frame::new(lo, hi, size)
    }
    /// The whole level, as the picture of it is drawn.
    pub(in crate::gate) fn map_whole(&self, size: Flat) -> Frame {
        let (lo, hi) = picture::floor(&self.map);
        Frame::new(lo, hi, size)
    }
    /// Measures what somebody has seen, when that is more than before. The
    /// hero is always in it.
    pub(in crate::gate) fn map_measure(&mut self) {
        let seen = self.campaign.notes.seen(&self.level_name());
        let count = seen.map_or(0, |s| s.count());
        if self.known.extent.is_some_and(|e| e.0 == count) {
            return;
        }
        let Some(at) = self.units.first().map(|u| u.at) else {
            return;
        };
        let (mut lo, mut hi) = ([at[0], at[1]], [at[0], at[1]]);
        let faces = self.map.faces.iter().enumerate();
        for (_, f) in faces.filter(|(i, _)| seen.is_some_and(|s| s.has(*i))) {
            for c in &f.corners {
                for k in 0..2 {
                    lo[k] = lo[k].min(c[k]);
                    hi[k] = hi[k].max(c[k]);
                }
            }
        }
        for k in 0..2 {
            let more = (ROOM_FOR * METRE - (hi[k] - lo[k])).max(0.) / 2.;
            lo[k] -= more;
            hi[k] += more;
        }
        self.known.extent = Some((count, lo, hi));
    }
    /// Work on the picture of the level for a short time. Call it once for
    /// every picture of the game while the map is open, then draw
    /// `known.picture.sheet()`. True when a new sheet is ready.
    pub(in crate::gate) fn map_picture(&mut self, size: [u32; 2]) -> bool {
        let start = Instant::now();
        let seen = self.campaign.notes.seen(&self.level_name());
        let height = self.units.first().map_or(0., |u| u.at[2]);
        let long = match self.known.picture.sheet() {
            None if self.ui.windows.open(Win::Map) => FIRST,
            _ => PIECE,
        };
        self.known
            .picture
            .step(&self.map, seen, height, size, || start.elapsed() < long)
    }

    pub(in crate::gate) fn goal_at(&self) -> Option<Aim> {
        let (action, at, name) = self.objective_target()?;
        // Somebody who walks about is not where the floor was seen.
        let seen = match action {
            Action::Target(i) => self.in_sight(i),
            _ => self.seen_at(at),
        };
        Some(Aim {
            name,
            at: seen.then_some(at),
        })
    }
    fn in_sight(&self, i: usize) -> bool {
        i < self.team() || self.hud.views.visible.get(i) == Some(&true)
    }
    /// Where a page of the journal points to, when it is on this level and
    /// somebody has seen it.
    pub(in crate::gate) fn page_place(&self, place: goals::Place) -> Option<Pos> {
        match place {
            goals::Place::Objective => self.goal_at()?.at,
            goals::Place::Room(room) => self
                .sites
                .iter()
                .find(|s| s.kind == SiteKind::Prague(Visit::Door(room)))
                .filter(|s| self.has_seen(s.cell))
                .map(|s| s.at),
        }
    }

    /// The ways from the hero, made anew only when he stands on another floor
    /// or when a door or the water changed.
    pub(super) fn ways(&mut self) -> &nav::Tree {
        let at = self.hero().at;
        let ground = Ground {
            cell: self.map.locate(at).0,
            doors: self.closed_doors(),
            wet: picture::finger((0..self.map.faces.len()).filter(|&i| self.map.flood(i))),
        };
        if self.known.ways.as_ref().is_none_or(|w| w.0 != ground) {
            self.known.ways = None;
        }
        &self
            .known
            .ways
            .get_or_insert_with(|| (ground, self.map.tree(at)))
            .1
    }
    /// Why nobody can set out now, wherever to.
    fn rooted(&self) -> Option<&'static str> {
        if self.phase != Phase::Explore {
            Some("Not during a fight.")
        } else if self.cinematic() {
            Some("Not during a talk.")
        } else if !self.movable() {
            Some("You cannot walk now.")
        } else {
            None
        }
    }
    pub(super) fn can_walk(&self, cell: usize) -> Result<(), &'static str> {
        if let Some(why) = self.rooted() {
            return Err(why);
        }
        let ways = self.known.ways.as_ref().map(|w| &w.1);
        if self.map.flood(cell) {
            Err("It is under water.")
        } else if ways.is_none_or(|t| t.cost.get(cell).is_none_or(|&c| c == u32::MAX)) {
            Err("There is no open way.")
        } else {
            Ok(())
        }
    }
    /// The way to a place and its length in metres, or why there is none. It
    /// may cross ground that nobody has seen: draw it only on the sheet.
    pub(in crate::gate) fn map_way(&mut self, to: Pos) -> Result<(Vec<Pos>, u32), &'static str> {
        self.ways();
        let cell = self.map.locate(to).0;
        if !self.has_seen(cell) {
            return Err("Nobody has seen this place yet.");
        }
        self.can_walk(cell)?;
        let at = self.hero().at;
        let (_, ways) = self.known.ways.as_ref().ok_or("There is no open way.")?;
        let way = self
            .map
            .route(ways, at, to)
            .ok_or("There is no open way.")?;
        let long = metres(nav::length(at, &way));
        Ok((way, long))
    }
    /// The way to a place for showing it, also when nobody may set out now.
    pub(in crate::gate) fn map_path(&mut self, to: Pos) -> Option<(Vec<Pos>, u32)> {
        self.ways();
        let cell = self.map.locate(to).0;
        if !self.has_seen(cell) || self.map.flood(cell) {
            return None;
        }
        let at = self.hero().at;
        let (_, ways) = self.known.ways.as_ref()?;
        ways.cost.get(cell).filter(|&&c| c != u32::MAX)?;
        let way = self.map.route(ways, at, to)?;
        let long = metres(nav::length(at, &way));
        Some((way, long))
    }
    /// The ground at a point of the map: a floor that was seen and lies no
    /// further beside the point than `reach` world units. Of several floors
    /// above each other it is the one nearest to the hero's own height. The
    /// old map takes a click up to 5 pixels beside the floor.
    pub(in crate::gate) fn map_ground(&self, place: Flat, reach: f32) -> Option<Pos> {
        let seen = self.campaign.notes.seen(&self.level_name())?;
        let height = self.units.first()?.at[2];
        let reach = reach.max(1.);
        let beside = |p: &Pos| (p[0] - place[0]).hypot(p[1] - place[1]);
        let far = |p: &Pos| {
            let d = beside(p);
            let off = if d < 1. { 0. } else { 5. * d / reach };
            off + 0.001 * (p[2] - height).abs()
        };
        self.map
            .faces
            .iter()
            .enumerate()
            .filter(|(i, f)| !f.corners.is_empty() && seen.has(*i))
            .filter_map(|(_, f)| {
                let from = [place[0], place[1], f.centre[2]];
                let p = (f.beside(from) <= reach).then(|| f.project(from))?;
                (beside(&p) <= reach).then_some(p)
            })
            .min_by(|a, b| far(a).total_cmp(&far(b)))
    }
    /// An own mark on ground that somebody has seen. Take the place from
    /// `map_ground` when the player points at it, or from the hero himself.
    pub(in crate::gate) fn mark_place(
        &mut self,
        place: Pos,
        name: &str,
        kind: MarkKind,
    ) -> Result<usize, &'static str> {
        let (cell, at) = self.map.locate(place);
        if !self.has_seen(cell) {
            return Err("Nobody has seen this place yet.");
        }
        let level = self.level_name();
        self.campaign.notes.mark(&level, name, at, kind)
    }
    pub(in crate::gate) fn change_mark(&mut self, i: usize, name: &str, kind: MarkKind) -> bool {
        let level = self.level_name();
        self.campaign.notes.change_mark(&level, i, name, kind)
    }
    pub(in crate::gate) fn unmark(&mut self, i: usize) -> bool {
        let level = self.level_name();
        self.campaign.notes.unmark(&level, i).is_some()
    }

    /// Everything the group knows about this level: the goal first, then the
    /// group, people and places, own marks last. Nothing unseen is in it, and
    /// a closed chest does not say what it holds.
    pub(in crate::gate) fn map_places(&mut self) -> Vec<Spot> {
        self.ways();
        let goal = self.objective_target().map(|(a, ..)| a);
        let mut list: Vec<_> = (0..self.units.len())
            .filter_map(|i| self.somebody(i, goal))
            .chain((0..self.sites.len()).filter_map(|i| self.something(i, goal)))
            .chain(self.own_marks())
            .collect();
        list.sort_by_key(|s| (!s.goal, s.sign));
        list
    }
    /// The closed doors on the hero's own height that somebody has stood
    /// before or looked at. An open one is gone from the map.
    pub(in crate::gate) fn map_doors(&self) -> Vec<Shut> {
        let Some(at) = self.units.first().map(|u| u.at[2] + 36.) else {
            return vec![];
        };
        let doors = self.map.doors.iter();
        doors
            .filter(|d| at >= d.lo[2] - 84. && at <= d.hi[2] + 84.)
            .filter_map(|d| {
                let long = usize::from(d.hi[1] - d.lo[1] > d.hi[0] - d.lo[0]);
                let mut middle = nav::mix(d.lo, d.hi, 0.5);
                middle[2] = d.lo[2];
                let (mut from, mut to) = (middle, middle);
                (from[long], to[long]) = (d.lo[long], d.hi[long]);
                let known = [-60., 60.].into_iter().any(|step| {
                    let mut side = middle;
                    side[1 - long] += step;
                    self.seen_at(side)
                });
                known.then_some(Shut {
                    from,
                    to,
                    easy: d.access == doors::Access::Approach,
                })
            })
            .collect()
    }
    fn somebody(&self, i: usize, goal: Option<Action>) -> Option<Spot> {
        let u = &self.units[i];
        let ours = i < self.team();
        if !u.alive() || u.dormant() || !self.in_sight(i) {
            return None;
        }
        let action = Action::Target(i);
        Some(Spot {
            sign: match (ours, u.kind.neutral()) {
                (true, _) => Sign::Member,
                (_, true) => Sign::Person,
                _ => Sign::Foe,
            },
            name: u.name().to_owned(),
            at: u.at,
            stand: u.at,
            goal: goal == Some(action),
            action: (i != HERO).then_some(action),
            mark: None,
            walk: self.can_walk(self.map.locate(u.at).0),
            locked: false,
            note: None,
        })
    }
    fn something(&self, i: usize, goal: Option<Action>) -> Option<Spot> {
        let s = &self.sites[i];
        let searched = self
            .map
            .pickups
            .get(&s.key)
            .is_some_and(|p| self.campaign.searched.contains_key(&p.id));
        // Something used up is gone, but an empty chest still stands there. A
        // thing that the story still hides is "used" too and stays a secret.
        let empty = s.container && searched && (s.used || s.loot.is_empty());
        if !self.has_seen(s.cell) || s.used && !empty {
            return None;
        }
        let action = Action::Site(i);
        let linked = self.map.control_links.get(&i);
        // The same questions in the same order as in `use_site`.
        let walk = if s.used || self.map.flood(s.cell) {
            self.can_walk(s.cell)
        } else if linked.is_some() || !self.available(s) {
            Err(self.rooted().unwrap_or("It is still closed."))
        } else {
            let cell = s.stand.map_or(s.cell, |p| self.map.locate(p).0);
            self.can_walk(cell)
        };
        let shut = linked.is_some()
            || self.barrier(i).is_some()
            || !self.available(s) && !self.map.flood(s.cell);
        let locked = shut && !s.used && !(s.container && searched);
        let note = if empty {
            Some("It is empty.".into())
        } else if s.container && searched {
            Some("Something is left inside.".into())
        } else if let Some(&via) = linked {
            Some(
                match self.sites.get(via).filter(|s| self.has_seen(s.cell)) {
                    Some(s) => format!("Closed. Use this first: {}.", s.name),
                    None => "Closed. Something else opens it.".into(),
                },
            )
        } else if let Some(why) = self.barrier(i) {
            Some(crate::gate::ui::view::line::plain(why))
        } else if !self.available(s) && !self.map.flood(s.cell) {
            Some("It is still closed.".into())
        } else if s.kind == SiteKind::Loot && !s.container && s.loot.is_empty() {
            Some("Something to read.".into())
        } else {
            None
        };
        Some(Spot {
            sign: sign(self.campaign.journey.room, s),
            name: s.name.to_owned(),
            at: s.at,
            stand: s.stand.unwrap_or(s.at),
            goal: goal == Some(action),
            action: (!s.used).then_some(action),
            mark: None,
            walk,
            locked,
            note,
        })
    }
    fn own_marks(&self) -> impl Iterator<Item = Spot> + '_ {
        let marks = self.campaign.notes.marks(&self.level_name()).iter();
        marks.enumerate().map(|(i, m)| Spot {
            sign: Sign::Mark(m.kind),
            name: m.name.clone(),
            at: m.at,
            stand: m.at,
            goal: false,
            action: None,
            mark: Some(i),
            walk: self.can_walk(self.map.locate(m.at).0),
            locked: false,
            note: None,
        })
    }
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
