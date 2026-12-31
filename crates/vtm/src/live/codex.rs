//! The services behind the `Codex`, `CodexSystem` and `CodexConsole` natives over the live state
//!

use std::collections::HashMap;

use vtm_game::services::codex::*;
use vtm_script::bridge::{Guid, InstanceId};

use super::{Handle, UiCommand};

/// Script-only state of this group's systems.
#[derive(Default)]
pub struct CodexState {
    pub ai_main_flags: i32,
    pub weather: Vec<u8>,
    /// Unknown string keys looked up so far (they become known, `strings` §4).
    pub unknown: HashMap<Vec<u8>, Vec<u8>>,
    pub time_scale: Option<f32>,
    /// Shops by keeper: their flag word.
    pub shops: HashMap<Guid, i32>,
    /// The timed messages.
    pub messages: MessageTable,
    /// A time scale set by a script, for the frame clock from the next frame on; taken by the game.
    pub pending_scale: Option<f32>,
    /// The message log of the status bar: its lines with their colours (`None`: the default colour), oldest
    /// first.
    pub log: Vec<(Vec<u8>, Option<u32>)>,
    /// The floating texts shown by scripts, oldest first.
    pub float_texts: Vec<FloatText>,
    /// The light-style switches: process-wide, not reset by a location change.
    pub styles: crate::scene3d::LightStyles,
}

/// Lines kept in the message log.
pub const LOG_LINES: usize = 100;

/// A console line split into its command word and argument: only the first 255 bytes count;
/// separators are space, comma, tab, line feed and carriage return; one separator ends the word, the argument is the
/// rest up to the next line end, with leading line ends skipped. `None` for an empty line.
pub fn split_command(line: &[u8]) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    let line = &line[..line.len().min(255)];
    let sep = |c: u8| matches!(c, b' ' | b',' | b'\t' | b'\n' | b'\r');
    let start = line.iter().position(|&c| !sep(c))?;
    let rest = &line[start..];
    let end = rest.iter().position(|&c| sep(c)).unwrap_or(rest.len());
    let word = rest[..end].to_vec();
    let after = rest.get(end + 1..).unwrap_or(&[]);
    let lead = after
        .iter()
        .position(|&c| c != b'\n' && c != b'\r')
        .unwrap_or(after.len());
    let arg = &after[lead..];
    let stop = arg
        .iter()
        .position(|&c| c == b'\n' || c == b'\r')
        .unwrap_or(arg.len());
    let arg = &arg[..stop];
    Some((word, (!arg.is_empty()).then(|| arg.to_vec())))
}

/// The layout file of a pane (`natives codex` §16.2: inventory = `inventoryPane.nui`, character =
/// `characterPane.nui`, status = `statusBarSP.nui` in a single-player game).
fn pane_file(p: Pane) -> &'static str {
    match p {
        Pane::Inventory => "inventoryPane.nui",
        Pane::Character => "characterPane.nui",
        Pane::Status => STATUS_PANE,
    }
}

/// The single-player status bar.
const STATUS_PANE: &str = "statusBarSP.nui";

impl ScriptInstances for Handle {
    fn instance_exists(&self, id: InstanceId) -> bool {
        self.host().is_some_and(|h| h.instance(id).is_some())
    }
}

impl ThingTypes for Handle {
    fn thing_type(&self, thing: Guid) -> Option<i32> {
        self.on(thing, |r, ti, _| r.world.things[ti].thing_type)
    }
}

impl Strings for Handle {
    fn lookup(&self, key: &[u8]) -> Lookup {
        if let Some(t) = self.string_table(key) {
            return Lookup {
                text: t,
                known: true,
            };
        }
        let mut st = self.st();
        let known = st.sys.codex.unknown.contains_key(key);
        st.sys.codex.unknown.insert(key.to_vec(), key.to_vec());
        Lookup {
            text: key.to_vec(),
            known,
        }
    }
}

impl TimedMessages for Handle {
    fn add(&self, message: TimedMessage) -> i32 {
        let now = self.st().game_ms as u32;
        self.st().sys.codex.messages.add(now, message)
    }

    fn remove_by_serial(&self, serial: i32) {
        self.st().sys.codex.messages.remove_by_serial(serial);
    }

    fn remove_kind(&self, kind: MessageKind) {
        self.st().sys.codex.messages.remove_kind(kind);
    }
}

impl Handle {
    /// Adds a line to the message log.
    pub fn log_print(&self, line: &[u8], color: Option<u32>) {
        let mut st = self.st();
        let log = &mut st.sys.codex.log;
        log.push((line.to_vec(), color));
        if log.len() > LOG_LINES {
            let n = log.len() - LOG_LINES;
            log.drain(..n);
        }
    }
}

impl MessageLog for Handle {
    fn print(&self, line: &[u8], color: Option<u32>) {
        self.log_print(line, color);
    }
    fn clear(&self) {
        self.st().sys.codex.log.clear();
    }
}

impl ScreenMessages for Handle {
    fn show(&self, text: FloatText) {
        self.st().sys.codex.float_texts.push(text);
    }
    fn clear_all(&self) {
        self.st().sys.codex.float_texts.clear();
        // §12, `2d` §9 "Removal of all messages": every screen message, the engine's own (location
        // captions) included, goes; the UI carries it out in the order of its commands (an end-game notice queued
        // after the clear stays).
        self.0
            .ui
            .borrow_mut()
            .commands
            .push(super::UiCommand::ClearMessages);
    }
}

impl Handle {
    /// Queues a material request for the renderer: it is applied at the next frame
    /// drawn of the running location, to the material if it is loaded then; without a running location nothing.
    fn material_request(&self, material: &[u8], op: crate::scene3d::materials::MaterialOp) {
        let r = crate::scene3d::materials::MaterialRequest {
            material: material.to_vec(),
            op,
        };
        self.run(|run, _| run.scene.material_requests.borrow_mut().push(r));
    }
}

impl Materials for Handle {
    fn set_frame(&self, material: &[u8], frame: u8) {
        use crate::scene3d::materials::MaterialOp;
        self.material_request(material, MaterialOp::SetFrame(frame));
    }
    fn page_flip(&self, material: &[u8], interval_ms: i32) {
        use crate::scene3d::materials::MaterialOp;
        self.material_request(material, MaterialOp::PageFlip(interval_ms));
    }
    fn flicker(&self, material: &[u8], style: Option<u8>) {
        use crate::scene3d::materials::MaterialOp;
        self.material_request(material, MaterialOp::Flicker(style));
    }
    fn glow_ramp(&self, material: &[u8], style: Option<u8>) {
        use crate::scene3d::materials::MaterialOp;
        self.material_request(material, MaterialOp::GlowRamp(style));
    }
    fn slide(&self, material: &[u8], u_per_s: f32, v_per_s: f32, layer: u8) {
        use crate::scene3d::materials::MaterialOp;
        self.material_request(
            material,
            MaterialOp::Slide {
                u: u_per_s,
                v: v_per_s,
                layer,
            },
        );
    }
    /// `preload` has no visible effect.
    fn playback(&self, material: &[u8], video: &[u8], _preload: bool, looped: bool, show: bool) {
        use crate::scene3d::materials::MaterialOp;
        self.material_request(
            material,
            MaterialOp::Playback {
                video: video.to_vec(),
                looped,
                show,
            },
        );
    }
}

impl LightStyles for Handle {
    fn set_enabled(&self, style: u8, on: bool) {
        // Styles ≥ 32 change nothing.
        let s = usize::from(style);
        if s >= crate::scene3d::STYLES {
            return;
        }
        let styles = {
            let mut st = self.st();
            st.sys.codex.styles.on[s] = on;
            st.sys.codex.styles
        };
        // The state is process-wide; the running location's scene draws with it.
        self.run(|r, _| r.scene.styles = styles);
    }
}

impl Weather for Handle {
    fn weather(&self) -> Vec<u8> {
        self.st().sys.codex.weather.clone()
    }

    fn set_weather(&self, name: &[u8]) {
        // `natives codex` §13.3: stored, then, when a location is running, `weatherchanged()` to the scripts of the
        // current world's things and the chronicle scripts, nested in the call. Rev 12: a location is running
        // when the game has a current location whose world is loaded, from the moment the entry makes it current
        // (before its scene begins); a set by the constructors of a chronicle change (the chronicle scripts', the new
        // location's things') raises nothing, the new chronicle having no current location yet.
        let running = {
            let mut st = self.st();
            st.sys.codex.weather = name.to_vec();
            st.running.is_some() && st.chron.as_ref().is_none_or(|c| c.locs.current().is_some())
        };
        if running {
            self.deliver_now(&vtm_script::events::Event::weatherchanged());
        }
    }
}

impl Preload for Handle {
    fn preload_model(&self, name: &[u8]) -> bool {
        // Loaded with its materials and released at once: a later use reads it again (the engine keeps no
        // separate cache here). §13.4: "with its materials": the material scripts and the bitmaps they name.
        let st = self.st();
        let Some(i) = st.install.as_ref() else {
            return false;
        };
        let Some(nod) = vtm_game::anim::clip::load_model(&i.fs, &i.res, name) else {
            return false;
        };
        crate::scene3d::loads::preload_model_materials(i, &nod.materials);
        true
    }
    fn preload_template(&self, name: &[u8]) -> bool {
        // The created-and-shut-down thing leaves nothing behind that a script or the dump can see; only whether the
        // template exists is observable (D).
        let st = self.st();
        let Some(i) = st.install.as_ref() else {
            return false;
        };
        vtm_game::world::modifiers::collect_template(name, &i.tables.templates).is_ok()
    }
}

impl AiMainFlags for Handle {
    fn main_flags(&self) -> i32 {
        self.st().sys.codex.ai_main_flags
    }

    fn set_main_flags(&self, word: i32) {
        self.st().sys.codex.ai_main_flags = word;
    }
}

impl Shops for Handle {
    fn add(&self, shop: ShopRequest) -> bool {
        // `scripts` §6.2: refused on a network game's client (false).
        if self.net_client() {
            return false;
        }
        // natives_codex §8: both rates > 0 and a known keeper; the shop itself is the item system's.
        if !(shop.buy_rate > 0.0 && shop.sell_rate > 0.0)
            || self.on(shop.keeper, |_, _, _| ()).is_none()
        {
            return false;
        }
        let keeper = shop.keeper;
        let flags = shop.flags;
        let ok = self.rpg().is_some_and(|r| r.items.add_shop(&shop));
        if ok {
            self.st().sys.codex.shops.insert(keeper, flags);
            self.load_offer_icons(Some(keeper));
        }
        ok
    }
    fn execute(&self, owner: InstanceId, keeper: Guid, flags: i32) -> bool {
        // `scripts` §6.2: refused on a network game's client (false).
        if self.0.ui.borrow().shop.is_some() || self.net_client() {
            return false;
        }
        let Some(rpg) = self.rpg() else { return false };
        if !rpg.items.open_trade(owner, keeper, flags) {
            return false;
        }
        self.st().sys.codex.shops.insert(keeper, flags);
        let want = flags & 4 != 0;
        self.0.ui.borrow_mut().shop = Some((want.then_some(owner), false));
        true
    }
    fn execute_for(&self, owner: InstanceId, keeper: Guid, customer: Guid, flags: i32) -> bool {
        // `messages seq` §6.1: on the host a client player's shop opens on its side.
        if self.net_hosting()
            && let Some(k) = self.net_client_slot(customer)
        {
            return self.net_open_remote_shop(k, owner, keeper, customer, flags);
        }
        Shops::execute(self, owner, keeper, flags)
    }

    fn refill_all(&self) {
        if let Some(r) = self.rpg() {
            r.items.refill_all();
        }
        self.load_offer_icons(None);
    }
}

impl Handle {
    /// `messages seq` §6.1 on the host: the keeper's shop takes the client customer (refused while it has one),
    /// and `0x42` goes to its slot: the store file, the title key, the keeper, the owner's handle, the shop's flags
    /// before, the rates, the mask and the copies left of its first entries (at most 128). The host opens nothing.
    fn net_open_remote_shop(
        &self,
        k: u8,
        owner: InstanceId,
        keeper: Guid,
        customer: Guid,
        flags: i32,
    ) -> bool {
        use vtm_mpnet::play_msg::Field;
        let Some(rpg) = self.rpg() else { return false };
        let Some(shop) = rpg.items.shop(keeper) else {
            return false;
        };
        let Some(before) = rpg.items.open_remote_trade(owner, keeper, customer, flags) else {
            return false;
        };
        let mut b = Field::of(&shop.file).0.to_vec();
        b.extend_from_slice(&Field::of(&shop.title_key).0);
        b.extend_from_slice(&(keeper as u32).to_le_bytes());
        b.extend_from_slice(&(owner as u32).to_le_bytes());
        b.extend_from_slice(&(before as u32).to_le_bytes());
        b.extend_from_slice(&shop.buy_rate.to_le_bytes());
        b.extend_from_slice(&shop.sell_rate.to_le_bytes());
        b.extend_from_slice(&(shop.buy_mask as u32).to_le_bytes());
        let n = shop.entries.len().min(128);
        b.push(n as u8);
        for e in &shop.entries[..n] {
            b.push(e.left.min(127) as u8);
        }
        self.net_send(
            vtm_mpnet::session::To::Slot(k),
            vtm_mpnet::packet::Msg::new(0x42, b),
            true,
        );
        if let Ok(ui) = self.0.ui.try_borrow()
            && let Ok(mut l) = ui.net.try_borrow_mut()
        {
            l.host.shops.insert(k, (keeper as u32, owner as u32));
        }
        true
    }

    /// `messages seq` §6.1 on a client: the host's shop for the controlled character: the keeper (a character or
    /// player) gets the shop as `AddBuySell` would (kept when it has the same store file), the copies left of its first
    /// entries from the message, and the trade screen opens with flags 0.
    pub(crate) fn net_shop_from_host(&self, b: &[u8]) {
        if b.len() < 89 {
            return;
        }
        let n = usize::from(b[88]).min(128);
        if b.len() < 89 + n {
            return;
        }
        let field = |s: &[u8]| -> Vec<u8> { s.iter().take_while(|&&x| x != 0).copied().collect() };
        let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let keeper = u32_at(64) as Guid;
        let me = self
            .run(|r, _| r.controlled().map(|ti| r.guid(ti)))
            .flatten();
        if me.is_none_or(|m| self.net_location_of(m).is_none()) || !self.net_actor_thing(keeper) {
            return;
        }
        let Some(rpg) = self.rpg() else { return };
        let req = ShopRequest {
            owner: 0,
            file: field(&b[0..32]),
            keeper,
            title_key: field(&b[32..64]),
            flags: u32_at(72) as i32,
            buy_rate: f32::from_bits(u32_at(76)),
            sell_rate: f32::from_bits(u32_at(80)),
            buy_mask: u32_at(84) as i32,
        };
        if !rpg.items.add_shop(&req) {
            return;
        }
        self.st().sys.codex.shops.insert(keeper, req.flags);
        self.load_offer_icons(Some(keeper));
        let left: Vec<i8> = b[89..89 + n].iter().map(|&x| x as i8).collect();
        rpg.items.set_shop_left(keeper, &left);
        if self.0.ui.borrow().shop.is_some() || !rpg.items.open_trade(0, keeper, 0) {
            return;
        }
        self.0.ui.borrow_mut().shop = Some((None, false));
        if let Ok(ui) = self.0.ui.try_borrow()
            && let Ok(mut l) = ui.net.try_borrow_mut()
        {
            l.remote_shop = Some(crate::netplay::RemoteShop {
                keeper: keeper as u32,
                flags: u32_at(72),
                handle: u32_at(68),
            });
        }
    }

    /// `messages seq` §6.2 on a client: the host's answer to a buy (the new item takes the host's id) or a sale,
    /// applied while the trade screen is open.
    pub(crate) fn net_trade_from_host(&self, b: &[u8]) {
        let Some(&kind) = b.first() else { return };
        let open = self
            .0
            .ui
            .try_borrow()
            .ok()
            .is_some_and(|u| u.net.try_borrow().is_ok_and(|l| l.remote_shop.is_some()));
        let Some(rpg) = self.rpg() else { return };
        if !open || !rpg.items.trade_open() {
            return;
        }
        let u32_at = |i: usize| {
            b.get(i..i + 4)
                .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        };
        match kind {
            0 => {
                let (Some(offer), Some(id)) = (u32_at(1), u32_at(5)) else {
                    return;
                };
                let Some(t) = rpg.items.trade() else { return };
                let template = rpg.items.shop(t.keeper).and_then(|s| {
                    s.entries
                        .get(offer as usize)
                        .and_then(|e| e.offer.as_ref())
                        .map(|o| String::from_utf8_lossy(&o.rolled.template.name).into_owned())
                });
                let Some(template) = template else { return };
                self.net_reserve_id(&template, id as Guid);
                rpg.items.trade_apply_buy(offer as usize);
                self.net_release_id(&template, id as Guid);
            }
            1 => {
                let Some(item) = u32_at(1) else { return };
                if rpg.items.is_item(item as Guid) {
                    rpg.items.trade_apply_sell(item as Guid);
                }
            }
            _ => {}
        }
        self.0.ui.borrow_mut().dirty = true;
    }
}

impl Handle {
    /// The offers of a shop are built items: their inventory icons load with them (`load` §3.2,
    /// id 19 and its `_r` variant; O: `conv_choice`, the 34 icons of the smithy's offers first seen at the checkpoint
    /// after `AddBuySell`). `None`: every shop (a refill).
    fn load_offer_icons(&self, keeper: Option<Guid>) {
        let Some(rpg) = self.rpg() else { return };
        let shops = match keeper {
            Some(k) => rpg.items.shop(k).into_iter().collect(),
            None => rpg
                .items
                .shop_records()
                .iter()
                .filter_map(|r| rpg.items.shop(r.owner))
                .collect::<Vec<_>>(),
        };
        let icons: Vec<Vec<u8>> = shops
            .iter()
            .flat_map(|s| s.entries.iter())
            .filter_map(|e| e.offer.as_ref().map(|o| o.rolled.template.icon.clone()))
            .collect();
        self.run(|_, i| {
            for icon in &icons {
                crate::scene3d::loads::load_icon_named(i, icon);
            }
        });
    }
}

impl ReadingTexts for Handle {
    fn execute(&self, owner: InstanceId, reader: Guid, name: &[u8]) -> bool {
        // `scripts` §6.2: on a network game's client true, nothing shown.
        if self.net_client() {
            return true;
        }
        // `messages seq` §9.3: on the host, a reader held by a client slot gets the screen on its side (`0x26`);
        // the host shows nothing.
        if self.net_hosting()
            && let Some(k) = self.net_client_slot(reader)
        {
            let m = vtm_mpnet::play_msg::Reading {
                handle: owner as u32,
                reader: reader as u32,
                item: owner as u32,
                entry: vtm_mpnet::play_msg::Field::of(name),
            }
            .msg();
            self.net_send(vtm_mpnet::session::To::Slot(k), m, true);
            return true;
        }
        // §9.1: the episode text of the current manifest in the reading screen (`live::story`). Every
        // call switches the music duck on, which cuts the music and ambient levels; a failed call keeps it (natives_misc
        // §4.4 rule 2; O `m5/natives_r3_probe` s 12–17).
        self.open_reading(Some(owner), reader, name)
    }
}

impl Videos for Handle {
    fn request(&self, owner: InstanceId, file: &[u8], param: i32) {
        // §9.2, startup_loop §6.4: a full-screen video at the end of the frame (`live::story`); with videos off the
        // requester is told at once.
        self.request_video(owner, file, param);
    }
}

impl Cutscenes for Handle {
    fn begin(&self, _viewer: Guid) {
        // Only when the camera is not already in shot mode; entering shot mode closes the status bar.
        self.camera_do(|c| {
            if c.holds() || c.mode() != vtm_game::camera::CameraMode::Shot {
                c.begin_cutscene();
            }
        });
    }
    fn end(&self, viewer: Guid) {
        // `scripts` §5.5: a client's viewer gets the release.
        if let Some(k) = self.net_viewer_slot(viewer) {
            self.net_send(
                vtm_mpnet::session::To::Slot(k),
                vtm_mpnet::packet::Msg::new(0x2c, vec![1]),
                true,
            );
            return;
        }
        self.camera_release();
    }
}

impl Clock for Handle {
    fn game_time_ms(&self) -> u32 {
        self.st().game_ms as u32
    }

    fn local_time(&self) -> LocalTime {
        // The pinned calendar time of test mode (scenario_format §3).
        LocalTime {
            year: 2000,
            month: 6,
            day: 30,
            hour: 12,
            minute: 0,
            second: 0,
            millisecond: 0,
        }
    }
    fn time_scale(&self) -> f32 {
        self.st().sys.codex.time_scale.unwrap_or(1.0)
    }

    fn set_time_scale(&self, scale: f32) {
        let mut st = self.st();
        st.sys.codex.time_scale = Some(scale);
        st.sys.codex.pending_scale = Some(scale);
    }
}

impl Panes for Handle {
    fn pane_open(&self, pane: Pane) -> bool {
        let f = pane_file(pane).to_ascii_lowercase();
        let stem = f.trim_end_matches(".nui").to_owned();
        self.0.ui.borrow().open.contains(&stem)
    }

    fn set_pane_open(&self, pane: Pane, open: bool) {
        let mut ui = self.0.ui.borrow_mut();
        ui.commands.push(UiCommand::Pane {
            file: pane_file(pane).to_owned(),
            open,
        });
        // §16.2: as the player's key does, opening inventory or character also opens the status bar (rev 11, O
        // `menus` t 298, 310: no further condition).
        if open && pane != Pane::Status && !ui.open.iter().any(|p| p == "statusbarsp") {
            ui.commands.push(UiCommand::Pane {
                file: STATUS_PANE.to_owned(),
                open: true,
            });
        }
    }

    fn message_box(&self, _text: &[u8]) -> bool {
        // One box at a time: open, or about to be opened by this frame's UI commands.
        let mut ui = self.0.ui.borrow_mut();
        let pending = ui.commands.iter().any(|c| {
            matches!(c, UiCommand::Pane { file, open: true } if file.eq_ignore_ascii_case(MESSAGE_BOX))
        });
        if pending || ui.open.iter().any(|p| p == "messagebox") {
            return false;
        }
        ui.commands.push(UiCommand::Pane {
            file: MESSAGE_BOX.to_owned(),
            open: true,
        });
        true
    }
}

/// The layout of `CodexSystem.MessageBox`.
const MESSAGE_BOX: &str = "messageBox.nui";

impl Console for Handle {
    /// `CodexConsole.Execute` (natives_codex §17.4): as a typed and confirmed line of the console.
    fn execute(&self, line: &[u8]) -> bool {
        self.console_line(line)
    }
}
