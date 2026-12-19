//! The journal (quest pane `questPane.nui`) and the status-bar quest button.
//!
//! [`rows`] gives the eight rows of the pane for a log; [`hover_text`] and [`hover_icon`] the description
//! popup of a hovered row; [`QuestButtonFlash`] the look of `sbQuestButton` after announced changes.

use super::log::{
    FLAG_NEWLY_COMPLETED, QUEST_FLAG_COMPLETE, QUESTITEM_FLAG_COMPLETE, QUESTITEM_FLAG_HIDDEN,
    QuestLog,
};

/// Rows of the quest pane: text boxes `questText0` … `questText7` and icons `questIcon0` … `questIcon7`.
pub const JOURNAL_ROWS: usize = 8;
/// The message-log key of an announced change.
pub const UI_QUESTCHANGED: &[u8] = b"UI_QUESTCHANGED";
/// Element names of the pane (data of `questPane.nui`).
pub const QUEST_TEXT_PREFIX: &str = "questText";
pub const QUEST_ICON_PREFIX: &str = "questIcon";
/// The status-bar quest button.
pub const QUEST_BUTTON: &str = "sbQuestButton";
/// The popup title colour of a quest (item) whose bit 1 is set.
pub const TITLE_COMPLETE_RGB: [u8; 3] = [49, 123, 247];
/// The popup title colour otherwise, and the colour of the long text.
pub const TITLE_RGB: [u8; 3] = [255, 255, 255];

/// What a row lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowSource {
    /// The quest in this slot.
    Quest(i32),
    /// Item `item` of the quest in `slot` (not hidden).
    Item { slot: i32, item: usize },
}

/// One listed row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalRow {
    pub source: RowSource,
    /// The string-table key of the row text: the quest's SHORT_KEY, or the item's name key.
    pub text_key: Vec<u8>,
    /// The picture the icon element shows: the quest's (item's) icon when its bit 4 is set; `None` = the element's
    /// own hide image.
    pub icon: Option<Vec<u8>>,
}

/// The eight rows: for each quest in slot order one row, then one row per item that is not hidden, in item
/// order; entries beyond eight are not shown; unused rows are `None` (empty text, hide image).
pub fn rows(log: &QuestLog) -> [Option<JournalRow>; JOURNAL_ROWS] {
    let mut out: [Option<JournalRow>; JOURNAL_ROWS] = Default::default();
    let mut n = 0;
    'fill: for (slot, q) in log.quests() {
        if n == JOURNAL_ROWS {
            break;
        }
        out[n] = Some(JournalRow {
            source: RowSource::Quest(slot),
            text_key: q.short_key.clone(),
            icon: (q.flags & FLAG_NEWLY_COMPLETED != 0).then(|| q.icon.clone()),
        });
        n += 1;
        for (i, it) in q.items.iter().enumerate() {
            if it.flags & QUESTITEM_FLAG_HIDDEN != 0 {
                continue;
            }
            if n == JOURNAL_ROWS {
                break 'fill;
            }
            out[n] = Some(JournalRow {
                source: RowSource::Item { slot, item: i },
                text_key: it.name_key.clone(),
                icon: (it.flags & FLAG_NEWLY_COMPLETED != 0).then(|| it.picture.clone()),
            });
            n += 1;
        }
    }
    out
}

/// The description popup of the status bar (panes `desclargesp` and `descsmall`, §3.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Popup {
    /// Key of the short text (title).
    pub title_key: Vec<u8>,
    /// Colour of the title: [`TITLE_COMPLETE_RGB`] when bit 1 is set, else [`TITLE_RGB`].
    pub title_rgb: [u8; 3],
    /// Key of the long text, drawn in [`TITLE_RGB`].
    pub body_key: Vec<u8>,
}

fn title_rgb(flags: i32, bit: i32) -> [u8; 3] {
    if flags & bit != 0 {
        TITLE_COMPLETE_RGB
    } else {
        TITLE_RGB
    }
}

fn quest_popup(log: &QuestLog, slot: i32) -> Option<Popup> {
    let q = log.get(slot)?;
    Some(Popup {
        title_key: q.short_key.clone(),
        title_rgb: title_rgb(q.flags, QUEST_FLAG_COMPLETE),
        body_key: q.long_key.clone(),
    })
}

/// Hovering text row `row`: a quest row and an item row show the quest's texts; an empty row closes the popup
/// (`None`).
pub fn hover_text(log: &QuestLog, row: usize) -> Option<Popup> {
    let r = rows(log).get(row)?.clone()?;
    match r.source {
        RowSource::Quest(slot) | RowSource::Item { slot, .. } => quest_popup(log, slot),
    }
}

/// Hovering icon `row`: only an icon whose bit 4 is set opens the popup; a quest icon shows the quest's texts, an
/// item icon the item's name (blue when complete) and description. Otherwise the popup is closed (`None`).
pub fn hover_icon(log: &QuestLog, row: usize) -> Option<Popup> {
    let r = rows(log).get(row)?.clone()?;
    r.icon.as_ref()?;
    match r.source {
        RowSource::Quest(slot) => quest_popup(log, slot),
        RowSource::Item { slot, item } => {
            let it = log.get(slot)?.items.get(item)?;
            Some(Popup {
                title_key: it.name_key.clone(),
                title_rgb: title_rgb(it.flags, QUESTITEM_FLAG_COMPLETE),
                body_key: it.desc_key.clone(),
            })
        }
    }
}

/// The two looks of the status-bar quest button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonLook {
    Normal,
    /// The red-framed look.
    Framed,
}

/// Framed tick points right after an announced change.
pub const FLASH_FIRST: u64 = 14;
/// Tick points per half cycle afterwards.
pub const FLASH_HALF: u64 = 16;

/// Game time after an announced change at which the flash ends by itself.
pub const FLASH_END_MS: u64 = 1_000_000;

/// The flash of the quest button. An announced change at tick point `c` while the pane is closed restarts it:
/// the button is framed at tick points c + 1 … c + 14, then alternates every 16 tick points between normal and framed,
/// starting with normal. Opening the pane ends it; a change while the pane is open does not flash. Results show at
/// the next tick point: at `c` itself the button keeps its earlier look.
///
/// Flash clock (rev 3): only tick points in which the status-bar pane is open count; while it is closed the flash
/// keeps its state and its phase stands still (a change made while it is closed flashes as if made when it reopens).
/// A location change does not restart it. It ends by itself [`FLASH_END_MS`] of game time after the change (kept by
/// [`super::QuestSystem`], which knows the game time).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuestButtonFlash {
    /// The flash since the latest restart or stop.
    now: Phase,
    /// The flash before the latest restart or stop, for looks at that tick.
    before: Phase,
    /// Tick of the latest restart or stop.
    changed_at: Option<u64>,
    /// The status-bar pane is closed.
    bar_closed: bool,
}

/// One flash: its start tick on the clock of open tick points, and the tick the clock stopped at while the status bar
/// is closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Phase {
    start: Option<u64>,
    paused_at: Option<u64>,
}

impl Phase {
    fn look(&self, tick: u64) -> ButtonLook {
        let t = self.paused_at.map_or(tick, |p| tick.min(p));
        look_since(self.start, t)
    }
}

fn look_since(start: Option<u64>, tick: u64) -> ButtonLook {
    let Some(c) = start else {
        return ButtonLook::Normal;
    };
    if tick <= c {
        return ButtonLook::Normal;
    }
    let d = tick - c;
    if d <= FLASH_FIRST {
        return ButtonLook::Framed;
    }
    if ((d - FLASH_FIRST - 1) / FLASH_HALF).is_multiple_of(2) {
        ButtonLook::Normal
    } else {
        ButtonLook::Framed
    }
}

impl QuestButtonFlash {
    /// Not flashing.
    pub fn new() -> QuestButtonFlash {
        QuestButtonFlash::default()
    }

    fn set(&mut self, start: Option<u64>, tick: u64) {
        self.before = self.now;
        self.now = Phase {
            start,
            paused_at: (start.is_some() && self.bar_closed).then_some(tick),
        };
        self.changed_at = Some(tick);
    }

    /// The status-bar pane opened or closed at tick point `tick`: the flash clock stops while it is closed and goes on
    /// from where it stood when it opens again (rev 3).
    pub fn set_bar_open(&mut self, tick: u64, open: bool) {
        if open == !self.bar_closed {
            return;
        }
        self.bar_closed = !open;
        let Some(start) = self.now.start else { return };
        match (open, self.now.paused_at) {
            (true, Some(p)) => {
                self.now = Phase {
                    start: Some(start + tick.saturating_sub(p)),
                    paused_at: None,
                };
            }
            (false, None) => self.now.paused_at = Some(tick),
            _ => {}
        }
    }

    /// An announced change at tick point `tick` while the pane is closed.
    pub fn restart(&mut self, tick: u64) {
        self.set(Some(tick), tick);
    }

    /// The quest pane was opened at `tick`: the flash ends.
    pub fn stop(&mut self, tick: u64) {
        self.set(None, tick);
    }

    /// Whether the button flashes (from the latest restart on).
    pub fn active(&self) -> bool {
        self.now.start.is_some()
    }

    /// The look shown at tick point `tick` (at or after the latest change; earlier ticks use the look of that tick).
    pub fn look(&self, tick: u64) -> ButtonLook {
        match self.changed_at {
            Some(c) if tick <= c => self.before.look(tick),
            _ => self.now.look(tick),
        }
    }
}
