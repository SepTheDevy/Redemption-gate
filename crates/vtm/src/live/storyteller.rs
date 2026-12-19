//! The storyteller on a network game's host: storyteller mode, the
//! selected thing, possession, the viewer and every tool, over the live world. The screens (`vtm_game::ui::st`) call
//! these through the multiplayer state ([`crate::mp`]); the tools' session work (pause, locks, kick, travels) is
//! queued on the host's link and carried out by the session at its next update ([`crate::netplay::StCmd`]).
//!
//! - **Possession**: the controlled character other than the host's own player is kept on the link; the session's
//!   refusals of a possessed client's requests and chat ask for it ([`crate::nethost`]'s `host_controlled`). The
//!   camera and the mouse orders follow it as they follow a possessed actor of the possession discipline: the world's
//!   possession viewer is set to the selected thing in storyteller mode and to the possessed actor in character mode.
//! - **The viewer**: an actor of the template `storyteller`, never described to the clients (its thing flags
//!   carry `THING_FLAG_NONETSYNC`). Engine choice: when it is taken out of the world it is removed, and the next
//!   placing makes a new one (the spec keeps the same actor; nothing of it is sent either way).
//! - **The scene list**: the run's 64 record places, the record count and the index, read from the chronicle's
//!   `.nss` with its manifest; the short list's marks from its `.nst`.
//!
//! Nothing here runs unless the game hosts a network game whose options word has `0x400`: single player and a client
//! are untouched.

use vtm_formats::story_text::{NAME_MAX, chronicle_tokens, cut, parse_dec};
use vtm_game::services::codex::MessageLog;
use vtm_game::ui::st::{StActor, StLists, StStatus, StTemplate, StTool};
use vtm_mpnet::play_msg::{Place, sector_word};
use vtm_mpnet::session::To;
use vtm_script::bridge::Guid;
use vtm_script::events::Event;

use super::Handle;
use crate::netplay::{StCmd, StState};

/// Option bit "storyteller moderation".
pub const STORYTELLER: u32 = 0x400;
/// Option bits the control pane switches.
pub const AUTO_ST: u32 = 0x800;
pub const GAME_LOCK: u32 = 0x8;
pub const COMM_LOCK: u32 = 0x80;
/// The viewer's template.
pub const VIEWER_TEMPLATE: &str = "storyteller";
/// The kill of the actor pane: amount, damage type 0, source 1.
const KILL_AMOUNT: f32 = 10.0;
/// At most this many scene records.
pub const SCENE_PLACES: usize = 64;

/// The storyteller's scene list of the run: 64 record places kept for the whole run (a new
/// list resets the count and the index, never the places), the record count and the current index.
#[derive(Clone, Debug)]
pub struct SceneList {
    /// (scene, subscene, label) of each place.
    pub places: Vec<(i32, i32, Vec<u8>)>,
    pub count: usize,
    pub index: i32,
}

impl Default for SceneList {
    fn default() -> Self {
        SceneList {
            places: vec![(0, 0, Vec::new()); SCENE_PLACES],
            count: 0,
            index: -1,
        }
    }
}

impl SceneList {
    /// A chronicle start that is not a load: the list empties, the index −1; the
    /// places stay.
    pub fn restart(&mut self) {
        self.count = 0;
        self.index = -1;
    }

    /// The start of a hosted game: a new game empties
    /// the list (index −1); a game hosted from a save keeps the run's list and index (a `.nss` its chronicle's
    /// manifest names is read again afterwards, which sets the index −1 then).
    pub fn host_start(&mut self, from_save: bool) {
        if !from_save {
            self.restart();
        }
    }

    /// Reads a `.nss`: the list starts empty with the index
    /// −1; each `Scene` line writes its scene number into the place after the last record, then its subscene, then
    /// its label, and is counted only once its label is stored; a line read with 64 records counted writes nothing.
    pub fn read<L: AsRef<[u8]>>(&mut self, lines: &[L]) {
        self.restart();
        for line in lines {
            let line = line.as_ref();
            if matches!(line.first(), Some(b'#' | b';')) {
                continue;
            }
            let t = chronicle_tokens(line);
            if t.is_empty() || !t[0].eq_ignore_ascii_case(b"scene") || self.count >= SCENE_PLACES {
                continue;
            }
            let place = &mut self.places[self.count];
            let Some(scene) = t.get(1) else { continue };
            place.0 = parse_dec(scene);
            let Some(sub) = t.get(2) else { continue };
            place.1 = parse_dec(sub);
            let Some(label) = t.get(3) else { continue };
            place.2 = cut(label, NAME_MAX).to_vec();
            self.count += 1;
        }
    }

    /// Advance: below the count the index goes up by one and the place at the new index is the call's (the
    /// place after the last record when it equals the count; none with 64 records). `None`: nothing happens.
    pub fn advance(&mut self) -> Option<(i32, i32)> {
        if self.index >= self.count as i32 {
            return None;
        }
        self.index += 1;
        let p = self.places.get(self.index as usize)?;
        Some((p.0, p.1))
    }

    /// Skip To line k: the index becomes k and the record's values are the call's.
    pub fn skip_to(&mut self, k: usize) -> Option<(i32, i32)> {
        if k >= self.count {
            return None;
        }
        self.index = k as i32;
        let p = &self.places[k];
        Some((p.0, p.1))
    }

    /// `SetNSSIndex(i)`: 0 ≤ i < the count.
    pub fn set_index(&mut self, i: i32) {
        let within = usize::try_from(i).is_ok_and(|n| n < self.count);
        if within {
            self.index = i;
        }
    }
}

/// The run's storyteller lists.
#[derive(Clone, Debug, Default)]
pub struct RunLists {
    pub scenes: SceneList,
    /// The `.nst` quick list's template names (lower case), from the last `.nst` read.
    pub short: Vec<Vec<u8>>,
}

/// The thing types of actors.
fn is_actor_type(t: i32) -> bool {
    t == 0 || t == 7
}

/// `%s` of a storyteller line replaced by `with`.
fn fill(format: &[u8], with: &[u8]) -> Vec<u8> {
    match format.windows(2).position(|w| w == b"%s") {
        Some(i) => {
            let mut out = format[..i].to_vec();
            out.extend_from_slice(with);
            out.extend_from_slice(&format[i + 2..]);
            out
        }
        None => format.to_vec(),
    }
}

impl Handle {
    /// The storyteller's state on the host's link.
    fn st_link<T>(&self, f: impl FnOnce(&mut StState) -> T) -> Option<T> {
        let ui = self.0.ui.try_borrow().ok()?;
        let mut l = ui.net.try_borrow_mut().ok()?;
        if !l.hosting() {
            return None;
        }
        Some(f(&mut l.host.st))
    }

    /// The host's own player (slot 0).
    fn st_own(&self) -> Option<Guid> {
        let ui = self.0.ui.try_borrow().ok()?;
        let l = ui.net.try_borrow().ok()?;
        l.host.own.as_ref().map(|p| p.thing as Guid)
    }

    /// The used slots' players: (slot, thing, name), in slot order (slot 0 the host's own).
    fn st_slots(&self) -> Vec<(u8, Guid, Vec<u8>)> {
        let Ok(ui) = self.0.ui.try_borrow() else {
            return Vec::new();
        };
        let Ok(l) = ui.net.try_borrow() else {
            return Vec::new();
        };
        let mut v: Vec<(u8, Guid, Vec<u8>)> = l
            .host
            .own
            .iter()
            .chain(l.host.players.values())
            .map(|p| (p.slot, p.thing as Guid, p.name.clone()))
            .collect();
        v.sort_by_key(|p| p.0);
        v
    }

    /// Whether storyteller mode may be switched on: the host of a game in play with option bit `0x400`.
    pub fn st_allowed(&self) -> bool {
        self.net_hosting() && self.net_options() & STORYTELLER != 0
    }

    /// The controlled character when the storyteller made another actor than its own player the controlled one,
    /// while it exists.
    pub fn st_controlled(&self) -> Option<Guid> {
        let c = self.st_link(|s| s.controlled).flatten()? as Guid;
        self.on(c, |_, _, _| ()).map(|_| c)
    }

    /// Whether storyteller mode is on (the host's storyteller bar shown).
    pub fn st_mode_on(&self) -> bool {
        self.st_link(|s| s.mode).unwrap_or(false)
    }

    /// The controlled character: the possessed actor or the viewer, else the own player.
    fn st_controlled_or_own(&self) -> Option<Guid> {
        self.st_controlled().or_else(|| self.st_own())
    }

    /// A line of the host's message log by key, `%s` filled.
    pub(crate) fn st_log_key(&self, key: &[u8], with: Option<&[u8]>) {
        let format = self.string_table(key).unwrap_or_else(|| key.to_vec());
        let line = match with {
            Some(w) => {
                // The `FormatNLS` token rule: the value is itself looked up when it is a key.
                let w = self.string_table(w).unwrap_or_else(|| w.to_vec());
                fill(&format, &w)
            }
            None => format,
        };
        MessageLog::print(self, &line, None);
    }

    /// A thing's name as the storyteller's boxes show it: a slot's player name, else the thing's description text,
    /// else its template's name.
    fn st_name(&self, g: Guid) -> Vec<u8> {
        if let Some((_, _, n)) = self.st_slots().into_iter().find(|s| s.1 == g)
            && !n.is_empty()
        {
            return n;
        }
        crate::menus::rollover::thing_name(self, g)
    }

    /// Thing type, in a world (sector), actor flags of a thing of the live world.
    fn st_thing(&self, g: Guid) -> Option<(i32, bool, u32)> {
        self.on(g, |r, ti, _| {
            let t = &r.world.things[ti];
            (t.thing_type, t.sector.is_some(), t.actor_flags)
        })
    }

    /// The talk / neutral / enemy mode of an actor.
    fn st_actor_mode(&self, g: Guid) -> Option<u8> {
        self.run(|r, i| {
            let ti = r.index_of(g)?;
            let t = &r.world.things[ti];
            if !is_actor_type(t.thing_type) {
                return None;
            }
            let talk = i.codex.actor_flag("TALKTO");
            let neutral = i.codex.actor_flag("NEUTRAL");
            Some(if t.actor_flags & talk != 0 {
                0
            } else if t.actor_flags & neutral != 0 {
                1
            } else {
                2
            })
        })
        .flatten()
    }

    /// Something the lists show changed.
    fn st_bump(&self) {
        self.st_link(|s| s.generation += 1);
    }

    /// The camera and the mouse orders follow the selected thing in storyteller mode and the possessed actor in
    /// character mode: the world's possession viewer. A viewer the possession discipline set is left alone.
    pub(crate) fn st_sync_camera(&self) {
        let Some((mode, selected, controlled, set)) =
            self.st_link(|s| (s.mode, s.selected, s.controlled, s.camera))
        else {
            return;
        };
        let own = self.st_own();
        let want = if mode {
            selected.map(|g| g as Guid).filter(|&g| Some(g) != own)
        } else {
            controlled.map(|g| g as Guid).filter(|&g| Some(g) != own)
        };
        // Only a thing standing in the live world.
        let want = want.filter(|&g| self.st_thing(g).is_some_and(|t| t.1));
        let changed = self
            .run(|r, _| {
                let cur = r.possessed_viewer;
                if cur.is_some() && cur != set {
                    // The discipline's possession holds the viewer.
                    return false;
                }
                r.possessed_viewer = want;
                cur != want
            })
            .unwrap_or(false);
        if changed || set != want {
            self.st_link(|s| s.camera = want);
        }
    }

    /// The selected thing changes: the viewer taken out when it is neither controlled nor selected.
    fn st_select(&self, g: Option<Guid>) {
        self.st_link(|s| s.selected = g.map(|g| g as u32));
        self.st_viewer_out();
        self.st_bump();
        self.st_sync_camera();
    }

    /// §7.3: the viewer in the world, neither the controlled character nor the selected thing, is taken out.
    fn st_viewer_out(&self) {
        let Some((viewer, sel, ctl)) = self.st_link(|s| (s.viewer, s.selected, s.controlled))
        else {
            return;
        };
        let Some(v) = viewer else { return };
        if sel == Some(v) || ctl == Some(v) {
            return;
        }
        self.st_link(|s| s.viewer = None);
        if self.on(v as Guid, |_, _, _| ()).is_some() {
            self.remove_thing(v as Guid);
        }
    }

    /// Places a thing at a point of a sector of the live world (it is put there, it does not walk).
    fn st_put(&self, g: Guid, pos: [f32; 3], rot: Option<[[f32; 3]; 3]>, sector: usize) -> bool {
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(install)) = (st.running.as_mut(), st.install.as_ref()) else {
            return false;
        };
        let Some(ti) = run.index_of(g) else {
            return false;
        };
        if sector >= run.world.sectors.len() {
            return false;
        }
        run.sim.stop(ti);
        {
            let t = &mut run.world.things[ti];
            t.position = pos;
            if let Some(r) = rot {
                t.rotation = r;
                t.euler = None;
            }
            t.sector = Some(sector);
        }
        let mt = crate::game::move_thing(install, &run.world, ti, &mut run.assets);
        run.sim.replace(ti, mt);
        run.yaws[ti] = run.sim.things[ti].yaw;
        run.angles[ti] = run.sim.things[ti].angles;
        run.mark_region_test(ti);
        true
    }

    /// §7.1: the viewer placed at (pos, rot, sector), made when none exists; it becomes the selected thing and the
    /// controlled character. `rot` `None`: it keeps its own orientation.
    fn st_place_viewer(&self, pos: [f32; 3], rot: Option<[[f32; 3]; 3]>, sector: usize) -> bool {
        let existing = self
            .st_link(|s| s.viewer)
            .flatten()
            .map(|g| g as Guid)
            .filter(|&g| self.st_thing(g).is_some_and(|t| is_actor_type(t.0)));
        let v = match existing {
            Some(v) => {
                if !self.st_put(v, pos, rot, sector) {
                    return false;
                }
                v
            }
            None => {
                let rows = rot.unwrap_or([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
                let g = self.create_thing(VIEWER_TEMPLATE, pos, rows, Some(sector));
                if g == 0 {
                    log::warn!("storyteller: the viewer cannot be made");
                    return false;
                }
                // §7.1: never described to the clients.
                self.on(g, |r, ti, _| {
                    r.world.things[ti].flags |= crate::nethost::NONETSYNC;
                });
                g
            }
        };
        self.st_link(|s| {
            s.viewer = Some(v as u32);
            s.selected = Some(v as u32);
            s.controlled = Some(v as u32);
        });
        self.st_bump();
        self.st_sync_camera();
        true
    }

    /// §7.1 at a thing T: its sector, place and orientation (an item held by an owner: the owner's).
    fn st_viewer_at(&self, t: Guid) -> bool {
        let Some((pos, rot, sector)) = self.st_place_of(t) else {
            return false;
        };
        self.st_place_viewer(pos, Some(rot), sector)
    }

    /// The place of a thing in the live world, or of its holder.
    fn st_place_of(&self, t: Guid) -> Option<([f32; 3], [[f32; 3]; 3], usize)> {
        let here = self
            .on(t, |r, ti, _| {
                let x = &r.world.things[ti];
                x.sector.map(|s| (x.position, x.rotation, s))
            })
            .flatten();
        here.or_else(|| {
            let (holder, _) = self.net_item_place(t)?;
            self.on(holder, |r, ti, _| {
                let x = &r.world.things[ti];
                x.sector.map(|s| (x.position, x.rotation, s))
            })
            .flatten()
        })
    }

    /// The switch of the screens: back in character mode the controlled character is selected again
    /// (the possession stays).
    pub fn st_mode(&self, on: bool) {
        let ctl = self.st_controlled_or_own();
        self.st_link(|s| {
            s.mode = on;
            if !on {
                s.selected = ctl.map(|g| g as u32);
            } else if s.selected.is_none() {
                s.selected = ctl.map(|g| g as u32);
            }
        });
        self.st_viewer_out();
        self.st_bump();
        self.st_sync_camera();
    }

    /// The bar's state.
    pub fn st_status(&self) -> StStatus {
        let Some(s) = self.st_link(|s| s.clone()) else {
            return StStatus::default();
        };
        let ctl = self.st_controlled_or_own();
        let sel = s
            .selected
            .map(|g| g as Guid)
            .filter(|&g| self.st_thing(g).is_some());
        let ai = self.st().sys.codex.ai_main_flags & crate::live::console::AI_PAUSED == 0;
        // `st panes` §7: the cast list follows the players joining and leaving while the pane is open, so the
        // players of the game are part of what the lists show.
        let roster = roster_signature(&self.net_players());
        StStatus {
            generation: s.generation.wrapping_add(roster),
            target: sel.map(|g| self.st_name(g)).unwrap_or_default(),
            possessed: sel.is_some() && sel == ctl,
            mode: sel.and_then(|g| self.st_actor_mode(g)),
            paused: s.paused,
            options: self.net_options(),
            ai,
            elapsed_s: s.elapsed_ms / 1000,
        }
    }

    /// The panes' lists.
    pub fn st_lists(&self) -> StLists {
        let mut out = StLists::default();
        let Some(s) = self.st_link(|s| s.clone()) else {
            return out;
        };
        let slots = self.st_slots();
        // §3: the actors of the selected thing's world, newest first, not marked for removal.
        if let Some(sel) = s.selected.map(|g| g as Guid)
            && self.st_thing(sel).is_some_and(|t| t.1)
        {
            let health = self
                .string_table(b"UI_GENERAL_HEALTH")
                .unwrap_or_else(|| b"UI_GENERAL_HEALTH".to_vec());
            let actors: Vec<(Guid, f32)> = self
                .run(|r, i| {
                    let remove = i.codex.flag("REMOVE");
                    (0..r.world.things.len())
                        .rev()
                        .filter(|&ti| {
                            let t = &r.world.things[ti];
                            !r.gone[ti]
                                && is_actor_type(t.thing_type)
                                && t.flags & remove == 0
                                && t.sector.is_some()
                        })
                        .map(|ti| (r.guid(ti), r.world.things[ti].health))
                        .collect()
                })
                .unwrap_or_default();
            for (g, hp) in actors {
                let slot = slots.iter().find(|p| p.1 == g);
                let name = match slot {
                    Some((_, _, n)) if !n.is_empty() => n.clone(),
                    _ => crate::menus::rollover::thing_name(self, g),
                };
                let mut text = name;
                text.extend_from_slice(b" (");
                text.extend_from_slice(&health);
                text.extend_from_slice(format!(": {})", hp.trunc() as i64).as_bytes());
                out.actors.push(StActor {
                    id: g as u32,
                    text,
                    player: slot.is_some(),
                    description: crate::menus::rollover::thing_name(self, g),
                    mode: self.st_actor_mode(g).unwrap_or(2),
                });
            }
        }
        // §4: the chronicle's locations.
        {
            let st = self.st();
            if let Some(c) = st.chron.as_ref() {
                out.here = c.live_loc;
                for k in 0..c.locs.len() {
                    let name = c.locs.get(k).map(|l| l.name.clone()).unwrap_or_default();
                    out.locations.push(name);
                }
            }
        }
        for n in &mut out.locations {
            if let Some(t) = self.string_table(n) {
                *n = t;
            }
        }
        // §6: the scene list.
        let scenes = self.st().storyteller.scenes.clone();
        for (sc, sub, label) in scenes.places.iter().take(scenes.count) {
            let mut l = self.string_table(label).unwrap_or_else(|| label.clone());
            l.extend_from_slice(format!(" [{sc},{sub}]").as_bytes());
            out.scenes.push(l);
        }
        out.scene_index = scenes.index;
        // §7: the used slots.
        let server = self
            .string_table(b"UI_STCPSERVER")
            .unwrap_or_else(|| b"UI_STCPSERVER".to_vec());
        for (k, _, name) in slots {
            let mut t = name;
            if k == 0 {
                t.extend_from_slice(b" (");
                t.extend_from_slice(&server);
                t.push(b')');
            }
            out.cast.push((k, t));
        }
        out
    }

    /// The object pane's template table: every template name of the loaded template files
    /// (the first wins), sorted by name without regard to ASCII case; category modifier 5, text modifier 82 looked up
    /// in `start_text` (the tables loaded before the chronicle's manifest), the `.nst` marks.
    pub fn st_templates(
        &self,
        start_text: &mut dyn FnMut(&[u8]) -> Option<Vec<u8>>,
    ) -> Vec<StTemplate> {
        use vtm_game::world::modifiers;
        let short = self.st().storyteller.short.clone();
        let st = self.st();
        let Some(i) = st.install.as_ref() else {
            return Vec::new();
        };
        let table = &i.tables.templates;
        let mut seen = std::collections::BTreeSet::new();
        let mut out = Vec::new();
        for (_, f) in &table.files {
            for t in &f.templates {
                let name = t.name.to_ascii_lowercase();
                if !seen.insert(name.clone()) {
                    continue;
                }
                let mods = modifiers::collect_template(&t.name, table).unwrap_or_default();
                let category = modifiers::find(&mods, 5).map(|m| m.int());
                let key = modifiers::find(&mods, modifiers::id::DESCRIPTION)
                    .map(|m| m.name().to_vec())
                    .unwrap_or_default();
                let text = if key.is_empty() {
                    Vec::new()
                } else {
                    start_text(&key).unwrap_or(key)
                };
                out.push(StTemplate {
                    short: short.iter().any(|s| s.eq_ignore_ascii_case(&name)),
                    name,
                    text,
                    category,
                });
            }
        }
        drop(st);
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// A storyteller tool.
    pub fn st_tool(&self, t: StTool) {
        if !self.st_allowed() {
            return;
        }
        match t {
            StTool::Tab => self.st_tab(),
            StTool::Period => {
                let own = self.st_own();
                self.st_link(|s| {
                    s.controlled = None;
                    s.selected = own.map(|g| g as u32);
                });
                self.st_viewer_out();
                self.st_bump();
                self.st_sync_camera();
            }
            StTool::CharMode => {
                if let Some(g) = self.st_link(|s| s.selected).flatten() {
                    self.st_char_mode(g as Guid);
                }
            }
            StTool::ActorMode(g) => self.st_char_mode(g as Guid),
            StTool::Possess => {
                if let Some(g) = self.st_link(|s| s.selected).flatten() {
                    self.st_possess(g as Guid);
                }
            }
            StTool::ActorPossess(g) => self.st_possess(g as Guid),
            StTool::ActorSelect(g) => {
                if self.st_thing(g as Guid).is_some() {
                    self.st_select(Some(g as Guid));
                }
            }
            StTool::Revive => {
                let sel = self.st_link(|s| s.selected).flatten().map(|g| g as Guid);
                match sel.filter(|&g| self.st_thing(g).is_some()) {
                    None => self.st_log_key(b"UI_STSBREVIVENOSELECTION", None),
                    Some(g) if !self.st_thing(g).is_some_and(|t| is_actor_type(t.0)) => {
                        self.st_log_key(b"UI_STSBREVIVENOTDEAD", None)
                    }
                    Some(g) => self.st_revive(g),
                }
            }
            StTool::ActorRevive(g) => {
                if self.st_thing(g as Guid).is_some_and(|t| is_actor_type(t.0)) {
                    self.st_revive(g as Guid);
                }
            }
            StTool::Delete => self.st_delete_selected(),
            StTool::ActorDelete(g) => self.st_delete_actor(g as Guid),
            StTool::ActorKill(g) => self.st_kill(g as Guid),
            StTool::Ghost => {
                let at = self
                    .st_link(|s| s.selected)
                    .flatten()
                    .map(|g| g as Guid)
                    .filter(|&g| self.st_thing(g).is_some())
                    .or_else(|| self.st_controlled_or_own());
                if let Some(g) = at {
                    self.st_viewer_at(g);
                }
            }
            StTool::Advancement => {
                // `storyteller` §15: the host's own advancement screen first. The
                // round's clients (`0x36`, `0x37` in turn) are not started by the engine yet.
                if let (Some(own), Some(r)) = (self.st_own(), self.rpg()) {
                    r.party.open_advancement(own);
                }
            }
            StTool::Pause(on) => {
                let changed = self
                    .st_link(|s| {
                        let c = s.paused != on;
                        s.paused = on;
                        if c {
                            s.cmds.push(StCmd::Pause(on));
                        }
                        c
                    })
                    .unwrap_or(false);
                let _ = changed;
            }
            StTool::Load(l) => self.st_load(l),
            StTool::JumpAll(l) => {
                self.st_link(|s| s.cmds.push(StCmd::JumpAll(l as u32)));
            }
            StTool::Create(template) => self.st_create(&template),
            StTool::Advance => {
                let call = self.st().storyteller.scenes.advance();
                if let Some((a, b)) = call {
                    self.deliver_now(&Event::advance(a, b));
                }
            }
            StTool::SkipTo(k) => {
                let call = self.st().storyteller.scenes.skip_to(k);
                if let Some((a, b)) = call {
                    self.deliver_now(&Event::advance(a, b));
                }
            }
            StTool::AutoSt(on) => {
                self.st_link(|s| s.cmds.push(StCmd::AutoSt(on)));
                self.st_log_key(
                    if on {
                        b"UI_STCPENABLEAUTOST"
                    } else {
                        b"UI_STCPDISABLEAUTOST"
                    },
                    None,
                );
            }
            StTool::Ai(on) => {
                {
                    let mut st = self.st();
                    let w = &mut st.sys.codex.ai_main_flags;
                    *w = if on {
                        *w & !crate::live::console::AI_PAUSED
                    } else {
                        *w | crate::live::console::AI_PAUSED
                    };
                }
                self.st_log_key(
                    if on {
                        b"UI_STCPAIENABLED"
                    } else {
                        b"UI_STCPAIDISABLED"
                    },
                    None,
                );
            }
            StTool::GameLock(on) => {
                self.st_link(|s| s.cmds.push(StCmd::GameLock(on)));
            }
            StTool::CommLock(on) => {
                self.st_link(|s| s.cmds.push(StCmd::CommLock(on)));
            }
            StTool::Kick(k) => {
                if k != 0 {
                    self.st_link(|s| s.cmds.push(StCmd::Kick(k)));
                }
            }
        }
    }

    /// TAB: from the slot after the selected slot player (else from slot 0), the first slot whose player stands
    /// in a location; none: slot 0's player.
    fn st_tab(&self) {
        let slots = self.st_slots();
        let sel = self.st_link(|s| s.selected).flatten().map(|g| g as Guid);
        let start = sel
            .and_then(|g| slots.iter().find(|p| p.1 == g))
            .map_or(0, |p| p.0 + 1);
        let found = slots
            .iter()
            .filter(|p| p.0 >= start)
            .find(|p| self.net_location_of(p.1).is_some())
            .or_else(|| slots.iter().find(|p| p.0 == 0))
            .map(|p| p.1);
        if let Some(g) = found {
            self.st_select(Some(g));
        }
    }

    /// The mode button: the next mode, the log line; the state `0x04` follows at the frame's comparison.
    fn st_char_mode(&self, g: Guid) {
        let Some(mode) = self.st_actor_mode(g) else {
            return;
        };
        let next = (mode + 1) % 3;
        self.run(|r, i| {
            let talk = i.codex.actor_flag("TALKTO");
            let neutral = i.codex.actor_flag("NEUTRAL");
            if let Some(ti) = r.index_of(g) {
                let f = &mut r.world.things[ti].actor_flags;
                match next {
                    0 => *f = (*f | talk) & !neutral,
                    1 => *f = (*f | neutral) & !talk,
                    _ => *f &= !(talk | neutral),
                }
            }
        });
        self.mark_modified(g);
        let key: &[u8] = match next {
            0 => b"UI_STSBTALKMODE",
            1 => b"UI_STSBNEUTRALMODE",
            _ => b"UI_STSBENEMYMODE",
        };
        let name = self.st_name(g);
        self.st_log_key(key, Some(&name));
        self.st_bump();
    }

    /// Possession: X becomes the controlled character, or, when it is, the own player again.
    fn st_possess(&self, x: Guid) {
        let Some((ty, _, _)) = self.st_thing(x) else {
            return;
        };
        if !is_actor_type(ty) {
            return;
        }
        // Refused in a domination.
        let dominated = self
            .rpg()
            .and_then(|r| r.ai.ai.mode(x))
            .is_some_and(|m| m == vtm_game::ai::Mode::Possessing)
            || self
                .run(|r, _| r.possessed_viewer)
                .flatten()
                .is_some_and(|p| p == x && self.st_link(|s| s.camera).flatten() != Some(x));
        if dominated {
            return;
        }
        let own = self.st_own();
        let ctl = self.st_controlled_or_own();
        let to = if ctl == Some(x) { own } else { Some(x) };
        let Some(to) = to else { return };
        self.st_link(|s| {
            s.controlled = (Some(to) != own).then_some(to as u32);
        });
        let name = self.st_name(to);
        self.st_log_key(b"UI_STSBPOSSESS", Some(&name));
        self.st_viewer_out();
        self.st_bump();
        self.st_sync_camera();
    }

    /// Revive: `ReviveActor(actor, 1.0, 1.0)`, whether or not it is dead.
    fn st_revive(&self, g: Guid) {
        self.revive_actor(g, 1.0, 1.0);
        self.st_bump();
    }

    /// A player (type 7) of a used slot.
    fn st_slot_player(&self, g: Guid) -> bool {
        self.st_thing(g).is_some_and(|t| t.0 == 7) && self.st_slots().iter().any(|p| p.1 == g)
    }

    /// The bar's delete.
    fn st_delete_selected(&self) {
        let sel = self
            .st_link(|s| s.selected)
            .flatten()
            .map(|g| g as Guid)
            .filter(|&g| self.st_thing(g).is_some());
        let Some(g) = sel else {
            self.st_log_key(b"UI_STSBDELETENOSELECTION", None);
            return;
        };
        let protected = self
            .run(|r, i| {
                let ti = r.index_of(g)?;
                Some(r.world.things[ti].flags & i.codex.flag("NOSTDELETE") != 0)
            })
            .flatten()
            .unwrap_or(false);
        if protected {
            self.st_log_key(b"UI_STSBDELETEPROTECTED", None);
            return;
        }
        if self.st_slot_player(g) {
            self.st_log_key(b"UI_STSBDELTHINGERROR", None);
            return;
        }
        self.st_viewer_at(g);
        let viewer = self.st_link(|s| s.viewer).flatten().map(|v| v as Guid);
        if viewer != Some(g) {
            self.remove_thing(g);
        }
        self.st_bump();
    }

    /// The actor pane's delete: no protection test.
    fn st_delete_actor(&self, g: Guid) {
        if self.st_thing(g).is_none() {
            return;
        }
        if self.st_slot_player(g) {
            self.st_log_key(b"UI_STSBDELTHINGERROR", None);
            return;
        }
        let sel = self.st_link(|s| s.selected).flatten().map(|v| v as Guid);
        if sel == Some(g) {
            self.st_viewer_at(g);
        }
        if self.st_controlled_or_own() != Some(g) {
            self.remove_thing(g);
        }
        self.st_bump();
    }

    /// The actor pane's kill: an actor standing in a location; its invulnerability cleared, then the death of
    /// the host with no killer, 10.0, damage type 0, source 1.
    fn st_kill(&self, g: Guid) {
        if !self.st_thing(g).is_some_and(|t| is_actor_type(t.0) && t.1) {
            return;
        }
        self.run(|r, i| {
            if let Some(ti) = r.index_of(g) {
                r.world.things[ti].actor_flags &= !i.codex.actor_flag("INVUL");
            }
        });
        if let Some(r) = self.combat_part() {
            r.combat.combat.kill(
                self,
                g,
                0,
                KILL_AMOUNT,
                vtm_game::rpg::combat::types::DamageType::Normal,
                vtm_game::rpg::combat::types::HitKind::Melee,
            );
        }
        self.st_bump();
    }

    /// The location pane's Load: the selected actor or player travels to location k, entry 0.
    fn st_load(&self, k: usize) {
        let Some(g) = self
            .st_link(|s| s.selected)
            .flatten()
            .map(|g| g as Guid)
            .filter(|&g| self.st_thing(g).is_some_and(|t| is_actor_type(t.0)))
        else {
            return;
        };
        if self.net_location_of(g) == Some(k as u32) {
            return;
        }
        if let Some((slot, _, _)) = self.st_slots().into_iter().find(|p| p.1 == g) {
            self.st_link(|s| {
                s.cmds.push(StCmd::Travel {
                    slot,
                    location: k as u32,
                })
            });
            return;
        }
        // Another actor travels only when it is the controlled character: not carried out by
        // the engine yet (another location's world of the host).
        log::warn!("storyteller: the load of an actor that is no slot's player is not carried out");
    }

    /// The object pane's create: at the controlled character's place.
    fn st_create(&self, template: &[u8]) {
        let name = String::from_utf8_lossy(template).into_owned();
        let at = self
            .st_controlled_or_own()
            .and_then(|c| self.st_place_of(c));
        let made = at.map_or(0, |(pos, rot, sector)| {
            self.create_thing(&name, pos, rot, Some(sector))
        });
        // The template's description text at create time, else its name.
        let key = {
            let st = self.st();
            st.install.as_ref().and_then(|i| {
                use vtm_game::world::modifiers;
                let mods = modifiers::collect_template(template, &i.tables.templates).ok()?;
                modifiers::find(&mods, modifiers::id::DESCRIPTION).map(|m| m.name().to_vec())
            })
        };
        let shown = key
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| template.to_vec());
        if made != 0 {
            self.st_log_key(b"UI_STOPCREATEDOBJECT", Some(&shown));
        } else {
            self.st_log_key(b"UI_STOPCOULDNTCREATEOBJECT", Some(&shown));
        }
        self.st_bump();
    }

    /// A left click in the world in storyteller mode: a thing (not a region) is selected; the
    /// ground places the viewer at the point, or with ALT puts the selected thing there (SPACE also held: only turned
    /// towards it). Returns whether the click was the storyteller's.
    pub(crate) fn st_world_click(
        &self,
        target: Option<Guid>,
        ground: Option<([f64; 3], u32)>,
        alt: bool,
        space: bool,
    ) -> bool {
        if !self.st_allowed() || !self.st_mode_on() {
            return false;
        }
        let region = |g: Guid| {
            self.run(|r, i| {
                r.index_of(g).is_some_and(|ti| {
                    Some(r.world.things[ti].thing_type) == i.codex.type_value("REGION")
                })
            })
            .unwrap_or(false)
        };
        if let Some(t) = target.filter(|&t| !region(t)) {
            self.st_select(Some(t));
            return true;
        }
        let Some((point, sector)) = ground else {
            return true;
        };
        let p = [point[0] as f32, point[1] as f32, point[2] as f32];
        if alt {
            self.st_teleport(p, sector as usize, space);
        } else {
            self.st_place_viewer(p, None, sector as usize);
        }
        true
    }

    /// §8: the selected thing put at the point (its walk stopped, its orientation kept) and its place sent to its
    /// location; with SPACE only turned towards the point.
    fn st_teleport(&self, p: [f32; 3], sector: usize, space: bool) {
        let Some(g) = self
            .st_link(|s| s.selected)
            .flatten()
            .map(|g| g as Guid)
            .filter(|&g| self.st_thing(g).is_some_and(|t| t.1))
        else {
            return;
        };
        if space {
            self.run(|r, _| {
                if let Some(ti) = r.index_of(g) {
                    let t = &r.world.things[ti];
                    let (dx, dy) = (p[0] - t.position[0], p[1] - t.position[1]);
                    if dx != 0.0 || dy != 0.0 {
                        let rows = crate::live::thing::facing_along(dx, dy);
                        r.world.things[ti].rotation = rows;
                        r.world.things[ti].euler = None;
                    }
                }
            });
        } else if !self.st_put(g, p, None, sector) {
            return;
        }
        let place = self.run(|r, _| {
            let ti = r.index_of(g)?;
            let t = &r.world.things[ti];
            let l = self.net_location_of(g)?;
            Some((
                l,
                Place {
                    id: g as u32,
                    sector: t.sector.map_or(0, |s| sector_word(l, s as u32)),
                    position: t.position,
                    angles: t.euler.unwrap_or_else(|| {
                        vtm_game::world::orient::reported(&t.rotation).map(|v| v as f32)
                    }),
                },
            ))
        });
        if let Some(Some((l, pl))) = place
            && self.st_thing(g).is_some()
        {
            let none = self.on(g, |r, ti, _| {
                r.world.things[ti].flags & crate::nethost::NONETSYNC != 0
            });
            if none != Some(true) {
                self.net_send(To::Location(Some(l)), pl.msg(), true);
            }
        }
    }

    /// A player leaves the host's world by a travel: when it is the controlled character or the
    /// selected thing, the viewer is placed at its place first and becomes the controlled and the selected thing.
    pub(crate) fn st_player_leaves(&self, g: Guid) {
        let Some((mode, sel, ctl)) = self.st_link(|s| (s.mode, s.selected, s.controlled)) else {
            return;
        };
        let g32 = g as u32;
        // The host's own player (slot 0) is not affected while it is the controlled character.
        let own_controlled = ctl.is_none() && self.st_own() == Some(g);
        if ctl == Some(g32) || (mode && sel == Some(g32) && !own_controlled) {
            self.st_viewer_at(g);
        }
    }

    /// The host's frame: the game time of the frame counts while the game runs.
    pub(crate) fn st_frame(&self) {
        let now = self.st().game_ms;
        self.st_link(|s| {
            if let Some(last) = s.last_ms
                && now > last
            {
                s.elapsed_ms += (now - last) as u64;
            }
            s.last_ms = Some(now);
        });
    }
}

/// A number that changes when a player joins or leaves the game (`st panes` §7: the cast list follows them while
/// the control pane is open), whatever the order the players are listed in.
pub(crate) fn roster_signature(players: &[Guid]) -> u64 {
    let mut v: Vec<u64> = players.iter().map(|&p| p as u64).collect();
    v.sort_unstable();
    v.iter().fold(v.len() as u64, |a, &p| {
        a.wrapping_mul(1_000_003).wrapping_add(p)
    })
}
