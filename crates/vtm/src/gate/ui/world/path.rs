//! The way the next command would take. It is searched again only when the
//! answer could be another one: the goal, a figure or the nearest quarter of a
//! metre under the pointer changed.
use super::super::super::*;
use std::rc::Rc;

/// Pointer places closer together than this share one search.
const CELL: f32 = METRE * 0.25;

/// A way with its end, ready to be drawn or walked.
#[derive(Clone, Debug, PartialEq)]
pub struct Trail {
    pub points: Vec<Pos>,
    /// The whole way.
    pub metres: f32,
    /// What the movement left allows of it.
    pub within: f32,
    /// Where the figure will stand afterwards.
    pub stand: Pos,
    /// Somebody who holds a doorway on this way.
    pub held: Option<usize>,
}
impl Trail {
    /// The movement does not get to the end.
    pub fn short(&self) -> bool {
        self.within + 0.05 < self.metres
    }
    pub fn text(&self) -> String {
        if self.short() {
            format!("Walks {:.1} of {:.1} m", self.within, self.metres)
        } else {
            format!("Walks {:.1} m", self.metres)
        }
    }
}

type Cell = [i32; 3];

/// Everything a search depends on.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    from: Cell,
    to: Cell,
    goal: Goal,
    /// Everybody else, and whether they hold a doorway.
    others: Vec<(usize, Cell, bool)>,
    /// How far it strikes. A bare hand has to go nearer.
    weapon: Weapon,
    left: u32,
    phase: Phase,
    free: bool,
    pace: u32,
    /// Passages that opened or closed.
    ways: [usize; 4],
    /// Who is dragged along, and so needs room as well.
    drags: Option<usize>,
}

#[derive(Default)]
pub struct Search {
    key: Option<Key>,
    /// The place that was searched for this key.
    spot: Pos,
    trail: Option<Rc<Trail>>,
    /// How many ways were searched so far.
    pub count: u32,
}

impl super::World {
    /// A climb is asked about besides the way on foot, in the same picture.
    fn kept(&mut self, goal: Goal) -> &mut Search {
        match goal {
            Goal::Climb => &mut self.climb,
            _ => &mut self.search,
        }
    }
}

fn cell(p: Pos) -> Cell {
    p.map(|v| (v / CELL).round() as i32)
}
fn exact(p: Pos) -> Cell {
    p.map(|v| v.to_bits() as i32)
}

impl Gate {
    fn search_key(&self, to: Pos, goal: Goal, moving: bool) -> Key {
        // While somebody walks, a quarter of a metre is near enough. Standing
        // still, the picture and the press must agree to the last step.
        let place = if moving { cell } else { exact };
        let left = if moving {
            (self.stamina() / CELL).round()
        } else {
            self.stamina()
        };
        Key {
            from: place(self.hero().at),
            to: cell(to),
            goal,
            others: self
                .units
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(_, u)| u.alive())
                .map(|(i, u)| (i, place(u.at), self.holds_door(i)))
                .collect(),
            weapon: self.hero().attack_weapon(),
            left: left.to_bits(),
            phase: self.phase,
            free: self.movable(),
            pace: self.pace(HERO, goal).to_bits(),
            ways: [
                usize::from(self.map.flooded),
                self.map.recovered.len(),
                self.map.control_links.len(),
                self.sites.iter().filter(|s| s.used).count(),
            ],
            drags: self.drags(HERO),
        }
    }

    /// The way to a place or a foe, from the last search if nothing changed.
    pub(in crate::gate) fn trail(&mut self, h: &Handle, to: Pos, goal: Goal) -> Option<Rc<Trail>> {
        let key = self.search_key(to, goal, self.hud.world.moving || self.walk.is_some());
        if self.hud.world.kept(goal).key.as_ref() != Some(&key) {
            let trail = self.way(h, HERO, to, goal).and_then(|mut way| {
                // A held foe comes along, as far as there is room for both.
                let (route, tow) = self.tow(h, HERO, std::mem::take(&mut way.route));
                if tow.is_some() && route.is_empty() {
                    return None;
                }
                way.route = route;
                let (stand, moved) = self.foresee(h, HERO, &way);
                // A strike ends in reach of the foe, not at the last point.
                let whole = if self.stamina() - moved <= 0.5 {
                    nav::length(self.hero().at, &way.route)
                } else {
                    moved
                };
                Some(Rc::new(Trail {
                    metres: whole / METRE,
                    within: moved / METRE,
                    stand,
                    held: way.held,
                    points: way.route,
                }))
            });
            let search = self.hud.world.kept(goal);
            *search = Search {
                key: Some(key),
                spot: to,
                trail,
                count: search.count + 1,
            };
        }
        self.hud.world.kept(goal).trail.clone()
    }

    /// The place the shown way leads to, for a press in the same small cell.
    pub(in crate::gate) fn searched(&self, to: Pos) -> Pos {
        let s = &self.hud.world.search;
        let shown = |moving| s.key.as_ref() == Some(&self.search_key(to, Goal::Ground, moving));
        if shown(false) || shown(true) {
            s.spot
        } else {
            to
        }
    }
}
