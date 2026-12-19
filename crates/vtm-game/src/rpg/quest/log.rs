//! The quest log.
//!
//! 64 numbered slots, each empty or holding one quest. A quest's slot is the `guid` of its `CodexQuest` object. Every
//! change returns a [`Change`]: the experience awards it makes, whether it is announced and whether the
//! journal must be refreshed. [`super::QuestSystem`] carries those out.

use vtm_formats::quest::{MAX_QUESTS, QuestFile};
use vtm_formats::story_text::{eq31, key31};

/// `QUEST_FLAG_COMPLETE` (bit 1 of the quest flag word; Java constant, data).
pub const QUEST_FLAG_COMPLETE: i32 = 1;
/// `QUESTITEM_FLAG_COMPLETE` (bit 1 of an item's flag word).
pub const QUESTITEM_FLAG_COMPLETE: i32 = 1;
/// `QUESTITEM_FLAG_HIDDEN` (bit 2 of an item's flag word).
pub const QUESTITEM_FLAG_HIDDEN: i32 = 2;
/// Bit 4 of a quest's or item's flag word ("newly completed", §1; no Codex name).
pub const FLAG_NEWLY_COMPLETED: i32 = 4;

/// The state of a quest name in the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestState {
    /// No quest of that name in the log.
    Absent,
    /// In the log, bit 1 clear.
    Open,
    /// In the log, bit 1 set.
    Complete,
}

/// A quest item (sub-goal, §1, §2.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestItem {
    pub flags: i32,
    pub steps: i32,
    pub cur_step: i32,
    /// String-table key of the item's name.
    pub name_key: Vec<u8>,
    /// String-table key of the item's description.
    pub desc_key: Vec<u8>,
    /// The item's own ICON value (kept with the item and saved with it).
    pub icon: Vec<u8>,
    /// The picture the journal shows for it: the quest's ICON for an item created from a quest file, its own ICON
    /// for an item restored by a save-game load.
    pub picture: Vec<u8>,
    pub value: u32,
}

/// A quest in the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quest {
    /// The requested name, case-folded and cut to 31 bytes.
    pub name: Vec<u8>,
    /// The quest flag word.
    pub flags: i32,
    /// SHORT_KEY.
    pub short_key: Vec<u8>,
    /// LONG_KEY.
    pub long_key: Vec<u8>,
    /// ICON (folded).
    pub icon: Vec<u8>,
    /// VALUE: the experience awarded on every 0 → 1 change of bit 1.
    pub value: u32,
    pub items: Vec<QuestItem>,
}

impl Quest {
    /// The quest made from its file: FLAGS as its word (no award and no bit 4
    /// for the quest itself); every item takes its FLAGS by the item rule (bit 1 sets bit 4 and awards VALUE).
    fn from_file(name: &[u8], file: &QuestFile, change: &mut Change) -> Quest {
        let (flags, short_key, long_key, icon, value) = match &file.quest {
            Some(f) => (
                f.flags,
                f.key1.clone(),
                f.key2.clone(),
                f.icon.clone(),
                f.value,
            ),
            // quest §5 SHOULD: no texts, no icon, value 0, no items.
            None => (0, Vec::new(), Vec::new(), Vec::new(), 0),
        };
        let items = file
            .items
            .iter()
            .map(|it| {
                let word = rule_a(0, it.flags, it.value, change);
                QuestItem {
                    flags: word,
                    steps: it.steps,
                    cur_step: 0,
                    name_key: it.name_key.clone(),
                    desc_key: it.desc_key.clone(),
                    icon: it.icon.clone(),
                    picture: icon.clone(),
                    value: it.value,
                }
            })
            .collect();
        Quest {
            name: key31(name),
            flags,
            short_key,
            long_key,
            icon,
            value,
            items,
        }
    }

    /// The quest's state.
    pub fn state(&self) -> QuestState {
        if self.flags & QUEST_FLAG_COMPLETE != 0 {
            QuestState::Complete
        } else {
            QuestState::Open
        }
    }

    /// Whether bit 1 is set.
    pub fn is_complete(&self) -> bool {
        self.flags & QUEST_FLAG_COMPLETE != 0
    }
}

/// What a change of the log asks of the game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// Each VALUE to award to the party as by `AwardPartyExperience(VALUE)`, in order.
    pub awards: Vec<u32>,
    /// Number of announced changes: each adds a message line and restarts the flash.
    pub announced: u32,
    /// The journal must show the new log (true for every announced change as well).
    pub journal: bool,
}

impl Change {
    fn announce(&mut self) {
        self.announced += 1;
        self.journal = true;
    }

    /// One announced change (for [`super::QuestSystem::announce`]).
    pub(crate) fn announce_one(&mut self) {
        self.announce();
    }

    fn award(&mut self, value: u32) {
        if value != 0 {
            self.awards.push(value);
        }
    }

    /// Append another change (several changes in one call or one tick).
    pub fn merge(&mut self, other: Change) {
        self.awards.extend(other.awards);
        self.announced += other.announced;
        self.journal |= other.journal;
    }
}

/// Bit 1 of a quest or item word (`QUEST_FLAG_COMPLETE` = `QUESTITEM_FLAG_COMPLETE`).
const COMPLETE: i32 = QUEST_FLAG_COMPLETE;
const _: () = assert!(QUEST_FLAG_COMPLETE == QUESTITEM_FLAG_COMPLETE);

/// Rule A (natives_misc §5.2) for a quest or item word: the word with `bits` added. When this turns bit 1 on, bit 4
/// comes with it and `value` is awarded.
fn rule_a(prev: i32, bits: i32, value: u32, change: &mut Change) -> i32 {
    let turns_on = bits & !prev & COMPLETE != 0;
    if turns_on {
        change.award(value);
        prev | bits | FLAG_NEWLY_COMPLETED
    } else {
        prev | bits
    }
}

/// Rule B for a quest or item word: the word without `bits`; when this turns bit 1 off, bit 4 goes as well.
fn rule_b(prev: i32, bits: i32) -> i32 {
    let turns_off = bits & prev & COMPLETE != 0;
    let mask = if turns_off {
        bits | FLAG_NEWLY_COMPLETED
    } else {
        bits
    };
    prev & !mask
}

/// Why an item native fails (natives_misc §5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemError {
    /// The slot holds no quest (`***ERR:Bad Quest***`).
    BadQuest,
    /// The item index is outside 0 … number of items − 1 (`***ERR:Bad QItem***`).
    BadItem,
}

/// The text `GetDescription` / `GetItemDescription` give for a bad quest.
pub const ERR_BAD_QUEST: &str = "***ERR:Bad Quest***";
/// The text `GetItemDescription` gives for a bad item index.
pub const ERR_BAD_QITEM: &str = "***ERR:Bad QItem***";

/// The absolute value of a step argument (natives_misc §5.2 rule C): |−2,147,483,648| is 2,147,483,648, stored as
/// −2,147,483,648.
fn abs32(n: i32) -> i32 {
    n.wrapping_abs()
}

/// Unsigned 32-bit comparison of steps (rule C).
fn below(a: i32, b: i32) -> bool {
    (a as u32) < (b as u32)
}

/// The quest log: 64 slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestLog {
    slots: Vec<Option<Quest>>,
}

impl Default for QuestLog {
    fn default() -> Self {
        QuestLog::new()
    }
}

impl QuestLog {
    /// An empty log.
    pub fn new() -> QuestLog {
        QuestLog {
            slots: vec![None; MAX_QUESTS],
        }
    }

    /// The quest in `slot`, if any.
    pub fn get(&self, slot: i32) -> Option<&Quest> {
        usize::try_from(slot)
            .ok()
            .and_then(|s| self.slots.get(s))
            .and_then(Option::as_ref)
    }

    /// The quest in `slot` for a change made by the `CodexQuest` natives themselves (they apply rules A, B and C
    /// and request the announcement, `natives misc` §5; the engine's port stores what they computed).
    pub fn quest_mut(&mut self, slot: i32) -> Option<&mut Quest> {
        self.get_mut(slot)
    }

    fn get_mut(&mut self, slot: i32) -> Option<&mut Quest> {
        usize::try_from(slot)
            .ok()
            .and_then(|s| self.slots.get_mut(s))
            .and_then(Option::as_mut)
    }

    /// The slot of the quest named `name` (ASCII case-insensitive on 31 bytes, quest §2).
    pub fn find(&self, name: &[u8]) -> Option<i32> {
        self.slots
            .iter()
            .position(|q| q.as_ref().is_some_and(|q| eq31(&q.name, name)))
            .map(|s| s as i32)
    }

    /// The state of the quest named `name`.
    pub fn state(&self, name: &[u8]) -> QuestState {
        self.find(name)
            .and_then(|s| self.get(s))
            .map_or(QuestState::Absent, Quest::state)
    }

    /// The quests in slot order with their slots.
    pub fn quests(&self) -> impl Iterator<Item = (i32, &Quest)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, q)| q.as_ref().map(|q| (i as i32, q)))
    }

    /// Number of quests in the log.
    pub fn len(&self) -> usize {
        self.slots.iter().filter(|q| q.is_some()).count()
    }

    /// Whether the log is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `CodexQuest.Load(name)`: the slot of the quest of that name, or a new quest from its file in the lowest
    /// free slot (announced, no experience for the quest itself). `read` is called with the requested name only when
    /// a new quest is made and a slot is free; it returns the file's line pieces, or `None` when the file is not found
    /// (the caller finds it with the quest request family, quest §2). `None` = the native's −1.
    pub fn load(
        &mut self,
        name: &[u8],
        read: impl FnOnce(&[u8]) -> Option<Vec<Vec<u8>>>,
    ) -> (Option<i32>, Change) {
        let mut change = Change::default();
        if let Some(slot) = self.find(name) {
            return (Some(slot), change);
        }
        let Some(free) = self.slots.iter().position(Option::is_none) else {
            return (None, change);
        };
        let Some(lines) = read(name) else {
            return (None, change);
        };
        let file = QuestFile::parse(&lines);
        let quest = Quest::from_file(name, &file, &mut change);
        self.slots[free] = Some(quest);
        change.announce();
        (Some(free as i32), change)
    }

    /// `Destroy()`: the slot becomes free; the journal is refreshed, nothing is announced. `None` when the slot is
    /// empty (the native's `false`).
    pub fn destroy(&mut self, slot: i32) -> Option<Change> {
        let q = usize::try_from(slot)
            .ok()
            .and_then(|s| self.slots.get_mut(s))?;
        q.take()?;
        Some(Change {
            journal: true,
            ..Change::default()
        })
    }

    /// `GetFlags()`.
    pub fn flags(&self, slot: i32) -> Option<i32> {
        self.get(slot).map(|q| q.flags)
    }

    /// `SetFlags(bits)`: the previous word.
    pub fn set_flags(&mut self, slot: i32, bits: i32) -> Option<(i32, Change)> {
        let q = self.get_mut(slot)?;
        let mut change = Change::default();
        let prev = q.flags;
        let new = rule_a(prev, bits, q.value, &mut change);
        q.flags = new;
        if new != prev {
            change.announce();
        }
        Some((prev, change))
    }

    /// `ClearFlags(bits)`: the previous word.
    pub fn clear_flags(&mut self, slot: i32, bits: i32) -> Option<(i32, Change)> {
        let q = self.get_mut(slot)?;
        let mut change = Change::default();
        let prev = q.flags;
        let new = rule_b(prev, bits);
        q.flags = new;
        if new != prev {
            change.announce();
        }
        Some((prev, change))
    }

    /// `GetNumItems()`.
    pub fn num_items(&self, slot: i32) -> Option<i32> {
        self.get(slot).map(|q| q.items.len() as i32)
    }

    fn item(&self, slot: i32, i: i32) -> Result<&QuestItem, ItemError> {
        let q = self.get(slot).ok_or(ItemError::BadQuest)?;
        usize::try_from(i)
            .ok()
            .and_then(|i| q.items.get(i))
            .ok_or(ItemError::BadItem)
    }

    fn item_mut(&mut self, slot: i32, i: i32) -> Result<&mut QuestItem, ItemError> {
        let q = self.get_mut(slot).ok_or(ItemError::BadQuest)?;
        usize::try_from(i)
            .ok()
            .and_then(|i| q.items.get_mut(i))
            .ok_or(ItemError::BadItem)
    }

    /// `GetDescription(long)`: the long or short text key of the quest.
    pub fn description_key(&self, slot: i32, long: bool) -> Option<&[u8]> {
        self.get(slot).map(|q| {
            if long {
                q.long_key.as_slice()
            } else {
                q.short_key.as_slice()
            }
        })
    }

    /// `GetItemDescription(i, long)`: the item's description (long) or name key.
    pub fn item_description_key(&self, slot: i32, i: i32, long: bool) -> Result<&[u8], ItemError> {
        self.item(slot, i).map(|it| {
            if long {
                it.desc_key.as_slice()
            } else {
                it.name_key.as_slice()
            }
        })
    }

    /// `GetItemFlags(i)`.
    pub fn item_flags(&self, slot: i32, i: i32) -> Result<i32, ItemError> {
        self.item(slot, i).map(|it| it.flags)
    }

    /// `SetItemFlags(i, bits)` (rule A for the item, §2.3): the previous word; every item change is announced, also
    /// when the word did not change.
    pub fn set_item_flags(
        &mut self,
        slot: i32,
        i: i32,
        bits: i32,
    ) -> Result<(i32, Change), ItemError> {
        let it = self.item_mut(slot, i)?;
        let mut change = Change::default();
        let prev = it.flags;
        it.flags = rule_a(prev, bits, it.value, &mut change);
        change.announce();
        Ok((prev, change))
    }

    /// `ClearItemFlags(i, bits)` (rule B for the item, §2.3): the previous word; announced.
    pub fn clear_item_flags(
        &mut self,
        slot: i32,
        i: i32,
        bits: i32,
    ) -> Result<(i32, Change), ItemError> {
        let it = self.item_mut(slot, i)?;
        let mut change = Change::default();
        let prev = it.flags;
        it.flags = rule_b(prev, bits);
        change.announce();
        Ok((prev, change))
    }

    /// `GetItemNumSteps(i)`.
    pub fn item_num_steps(&self, slot: i32, i: i32) -> Result<i32, ItemError> {
        self.item(slot, i).map(|it| it.steps)
    }

    /// `GetItemCurStep(i)`.
    pub fn item_cur_step(&self, slot: i32, i: i32) -> Result<i32, ItemError> {
        self.item(slot, i).map(|it| it.cur_step)
    }

    /// `SetItemNumSteps(i, n)` (rule C): the previous number of steps. An argument equal to the stored number changes
    /// and refreshes nothing; otherwise steps = |n| and the current step is kept when below |n|, else |n| − 1 (−1 for
    /// n = 0); an item change (announced).
    pub fn set_item_num_steps(
        &mut self,
        slot: i32,
        i: i32,
        n: i32,
    ) -> Result<(i32, Change), ItemError> {
        let it = self.item_mut(slot, i)?;
        let mut change = Change::default();
        let prev = it.steps;
        if n != prev {
            let steps = abs32(n);
            it.steps = steps;
            if !below(it.cur_step, steps) {
                it.cur_step = (steps as u32).wrapping_sub(1) as i32;
            }
            change.announce();
        }
        Ok((prev, change))
    }

    /// `SetItemCurStep(i, s)` (rule C): the previous step. An argument equal to the stored step changes and refreshes
    /// nothing; otherwise the step becomes |s| when |s| is below the number of steps (else it stays), and the item
    /// change is announced either way.
    pub fn set_item_cur_step(
        &mut self,
        slot: i32,
        i: i32,
        s: i32,
    ) -> Result<(i32, Change), ItemError> {
        let it = self.item_mut(slot, i)?;
        let mut change = Change::default();
        let prev = it.cur_step;
        if s != prev {
            let a = abs32(s);
            if below(a, it.steps) {
                it.cur_step = a;
            }
            change.announce();
        }
        Ok((prev, change))
    }

    /// Every quest leaves the log (new game, chronicle change, return to the main menu; §2.2, §6): the journal is
    /// refreshed, nothing is announced.
    pub fn clear(&mut self) -> Change {
        for s in &mut self.slots {
            *s = None;
        }
        Change {
            journal: true,
            ..Change::default()
        }
    }

    /// The log as a save keeps it: the same quests in the same slots with their words, VALUEs, keys, icons and
    /// items (the save layout is m6-s-save).
    pub fn saved(&self) -> SavedQuestLog {
        SavedQuestLog {
            slots: self.slots.clone(),
        }
    }

    /// A save-game load: the log becomes the saved one; nothing is announced, nothing awarded; items show their
    /// own icon. The journal is refreshed.
    pub fn restore(&mut self, saved: &SavedQuestLog) -> Change {
        self.slots = saved.slots.clone();
        self.slots.resize(MAX_QUESTS, None);
        for q in self.slots.iter_mut().flatten() {
            for it in &mut q.items {
                it.picture = it.icon.clone();
            }
        }
        Change {
            journal: true,
            ..Change::default()
        }
    }
}

/// The quest log as a saved game holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedQuestLog {
    pub slots: Vec<Option<Quest>>,
}
