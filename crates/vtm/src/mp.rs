//! The game state behind the multiplayer screens (`mp screens`, `mp files`,
//! `lan lobby`, `session` part 1): the character files of the run's `Crypt` folder, the
//! loaded character, the `[multiplayer]` keys of `masquerade.ini`, the LAN lobby and the forming game, as
//! [`vtm_game::ui::MpHost`] for the screens of `vtm_game::ui::mp`.
//!
//! Nothing of this runs before a multiplayer screen asks for it: the install's tables are opened at the first use,
//! and the lobby's socket and the DirectPlay session exist only while the lobby is open, so a
//! run that never opens the lobby binds no socket.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use vtm_formats::strings::StringTables;
use vtm_game::mp::{Crypt, MpCharacter, chronicle_list, clan_list, model_list};
use vtm_game::rpg::party::rank::ActorType;
use vtm_game::save::store::OpenEvent;
use vtm_game::ui::mp::{
    CharacterRow, Details, JoinCheck, LobbyState, LobbyUpdate, MpHost, PaneText, PlayUpdate, Roster,
};
use vtm_game::world::Install;
use vtm_platform::cfg::Profile;
use vtm_platform::fs::GameFs;

use crate::data::GameData;
use crate::mpnet::{NetMode, Network};

/// `masquerade.ini` section and key of `mp files` §3.
const SECTION: &[u8] = b"multiplayer";
const LASTPLAYER: &[u8] = b"lastplayer";

/// The multiplayer state of a run.
pub struct MpState {
    /// The run's game folder (`Crypt`, `masquerade.ini`).
    dir: PathBuf,
    /// The install.
    game: PathBuf,
    install: Option<Rc<Install>>,
    tables: Option<StringTables>,
    loaded: Option<MpCharacter>,
    /// The character set aside while the create screen is open.
    aside: Option<Option<MpCharacter>>,
    models: Vec<Vec<u8>>,
    clans: Vec<Vec<u8>>,
    /// The create screen's chosen clan and type.
    create_clan: Option<Vec<u8>>,
    create_kind: ActorType,
    /// The lobby and the session (`net/`).
    net: Network,
    /// The character files opened for writing since the last [`MpState::take_opens`] (the `files` stream).
    opens: Vec<OpenEvent>,
    /// The lobby's lines and boxes of the updates made while the lobby pane was closed (in play): shown when it opens
    /// again.
    held: LobbyUpdate,
    /// The lobby clock never goes back: the game clock restarts when a location begins,
    /// the network's periods go on (the last reading and the offset added since).
    clock: (u64, u64),
    /// The character view of the select and create screens, when the run draws.
    view: Option<crate::charview::CharView>,
}

impl MpState {
    /// The state of a run whose game folder is `dir` over the install `game`; `net` chooses the sockets of the
    /// lobby and the session (the game's own ports, or an in-memory LAN for the tests).
    pub fn new(dir: &Path, game: &Path, net: NetMode) -> MpState {
        MpState {
            dir: dir.to_path_buf(),
            game: game.to_path_buf(),
            install: None,
            tables: None,
            loaded: None,
            aside: None,
            models: Vec::new(),
            clans: Vec::new(),
            create_clan: None,
            create_kind: ActorType::Vampire,
            net: Network::new(net),
            opens: Vec::new(),
            held: LobbyUpdate::default(),
            clock: (0, 0),
            view: None,
        }
    }

    /// The character view of the select and create screens is published in `slot` for the presenter.
    pub fn with_character_view(mut self, slot: crate::scene3d::SharedMenuView) -> MpState {
        self.view = Some(crate::charview::CharView::new(slot));
        self
    }

    /// The lobby clock of a reading of the game clock (never going back).
    fn net_clock(&mut self, now_ms: u64) -> u64 {
        let (last, offset) = &mut self.clock;
        if now_ms < *last {
            *offset += *last - now_ms;
        }
        *last = now_ms;
        now_ms + *offset
    }

    /// The link to the running game (`crate::netplay`): a joined client's world reaches the game through it.
    pub fn set_net_link(&mut self, link: crate::netplay::NetLink) {
        self.net.set_link(link);
    }

    /// The UI's link to the game: the host's world in play reads the live state through it (`crate::nethost`).
    pub fn set_ui_link(&mut self, ui: crate::live::UiLink) {
        self.net.set_ui_link(ui);
    }

    /// One session update with the string tables.
    fn net_update(&mut self, now_ms: u64) -> LobbyUpdate {
        let now_ms = self.net_clock(now_ms);
        let mut tables = std::mem::take(self.tables());
        let character = self.loaded.clone();
        let u = self
            .net
            .update(now_ms, character.as_ref(), self.install.clone(), &mut |k| {
                tables.lookup(k.as_bytes())
            });
        self.tables = Some(tables);
        self.after_update();
        u
    }

    fn install(&mut self) -> Option<Rc<Install>> {
        if self.install.is_none() {
            match Install::open(&self.game) {
                Ok(i) => self.install = Some(Rc::new(i)),
                Err(e) => log::warn!("multiplayer: the install cannot be read: {e}"),
            }
        }
        self.install.clone()
    }

    fn tables(&mut self) -> &mut StringTables {
        if self.tables.is_none() {
            self.tables = Some(
                GameData::open(&self.game, None)
                    .map(|d| d.start_tables())
                    .unwrap_or_default(),
            );
        }
        self.tables.as_mut().expect("tables")
    }

    /// The string-table text of a key.
    pub(crate) fn text_of(&mut self, key: &[u8]) -> Vec<u8> {
        self.tables().lookup(key)
    }

    fn crypt(&self) -> Option<Crypt> {
        Crypt::new(&self.dir).ok()
    }

    fn profile(&self) -> Option<(GameFs, Profile)> {
        let fs = GameFs::new(&self.dir).ok()?;
        let p = Profile::masquerade(&fs);
        Some((fs, p))
    }

    /// The character files opened since the last call, for the `files` stream.
    pub fn take_opens(&mut self) -> Vec<OpenEvent> {
        std::mem::take(&mut self.opens)
    }

    /// The loaded character, for the network side.
    pub(crate) fn character(&self) -> Option<&MpCharacter> {
        self.loaded.as_ref()
    }

    /// The install's tables, opened at the first use.
    pub(crate) fn install_rc(&mut self) -> Option<Rc<Install>> {
        self.install()
    }

    /// The loaded character takes what the running game of the session holds of its player, when
    /// one runs; `record` when the game was already left.
    fn take_from_game(&mut self, record: Option<crate::mpnet::OwnRecord>) {
        let Some((rec, host)) = record.or_else(|| self.net.own_record()) else {
            return;
        };
        let Some(install) = self.install() else {
            return;
        };
        if let Some(c) = &mut self.loaded {
            c.after_game(&install, &rec, host);
        }
    }

    /// A leave of the session: the character taken from the game, then its file written.
    fn write_at_leave(&mut self, record: Option<crate::mpnet::OwnRecord>) {
        self.take_from_game(record);
        self.write();
    }

    /// The leaves the session brought about in the last update (§6.1 item 2: the host gone, kicked, the session lost,
    /// a refused join) write the character file.
    fn after_update(&mut self) {
        if let Some(rec) = self.net.take_left() {
            self.drop_chronicle();
            self.write_at_leave(rec);
        }
    }

    /// The program closes: while in a session, the character file is written as at a
    /// leave.
    pub fn program_closing(&mut self) {
        if self.net.in_session() {
            self.write_at_leave(None);
        }
    }

    /// The program ends: it waits for the sessions still closing until their leave is out
    /// (`Network::wait_closing`).
    pub fn finish_sessions(&mut self) {
        self.net.wait_closing();
    }

    /// Writes the loaded character's file.
    fn write(&mut self) {
        let Some(c) = self.loaded.clone() else { return };
        let Some(crypt) = self.crypt() else { return };
        let mut tables = std::mem::take(self.tables());
        let r = crypt.write(&c, &mut |k| tables.lookup(k.as_bytes()));
        self.tables = Some(tables);
        self.opens.push(OpenEvent {
            mode: 'w',
            ok: r.is_ok(),
            path: format!(
                "crypt/{}.npf",
                String::from_utf8_lossy(&c.file_name).to_ascii_lowercase()
            ),
        });
        if let Err(e) = r {
            log::warn!(
                "multiplayer: writing the character file {}: {e}",
                String::from_utf8_lossy(&c.file_name)
            );
        }
    }

    fn kind_of(k: u8) -> ActorType {
        ActorType::from_value(i32::from(k))
    }

    /// The copy of the run's character files and `masquerade.ini` into `out` (the debug output `VTM_MP_FILES`).
    pub fn keep_files(&self, out: &Path) {
        let _ = std::fs::create_dir_all(out);
        if let Ok(rd) = std::fs::read_dir(self.dir.join("Crypt")) {
            for e in rd.flatten() {
                let _ = std::fs::copy(e.path(), out.join(e.file_name()));
            }
        }
        let _ = std::fs::copy(self.dir.join("masquerade.ini"), out.join("masquerade.ini"));
    }

    fn make(&mut self, model: usize, name: &[u8], clan: Option<Vec<u8>>, kind: ActorType) {
        self.loaded = None;
        if let Some(v) = self.view.as_mut() {
            v.clear();
        }
        let Some(install) = self.install() else {
            return;
        };
        let Some(template) = self.models.get(model).cloned() else {
            return;
        };
        let clan = if kind == ActorType::Human { None } else { clan };
        match MpCharacter::create_with_cash(&install, &template, name, clan.as_deref(), kind) {
            Ok((c, cash)) => {
                self.loaded = Some(c);
                // `mp screens` rev 4 §4.4: the template's character file was read, and its cash adds
                // to the game's money, in the menus as in play.
                self.add_money(cash);
                // §4.3 view item 5: the once-animation of the new character; its turn reset.
                let game = self.game.clone();
                if let Some(v) = self.view.as_mut() {
                    v.made(&install, &game, &template);
                }
                self.character_loads(&install, &template);
            }
            Err(e) => log::warn!("multiplayer: making a character: {e}"),
        }
    }

    /// The chronicle of a forming game is loaded (`mp screens` rev 4 §8.3 step 4, Q2648: at the start of a
    /// hosting and before a client's join request); false when it does not load.
    fn load_chronicle(&mut self, chronicle: &[u8]) -> bool {
        match self.net.live_handle() {
            Some(h) => {
                let ok = crate::game::chron::forming_chronicle_load(&h, chronicle);
                // `session` rev 10 §17, §18.3: the chronicle's reads in the `files` stream.
                self.opens.extend(h.take_save_opens());
                ok
            }
            None => true,
        }
    }

    /// The forming game's chronicle is dropped.
    fn drop_chronicle(&mut self) {
        if let Some(h) = self.net.live_handle() {
            crate::game::chron::forming_chronicle_drop(&h);
        }
    }

    /// The files the character's thing loads (`crate::scene3d::loads::menu_character_loads`), its foley sets through
    /// the live state's sound system.
    fn character_loads(&mut self, install: &Install, template: &[u8]) {
        let h = self.net.live_handle();
        crate::scene3d::loads::menu_character_loads(install, template, &mut |n| {
            if let Some(h) = &h {
                h.preload_foley_set(n);
            }
        });
    }

    /// Adds a character file's cash to the game's money.
    fn add_money(&mut self, cash: i64) {
        if cash == 0 {
            return;
        }
        let Some(rpg) = self.net.live_handle().and_then(|h| h.rpg()) else {
            return;
        };
        let m = i64::from(rpg.items.money()).saturating_add(cash);
        rpg.items.set_money(m.clamp(0, i64::from(i32::MAX)) as i32);
    }
}

impl MpHost for MpState {
    fn character_view(&mut self, frame: Option<vtm_game::ui::mp::ViewFrame>) {
        if self.view.is_none() {
            return;
        }
        let template = frame.and_then(|_| self.loaded.as_ref().map(|c| c.template().to_vec()));
        let install = if template.is_some() {
            self.install()
        } else {
            None
        };
        let game = self.game.clone();
        if let Some(v) = self.view.as_mut() {
            v.update(install.as_deref(), &game, template.as_deref(), frame);
        }
    }

    fn view_reset_turn(&mut self) {
        if let Some(v) = self.view.as_mut() {
            v.reset_turn();
        }
    }

    fn prepare_crypt(&mut self) {
        if let Some(c) = self.crypt() {
            c.ensure();
        }
    }

    fn character_rows(&mut self) -> Vec<CharacterRow> {
        let Some(c) = self.crypt() else {
            return Vec::new();
        };
        c.list()
            .into_iter()
            .map(|r| CharacterRow {
                file: r.file_name(),
                name: r.header.character_name.text().to_vec(),
                clan: r.header.clan_display.text().to_vec(),
            })
            .collect()
    }

    fn loaded(&self) -> Option<(Vec<u8>, Vec<u8>)> {
        self.loaded
            .as_ref()
            .map(|c| (c.file_name.clone(), c.name().to_vec()))
    }

    fn load_character(&mut self, file: &[u8]) -> bool {
        self.loaded = None;
        if let Some(v) = self.view.as_mut() {
            v.clear();
        }
        let Some(install) = self.install() else {
            return false;
        };
        let Some(crypt) = self.crypt() else {
            return false;
        };
        match crypt.load(&install, file) {
            Ok(c) => {
                // `mp screens` rev 4 §4.3 view items 5, 6: a character read from its file shows its standard
                // motion; the turn is reset after every successful read.
                let game = self.game.clone();
                if let Some(v) = self.view.as_mut() {
                    v.read(&install, &game, c.template());
                }
                self.character_loads(&install, c.template());
                self.loaded = Some(c);
                true
            }
            Err(e) => {
                log::warn!(
                    "multiplayer: loading the character file {}: {e}",
                    String::from_utf8_lossy(file)
                );
                false
            }
        }
    }

    fn free_character(&mut self) {
        self.loaded = None;
        if let Some(v) = self.view.as_mut() {
            v.clear();
        }
    }

    fn details(&mut self) -> Option<Details> {
        let c = self.loaded.clone()?;
        let mut tables = std::mem::take(self.tables());
        let d = c.details(&mut |k| tables.lookup(k.as_bytes()));
        self.tables = Some(tables);
        Some(Details {
            name: d.name,
            kind: d.kind,
            clan: d.clan,
            generation: d.generation,
            status: d.status,
            experience: d.experience,
        })
    }

    fn last_player(&mut self) -> Vec<u8> {
        let Some((fs, p)) = self.profile() else {
            return Vec::new();
        };
        let mut buf = [0u8; 512];
        let n = p.get_string(&fs, SECTION, LASTPLAYER, Some(b""), &mut buf);
        buf[..n.min(buf.len())]
            .split(|&b| b == 0)
            .next()
            .unwrap_or_default()
            .to_vec()
    }

    fn set_last_player(&mut self, file: &[u8]) {
        let Some((fs, p)) = self.profile() else {
            return;
        };
        if let Err(e) = p.write_string(&fs, SECTION, LASTPLAYER, file) {
            log::warn!("multiplayer: writing [multiplayer] lastplayer: {e}");
        }
    }

    fn delete_character(&mut self, file: &[u8]) {
        if let Some(c) = self.crypt() {
            c.delete(file);
        }
    }

    fn create_begin(&mut self) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        self.aside = Some(self.loaded.take());
        if let Some(v) = self.view.as_mut() {
            v.set_aside();
        }
        self.create_clan = None;
        self.create_kind = ActorType::Vampire;
        let Some(install) = self.install() else {
            return (Vec::new(), Vec::new());
        };
        let mut tables = std::mem::take(self.tables());
        let mut text = |k: &str| tables.lookup(k.as_bytes());
        let models = model_list(&install, &mut text);
        let clans = clan_list(&install, &mut text);
        self.tables = Some(tables);
        self.models = models.iter().map(|m| m.template.clone()).collect();
        self.clans = clans.iter().map(|c| c.clan.clone()).collect();
        self.create_clan = self.clans.first().cloned();
        (
            models.into_iter().map(|m| m.text).collect(),
            clans.into_iter().map(|c| c.text).collect(),
        )
    }

    fn create_model(&mut self, model: usize, name: &[u8], clan: Option<usize>, kind: u8) {
        self.create_clan = clan.and_then(|c| self.clans.get(c).cloned());
        self.create_kind = MpState::kind_of(kind);
        let (clan, kind) = (self.create_clan.clone(), self.create_kind);
        self.make(model, name, clan, kind);
    }

    fn create_name(&mut self, name: &[u8]) {
        if let Some(c) = &mut self.loaded {
            c.set_name(name);
        }
    }

    fn create_clan(&mut self, clan: usize) {
        self.create_clan = self.clans.get(clan).cloned();
        let human = self.create_kind == ActorType::Human;
        if let Some(c) = &mut self.loaded
            && !human
        {
            c.set_clan(self.create_clan.as_deref());
        }
    }

    fn create_kind(&mut self, kind: u8) {
        self.create_kind = MpState::kind_of(kind);
        let clan = self.create_clan.clone();
        if let Some(c) = &mut self.loaded {
            c.set_kind(MpState::kind_of(kind));
            c.set_clan(if kind == 2 { None } else { clan.as_deref() });
        }
    }

    fn create_cancel(&mut self) {
        self.loaded = self.aside.take().flatten();
        // §4.4 rev 4: the set-aside character shows again; the view's turn is reset.
        if let Some(v) = self.view.as_mut() {
            v.cancel();
        }
    }

    fn create_commit(&mut self) -> bool {
        let Some(install) = self.install() else {
            return false;
        };
        let Some(crypt) = self.crypt() else {
            return false;
        };
        let Some(c) = &mut self.loaded else {
            return false;
        };
        c.file_name = crypt.next_file_name();
        c.complete(&install);
        self.aside = None;
        if let Some(v) = self.view.as_mut() {
            v.commit();
        }
        true
    }

    fn advancement_texts(&mut self) -> Vec<PaneText> {
        crate::mpadv::texts(self)
    }

    fn new_groups(&mut self) -> Vec<Vec<u8>> {
        crate::mpadv::new_groups(self)
    }

    fn write_character(&mut self) {
        self.write();
    }

    fn lobby_state(&self) -> LobbyState {
        self.net.state()
    }

    fn lobby_open(&mut self) {
        let Some(name) = self.loaded.as_ref().map(|c| c.name().to_vec()) else {
            return;
        };
        self.net.open(&name);
    }

    fn lobby_close(&mut self) {
        if matches!(self.net.state(), LobbyState::Game { .. }) {
            self.leave_game();
        }
        self.drop_chronicle();
        self.net.close();
        self.loaded = None;
        if let Some(v) = self.view.as_mut() {
            v.clear();
        }
    }

    fn lobby_update(&mut self, now_ms: u64) -> LobbyUpdate {
        let u = self.net_update(now_ms);
        let mut held = std::mem::take(&mut self.held);
        if held == LobbyUpdate::default() {
            return u;
        }
        // The lines of play first, then this update's; the newest lists and roster win.
        held.lines.extend(u.lines);
        held.boxes.extend(u.boxes);
        held.people = u.people.or(held.people);
        held.games = u.games.or(held.games);
        held.roster = u.roster.or(held.roster);
        held
    }

    fn take_play(&mut self) -> PlayUpdate {
        self.net.take_play()
    }

    fn closing_update(&mut self, now_ms: u64) {
        let now_ms = self.net_clock(now_ms);
        self.net.closing_update(now_ms);
    }

    fn play_update(&mut self, now_ms: u64) -> PlayUpdate {
        let u = self.net_update(now_ms);
        let h = &mut self.held;
        h.lines.extend(u.lines);
        h.boxes.extend(u.boxes);
        if u.people.is_some() {
            h.people = u.people;
        }
        if u.games.is_some() {
            h.games = u.games;
        }
        if u.roster.is_some() {
            h.roster = u.roster;
        }
        self.net.take_play()
    }

    fn play_chat(&mut self, line: &[u8]) {
        self.net.play_chat(line);
    }

    fn revive(&mut self) {
        self.net.revive();
    }

    fn can_revive(&mut self) -> bool {
        self.net.can_revive()
    }

    fn roster(&self) -> Option<Roster> {
        self.net.roster()
    }

    fn room_chat(&mut self, text: &[u8]) {
        self.net.room_chat(text);
    }

    fn game_chat(&mut self, text: &[u8]) {
        self.net.game_chat(text);
    }

    fn join_check(&mut self, game: usize) -> JoinCheck {
        let install = self.install();
        self.net.join_check(game, install.as_deref())
    }

    fn join(&mut self, game: usize, password: &[u8]) -> Result<(), (String, String)> {
        let Some(c) = self.loaded.clone() else {
            return Err(("UI_NET_CONNECTIONERROR".into(), "UI_NET_BADADDR".into()));
        };
        // §8.3 step 4 rev 4: the client loads the advertised chronicle before its join request (§6:
        // `UI_NET_BADCHRON` when it cannot); a failed join drops it again.
        if let Some(ch) = self.net.game_chronicle(game)
            && !self.load_chronicle(&ch)
        {
            return Err(("UI_NET_CONNECTIONERROR".into(), "UI_NET_BADCHRON".into()));
        }
        let r = self.net.join(game, password, &c);
        if r.is_err() {
            self.drop_chronicle();
        }
        r
    }

    fn chronicles(&mut self) -> Vec<(Vec<u8>, Vec<u8>)> {
        let Some(install) = self.install() else {
            return Vec::new();
        };
        let mut tables = std::mem::take(self.tables());
        let rows = chronicle_list(&install, &mut |k| tables.lookup(k.as_bytes()));
        self.tables = Some(tables);
        rows.into_iter().map(|r| (r.text, r.name)).collect()
    }

    fn host_game(
        &mut self,
        name: &[u8],
        chronicle: &[u8],
        password: Option<&[u8]>,
        options: u32,
    ) -> bool {
        let Some(install) = self.install() else {
            return false;
        };
        let Some(c) = self.loaded.clone() else {
            return false;
        };
        // §8.3 step 4 rev 4: hosting begins with the chronicle load of a chronicle change, without a default
        // player or a location. A failed hosting drops it again (the original keeps it; an engine SHOULD drop it).
        self.load_chronicle(chronicle);
        let ok = self
            .net
            .host(name, chronicle, password, options, &c, &install);
        if !ok {
            self.drop_chronicle();
        }
        ok
    }

    fn leave_game(&mut self) {
        // `mp save` §6.1 item 2, §6.3: leaving a game writes the character file, as the game left it.
        let rec = self.net.own_record();
        self.net.leave_game();
        let _ = self.net.take_left();
        // `mp screens` rev 4 §8.3 step 4: the session closes; the forming game's chronicle is dropped.
        self.drop_chronicle();
        self.write_at_leave(rec);
    }

    fn host_from_save(
        &mut self,
        slot: u32,
        name: &[u8],
        password: Option<&[u8]>,
        options: u32,
    ) -> bool {
        let Some(install) = self.install() else {
            return false;
        };
        let Some(c) = self.loaded.clone() else {
            return false;
        };
        let Some(live) = self.net.live_handle() else {
            return false;
        };
        // `mp save` §5.1 steps 1 – 3: the slot read, its world files in the save folder.
        let main = live.read_mp_save(slot);
        self.opens.extend(live.take_save_opens());
        let Some(main) = main else {
            return false;
        };
        // §5.1 step 1 (rev 4): the save's chronicle loaded and its state restored at the Load, the only chronicle
        // load of that game; §8.4: then hosted as Create Game hosts, with the save's chronicle.
        if let Some(h) = self.net.live_handle() {
            let ok = crate::game::chron::saved_chronicle_load(&h, &main);
            self.opens.extend(h.take_save_opens());
            if !ok {
                return false;
            }
        }
        let ok = self
            .net
            .host_saved(name, password, options, &c, &install, main);
        if !ok {
            self.drop_chronicle();
        }
        ok
    }

    fn hosted_from_save(&mut self) -> bool {
        self.net.hosted_from_save()
    }

    fn start(&mut self) {
        self.net.start();
    }

    fn st_allowed(&mut self) -> bool {
        self.net.live_handle().is_some_and(|h| h.st_allowed())
    }

    fn st_mode(&mut self, on: bool) {
        if let Some(h) = self.net.live_handle() {
            h.st_mode(on);
        }
    }

    fn st_status(&mut self) -> vtm_game::ui::StStatus {
        self.net
            .live_handle()
            .map(|h| h.st_status())
            .unwrap_or_default()
    }

    fn st_lists(&mut self) -> vtm_game::ui::StLists {
        self.net
            .live_handle()
            .map(|h| h.st_lists())
            .unwrap_or_default()
    }

    fn st_templates(&mut self) -> Vec<vtm_game::ui::StTemplate> {
        let Some(h) = self.net.live_handle() else {
            return Vec::new();
        };
        // `st panes` §5.1: the texts in the tables loaded before the chronicle's manifest.
        let tables = self.tables();
        h.st_templates(&mut |k| tables.get(k).map(<[u8]>::to_vec))
    }

    fn st_tool(&mut self, t: vtm_game::ui::StTool) {
        if let Some(h) = self.net.live_handle() {
            h.st_tool(t);
        }
    }

    fn save_titles(&mut self) -> Vec<Option<Vec<u8>>> {
        // `mp save` §3.1: the multiplayer slots of the run's save tree.
        if let Some(live) = self.net.live_handle() {
            return live.slot_titles(true);
        }
        let fs = GameFs::new(&self.dir).ok();
        (0..30u32)
            .map(|slot| {
                let fs = fs.as_ref()?;
                let path = format!(
                    "{}\\{}",
                    vtm_platform::fs::save::slot_dir(true, slot),
                    vtm_game::save::store::MAIN_FILE
                );
                let mut f = fs.open_read(path.as_bytes()).ok()?;
                let mut b = Vec::new();
                std::io::Read::read_to_end(&mut f, &mut b).ok()?;
                Some(
                    vtm_formats::save::MainFile::read_title(&b)
                        .ok()?
                        .text()
                        .to_vec(),
                )
            })
            .collect()
    }
}

impl Drop for MpState {
    /// The debug output `VTM_MP_FILES` (outside the run directory, as the draw record): the run's character files
    /// and `masquerade.ini` copied into that directory when the run ends.
    fn drop(&mut self) {
        if let Some(out) = std::env::var_os("VTM_MP_FILES") {
            self.keep_files(Path::new(&out));
        }
    }
}
