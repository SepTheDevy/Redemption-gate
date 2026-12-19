//! Locations of the running chronicle: residency, location requests, scene changes and the chronicle start and
//! change.
//!
//! [`Locations`] keeps per location its flag word, scene file name, exits and use stamp, the current location and the
//! one request slot. The location requests (`Jump`, `TakeExit`, `ChangeChronicle`) and the scene changes of resident
//! locations are carried out by [`Locations::end_frame`]; loading, saving and freeing worlds, the scene end and begin
//! and the chronicle-wide resets are the engine's, behind [`LocationEngine`].

use vtm_formats::chronicle::Chronicle;
use vtm_formats::story_text::{NAME_MAX, cut, eq31};

/// `LOCATION_FLAG_DONOTFREE`: never freed by the residency limit.
pub const LOCATION_FLAG_DONOTFREE: i32 = 0x4;
/// `LOCATION_FLAG_SHOWINMAP`: set when the location is entered.
pub const LOCATION_FLAG_SHOWINMAP: i32 = 0x8;
/// Flag 80 hex (no Codex name): made resident when the chronicle starts.
pub const RESIDENT_AT_START: i32 = 0x80;
/// `LOCATION_FLAG_LOADED`: set while the location is resident.
pub const LOCATION_FLAG_LOADED: i32 = 0x10_0000;
/// `LOCATION_FLAG_SCENECHANGING`: from a scene file change of a resident location until the end of that frame.
pub const LOCATION_FLAG_SCENECHANGING: i32 = 0x20_0000;
/// Resident locations in single player after one has been made resident.
pub const MAX_RESIDENT: usize = 6;

/// A location request (natives_seq §1.4): one slot, a later request replaces an earlier one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// `Jump(location, entry)`.
    Jump { loc: usize, entry: i32 },
    /// `TakeExit(exit, thing)` of location `loc`.
    TakeExit { loc: usize, exit: usize },
    /// `ChangeChronicle(name)` of a chronicle file that exists.
    ChangeChronicle { name: Vec<u8> },
    /// `Advance(thing)` (natives_seq §6.3; carried out by the caller of [`Locations::end_frame`]).
    Advance { thing: i32 },
    /// `EndGame()` (carried out by the caller).
    EndGame,
    /// The use of an end of teleport slot `slot`: the party is carried to the place end
    /// (`to_place`) or to the caster end, as a location change (carried out by the caller).
    Teleport { slot: usize, to_place: bool },
}

/// What a world restore from the current save folder found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Restored {
    /// No `location_<index>.nsw` in the current save folder.
    NotFound,
    /// The level was loaded and the world restored; `scene` is the scene file name the restored world has.
    World { scene: Vec<u8> },
}

/// The result of loading a location scene into a resident world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneLoad {
    /// The old location scene was replaced by the new one.
    Replaced,
    /// No such scene file: the old scene stays.
    Missing,
    /// The file exists but failed to load: the location has no location scene now.
    Failed,
}

/// The engine side of location changes.
pub trait LocationEngine {
    /// The running scene ends (contract §7.3): `endscene(0, 0, exit)` (`exit` = the exit taken, else −1).
    fn end_scene(&mut self, exit: i32);
    /// Write the location's world to the current save folder as `location_<loc>.nsw`, with the scripts' `save`
    /// callbacks (contract §7.4).
    fn save_location(&mut self, loc: usize);
    /// Look for `location_<loc>.nsw` in the current save folder; when found, load level `level` and restore the
    /// world from it.
    fn restore_location(&mut self, loc: usize, level: &[u8]) -> Restored;
    /// Load level `level` and location scene `scene` from the files; `scene` is the name as the
    /// chronicle or `ChangeScene` gave it (the literal `null` = no location scene, chronicle); a scene name
    /// without a file gives the level scene alone. `false` when the level cannot be loaded.
    fn load_location(&mut self, loc: usize, level: &[u8], scene: &[u8]) -> bool;
    /// Free the location's world (nothing is written).
    fn free_location(&mut self, loc: usize);
    /// Replace the location scene of a resident world: the things, regions and places of the old location
    /// scene are removed and `scene` is loaded into the same world, its scripted things getting their instances and
    /// constructors (contract §3.1, §4). No scene end or begin, no save, the party is not moved.
    fn replace_scene(&mut self, loc: usize, scene: &[u8]) -> SceneLoad;
    /// Put the party at the location's entrance place with key `entry`.
    fn place_party(&mut self, loc: usize, entry: i32);
    /// The location's scene begins (contract §7.2); with `autosave` the automatic save is written: the location to
    /// the current save folder and the slot file `SaveGames/sp0/!main.nsg`.
    fn begin_scene(&mut self, loc: usize, autosave: bool);
    /// The location the world camera is in, if any (never freed, §5.2).
    fn camera_location(&self) -> Option<usize>;
    /// Read and parse chronicle file `name`; `None` when it cannot be read or has no accepted location.
    fn read_chronicle(&mut self, name: &[u8]) -> Option<Chronicle>;
    /// Close the old chronicle: its chronicle scripts destroyed, its 1,024 chronicle flags cleared, the quest
    /// log emptied (not announced), the teleports removed, the in-game panes closed. The party is kept.
    fn close_chronicle(&mut self);
    /// Empty the current save folder.
    fn clear_save_folder(&mut self);
    /// Set up a chronicle that was just read: its chronicle scripts are created (contract §3.3),
    /// its manifest is read, a default player is created when the party is empty.
    fn open_chronicle(&mut self, chronicle: &Chronicle);
}

/// One exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitState {
    /// Destination location and arrival entry; `None` = leads nowhere.
    pub to: Option<(usize, i32)>,
    pub closed: bool,
}

/// One location of the running chronicle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocationState {
    pub name: Vec<u8>,
    pub level: Vec<u8>,
    /// The location scene file name (31 bytes).
    pub scene: Vec<u8>,
    /// The flag word (natives_seq §4.3), engine-kept bits included.
    pub flags: i32,
    pub exits: Vec<ExitState>,
    resident: bool,
    /// Use stamp: when it was last made resident or entered.
    used: u64,
}

impl LocationState {
    /// Whether the location's level and scene are loaded.
    pub fn resident(&self) -> bool {
        self.resident
    }
}

/// The locations as a saved game keeps them: flags (without residency), scene names, exits, the current
/// location. The save layout is m6-s-save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedLocations {
    pub locations: Vec<(Vec<u8>, i32, Vec<ExitState>)>,
    pub current: Option<usize>,
}

/// The locations of the running chronicle.
#[derive(Clone, Debug, Default)]
pub struct Locations {
    locs: Vec<LocationState>,
    current: Option<usize>,
    clock: u64,
    request: Option<Request>,
    scene_changes: Vec<usize>,
}

impl Locations {
    /// The locations of a chronicle as read from its file (none resident, none current).
    pub fn from_chronicle(ch: &Chronicle) -> Locations {
        let locs = ch
            .locations
            .iter()
            .enumerate()
            .map(|(i, l)| LocationState {
                name: l.name.clone(),
                level: l.level.clone(),
                scene: l.scene.clone(),
                flags: l.flags as i32,
                exits: ch
                    .exits
                    .get(i)
                    .map(|v| {
                        v.iter()
                            .map(|e| ExitState {
                                to: e.to.map(|(d, n)| (d, n as i32)),
                                closed: e.closed,
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                resident: false,
                used: 0,
            })
            .collect();
        Locations {
            locs,
            ..Locations::default()
        }
    }

    /// Locations given directly (tests, developer start).
    pub fn from_states(locs: Vec<LocationState>) -> Locations {
        Locations {
            locs,
            ..Locations::default()
        }
    }

    /// A location as the chronicle file gives it.
    pub fn location(name: &[u8], level: &[u8], scene: &[u8], flags: i32) -> LocationState {
        LocationState {
            name: name.to_vec(),
            level: level.to_vec(),
            scene: scene.to_vec(),
            flags,
            exits: Vec::new(),
            resident: false,
            used: 0,
        }
    }

    /// Number of locations.
    pub fn len(&self) -> usize {
        self.locs.len()
    }

    /// Whether there is no location.
    pub fn is_empty(&self) -> bool {
        self.locs.is_empty()
    }

    /// Location `loc`.
    pub fn get(&self, loc: usize) -> Option<&LocationState> {
        self.locs.get(loc)
    }

    /// Mutable access to location `loc` (exits, scripts' flag changes).
    pub fn get_mut(&mut self, loc: usize) -> Option<&mut LocationState> {
        self.locs.get_mut(loc)
    }

    /// The index of the location named `name` (ASCII case-insensitive on 31 bytes).
    pub fn find(&self, name: &[u8]) -> Option<usize> {
        self.locs.iter().position(|l| eq31(&l.name, name))
    }

    /// The current location.
    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// The resident locations in index order.
    pub fn resident(&self) -> Vec<usize> {
        (0..self.locs.len())
            .filter(|&i| self.locs[i].resident)
            .collect()
    }

    /// The flag word of a location (natives_seq §4.3).
    pub fn flags(&self, loc: usize) -> Option<i32> {
        self.locs.get(loc).map(|l| l.flags)
    }

    /// `SetLocationFlags`: word = word OR mask; the new word. A script change of an engine-kept bit only changes
    /// the word.
    pub fn set_flags(&mut self, loc: usize, mask: i32) -> Option<i32> {
        let l = self.locs.get_mut(loc)?;
        l.flags |= mask;
        Some(l.flags)
    }

    /// `ClearLocationFlags`: word = word AND NOT mask; the new word.
    pub fn clear_flags(&mut self, loc: usize, mask: i32) -> Option<i32> {
        let l = self.locs.get_mut(loc)?;
        l.flags &= !mask;
        Some(l.flags)
    }

    /// The pending request.
    pub fn request(&self) -> Option<&Request> {
        self.request.as_ref()
    }

    /// Store a request, replacing a pending one (natives_seq §1.4).
    pub fn set_request(&mut self, r: Request) {
        self.request = Some(r);
    }

    /// `Jump(location, entry)`: refused (`false`) for an unknown location or a negative entry.
    pub fn request_jump(&mut self, loc: usize, entry: i32) -> bool {
        if loc >= self.locs.len() || entry < 0 {
            return false;
        }
        self.set_request(Request::Jump { loc, entry });
        true
    }

    /// `TakeExit` of exit `exit` of location `loc`: refused (`false`) when the exit does not exist, is closed or
    /// leads nowhere.
    pub fn request_take_exit(&mut self, loc: usize, exit: usize) -> bool {
        let ok = self
            .locs
            .get(loc)
            .and_then(|l| l.exits.get(exit))
            .is_some_and(|e| !e.closed && e.to.is_some_and(|(d, _)| d < self.locs.len()));
        if ok {
            self.set_request(Request::TakeExit { loc, exit });
        }
        ok
    }

    /// `ChangeScene(location, scene)`. Same name (ASCII case-insensitive): nothing. Otherwise the name changes;
    /// for a resident location flag 200000 hex is set and the location scene is replaced at the end of the frame.
    /// `false` for an unknown location (nothing happens).
    pub fn change_scene(&mut self, loc: usize, scene: &[u8]) -> bool {
        let Some(l) = self.locs.get_mut(loc) else {
            return false;
        };
        let scene = cut(scene, NAME_MAX);
        if l.scene.eq_ignore_ascii_case(scene) {
            return true;
        }
        l.scene = scene.to_vec();
        if l.resident {
            l.flags |= LOCATION_FLAG_SCENECHANGING;
            if !self.scene_changes.contains(&loc) {
                self.scene_changes.push(loc);
            }
        }
        true
    }

    /// Step-wise access for an engine that runs scripts between the steps of a location change and keeps the
    /// locations reachable to them (the natives read and change exits, flags and requests meanwhile): the request
    /// slot taken.
    pub fn take_request(&mut self) -> Option<Request> {
        self.request.take()
    }

    /// The pending scene changes of resident locations, taken.
    pub fn take_scene_changes(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.scene_changes)
    }

    /// Clears `LOCATION_FLAG_SCENECHANGING` after a scene change was applied.
    pub fn scene_change_done(&mut self, loc: usize) {
        if let Some(l) = self.locs.get_mut(loc) {
            l.flags &= !LOCATION_FLAG_SCENECHANGING;
        }
    }

    /// Marks a location resident (with `LOCATION_FLAG_LOADED`) or not.
    pub fn mark_resident(&mut self, loc: usize, on: bool) {
        if loc < self.locs.len() {
            self.set_resident(loc, on);
        }
    }

    /// Counts a use of the location (made resident or entered, §5.2).
    pub fn mark_used(&mut self, loc: usize) {
        if loc < self.locs.len() {
            self.touch(loc);
        }
    }

    /// Makes `loc` the current location with `LOCATION_FLAG_SHOWINMAP`.
    pub fn set_entered(&mut self, loc: usize) {
        if loc < self.locs.len() {
            self.current = Some(loc);
            self.locs[loc].flags |= LOCATION_FLAG_SHOWINMAP;
            self.touch(loc);
        }
    }

    /// The resident location the limit of [`MAX_RESIDENT`] frees next after `made` was made resident, if any.
    pub fn limit_victim(&self, made: usize, camera: Option<usize>) -> Option<usize> {
        self.limit_victim_keeping(made, camera, MAX_RESIDENT, &[])
    }

    /// [`Locations::limit_victim`] with another limit and further locations never freed (`session` §20: a
    /// network game's host keeps 11 and never frees a location a player stands in).
    pub fn limit_victim_keeping(
        &self,
        made: usize,
        camera: Option<usize>,
        max: usize,
        keep: &[usize],
    ) -> Option<usize> {
        if self.locs.iter().filter(|l| l.resident).count() <= max {
            return None;
        }
        (0..self.locs.len())
            .filter(|&i| {
                let l = &self.locs[i];
                l.resident
                    && i != made
                    && Some(i) != self.current
                    && Some(i) != camera
                    && !keep.contains(&i)
                    && l.flags & LOCATION_FLAG_DONOTFREE == 0
            })
            .min_by_key(|&i| self.locs[i].used)
    }

    fn touch(&mut self, loc: usize) {
        self.clock += 1;
        self.locs[loc].used = self.clock;
    }

    fn set_resident(&mut self, loc: usize, on: bool) {
        let l = &mut self.locs[loc];
        l.resident = on;
        if on {
            l.flags |= LOCATION_FLAG_LOADED;
        } else {
            l.flags &= !(LOCATION_FLAG_LOADED | LOCATION_FLAG_SCENECHANGING);
        }
    }

    /// Make a location resident: a resident one is taken as it is (a use); otherwise its world is restored
    /// from the current save folder (its scene replaced when the location's scene name differs from the restored
    /// world's), or loaded from the files. Then the limit of [`MAX_RESIDENT`] is kept. `false` when the level cannot be
    /// loaded.
    fn make_resident(&mut self, e: &mut dyn LocationEngine, loc: usize) -> bool {
        if self.locs[loc].resident {
            self.touch(loc);
            return true;
        }
        let level = self.locs[loc].level.clone();
        match e.restore_location(loc, &level) {
            Restored::World { scene } => {
                let want = self.locs[loc].scene.clone();
                if !want.eq_ignore_ascii_case(&scene) {
                    e.replace_scene(loc, &want);
                }
            }
            Restored::NotFound => {
                let scene = self.locs[loc].scene.clone();
                if !e.load_location(loc, &level, &scene) {
                    return false;
                }
            }
        }
        self.set_resident(loc, true);
        self.touch(loc);
        self.keep_limit(e, loc);
        true
    }

    /// Free the least recently used resident locations until [`MAX_RESIDENT`] remain; never the current one, the one
    /// just made resident, one with `LOCATION_FLAG_DONOTFREE` or the one the world camera is in.
    fn keep_limit(&mut self, e: &mut dyn LocationEngine, made: usize) {
        let camera = e.camera_location();
        while self.locs.iter().filter(|l| l.resident).count() > MAX_RESIDENT {
            let victim = (0..self.locs.len())
                .filter(|&i| {
                    let l = &self.locs[i];
                    l.resident
                        && i != made
                        && Some(i) != self.current
                        && Some(i) != camera
                        && l.flags & LOCATION_FLAG_DONOTFREE == 0
                })
                .min_by_key(|&i| self.locs[i].used);
            let Some(v) = victim else { break };
            e.free_location(v);
            self.set_resident(v, false);
        }
    }

    /// The scene changes of resident locations, applied at the end of the frame before the request.
    fn apply_scene_changes(&mut self, e: &mut dyn LocationEngine) {
        for loc in std::mem::take(&mut self.scene_changes) {
            if self.locs[loc].resident {
                let scene = self.locs[loc].scene.clone();
                e.replace_scene(loc, &scene);
            }
            self.locs[loc].flags &= !LOCATION_FLAG_SCENECHANGING;
        }
    }

    /// Enter `target` at entrance key `entry`: the scene ends and the location left is saved, the target is
    /// made resident, becomes current with `LOCATION_FLAG_SHOWINMAP`, the party is placed, the scene begins with the
    /// automatic save. A target whose level cannot be loaded leaves the old location current and resident with its
    /// scene not begun again (no `beginscene`, no automatic save, no party move), and the failure is logged (§5.4 rev
    /// 3; beginning it again is allowed but not done).
    fn enter(&mut self, e: &mut dyn LocationEngine, target: usize, entry: i32, exit: i32) {
        if let Some(cur) = self.current {
            e.end_scene(exit);
            e.save_location(cur);
        }
        if !self.make_resident(e, target) {
            log::error!(
                "location {} ({}): its level {} cannot be loaded",
                target,
                String::from_utf8_lossy(&self.locs[target].name),
                String::from_utf8_lossy(&self.locs[target].level)
            );
            return;
        }
        self.current = Some(target);
        self.locs[target].flags |= LOCATION_FLAG_SHOWINMAP;
        self.touch(target);
        e.place_party(target, entry);
        e.begin_scene(target, true);
    }

    /// Start the chronicle: every location with flag 80 hex is made resident, then location 0 is entered
    /// at entrance key 0. Used by a new game and a chronicle change.
    pub fn start(&mut self, e: &mut dyn LocationEngine) {
        for i in 0..self.locs.len() {
            if self.locs[i].flags & RESIDENT_AT_START != 0 && !self.make_resident(e, i) {
                log::error!(
                    "location {} ({}): its level cannot be loaded",
                    i,
                    String::from_utf8_lossy(&self.locs[i].name)
                );
            }
        }
        if !self.locs.is_empty() {
            self.enter(e, 0, 0, -1);
        }
    }

    /// The end of the frame (natives_seq §1.4): the scene changes of resident locations, then the request. `Jump`,
    /// `TakeExit` and `ChangeChronicle` are carried out here; `Advance` and `EndGame` are returned to the caller.
    pub fn end_frame(&mut self, e: &mut dyn LocationEngine) -> Option<Request> {
        self.apply_scene_changes(e);
        match self.request.take()? {
            Request::Jump { loc, entry } => {
                if loc < self.locs.len() {
                    self.enter(e, loc, entry, -1);
                }
                None
            }
            Request::TakeExit { loc, exit } => {
                let to = self
                    .locs
                    .get(loc)
                    .and_then(|l| l.exits.get(exit))
                    .and_then(|x| x.to);
                if let Some((dest, entry)) = to
                    && dest < self.locs.len()
                {
                    self.enter(e, dest, entry, exit as i32);
                }
                None
            }
            Request::ChangeChronicle { name } => {
                self.change_chronicle(e, &name);
                None
            }
            other => Some(other),
        }
    }

    /// A chronicle change. The file is read first; when it fails the old chronicle stays. The
    /// running scene ends, the location left is not written, every resident world is freed, the old chronicle is
    /// closed and the current save folder emptied; then the new chronicle's locations replace the old ones and it
    /// starts.
    pub fn change_chronicle(&mut self, e: &mut dyn LocationEngine, name: &[u8]) {
        let Some(ch) = e.read_chronicle(name) else {
            log::error!(
                "chronicle {} cannot be loaded; the running chronicle stays",
                String::from_utf8_lossy(name)
            );
            return;
        };
        if self.current.is_some() {
            e.end_scene(-1);
        }
        for i in 0..self.locs.len() {
            if self.locs[i].resident {
                e.free_location(i);
            }
        }
        e.close_chronicle();
        e.clear_save_folder();
        *self = Locations::from_chronicle(&ch);
        e.open_chronicle(&ch);
        self.start(e);
    }

    /// The locations for a save: flags without the residency bits.
    pub fn saved(&self) -> SavedLocations {
        SavedLocations {
            locations: self
                .locs
                .iter()
                .map(|l| {
                    (
                        l.scene.clone(),
                        l.flags & !(LOCATION_FLAG_LOADED | LOCATION_FLAG_SCENECHANGING),
                        l.exits.clone(),
                    )
                })
                .collect(),
            current: self.current,
        }
    }

    /// A save-game load into the same chronicle's locations (the caller has ended the running scene and
    /// replaced the current save folder by the save's location files): every resident world is freed, the saved
    /// flags, scene names, exits and current location are taken, and only the current location is made resident; its
    /// scene begins without the automatic save. The party stands where the save has it.
    pub fn load_saved(&mut self, e: &mut dyn LocationEngine, saved: &SavedLocations) {
        for i in 0..self.locs.len() {
            if self.locs[i].resident {
                e.free_location(i);
                self.set_resident(i, false);
            }
        }
        for (l, (scene, flags, exits)) in self.locs.iter_mut().zip(&saved.locations) {
            l.scene = scene.clone();
            l.flags = *flags & !(LOCATION_FLAG_LOADED | LOCATION_FLAG_SCENECHANGING);
            l.exits = exits.clone();
        }
        self.request = None;
        self.scene_changes.clear();
        self.current = saved.current.filter(|&c| c < self.locs.len());
        if let Some(cur) = self.current {
            if self.make_resident(e, cur) {
                self.touch(cur);
                e.begin_scene(cur, false);
            } else {
                log::error!("saved location {cur}: its level cannot be loaded");
            }
        }
    }
}
