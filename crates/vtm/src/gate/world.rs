//! Scene binding, original floor geometry, level travel and field interactions.
use super::*;
use crate::gate::ui::sounds::{Sound as Heard, Stuff};

/// Decorative models only. Fading a model never changes its collider.
#[derive(Clone, Copy)]
pub(super) enum Foreground {
    Tree { radius: f32, bottom: f32, top: f32 },
    Lamp,
    Column([f32; 6]),
}

const STEP: f32 = 375.;
/// The longest way between two looks at whether a target is in reach.
const PROBE: f32 = 16.;
pub(super) const USE: f32 = 145.;

/// Rules sample an alarm every 100 ms of travel. Shorter reach probes on
/// the same path prevent overshooting a melee target. A render frame can
/// end between probes. Never start the next probe from that interpolated pose.
pub(super) struct Stride {
    start: Pos,
    anchor: Pos,
    moved: f32,
    span: f32,
    until_alarm: f32,
    credit: f64,
}

/// A way that is known but not begun.
pub(super) struct Way {
    pub route: Vec<Pos>,
    pub goal: Goal,
    /// Somebody holds a doorway on it, so it ends in front of them.
    pub held: Option<usize>,
}

impl Stride {
    fn new(at: Pos, moved: f32, speed: f32) -> Self {
        let span = speed / 10.;
        Self {
            start: at,
            anchor: at,
            moved,
            span,
            until_alarm: span,
            credit: 0.,
        }
    }

    fn elapse(&mut self, dt: u32) {
        self.credit += f64::from(self.span) * f64::from(dt) / 100.;
    }

    /// Whole milliseconds the end of the way left over.
    fn unused(&self) -> u32 {
        (self.credit * 100. / f64::from(self.span) + 1e-6) as u32
    }

    fn next_alarm(&mut self) {
        self.start = self.anchor;
        self.until_alarm = self.span;
    }

    /// What a straight walk of at least `way` comes to when it can end only
    /// at a probe.
    fn probed(way: f32, speed: f32) -> f32 {
        let mut s = Self::new([0.; 3], 0., speed);
        while s.moved < way {
            let step = PROBE.min(s.until_alarm);
            s.moved += step;
            s.until_alarm -= step;
            if s.until_alarm <= 0.001 {
                s.next_alarm();
            }
        }
        s.moved
    }
}

impl Walk {
    /// Redirect a keyboard walk at the visible pose. Preserve the distance
    /// already spent and the next alarm even when turning between probes.
    pub(super) fn redirect(&mut self, at: Pos, route: Vec<Pos>) {
        let s = &mut self.stride;
        let part = s.credit as f32;
        s.moved += part;
        self.left -= part;
        s.until_alarm -= part;
        s.credit = 0.;
        s.start = at;
        s.anchor = at;
        self.route = route.into();
    }

    /// Consume waypoints, not chords across bends. Return the visible position
    /// and any partial distance that hasn't reached a rules sample yet.
    fn walk_sample(&mut self) -> (Pos, Option<f32>) {
        let s = &mut self.stride;
        while let Some(&next) = self.route.front() {
            let d = distance(s.anchor, next);
            if d < 0.01 {
                self.route.pop_front();
                continue;
            }
            let step = d.min(PROBE).min(self.left).min(s.until_alarm);
            if s.credit + 0.00001 < f64::from(step) {
                let part = s.credit as f32;
                return (nav::mix(s.anchor, next, part / d), Some(part));
            }
            s.credit = (s.credit - f64::from(step)).max(0.);
            self.left -= step;
            s.until_alarm -= step;
            s.moved += step;
            s.anchor = nav::mix(s.anchor, next, step / d);
            if step >= d - 0.001 {
                self.route.pop_front();
            }
            return (s.anchor, None);
        }
        (s.anchor, None)
    }
}

pub(super) fn place(r: &mut Running, i: usize, p: Pos) {
    let v = p.map(f64::from);
    r.sim.set_position(i, v);
    r.sim.things[i].standing = None;
    r.sim.place(i, v);
    r.sync_thing_from_sim(i);
}
/// The same on a mark of the original, which also says where the person looks.
pub(super) fn place_on(r: &mut Running, i: usize, mark: &vtm_formats::world::nsd::Place) {
    place(r, i, mark.position);
    let t = &mut r.world.things[i];
    t.rotation = vtm_game::world::orient::matrix_of_rows(mark.rotation);
    t.euler = None;
    let yaw = t.reported_orientation()[2];
    let axes = t.rotation.map(|row| row.map(f64::from));
    let m = &mut r.sim.things[i];
    (m.yaw, m.axes) = (yaw, axes);
    r.yaws[i] = yaw;
}
/// Puts a foe of the scene on its feet.
fn enlist(
    map: &nav::Map,
    c: &Campaign,
    r: &mut Running,
    install: &Install,
    i: usize,
    kind: Kind,
) -> Unit {
    let t = &r.world.things[i];
    // Move a pair from the crowded last room to the original duel approach.
    let spawn = match (c.floor, i, kind) {
        _ if c.city() => t.position,
        (1, 137, Kind::Rat) => [-2660., -2128., 0.],
        (1, 141, Kind::Rat) => [-2604., -2042., 0.],
        _ => t.position,
    };
    let (cell, at) = map.locate(spawn);
    let forward = t.rotation[1];
    let start_hidden = t.actor_flags & install.codex.actor_flag("STARTHIDDEN");
    let class = t.class.as_deref().unwrap_or_default();
    let role = Role::from_scene(kind, c.floor, t.tmpl.as_str(), class);
    place(r, i, at);
    let mut u = Unit::new(r.guid(i), i, kind, at, cell);
    u.assign(role, c);
    u.start_hidden = start_hidden;
    u.condition.face([0.; 3], forward);
    u
}

/// The range of a view which hides nothing.
const EVERYWHERE: f32 = 1e7;
/// A new level shows at once whether it is calm. Later the dark lifts or falls within a second.
fn eased(now: Option<f32>, calm: bool, step_ms: u32) -> f32 {
    let goal = f32::from(calm);
    now.map_or(goal, |now| {
        let step = step_ms as f32 / 900.;
        now + (goal - now).clamp(-step, step)
    })
}
/// Standard inputs in the turn-based simulation come from the route, not
/// the real-time walker. Keep a quiet gait even if the actor can move fast.
pub(super) fn travel(h: &Handle, u: &Unit, quiet: bool) {
    let injured = u.f.wound_level() >= 4;
    base(h, u.id, Some(quiet || injured), injured, true);
}

pub(super) fn stand(h: &Handle, id: i32) {
    base(h, id, None, false, true);
}

/// The calm steps of somebody who holds nothing.
pub(super) fn stroll(h: &Handle, id: i32) {
    base(h, id, Some(true), false, false);
}

fn base(h: &Handle, id: i32, slow: Option<bool>, hurt: bool, armed: bool) {
    use vtm_game::anim::{
        motion::{self, MotionRequest},
        player::LayerId,
    };
    let mut st = h.st();
    let st = &mut *st;
    let (Some(r), Some(install), Some(clips), Some(mut rng)) = (
        st.running.as_mut(),
        st.install.as_ref(),
        st.clips.as_mut(),
        st.rand.clone(),
    ) else {
        return;
    };
    let Some(ti) = r.index_of(id) else { return };
    let mut inputs = crate::game::standard_inputs(install, r, ti, true);
    inputs.walking = slow.map(|quiet| if quiet { 150. } else { STEP });
    inputs.hurt = hurt;
    if !armed {
        inputs.weapon_type = None;
    }
    let Some(a) = r.anims[ti].as_mut() else {
        return;
    };
    let Some(set) = &a.set else { return };
    // Some creatures have just one gait. Exhaust moving choices before
    // accepting the original engine's standing fallback.
    let mut candidates = motion::standard_candidates(&inputs);
    if let Some(quiet) = slow {
        let w = inputs.weapon_type.unwrap_or(0).clamp(0, 15) as u16;
        candidates.retain(|&key| key != motion::STAND && key != motion::STAND + w);
        if quiet && hurt {
            candidates.extend([motion::WALK + w, motion::WALK]);
        }
        let other = if quiet { motion::RUN } else { motion::WALK };
        candidates.extend([other + w, other]);
        candidates.extend([motion::STAND + w, motion::STAND]);
    }
    for key in candidates {
        let entries = set.run(key, false);
        if entries.is_empty() {
            continue;
        }
        if a.player.layer(LayerId::Base).is_some_and(|l| {
            entries
                .iter()
                .any(|e| e.clip_name().eq_ignore_ascii_case(&l.clip.name))
        }) {
            return;
        }
        let mut req = MotionRequest::game(key, LayerId::Base);
        if matches!(slow, Some(true)) && (motion::RUN..motion::STAND).contains(&key) {
            req.speed *= 0.64;
        }
        if motion::request(&mut a.player, set, clips, &req, &mut rng).is_ok() {
            return;
        }
    }
}

fn carried_light(lit: bool, shared: bool) -> crate::scene3d::ScriptLight {
    crate::scene3d::ScriptLight {
        at_origin: false,
        // The original splat is centred at the boots. A point source
        // there projects slivers of the boots and weapons up the tunnel.
        // Give the travelling fill clearance over the standing actor.
        traced_elevation: f64::from(METRE) * 2.25,
        colour: if lit {
            [255., 168., 86.]
        } else {
            [188., 165., 148.]
        },
        intensity: if shared {
            if lit { 363. } else { 266. }
        } else if lit {
            610.
        } else {
            415.
        },
        radius: if shared {
            if lit { 537. } else { 429. }
        } else if lit {
            760.
        } else {
            540.
        },
        style: 0,
        material: vec![],
    }
}
fn passage(floor: u8, key: usize) -> Option<(&'static str, SiteKind)> {
    let (label, to, arrival, shortcut) = match (floor, key) {
        (1, 30) => ("Descend to level II", 2, None, None),
        (2, 17) => ("Return to level I", 1, Some([-1060., -2240., -888.]), None),
        (2, 16) => ("Descend to level III", 3, None, None),
        (3, 8) => ("Return to level II", 2, Some([-864., -1980., 1344.]), None),
        (2, 103) => (
            "Unlock upper passage",
            1,
            Some([-1080., 2492., 128.]),
            Some(0),
        ),
        (1, 3) => (
            "Gallery to level II",
            2,
            Some([2030., 3616., 2560.]),
            Some(0),
        ),
        (3, 31) => (
            "Passage to level I",
            1,
            Some([-1590., -620., -156.]),
            Some(1),
        ),
        (1, 5) => ("Crypt passage to III", 3, Some([1940., 256., 64.]), Some(1)),
        (2, 3) => return Some(("Waterwheel lever", SiteKind::Lever)),
        _ => return None,
    };
    Some((
        label,
        SiteKind::Gate {
            to,
            arrival,
            shortcut,
        },
    ))
}
impl Gate {
    pub(crate) fn prepare(&mut self, r: &mut Running, install: &Install) {
        self.lab.prepare(r, install);
        self.let_it_rain();
        self.prepare_world(r, install);
    }

    /// Simulated fights need terrain, doors, sight lines and the same place
    /// rules as a drawn room. They never use light probes or scene textures.
    #[cfg(test)]
    pub(super) fn prepare_unseen(&mut self, r: &mut Running, install: &Install) {
        self.lab.place = lighting::Place::at(&r.world);
        self.prepare_world(r, install);
    }

    fn prepare_world(&mut self, r: &mut Running, install: &Install) {
        let Some(p) = r.controlled() else { return };
        self.releases.clear();
        self.bites.clear();
        self.rising.clear();
        self.sound.voices = Default::default();
        if let Some(quick) = self.resume.as_ref() {
            self.campaign.bring_out(|key| quick.knows(key));
        }
        let c = &self.campaign;
        self.foreground = r
            .world
            .things
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let shape = match t.tmpl.as_str() {
                    name if name.starts_with("treebald")
                        || name.starts_with("treepine")
                        || matches!(name, "thinoaktree" | "oaktree1" | "creepytree") =>
                    {
                        let b = r.assets.model(install, t.model.as_deref()?)?.bounds;
                        Foreground::Tree {
                            radius: (0.50 * (b[3] - b[0]).max(b[4] - b[1])).clamp(38., 475.),
                            bottom: b[2],
                            top: b[5],
                        }
                    }
                    "lighthallide_lit" => Foreground::Lamp,
                    // The freestanding ornament, not the structural columns.
                    name if matches!(name, "cfcolumn4" | "treeroot")
                        || name.starts_with("cfcorpsecolumn") =>
                    {
                        Foreground::Column(r.assets.model(install, t.model.as_deref()?)?.bounds)
                    }
                    _ => return None,
                };
                Some((i, shape))
            })
            .collect();
        r.camera_walls = Some(vtm_game::camera::collision::Walls::new(&r.world.level));
        r.find_shelves(install);
        self.map = nav::Map::new(&r.world.level, c.floor, c.lever);
        self.map.terrain = terrain::Terrain::from_level(&r.world.level, install, &self.map.faces);
        let entrance = c
            .journey
            .spawn(&r.world)
            .unwrap_or(r.world.things[p].position);
        self.map.anchor(entrance);
        let (cell, at) = self.map.locate(c.at.unwrap_or(entrance));
        place(r, p, at);
        let mut hero = Unit::new(r.guid(p), p, Kind::Christof, at, cell);
        hero.person = Some(c.party.lead);
        hero.f = Self::equipped_fighter(c, c.wounds);
        hero.f.bashing = c.bashing;
        self.units.push(hero);
        let body = if c.city() {
            self.body()
        } else {
            b"christof_human.nod"
        };
        if let Some(model) = r.assets.model(install, body)
            && let Some(a) = r.anims[p].as_mut()
        {
            a.model = model;
            r.world.things[p].model = Some(body.to_vec());
        }
        self.equipment(r, p);
        self.place_company(r, install);
        self.tower_scene(r);
        self.prison_scene(r);
        self.hex_scene(r);
        self.castle_scene(r);
        self.society_scene(r);
        self.london_scene(r);
        self.temple_scene(r);
        self.heart_scene(r);
        self.voyage_scene(r);
        self.sewer_scene(r);
        self.warehouse_scene(r);
        self.factory_scene(r);
        self.cathedral_scene(r);
        if let (prague::Room::Place(75), Some(l)) = (
            self.campaign.journey.room,
            &self.campaign.journey.story.legacy,
        ) {
            r.gone[223] = l.first;
        }
        if self.campaign.journey.room == prague::Room::Place(64) {
            for k in 68..=74 {
                r.gone[k] = false;
            }
        }
        if self.campaign.journey.room == prague::Room::Place(20) {
            for &p in r.world.party.iter().skip(1) {
                r.gone[p] = true;
            }
        }
        self.recover_bodies(r);
        let c = &self.campaign;
        for i in 0..r.world.things.len() {
            let t = &r.world.things[i];
            let name = t.tmpl.as_str();
            // The third-floor image is not the final opponent.
            if c.journey.room == prague::Room::Place(48)
                && (i == 57 || c.journey.story.vienna.invited && matches!(i, 56 | 60..=62))
            {
                r.discard_thing(i);
                continue;
            }
            if c.journey.room == prague::Room::Place(34) && i == 33 && name == "ardan" {
                r.discard_thing(i);
                continue;
            }
            if matches!(c.journey.room, prague::Room::Place(_))
                && !r.world.party.contains(&i)
                && std::iter::once(c.party.lead)
                    .chain(c.party.others.iter().map(|m| m.person))
                    .any(|p| name.eq_ignore_ascii_case(p.name()))
            {
                r.discard_thing(i);
                continue;
            }
            let role_kind = match c.journey.room {
                prague::Room::Place(n) => c.journey.story.resident(n, i),
                _ => Kind::from(name),
            };
            if let Some(kind) = role_kind
                && c.journey.enemy(i, name)
            {
                if c.level().defeated.contains(&i) {
                    if c.journey.room == prague::Room::Place(107) && i == 96 {
                        r.gone[i] = false;
                        continue;
                    }
                    if c.journey.room == prague::Room::Place(59)
                        && i == 63
                        && !c.journey.story.hex.fled
                    {
                        r.gone[i] = false;
                        continue;
                    }
                    if let Some(dead) = c.journey.remains(i).filter(|d| d.raised) {
                        r.gone[i] = false;
                        r.world.things[i].actor_flags &= !install.codex.actor_flag("STARTHIDDEN");
                        place(r, i, dead.at);
                    } else if !aftermath::prepare(c, r, install, i) {
                        // A legacy save without a death position still supports Mortis.
                        if c.journey.remains(i).is_some() {
                            r.gone[i] = true;
                        } else {
                            r.discard_thing(i);
                        }
                    }
                    continue;
                }
                if c.unseen(i) {
                    r.gone[i] = true;
                    continue;
                }
                let u = enlist(&self.map, c, r, install, i, kind);
                self.units.push(u);
                continue;
            }
            if c.city() {
                continue;
            }
            let mut loot = inventory::contents(c.floor, i, name, c.loot_seed);
            let container = loot.len() > 1;
            if container {
                inventory::rewards::mines(c.loot_seed, c.floor, i, name, &mut loot);
            }
            loot.retain(|(item, _)| !c.level().taken.contains(&(i, *item)));
            let (label, kind) = if let Some(link) = passage(c.floor, i) {
                link
            } else if !loot.is_empty() {
                if c.level().opened.contains(&i) {
                    if t.thing_type != 8 {
                        r.discard_thing(i);
                    }
                    continue;
                }
                let label = if name.contains("barrel") {
                    "Supply barrel"
                } else if name.contains("chest") {
                    "Treasure chest"
                } else {
                    loot[0].0.name()
                };
                (label, SiteKind::Loot)
            } else {
                continue;
            };
            let (cell, at) = self.map.locate(t.position);
            self.sites.push(Site {
                stand: None,
                container,
                key: i,
                id: r.guid(i),
                at,
                cell,
                kind,
                name: label,
                loot,
                used: kind == SiteKind::Lever && c.lever,
            });
        }
        if c.floor == 2 && c.lever {
            Self::wheel_turned(r);
        }
        self.prague_sites(r);
        self.bind_loot(r);
        self.prepare_doors(r);
        self.campaign.take_trophies_along(at);
        self.restore_ground();
        self.crates = field::CrateCover::load(r, install);
        self.ally = prague::Anezka::find(r, &self.campaign, &self.map);
        log::info!(
            "{} loaded at {at:?}, {} enemies and {} sites",
            self.campaign.title(),
            self.units.len() - self.team(),
            self.sites.len()
        );
        if let Some(quick) = self.resume.take() {
            self.restore(r, quick);
        }
    }
    /// Brings in the foes whose scene has just been told. `all` also those who
    /// only step out when it is over.
    pub(super) fn join_foes(&mut self, h: &Handle, all: bool) {
        let c = &self.campaign;
        let new: Vec<_> = c
            .latecomers()
            .filter(|l| all || !l.after)
            .map(|l| l.key)
            .filter(|k| !c.level().defeated.contains(k))
            .filter(|k| self.units.iter().all(|u| u.key != *k))
            .collect();
        for key in new {
            let u = h.run(|r, install| {
                let kind = match self.campaign.journey.room {
                    prague::Room::Place(n) => self.campaign.journey.story.resident(n, key),
                    _ => Kind::from(r.world.things.get(key)?.tmpl.as_str()),
                }?;
                r.gone[key] = false;
                Some(enlist(&self.map, &self.campaign, r, install, key, kind))
            });
            self.units.extend(u.flatten());
            self.story.originals.coming.push(key);
        }
    }
    pub(super) fn refresh_pose(&self, h: &Handle) {
        if !self.hero().alive() || self.hero().wolf_form() {
            return;
        }
        if let Some(w) = &self.walk
            && w.who == HERO
            && !w.paused
        {
            travel(h, self.hero(), w.goal == Goal::Climb || self.rules.sneaking);
        } else {
            stand(h, self.hero().id)
        }
    }
    pub(super) fn equipment(&self, r: &mut Running, p: usize) {
        Self::dress(&self.campaign.bag, r, p);
    }
    pub(super) fn dress(b: &inventory::Bag, r: &mut Running, p: usize) {
        let t = &mut r.world.things[p];
        let active = if b.sheathed {
            None
        } else if b.ranged {
            b.get(Slot::Ranged)
        } else {
            b.get(Slot::Main)
        };
        t.wielded = active.and_then(Item::template).map(str::to_owned);
        t.start_weapon = t.wielded.clone();
    }
    /// The model of the shield in this bag. The Norman shield is built for one
    /// skeleton, the Heart Shield has a file for each of them.
    pub(super) fn shield_model(b: &inventory::Bag, r: &Running, wearer: i32) -> Option<Vec<u8>> {
        use crate::live::worn;
        match b.get(Slot::Off)? {
            Item::HeartShield => {
                let body = &r.world.things[r.index_of(wearer)?].modifiers;
                Some(worn::shield_file(b"woodbuckler", worn::skeleton(body)?))
            }
            _ => Some(b"normanShield_0.nod".to_vec()),
        }
    }
    pub(super) fn body(&self) -> &'static [u8] {
        if matches!(
            self.campaign.journey.room,
            prague::Room::Night | prague::Room::Recovery
        ) {
            return b"christof_wounded.nod";
        }
        if self.campaign.vitae().is_some() {
            return self.campaign.company_model(self.campaign.party.lead);
        }
        match self.campaign.bag.armor() {
            3.. => b"christof_chain.nod",
            1..=2 => b"christof_human_leather.nod",
            _ => b"christof_human.nod",
        }
    }
    // Distance from the eye to the oriented model box. Keep the whole
    // near plane clear, then ease back over two lens radii. No frame history.
    fn column_alpha(eye: Pos, root: Pos, axes: [Pos; 3], bounds: [f32; 6], lens: f32) -> f32 {
        use vtm_game::camera::pose::{dot, sub};
        let offset = sub(eye, root);
        let mut d2 = 0.;
        for (i, axis) in axes.into_iter().enumerate() {
            let p = dot(offset, axis);
            let d = (bounds[i] - p).max(p - bounds[3 + i]).max(0.);
            d2 += d * d;
        }
        let edge = ((d2.sqrt() - lens) / (2. * lens)).clamp(0., 1.);
        edge * edge * (3. - 2. * edge)
    }
    /// Fade from the exact silhouette of the rotated prop to a thin
    /// margin around the subject. A near miss smoothly restores opacity.
    fn prop_alpha(eye: Pos, target: Pos, root: Pos, axes: [Pos; 3], bounds: [f32; 6]) -> f32 {
        use vtm_game::camera::pose::{dot, sub};
        let o = axes.map(|v| dot(v, sub(eye, root)));
        let d = axes.map(|v| dot(v, sub(target, eye)));
        let hit = |pad: f32| {
            let (mut lo, mut hi) = (0f32, 1f32);
            for k in 0..3 {
                let a = bounds[k] - pad - o[k];
                let b = bounds[k + 3] + pad - o[k];
                if d[k].abs() < 0.0001 {
                    if a > 0. || b < 0. {
                        return false;
                    }
                } else {
                    let t = a / d[k];
                    let u = b / d[k];
                    lo = lo.max(t.min(u));
                    hi = hi.min(t.max(u));
                    if lo > hi {
                        return false;
                    }
                }
            }
            true
        };
        if !hit(51.) {
            return 1.;
        }
        if hit(7.) {
            return 0.;
        }
        let (mut min, mut max) = (7., 51.);
        for _ in 0..6 {
            let pad = (min + max) * 0.5;
            if hit(pad) {
                max = pad;
            } else {
                min = pad;
            }
        }
        let edge = (max - 7.) / 44.;
        edge * edge * (3. - 2. * edge)
    }
    // A pendant fixture can come between the lens and a whole party on a landing.
    // Fade only the metal shade. Its light still reaches the room.
    fn lamp_alpha(eye: Pos, target: Pos, root: Pos, radius: f32) -> f32 {
        let axis = (eye[2] - target[2]).max(1.);
        let s = ((root[2] - target[2]) / axis).clamp(0., 1.);
        let p = std::array::from_fn(|k| target[k] + s * (eye[k] - target[k]));
        ((distance(p, root) - radius.max(0.20 * axis)) / 42.).clamp(0., 1.)
    }
    /// Opacity of a free-standing canopy between the view and the lead actor.
    fn canopy_alpha(eye: Pos, target: Pos, root: Pos, radius: f32, bottom: f32, top: f32) -> f32 {
        let dx = eye[0] - target[0];
        let dy = eye[1] - target[1];
        let x = root[0] - target[0];
        let y = root[1] - target[1];
        let closest = ((dx * x + dy * y) / (dx * dx + dy * dy).max(1.)).clamp(0., 1.);
        let z = target[2] + closest * (eye[2] - target[2]) - root[2];
        if !(bottom..=top).contains(&z) {
            return 1.;
        }
        let d = (x - closest * dx).hypot(y - closest * dy);
        let height = (top - bottom).max(1.);
        let crown = ((z - bottom) / (0.27 * height).min(135.)).clamp(0., 1.);
        let radius = radius * (0.30 + 0.70 * crown * crown * (3. - 2. * crown));
        let edge = ((d - radius * 0.76) / (radius * 0.40)).clamp(0., 1.);
        edge * edge * (3. - 2. * edge)
    }
    /// Opacity of a crown around a film lens or right beside it, where a few twigs fill the picture.
    fn crown_alpha(eye: Pos, root: Pos, radius: f32, bottom: f32, top: f32) -> f32 {
        let z = eye[2] - root[2];
        let branches = bottom + 0.27 * (top - bottom);
        let up = (branches - z).max(z - top).max(0.);
        let side = ((eye[0] - root[0]).hypot(eye[1] - root[1]) - radius).max(0.);
        let edge = ((side.hypot(up) - 60.) / 120.).clamp(0., 1.);
        edge * edge * (3. - 2. * edge)
    }
    /// Exploration uses the selected character's view. In a fight allies
    /// can also see a combatant, but never across a closed leaf.
    pub(super) fn party_sees(&self, h: &Handle, u: &Unit) -> bool {
        if u.dormant()
            || u.unseen()
            || !u.alive()
            || self.units.is_empty()
            || distance(self.hero().at, u.at) >= self.sight_radius()
        {
            return false;
        }
        self.units
            .iter()
            .take(if u.engaged { self.team() } else { 1 })
            .any(|p| {
                p.alive()
                    && distance(p.at, u.at) < self.sight_radius()
                    && self.map.sight(h, p.at, u.at)
            })
    }

    /// The HUD is not refreshed on every frame (menus, replays). Read
    /// current actor positions when submitting a scene, also on the
    /// first frame after emergence or a change of party leader.
    pub(crate) fn conceal_scouted(
        &self,
        h: &Handle,
        unseen: &mut std::collections::HashSet<usize>,
    ) {
        if self.cinematic() || self.startup || self.lab.overview() {
            return;
        }
        for u in self.units.iter().skip(self.team()) {
            if u.alive() && !u.dormant() && !u.kind.neutral() && !self.party_sees(h, u) {
                unseen.insert(u.key);
            }
        }
    }

    /// Under the open sky with nobody left who means harm. Guards and knights do not count, and neither does an
    /// ambush: the view must not give it away before it rises.
    pub(super) fn calm(&self) -> bool {
        self.lab.place.open_air() && !self.foes()
    }

    /// Indoors, outside any dungeon, with nobody who means harm: a bar, a shop or a home. Nothing is hidden there
    /// and nothing loses its colour.
    pub(super) fn open_room(&self) -> bool {
        !self.lab.place.open_air() && !self.lab.place.dungeon() && !self.foes()
    }

    fn foes(&self) -> bool {
        self.units
            .iter()
            .skip(self.team())
            .any(|u| u.alive() && !u.dormant() && !u.kind.neutral())
    }

    /// Outside a dungeon the party sees twice as far.
    pub(super) fn sight_radius(&self) -> f32 {
        let own = if self.auspex() {
            28. * METRE
        } else if self.campaign.vitae().is_some_and(|v| v.eyes) {
            21. * METRE
        } else {
            14. * METRE
        };
        if self.lab.place.dungeon() {
            own
        } else {
            2. * own
        }
    }
    pub(crate) fn style(&self, r: &mut Running, p: usize) {
        self.lay_marks(r);
        self.outline(r);
        let leaves = self.map.doors.iter().map(|d| (d.lo, d.hi));
        if !r.scene.shutters.iter().copied().eq(leaves.clone()) {
            r.scene.shutters.clear();
            r.scene.shutters.extend(leaves);
            r.scene.horizon = None;
        }
        // A range past every wall, with no corner to hide behind, shows a room whole and keeps the walls before
        // the camera open.
        let whole = self.open_room();
        r.scene.scouting_range = if self.cinematic() || self.startup || self.lab.overview() {
            0.
        } else if whole {
            EVERYWHERE
        } else {
            self.sight_radius()
        };
        r.scene.calm = Some(eased(r.scene.calm, self.calm(), r.scene.real_step_ms));
        if whole {
            r.scene.horizon = None;
        } else if r.scene.scouting_range > 0.
            && !self.units.is_empty()
            && let Some(walls) = r.camera_walls.as_ref()
        {
            let mut eye = self.hero().at;
            eye[2] += 52.;
            if r.scene
                .horizon
                .as_ref()
                .is_none_or(|(prev, _)| (0..3).any(|k| (prev[k] - eye[k]).abs() > 0.5))
            {
                r.scene.horizon = Some((eye, walls.horizon(eye, &r.scene.shutters)));
            }
        }
        for d in &self.campaign.level().fallen {
            if r.scene.remains.contains_key(&d.key) {
                crate::scene3d::show_emerged(r, d.key);
                r.scene.script_things.entry(d.key).or_default().hide_weapon = true;
            }
        }
        // scene_hook rebuilds script_things on each draw, including the first
        // frame after a quickload. Keep the wake override for this body only.
        for u in &self.units {
            if u.start_hidden != 0 && u.engaged && u.alive() {
                crate::scene3d::show_emerged(r, u.key);
            }
        }
        if !self.foreground.is_empty() && !self.units.is_empty() {
            let eye = r.camera.eye();
            let focus = r
                .camera
                .tactical_focus()
                .filter(|_| r.scene.scouting_range > 0.);
            // The one a film take is made for.
            let star = r.camera.on_screen().and_then(|(take, _)| {
                let at = r.world.things.get(take.subject.0 as usize)?.position;
                Some([at[0], at[1], at[2] + 70.])
            });
            let subjects = self
                .units
                .iter()
                .enumerate()
                .filter(|(i, u)| {
                    u.alive()
                        && (*i < self.team()
                            || (focus.is_some()
                                && u.engaged
                                && self.hud.views.visible.get(*i) == Some(&true)))
                })
                .map(|(_, u)| [u.at[0], u.at[1], u.at[2] + 70.])
                .chain(focus)
                .chain(star);
            for &(k, shape) in &self.foreground {
                let t = &r.world.things[k];
                let mut alpha = match shape {
                    Foreground::Column(bounds) => Self::column_alpha(
                        eye,
                        t.position,
                        t.rotation,
                        bounds,
                        r.camera.lens_radius(),
                    ),
                    Foreground::Tree {
                        radius,
                        bottom,
                        top,
                    } if star.is_some() => Self::crown_alpha(eye, t.position, radius, bottom, top),
                    _ => 1.,
                };
                for target in subjects.clone() {
                    alpha = alpha.min(match shape {
                        Foreground::Tree {
                            radius,
                            bottom,
                            top,
                        } => Self::canopy_alpha(eye, target, t.position, radius, bottom, top),
                        Foreground::Lamp => Self::lamp_alpha(eye, target, t.position, 80.),
                        Foreground::Column(bounds) => {
                            Self::prop_alpha(eye, target, t.position, t.rotation, bounds)
                        }
                    });
                    if alpha <= 0. {
                        break;
                    }
                }
                if star.is_some() && matches!(shape, Foreground::Tree { .. }) {
                    // A film shows a tree or leaves it out. Half a tree looks like a fault.
                    alpha = ((alpha - 0.35) / 0.3).clamp(0., 1.);
                }
                *r.scene.intensity.entry(k).or_insert(1.) *= alpha;
            }
        }
        match &self.ally {
            Some(ally) if self.convent_calm() => ally.lay_down(r),
            Some(ally) => ally.style(r),
            None => (),
        }
        let enhanced = self.lit_world();
        // Compare must reproduce the old combat boost. In the enhanced scene
        // engagement never contributes to lighting, including a fallen model.
        if !enhanced {
            for u in self.units.iter().skip(self.team()).filter(|u| u.alive()) {
                r.scene.script_things.entry(u.key).or_default().fill_light =
                    if u.engaged { 126 } else { 77 };
            }
        }
        let shared = enhanced && !self.lab.place.convent();
        // Keep a raised blade out of the other speaker's face during close-ups.
        // Leave the actual gear and attack selection untouched.
        let conversation = self.cinematic() || self.story.in_shot();
        let modern_head = |p| {
            (p == Person::Christof && self.campaign.journey.story.london.mugger)
                .then(|| b"christofModH.nod".to_vec())
        };
        for (u, m) in self
            .units
            .iter()
            .skip(1)
            .zip(self.campaign.party.others.iter())
        {
            let shield = Self::shield_model(&m.bag, r, u.id);
            let t = r.scene.script_things.entry(u.key).or_default();
            t.body = crate::live::thing::BodyDraw::Variant(
                self.campaign.company_model(m.person).to_vec(),
            );
            t.head_variant = modern_head(m.person);
            t.hide_weapon = conversation && !self.story.players.holds(u.key);
            t.shield = shield.filter(|_| !conversation);
            t.light = (m.bag.lit && (!shared || self.lab.place.cave()))
                .then(|| carried_light(true, shared));
            t.fill_light = if shared { 0 } else { 105 };
        }
        let p = if self.team() > 1 { self.hero().key } else { p };
        let shield = Self::shield_model(&self.campaign.bag, r, self.hero().id);
        let t = r.scene.script_things.entry(p).or_default();
        t.fill_light = if shared { 0 } else { 135 };
        let lit = self.campaign.bag.lit;
        t.light = (!shared || self.lab.place.cave()).then(|| carried_light(lit, shared));
        t.body = crate::live::thing::BodyDraw::Variant(self.body().to_vec());
        t.head_variant = modern_head(self.campaign.party.lead);
        t.hide_weapon = conversation && !self.story.players.holds(p);
        t.shield = shield.filter(|_| !conversation);
        self.style_casts(r);
    }
    pub(super) fn range(&self, i: usize) -> f32 {
        distance(self.hero().at, self.units[i].at)
    }
    pub(super) fn reach(&self, who: usize) -> f32 {
        self.attack_range(who, Attack::Strike, self.units[who].attack_weapon()) * METRE
    }
    pub(super) fn can_hit(&self, h: &Handle, who: usize, to: usize, kind: Attack) -> bool {
        if who < self.team() && self.units[to].unseen() {
            return false;
        }
        if who == HERO && self.oath_blocks(to) {
            return false;
        }
        self.reaches(h, who, self.units[who].at, to, kind)
    }
    /// The same from any place, for a body that may not stand there yet.
    fn reaches(&self, h: &Handle, who: usize, at: Pos, to: usize, kind: Attack) -> bool {
        let weapon = self.units[who].attack_weapon();
        self.range_cost(who, kind, weapon, self.gap(at, to))
            .is_some()
            && self.clear_shot(h, who, at, to, kind)
    }
    fn gap(&self, at: Pos, to: usize) -> f32 {
        distance(at, self.units[to].at) / METRE
    }
    /// Whether nothing on the way stops this attack from a given spot.
    pub(super) fn clear_shot(
        &self,
        h: &Handle,
        who: usize,
        at: Pos,
        to: usize,
        kind: Attack,
    ) -> bool {
        let b = self.units[to].at;
        if kind.fire().is_some() || kind.launcher() {
            let tall = |i: usize| self.units[i].kind.height();
            self.obstructions(h, at, tall(who), b, tall(to)) < 4
        } else {
            self.map.sight(h, at, b)
        }
    }
    pub(super) fn stop(&mut self, h: &Handle) {
        self.halt_followers(h);
        self.stop_walker(h);
    }
    fn stop_walker(&mut self, h: &Handle) {
        if let Some(w) = self.walk.take() {
            stand(h, self.units[w.who].id);
        }
    }
    // Choose a reachable point on the edge of melee range when another
    // combatant is already there. A narrow passage may have room for just one.
    pub(super) fn approach(
        &self,
        h: &Handle,
        tree: &nav::Tree,
        who: usize,
        goal: Goal,
    ) -> Option<Vec<Pos>> {
        let (to, reach) = match goal {
            Goal::Strike(i, k) => {
                let weapon = self.units[who].attack_weapon();
                (i, self.attack_range(who, k, weapon) * METRE)
            }
            Goal::Enemy(i) => (i, self.reach(who)),
            _ => return None,
        };
        let centre = self.units[to].at;
        if self.phase == Phase::Explore
            || (self.map.sight(h, self.units[who].at, centre)
                && !self.units.iter().enumerate().any(|(i, a)| {
                    i != who && i != to && a.alive() && distance(centre, a.at) < reach + 51.
                }))
        {
            return None;
        }
        self.melee_route(h, tree, self.units[who].at, Some(who), to, reach)
    }

    pub(super) fn melee_route(
        &self,
        h: &Handle,
        tree: &nav::Tree,
        from: Pos,
        who: Option<usize>,
        to: usize,
        reach: f32,
    ) -> Option<Vec<Pos>> {
        let centre = self.units[to].at;
        let angle = (from[1] - centre[1]).atan2(from[0] - centre[0]);
        let mut best = None;
        let mut cost = f32::INFINITY;
        for n in 0i32..24 {
            let rot = (n + 1) / 2 * if n % 2 == 0 { 1 } else { -1 };
            let (s, c) = (angle + rot as f32 * std::f32::consts::TAU / 24.).sin_cos();
            let raw = [
                centre[0] + c * (reach - 3.),
                centre[1] + s * (reach - 3.),
                centre[2],
            ];
            let (_, p) = self.map.locate(raw);
            if distance(p, raw) > 22.
                || distance(p, centre) > reach - 0.1
                || !self.map.sight(h, p, centre)
            {
                continue;
            }
            let clearance = self
                .units
                .iter()
                .enumerate()
                .filter(|(i, a)| Some(*i) != who && *i != to && a.alive())
                .map(|(_, a)| distance(p, a.at))
                .fold(51., f32::min);
            if clearance < 30. {
                continue;
            }
            let Some(route) = self.map.route(tree, from, p) else {
                continue;
            };
            let len = nav::length(from, &route);
            if len > distance(from, centre) + 180. {
                continue;
            }
            let score = len + 8. * (51. - clearance);
            if score < cost {
                best = Some(route);
                cost = score;
            }
            if clearance >= 51. && n == 0 {
                break;
            }
        }
        best
    }
    /// The way this walker would take, without a step. The preview and the walk
    /// both ask here.
    pub(super) fn way(&self, h: &Handle, who: usize, to: Pos, goal: Goal) -> Option<Way> {
        let at = self.units[who].at;
        if who == HERO && !self.movable() || self.stamina() <= 0.5 {
            return None;
        }
        let tree = match goal {
            Goal::Climb => self.map.climbing_tree(at),
            _ => self.map.tree(at),
        };
        let route = self
            .approach(h, &tree, who, goal)
            .or_else(|| self.map.route(&tree, at, to))?;
        let held = (who == HERO && self.phase != Phase::Explore)
            .then(|| self.barred(at, &route, goal))
            .flatten();
        Some(match held {
            Some((i, short)) => Way {
                route: short,
                goal: Goal::Ground,
                held: Some(i),
            },
            None => Way {
                route,
                goal,
                held: None,
            },
        })
    }

    /// Where that way ends and how long it is, told by the walker's own steps.
    pub(super) fn foresee(&self, h: &Handle, who: usize, way: &Way) -> (Pos, f32) {
        let mut stride = Stride::new(self.units[who].at, 0., self.pace(who, way.goal));
        stride.credit = f64::INFINITY;
        let mut w = Walk {
            who,
            paused: false,
            route: way.route.clone().into(),
            left: self.stamina(),
            begun: self.units[who].condition.moved,
            goal: way.goal,
            stride,
            tow: None,
            then: None,
        };
        loop {
            let (at, _) = w.walk_sample();
            if w.route.is_empty() || w.left <= 0.5 || self.reached_opponent(h, &w, at) {
                return (at, w.stride.moved);
            }
            if w.stride.until_alarm <= 0.001 {
                w.stride.next_alarm();
            }
        }
    }

    pub(super) fn walk_to(&mut self, h: &Handle, who: usize, to: Pos, goal: Goal) -> bool {
        let Some(way) = self.way(h, who, to, goal) else {
            return false;
        };
        if let Some(i) = way.held {
            self.target = Some(i);
            self.note = self.in_the_way(i);
        }
        self.set_out(h, who, way.route, way.goal)
    }

    /// Units a walker covers in a second.
    pub(super) fn pace(&self, who: usize, goal: Goal) -> f32 {
        let share = if goal == Goal::Climb {
            0.37
        } else if self.rules.sneaking {
            0.64
        } else {
            1.
        };
        share * self.full_pace(who)
    }
    fn full_pace(&self, who: usize) -> f32 {
        STEP / self.units[who].f.mods.speed_divisor.max(1) as f32
    }

    /// The hero's way into reach of this foe, as far as it can be told without
    /// looking at the ground: straight on, up to the place where a walker
    /// stops. Nothing once the foe is in reach, or when this turn's movement
    /// does not get there. Nobody sneaks once the fight has begun.
    pub(super) fn walk_ahead(&self, to: usize, reach: f32) -> f32 {
        let gap = self.range(to);
        let (way, left) = (gap - (reach - 3.), self.allowance());
        if gap <= reach || gap - reach > left {
            return 0.;
        }
        Stride::probed(way, self.full_pace(HERO)).min(left)
    }

    /// The movement that a blow of the hero can count on. Before a fight it is
    /// what his first turn will bring.
    fn allowance(&self) -> f32 {
        if self.phase == Phase::Explore {
            let mut c = self.hero().condition.clone();
            c.travel_budget(self.walk_metres(HERO), false)
        } else {
            self.remaining
        }
    }

    /// A fight can be opened from any distance, but the first blow cannot
    /// always follow at once.
    pub(super) fn far_opening(&self, kind: Attack, to: usize, reach: f32) -> Option<&'static str> {
        let far = self.phase == Phase::Explore
            && !kind.ranged()
            && self.range(to) - reach * METRE > self.allowance();
        far.then_some("Too far to reach in the first turn. It only closes the distance.")
    }

    /// Where that way ends. Without a walk it is where the hero stands.
    pub(super) fn arrival(&self, to: usize, reach: f32) -> Pos {
        let (at, way) = (self.hero().at, self.walk_ahead(to, reach));
        if way == 0. {
            at
        } else {
            nav::mix(at, self.units[to].at, (way / self.range(to)).min(1.))
        }
    }

    /// Where the hero in control strikes this foe from. It is the walk that the
    /// command would bring with it, without taking a step. `None` if he does
    /// not get there. `tree` starts at his feet.
    pub(super) fn strikes_from(
        &self,
        h: &Handle,
        tree: &nav::Tree,
        to: usize,
        kind: Attack,
    ) -> Option<Pos> {
        let at = self.hero().at;
        if self.reaches(h, HERO, at, to, kind) {
            return Some(at);
        }
        let far = self.gap(at, to) - self.attack_range(HERO, kind, self.hero().attack_weapon());
        let left = self.stamina();
        if kind.ranged() || !self.movable() || left <= 0.5 || far * METRE > left {
            return None;
        }
        let goal = Goal::Strike(to, kind);
        let route = self
            .approach(h, tree, HERO, goal)
            .or_else(|| self.map.route(tree, at, self.units[to].at))?;
        if self.barred(at, &route, goal).is_some() {
            return None;
        }
        let mut w = Walk {
            who: HERO,
            paused: false,
            route: route.into(),
            left,
            begun: self.units[HERO].condition.moved,
            goal,
            stride: Stride::new(at, 0., self.pace(HERO, goal)),
            tow: None,
            then: None,
        };
        w.stride.credit = f64::INFINITY;
        let end = loop {
            if self.map.imminent(w.stride.anchor, &w.route).is_some() {
                return None;
            }
            let (at, _) = w.walk_sample();
            if w.route.is_empty() || w.left <= 0.5 || self.reached_opponent(h, &w, at) {
                break at;
            }
            if w.stride.until_alarm <= 0.001 {
                w.stride.next_alarm();
            }
        };
        self.reaches(h, HERO, end, to, kind).then_some(end)
    }

    /// Movement left for a walk.
    pub(super) fn stamina(&self) -> f32 {
        if self.phase == Phase::Explore && !self.rules.stepping {
            f32::INFINITY
        } else {
            self.remaining
        }
    }

    /// Start along a way that is already known.
    pub(super) fn set_out(&mut self, h: &Handle, who: usize, route: Vec<Pos>, goal: Goal) -> bool {
        let (route, tow) = self.tow(h, who, route);
        if tow.is_some() {
            self.leash();
        }
        let (at, left) = (self.units[who].at, self.stamina());
        if left <= 0.5 || route.last().is_none_or(|&b| distance(at, b) < 0.25) {
            return false;
        }
        // Whoever would die of a walk walks only to save itself.
        if goal != Goal::Flee && self.stays_put(who) {
            return false;
        }
        self.stop_walker(h);
        if who == HERO {
            self.aim = None;
            self.formation_held = false;
        }
        travel(
            h,
            &self.units[who],
            goal == Goal::Climb || self.rules.sneaking,
        );
        let speed = self.pace(who, goal);
        self.walk = Some(Walk {
            who,
            paused: false,
            route: route.into(),
            left,
            goal,
            begun: self.units[who].condition.moved,
            stride: Stride::new(at, self.units[who].condition.moved, speed),
            tow,
            then: None,
        });
        true
    }

    fn reached_opponent(&self, h: &Handle, w: &Walk, at: Pos) -> bool {
        let (to, kind) = match w.goal {
            Goal::Enemy(i) => (i, Attack::Strike),
            Goal::Strike(i, a) => (i, a),
            _ => return false,
        };
        let reach = self.attack_range(w.who, kind, self.units[w.who].attack_weapon()) * METRE;
        let target = self.units[to].at;
        // A shooter walks on until the lane is open.
        if distance(at, target) >= reach - 3. || !self.clear_shot(h, w.who, at, to, kind) {
            return false;
        }
        let crowded = w.route.back().is_some_and(|&p| distance(p, target) > 1.)
            && self
                .units
                .iter()
                .enumerate()
                .any(|(i, a)| i != w.who && i != to && a.alive() && distance(a.at, at) <= 48.);
        !crowded
    }

    fn place_walker(&mut self, h: &Handle, w: &Walk, at: Pos, partial: f32) {
        if w.who == HERO && !self.map.triggers.is_empty() {
            self.cross_gate_trigger(h, self.hero().at, at);
        }
        let u = &mut self.units[w.who];
        let c = &mut u.condition;
        c.face(w.stride.start, at);
        c.moved = w.stride.moved + partial;
        if self
            .aim
            .is_some_and(|(to, _)| to == w.who && c.moved > METRE * 7.)
        {
            self.aim = None;
        }
        if u.at != at {
            CombatWorld::face(h, u.id, at);
            h.on(u.id, |r, i, _| place(r, i, at));
            u.at = at;
        }
        if self.phase != Phase::Explore || self.rules.stepping {
            self.remaining = (w.left - partial).max(0.);
        }
        if let Some(t) = &w.tow {
            self.drag(h, t, w.stride.moved + partial);
        }
    }

    pub(super) fn walk_tick(&mut self, h: &Handle, dt: u32) {
        let mut w = self.walk.take().unwrap();
        let who = w.who;
        let id = self.units[who].id;
        w.stride.elapse(dt);
        let at = loop {
            if let Some(door) = self.map.imminent(w.stride.anchor, &w.route) {
                if door.access == doors::Access::Approach && door.moving == 0 {
                    self.open_handle(h, door.handle);
                }
                if door.moving > 0 || door.access == doors::Access::Approach {
                    if !w.paused {
                        stand(h, id);
                        w.paused = true;
                    }
                    w.stride.credit = 0.;
                    self.walk = Some(w);
                } else {
                    stand(h, id);
                    self.note = "Sealed passage".into();
                    if !self.relic_walked(h, who, w.begun) && who != HERO {
                        self.end_turn();
                    }
                }
                return;
            }
            if w.paused {
                travel(
                    h,
                    &self.units[who],
                    w.goal == Goal::Climb || self.rules.sneaking,
                );
                w.paused = false;
            }
            let (at, partial) = w.walk_sample();
            if let Some(part) = partial {
                self.place_walker(h, &w, at, part);
                self.walk = Some(w);
                return;
            }
            let done = w.route.is_empty() || w.left <= 0.5 || self.reached_opponent(h, &w, at);
            if !done && w.stride.until_alarm > 0.001 {
                continue;
            }
            self.place_walker(h, &w, at, 0.);
            if who == HERO && self.detect(h) {
                stand(h, id);
                self.relic_walked(h, who, w.begun);
                return;
            }
            if done {
                break at;
            }
            w.stride.next_alarm();
        };
        self.tempo.spare = w.stride.unused();
        stand(h, id);
        self.units[who].cell = self.map.locate(at).0;
        if self.phase != Phase::Explore {
            self.sample_cover(h);
        }
        if self.relic_walked(h, who, w.begun) {
            return;
        }
        if w.goal == Goal::Circle {
            self.finish_circle(h);
        } else if w.goal == Goal::Hold {
            self.finish_hold(h);
        } else if w.goal == Goal::Cover {
            self.take_guard(h, choice::Why::Cover);
        } else if w.goal == Goal::Flee {
            self.finish_flight(h, who);
        } else if w.goal == Goal::Cast {
            self.finish_cast(h, who);
        } else if who != HERO {
            self.enemy_attack(h);
        } else if let Goal::Strike(i, kind) = w.goal {
            if self.phase == Phase::Player && self.target == Some(i) && self.can_hit(h, 0, i, kind)
            {
                match w.then {
                    Some(plan) => self.declare(h, plan),
                    None => self.attack(h, kind),
                }
            } else {
                self.note = "Out of reach   /   Try a ranged attack".into();
            }
        } else if let Goal::Site(i) = w.goal {
            if self.phase == Phase::Explore
                && self.sites[i].used
                && self.sites[i].kind == SiteKind::Mechanism
            {
                // A plate or threshold may fire before the final step.
                self.save(false);
            } else {
                self.use_site(h, i);
            }
        } else if self.phase == Phase::Explore && !self.find_amulet(h, None) {
            self.save(false);
            self.note = if self.rules.stepping && self.remaining < 1. {
                "Movement spent. End turn to advance."
            } else {
                self.campaign.objective()
            }
            .into();
        } else if self.phase == Phase::Player && !self.walked_on() {
            self.note = if self
                .target
                .is_some_and(|to| self.can_hit(h, 0, to, Attack::Strike))
            {
                "In reach"
            } else {
                ""
            }
            .into();
        }
    }

    // SIM4_Main owns a separate locket region on the upper route. A
    // click on the exit can stop just short of it because of use range.
    fn find_amulet(&mut self, h: &Handle, exit: Option<usize>) -> bool {
        let c = &self.campaign;
        if c.city() || c.floor != 3 || !c.done() || c.journey.saint_jude {
            return false;
        }
        let at = self.hero().at;
        if exit.is_none()
            && !h
                .run(|r, _| {
                    r.world.things.get(39).is_some_and(|t| {
                        let p = t.position;
                        (at[0] - p[0]).abs() <= 212.
                            && (at[1] - p[1]).abs() <= 56.
                            && (at[2] - p[2]).abs() <= 42.
                    })
                })
                .unwrap_or(false)
        {
            return false;
        }
        self.story.mine_exit = exit;
        self.start_talk(h, prague::dialogue::Cue::SaintJude);
        true
    }

    pub(super) fn available(&self, s: &Site) -> bool {
        if s.used || self.map.flood(s.cell) {
            return false;
        }
        match s.kind {
            SiteKind::Gate {
                shortcut: Some(i), ..
            } if self.campaign.floor == 1 => {
                self.campaign.shortcuts[i] || i == 1 && self.campaign.done()
            }
            SiteKind::Gate {
                shortcut: Some(1), ..
            } if self.campaign.floor == 3 => self.campaign.done(),
            SiteKind::Gate { to: 3, .. } if self.campaign.floor == 2 => self.campaign.lever,
            _ => true,
        }
    }
    pub(super) fn nearby(&self) -> Option<usize> {
        self.sites
            .iter()
            .enumerate()
            .filter(|(_, s)| self.available(s) && distance(self.hero().at, s.at) <= USE)
            .min_by_key(|(_, s)| distance(self.hero().at, s.at) as i32)
            .map(|(i, _)| i)
    }
    pub(super) fn use_site(&mut self, h: &Handle, i: usize) {
        if let Some(why) = self.site_reason(i) {
            self.note = why;
            return;
        }
        if let Some(dest) = self.site_way(h, i) {
            let label = self.sites[i].name;
            self.note = if self.walk_to(h, HERO, dest, Goal::Site(i)) {
                // The mark on the ground says it on the new screen.
                if self.new_screen() {
                    String::new()
                } else {
                    format!("Approaching {label}")
                }
            } else {
                self.no_route().into()
            };
            return;
        }
        if self.in_shadow() {
            self.units[HERO].condition.powers.hidden = false;
            self.rules.sneaking = false;
            self.trace("Unseen Presence ends on interaction.".into());
        }
        let s = &self.sites[i];
        match s.kind {
            SiteKind::Prague(v) => {
                self.visit(h, i, v);
                return;
            }
            SiteKind::Mechanism => {
                if self
                    .map
                    .triggers
                    .iter()
                    .any(|(trigger, requires)| trigger.handle == s.key && requires.is_some())
                {
                    self.cross_gate_trigger(h, self.hero().at, self.hero().at);
                    if !self.sites[i].used {
                        self.note = "Enter through the first gate.".into();
                        return;
                    }
                } else {
                    self.open_handle(h, s.key);
                }
                self.note = "Passage open".into();
                self.save(false);
                return;
            }
            SiteKind::Lever => {
                self.campaign.lever = true;
                self.campaign.willpower = (self.campaign.willpower + 2).min(6);
                self.units[0].acted = self.rules.stepping;
                self.sites[i].used = true;
                self.map.flooded = false;
                self.free_wheel(h);
                self.message("The wheel turns. The west crossing is open.");
            }
            SiteKind::Gate {
                to,
                arrival,
                shortcut,
            } => {
                if self.campaign.floor == 3 && shortcut == Some(1) && self.find_amulet(h, Some(i)) {
                    return;
                }
                let mut next = self.snapshot();
                next.floor = to;
                next.at = arrival;
                if let Some(k) = shortcut {
                    next.shortcuts[k] = true;
                }
                self.reload = Some(next);
                return;
            }
            SiteKind::Loot
                if self
                    .map
                    .pickups
                    .get(&s.key)
                    .is_some_and(|p| p.document.is_some()) =>
            {
                let p = &self.map.pickups[&s.key];
                let cue = prague::dialogue::Cue::Document(p.document.unwrap());
                self.campaign.searched.insert(p.id.clone(), Vec::new());
                CombatWorld::remove(h, s.id);
                let label = s.name;
                self.sites[i].used = true;
                self.log(format!("Read   /   {label}"));
                self.units[0].acted = self.rules.stepping;
                self.save(false);
                self.start_talk(h, cue);
                return;
            }
            SiteKind::Loot | SiteKind::Dropped => {
                self.hud.loot_page = 0;
                self.shelf.open(i);
                self.panel = Panel::Loot(i);
                if !s.container && self.new_screen() {
                    self.pick_up(h, i);
                } else if !s.container {
                    self.take_loot(h, None);
                }
                return;
            }
        }
        self.save(false);
    }
    pub(super) fn take_loot(&mut self, h: &Handle, choice: Option<Item>) {
        let Panel::Loot(i) = self.panel else { return };
        let s = &mut self.sites[i];
        if s.used || self.phase != Phase::Explore {
            return;
        }
        if s.kind == SiteKind::Dropped {
            self.take_dropped(h, i, choice);
            return;
        }
        let id = self.map.pickups.get(&s.key).map(|p| &p.id);
        let source = self.campaign.pickup_source(id.map(String::as_str), s.key);
        let mut notes = Vec::new();
        s.loot.retain(|&(item, n)| {
            if choice.is_some_and(|wanted| wanted != item) {
                return true;
            }
            if self.campaign.bag.count(item).checked_add(n).is_none() {
                return true;
            }
            self.campaign.receive(&source, item, n);
            self.campaign
                .note_looted(id.map(String::as_str), s.key, item);
            notes.push(format!("{} x{n}", item.name()));
            false
        });
        if notes.is_empty() {
            return;
        }
        let left: Vec<Item> = s.loot.iter().map(|&(item, _)| item).collect();
        self.campaign
            .note_visit(id.map(String::as_str), s.key, &left);
        if left.is_empty() {
            let stays = id.is_some_and(|id| relics::stays(id));
            if !salvage::empty_container(h, s.id, false) && !stays {
                CombatWorld::remove(h, s.id);
            }
            s.used = true;
            self.panel = Panel::World;
        }
        let found = if id.is_some() && !relics::labelled(s.name) {
            format!("Found {}   /   {}", s.name, notes.join(", "))
        } else {
            format!("Found  {}", notes.join(", "))
        };
        self.message(found);
        self.hear(choice.map_or(Heard::Many, |i| Heard::Pick(Stuff::of(i))));
        self.units[0].acted = self.rules.stepping;
        self.auto_store(h);
        self.save(false);
    }
    pub(super) fn supply_route(&self, gear_only: bool) -> Option<usize> {
        let at = self.hero().at;
        let tree = self.map.tree(at);
        self.sites
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.kind == SiteKind::Loot && self.available(s) && tree.cost[s.cell] != u32::MAX
            })
            .filter(|(_, s)| !gear_only || s.loot.iter().any(|(i, _)| i.slot().is_some()))
            .min_by_key(|(_, s)| {
                (
                    !s.loot.iter().any(|(i, _)| i.slot().is_some()),
                    !s.container,
                    tree.cost[s.cell] + distance(at, s.at) as u32 / 4,
                )
            })
            .map(|(i, _)| i)
    }
    // The tracker, compass and map share the same objective. Use ordinary
    // movement and site interactions so patrols can interrupt the journey.
    pub(super) fn objective_target(&self) -> Option<(Action, Pos, &'static str)> {
        let c = &self.campaign;
        if c.city() {
            return self.street_goal();
        }
        let key = match (c.floor, c.done(), c.lever) {
            (1, true, _) if c.returning() => return self.street_goal(),
            (1, true, _) => return None,
            (1, _, _) => 30,
            (2, true, _) => 17,
            (2, _, false) => 3,
            (2, _, true) => 16,
            (3, true, _) => 31,
            (3, false, _)
                if self.sites.iter().any(|s| {
                    s.key == 35 && !s.used && s.loot.iter().any(|(i, _)| *i == Item::Blessed)
                }) =>
            {
                35
            }
            _ => {
                return self
                    .units
                    .iter()
                    .enumerate()
                    .find(|(_, u)| u.alive() && u.kind == Kind::Ahzra)
                    .map(|(i, u)| (Action::Target(i), u.at, "Ahzra"));
            }
        };
        self.sites
            .iter()
            .enumerate()
            .find(|(_, s)| s.key == key && self.available(s))
            .map(|(i, s)| {
                (
                    Action::Site(i),
                    s.at,
                    if c.floor == 3 && key == 35 {
                        "Crypt chest"
                    } else {
                        s.name
                    },
                )
            })
    }

    pub(super) fn follow_objective(&mut self, h: &Handle) {
        if self.phase != Phase::Explore || !self.action_free() {
            self.note = "Finish your turn before setting a route.".into();
            return;
        }
        self.panel = Panel::World;
        self.armed = None;
        self.hud.anchor = None;
        self.hud.detached = false;
        match self.objective_target() {
            Some((Action::Site(i), _, _)) => self.use_site(h, i),
            Some((Action::Target(i), at, _))
                if self.campaign.city()
                    && i >= self.team()
                    && self.units.get(i).is_some_and(Unit::alive) =>
            {
                if self.detect(h) {
                    return;
                }
                self.note = format!("Approaching {}. Right-click to stop.", self.units[i].name());
                if !self.walk_to(h, HERO, at, Goal::Enemy(i)) {
                    self.note = "There is no way to this foe.".into();
                }
            }
            Some((Action::Target(_), _, _)) => self.guide(h),
            _ if self.campaign.mine_results() => self.panel = Panel::Victory,
            _ => self.note = "Check the map for another passage.".into(),
        }
    }
    /// Scout follows reachable enemies, then the wheel or descent. The player
    /// can always choose a different room, cache or exit on the map.
    pub(super) fn guide(&mut self, h: &Handle) {
        if self.phase == Phase::Player {
            let Some(to) = self.target else { return };
            if self.can_hit(h, HERO, to, Attack::Strike) && self.range(to) <= self.reach(HERO) {
                self.note = "Already in striking range.".into();
                return;
            }
            if !self.walk_to(h, HERO, self.units[to].at, Goal::Enemy(to)) {
                self.note = self.walk_reason();
            }
            return;
        }
        if (self.campaign.city() || (self.campaign.floor == 1 && self.campaign.returning()))
            && let Some((Action::Site(i), _, _)) = self.street_goal()
        {
            self.use_site(h, i);
            return;
        }
        let at = self.hero().at;
        let tree = self.map.tree(at);
        let to = self
            .units
            .iter()
            .enumerate()
            .skip(self.team())
            .filter(|(_, u)| u.alive() && tree.cost[u.cell] != u32::MAX)
            .min_by_key(|(_, u)| tree.cost[u.cell] + distance(at, u.at) as u32 / 4)
            .map(|(i, _)| i);
        if let Some(i) = to {
            if self.detect(h) {
                return;
            }
            self.note = format!("Approaching {}. Right-click to stop.", self.units[i].name());
            if !self.walk_to(h, HERO, self.units[i].at, Goal::Enemy(i)) {
                self.note = "There is no way to this foe.".into();
            }
            return;
        }
        // City site keys can overlap with the mine lifts and wheel.
        if self.campaign.city() {
            self.note = "Check the map for another passage.".into();
            return;
        }
        let goal = match self.campaign.floor {
            1 if !self.campaign.done() => 30,
            2 if !self.campaign.lever => 3,
            2 => 16,
            3 if self.campaign.done() => 31,
            _ => usize::MAX,
        };
        if let Some(i) = self.sites.iter().position(|s| s.key == goal) {
            self.use_site(h, i);
        } else if self.campaign.mine_results() {
            self.panel = Panel::Victory;
        } else {
            self.note = "Check the map for another passage.".into();
        }
    }
}
#[cfg(test)]
mod calm_tests {
    use super::*;
    use crate::scene3d::atmosphere::Place;

    fn outside(place: Place, foes: &[Kind]) -> Gate {
        let mut g = Gate::new(1, Campaign::default(), None);
        g.lab.place = place;
        for id in 0..g.team() as i32 {
            g.units
                .push(Unit::new(id, id as usize, Kind::Christof, [0.; 3], 0));
        }
        for (i, &kind) in foes.iter().enumerate() {
            let key = g.units.len();
            g.units
                .push(Unit::new(100 + i as i32, key, kind, [900., 0., 0.], 0));
        }
        g
    }

    #[test]
    fn only_a_place_under_the_open_sky_without_enemies_is_calm() {
        assert!(outside(Place::OldTown, &[]).calm());
        assert!(outside(Place::Lane, &[Kind::Knight]).calm());
        assert!(!outside(Place::OldTown, &[Kind::Knight, Kind::Szlachta]).calm());
        for indoors in [Place::Inn, Place::Deep, Place::Smithy, Place::Convent] {
            assert!(!outside(indoors, &[]).calm());
        }
        // Stephansdom and the Tower of London are open to the sky in places and stay halls all the same.
        for (map, calm) in [("v1_innr", true), ("v1_ste1", false), ("l1_tol1", false)] {
            let place = Place::named_level(map).unwrap();
            assert_eq!(outside(place, &[]).calm(), calm, "{map}");
        }
    }

    #[test]
    fn a_room_without_enemies_is_shown_whole_and_a_dungeon_keeps_its_cover() {
        for room in [Place::Inn, Place::Smithy, Place::Convent, Place::Shop] {
            assert!(outside(room, &[]).open_room());
            assert!(outside(room, &[Kind::Knight]).open_room());
            assert!(!outside(room, &[Kind::Szlachta]).open_room());
        }
        for dungeon in [Place::Upper, Place::Deep, Place::Crypt, Place::Catacombs] {
            assert!(!outside(dungeon, &[]).open_room());
        }
        for (map, dungeon) in [
            ("p1_jos1", true),
            ("v1_ste1", true),
            ("l1_soc1", true),
            ("p1_havn", false),
            ("v1_frog", false),
        ] {
            let place = Place::named_level(map).unwrap();
            assert_eq!(outside(place, &[]).open_room(), !dungeon, "{map}");
        }
        assert!(!outside(Place::OldTown, &[]).open_room());
    }

    #[test]
    fn the_party_sees_twice_as_far_outside_a_dungeon() {
        let deep = outside(Place::Deep, &[]).sight_radius();
        assert_eq!(outside(Place::Inn, &[]).sight_radius(), 2. * deep);
        assert_eq!(outside(Place::OldTown, &[]).sight_radius(), 2. * deep);
    }

    #[test]
    fn an_ambush_shows_nothing_until_it_rises_and_a_won_fight_brings_the_calm_back() {
        let mut g = outside(Place::OldTown, &[Kind::Szlachta]);
        let foe = g.team();
        g.units[foe].start_hidden = 1;
        assert!(g.calm());
        g.units[foe].engaged = true;
        assert!(!g.calm());
        g.units[foe].f.wounds = g.units[foe].f.health();
        assert!(g.calm());
    }

    #[test]
    fn the_dark_lifts_and_falls_within_a_second_and_a_new_level_starts_as_it_is() {
        assert_eq!(eased(None, true, 16), 1.);
        assert_eq!(eased(None, false, 16), 0.);
        assert_eq!(eased(Some(1.), true, 16), 1.);
        let mut now = 0.;
        for _ in 0..50 {
            let next = eased(Some(now), true, 20);
            assert!(next >= now && next - now < 0.03);
            now = next;
        }
        assert_eq!(now, 1.);
        assert_eq!(eased(Some(1.), false, 5000), 0.);
    }
}
#[cfg(test)]
mod foreground_tests {
    use super::*;

    #[test]
    fn rotatable_column_fades_between_subject_and_eye_only() {
        let opacity = |x, y| {
            Gate::prop_alpha(
                [0., -400., 300.],
                [0., 0., 80.],
                [x, y, 0.],
                [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]],
                [-16., -21., 0., 16., 21., 335.],
            )
        };
        assert_eq!(opacity(0., -160.), 0.);
        assert!((0.2..0.8).contains(&opacity(50., -160.)));
        assert_eq!(opacity(0., 170.), 1.);
        assert_eq!(opacity(0., -560.), 1.);
        assert_eq!(opacity(120., -150.), 1.);
    }

    #[test]
    fn ornament_clears_the_lens_and_recovers_at_a_distance() {
        let opacity = |eye| {
            Gate::column_alpha(
                eye,
                [-64., 1580., -120.],
                [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]],
                [-26., -20., 0., 26., 25., 326.],
                19.,
            )
        };
        // Cathedral II, handing the turn to Wilhem.
        assert_eq!(opacity([-58.32, 1570.29, 210.17]), 0.);
        assert_eq!(opacity([-64., 1580., 244.]), 0.5);
        assert_eq!(opacity([-64., 1580., 266.]), 1.);
        assert_eq!(opacity([35., 1580., 110.]), 1.);
        assert_eq!(opacity([-64., 1490., 110.]), 1.);
        assert_eq!(opacity([-64., 1580., -190.]), 1.);
    }
    #[test]
    fn a_film_lens_among_the_branches_sees_past_them() {
        let opacity = |eye| Gate::crown_alpha(eye, [0.; 3], 235., 0., 960.);
        assert_eq!(opacity([100., 0., 500.]), 0.);
        assert_eq!(opacity([480., 0., 500.]), 1.);
        // Down there stands only the trunk.
        assert_eq!(opacity([60., 0., 60.]), 1.);
    }
    #[test]
    fn a_branch_in_front_fades_but_a_tree_behind_the_party_stays_solid() {
        let on_line =
            |root| Gate::canopy_alpha([0., -380., 545.], [0., 0., 80.], root, 235., 0., 960.);
        assert_eq!(on_line([0., -300., 0.]), 0.);
        assert_eq!(on_line([0., 300., 0.]), 1.);
        assert_eq!(on_line([410., -300., 0.]), 1.);
        assert_eq!(on_line([0., -300., 550.]), 1.);
        assert!((0.1..0.9).contains(&on_line([227., -300., 0.])));
    }
}
