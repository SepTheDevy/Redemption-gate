//! Finds the place on the screen that a name in a script means.
use super::super::*;
use super::parse::{number, person, split};
use crate::{gate::ui::Spot, menus::rollover::ground_under_cursor};
use render::world3d::projection::View;

type Point = (i32, i32);

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Target {
    /// Logical pixels, the same as the hit boxes.
    At(i32, i32),
    /// The debug text of an action without its spaces, and which copy of it.
    Region(String, Option<usize>),
    /// A place of the new interface by its name in `spot::Id`.
    Spot(String),
    Foe(usize),
    NearestFoe,
    Hero(Option<Person>),
    /// The nearest door, chest, body or pile with this in its name or kind.
    Thing(String),
    /// Metres from the leader along the two level axes.
    Ground(f32, f32),
    /// Some free spot this many metres away.
    Free(f32),
    /// A point of the level in its own units, as the logs write them.
    Map([f32; 3]),
}
impl Target {
    pub fn read(s: &str) -> Result<Self, String> {
        let s = s.trim();
        let pair = |s: &str| {
            s.split_once(',')
                .map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
                .ok_or("write two numbers as 640,360")
        };
        Ok(match split(s) {
            ("", _) => return Err("a target is missing".into()),
            ("at", r) => {
                let (x, y) = pair(r)?;
                Self::At(number(&x, "a column")?, number(&y, "a row")?)
            }
            ("spot", r) if !r.is_empty() => Self::Spot(squeezed(r)),
            ("foe", "near") => Self::NearestFoe,
            ("foe", r) => match number(r, "the number of a foe")? {
                0 => return Err("foes are counted from 1".into()),
                n => Self::Foe(n),
            },
            ("hero", "") => Self::Hero(None),
            ("hero", r) => Self::Hero(Some(person(r)?)),
            ("thing", r) => Self::Thing(squeezed(r)),
            ("map", r) => {
                let all: Result<Vec<f32>, _> =
                    r.split(',').map(|n| number(n.trim(), "a place")).collect();
                let three = all?.try_into();
                Self::Map(three.map_err(|_| "write three numbers as map -1890,695,-348")?)
            }
            ("ground", r) => match split(r) {
                ("free", m) => Self::Free(number(m, "metres")?),
                _ => {
                    let (x, y) = pair(r)?;
                    Self::Ground(number(&x, "metres")?, number(&y, "metres")?)
                }
            },
            _ => {
                let (name, copy) = match s.rsplit_once('#') {
                    Some((a, n)) => match number(n, "the number of a copy")? {
                        0 => return Err("copies are counted from 1".into()),
                        n => (a, Some(n)),
                    },
                    None => (s, None),
                };
                let head = name.split(['(', '*']).next().unwrap_or_default();
                if head.is_empty() || !head.chars().all(|c| c.is_ascii_alphanumeric()) {
                    return Err(format!("\"{name}\" names no action"));
                }
                Self::Region(squeezed(name), copy)
            }
        })
    }
    /// The logical pixel to point at in the picture that was painted last.
    pub fn find(&self, g: &Gate, h: Option<&Handle>) -> Result<Point, String> {
        match self {
            &Self::At(x, y) => {
                let (w, h) = g.layout().size;
                if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                    return Err(format!("{x},{y} lies outside {w}x{h}"));
                }
                Ok((x, y))
            }
            Self::Region(name, copy) => region(g, name, *copy),
            Self::Spot(name) => place(g, name),
            Self::Foe(_) | Self::NearestFoe => unit(g, self.unit(g)?),
            Self::Hero(_) => unit(g, self.unit(g)?),
            &Self::Ground(x, y) => ground(g, h, x, y),
            Self::Thing(_) | Self::Map(_) => {
                let mut at = self.place(g)?.0;
                at[2] += METRE * 0.3;
                let p = g.hud.views.screen(at);
                p.ok_or_else(|| "this thing is behind the camera".into())
            }
            &Self::Free(m) => free(g, h, m),
        }
    }
    /// Where somebody or something stands, and the name.
    pub fn place(&self, g: &Gate) -> Result<(Pos, String), String> {
        if let &Self::Map(at) = self {
            return Ok((at, "this point".into()));
        }
        let Self::Thing(name) = self else {
            let u = &g.units[self.unit(g)?];
            return Ok((u.at, u.name().into()));
        };
        let from = g.hero().at;
        g.sites
            .iter()
            .filter(|s| squeezed(&format!("{} {:?}", s.name, s.kind)).contains(name))
            .min_by(|a, b| distance(from, a.at).total_cmp(&distance(from, b.at)))
            .map(|s| (s.at, s.name.into()))
            .ok_or_else(|| {
                let all: Vec<_> = g.sites.iter().map(|s| s.name.to_string()).collect();
                format!("no thing \"{name}\", only {}", all.join(", "))
            })
    }
    /// The unit this target means, for commands about somebody in the world.
    pub fn unit(&self, g: &Gate) -> Result<usize, String> {
        match self {
            Self::Hero(None) => Ok(HERO),
            Self::Hero(Some(p)) => g
                .units
                .iter()
                .position(|u| u.person == Some(*p))
                .ok_or_else(|| format!("{} is not here", p.name())),
            Self::Foe(n) => {
                let i = g.team() + n - 1;
                match g.units.get(i) {
                    Some(u) if u.alive() => Ok(i),
                    Some(_) => Err(format!("foe {n} is already down")),
                    None => Err(format!("there are only {} foes", foes(g).count())),
                }
            }
            Self::NearestFoe => foes(g)
                .filter(|&i| g.units[i].alive())
                .min_by(|&a, &b| g.range(a).total_cmp(&g.range(b)))
                .ok_or_else(|| "no foe is left".into()),
            _ => Err("name a foe or a hero".into()),
        }
    }
}
fn foes(g: &Gate) -> impl Iterator<Item = usize> + '_ {
    g.team()..g.units.len()
}
pub(super) fn squeezed(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
}
/// Compares an action with a squeezed name. A star at the end stands for any rest.
pub(super) fn named(a: Action, name: &str) -> bool {
    same(&a, name)
}
fn same(a: &impl std::fmt::Debug, name: &str) -> bool {
    let text = squeezed(&format!("{a:?}"));
    name.strip_suffix('*')
        .map_or(text == name, |start| text.starts_with(start))
}
/// Everything that can be clicked, in units and in the order it was painted.
/// On the new screen a place is named by the command a click there gives.
pub(in crate::gate::launch) fn zones(g: &Gate) -> Vec<([i32; 4], Action)> {
    if !g.new_screen() {
        return g.hud.regions().collect();
    }
    let units = |(r, a)| (g.hud.units(r), a);
    g.clickable().into_iter().map(units).collect()
}
pub(in crate::gate::launch) fn hit(g: &Gate, at: Point) -> Option<Action> {
    if g.new_screen() && !g.hud.over_card(at) {
        return g.click_gives(g.hud.pixel(at));
    }
    g.hud.hit(at)
}
/// A point where a press really reaches this copy, or nothing if it is covered.
pub(in crate::gate::launch) fn reach(
    g: &Gate,
    r: [i32; 4],
    a: Action,
    (sw, sh): Point,
) -> Option<Point> {
    let [x, y, w, h] = r;
    // The middle first, then a grid for boxes with something lying on them.
    [4, 2, 6, 1, 7, 3, 5]
        .into_iter()
        .flat_map(|j| [4, 2, 6, 1, 7, 3, 5].map(|i| (x + w * i / 8, y + h * j / 8)))
        .find(|&p| {
            p.0 >= 0 && p.1 >= 0 && p.0 < sw && p.1 < sh && hit(g, p).is_some_and(|b| b == a)
        })
}
fn screen(g: &Gate) -> Point {
    let (w, h) = g.layout().size;
    (w as i32, h as i32)
}
pub(super) fn region(g: &Gate, name: &str, copy: Option<usize>) -> Result<Point, String> {
    let mut all = zones(g);
    all.retain(|(_, a)| named(*a, name));
    if all.is_empty() {
        return Err(format!("no region \"{name}\" on the {:?} panel", g.panel));
    }
    let mut open = all.iter().filter_map(|(r, a)| reach(g, *r, *a, screen(g)));
    match copy {
        // The copies are counted in the order they were painted.
        Some(n) => {
            let (r, a) = all
                .get(n - 1)
                .ok_or_else(|| format!("only {} regions \"{name}\"", all.len()))?;
            reach(g, *r, *a, screen(g)).ok_or_else(|| format!("\"{name}\" #{n} is covered"))
        }
        // Later boxes lie on top, so the last visible one is the likeliest.
        None => open
            .next_back()
            .ok_or_else(|| format!("\"{name}\" is covered or off the screen")),
    }
}
/// Where a press reaches a cell, a row or a button of the new windows.
pub(in crate::gate::launch) fn place(g: &Gate, name: &str) -> Result<Point, String> {
    let name = squeezed(name);
    let own = |s: &&Spot| same(&s.id, &name);
    let mut all = g.ui.spots.iter().filter(own).peekable();
    if all.peek().is_none() {
        return Err(format!("no spot \"{name}\" in the picture"));
    }
    let open = all.filter_map(|s| {
        let [x, y, w, h] = g.hud.units(s.rect);
        [4, 2, 6]
            .into_iter()
            .flat_map(|j| [4, 2, 6].map(|i| (x + w * i / 8, y + h * j / 8)))
            .find(|p| g.ui.hit(g.hud.pixel(*p)).id == s.id)
    });
    open.last()
        .ok_or_else(|| format!("\"{name}\" is covered or off the screen"))
}
pub(in crate::gate::launch) fn unit(g: &Gate, i: usize) -> Result<Point, String> {
    let u = &g.units[i];
    let mut middle = u.at;
    middle[2] += METRE * 0.8;
    let p = g
        .hud
        .views
        .screen(middle)
        .ok_or_else(|| format!("{} is behind the camera", u.name()))?;
    // A companion in the world answers with the change of the leader.
    let hits = |a: Action| {
        a == Action::Target(i)
            || matches!(a, Action::Against(j, _) if j == i)
            || u.person.is_some_and(|p| a == Action::Focus(p))
    };
    if hit(g, p).is_some_and(hits) {
        return Ok(p);
    }
    // Portraits carry the same action. Take the box nearest to the figure.
    let near = zones(g)
        .into_iter()
        .filter(|(_, a)| hits(*a))
        .filter_map(|(r, a)| reach(g, r, a, screen(g)))
        .min_by_key(|q| (q.0 - p.0).pow(2) + (q.1 - p.1).pow(2));
    let (w, h) = screen(g);
    match near {
        Some(q) => Ok(q),
        None if p.0 < 0 || p.1 < 0 || p.0 >= w || p.1 >= h => {
            Err(format!("{} stands outside the picture", u.name()))
        }
        None => match hit(g, p) {
            Some(a) => Err(format!("{} is covered by {a:?}", u.name())),
            None => Ok(p),
        },
    }
}
/// What a click on open ground at this pixel would walk to.
fn walkable(g: &Gate, h: Option<&Handle>, p: Point) -> Result<Pos, String> {
    let (w, sh) = screen(g);
    if p.0 < 0 || p.1 < 0 || p.0 >= w || p.1 >= sh {
        return Err("this ground is outside the picture".into());
    }
    if let Some(a) = hit(g, p) {
        return Err(format!("this ground is covered by {a:?}"));
    }
    let h = h.ok_or("no level is loaded")?;
    let layout = g.layout();
    ground_under_cursor(h, layout.virtual_point(p), layout.size, View::Full)
        .filter(|f| f.walkable)
        .map(|f| f.point.map(|v| v as f32))
        .ok_or_else(|| "nobody can walk there".into())
}
fn spot(g: &Gate, x: f32, y: f32) -> Pos {
    let at = g.hero().at;
    g.map
        .locate([at[0] + x * METRE, at[1] + y * METRE, at[2]])
        .1
}
fn ground(g: &Gate, h: Option<&Handle>, x: f32, y: f32) -> Result<Point, String> {
    let p = g
        .hud
        .views
        .screen(spot(g, x, y))
        .ok_or("this ground is behind the camera")?;
    walkable(g, h, p)?;
    Ok(p)
}
/// Looks around the leader for a spot that a click really reaches on foot.
fn free(g: &Gate, h: Option<&Handle>, m: f32) -> Result<Point, String> {
    let from = g.hero().at;
    let tree = g.map.tree(from);
    for far in [1., 0.8, 1.25, 0.6] {
        for k in 0..16 {
            let turn = k as f32 * std::f32::consts::TAU / 16.;
            let to = spot(g, turn.cos() * m * far, turn.sin() * m * far);
            if distance(from, to) < m * METRE * 0.5 {
                continue;
            }
            if let Some(p) = g.hud.views.screen(to)
                && let Ok(end) = walkable(g, h, p)
                && distance(end, to) < METRE
                && g.map.route(&tree, from, end).is_some()
            {
                return Ok(p);
            }
        }
    }
    Err(format!("no free ground about {m} m away"))
}
