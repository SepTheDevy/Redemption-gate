//! The small map and the buttons on its rim.
use super::super::super::{
    Action, Adjust, Gate, HERO, Kind as Figure, Panel, Phase, Pos, SiteKind, distance, keys::Bind,
    prague::Visit, story::notes::Seen,
};
use super::super::{
    flow::Order,
    gesture::{Kind, Touch},
    menu::{Does, Line},
    screen::place::Part,
    spot::{Button, Id},
    tip::{Row, Tip},
    window::{BAG, SHEET, Win},
};
use super::bits::{self, Knob, line};
use std::rc::Rc;

const FIRST: u16 = 3100;
/// The button that opens the menu of the game.
pub const GAME: Id = Id::Button(Button::Other(FIRST + 10));
/// How far the map reaches from its middle, in steps of the wheel.
const REACH: [f32; 4] = [1160., 685., 458., 322.];
/// Things farther away than this are left out in a town.
const NEAR: f32 = 600.;

/// What this part remembers between two pictures.
#[derive(Default)]
pub struct State {
    /// Floors and walls of the level, made once when it is entered.
    ground: Option<Rc<Ground>>,
}
/// The level from above, north up, in the measure of the world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ground {
    key: (usize, [Pos; 2], bool),
    pub floors: Vec<Floor>,
    pub walls: Vec<Wall>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Floor {
    /// Its number in the level: only what somebody has seen is drawn.
    pub face: usize,
    pub corners: Vec<[f32; 2]>,
    /// Its height in the world.
    pub high: f32,
    pub water: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    pub face: usize,
    pub ends: [[f32; 2]; 2],
    pub high: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sign {
    Member,
    /// In the fight.
    Foe,
    /// Not in the fight yet.
    Idle,
    /// Does not fight.
    Person,
    Way,
    Lever,
    Chest,
    /// Somebody or something of the story.
    Place,
    /// Just clicked.
    Ping,
    Door,
    /// A door that does not open by itself.
    Shut,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub sign: Sign,
    /// From the middle, right and up, 1 at the rim.
    pub at: [f32; 2],
    /// The goal is here.
    pub goal: bool,
    /// The chosen foe.
    pub target: bool,
    /// Cannot be used now.
    pub dim: bool,
    /// A leader of the foes.
    pub large: bool,
    /// Farther away than the map reaches, it sits on the rim.
    pub rim: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The disc itself. A click opens the large map.
    pub map: Knob,
    /// The place.
    pub title: &'static str,
    pub ground: Option<Rc<Ground>>,
    pub seen: Seen,
    pub middle: Pos,
    /// Which way is up, and how far the map reaches.
    pub up: [f32; 2],
    pub reach: f32,
    pub marks: Vec<Mark>,
    /// The way that is walked now.
    pub way: Vec<[f32; 2]>,
    /// Where the leader looks and where the camera looks, right and up.
    pub facing: [f32; 2],
    pub camera: [f32; 2],
    /// The rim, from the character up to the storage.
    pub character: Knob,
    pub bag: Knob,
    pub journal: Knob,
    pub large: Knob,
    pub storage: Knob,
    pub plus: Knob,
    pub minus: Knob,
    /// Lit while the map turns with the camera. Otherwise north stays up.
    pub north: Knob,
    /// Lit while the camera is free.
    pub eye: Knob,
    /// Save, settings and the way out, for a hand without keys.
    pub game: Knob,
    pub menu: Vec<Line>,
}
impl View {
    /// A point of the world on the disc, 1 at the rim.
    pub fn place(&self, p: [f32; 2]) -> [f32; 2] {
        put(self.middle, self.up, self.reach, p)
    }
    /// The buttons on the rim, clockwise from the lower left, with the icon.
    pub fn rim(&self) -> [&Knob; 10] {
        [
            &self.character,
            &self.bag,
            &self.journal,
            &self.large,
            &self.storage,
            &self.north,
            &self.eye,
            &self.plus,
            &self.minus,
            &self.game,
        ]
    }
    pub fn tip(&self, id: Id) -> Option<&Tip> {
        let mut all = self.rim().into_iter().chain([&self.map]);
        all.find(|k| k.id == id).map(|k| &k.tip)
    }
    pub fn menu(&self, id: Id) -> Option<(String, Vec<Line>)> {
        (id == self.map.id).then(|| (self.title.into(), self.menu.clone()))
    }
}
fn turn(up: [f32; 2], [x, y]: [f32; 2]) -> [f32; 2] {
    [x * up[1] - y * up[0], x * up[0] + y * up[1]]
}
fn put(middle: Pos, up: [f32; 2], reach: f32, [x, y]: [f32; 2]) -> [f32; 2] {
    turn(up, [(x - middle[0]) / reach, (y - middle[1]) / reach])
}
fn unit([x, y]: [f32; 2]) -> [f32; 2] {
    let n = x.hypot(y);
    if n < 0.01 { [0., 1.] } else { [x / n, y / n] }
}

/// Makes the ground anew when the level has changed. Costs nothing otherwise.
pub fn refresh(g: &Gate, s: &mut State) {
    let m = &g.map;
    let key = (m.faces.len(), [m.min, m.max], m.flooded);
    if s.ground.as_ref().is_some_and(|k| k.key == key) {
        return;
    }
    let mut new = Ground {
        key,
        ..Ground::default()
    };
    for (i, f) in m.faces.iter().enumerate() {
        if f.corners.is_empty() {
            continue;
        }
        new.floors.push(Floor {
            face: i,
            corners: f.corners.iter().map(|c| [c[0], c[1]]).collect(),
            high: f.centre[2],
            water: m.flood(i),
        });
        f.walls(|[a, b]| {
            new.walls.push(Wall {
                face: i,
                ends: [[a[0], a[1]], [b[0], b[1]]],
                high: a[2].midpoint(b[2]),
            });
        });
    }
    new.floors.sort_by(|a, b| a.high.total_cmp(&b.high));
    s.ground = Some(Rc::new(new));
}

pub fn view(g: &Gate, s: &super::State) -> View {
    let middle = g.hero().at;
    let forward = unit([g.hud.views.forward[0], g.hud.views.forward[1]]);
    let turns = g.settings.map_turns;
    let up = if turns { forward } else { [0., 1.] };
    let zoom = g.settings.zoom.min(3);
    let reach = REACH[zoom];
    let own = g.campaign.party.lead;
    let id = |n| Id::Button(Button::Other(FIRST + n));
    let open = |n, name: &str, win, page, key| {
        Knob::new(id(n), name, Does::Order(Order::Toggle(win, page))).key(g.keys.name(key))
    };
    let character = Knob::new(
        id(1),
        "Character",
        Does::Order(Order::Open(own, Win::Character, SHEET)),
    )
    .key(g.keys.name(Bind::Sheet));
    let level = format!(
        "Level {} of 4. The wheel over the map does the same.",
        zoom + 1
    );
    let near = |n, name: &str, by, off: &str, end: bool| {
        Knob::new(id(n), name, Does::Act(Action::Adjust(Adjust::Zoom(by))))
            .say(level.clone())
            .off(end.then(|| off.into()))
    };
    let title = g.campaign.title();
    let seen = g.floors_seen();
    let marks = marks(g, middle, up, reach, &seen);
    let storage = storage(g, id(5));
    let supplies = supplies(g);
    let mut find = line("Find supplies", Does::Act(Action::Supplies), supplies);
    find.gap = true;
    let mut menu = vec![
        line("Open the map", Does::Act(Action::Open(Panel::Map)), None),
        find,
        line(
            if turns {
                "Keep north up"
            } else {
                "Turn with the camera"
            },
            Does::Act(Action::Adjust(Adjust::MapTurn)),
            None,
        ),
    ];
    menu.extend(bits::ground(g, Part::Map));
    View {
        map: {
            let mut k = open(0, title, Win::Map, 0, Bind::Map);
            // One line says both ways to open it.
            let key = std::mem::take(&mut k.tip.kind);
            k.tip.rows = vec![
                Row::Key(super::goal::click_or(&key), "Open the map".into()),
                Row::Key("Wheel".into(), "Closer or farther".into()),
            ];
            k
        },
        title,
        ground: s.map.ground.clone(),
        seen,
        middle,
        up,
        reach,
        marks,
        way: way(g, middle, up, reach),
        facing: turn(up, unit(g.hero().condition.facing)),
        camera: turn(up, forward),
        character,
        bag: open(2, "Bag", Win::Character, BAG, Bind::Inventory),
        journal: open(3, "Journal", Win::Journal, 0, Bind::Journal),
        large: open(4, "Map", Win::Map, 0, Bind::Map),
        storage,
        north: Knob::new(
            id(6),
            "Turn the map",
            Does::Act(Action::Adjust(Adjust::MapTurn)),
        )
        .on(turns)
        .say(if turns {
            "The map turns with the camera. Click to keep north up."
        } else {
            "North stays up. Click to turn the map with the camera."
        }),
        eye: Knob::new(id(7), "Free camera", Does::Act(Action::Group))
            .key(g.keys.name(Bind::Party))
            .on(g.hud.detached)
            .say(if g.hud.detached {
                "The camera is free. Click to follow the leader."
            } else {
                "The camera follows the leader. Click to look around freely."
            }),
        game: Knob::new(GAME, "Game menu", Does::Act(Action::Open(Panel::Menu)))
            .key("Esc".into())
            .say("Save, load, settings and help."),
        plus: near(8, "Closer", 1, "Closer is not possible.", zoom == 3),
        minus: near(9, "Farther", -1, "Farther is not possible.", zoom == 0),
        menu,
    }
}

fn supplies(g: &Gate) -> Option<String> {
    if g.usable(Action::Supplies) {
        None
    } else if g.phase == Phase::Explore && g.action_free() {
        Some("Nothing is left to find here.".into())
    } else {
        Some(g.reason(Action::Supplies))
    }
}
/// The chest of the crypt comes first, it is the goal of its level. Otherwise
/// the storage of the group.
fn storage(g: &Gate, id: Id) -> Knob {
    if g.phase == Phase::Explore
        && let Some((_, _, name @ "Crypt chest")) = g.objective_target()
    {
        return Knob::new(id, name, Does::Act(Action::Route))
            .key(g.keys.name(Bind::Route))
            .say("The chest holds a blessed sword.")
            .off((!g.usable(Action::Route)).then(|| g.reason(Action::Route)));
    }
    Knob::new(id, "Storage", Does::Act(Action::Open(Panel::Camp)))
        .key(g.keys.name(Bind::Camp))
        .say("Items the group has put away.")
        .off(g.storage_block().map(str::to_owned))
}

fn way(g: &Gate, middle: Pos, up: [f32; 2], reach: f32) -> Vec<[f32; 2]> {
    let Some(w) = g.walk.as_ref().filter(|w| w.who == HERO) else {
        return Vec::new();
    };
    std::iter::once(&middle)
        .chain(&w.route)
        .map(|p| put(middle, up, reach, [p[0], p[1]]))
        .collect()
}

/// The same things the large map knows, without those out of its reach.
fn marks(g: &Gate, middle: Pos, up: [f32; 2], reach: f32, seen: &Seen) -> Vec<Mark> {
    let quest = g.objective_target().filter(|_| g.settings.objective);
    let is = |a: Action| quest.is_some_and(|(q, ..)| q == a);
    let blank = |sign, p: Pos| Mark {
        sign,
        at: put(middle, up, reach, [p[0], p[1]]),
        goal: false,
        target: false,
        dim: false,
        large: false,
        rim: false,
    };
    let inside = |m: &Mark| m.at[0].hypot(m.at[1]) < 0.95;
    let mut out = Vec::new();
    for d in g.map_doors() {
        let at = std::array::from_fn(|n| d.from[n].midpoint(d.to[n]));
        out.push(blank(if d.easy { Sign::Door } else { Sign::Shut }, at));
    }
    for (i, s) in g.sites.iter().enumerate().filter(|(_, s)| !s.used) {
        if g.campaign.city() && s.kind == SiteKind::Loot && distance(middle, s.at) > NEAR {
            continue;
        }
        // What nobody has seen is no secret told by the map, only the goal.
        if !seen.has(s.cell) && !is(Action::Site(i)) {
            continue;
        }
        let sign = match s.kind {
            SiteKind::Loot | SiteKind::Dropped => Sign::Chest,
            SiteKind::Mechanism | SiteKind::Lever => Sign::Lever,
            SiteKind::Prague(Visit::Door(_)) | SiteKind::Gate { .. } => Sign::Way,
            SiteKind::Prague(_) => Sign::Place,
        };
        let m = blank(sign, s.at);
        if inside(&m) {
            out.push(Mark {
                goal: is(Action::Site(i)),
                dim: !g.available(s) || g.barrier(i).is_some(),
                ..m
            });
        }
    }
    let target = g.marked_foe();
    for (i, u) in g.units.iter().enumerate().skip(1) {
        let member = i < g.team();
        let seen = g.hud.views.visible.get(i).copied().unwrap_or(false);
        if !u.alive() || u.dormant() || g.left_outside(i) || !member && (!seen || u.unseen()) {
            continue;
        }
        let sign = match () {
            () if member => Sign::Member,
            () if u.engaged => Sign::Foe,
            () if u.kind.neutral() => Sign::Person,
            () => Sign::Idle,
        };
        out.push(Mark {
            goal: is(Action::Target(i)),
            target: target == Some(i),
            large: matches!(u.kind, Figure::Ahzra | Figure::Captain | Figure::WarGhoul),
            ..blank(sign, u.at)
        });
    }
    if let Some((at, end)) = g.hud.ping
        && g.hud.views.elapsed < end
    {
        out.push(blank(Sign::Ping, at));
    }
    out.retain(inside);
    // A goal that is too far away shows its direction.
    if let Some((_, at, _)) = quest
        && !out.iter().any(|m| m.goal)
    {
        let m = blank(Sign::Place, at);
        let far = !inside(&m);
        let [x, y] = unit(m.at);
        out.push(Mark {
            goal: true,
            rim: far,
            at: if far { [x, y] } else { m.at },
            ..m
        });
    }
    out
}

/// What a hand on this part does.
pub fn touch(v: &View, t: &Touch) -> Option<Does> {
    match t.kind {
        Kind::Click(1) => bits::press(t.id, v.rim().into_iter().chain([&v.map])),
        // Quick clicks on closer and farther all count.
        Kind::Click(_) => bits::press(t.id, [&v.plus, &v.minus]),
        Kind::Wheel(n) if n != 0. => {
            let k = if n > 0. { &v.plus } else { &v.minus };
            k.does.filter(|_| k.off.is_none())
        }
        _ => None,
    }
}
