//! Who stands where and what the pointer means, as marks on the floor: the
//! rings of the figures, the way of the next command, the place it ends at,
//! the reach of a weapon, the area of a power and what guards can see.
use super::{
    super::super::*,
    Deed, Target,
    ground::{Floor, Marks},
};
use crate::game::Running;

const SELECTED: u32 = 0xfffffcff;
const COMPANION: u32 = 0xd88fb0dd;
const FOE: u32 = 0xdcd0364f;
/// The foe under the pointer or the marked one.
const HOT: u32 = 0xffff5b72;
/// Beyond the reach, and somebody of the own side in an area.
const BEYOND: u32 = 0xfff0b45a;
const POWER: u32 = 0xffb79cff;
const WATCH: u32 = 0xffef7b45;
const EARTH: u32 = 0xffcaafff;

/// Directions in which a view is measured.
const VIEWS: usize = 64;
/// Eyes of a figure over the floor.
const EYES: f32 = 52.;

/// How far the walls let somebody look, by direction. One place is measured
/// per picture, so that a room full of guards costs no more than one.
#[derive(Default)]
pub struct Watch(Vec<(i32, Pos, Box<[f32; 256]>)>);

/// The middle of a direction of the measured view.
fn turned(k: usize) -> f32 {
    k as f32 / VIEWS as f32 * std::f32::consts::TAU
}

/// Eight short rays round a ring.
fn rays(out: &mut Marks, floor: &Floor<'_>, at: Pos, radius: f32, colour: u32) {
    for k in 0..8 {
        let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        let end = |r: f32| floor.on([at[0] + c * r, at[1] + s * r, at[2]], at[2]);
        out.line(vec![end(radius), end(radius + 9.)], colour, 2.2);
    }
}

impl Gate {
    /// Lays the marks of the next picture on the floor.
    pub(in crate::gate) fn lay_marks(&self, r: &mut Running) {
        let mut out = std::mem::take(&mut r.scene.ground);
        out.clear();
        let hidden = self.cinematic() || self.startup || self.lab.preview || self.hud.hidden;
        if self.new_screen()
            && !hidden
            && !self.units.is_empty()
            && let Some(per) = self.hud.views.per_unit()
        {
            out.per = per * self.ui.unit.scale / self.layout().scale;
            self.watched(r, &mut out);
            self.figures(&mut out);
            self.lay_meaning(&mut out);
        }
        r.scene.ground = out;
    }

    /// Half the width of a figure's ring.
    fn ring_radius(&self, i: usize) -> f32 {
        (self.units[i].kind.height() * 0.24).clamp(17., 48.)
    }

    fn figures(&self, out: &mut Marks) {
        let v = &self.hud.views;
        let fight = self.phase != Phase::Explore;
        let aim = self.hud.world.aim.as_deref();
        let hits = aim.map_or(&[][..], |a| &a.hits);
        let area = aim.is_some_and(|a| a.area.is_some());
        let marked = self.marked_foe();
        let turn = (fight && self.phase != Phase::Player).then(|| self.current());
        for (i, u) in self.units.iter().enumerate() {
            let own = i < self.team();
            if !u.alive()
                || self.left_outside(i)
                || !own && (v.visible.get(i) != Some(&true) || u.unseen())
            {
                continue;
            }
            let hot = aim.is_some_and(|a| a.on == Target::Foe(i) || a.on == Target::Friend(i));
            let bright = hot || marked == Some(i) || turn == Some(i);
            let named = self.hud.labels || self.hud.high || self.hud.held;
            if !own && !fight && !u.engaged && !bright && !named {
                continue;
            }
            let (colour, wide) = match (own, bright) {
                (true, _) if i == HERO => (SELECTED, 3.),
                (true, false) => (COMPANION, 2.2),
                (true, true) => (0xffb4cff2, 3.),
                (false, true) => (HOT, 3.4),
                (false, false) if u.kind.neutral() && !u.engaged => (0xb0c9c6d5, 2.),
                (false, false) => (FOE, 2.2),
            };
            let radius = self.ring_radius(i);
            let floor = Floor::near(&self.map, u.at, radius + 26.);
            out.ring(&floor, u.at, radius, colour, wide);
            // With the marks of the sides a foe is told by shape too.
            if self.settings.taste.patterns && !own && !(u.kind.neutral() && !u.engaged) {
                rays(out, &floor, u.at, radius, colour);
            }
            // A second ring says it without the colour.
            if own && (self.hunted(i) || area && hits.contains(&i)) {
                out.ring(&floor, u.at, radius + 9., BEYOND, 2.4);
            } else if !own && area && hits.contains(&i) {
                out.ring(&floor, u.at, radius + 9., HOT, 2.);
            }
            if u.condition.earth > 0 {
                out.ring(&floor, u.at, radius + 17., EARTH, 2.2);
            }
        }
        if self.campaign.journey.room == prague::Room::Place(34)
            && !self.campaign.journey.story.chantry.erik
            && let Some((i, s)) = self.sites.iter().enumerate().find(|(_, s)| s.key == 37)
            && v.near.get(i) == Some(&true)
        {
            let floor = Floor::near(&self.map, s.at, 110.);
            out.ring(&floor, s.at, 100., 0xffbba2ff, 2.4);
        }
    }

    fn lay_meaning(&self, out: &mut Marks) {
        let me = self.hero().at;
        self.lay_threat(out);
        if let Some(at) = self.kept_place() {
            let floor = Floor::near(&self.map, at, 30.);
            out.ring(&floor, at, 11., SELECTED, 2.);
            out.dot(floor.on(at, at[2]), SELECTED, 3.);
        }
        if let Some(walk) = self.walk.as_ref().filter(|w| w.who == HERO) {
            let way: Vec<Pos> = walk.route.iter().copied().collect();
            if let Some(&end) = way.last() {
                let floor = Floor::near(&self.map, me, nav::length(me, &way) + 30.);
                // Between fights the place itself is enough.
                if self.shows_way() {
                    out.dots_along(&floor, me, &way, SELECTED);
                }
                self.stand(out, &floor, end, SELECTED);
            }
            return;
        }
        if !matches!(self.phase, Phase::Explore | Phase::Player) {
            return;
        }
        let Some(aim) = self.hud.world.aim.as_deref() else {
            return;
        };
        if let Some(way) = aim.walk.as_ref().filter(|_| self.shows_way()) {
            let far = way.metres.max(way.within) * METRE;
            let floor = Floor::near(&self.map, me, far + 60.);
            let within = way.within * METRE;
            let works = aim.reason().is_none();
            if works && within > 1. {
                let first = nav::part(me, &way.points, within);
                out.dots_along(&floor, me, &first, SELECTED);
                self.stand(out, &floor, way.stand, SELECTED);
            }
            if way.short() || !works {
                let from = if works { within } else { 0. };
                let start = nav::along(me, &way.points, from);
                let rest = rest(me, &way.points, from, far);
                out.dashes(&floor, start, &rest, BEYOND);
                if let Some(&end) = rest.last() {
                    self.stand(out, &floor, end, BEYOND);
                }
            }
        } else if let (Target::Ground(at), Deed::Climb, None) = (aim.on, aim.deed, aim.reason()) {
            let floor = Floor::near(&self.map, at, 30.);
            self.stand(out, &floor, at, SELECTED);
        }
        let kind = match aim.deed {
            Deed::Strike(k) => Some(k),
            _ => aim.toward,
        };
        if let (Target::Foe(i), Some(k)) = (aim.on, kind) {
            self.weapon_reach(out, i, k, aim.walk.is_some());
        }
        if let Some(area) = aim.area {
            let floor = Floor::near(&self.map, area.at, area.radius + 20.);
            let edge = [area.radius; 48];
            out.area(&floor, area.at, &edge, POWER, [0.07, 0.24]);
            out.ring(&floor, area.at, area.radius, POWER, 2.6);
        }
    }

    /// Every step counts in a fight. Otherwise the way is drawn only while
    /// one of the keys that ask for it is held.
    pub(super) fn shows_way(&self) -> bool {
        let held = self.modifiers();
        !self.new_screen()
            || self.phase != Phase::Explore
            || self.rules.stepping
            || held.walk
            || held.climb
    }

    /// Who strikes whom, while the question about it is open.
    fn lay_threat(&self, out: &mut Marks) {
        let Some((from, to)) = self.threat() else {
            return;
        };
        let (a, b) = (self.units[from].at, self.units[to].at);
        let gap = distance(a, b);
        let floor = Floor::near(&self.map, a, gap + 60.);
        let near = |far: f32| nav::along(a, &[b], far);
        let end = near(gap - self.ring_radius(to) - 4.);
        let start = near(self.ring_radius(from) + 2.);
        let turn = (b[1] - a[1]).atan2(b[0] - a[0]);
        let side = |by: f32| {
            let (s, c) = (turn + by).sin_cos();
            floor.on([end[0] - c * 20., end[1] - s * 20., end[2]], end[2])
        };
        let tip = floor.on(end, end[2]);
        if distance(start, end) > 24. {
            out.dashes(&floor, start, &[end], HOT);
        }
        out.line(vec![side(0.5), tip, side(-0.5)], HOT, 3.4);
    }
    /// The place somebody will stand at.
    fn stand(&self, out: &mut Marks, floor: &Floor<'_>, at: Pos, colour: u32) {
        out.ring(floor, at, 9., colour, 2.4);
        out.dot(floor.on(at, at[2]), colour, 2.6);
    }

    /// How near one must be for this attack: shown when a step is needed for
    /// it, or when the foe stands out of its range.
    fn weapon_reach(&self, out: &mut Marks, i: usize, k: Attack, walks: bool) {
        let (me, foe) = (self.hero().at, self.units[i].at);
        let range = k.range(self.hero().attack_weapon()) * METRE;
        let apart = distance(me, foe);
        if !(20. ..1800.).contains(&range) || !walks && apart <= range {
            return;
        }
        let (at, to, by) = if range < 6. * METRE {
            (foe, me, 1.9)
        } else {
            (me, foe, 0.7)
        };
        let floor = Floor::near(&self.map, at, range + 20.);
        out.arc(&floor, at, to, range, 0xd8fffcff, by);
    }

    /// What guards who are awake can see or hear, while the key for it is
    /// held or somebody sneaks.
    fn watched(&self, r: &Running, out: &mut Marks) {
        if !(self.hud.cones || self.rules.sneaking) || self.phase != Phase::Explore {
            return;
        }
        let mut kept = self.hud.world.watch.borrow_mut();
        let mut fresh = false;
        for (i, u) in self.units.iter().enumerate().skip(self.team()) {
            let seen = self.hud.views.visible.get(i) == Some(&true);
            if !seen || !u.alive() || u.engaged || u.kind.neutral() || u.unseen() {
                continue;
            }
            let near = |p: &Pos| distance(*p, u.at) < 1.;
            if !kept.0.iter().any(|w| w.0 == u.id && near(&w.1)) {
                let Some(walls) = r.camera_walls.as_ref().filter(|_| !fresh) else {
                    continue;
                };
                fresh = true;
                let mut eye = u.at;
                eye[2] += EYES;
                let far = Box::new(walls.horizon(eye, &r.scene.shutters));
                kept.0.retain(|w| w.0 != u.id);
                kept.0.push((u.id, u.at, far));
            }
            let Some((_, _, walls)) = kept.0.iter().find(|w| w.0 == u.id) else {
                continue;
            };
            let edge = self.view_of(i, walls);
            let floor = Floor::near(&self.map, u.at, edge.iter().copied().fold(0., f32::max));
            out.area(&floor, u.at, &edge, WATCH, [0.05, 0.2]);
            let mut border: Vec<Pos> = (0..VIEWS)
                .map(|k| {
                    let (s, c) = turned(k).sin_cos();
                    let p = [u.at[0] + c * edge[k], u.at[1] + s * edge[k], u.at[2]];
                    floor.on(p, u.at[2])
                })
                .collect();
            border.push(border[0]);
            out.line(border, WATCH, 2.);
        }
    }

    /// How far one guard notices somebody, by direction, up to the walls.
    fn view_of(&self, i: usize, walls: &[f32; 256]) -> [f32; VIEWS] {
        let u = &self.units[i];
        std::array::from_fn(|k| {
            let (s, c) = turned(k).sin_cos();
            let far = u.alert_range([c, s], self.rules.sneaking, self.silence());
            let wall = (0..256 / VIEWS)
                .map(|n| walls[(k * 256 / VIEWS + n) % 256])
                .fold(f32::MAX, f32::min);
            far.min(wall).max(6.)
        })
    }
}

/// The part of a way between two distances.
fn rest(from: Pos, way: &[Pos], near: f32, far: f32) -> Vec<Pos> {
    let (mut last, mut gone, mut out) = (from, 0., Vec::new());
    for &p in way {
        gone += distance(last, p);
        if gone > near && gone < far {
            out.push(p);
        }
        last = p;
    }
    out.push(nav::along(from, way, far));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_the_marks_of_the_sides_a_foe_wears_rays() {
        let c = Campaign::starting(true, false, Level::Standard);
        let mut g = Gate::new(442, c, None);
        g.map = nav::Map::practice_floor();
        for (i, (kind, x)) in [(Kind::Christof, 0.), (Kind::Szlachta, 100.)]
            .into_iter()
            .enumerate()
        {
            let mut u = Unit::new(1 + i as i32, 50 + i, kind, [x, 0., 0.], 0);
            u.engaged = true;
            u.f = kind.opponent(&g.campaign);
            g.units.push(u);
        }
        g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
        g.hud.views.visible = vec![true; 2];
        g.phase = Phase::Player;
        g.order = vec![0, 1];
        let lines = |g: &Gate| {
            let mut out = Marks::default();
            g.figures(&mut out);
            out.lines_drawn()
        };
        let plain = lines(&g);
        assert_eq!(plain, 2, "a ring each");
        g.settings.taste.patterns = true;
        assert_eq!(lines(&g), plain + 8, "rays for the foe alone");
    }
}
