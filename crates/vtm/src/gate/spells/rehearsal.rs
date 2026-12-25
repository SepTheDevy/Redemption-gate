//! Spells on demand, for pictures and measurements. The detached light preview has no fight, so somebody from the
//! level is put opposite the hero and the magic plays between the two. Nothing here runs in play.
use super::*;
use crate::scene3d::atmosphere::magic::Nature;

/// What the tour can ask for by name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) enum Act {
    Hero(Sign),
    /// The same spell from the other side.
    Foe(Sign),
    /// A weapon of the modern nights with this many rounds.
    Shots(u64),
    /// Steel on steel.
    Sparks,
    /// Something that clings to whoever stands opposite.
    Aura(Nature),
}

impl Act {
    pub(in crate::gate) fn named(name: &str) -> Option<Self> {
        let sign = |name: &str| {
            let same = |s: &&Sign| format!("{s:?}").eq_ignore_ascii_case(name);
            Sign::ALL.iter().find(same).copied()
        };
        match name {
            "shot" => Some(Self::Shots(1)),
            "volley" => Some(Self::Shots(5)),
            "sparks" => Some(Self::Sparks),
            "burning" => Some(Self::Aura(Nature::Burning)),
            "passing" => Some(Self::Aura(Nature::Passing)),
            "shroud" => Some(Self::Aura(Nature::Shroud)),
            "breath" => Some(Self::Aura(Nature::Breath)),
            _ => match name.strip_prefix("foe.") {
                Some(name) => sign(name).map(Self::Foe),
                None => sign(name).map(Self::Hero),
            },
        }
    }
    /// How long after its start the act shows most, in milliseconds.
    pub(in crate::gate) fn peak(self) -> u32 {
        match self {
            Self::Shots(_) | Self::Sparks => 25,
            Self::Aura(Nature::Breath) => 1000,
            Self::Aura(Nature::Shroud) => 575,
            Self::Aura(_) => 325,
            Self::Hero(s) | Self::Foe(s) => match s.style().shape {
                Shape::Fire => 500,
                Shape::Gaze => 425,
                _ => 325,
            },
        }
    }
}

#[derive(Default)]
pub(in crate::gate) struct Rehearsal {
    /// The world number of whoever stands opposite the hero.
    partner: Option<i32>,
    pub acts: Vec<Act>,
}

fn yaw(from: Pos, to: Pos) -> f32 {
    ((to[1] - from[1]).atan2(to[0] - from[0]).to_degrees() - 90.).rem_euclid(360.)
}

impl Gate {
    pub(super) fn rehearse(&mut self, h: &Handle) {
        let Some(mut show) = self.lab.rehearsal.take() else {
            return;
        };
        if show.partner.is_none() {
            show.partner = self.partner(h);
            if show.partner.is_none() {
                log::warn!("Nobody can stand opposite the hero here.");
            }
        }
        if let Some(partner) = show.partner {
            for act in show.acts.drain(..) {
                self.perform(h, act, partner);
            }
        }
        self.lab.rehearsal = Some(show);
    }

    fn perform(&mut self, h: &Handle, act: Act, partner: i32) {
        let hero = self.hero();
        let (id, from, height) = (hero.id, hero.at, hero.kind.height());
        match act {
            Act::Hero(sign) | Act::Foe(sign) => {
                let foe = matches!(act, Act::Foe(_));
                let ends = if foe { (partner, id) } else { (id, partner) };
                self.casts.push(Cue {
                    sign,
                    rank: if sign == Sign::Flame { 4 } else { 1 },
                    id: ends.0,
                    target: Some(ends.1),
                    worked: true,
                    delivery: Delivery::Gesture,
                });
            }
            Act::Shots(count) => {
                h.on(id, |r, _, _| {
                    let to = r.index_of(partner).map(|k| r.world.things[k].position);
                    let to = to.unwrap_or(from);
                    let far = (to[0] - from[0]).hypot(to[1] - from[1]).max(1.);
                    let mut at = blend(from, to, 40. / far);
                    at[2] = from[2] + height * 0.72;
                    let now = r.scene.game_ms;
                    r.scene.sweep.flash(now, at.map(f64::from), count);
                });
            }
            Act::Aura(nature) => {
                h.on(partner, |r, k, _| {
                    let now = r.scene.game_ms;
                    r.scene.casting.auras.keep(k, nature, 1., now);
                });
            }
            Act::Sparks => {
                h.on(id, |r, k, _| {
                    let to = r.index_of(partner).map(|k| r.world.things[k].position);
                    let mut at = blend(from, to.unwrap_or(from), 0.5).map(f64::from);
                    at[2] = f64::from(from[2] + height * 0.7);
                    let now = r.scene.game_ms;
                    let tip = [at[0], at[1], at[2] + 40.];
                    let blade = &mut r.scene.sweep;
                    blade.begin(k, now, 400);
                    blade.sample(now, at, std::iter::once(tip));
                    blade.contact(k, now, at, true);
                });
            }
        }
    }

    /// Put a foe of the level opposite the hero, or anybody else who is there. They stand across the picture, so
    /// that light, shadow and what flies between the two can be seen.
    fn partner(&mut self, h: &Handle) -> Option<i32> {
        let from = self.hero().at;
        let (cell, at) = self.opposite(h, from)?;
        let near = |p: Pos| distance(p, from) as u32;
        let foe = (self.team()..self.units.len())
            .filter(|&i| self.units[i].alive() && !self.units[i].dormant())
            .min_by_key(|&i| near(self.units[i].at));
        let id = if let Some(i) = foe {
            let u = &mut self.units[i];
            (u.cell, u.at) = (cell, at);
            u.id
        } else {
            let company = self.units.iter().map(|u| u.key).collect::<Vec<_>>();
            h.run(|r, _| {
                (0..r.world.things.len())
                    .filter(|&k| r.anims[k].is_some() && !r.gone[k] && !company.contains(&k))
                    .min_by_key(|&k| near(r.world.things[k].position))
                    .map(|k| r.guid(k))
            })??
        };
        h.on(id, |r, k, _| world::place(r, k, at));
        h.set_yaw(id, yaw(at, from));
        h.set_yaw(self.hero().id, yaw(from, at));
        Some(id)
    }

    fn opposite(&self, h: &Handle, from: Pos) -> Option<(usize, Pos)> {
        let heading = self.lab.heading()?;
        for reach in [240., 190., 150.] {
            for turn in [62_f32, -62., 38., -38., 90., -90., 15., -15., 125., -125.] {
                let (s, c) = (heading - turn).to_radians().sin_cos();
                let wish = [from[0] - s * reach, from[1] + c * reach, from[2]];
                let (cell, at) = self.map.locate(wish);
                let crowded = self.units[1..self.team()]
                    .iter()
                    .any(|u| distance(u.at, at) < 60.);
                if distance(at, wish) < 40. && !crowded && self.map.sight(h, from, at) {
                    return Some((cell, at));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acts_are_known_by_the_names_of_their_signs() {
        assert_eq!(Act::named("flame"), Some(Act::Hero(Sign::Flame)));
        assert_eq!(Act::named("foe.shadow"), Some(Act::Foe(Sign::Shadow)));
        assert_eq!(Act::named("volley"), Some(Act::Shots(5)));
        assert_eq!(Act::named("breath"), Some(Act::Aura(Nature::Breath)));
        assert_eq!(Act::named("foe.shot"), None);
        assert_eq!(Act::named("lightning"), None);
    }

    #[test]
    fn whoever_stands_opposite_is_looked_at() {
        let o = [10., 20., 0.];
        assert!((yaw(o, [10., 90., 0.]) - 0.).abs() < 1e-3);
        assert!((yaw(o, [-60., 20., 0.]) - 90.).abs() < 1e-3);
    }
}
