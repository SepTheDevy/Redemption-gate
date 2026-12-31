//! Magic that belongs to a thing and not to a scene: the trails of the wraiths, the circles in
//! the chantry and the sacs of the spiders.
//!
//! All of it is only a picture. What the original let a circle give or a sac set free would
//! change the Gate's own rosters and finds, so nothing comes out here.
use super::*;

/// The original hangs three trails on every wraith when it is made.
const WRAITH: &str = "ClassWraith";

/// Something that is spent as soon as one of the company walks into it.
struct Charm {
    class: &'static str,
    idle: Option<&'static str>,
    burst: Option<&'static str>,
    sound: Option<&'static str>,
    reach: f32,
    /// Whether the thing itself goes with it.
    breaks: bool,
}

const CHARMS: [Charm; 2] = [
    Charm {
        class: "MysticSpawner",
        idle: Some("mysticIdleMagic"),
        burst: Some("mysticGoodMagic"),
        sound: Some("teleport_04"),
        reach: 128.,
        breaks: false,
    },
    Charm {
        class: "ClassSpiderSac",
        idle: None,
        // The script asks for "dust", which none of the original's own template files hold.
        burst: None,
        sound: None,
        reach: 90.,
        breaks: true,
    },
];

/// A charm of this room that nobody has touched yet.
struct Laid {
    charm: &'static Charm,
    key: usize,
    glow: i32,
    at: Pos,
}

#[derive(Default)]
pub(super) struct Magic {
    looked: bool,
    laid: Vec<Laid>,
    trails: HashMap<usize, Vec<i32>>,
}

/// The mark of a spent charm. The original's own marks stay below ten thousand.
fn spent(place: u8, key: usize) -> i32 {
    10_000 + i32::from(place) * 1000 + key as i32
}

impl Gate {
    /// Once a frame, after the scripts of the room have been opened.
    pub(in crate::gate) fn tend_magic(&mut self, h: &Handle) {
        if self.story.originals.machine.is_none() {
            return;
        }
        self.lay_charms(h);
        self.trail_wraiths(h);
        self.end_fights(h);
        if !self.cinematic() {
            self.touch_charms(h);
        }
    }

    fn lay_charms(&mut self, h: &Handle) {
        let Place(place) = self.campaign.journey.room else {
            return;
        };
        if std::mem::replace(&mut self.story.originals.magic.looked, true) {
            return;
        }
        let found: Vec<_> = (self.story.originals.cast.iter())
            .filter_map(|s| {
                let charm = CHARMS.iter().find(|c| *c.class == *s.class)?;
                Some((charm, s.key))
            })
            .collect();
        for (charm, key) in found {
            let gone = self.campaign.told(spent(place, key));
            if gone {
                if charm.breaks {
                    h.run(|r, _| r.gone[key] = true);
                }
                continue;
            }
            let Some((id, at)) = h.run(|r, _| (r.guid(key), r.world.things[key].position)) else {
                continue;
            };
            let glow = charm
                .idle
                .map_or(0, |name| hand::things(h).spawn_thing(id, Some(name)));
            log::debug!("original: {} {key} at {at:?}", charm.class);
            self.story.originals.magic.laid.push(Laid {
                charm,
                key,
                glow,
                at,
            });
        }
    }

    fn touch_charms(&mut self, h: &Handle) {
        let Place(place) = self.campaign.journey.room else {
            return;
        };
        let team = &self.units[..self.team()];
        let near = |l: &Laid| {
            let mut team = team.iter().filter(|u| u.alive());
            team.any(|u| distance(u.at, l.at) < l.charm.reach && (u.at[2] - l.at[2]).abs() < 150.)
        };
        let Some(i) = self.story.originals.magic.laid.iter().position(near) else {
            return;
        };
        let l = self.story.originals.magic.laid.swap_remove(i);
        self.campaign
            .journey
            .story
            .marks
            .insert(spent(place, l.key));
        let things = hand::things(h);
        if l.glow != 0 {
            things.remove(l.glow);
        }
        if let Some(id) = h.run(|r, _| r.guid(l.key)) {
            let burst = things.spawn_thing(id, l.charm.burst);
            log::debug!("original: {} {} spent, burst {burst}", l.charm.class, l.key);
        }
        if let Some(name) = l.charm.sound {
            self.opening_sound(name, l.at, 0.6);
        }
        if l.charm.breaks {
            h.run(|r, _| r.gone[l.key] = true);
        }
    }

    /// The trails come with a wraith that shows itself and go when it falls.
    fn trail_wraiths(&mut self, h: &Handle) {
        for script in 0..self.story.originals.cast.len() {
            let s = &self.story.originals.cast[script];
            if *s.class != *WRAITH {
                continue;
            }
            let key = s.key;
            let shows = self
                .units
                .iter()
                .any(|u| u.key == key && u.alive() && !u.dormant() && !u.unseen());
            let trails = &mut self.story.originals.magic.trails;
            if !shows {
                for id in trails.remove(&key).unwrap_or_default() {
                    hand::things(h).remove(id);
                }
            } else if !trails.contains_key(&key) {
                let before = self.story.originals.spawned.clone();
                let id = h.run(|r, _| r.guid(key)).unwrap_or(0);
                let made = ("created", "(I)V");
                self.tell_script(h, script, Mode::Scene, made, &[Value::Int(id)]);
                let own = &mut self.story.originals;
                let new = own.spawned.difference(&before).copied().collect();
                own.magic.trails.insert(key, new);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spent_charm_has_its_own_mark() {
        assert_eq!(spent(32, 396), 42_396);
        assert_ne!(spent(80, 204), spent(81, 204));
        assert!(spent(1, 0) > 10_000);
    }
}
