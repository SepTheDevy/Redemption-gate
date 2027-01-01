//! The walk polygons under a moving prop never change. Cut the actual doorway
//! out of those polygons while its leaf is closed. Use the same volume for
//! visibility, combat, and the map. A normal door swings on approach. A sealed
//! door requires its switch or story event, even on a previously queued route.
use super::*;
use vtm_game::world::{World, thing::Origin};

const TRAVEL: u32 = 360;
const REACH: f32 = 110.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Access {
    Approach,
    Switch,
    /// Shortcut released by crossing the room beyond the entrance.
    Return,
    Quest,
    Story,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Leaf {
    pub key: usize,
    pub handle: usize,
    pub access: Access,
    pub pivot: bool,
    pub lo: Pos,
    pub hi: Pos,
    pub moving: u32,
}
impl Leaf {
    /// Once the door starts opening a walker can queue a route through it.
    /// The physical slab remains in place until the last frame. Walkers wait
    /// short of it in walk_tick, just as they do for a door on approach.
    pub(super) fn admits_route(self) -> bool {
        self.access == Access::Approach || self.moving != 0
    }

    fn new(world: &World, key: usize, handle: usize, access: Access, pivot: bool) -> Option<Self> {
        let thing = world.things.get(key)?;
        let rec = crate::game::scene_record(world, thing)?;
        let bounds = rec.mesh.as_ref()?.bounds;
        let lo = std::array::from_fn(|i| thing.position[i] + bounds[i]);
        let hi = std::array::from_fn(|i| thing.position[i] + bounds[i + 3]);
        if (0..3).any(|i| !lo[i].is_finite() || !hi[i].is_finite() || lo[i] >= hi[i]) {
            return None;
        }
        Some(Self {
            key,
            handle,
            access,
            pivot,
            lo,
            hi,
            moving: 0,
        })
    }
    // Segment / closed slab. Preserve height to avoid locking an unrelated
    // floor directly above the door. A link ending inside counts as contact.
    pub fn hit(&self, a: Pos, b: Pos) -> Option<f32> {
        let mut enter = 0.0_f32;
        let mut leave = 1.0_f32;
        for i in 0..3 {
            let v = b[i] - a[i];
            if v.abs() < 0.0001 {
                if a[i] < self.lo[i] || a[i] > self.hi[i] {
                    return None;
                }
            } else {
                let p = (self.lo[i] - a[i]) / v;
                let q = (self.hi[i] - a[i]) / v;
                enter = enter.max(p.min(q));
                leave = leave.min(p.max(q));
                if enter > leave {
                    return None;
                }
            }
        }
        Some(enter)
    }
    fn ahead(&self, mut a: Pos, route: &VecDeque<Pos>) -> Option<f32> {
        let mut total = 0.;
        for &b in route {
            let d = distance(a, b);
            if let Some(t) = self.hit(waist(a), waist(b)) {
                return Some(total + d * t);
            }
            total += d;
            if total > REACH {
                return None;
            }
            a = b;
        }
        None
    }
}
fn waist(mut p: Pos) -> Pos {
    p[2] += 36.;
    p
}

/// NSD references are relative to the owning scene. Level thing 11 and
/// location thing 11 can both be present in the same room.
pub(super) fn linked(world: &World, key: usize, slot: usize) -> Option<usize> {
    use vtm_formats::world::nsd::ParamValue;
    let owner = world.things.get(key)?;
    let rec = crate::game::scene_record(world, owner)?;
    let p = rec.params.get(slot)?;
    let ParamValue::Word(index) = p.value else {
        return None;
    };
    if !matches!(p.ty, 3 | 4 | 5 | 8 | 9 | 10 | 11) {
        return None;
    }
    world.things.iter().position(|t| {
        matches!(
            (t.origin, owner.origin),
            (Origin::LevelScene, Origin::LevelScene)
                | (Origin::LocationScene, Origin::LocationScene)
        ) && matches!(t.scene_key(),vtm_game::world::thing::Key::Scene{index:k,..} if *k==index)
    })
}

pub(super) fn leaves(world: &World, room: prague::Room, floor: u8) -> Vec<Leaf> {
    use Access::*;
    let mut list = Vec::new();
    let mut add = |key, handle, access, pivot| {
        if let Some(leaf) = Leaf::new(world, key, handle, access, pivot) {
            list.push(leaf);
        }
    };
    if room == prague::Room::Mines {
        match floor {
            1 => {
                add(120, 3, Story, false);
                add(162, 5, Story, false);
            }
            3 => add(40, 31, Story, false),
            _ => {}
        }
        return list;
    }
    let prague::Room::Place(n) = room else {
        return list;
    };
    for (k, t) in world.things.iter().enumerate() {
        let class = t.class.as_deref().unwrap_or_default();
        match class {
            b"PivotDoor" | b"Door" | b"DoublePivotDoor" | b"DoubleDoor" => {
                let pivot = matches!(class, b"PivotDoor" | b"DoublePivotDoor");
                add(k, k, Approach, pivot);
                if matches!(class, b"DoublePivotDoor" | b"DoubleDoor")
                    && let Some(other) = linked(world, k, if pivot { 2 } else { 1 })
                {
                    add(other, k, Approach, pivot);
                }
            }
            b"DoorSwitchPivot" | b"DoorPivotSwitchPivot" | b"DoorSwitch" | b"SecretDoorSwitch" => {
                let index = if class == b"SecretDoorSwitch" { 1 } else { 2 };
                if let Some(sw) = linked(world, k, index) {
                    // Scripted levers may also advance a conversation, a puzzle,
                    // or a companion's scene. Never invent a second use target.
                    let quest =
                        (n, k) == (52, 409) || chronicle::visits(n).iter().any(|m| m.0 == sw);
                    add(
                        k,
                        sw,
                        if quest { Quest } else { Switch },
                        class == b"DoorPivotSwitchPivot",
                    );
                }
            }
            // The grates themselves have no class. Both references belong to
            // the location's trigger. The pivoting variant commonly names
            // the same door twice, and must only move it once.
            b"TrapCloseRoom" | b"TrapCloseRoom2" => {
                let pivot = class == b"TrapCloseRoom";
                if let Some(first) = linked(world, k, 0) {
                    add(first, first, Switch, pivot);
                    if let Some(other) = linked(world, k, 1)
                        && other != first
                    {
                        add(other, k, Return, pivot);
                    }
                }
            }
            b"SwitchDoubleDoor" => {
                for j in [1, 2] {
                    if let Some(door) = linked(world, k, j) {
                        add(door, k, Switch, true)
                    }
                }
            }
            b"DoorElevator" => {
                for j in [1, 2] {
                    if let Some(door) = linked(world, k, j) {
                        add(door, k, Approach, false)
                    }
                }
            }
            b"MultiPivotDoor" if matches!(n, 106 | 108) => {
                // All eight iris leaves follow the same story flag.
                let first = if n == 106 { 108 } else { 35 };
                for door in first..first + 8 {
                    add(door, k, Quest, true)
                }
            }
            b"GOLD_JosefTunnelsDoor" => add(k, k, Quest, false),
            b"ARC2_Prison" => add(k, 217, Quest, true),
            b"JOS3_15_1_Door" => add(k, k, Quest, true),
            b"STE1_Door3Levers" => add(k, k, Quest, true),
            b"TEU1_22_1_Door" => add(k, 302, Quest, false),
            b"TEU3_22_1_Door" => add(k, k, Quest, false),
            b"VYC3_25_1" => {
                add(k, k, Quest, true);
                add(105, k, Quest, true);
            }
            _ if n == 31 && matches!(k, 174 | 233) => add(k, k, Quest, true),
            _ if n == 44 && matches!(k, 107 | 108) => add(k, 107, Quest, false),
            _ if n == 45 && k == 107 => add(k, k, Quest, false),
            _ if n == 77 && matches!(k, 123 | 124) => add(k, 123, Quest, true),
            _ if n == 99 && k == 176 || n == 102 && k == 53 => add(k, k, Quest, false),
            _ => {}
        }
    }
    list
}

impl nav::Map {
    pub(super) fn ray(&self, h: &Handle, a: Pos, b: Pos) -> bool {
        self.doors.iter().all(|d| d.hit(a, b).is_none()) && AiWorld::line_of_sight(h, a, b)
    }
    pub(super) fn site_clear(&self, h: &Handle, a: Pos, s: &Site) -> bool {
        if (s.kind == SiteKind::Loot || s.container)
            && let Some(p) = self.pickups.get(&s.key)
        {
            return self.ray(h, p.from(a), p.target);
        }
        let (from, to) = (waist(a), waist(s.at));
        self.doors.iter().all(|d| {
            (s.key == d.handle && (s.kind == SiteKind::Mechanism || d.access == Access::Quest))
                || d.hit(from, to).is_none()
        }) && (distance(a, s.at) < 35. || AiWorld::line_of_sight(h, from, to))
    }
    pub(super) fn sight(&self, h: &Handle, a: Pos, b: Pos) -> bool {
        self.ray(h, waist(a), waist(b))
    }
    // Walkers can queue a route through some doors before they open.
    // A witness or a sound must still wait for the leaf to clear.
    pub(super) fn shut_between(&self, a: Pos, b: Pos) -> bool {
        self.doors
            .iter()
            .any(|d| d.hit(waist(a), waist(b)).is_some())
    }
    /// A muffled disturbance on the far side of a single leaf. Do not
    /// turn toward it through another door, a wall or a different floor.
    pub(super) fn through_one_door(&self, h: &Handle, a: Pos, b: Pos) -> bool {
        if (a[2] - b[2]).abs() > METRE {
            return false;
        }
        let (a, b) = (waist(a), waist(b));
        self.doors
            .iter()
            .filter(|d| d.hit(a, b).is_some())
            .take(2)
            .count()
            == 1
            && AiWorld::line_of_sight(h, a, b)
    }
    // A waist-high ray runs into the desks in the Chantry even though
    // the caster can see over them. Keep closed doors solid along the
    // entire floor segment. Try both the prone body and the air directly
    // above it from an eye-height origin, never an offset across a wall.
    pub(super) fn sight_of_body(&self, h: &Handle, a: Pos, b: Pos) -> bool {
        if self.shut_between(a, b) {
            return false;
        }
        let eye = [a[0], a[1], a[2] + 74.];
        // Six metres is measured from the actor to the body, even when
        // necromancy reaches over low furniture. The raised column must
        // also be clear down to the actual body on this floor.
        [10., 36., 74.].into_iter().any(|z| {
            let at = [b[0], b[1], b[2] + z];
            self.ray(h, eye, at) && (z == 10. || self.ray(h, at, [b[0], b[1], b[2] + 10.]))
        })
    }
    /// A camera can pass above a door. Its target cannot cross the closed
    /// threshold. Preserve movement along either side of the door.
    pub(super) fn pan_stop(&self, a: Pos, b: Pos) -> Pos {
        let mut end = b;
        for door in &self.doors {
            let Some(t) = door.hit(waist(a), waist(end)) else {
                continue;
            };
            let k = usize::from(door.hi[1] - door.lo[1] < door.hi[0] - door.lo[0]);
            let delta = end[k] - a[k];
            if delta.abs() < 0.001 {
                continue;
            }
            let axis = if delta > 0. { door.lo[k] } else { door.hi[k] };
            if t == 0. && (a[k] - (door.lo[k] + door.hi[k]) * 0.5) * delta >= 0. {
                continue;
            }
            end[k] = a[k] + delta * ((axis - a[k]) / delta - 2. / delta.abs()).clamp(0., 1.);
        }
        end
    }

    pub(super) fn sealed(&self, a: Pos, b: Pos) -> bool {
        self.doors
            .iter()
            .any(|d| d.access != Access::Approach && d.hit(waist(a), waist(b)).is_some())
    }
    pub(super) fn route_blocked(&self, a: Pos, b: Pos) -> bool {
        self.doors
            .iter()
            .any(|d| !d.admits_route() && d.hit(waist(a), waist(b)).is_some())
    }
    pub(super) fn imminent(&self, at: Pos, route: &VecDeque<Pos>) -> Option<Leaf> {
        self.doors
            .iter()
            .filter_map(|d| {
                let len = d.ahead(at, route)?;
                (len <= if d.access == Access::Approach {
                    REACH
                } else {
                    23.
                })
                .then_some((len, *d))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, d)| d)
    }
}

fn swing(r: &mut Running, key: usize, pivot: bool, instant: bool) -> bool {
    let end = if r.world.things[key].class.as_deref() == Some(b"SecretDoorSwitch") {
        2
    } else {
        1
    };
    let Some(frame) = crate::game::scene_record(&r.world, &r.world.things[key])
        .and_then(|rec| rec.frames.get(end))
        .copied()
    else {
        return false;
    };
    let secs = f64::from(TRAVEL) / 1000.;
    let moved = if pivot && frame.angles != [0.; 3] {
        r.sim.rotate_about(
            key,
            1,
            frame.position.map(f64::from),
            frame.angles.map(f64::from),
            secs,
        )
    } else {
        let d = distance(r.world.things[key].position, frame.position);
        r.sim
            .move_to_frame(key, end as i32, f64::from(d.max(1.)) / secs)
    };
    if moved && instant {
        r.sim.step_thing(key, u64::from(TRAVEL) + 1);
        r.sync_thing_from_sim(key);
    }
    moved
}

impl Campaign {
    fn released(&self, d: &Leaf) -> bool {
        let j = &self.journey;
        let s = &j.story;
        let prague::Room::Place(n) = j.room else {
            return false;
        };
        match n {
            24 => s.tunnels.shortcut,
            31 => {
                if d.key == 233 {
                    s.abbey.open
                } else {
                    s.abbey.unlocked
                }
            }
            33 => s.chantry.prisoners,
            38 => s.floor(38).defeated.contains(&211),
            43 => s.tower.first_open(),
            44 => s.tower.second_open(),
            45 => s.tower.unlocked,
            49 => s.prison.escaped,
            51 => s.prison.amulet,
            52 => s.prison.free,
            73 => s.castle.door,
            77 => s.escaped(),
            85..=88 => s.temple.switches.contains(&(n, d.handle)),
            99 => s.sewer.gate == 3,
            102 => s.sewer.chamber,
            106 => s.iris_open(),
            108 => s.cathedral.memories == u8::MAX,
            _ => false,
        }
    }
}

impl Gate {
    pub(super) fn passage_changing(&self) -> bool {
        self.map
            .doors
            .iter()
            .any(|d| d.moving != 0 || (d.access == Access::Quest && self.campaign.released(d)))
    }
    pub(super) fn update_passages(&mut self, h: &Handle, dt: u32) {
        if !self.passage_changing() {
            return;
        }
        let mut unlock = Vec::new();
        for d in &self.map.doors {
            if d.access == Access::Quest
                && d.moving == 0
                && self.campaign.released(d)
                && !unlock.contains(&d.handle)
            {
                unlock.push(d.handle);
            }
        }
        let count = self.map.doors.len();
        {
            h.run(|r, _| {
                self.finish_doors(r, dt);
                for key in unlock {
                    self.open_leaf(r, key, false);
                }
            });
            if count != self.map.doors.len() {
                self.refresh_controls();
            }
        }
    }
    pub(super) fn prepare_doors(&mut self, r: &mut Running) {
        let c = &self.campaign;
        self.map.doors = leaves(&r.world, c.journey.room, c.floor);
        let mut open = Vec::new();
        for d in &self.map.doors {
            let m = &mut r.sim.things[d.key];
            m.disable_collide = false;
            m.camera_block = true;
            let used = match (d.access, d.handle) {
                (Access::Quest, _) => c.released(d),
                (Access::Story, 3) => c.shortcuts[0],
                (Access::Story, 5 | 31) => c.done(),
                _ => c.level().passages.contains(&d.handle),
            };
            if used {
                open.push(d.handle);
            }
        }
        open.sort_unstable();
        open.dedup();
        for k in open {
            self.open_leaf(r, k, true);
        }
        self.map.triggers.clear();
        for d in &self.map.doors {
            let at_plate = self.campaign.journey.room == prague::Room::Place(31) && d.handle == 2;
            if (at_plate || d.access == Access::Return)
                && let Some(mut region) = Leaf::new(&r.world, d.handle, d.handle, d.access, false)
            {
                // A step can pass right over a paper-thin plate. Test the
                // entire stride, with a small tolerance for the floor height.
                region.lo[2] -= 12.;
                region.hi[2] += 12.;
                let requires = if at_plate {
                    None
                } else {
                    linked(&r.world, d.handle, 0)
                };
                self.map.triggers.push((region, requires));
            }
        }
        self.add_controls(r);
        self.restore_passage(r);
        self.refresh_controls();
    }
    pub(super) fn cross_gate_trigger(&mut self, h: &Handle, from: Pos, to: Pos) {
        let Some(k) = self.map.triggers.iter().find_map(|(region, requires)| {
            (self
                .map
                .doors
                .iter()
                .any(|d| d.handle == region.handle && d.moving == 0)
                && requires.is_none_or(|key| self.campaign.level().passages.contains(&key))
                && region.hit(from, to).is_some())
            .then_some(region.handle)
        }) else {
            return;
        };
        self.open_handle(h, k);
        // Keep the turn-based roster. With no scripted reinforcements to
        // count, crossing into the room releases the return grate.
        self.log(
            if k == 2 {
                "Floor plate pressed. The stair gate rises."
            } else {
                "The return gate rises."
            }
            .into(),
        );
    }

    // Nodes are reachable switch sets. No story lock, key, conversation or
    // encounter is simulated. A solution uses the fewest physical handles.
    fn paths_through_switches(
        &mut self,
        at: Pos,
        mut pending: Vec<(usize, Pos)>,
    ) -> std::collections::BTreeMap<usize, Vec<usize>> {
        use std::collections::{BTreeMap, BTreeSet};
        let mut paths = BTreeMap::new();
        let temple = matches!(self.campaign.journey.room, prague::Room::Place(86..=88));
        let controls = self
            .sites
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                !s.used
                    && self.map.doors.iter().any(|d| {
                        d.handle == s.key
                            && (matches!(d.access, Access::Switch | Access::Return)
                                || (temple && d.access == Access::Quest))
                    })
            })
            .map(|(i, s)| (i, s.key))
            .collect::<Vec<_>>();
        if controls.is_empty() {
            return paths;
        }
        let doors = self.map.doors.clone();
        let mut queue = VecDeque::from([(BTreeSet::new(), Vec::new())]);
        let mut seen = BTreeSet::new();
        while let Some((opened, steps)) = queue.pop_front() {
            if !seen.insert(opened.clone()) {
                continue;
            }
            self.map.doors.retain(|d| !opened.contains(&d.handle));
            let tree = self.map.tree(at);
            pending.retain(|&(i, dest)| {
                if self.map.route(&tree, at, dest).is_none() {
                    return true;
                }
                paths.insert(i, steps.clone());
                false
            });
            if pending.is_empty() {
                break;
            }
            for &(i, key) in &controls {
                let s = &self.sites[i];
                if !opened.contains(&key)
                    // Reaching the far side is a step in the route, not
                    // permission to open a shortcut from its locked side.
                    && !self.map.triggers.iter().any(|(region,first)|region.handle==key &&
                        first.is_some_and(|k|self.map.doors.iter().any(|d|d.handle==k)))
                    && self.map.route(&tree, at, s.stand.unwrap_or(s.at)).is_some()
                {
                    let mut next = opened.clone();
                    next.insert(key);
                    if !seen.contains(&next) {
                        let mut path = steps.clone();
                        path.push(i);
                        queue.push_back((next, path));
                    }
                }
            }
            self.map.doors.clone_from(&doors);
        }
        self.map.doors = doors;
        paths
    }

    // Before moving doors were simulated, characters could save past a
    // one-sided gate without a record of pulling its handle. Only recover
    // controls on the route they already crossed, and only if trapped.
    fn restore_passage(&mut self, r: &mut Running) {
        use prague::Room::Place;
        let c = &self.campaign;
        let Place(n) = c.journey.room else { return };
        if self.units.is_empty()
            || (c.at.is_none() && c.journey.entry == 0)
            || !matches!(n,29..=31|36|51|52|75|77|86..=88|103..=104)
            || !self
                .map
                .doors
                .iter()
                .any(|d| d.access == Access::Switch || (86..=88).contains(&n))
        {
            return;
        }
        let entry = i32::from(n == 77);
        let Some(p) = c.journey.room.point(&r.world, entry) else {
            return;
        };
        let start = self.map.locate(p).1;
        let at = self.hero().at;
        if self
            .paths_through_switches(at, vec![(0, start)])
            .contains_key(&0)
        {
            return;
        }
        let Some(steps) = self.paths_through_switches(start, vec![(0, at)]).remove(&0) else {
            return;
        };
        for i in steps {
            let k = self.sites[i].key;
            if self
                .map
                .doors
                .iter()
                .any(|d| d.handle == k && matches!(d.access, Access::Switch | Access::Return))
            {
                self.campaign.level_mut().passages.push(k);
                self.map.recovered.push((k, Access::Switch));
            } else if (86..=88).contains(&n) && self.campaign.journey.story.temple.passage {
                self.campaign.journey.story.temple.switches.push((n, k));
                self.map.recovered.push((k, Access::Quest));
            } else {
                continue;
            }
            log::info!("Recovered return route in {n} via {k}");
            self.open_leaf(r, k, true);
        }
    }

    // Compare every field of a legacy save, including its recovered handles.
    // Only the specific return path resolved during scene construction qualifies.
    pub(super) fn check_return_path(&self, before: &mut Campaign) -> Result<(), String> {
        for &(k, access) in &self.map.recovered {
            if self.map.doors.iter().any(|d| d.handle == k)
                || !self.sites.iter().any(|s| s.key == k && s.used)
            {
                return Err(format!("Recovered lever {k} is still closed"));
            }
            match (access, before.journey.room) {
                (Access::Switch, _) if !before.level().passages.contains(&k) => {
                    before.level_mut().passages.push(k)
                }
                (Access::Quest, prague::Room::Place(n @ 86..=88))
                    if before.journey.story.temple.passage =>
                {
                    before.journey.story.temple.switches.push((n, k))
                }
                _ => return Err(format!("Unexpected return route via {k}")),
            }
            println!("Verified the previously crossed gate at lever {k}.");
        }
        Ok(())
    }

    // Recompute only on entry or a change to the set of closed leaves.
    pub(super) fn refresh_controls(&mut self) {
        self.map.control_links.clear();
        if self.units.is_empty() || self.map.doors.is_empty() {
            return;
        }
        let targets = self
            .sites
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.used)
            .map(|(i, s)| (i, s.stand.unwrap_or(s.at)))
            .collect();
        let paths = self.paths_through_switches(self.hero().at, targets);
        self.map.control_links = paths
            .into_iter()
            .filter_map(|(i, path)| Some((i, *path.first()?)))
            .collect();
    }
    fn add_controls(&mut self, r: &Running) {
        for d in &self.map.doors {
            if matches!(d.access, Access::Story | Access::Quest)
                || self.sites.iter().any(|s| s.key == d.handle)
            {
                continue;
            }
            let k = d.handle;
            let (cell, at) = self.map.locate(r.world.things[k].position);
            self.sites.push(Site {
                cell,
                at,
                stand: if d.access == Access::Return {
                    Some(at)
                } else {
                    prague::mechanism_stand(self.campaign.journey.room, k)
                        .map(|p| self.map.locate(p).1)
                },
                key: k,
                id: r.guid(k),
                container: false,
                loot: vec![],
                used: false,
                kind: SiteKind::Mechanism,
                name: if d.access == Access::Return {
                    "Cross the gate room"
                } else if d.access == Access::Approach {
                    "Open door"
                } else {
                    match (self.campaign.journey.room, k) {
                        (prague::Room::Place(29), 4) => "Lift the first gate",
                        (prague::Room::Place(29), 3) => "Open the lower passage",
                        (prague::Room::Place(30), 0) => "Altar switch",
                        (prague::Room::Place(31), 2) => "Stair gate plate",
                        (prague::Room::Place(31), 178) => "Raise upper grate",
                        (prague::Room::Place(51), 201 | 213) | (prague::Room::Place(52), 381) => {
                            "Open iron gate"
                        }
                        (prague::Room::Place(87), 278) => "Raise stone gate",
                        (prague::Room::Place(82), 2) => "Hidden wall switch",
                        (prague::Room::Place(77), 39) => "Bookcase button",
                        (prague::Room::Place(75), 113) => "Release the doors",
                        (prague::Room::Place(55), 1) => "Open the chapel",
                        (_, _) if r.world.things[k].tmpl.starts_with("button") => "Press switch",
                        (_, _) if r.world.things[k].tmpl.contains("lever") => "Pull lever",
                        _ => "Raise gate",
                    }
                },
            });
        }
    }
    fn open_leaf(&mut self, r: &mut Running, handle: usize, instant: bool) {
        let mut used = false;
        for d in self
            .map
            .doors
            .iter_mut()
            .filter(|d| d.handle == handle && d.moving == 0)
        {
            if d.access == Access::Story {
                // Both sides of the mine shortcuts have their own rock.
                if self.campaign.floor == 3 && d.key == 40 && !instant {
                    Self::slide_rock(r);
                    self.story.originals.rock = true;
                } else {
                    r.discard_thing(d.key);
                }
            } else {
                if !swing(r, d.key, d.pivot, instant) {
                    r.discard_thing(d.key);
                }
                if d.access != Access::Quest
                    && !instant
                    && !used
                    && !self.campaign.level().passages.contains(&handle)
                {
                    self.campaign.level_mut().passages.push(handle);
                }
                if !used
                    && ((d.access == Access::Switch && d.key != handle)
                        || (d.access == Access::Quest
                            && matches!(
                                self.campaign.journey.room,
                                prague::Room::Place(49 | 52 | 85..=88)
                            )))
                {
                    swing(r, handle, true, instant);
                }
                if let Some(site) = self.sites.iter_mut().find(|s| {
                    s.key == handle
                        && (s.kind == SiteKind::Mechanism
                            || (matches!(self.campaign.journey.room, prague::Room::Place(85..=88))
                                && d.access == Access::Quest))
                }) {
                    site.used = true
                }
            }
            used = true;
            d.moving = if instant || (d.access == Access::Story && d.key != 40) {
                1
            } else {
                TRAVEL
            };
        }
        if used && handle == 0 && self.campaign.journey.room == prague::Room::Place(30) {
            for s in &mut self.sites {
                if matches!(s.key, 249 | 258) && s.kind == SiteKind::Loot {
                    r.gone[s.key] = false;
                    s.used = false;
                }
            }
        }
        if used
            && self.campaign.journey.room == prague::Room::Place(38)
            && handle == 212
            && let Some(relic) = self.sites.iter_mut().find(|s| s.key == 209)
        {
            relic.stand = None;
        }
        if instant || self.campaign.journey.room == prague::Room::Mines {
            self.finish_doors(r, 1);
        }
    }
    pub(super) fn open_handle(&mut self, h: &Handle, k: usize) {
        if let Some(at) = h.run(|r, _| {
            self.open_leaf(r, k, false);
            r.world.things[k].position
        }) {
            self.opening_sound("unlockHeavy", at, 0.5);
        }
    }
    pub(super) fn finish_doors(&mut self, r: &mut Running, dt: u32) {
        self.map.doors.retain_mut(|d| {
            if d.moving == 0 {
                return true;
            }
            d.moving = d.moving.saturating_sub(dt);
            if d.moving != 0 {
                return true;
            }
            let m = &mut r.sim.things[d.key];
            m.disable_collide = true;
            m.camera_block = false;
            false
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(c: &mut Campaign, n: u8, door: &Leaf) {
        let s = &mut c.journey.story;
        match n {
            24 => s.tunnels.shortcut = true,
            31 if door.key == 233 => s.abbey.open = true,
            31 => s.abbey.unlocked = true,
            33 => s.chantry.prisoners = true,
            38 => c.level_mut().defeated.push(211),
            43 => s.tower.levers = 3,
            44 => s.tower.stones = 3,
            45 => s.tower.unlocked = true,
            49 => s.prison.escaped = true,
            51 => s.prison.amulet = true,
            52 => s.prison.free = true,
            73 => s.castle.door = true,
            77 => s.society.spilled = true,
            85..=88 => s.temple.switches.push((n, door.handle)),
            99 => s.sewer.gate = 3,
            102 => s.sewer.chamber = true,
            106 => c.level_mut().defeated.push(116),
            108 => s.cathedral.memories = 255,
            _ => panic!("Unowned lock in {n}: {door:?}"),
        }
    }

    #[test]
    #[ignore = "Check all installed doors in the separate VTM_DATA copy"]
    fn installed_controls() {
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut game = Install::open(std::path::Path::new(&root)).unwrap();
        let (mut n_rooms, mut n_leaves, mut n_switch, mut n_quest) = (0, 0, 0, 0);
        for (room, level, scene) in prague::campaign_scenes() {
            let prague::Room::Place(n) = room else {
                continue;
            };
            let load = |game: &mut Install| {
                game.chronicle_location(level.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
                    .unwrap()
            };
            let world = load(&mut game);
            let all = leaves(&world, room, 1);
            if all.is_empty() {
                continue;
            }
            n_rooms += 1;
            n_leaves += all.len();
            n_switch += all.iter().filter(|d| d.access == Access::Switch).count();
            n_quest += all.iter().filter(|d| d.access == Access::Quest).count();
            let entrance = world
                .entrance_places()
                .iter()
                .min_by_key(|e| e.order)
                .unwrap()
                .position;
            let mut r = crate::game::rehearsal(&game, world);
            let mut c = Campaign::default();
            c.journey.room = room;
            let mut g = Gate::new(1, c, None);
            g.map = nav::Map::new(&r.world.level, 1, true);
            g.map.anchor(entrance);
            let (cell, at) = g.map.locate(entrance);
            g.units.push(Unit::new(0, 0, Kind::Christof, at, cell));
            g.prague_sites(&mut r);
            g.prepare_doors(&mut r);
            assert_eq!(all.len(), g.map.doors.len(), "Early release {room:?}");
            let mut handled = std::collections::BTreeSet::new();
            for d in &all {
                assert!(r.sim.things[d.key].camera_block && !r.sim.things[d.key].disable_collide);
                if !handled.insert(d.handle) {
                    continue;
                }
                match d.access {
                    Access::Quest => {
                        assert!(!g.campaign.released(d), "{room:?} {d:?}");
                        release(&mut g.campaign, n, d);
                        assert!(g.campaign.released(d), "{room:?} {d:?}");
                    }
                    Access::Switch | Access::Approach => {
                        assert!(
                            g.sites.iter().any(|s| s.key == d.handle
                                && !s.used
                                && s.kind == SiteKind::Mechanism),
                            "{room:?} {d:?}"
                        );
                    }
                    Access::Return => {
                        assert!(g.map.triggers.iter().any(|(t, _)| t.handle == d.handle))
                    }
                    Access::Story => unreachable!(),
                }
                g.open_leaf(&mut r, d.handle, false);
            }
            for d in &all {
                assert!(r.sim.things[d.key].camera_block);
                r.sim.step_thing(d.key, 400);
                r.sync_thing_from_sim(d.key);
                if r.gone[d.key] {
                    eprintln!("HIDDEN {room:?} {} {}", d.key, r.world.things[d.key].tmpl);
                }
            }
            g.finish_doors(&mut r, 400);
            assert!(g.map.doors.is_empty());
            let world = load(&mut game);
            let mut r2 = crate::game::rehearsal(&game, world);
            let saved = serde_json::from_slice(&serde_json::to_vec(&g.campaign).unwrap()).unwrap();
            let mut restored = Gate::new(1, saved, None);
            restored.map = nav::Map::new(&r2.world.level, 1, true);
            restored.prepare_doors(&mut r2);
            assert!(restored.map.doors.is_empty(), "{room:?} resealed");
            for d in all {
                let k = d.key;
                assert!(!r.sim.things[k].camera_block && r.sim.things[k].disable_collide);
                assert!(!r2.sim.things[k].camera_block && r2.sim.things[k].disable_collide);
                assert!(
                    distance(r.world.things[k].position, r2.world.things[k].position) < 1.0,
                    "Restored {room:?} {k} vs open"
                );
            }
        }
        eprintln!(
            "PHYSICAL {n_rooms} scenes {n_leaves} leaves {n_switch} switched {n_quest} quest"
        );
        assert!(n_rooms >= 20 && n_leaves > 70 && n_switch >= 18 && n_quest >= 30);
    }

    #[test]
    #[ignore = "Test approach from the nave in VTM_DATA"]
    fn installed_skylight() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let mut game = Install::open(std::path::Path::new(&data)).unwrap();
        let room = prague::Room::Place(45);
        let (lev, sc) = room.scene(1);
        let world = game
            .chronicle_location(lev.as_bytes(), Some(sc.as_bytes()), 0, b"christof")
            .unwrap();
        let mut map = nav::Map::new(&world.level, 1, true);
        let from = [608.54724, -463.3419, 512.];
        map.anchor(from);
        map.doors = leaves(&world, room, 1);
        let tree = map.tree(from);
        let dest = map.locate([1512., 0., 400.]).1;
        let inside = map.locate([1352., 0., 400.]).1;
        assert!(map.route(&tree, from, inside).is_none());
        assert!(map.route(&tree, from, dest).is_some());
    }

    #[test]
    #[ignore = "Reach campaign switches in VTM_DATA"]
    fn installed_switch_paths() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let mut game = Install::open(std::path::Path::new(&data)).unwrap();
        let mut failures = Vec::new();
        let mut tested = 0;
        for n in [
            29, 30, 31, 36, 38, 51, 52, 55, 73, 75, 77, 82, 86, 87, 88, 103, 104,
        ] {
            let room = prague::Room::Place(n);
            let (lev, sc) = room.scene(1);
            let world = game
                .chronicle_location(lev.as_bytes(), Some(sc.as_bytes()), 0, b"christof")
                .unwrap();
            let doors = leaves(&world, room, 1);
            let mut map = nav::Map::new(&world.level, 1, true);
            let origin = room
                .point(
                    &world,
                    match n {
                        38 => 2,
                        77 => 1,
                        _ => 0,
                    },
                )
                .unwrap();
            map.anchor(origin);
            let from = map.locate(origin).1;
            map.doors = doors.clone();
            let mut pending = doors
                .iter()
                .filter(|d| {
                    d.access == Access::Switch
                        || (d.access == Access::Quest && matches!(n, 73 | 86..=88))
                })
                .map(|d| d.handle)
                .collect::<std::collections::BTreeSet<_>>();
            tested += pending.len();
            while !pending.is_empty() {
                let tree = map.tree(from);
                let mut opened = Vec::new();
                for &k in &pending {
                    let p = world.things[k].position;
                    let dest = map.locate(prague::mechanism_stand(room, k).unwrap_or(p)).1;
                    if map.route(&tree, from, dest).is_some() {
                        opened.push(k);
                    }
                }
                if opened.is_empty() {
                    let sight = vtm_game::ai::sight::SightLevel::new(&world.level);
                    for &k in &pending {
                        let p = world.things[k].position;
                        let mut near = Vec::new();
                        for f in &map.faces {
                            if f.corners.is_empty() {
                                continue;
                            }
                            let u = f.project(p);
                            if distance(waist(u), p) < 135. && map.route(&tree, from, u).is_some() {
                                near.push((u, sight.clear(waist(u), p)));
                            }
                        }
                        eprintln!("MISSING {n} {k} at {p:?} / {near:?}");
                        failures.push((n, k));
                    }
                    break;
                }
                eprintln!("REACHED {n} {opened:?}");
                map.doors.retain(|d| !opened.contains(&d.handle));
                pending.retain(|k| !opened.contains(k));
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
        eprintln!("REACHED {tested} controls");
    }
    fn test_gate(access: Access) -> Leaf {
        Leaf {
            key: 1,
            handle: 2,
            lo: [-60., -3., -4.],
            hi: [60., 3., 100.],
            access,
            pivot: false,
            moving: 0,
        }
    }
    #[test]
    fn same_polygon_and_reverse_crossings_stop_at_a_gate() {
        let mut m = nav::Map::practice_floor();
        m.doors.push(test_gate(Access::Switch));
        let a = [0., -50., 0.];
        let b = [0., 50., 0.];
        assert!(m.route(&m.tree(a), a, b).is_none());
        assert!(m.route(&m.tree(b), b, a).is_none());
        assert!(m.sealed(a, [0.; 3]));
        assert!(m.pan_stop(a, b)[1] < 0.);
        assert!(m.pan_stop(b, a)[1] > 0.);
        assert_eq!(m.pan_stop(a, [24., 50., 0.])[0], 24.);
        assert_eq!(
            m.pan_stop([0., -50., 150.], [0., 50., 150.]),
            [0., 50., 150.]
        );
        assert!(!m.sealed([0., -50., 150.], [0., 50., 150.]));
        assert!(!m.sealed([130., -50., 0.], [130., 50., 0.]));
        assert!(m.imminent([0., -12., 0.], &[b].into()).is_some());
        m.doors.clear();
        assert_eq!(m.pan_stop(a, b), b);
        assert_eq!(m.route(&m.tree(a), a, b), Some(vec![b]));
    }
    #[test]
    fn the_return_route_can_be_ordered_while_the_rock_is_rising() {
        let mut m = nav::Map::practice_floor();
        m.doors.push(test_gate(Access::Story));
        let a = [0., -12., 0.];
        let b = [0., 50., 0.];
        let locked = m.ways();
        assert!(m.route(&m.tree(a), a, b).is_none());
        m.doors[0].moving = TRAVEL;
        assert_ne!(locked, m.ways());
        let route = m.route(&m.tree(a), a, b).unwrap().into();
        assert_eq!(m.imminent(a, &route).unwrap().moving, TRAVEL);
        assert!(m.pan_stop(a, b)[1] < 0.);
        assert!(m.sealed(a, b));
        m.doors.clear();
        assert!(m.imminent(a, &route).is_none());
    }
    #[test]
    fn an_ordinary_door_opens_only_on_approach() {
        let mut m = nav::Map::practice_floor();
        m.doors.push(test_gate(Access::Approach));
        let a = [0., -280., 0.];
        let b = [0., 80., 0.];
        let path = m.route(&m.tree(a), a, b).unwrap().into();
        assert!(m.imminent(a, &path).is_none());
        assert_eq!(m.imminent([0., -110., 0.], &path).unwrap().handle, 2);
        assert!(
            m.imminent([0., -110., 0.], &[[0., -25., 0.]].into())
                .is_none()
        );
        assert!(m.doors[0].hit(a, b).is_some());
    }

    #[test]
    #[ignore = "Read campaign doors from the separate copy in VTM_DATA"]
    fn installed_door_and_camera() {
        use vtm_game::camera::{CameraWorld, collision::Walls};
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut game = Install::open(std::path::Path::new(&root)).unwrap();
        let room = prague::Room::Place(29);
        let mut c = Campaign::default();
        c.journey.room = room;
        for reload in [false, true] {
            let (lev, sc) = room.scene(1);
            let world = game
                .chronicle_location(lev.as_bytes(), Some(sc.as_bytes()), 0, b"christof")
                .unwrap();
            let mut r = crate::game::rehearsal(&game, world);
            r.camera_walls = Some(Walls::new(&r.world.level));
            let mut g = Gate::new(1, c, None);
            g.map = nav::Map::new(&r.world.level, 1, true);
            g.prepare_doors(&mut r);
            let a = [-1376., -115., -12.];
            let b = [-1376., 42., -12.];
            let crossed = |r: &Running| {
                let v = crate::game::View::of(r, &game);
                distance(v.tactical_space().unwrap().limit(a, b, 10.), b) < 1.
            };
            if !reload {
                assert!(!crossed(&r), "Camera passed a closed door");
                for key in [47, 4, 3] {
                    g.open_leaf(&mut r, key, false);
                    for i in [3, 4, 5, 6, 47] {
                        r.sim.step_thing(i, 400);
                        r.sync_thing_from_sim(i);
                    }
                    g.finish_doors(&mut r, 400);
                }
            }
            assert!(g.map.doors.is_empty());
            assert!(crossed(&r), "Camera still blocked");
            assert!(
                !r.gone[47] && distance(r.world.things[47].position, [-1376., -36., -14.]) > 85.,
                "Hinge did not swing"
            );
            assert!(r.world.things[5].position[2] > 100. && r.world.things[6].position[2] > 100.);
            c = serde_json::from_slice(&serde_json::to_vec(&g.campaign).unwrap()).unwrap();
        }
    }

    #[test]
    #[ignore = "Read campaign doors from the separate copy in VTM_DATA"]
    fn installed_passages() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let mut install = Install::open(std::path::Path::new(&data)).unwrap();
        use prague::Room::*;
        for (room, floor) in [
            (Mines, 1),
            (Mines, 3),
            (Place(29), 1),
            (Place(30), 1),
            (Place(31), 1),
        ] {
            let (lev, sc) = room.scene(floor);
            let world = install
                .chronicle_location(lev.as_bytes(), Some(sc.as_bytes()), 0, b"christof")
                .unwrap();
            let mut m = nav::Map::new(&world.level, floor, true);
            m.doors = leaves(&world, room, floor);
            if room == Place(29) {
                assert!(
                    m.doors
                        .iter()
                        .any(|d| d.key == 47 && d.pivot && d.access == Access::Approach)
                );
                assert!(m.doors.iter().any(|d| d.key == 5 && d.handle == 4));
                assert!(m.doors.iter().any(|d| d.key == 6 && d.handle == 3));
            }
            if room == Mines {
                assert_eq!(m.doors.len(), if floor == 1 { 2 } else { 1 });
                for door in &m.doors {
                    let p = nav::mix(door.lo, door.hi, 0.5);
                    let axis = usize::from(door.hi[0] - door.lo[0] > door.hi[1] - door.lo[1]);
                    let mut a = p;
                    let mut b = p;
                    a[axis] = door.lo[axis] - 10.;
                    b[axis] = door.hi[axis] + 10.;
                    assert!(m.sealed(a, b) && m.sealed(b, a));
                }
            }
            let entrance = world
                .entrance_places()
                .iter()
                .find(|p| p.order == 0)
                .unwrap()
                .position;
            m.anchor(entrance);
            let at = m.locate(entrance).1;
            let ids: Vec<_> = world
                .things
                .iter()
                .enumerate()
                .filter(|(k, t)| {
                    m.doors.iter().any(|d| d.handle == *k)
                        || matches!(t.class.as_deref(), Some(b"ClickExit" | b"RegionExit"))
                        || matches!(t.thing_type, 8 | 1)
                })
                .map(|(i, _)| i)
                .collect();
            for _ in 0..=m.doors.len() {
                let tree = m.tree(at);
                let mut shut = Vec::new();
                let mut switch = None;
                for &k in &ids {
                    let t = &world.things[k];
                    let pt = m.locate(t.position).1;
                    if m.route(&tree, at, pt).is_none() {
                        shut.push(k);
                    } else if m
                        .doors
                        .iter()
                        .any(|d| d.handle == k && d.access == Access::Switch)
                    {
                        switch = Some(k);
                    }
                }
                println!(
                    "{lev} {:?} inaccessible {shut:?} next {switch:?}",
                    m.doors.iter().map(|d| d.key).collect::<Vec<_>>()
                );
                let Some(sw) = switch else { break };
                m.doors.retain(|d| d.handle != sw);
            }
        }
    }
}
