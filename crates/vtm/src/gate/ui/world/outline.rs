//! The bright line around what the pointer is on, and around everything that
//! can be used while the key for the names is held.
use super::super::{look::hue, view::bits, windows::parts};
use super::*;
use crate::scene3d::outline::{self, Around, OutlineKind, Outlined, Outlines};
use prague::Visit;

/// Milliseconds until a line is fully there, and until it is gone.
const FADE: f32 = 80.;
/// Real pixels of the output.
const WIDTH: f32 = 2.;
/// While everything has a line at once.
const THIN: f32 = 1.25;
pub(super) const MOST: usize = 40;
/// The names are looked up again this often.
const AGAIN: u64 = 250;
/// How far a door leaf stands from the place that is used, at most.
const LEAF: f32 = 170.;
/// The line of a foe: stronger than the letters in that colour.
const GARNET: u32 = 0xffe25868;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lit {
    pub(super) on: Target,
    kind: OutlineKind,
    pub(super) strength: f32,
    /// One of the many that are shown while the key is held.
    many: bool,
}

/// The lines that are shown, coming in or going out.
#[derive(Debug, Default)]
pub struct Glow {
    pub(super) lit: Vec<Lit>,
    then: u64,
    /// Everything that can be used here, and when that was looked up.
    pub(super) things: Option<(u64, Vec<Target>)>,
}

impl Glow {
    pub(super) fn step(&mut self, wanted: &[(Target, OutlineKind, bool)], now: u64) {
        let part = now.saturating_sub(self.then) as f32 / FADE;
        self.then = now;
        for l in &mut self.lit {
            let want = wanted.iter().find(|w| w.0 == l.on);
            let way = if let Some(&(_, kind, many)) = want {
                (l.kind, l.many) = (kind, many);
                part
            } else {
                -part
            };
            l.strength = (l.strength + way).clamp(0., 1.);
        }
        self.lit.retain(|l| l.strength > 0.);
        for &(on, kind, many) in wanted {
            if !self.lit.iter().any(|l| l.on == on) {
                // Something is there in the first picture already.
                let strength = part.clamp(0.2, 1.);
                self.lit.push(Lit {
                    on,
                    kind,
                    strength,
                    many,
                });
            }
        }
    }
}

impl Gate {
    /// What gets a line in this picture.
    pub(super) fn outlined(&self, things: &[Target]) -> Vec<(Target, OutlineKind, bool)> {
        let person = |i| {
            if i < self.team() {
                Target::Friend(i)
            } else {
                Target::Foe(i)
            }
        };
        let hot = self.ui.hot.filter(|_| self.new_screen()).map(|h| h.0);
        let menu = self.hud.world.menu.as_ref().map(|m| m.on);
        let one = match self.panel {
            Panel::Examine(i) | Panel::Context(i, ..) => Some(person(i)),
            _ if self.ui.menu.is_some() => menu,
            _ if self.threat().is_some() => self.threat().map(|t| person(t.0)),
            _ => bits::pointed(self, hot)
                .map(person)
                .or_else(|| self.hud.world.aim.as_ref().map(|a| a.on)),
        };
        // Whoever is being read about keeps the line while the pointer is elsewhere.
        let read = parts::foe::front(&self.ui.windows)
            .filter(|_| self.new_screen())
            .map(|n| person(n.into()));
        let mut all = Vec::new();
        let calm = self.reload.is_none() && !self.cinematic() && self.phase != Phase::Defeat;
        for (on, many) in one
            .into_iter()
            .chain(read)
            .map(|on| (on, false))
            .chain(things.iter().map(|&on| (on, true)))
            .filter(|_| calm)
        {
            if let Some(kind) = self.outline_kind(on)
                && !all.iter().any(|a: &(Target, _, _)| a.0 == on)
            {
                all.push((on, kind, many));
            }
        }
        all
    }

    pub(super) fn outline_kind(&self, on: Target) -> Option<OutlineKind> {
        match on {
            Target::Foe(i) | Target::Friend(i) => {
                let u = self.units.get(i).filter(|u| !u.unseen())?;
                Some(if !u.alive() {
                    OutlineKind::Thing
                } else if i < self.team() {
                    OutlineKind::Party
                } else if u.kind.neutral() {
                    OutlineKind::Talk
                } else {
                    OutlineKind::Foe
                })
            }
            Target::Thing(i) => {
                self.sites.get(i)?;
                Some(match self.site_verb(i).0 {
                    Deed::Talk => OutlineKind::Talk,
                    _ => OutlineKind::Thing,
                })
            }
            Target::Ground(_) | Target::Nothing => None,
        }
    }

    /// Looks for everything that can be used while the key is held.
    pub(in crate::gate) fn look_for_things(&self, h: &Handle) {
        let now = self.hud.views.elapsed;
        let wanted = self.hud.labels && self.panel == Panel::World;
        let mut glow = self.hud.world.glow.borrow_mut();
        if !wanted {
            glow.things = None;
        } else if glow.things.as_ref().is_none_or(|t| now >= t.0 + AGAIN) {
            let names = self.names(h).into_iter();
            let things = names
                .filter(|n| matches!(n.on, Target::Thing(_)) && n.state != Some("Empty"))
                .map(|n| n.on)
                .take(MOST);
            glow.things = Some((now, things.collect()));
        }
    }

    /// Hands the lines of this picture to the scene.
    pub(in crate::gate) fn outline(&self, r: &mut Running) {
        let mut glow = self.hud.world.glow.borrow_mut();
        let things = glow.things.as_ref().map_or(&[][..], |t| &t.1);
        let wanted = self.outlined(things);
        glow.step(&wanted, self.hud.views.elapsed);
        let mut all = Vec::new();
        for l in &glow.lit {
            self.places(r, l.on, |on| {
                all.push(Outlined {
                    on,
                    kind: l.kind,
                    strength: l.strength,
                });
            });
        }
        r.scene.outlines = Outlines {
            all,
            width: if glow.lit.iter().any(|l| l.many) {
                THIN
            } else {
                WIDTH
            },
            colors: [hue::AMBER, hue::MINT, hue::SILVER, GARNET],
            instead: !outline::refused(),
        };
    }

    /// What stands in the world for it: its model, the leaves of its door, or
    /// the place on the floor when there is neither.
    fn places(&self, r: &Running, on: Target, mut put: impl FnMut(Around)) {
        let s = match on {
            Target::Foe(i) | Target::Friend(i) => {
                if let Some(u) = self.units.get(i) {
                    put(Around::Thing(u.key));
                }
                return;
            }
            Target::Thing(i) => match self.sites.get(i) {
                Some(s) => s,
                None => return,
            },
            Target::Ground(_) | Target::Nothing => return,
        };
        let floor = |radius| Around::Floor { at: s.at, radius };
        match s.kind {
            SiteKind::Dropped => put(floor(18.)),
            SiteKind::Prague(Visit::Door(_) | Visit::Passage(_)) => {
                let mut found = false;
                for leaf in &self.map.doors {
                    let near = |k: usize| s.at[k].clamp(leaf.lo[k], leaf.hi[k]) - s.at[k];
                    if near(0).hypot(near(1)) < LEAF && near(2).abs() < LEAF {
                        found = true;
                        put(Around::Thing(leaf.key));
                    }
                }
                if !found {
                    put(floor(34.));
                }
            }
            _ if modelled(r, s.key) => put(Around::Thing(s.key)),
            _ => put(floor(26.)),
        }
    }
}

fn modelled(r: &Running, key: usize) -> bool {
    r.world.things.get(key).is_some_and(|t| t.model.is_some())
        || r.scene.meshes.get(&key).is_some_and(Option::is_some)
}
