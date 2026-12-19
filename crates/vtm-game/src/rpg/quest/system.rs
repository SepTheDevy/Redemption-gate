//! The quest system: the log, its announcements and awards, the journal and the quest-button flash (spec
//! `quests chronicle` §2–§4, §6, §7). The `CodexQuest` natives call the methods
//! named after them; the engine is reached through [`QuestHost`].
//!
//! The foley requests of §2.4 ("new quest", "quest complete") are omitted, as §2.4 allows: their event words are not
//! known and no shipped foley set defines them, so the shipped game plays nothing for them.

use super::journal::{ButtonLook, FLASH_END_MS, QuestButtonFlash, UI_QUESTCHANGED};
use super::log::{Change, ItemError, QuestLog, SavedQuestLog};

/// What the quest system needs from the engine.
pub trait QuestHost {
    /// The line pieces of quest file `name` (the requested name: the caller appends `nqd` when it has no extension and
    /// finds it with kind "quests", quest §2), or `None` when no file is found.
    fn read_quest_file(&mut self, name: &[u8]) -> Option<Vec<Vec<u8>>>;
    /// The party award of `AwardPartyExperience(xp)` (natives_misc §3.2): every party member that is not dead gets it.
    fn award_party_experience(&mut self, xp: i32);
    /// Add one line to the message box of the status bar: the text of string key `key`.
    fn message_line(&mut self, key: &[u8]);
    /// The journal shows the log anew (rows and icons, [`super::journal::rows`]), whether the pane is open or not.
    fn journal_changed(&mut self);
}

/// The quest log with the journal's state.
#[derive(Clone, Debug, Default)]
pub struct QuestSystem {
    log: QuestLog,
    flash: QuestButtonFlash,
    pane_open: bool,
    now: u64,
    /// Game time, ms ([`QuestSystem::set_game_ms`]).
    game_ms: u64,
    /// Game time of the latest flash restart.
    flash_ms: u64,
}

impl QuestSystem {
    /// An empty log, pane closed, no flash.
    pub fn new() -> QuestSystem {
        QuestSystem::default()
    }

    /// The log.
    pub fn log(&self) -> &QuestLog {
        &self.log
    }

    /// The tick point the next changes happen at (game frame counter).
    pub fn set_tick(&mut self, tick: u64) {
        self.now = tick;
    }

    /// The game time (ms, `startup loop` §5.3). The flash ends by itself [`FLASH_END_MS`] of game time after the
    /// change that started it.
    pub fn set_game_ms(&mut self, ms: u64) {
        self.game_ms = ms;
        if self.flash.active() && ms.saturating_sub(self.flash_ms) >= FLASH_END_MS {
            self.flash.stop(self.now);
        }
    }

    /// The status-bar pane opened or closed (`menus` §2.2: closed from a conversation start until the HUD is
    /// reopened, or covered by a new layer): the flash clock only runs while it is open.
    pub fn set_status_bar_open(&mut self, open: bool) {
        self.flash.set_bar_open(self.now, open);
    }

    /// The quest pane was opened or closed (key Q or `sbQuestButton`, menus §7.2). Opening ends the flash; after
    /// closing the button is normal until the next announced change.
    pub fn set_pane_open(&mut self, open: bool) {
        if open && !self.pane_open {
            self.flash.stop(self.now);
        }
        self.pane_open = open;
    }

    /// Whether the quest pane is open.
    pub fn pane_open(&self) -> bool {
        self.pane_open
    }

    /// The look of `sbQuestButton` at tick point `tick`.
    pub fn button_look(&self, tick: u64) -> ButtonLook {
        self.flash.look(tick)
    }

    /// Carry out a change: awards, then each announcement (§3.4: one message line each, the journal, and while
    /// the pane is closed a restart of the flash), or only the journal refresh.
    fn apply(&mut self, host: &mut dyn QuestHost, change: Change) {
        for v in &change.awards {
            host.award_party_experience(*v as i32);
        }
        for _ in 0..change.announced {
            host.message_line(UI_QUESTCHANGED);
            if !self.pane_open {
                self.flash.restart(self.now);
                self.flash_ms = self.game_ms;
            }
        }
        if change.journal {
            host.journal_changed();
        }
    }

    /// The log, for the natives' own stores ([`QuestLog::quest_mut`]).
    pub fn log_mut(&mut self) -> &mut QuestLog {
        &mut self.log
    }

    /// One announced change made by a native (natives_misc §5.2 revision 4: a quest word change, an item flag call
    /// on a valid item, a rule C step change): a message line, the journal, and while the pane is closed a restart
    /// of the flash.
    pub fn announce(&mut self, host: &mut dyn QuestHost) {
        let mut change = Change::default();
        change.announce_one();
        self.apply(host, change);
    }

    /// The journal shows the log anew, nothing announced.
    pub fn refresh_journal(&mut self, host: &mut dyn QuestHost) {
        host.journal_changed();
    }

    /// `Load(name)`: the slot, −1 when no file is found or all 64 slots are used.
    pub fn load(&mut self, host: &mut dyn QuestHost, name: &[u8]) -> i32 {
        let (slot, change) = self.log.load(name, |n| host.read_quest_file(n));
        self.apply(host, change);
        slot.unwrap_or(-1)
    }

    /// `Destroy()`.
    pub fn destroy(&mut self, host: &mut dyn QuestHost, slot: i32) -> bool {
        match self.log.destroy(slot) {
            Some(change) => {
                self.apply(host, change);
                true
            }
            None => false,
        }
    }

    /// `GetFlags()`; −1 for an empty slot.
    pub fn flags(&self, slot: i32) -> i32 {
        self.log.flags(slot).unwrap_or(-1)
    }

    /// `SetFlags(bits)`: the previous word, −1 for an empty slot.
    pub fn set_flags(&mut self, host: &mut dyn QuestHost, slot: i32, bits: i32) -> i32 {
        match self.log.set_flags(slot, bits) {
            Some((prev, change)) => {
                self.apply(host, change);
                prev
            }
            None => -1,
        }
    }

    /// `ClearFlags(bits)`: the previous word, −1 for an empty slot.
    pub fn clear_flags(&mut self, host: &mut dyn QuestHost, slot: i32, bits: i32) -> i32 {
        match self.log.clear_flags(slot, bits) {
            Some((prev, change)) => {
                self.apply(host, change);
                prev
            }
            None => -1,
        }
    }

    /// `GetNumItems()`; −1 for an empty slot.
    pub fn num_items(&self, slot: i32) -> i32 {
        self.log.num_items(slot).unwrap_or(-1)
    }

    /// `GetDescription(long)`: the key whose text the native gives (`None`: `***ERR:Bad Quest***`).
    pub fn description_key(&self, slot: i32, long: bool) -> Option<&[u8]> {
        self.log.description_key(slot, long)
    }

    /// `GetItemDescription(i, long)`: the key whose text the native gives, or the error.
    pub fn item_description_key(&self, slot: i32, i: i32, long: bool) -> Result<&[u8], ItemError> {
        self.log.item_description_key(slot, i, long)
    }

    /// `GetItemFlags(i)`; −1 for a bad quest or index.
    pub fn item_flags(&self, slot: i32, i: i32) -> i32 {
        self.log.item_flags(slot, i).unwrap_or(-1)
    }

    fn item_change(
        &mut self,
        host: &mut dyn QuestHost,
        r: Result<(i32, Change), ItemError>,
    ) -> i32 {
        match r {
            Ok((prev, change)) => {
                self.apply(host, change);
                prev
            }
            Err(_) => -1,
        }
    }

    /// `SetItemFlags(i, bits)`; −1 for a bad quest or index.
    pub fn set_item_flags(
        &mut self,
        host: &mut dyn QuestHost,
        slot: i32,
        i: i32,
        bits: i32,
    ) -> i32 {
        let r = self.log.set_item_flags(slot, i, bits);
        self.item_change(host, r)
    }

    /// `ClearItemFlags(i, bits)`; −1 for a bad quest or index.
    pub fn clear_item_flags(
        &mut self,
        host: &mut dyn QuestHost,
        slot: i32,
        i: i32,
        bits: i32,
    ) -> i32 {
        let r = self.log.clear_item_flags(slot, i, bits);
        self.item_change(host, r)
    }

    /// `GetItemNumSteps(i)`; −1 for a bad quest or index.
    pub fn item_num_steps(&self, slot: i32, i: i32) -> i32 {
        self.log.item_num_steps(slot, i).unwrap_or(-1)
    }

    /// `SetItemNumSteps(i, n)`; −1 for a bad quest or index.
    pub fn set_item_num_steps(
        &mut self,
        host: &mut dyn QuestHost,
        slot: i32,
        i: i32,
        n: i32,
    ) -> i32 {
        let r = self.log.set_item_num_steps(slot, i, n);
        self.item_change(host, r)
    }

    /// `GetItemCurStep(i)`; −1 for a bad quest or index.
    pub fn item_cur_step(&self, slot: i32, i: i32) -> i32 {
        self.log.item_cur_step(slot, i).unwrap_or(-1)
    }

    /// `SetItemCurStep(i, s)`; −1 for a bad quest or index.
    pub fn set_item_cur_step(
        &mut self,
        host: &mut dyn QuestHost,
        slot: i32,
        i: i32,
        s: i32,
    ) -> i32 {
        let r = self.log.set_item_cur_step(slot, i, s);
        self.item_change(host, r)
    }

    /// New game, chronicle change, return to the main menu: the log is emptied; not announced.
    pub fn clear(&mut self, host: &mut dyn QuestHost) {
        let change = self.log.clear();
        self.apply(host, change);
    }

    /// The log for a save.
    pub fn saved(&self) -> SavedQuestLog {
        self.log.saved()
    }

    /// A save-game load: the saved log, nothing announced, no award. (The load also empties the message box,
    /// which the message box's owner does.)
    pub fn restore(&mut self, host: &mut dyn QuestHost, saved: &SavedQuestLog) {
        let change = self.log.restore(saved);
        self.apply(host, change);
    }
}
