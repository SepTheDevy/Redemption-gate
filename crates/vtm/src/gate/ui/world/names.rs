//! The names over everything that can be used, for the held key.
use super::*;

/// How far the names reach and the pointer finds a thing: across a hall and a
/// street, as long as nothing stands between.
const FAR: f32 = 1500.;
/// The old screen has markers only for what is close.
const CLOSE: f32 = 600.;

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub on: Target,
    pub at: Pos,
    pub text: String,
    /// Closed, Empty, Locked, Down. Said in words and never by colour alone.
    pub state: Option<&'static str>,
}

impl Gate {
    /// How far a person or a thing answers the pointer. Whoever can be seen
    /// can be pressed.
    pub(in crate::gate) fn pointer_reach(&self) -> f32 {
        if self.new_screen() { FAR } else { CLOSE }
    }
    /// Names are shown while the key is held, or always with the setting.
    pub(in crate::gate) fn names_on(&self) -> bool {
        self.settings.names || self.hud.labels
    }

    /// Things, people and bodies in sight, the nearest first.
    pub(in crate::gate) fn names(&self, h: &Handle) -> Vec<Name> {
        let own = self.hero().at;
        let reach = self.pointer_reach() * if self.auspex() { 2. } else { 1. };
        let things = self.sites.iter().enumerate().filter_map(|(i, s)| {
            // A place that was seen once and never held anything has no name.
            let gone = s.used && (!s.container || s.kind == SiteKind::Dropped);
            if gone || distance(own, s.at) >= reach {
                return None;
            }
            self.map.site_clear(h, own, s).then(|| Name {
                on: Target::Thing(i),
                at: s.at,
                text: s.name.into(),
                state: self.thing_state(i),
            })
        });
        let people = self.units.iter().enumerate().skip(1).filter_map(|(i, u)| {
            if u.unseen() || distance(own, u.at) >= reach {
                return None;
            }
            // The dead keep no place in the list of what the party sees.
            let seen = if u.alive() {
                self.hud.views.visible.get(i) == Some(&true)
            } else {
                self.map.sight(h, own, u.at)
            };
            seen.then(|| Name {
                on: if i < self.team() {
                    Target::Friend(i)
                } else {
                    Target::Foe(i)
                },
                at: u.at,
                text: u.name().into(),
                state: (!u.alive()).then_some("Down"),
            })
        });
        let mut all: Vec<_> = things.chain(people).collect();
        all.sort_by(|a, b| distance(own, a.at).total_cmp(&distance(own, b.at)));
        all
    }

    pub(super) fn thing_state(&self, i: usize) -> Option<&'static str> {
        let s = &self.sites[i];
        if s.used {
            Some("Empty")
        } else if self.barrier(i).is_some() || !self.available(s) {
            Some("Locked")
        } else if s.container && s.kind != SiteKind::Dropped {
            Some("Closed")
        } else {
            None
        }
    }
}
