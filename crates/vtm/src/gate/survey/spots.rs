//! The spots a level is worth a picture from: the arrival, and a few others far apart that show lamps, windows, fires
//! and wide rooms to the camera of play.
use super::lens::{ABOVE, CHEST, Lens, covers, step};
use super::plan::{Kind, Plan, along, dot, metres, sub};
use super::{METRE, Pos, distance, things};
use crate::scene3d::atmosphere;
use render::atmosphere::Plume;
use vtm_game::services::codex::thing_type::ACTOR;

const UP: Pos = [0., 0., 1.];
const EYES: f32 = 96.;
/// How far the leader sees.
const SIGHT: f32 = 14. * METRE;
/// Room the party needs around the leader.
const FREE: f32 = 42.;
/// What stands this near to the lens covers a corner of the picture and shows nothing.
const CLOSE: f32 = 250.;
/// A picture that scores less shows next to nothing.
const POOR: f32 = 0.3;
/// Headings tried on every spot.
const HEADINGS: usize = 16;

pub(super) struct View {
    pub name: String,
    pub at: Pos,
    /// 0 looks along the second axis of the level, 90 against the first.
    pub heading: f32,
    /// The lens itself stands at the spot, and not the leader.
    pub free: bool,
}

/// Something worth showing.
struct Mark {
    at: Pos,
    worth: f32,
    word: &'static str,
}

/// What a camera would show from a spot.
#[derive(Clone, Default)]
struct Glance {
    /// Without the marks: more for lit ground, less for nothing and for what the leader cannot see.
    base: f32,
    marks: Vec<usize>,
}

fn marks(plan: &Plan) -> Vec<Mark> {
    let mut out = Vec::new();
    let mut add = |at, worth, word| out.push(Mark { at, worth, word });
    for (light, label) in plan.room.lights.iter().zip(&plan.lamps) {
        let name = &label.name;
        let worth = match label.line {
            _ if light.power <= 0. => 0.,
            // Windows and signs come further down.
            "windows" | "signs" => 0.,
            _ if light.halo > 0. || name != atmosphere::UNSEEN => 0.45,
            _ => 0.25,
        };
        let word = if name.contains("chandelier") {
            "chandelier"
        } else if name.contains("torch") {
            "torches"
        } else if name == "forge" {
            "forge"
        } else {
            "lamps"
        };
        add(light.at, worth, word);
    }
    for (kind, at) in &plan.room.plumes {
        match kind {
            Plume::Hearth => add(*at, 2., "hearth"),
            Plume::Campfire | Plume::Brazier => add(*at, 1.2, "fire"),
            Plume::Steam => add(*at, 0.3, "steam"),
            Plume::Chimney => {}
        }
    }
    for o in &plan.openings {
        let at = along(o.at, o.normal, 8.);
        // A picture shows the front of a window and no more than the lower part of a tall one.
        let at = [at[0], at[1], at[2].min(o.lo[2] + 4. * METRE)];
        let size = (o.area / 4.).clamp(0.3, 1.);
        match o.kind {
            _ if o.sky => add(at, 1.6 * size, "window"),
            Kind::Front => add(at, 0.5 * size, "shop"),
            Kind::Panel => add(at, 0.3 * size, "panel"),
            _ => add(at, 0.35 * size, "windows"),
        }
    }
    for p in &plan.furniture.props {
        if let Some((word, worth)) = things::telling(&p.name) {
            add(p.middle(), worth, word);
        }
    }
    for w in plan.gates() {
        add(along(w.at, UP, CHEST), 0.5, "exit");
    }
    out.retain(|m| m.worth > 0.);
    out
}

struct Finder<'a> {
    plan: &'a Plan,
    marks: Vec<Mark>,
    /// Everybody and everything the party must not stand on.
    others: Vec<Pos>,
    /// Those of them who are tall enough to hide the leader.
    people: Vec<Pos>,
}

/// A spot with what the leader sees from it, whichever way the camera looks.
struct Spot {
    at: Pos,
    marks: Vec<usize>,
    /// Places in the room's list of lights.
    lamps: Vec<usize>,
}

impl Finder<'_> {
    /// Whether the party has room here and nothing stands on the spot.
    fn free(&self, at: Pos) -> bool {
        let furniture = &self.plan.furniture;
        if self.others.iter().any(|p| distance(*p, at) < 55.)
            || !furniture.open(along(at, UP, 110.), [0., 0., -1.], 100.)
        {
            return false;
        }
        (0..12).all(|i| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 12.).sin_cos();
            let dir = [c, s, 0.];
            let wall = |up: f32| self.plan.walls.hit(along(at, UP, up), dir, FREE).is_some();
            let thing = |up: f32| !furniture.open(along(at, UP, up), dir, FREE);
            !([30., 88.].into_iter().any(wall) || [14., 44., 88.].into_iter().any(thing))
        })
    }

    /// Spots on the floor the party can reach, about two metres apart and at most a few hundred.
    fn candidates(&self) -> Vec<Pos> {
        let ground = &self.plan.ground;
        let steep = |f: usize| {
            let c = &self.plan.walk.faces[f].corners;
            let (lo, hi) = c
                .iter()
                .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[2]), h.max(p[2])));
            // Stairs are fine to walk on and a poor place to stand for a picture.
            let long = c
                .iter()
                .flat_map(|a| c.iter().map(|b| (a[0] - b[0]).hypot(a[1] - b[1])))
                .fold(1., f32::max);
            (hi - lo) / long > 0.45
        };
        let spots = |apart: i32| {
            let mut out = Vec::new();
            for (p, f) in ground.floors() {
                let cell = [0, 1].map(|k| ((p[k] - ground.lo[k]) / super::rooms::CELL) as i32);
                if cell[0] % apart == apart / 2
                    && cell[1] % apart == apart / 2
                    && self.plan.reached[f]
                    && !steep(f)
                {
                    out.push(p);
                }
            }
            out.retain(|p| self.free(*p));
            out
        };
        let few = |spots: &Vec<Pos>| spots.len() < 60;
        let mut found = spots(4);
        if few(&found) {
            found = spots(2);
        }
        if few(&found) {
            found = spots(1);
        }
        let skip = found.len().div_ceil(340).max(1);
        found.into_iter().step_by(skip).collect()
    }

    /// The marks and the lamps the leader sees from a spot.
    fn spot(&self, at: Pos) -> Spot {
        let eyes = along(at, UP, EYES);
        let seen = |to: Pos, most: f32| {
            let d = sub(to, eyes);
            let long = dot(d, d).sqrt();
            // A lamp may hang in its housing and a statue fills its niche.
            long < most
                && (long < 40. || {
                    let before = along(eyes, d, 1. - 30. / long);
                    self.plan.walls.open(eyes, before)
                })
        };
        let lights = &self.plan.room.lights;
        Spot {
            at,
            marks: (0..self.marks.len())
                .filter(|&i| seen(self.marks[i].at, SIGHT + 110.))
                .collect(),
            lamps: (0..lights.len())
                .filter(|&i| seen(lights[i].at, SIGHT + 0.6 * lights[i].reach))
                .collect(),
        }
    }

    /// The share of the leader's body the lens sees.
    fn body(&self, lens: &Lens, at: Pos) -> f32 {
        let near = |p: &&Pos| distance(**p, at) < 330.;
        let people = self.people.iter().filter(near).collect::<Vec<_>>();
        let body = lens.body();
        let seen = body.iter().map(|&p| {
            let d = sub(p, lens.eye);
            let long = dot(d, d).sqrt();
            let dir = d.map(|v| v / long);
            let hidden = people.iter().any(|who| covers(**who, lens.eye, p))
                || lens.meets(self.plan, dir, long - 2.).is_some();
            if hidden {
                return 0.;
            }
            self.plan.furniture.clear(lens.eye, dir, long - 2.)
        });
        seen.sum::<f32>() / body.len() as f32
    }

    /// How bright the lamps around the leader make a wall or a floor. One is as bright as it gets.
    fn bright(&self, lamps: &[usize], p: Pos, normal: Pos) -> f32 {
        let one = |&i: &usize| {
            let light = &self.plan.room.lights[i];
            let d = sub(light.at, p);
            let long = dot(d, d).sqrt().max(1.);
            let peak = light.colour.iter().copied().fold(0., f32::max);
            let slant = (dot(d, normal) / long).max(0.2);
            light.strength() * peak * light.fade(long) * light.aim(d.map(|v| -v)) * slant
        };
        lamps.iter().map(one).sum::<f32>().clamp(0., 1.)
    }

    /// None when the leader himself is hidden or stands right before a wall.
    fn glance(&self, spot: &Spot, heading: f32, grid: [usize; 2]) -> Option<Glance> {
        let at = spot.at;
        let (plan, lens, eyes) = (self.plan, Lens::over(at, heading), along(at, UP, EYES));
        let (s, c) = heading.to_radians().sin_cos();
        let ahead = plan.walls.hit(eyes, [-s, c, 0.], SIGHT);
        let way = ahead.map_or(SIGHT, |h| h.distance);
        let body = self.body(&lens, at);
        if body < 0.6 || way < 70. {
            return None;
        }
        // Shares of the picture.
        let (mut lit, mut dark, mut nothing, mut covered, mut bright) = (0., 0., 0., 0., 0.);
        let part = 1. / (grid[0] * grid[1]) as f32;
        for y in 0..grid[1] {
            for x in 0..grid[0] {
                let place = |i: usize, n: usize| (i as f32 + 0.5) / n as f32 * 2. - 1.;
                let dir = lens.ray([place(x, grid[0]), place(y, grid[1])]);
                let clear = plan.furniture.clear(lens.eye, dir, CLOSE);
                covered += part * (1. - clear);
                let part = part * clear;
                let met = lens.meets(plan, dir, 6000.);
                let Some((p, normal, _)) = met.filter(|(.., kind)| *kind != Kind::Void) else {
                    nothing += part;
                    continue;
                };
                if distance(p, lens.eye) < 0.6 * CLOSE {
                    covered += part;
                    continue;
                }
                let away = (p[0] - at[0]).hypot(p[1] - at[1]) / SIGHT;
                let faded = 1. - 0.5 * step(0.68, 1., away) - 0.4 * step(1., 1.85, away);
                if away < 1.85 && plan.walls.open(eyes, along(p, normal, 6.)) {
                    lit += part * faded;
                    bright += part * faded * self.bright(&spot.lamps, p, normal);
                } else {
                    dark += part;
                }
            }
        }
        let shown = spot.marks.iter().copied().filter(|&i| {
            let to = self.marks[i].at;
            let inside = lens
                .place(to)
                .is_some_and(|[x, y]| x.abs() < 0.88 && (-0.85..0.9).contains(&y));
            inside && {
                let d = sub(to, lens.eye);
                let long = dot(d, d).sqrt();
                lens.meets(plan, d.map(|v| v / long), (long - 34.).max(1.))
                    .is_none()
            }
        });
        Some(Glance {
            marks: shown.collect(),
            base: lit + 0.5 * bright - 0.6 * dark - 1.6 * nothing - covered + 0.25 * way / SIGHT
                - 0.4 * (1. - step(60., 140., way))
                - 1.2 * (1. - body),
        })
    }

    /// The marks count less the more of them there are, and little when another picture shows them.
    fn score(&self, glance: &Glance, taken: &[bool]) -> f32 {
        let worth = |&i: &usize| self.marks[i].worth * if taken[i] { 0.25 } else { 1. };
        let whole = glance.marks.iter().map(worth).sum::<f32>();
        glance.base + 0.95 * (1. - (-whole / 1.7).exp())
    }

    /// A word for what a picture shows most of.
    fn word(&self, at: Pos, glance: &Glance, used: &[String]) -> String {
        let mut words = Vec::<(&str, f32)>::new();
        for &i in &glance.marks {
            let mark = &self.marks[i];
            match words.iter_mut().find(|(w, _)| *w == mark.word) {
                // Ten lamps do not outweigh an altar.
                Some((_, sum)) => *sum = sum.max(mark.worth) + 0.12 * mark.worth,
                None => words.push((mark.word, mark.worth)),
            }
        }
        words.sort_by(|a, b| b.1.total_cmp(&a.1));
        let fresh = |w: &str| {
            !used
                .iter()
                .any(|u| u.split_once('-').is_some_and(|(_, u)| u == w))
        };
        if let Some((word, _)) = words.iter().find(|(w, worth)| *worth > 0.4 && fresh(w)) {
            return (*word).into();
        }
        let Some(room) = self.plan.room_of(along(at, UP, 10.)) else {
            return "room".into();
        };
        let room = &self.plan.rooms[room];
        let (place, open) = (self.plan.place, room.ceiling.is_none());
        match () {
            () if open && place.outdoor() => "street",
            () if open => "yard",
            () if place.cave() && narrow(room.lo, room.hi, room.area) => "tunnel",
            () if room.area > 130. => "hall",
            () => "room",
        }
        .into()
    }
}

/// Whether the floor in a box is a passage, straight or winding, and no hall. The area is in square metres.
fn narrow(lo: Pos, hi: Pos, area: f32) -> bool {
    let [w, d] = [0, 1].map(|k| (hi[k] - lo[k]).max(1.) / METRE);
    w.max(d) > 2.5 * w.min(d) || area < 0.35 * w * d
}

/// How many pictures a level of this size deserves, the arrival included.
fn count(area: f32) -> usize {
    match area {
        ..150. => 3,
        ..500. => 4,
        ..1500. => 5,
        _ => 6,
    }
}

pub(super) fn choose(plan: &Plan) -> Vec<View> {
    let finder = Finder {
        plan,
        marks: marks(plan),
        others: plan.people().map(|t| t.position).collect(),
        people: plan
            .people()
            .filter(|t| t.thing_type == ACTOR)
            .map(|t| t.position)
            .collect(),
    };
    let mut taken = vec![false; finder.marks.len()];
    let (at, heading) = plan.start;
    let first = finder.glance(&finder.spot(at), heading, [11, 7]);
    let mut names = vec!["0-arrival".to_owned()];
    let mut views = vec![(at, heading)];
    for i in first.unwrap_or_default().marks {
        taken[i] = true;
    }

    let turn = 360. / HEADINGS as f32;
    let spots = finder
        .candidates()
        .into_iter()
        .map(|at| {
            let spot = finder.spot(at);
            let glances = std::array::from_fn::<_, HEADINGS, _>(|i| {
                finder.glance(&spot, i as f32 * turn, [7, 5])
            });
            (spot, glances)
        })
        .collect::<Vec<_>>();
    let [lo, hi] = plan.extent();
    let wanted = (0.4 * (hi[0] - lo[0]).hypot(hi[1] - lo[1])).clamp(6. * METRE, 55. * METRE);
    let rooms = |p: Pos| plan.room_of(along(p, UP, 10.));
    let apart = |a: Pos, b: Pos| {
        let up = 2. * (a[2] - b[2]);
        (a[0] - b[0]).hypot(a[1] - b[1]).hypot(up)
    };
    while views.len() < count(plan.floor_area()) {
        let known = views.iter().map(|(p, _)| rooms(*p)).collect::<Vec<_>>();
        let best = |least: f32| {
            let mut best: Option<(f32, f32, usize, usize)> = None;
            for (s, (spot, glances)) in spots.iter().enumerate() {
                let at = spot.at;
                if views.iter().any(|(p, _)| apart(at, *p) < least) {
                    continue;
                }
                // A room without a picture comes before another corner of the same one, a hall before a closet.
                let room = rooms(at).filter(|r| !known.contains(&Some(*r)));
                let fresh = room.map_or(0., |r| 0.2 + 0.4 * (plan.rooms[r].area / 200.).min(1.));
                for (h, glance) in glances.iter().enumerate() {
                    let Some(glance) = glance else { continue };
                    let heading = h as f32 * turn;
                    let spread = views
                        .iter()
                        .map(|(p, other)| {
                            // From the same corner a look the other way is a new picture too.
                            let turned = (heading - other).rem_euclid(360.);
                            let turned = turned.min(360. - turned) / 180.;
                            (apart(at, *p) / wanted + 0.25 * turned).min(1.)
                        })
                        .fold(1., f32::min);
                    let score = finder.score(glance, &taken);
                    let value = score + 1.1 * spread + fresh;
                    if best.is_none_or(|(b, ..)| value > b) {
                        best = Some((value, score, s, h));
                    }
                }
            }
            best
        };
        // Spots stand well apart where the level has good ones. Even a dark hole gets three pictures.
        let mut found = [0.5, 0.25, 0.].into_iter();
        let good = found.find_map(|part| best(part * wanted).filter(|b| b.1 >= POOR));
        let few = || best(0.25 * wanted).or_else(|| best(0.));
        let Some((_, _, s, h)) = good.or_else(|| few().filter(|_| views.len() < 3)) else {
            break;
        };
        let spot = &spots[s].0;
        // Turn a little until the picture is at its best.
        let turned = [0., -7.5, 7.5, -15., 15.].into_iter().filter_map(|by| {
            let heading = (h as f32 * turn + by).rem_euclid(360.).round();
            Some((heading, finder.glance(spot, heading, [11, 7])?))
        });
        let better = |a: (f32, Glance), b: (f32, Glance)| {
            let more = finder.score(&b.1, &taken) > finder.score(&a.1, &taken) + 0.02;
            if more { b } else { a }
        };
        let Some((heading, glance)) = turned.reduce(better) else {
            break;
        };
        names.push(format!(
            "{}-{}",
            views.len(),
            finder.word(spot.at, &glance, &names)
        ));
        for i in glance.marks {
            taken[i] = true;
        }
        views.push((spot.at, heading));
    }
    names
        .into_iter()
        .zip(views)
        .map(|(name, (at, heading))| View {
            name,
            at,
            heading,
            free: false,
        })
        .collect()
}

impl View {
    /// The corners of the floor in the picture, from the lower left one round. None for a lens that stands free.
    pub fn frame(&self) -> Option<[[f32; 2]; 4]> {
        let lens = Lens::over(self.at, self.heading);
        let corner = |place| {
            let d = lens.ray(place);
            let p = along(lens.eye, d, -ABOVE / d[2]);
            [p[0], p[1]]
        };
        let corners = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]];
        (!self.free).then(|| corners.map(corner))
    }
    /// The line for the file of views.
    pub fn line(&self, map: &str) -> String {
        let [x, y, z] = self.at.map(|v| v.round() as i32);
        format!("{} {map} {x} {y} {z} {:.0}", self.name, self.heading)
    }
    /// The room it is in and how far the next lamp is, for the text.
    pub fn place(&self, plan: &Plan) -> String {
        let room = plan.room_of(along(self.at, UP, 10.));
        let next = plan
            .room
            .lights
            .iter()
            .map(|l| distance(l.at, self.at))
            .fold(f32::MAX, f32::min);
        let room = room.map_or("no room".into(), |r| format!("R{}", r + 1));
        if next < f32::MAX {
            format!("{room}, next lamp {} m", metres(next))
        } else {
            room
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_shows_the_floor_around_the_leader() {
        let mut view = View {
            name: String::new(),
            at: [500., 100., 30.],
            heading: 90.,
            free: false,
        };
        let [a, b, c, d] = view.frame().unwrap();
        // Looking along the first axis from above. More of the floor lies ahead than behind.
        assert!(
            (a[0] - 759.).abs() < 25. && (a[0] - b[0]).abs() < 0.1,
            "{a:?} {b:?}"
        );
        assert!(
            (c[0] + 230.).abs() < 40. && (c[0] - d[0]).abs() < 0.1,
            "{c:?} {d:?}"
        );
        assert!(a[1] < 100. && b[1] > 100. && c[1] > b[1] && d[1] < a[1]);
        view.free = true;
        assert!(view.frame().is_none());
    }

    #[test]
    fn passages_are_long_or_winding() {
        let metres = |w: f32, d: f32| [w * METRE, d * METRE, 0.];
        assert!(narrow([0.; 3], metres(30., 4.), 110.));
        assert!(narrow([0.; 3], metres(40., 40.), 300.));
        assert!(!narrow([0.; 3], metres(12., 15.), 120.));
    }
}
