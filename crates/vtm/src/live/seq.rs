//! The services behind the `CodexSequence`, `CodexCamera`, `CodexWorld`, `CodexSector` and `CodexRegion` natives
//! over the live state (`vtm_game::services::seq`, `natives seq`). The developer start runs a
//! one-location chronicle.

use std::collections::HashMap;

use vtm_game::camera::ThingId;
use vtm_game::services::seq::*;
use vtm_script::bridge::{Guid, InstanceId};

use super::Handle;
use crate::game::View;

/// The template modifier that gives a region's flag word (natives_seq §11, load §4.3).
const REGION_FLAGS_MODIFIER: u32 = 91;

/// The location flags of the developer start's one location.
const DEV_LOCATION_FLAGS: i32 = 0x0010_0008;

/// The vault screen's layout.
pub const VAULT_PANE: &str = "vaultPane.nui";

/// Script-only state of this group's systems.
#[derive(Default)]
pub struct SeqState {
    /// The save stream of the instance being saved or restored (natives_seq §7.1).
    pub stream: StreamBuffer,
    /// The script data of the last location save, per instance.
    pub saved: HashMap<InstanceId, Vec<u8>>,
    pub flags: ChronicleFlags,
    /// The level file name as given to the developer start (the one location's name, §1.3).
    pub location_name: String,
    pub location_flags: Option<i32>,
    pub world_flags: i32,
    /// Sectors whose portals a script disabled (natives_seq §10.3); every portal is enabled at a level load.
    pub portals_disabled: std::collections::HashSet<i32>,
    pub region_flags: HashMap<Guid, i32>,
    pub portal: (i32, i32),
    pub revive: (i32, i32),
    /// An `EndGame` of a developer start, which has no location request slot, for the end of the frame.
    pub end_game: bool,
    /// The vault screen a script opened, until the screen closes.
    pub vault: Option<VaultScreen>,
    /// The 16 teleport slots of `CreateTeleporter`.
    pub teleports: super::teleport::Teleports,
    /// What the end of the frame has to do for the teleports (place ends in another location, location writes).
    pub teleport_work: super::teleport::Pending,
}

/// The vault screen of `Vault(player)` (natives_seq §6.4, `items` rev 12 §11.1): the player the native was
/// given and bit `CHRON_FLAG_MODERNDAY` of the chronicle flag word, which only selects the pane's `md` picture set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VaultScreen {
    pub player: Guid,
    pub modern_day: bool,
}

impl Handle {
    /// Runs `f` on the camera with a view of the world.
    pub(crate) fn camera<T>(
        &self,
        f: impl FnOnce(&mut vtm_game::camera::Camera, &View<'_>) -> T,
    ) -> Option<T> {
        let (out, events) = self.run(|r, i| {
            let mut cam = std::mem::take(&mut r.camera);
            let out = {
                let view = View::of(r, i);
                f(&mut cam, &view)
            };
            let events = cam.take_events();
            r.camera = cam;
            (out, events)
        })?;
        self.camera_events(events);
        Some(out)
    }

    /// What the camera's events ask of the scripts and the UI: a path end goes to its
    /// owner in the frame's script step; entering shot mode closes the status bar and hides the cursor, a release
    /// opens the bar again and shows the cursor.
    pub fn camera_events(&self, events: Vec<vtm_game::camera::CameraEvent>) {
        use vtm_game::camera::CameraEvent;
        let bar = self.status_bar_file();
        for e in events {
            match e {
                // `messages seq` §7.3: a path the host sent is reported to it (its `pathended` runs there).
                CameraEvent::PathEnded(_) if self.net_path_end() => {}
                CameraEvent::PathEnded(c) => self.post(vtm_script::events::Event::pathended(
                    c.instance as i32,
                    c.viewer as i32,
                )),
                CameraEvent::EnteredShot => {
                    // `world` rev 32 §8.1 "The full-detail mark": set by entering shot mode
                    // (`SetupCutscene`, `SetupOneShot`, `BeginCutscene`, `PlayPath`).
                    self.st().full_detail_mark = true;
                    let mut ui = self.0.ui.borrow_mut();
                    ui.commands.push(super::UiCommand::Pane {
                        file: bar.into(),
                        open: false,
                    });
                    ui.commands.push(super::UiCommand::Cursor(false));
                }
                // §8.1 rev 32: cleared only by the end of a shot made in shot mode or during a path; a location's
                // camera reset, a screen's close and a release that finds the follow camera keep it.
                CameraEvent::ShotEnded => self.st().full_detail_mark = false,
                CameraEvent::Released => {
                    let mut ui = self.0.ui.borrow_mut();
                    ui.commands.push(super::UiCommand::Pane {
                        file: bar.into(),
                        open: true,
                    });
                    ui.commands.push(super::UiCommand::Cursor(true));
                }
                CameraEvent::Cursor(shown) => {
                    // `camera` §6.9: hidden in head look, shown again on the return to follow.
                    self.0
                        .ui
                        .borrow_mut()
                        .commands
                        .push(super::UiCommand::Cursor(shown));
                }
                CameraEvent::Log(m) => log::info!("camera: {m}"),
            }
        }
    }

    /// Runs `f` on the camera alone (its events are carried out as for the other camera services).
    pub(crate) fn camera_do<T>(
        &self,
        f: impl FnOnce(&mut vtm_game::camera::Camera) -> T,
    ) -> Option<T> {
        self.camera(|c, _| f(c))
    }

    /// `Release` of the camera: from path or shot mode back to the follow camera.
    pub(crate) fn camera_release(&self) {
        self.camera(|c, v| c.release(v));
    }

    /// A value of sector record `sector` of the running level file; 0 for an index beyond it.
    fn level_sector(
        &self,
        sector: i32,
        f: impl FnOnce(&vtm_formats::world::nil::Sector) -> i32,
    ) -> i32 {
        self.run(|r, _| {
            usize::try_from(sector)
                .ok()
                .and_then(|s| r.world.level.sectors.get(s))
                .map_or(0, f)
        })
        .unwrap_or(0)
    }

    fn cam_id(&self, g: Guid) -> Option<ThingId> {
        self.on(g, |_, ti, _| ThingId(ti as u32))
    }
}

impl Handle {
    /// Runs `f` on the running chronicle's locations (a menu-mode start), `None` in a developer start.
    pub(crate) fn locs<T>(
        &self,
        f: impl FnOnce(&mut vtm_game::rpg::quest::Locations) -> T,
    ) -> Option<T> {
        self.st().chron.as_mut().map(|c| f(&mut c.locs))
    }

    fn exit_state(&self, loc: i32, exit: i32) -> Option<vtm_game::rpg::quest::location::ExitState> {
        let (loc, exit) = (usize::try_from(loc).ok()?, usize::try_from(exit).ok()?);
        self.locs(|l| l.get(loc).and_then(|s| s.exits.get(exit).copied()))
            .flatten()
    }

    fn exit_mut(
        &self,
        loc: i32,
        exit: i32,
        f: impl FnOnce(&mut vtm_game::rpg::quest::location::ExitState),
    ) {
        let (Ok(loc), Ok(exit)) = (usize::try_from(loc), usize::try_from(exit)) else {
            return;
        };
        self.locs(|l| {
            if let Some(x) = l.get_mut(loc).and_then(|s| s.exits.get_mut(exit)) {
                f(x);
            }
        });
    }
}

impl Handle {
    /// The end of the frame: whether an `EndGame` request is pending; it is taken. A later request of
    /// the frame (a `Jump`, an exit) has replaced it in the request slot.
    pub fn take_end_game(&self) -> bool {
        use vtm_game::rpg::quest::Request;
        let chron = self.locs(|l| {
            let end = matches!(l.request(), Some(Request::EndGame));
            if end {
                l.take_request();
            }
            end
        });
        let dev = std::mem::take(&mut self.st().sys.seq.end_game);
        chron.unwrap_or(false) || dev
    }

    /// The scene part of an `Advance` (natives_seq §6.3): the remembered set-up scene becomes its location's scene by
    /// the rule of `ChangeScene`.
    pub fn apply_advance_scene(&mut self, req: &vtm_game::rpg::party::advance::AdvanceRequest) {
        if let Some((loc, scene)) = &req.scene_change {
            Chronicle::change_scene(self, *loc, scene);
        }
    }

    /// The vault screen has closed (its OK button, ESCAPE, or another screen closing it).
    pub fn vault_closed(&self) {
        self.st().sys.seq.vault = None;
    }

    /// The vault screen open now, if any.
    pub fn vault_screen(&self) -> Option<VaultScreen> {
        self.st().sys.seq.vault
    }
}

impl Chronicle for Handle {
    // `scripts` §5.3: the storyteller's scene index on a network game's host; −1 elsewhere.
    fn nss_index(&self) -> i32 {
        if self.net_hosting() {
            self.st().storyteller.scenes.index
        } else {
            -1
        }
    }

    fn set_nss_index(&mut self, index: i32) {
        if self.net_hosting() {
            self.st().storyteller.scenes.set_index(index);
        }
    }

    fn chronicle_flag(&self, bit: usize) -> bool {
        self.st().sys.seq.flags.get(bit)
    }

    fn set_chronicle_flag(&mut self, bit: usize, value: bool) {
        self.st().sys.seq.flags.set(bit, value);
    }

    fn clear_all_chronicle_flags(&mut self) {
        self.st().sys.seq.flags.clear_all();
    }

    fn info_flags(&self) -> i32 {
        self.st().chron.as_ref().map_or(0, |c| c.flag_word)
    }

    fn num_locations(&self) -> i32 {
        if let Some(n) = self.locs(|l| l.len() as i32) {
            return n;
        }
        i32::from(self.st().running.is_some())
    }

    fn current_location(&self) -> i32 {
        self.locs(|l| l.current().map_or(0, |c| c as i32))
            .unwrap_or(0)
    }

    fn location_name(&self, loc: i32) -> String {
        if let Some(n) = self.locs(|l| {
            usize::try_from(loc)
                .ok()
                .and_then(|i| l.get(i))
                .map(|s| String::from_utf8_lossy(&s.name).into_owned())
                .unwrap_or_default()
        }) {
            return n;
        }
        if loc == 0 {
            self.st().sys.seq.location_name.clone()
        } else {
            String::new()
        }
    }

    fn location_flags(&self, loc: i32) -> i32 {
        if let Some(f) = self.locs(|l| {
            usize::try_from(loc)
                .ok()
                .and_then(|i| l.flags(i))
                .unwrap_or(0)
        }) {
            return f;
        }
        self.st()
            .sys
            .seq
            .location_flags
            .unwrap_or(DEV_LOCATION_FLAGS)
    }

    fn set_location_flags(&mut self, loc: i32, word: i32) {
        if self
            .locs(|l| {
                if let Some(s) = usize::try_from(loc).ok().and_then(|i| l.get_mut(i)) {
                    s.flags = word;
                }
            })
            .is_some()
        {
            return;
        }
        self.st().sys.seq.location_flags = Some(word);
    }

    fn location_loaded(&self, loc: i32) -> bool {
        if let Some(r) = self.locs(|l| {
            usize::try_from(loc)
                .ok()
                .and_then(|i| l.get(i))
                .is_some_and(|s| s.resident())
        }) {
            return r;
        }
        loc == 0 && self.st().running.is_some()
    }

    fn exit_count(&self, loc: i32) -> i32 {
        self.locs(|l| {
            usize::try_from(loc)
                .ok()
                .and_then(|i| l.get(i))
                .map_or(0, |s| s.exits.len() as i32)
        })
        .unwrap_or(0)
    }

    fn exit_leads_somewhere(&self, loc: i32, exit: i32) -> bool {
        self.exit_state(loc, exit).is_some_and(|x| x.to.is_some())
    }

    fn exit_closed(&self, loc: i32, exit: i32) -> bool {
        self.exit_state(loc, exit).is_some_and(|x| x.closed)
    }

    fn set_exit_closed(&mut self, loc: i32, exit: i32, closed: bool) {
        self.exit_mut(loc, exit, |x| x.closed = closed);
    }

    fn set_exit_destination(&mut self, loc: i32, exit: i32, dest: i32, entry: i32) {
        let Ok(dest) = usize::try_from(dest) else {
            return;
        };
        self.exit_mut(loc, exit, |x| x.to = Some((dest, entry)));
    }

    fn change_scene(&mut self, loc: i32, scene: &[u8]) {
        if let Ok(loc) = usize::try_from(loc) {
            self.locs(|l| l.change_scene(loc, scene));
        }
    }

    fn portal_location(&self) -> i32 {
        self.st().sys.seq.portal.0
    }

    fn set_portal_location(&mut self, loc: i32, entry: i32) {
        self.st().sys.seq.portal = (loc, entry);
    }

    fn revive_location(&self) -> i32 {
        self.st().sys.seq.revive.0
    }

    fn set_revive_location(&mut self, loc: i32, entry: i32) {
        self.st().sys.seq.revive = (loc, entry);
    }
}

impl LocationSequence for Handle {
    fn request_jump(&mut self, loc: i32, entry: i32) {
        if let Ok(loc) = usize::try_from(loc) {
            match self.locs(|l| l.request_jump(loc, entry)) {
                None => log::warn!("Jump({loc}, {entry}) in a developer start: not carried out"),
                Some(true) => self.location_requested(),
                Some(false) => {}
            }
        }
    }

    fn request_take_exit(&mut self, loc: i32, exit: i32, thing: Guid) {
        // `scripts` §5.3: on a network game's host only that thing's player goes through the exit, as a travel
        // of that player.
        if self.0.net_host.get() {
            if let (Ok(loc), Ok(exit)) = (usize::try_from(loc), usize::try_from(exit)) {
                let to = self
                    .locs(|l| {
                        l.get(loc)
                            .and_then(|s| s.exits.get(exit))
                            .and_then(|x| x.to)
                    })
                    .flatten();
                if let Some((d, e)) = to {
                    self.net_player_travel(thing, d as u32, e);
                }
            }
            return;
        }
        if let (Ok(loc), Ok(exit)) = (usize::try_from(loc), usize::try_from(exit))
            && self.locs(|l| l.request_take_exit(loc, exit)) == Some(true)
        {
            self.location_requested();
        }
    }

    fn request_player_jump(&mut self, loc: i32, entry: i32, thing: Guid) {
        // `scripts` §5.3, `natives seq` §6.1: only a network game's host moves the one player.
        if self.0.net_host.get()
            && let Ok(loc) = u32::try_from(loc)
        {
            self.net_player_travel(thing, loc, entry);
        }
    }

    fn request_change_chronicle(&mut self, name: &[u8]) {
        let name = vtm_formats::story_text::cut(name, vtm_formats::story_text::NAME_MAX).to_vec();
        let exists = {
            let st = self.st();
            st.install.as_ref().is_some_and(|i| {
                i.res
                    .open_resource(
                        &i.fs,
                        &vtm_formats::archive::Resource::ChronicleExists(&name),
                    )
                    .is_some()
            })
        };
        if exists
            && self
                .locs(|l| l.set_request(vtm_game::rpg::quest::Request::ChangeChronicle { name }))
                .is_some()
        {
            self.location_requested();
        }
    }
    fn setup_advance(&mut self, loc: i32, scene: &[u8], n: i32) {
        if let Some(r) = self.rpg() {
            r.advance.borrow_mut().setup(loc, scene, n);
        }
    }
    fn request_advance(&mut self, thing: Guid) {
        // natives_seq §6.3, `party` §5.1, §5.8: a remembered set-up scene becomes its location's scene by the
        // rule of `ChangeScene` (§4.4: a resident location's scene is replaced at the end of this frame, without
        // ending or beginning a scene; the same name changes nothing) and is forgotten; then the advancement screen
        // opens for the thing when it is a player. The jump after the closing is `AdvanceSetup::end_frame`'s.
        // `scripts` §5.3: on a network game's host the advancement of a client slot's player opens on its side
        //
        if self.net_advancement(thing) {
            return;
        }
        let Some(r) = self.rpg() else { return };
        r.advance.borrow_mut().request(thing);
        let req = r.advance.borrow_mut().take_request();
        if let Some(req) = req {
            self.apply_advance_scene(&req);
            r.party.open_advancement(req.thing);
        }
    }
    fn request_end_game(&mut self) {
        // §6.4, §1.4: a request in the one location request slot, carried out at the end of the frame
        // ([`Handle::take_end_game`]); a developer start has no slot of its own.
        let stored = self
            .locs(|l| l.set_request(vtm_game::rpg::quest::Request::EndGame))
            .is_some();
        if stored {
            self.location_requested();
        } else {
            self.st().sys.seq.end_game = true;
        }
    }
    fn open_save_screen(&mut self) {
        // `scripts` §5.3, §6.2: `SaveGame` does nothing in a network game.
        if self.net_client() || self.0.net_host.get() {
            return;
        }
        self.0
            .ui
            .borrow_mut()
            .commands
            .push(crate::live::UiCommand::SaveDialog);
    }
    fn open_vault(&mut self, player: Guid, modern_day: bool) {
        // `scripts` §6.2: nothing on a network game's client.
        if self.net_client() {
            return;
        }
        // §6.4, `items` rev 12 §11.1: refused while the screen is open or when the controlled character is
        // not a player; the screen shows the controlled character's stash (the menus fill it, `UiCommand::Vault`).
        if self.st().sys.seq.vault.is_some() {
            log::debug!("Vault({player}): the vault screen is open");
            return;
        }
        let controlled = self.controlled_player().unwrap_or(0);
        if Things::thing_type(self, controlled) != Some(vtm_script::natives::seq::THING_TYPE_PLAYER)
        {
            log::debug!("Vault({player}): the controlled character is not a player");
            return;
        }
        self.st().sys.seq.vault = Some(VaultScreen { player, modern_day });
        self.0
            .ui
            .borrow_mut()
            .commands
            .push(crate::live::UiCommand::Vault { modern_day });
    }
}

impl ScriptStream for Handle {
    fn write(&mut self, bytes: &[u8]) -> bool {
        self.st().sys.seq.stream.write(bytes)
    }

    fn read(&mut self, n: usize) -> Option<Vec<u8>> {
        self.st().sys.seq.stream.read(n)
    }
}

impl Handle {
    /// The status bar of the game: `statusBarMP.nui` in a network game, else `statusBarSP.nui`.
    pub(crate) fn status_bar_file(&self) -> &'static str {
        if self.net_client() || self.0.net_host.get() {
            "statusBarMP.nui"
        } else {
            "statusBarSP.nui"
        }
    }

    /// `messages seq` §7: the client slot of a camera call's viewer on the host (the call goes to that client
    /// and the host's own camera does not move).
    pub(crate) fn net_viewer_slot(&self, viewer: Guid) -> Option<u8> {
        if !self.net_hosting() {
            return None;
        }
        self.net_client_slot(viewer)
    }

    /// `messages seq` §7.3 on a client: the end of a path the host sent: `0x2d` {own slot, handle}; whether the
    /// path was the host's.
    fn net_path_end(&self) -> bool {
        if !self.net_client() {
            return false;
        }
        let Ok(ui) = self.0.ui.try_borrow() else {
            return false;
        };
        let Ok(mut l) = ui.net.try_borrow_mut() else {
            return false;
        };
        let Some(handle) = l.remote_path.take() else {
            return false;
        };
        let slot = l.own.as_ref().map_or(0, |p| p.slot);
        let mut b = vec![slot];
        b.extend_from_slice(&handle.to_le_bytes());
        l.out.push(crate::netplay::NetOut::Raw {
            msg: vtm_mpnet::packet::Msg::new(0x2d, b),
            guaranteed: true,
        });
        true
    }

    /// `messages seq` §7 on a client: the host's shot `0x2b` (targets set, then the shot), release `0x2c` and
    /// camera path `0x2d` for the controlled character.
    pub(crate) fn net_camera_from_host(&self, ty: u8, b: &[u8]) {
        let u32_at = |i: usize| {
            b.get(i..i + 4)
                .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        };
        match ty {
            0x2b => {
                if b.len() < 17 || b[0] != 1 {
                    return;
                }
                let (kind, rise, step, mirror) = (b[1], b[2], b[3], b[4] != 0);
                let blend = f32::from_bits(u32_at(5).unwrap_or(0));
                let a = self.cam_id(u32_at(9).unwrap_or(0) as Guid);
                let bb = self.cam_id(u32_at(13).unwrap_or(0) as Guid);
                self.camera(|c, v| {
                    if let Some(a) = a {
                        c.setup_cutscene(v, a, bb);
                    }
                    c.set_shot(v, kind, rise, step, mirror, blend);
                });
            }
            0x2c => {
                if b.first() == Some(&1) {
                    self.camera(|c, v| c.release(v));
                }
            }
            0x2d => {
                if b.len() < 40 {
                    return;
                }
                let path: Vec<u8> = b[..32].iter().take_while(|&&x| x != 0).copied().collect();
                let speed = u32_at(32).unwrap_or(0) as f32;
                let handle = u32_at(36).unwrap_or(0);
                let Some(me) = self
                    .run(|r, _| r.controlled().map(|ti| r.guid(ti)))
                    .flatten()
                else {
                    return;
                };
                let loaded = {
                    let st = self.st();
                    let Some(i) = st.install.as_ref() else {
                        return;
                    };
                    vtm_game::camera::path::load(&i.res, &i.fs, &path)
                };
                let caller = vtm_game::camera::path::PathCaller {
                    instance: 0,
                    viewer: me as u64,
                };
                if self
                    .camera(|c, _| c.play_path(loaded, speed, caller))
                    .unwrap_or(false)
                    && let Ok(ui) = self.0.ui.try_borrow()
                    && let Ok(mut l) = ui.net.try_borrow_mut()
                {
                    l.remote_path = Some(handle);
                }
            }
            _ => {}
        }
    }
}

impl Camera for Handle {
    fn play_path(&mut self, viewer: Guid, instance: InstanceId, path: &[u8], speed: f32) -> bool {
        // `messages seq` §7.3: a client's viewer gets the path; the host stores the instance for its slot.
        if let Some(k) = self.net_viewer_slot(viewer) {
            let mut b = vtm_mpnet::play_msg::Field::of(path).0.to_vec();
            b.extend_from_slice(&(speed as i64 as u32).to_le_bytes());
            b.extend_from_slice(&(instance as u32).to_le_bytes());
            self.net_send(
                vtm_mpnet::session::To::Slot(k),
                vtm_mpnet::packet::Msg::new(0x2d, b),
                true,
            );
            if let Ok(ui) = self.0.ui.try_borrow()
                && let Ok(mut l) = ui.net.try_borrow_mut()
            {
                l.host.paths.insert(k, instance as u32);
            }
            return true;
        }
        let loaded = {
            let st = self.st();
            let Some(i) = st.install.as_ref() else {
                return false;
            };
            vtm_game::camera::path::load(&i.res, &i.fs, path)
        };
        let caller = vtm_game::camera::path::PathCaller {
            instance: instance as u64,
            viewer: viewer as u64,
        };
        self.camera(|c, _| c.play_path(loaded, speed, caller))
            .unwrap_or(false)
    }

    fn release(&mut self, viewer: Guid) {
        // `messages seq` §7.2.
        if let Some(k) = self.net_viewer_slot(viewer) {
            self.net_send(
                vtm_mpnet::session::To::Slot(k),
                vtm_mpnet::packet::Msg::new(0x2c, vec![1]),
                true,
            );
            return;
        }
        self.camera(|c, v| c.release(v));
    }

    fn setup_cutscene(&mut self, viewer: Guid, a: Guid, b: Guid) {
        // `messages seq` §7: the host holds a client viewer's two targets for its next shot.
        if let Some(k) = self.net_viewer_slot(viewer) {
            if let Ok(ui) = self.0.ui.try_borrow()
                && let Ok(mut l) = ui.net.try_borrow_mut()
            {
                l.host.shot_targets.insert(k, (a as u32, b as u32));
            }
            return;
        }
        let (Some(a), b) = (self.cam_id(a), self.cam_id(b)) else {
            return;
        };
        self.camera(|c, v| c.setup_cutscene(v, a, b));
    }

    fn setup_one_shot(&mut self, a: Guid) {
        let Some(a) = self.cam_id(a) else { return };
        self.camera(|c, v| c.setup_one_shot(v, a));
    }

    fn set_shot(&mut self, viewer: Guid, kind: i32, rise: i32, step: i32, mirror: i32, blend: f32) {
        let (Ok(kind), Ok(rise), Ok(step)) =
            (u8::try_from(kind), u8::try_from(rise), u8::try_from(step))
        else {
            return;
        };
        // `messages seq` §7.1: a client's viewer gets the shot with the two targets the host holds for it.
        if let Some(k) = self.net_viewer_slot(viewer) {
            let (a, b) = self
                .0
                .ui
                .try_borrow()
                .ok()
                .and_then(|u| {
                    u.net
                        .try_borrow()
                        .ok()
                        .and_then(|l| l.host.shot_targets.get(&k).copied())
                })
                .unwrap_or((0, 0));
            let mut m = vec![1, kind, rise, step, u8::from(mirror != 0)];
            m.extend_from_slice(&blend.to_le_bytes());
            m.extend_from_slice(&a.to_le_bytes());
            m.extend_from_slice(&b.to_le_bytes());
            self.net_send(
                vtm_mpnet::session::To::Slot(k),
                vtm_mpnet::packet::Msg::new(0x2b, m),
                true,
            );
            return;
        }
        self.camera(|c, v| c.set_shot(v, kind, rise, step, mirror != 0, blend));
    }

    fn add_fade(&mut self, viewer: Guid, a: f32, b: f32, seconds: f32, back: bool) -> i32 {
        let _ = viewer;
        self.camera(|c, _| c.add_fade(a, b, seconds, back) as i32)
            .unwrap_or(0)
    }

    fn add_flash(
        &mut self,
        thing: Guid,
        a: f32,
        b: f32,
        seconds: f32,
        colour: i32,
        back: bool,
    ) -> i32 {
        let _ = thing;
        self.camera(|c, _| c.add_flash(a, b, seconds, colour as u32, back, false) as i32)
            .unwrap_or(0)
    }

    fn add_filter(&mut self, viewer: Guid, seconds: f32, colour: i32) -> i32 {
        let _ = viewer;
        self.camera(|c, _| c.add_filter(seconds, colour as u32) as i32)
            .unwrap_or(0)
    }

    fn clear_all_effects(&mut self, viewer: Guid) {
        let _ = viewer;
        self.camera(|c, _| c.clear_all_effects());
    }
}

impl Worlds for Handle {
    fn world_loaded(&self, loc: i32) -> bool {
        loc == 0 && self.st().running.is_some()
    }

    fn level_file_name(&self, loc: i32) -> String {
        if loc == 0 {
            self.st().sys.seq.location_name.clone()
        } else {
            String::new()
        }
    }

    fn world_flags(&self, _loc: i32) -> i32 {
        self.st().sys.seq.world_flags
    }

    fn set_world_flags(&mut self, _loc: i32, word: i32) {
        self.st().sys.seq.world_flags = word;
    }

    fn num_sectors(&self, _loc: i32) -> i32 {
        self.run(|r, _| r.world.sectors.len() as i32).unwrap_or(0)
    }

    fn num_materials(&self, _loc: i32) -> i32 {
        self.run(|r, _| r.world.level.materials.len() as i32)
            .unwrap_or(0)
    }
    fn world_first_thing(&self, loc: i32) -> Guid {
        let _ = loc;
        self.run(|r, _| r.entry_order().last().copied().unwrap_or(0))
            .unwrap_or(0)
    }

    fn last_emitter_render_count(&self) -> i32 {
        // `natives seq` rev 8 §9:
        // the renderer's particle statistic, which nothing in the game sets, so 0 always; the console's frame-rate
        // line shows the same counter.
        0
    }
    fn create_treasure(
        &mut self,
        _loc: i32,
        class: i32,
        _pos: [f32; 3],
        _angles: [f32; 3],
        force: bool,
    ) -> Guid {
        // items §8.3: one roll, the item kept outside every world.
        self.rpg()
            .map_or(0, |r| r.items.create_treasure(class, force))
    }
    // `natives seq` rev 7 §10.2, `save` rev 13 §6.2: the word belongs to the world of the location the
    // sector id names (the current one or another resident one): the level file's word as scripts see it
    // unless that world holds a changed one.
    fn sector_flags(&self, loc: i32, sector: i32) -> i32 {
        self.location_world(loc, |r| {
            let i = usize::try_from(sector).ok()?;
            match r.world.sector_words.get(&i) {
                Some(&w) => Some(w as i32),
                None => r
                    .world
                    .level
                    .sectors
                    .get(i)
                    .map(|s| vtm_game::save::head::level_sector_flags(s) as i32),
            }
        })
        .flatten()
        .unwrap_or(0)
    }

    fn set_sector_flags(&mut self, loc: i32, sector: i32, word: i32) {
        self.location_world(loc, |r| {
            if let Ok(i) = usize::try_from(sector)
                && i < r.world.level.sectors.len()
            {
                r.world.sector_words.insert(i, word as u32);
            }
        });
    }

    fn sector_vertices(&self, _loc: i32, sector: i32) -> i32 {
        self.level_sector(sector, |s| s.vertices.len() as i32)
    }
    fn sector_surfaces(&self, _loc: i32, sector: i32) -> i32 {
        self.level_sector(sector, |s| s.surfaces.len() as i32)
    }
    fn sector_portals(&self, _loc: i32, sector: i32) -> i32 {
        self.level_sector(sector, |s| s.portals.len() as i32)
    }
    fn sector_regions(&self, _loc: i32, sector: i32) -> i32 {
        self.run(|r, _| {
            r.world.sectors.get(sector as usize).map_or(0, |s| {
                s.regions.iter().filter(|&&ti| !r.gone[ti]).count() as i32
            })
        })
        .unwrap_or(0)
    }
    fn sector_first_thing(&self, loc: i32, sector: i32) -> Guid {
        let _ = loc;
        self.run(|r, _| {
            (0..r.world.things.len())
                .rev()
                .find(|&i| !r.gone[i] && r.world.things[i].sector == Some(sector as usize))
                .map_or(0, |i| r.guid(i))
        })
        .unwrap_or(0)
    }

    fn set_sector_portals_enabled(&mut self, _loc: i32, sector: i32, enabled: bool) {
        // The mark is kept for the visibility walk; this build's walk does not read it yet (natives_seq §10.3, D).
        let mut st = self.st();
        if enabled {
            st.sys.seq.portals_disabled.remove(&sector);
        } else {
            st.sys.seq.portals_disabled.insert(sector);
        }
    }
    fn sector_contains(&self, _loc: i32, sector: i32, pos: [f32; 3]) -> bool {
        self.run(|r, _| {
            r.world
                .sectors
                .get(sector as usize)
                .is_some_and(|s| s.contains(pos))
        })
        .unwrap_or(false)
    }
    fn region_flags(&self, thing: Guid) -> Option<i32> {
        if let Some(&f) = self.st().sys.seq.region_flags.get(&thing) {
            return Some(f);
        }
        // The word starts as the region's template modifier 91 (natives_seq §11, load §4.3).
        self.on(thing, |r, ti, i| {
            let t = &r.world.things[ti];
            t.is_region(&i.codex).then(|| {
                vtm_game::world::modifiers::find(&t.modifiers, REGION_FLAGS_MODIFIER)
                    .map_or(0, |m| m.int())
            })
        })
        .flatten()
    }

    fn set_region_flags(&mut self, thing: Guid, word: i32) {
        self.st().sys.seq.region_flags.insert(thing, word);
        // The region test of movement §9.1 reads the word (REGION_NOTRACKING).
        self.run(|r, _| {
            r.region_flags.insert(thing, word);
        });
    }
}

impl Teleports for Handle {
    fn template_exists(&self, name: &[u8]) -> bool {
        let st = self.st();
        st.install.as_ref().is_some_and(|i| {
            vtm_game::world::modifiers::collect_template(name, &i.tables.templates).is_ok()
        })
    }
    fn create_teleport(
        &mut self,
        thing: Guid,
        template1: &[u8],
        template2: &[u8],
        duration: i32,
        flags: i32,
    ) {
        // §6.6 rev 4 (the native has checked the thing and the templates; its result is true whether or not a
        // teleport is made).
        self.teleport_create(thing, template1, template2, duration, flags);
    }
    fn activate_teleport(&mut self, teleport: i32, player: Guid) {
        // §6.6 rev 4: the first argument is the id of an end thing (the native has checked the player).
        self.teleport_activate(teleport, player);
    }
}

impl Things for Handle {
    fn thing_type(&self, thing: Guid) -> Option<i32> {
        self.on(thing, |r, ti, _| r.world.things[ti].thing_type)
    }

    fn thing_location(&self, thing: Guid) -> Option<i32> {
        self.on(thing, |_, _, _| ())?;
        let st = self.st();
        Some(
            st.chron
                .as_ref()
                .and_then(|c| c.live_loc)
                .map_or(0, |l| l as i32),
        )
    }
}

/// The location save of a location start (contract §7.2 step 3, §7.4): `save(0)` on the script of each saved thing,
/// in the given order, each with its own write stream; the bytes are kept as the location's saved script data.
pub fn save_world(h: &Handle, host: &vtm_script::events::ScriptHost, things: &[Guid]) {
    use vtm_script::events::{Arg, Callback, Event, Target};
    for &g in things {
        let Some(id) = host.own_script(g) else {
            continue;
        };
        h.st().sys.seq.stream.open_write();
        host.deliver(&Event {
            callback: Callback::Save,
            target: Target::Instance(id),
            args: vec![Arg::Int(0)],
        });
        let bytes = h.st().sys.seq.stream.close();
        h.st().sys.seq.saved.insert(id, bytes);
    }
}
