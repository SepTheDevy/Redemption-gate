//! What the save window shows and does, without drawing it.
//!
//! The twelve files keep their names and places, so an older build and the
//! launcher find them. Everything around them is optional: the name stands in
//! the save, the picture beside it, deleted saves lie in a folder of their
//! own. The writer of the saves does all of this work in its turn, so nothing
//! here can meet a save that is still being written.
use super::{Gate, Panel, resume, saver};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant, SystemTime};

mod change;
mod date;
mod picture;
mod read;
#[cfg(test)]
mod tests;

pub(super) use picture::Shot;

/// How long a chronicle was played, in milliseconds.
///
/// Two states of a chronicle are the same whatever the clock says, so two
/// times always count as equal.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Played(pub u64);
impl PartialEq for Played {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Played {
    pub fn is_zero(&self) -> bool {
        self.0 == 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    /// Saved by the player under a name.
    Own,
    Quick,
    /// Written by the game: the autosave and the starts of the chapters.
    Automatic,
}
impl Kind {
    pub fn of(slot: usize) -> Self {
        match slot {
            1 => Self::Quick,
            _ if own(slot) => Self::Own,
            _ => Self::Automatic,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Own => "Saved by you",
            Self::Quick => "Quicksave",
            Self::Automatic => "Automatic",
        }
    }
}
fn own(slot: usize) -> bool {
    (2..resume::PREVIOUS).contains(&slot)
}

/// One save as the window shows it.
#[derive(Clone, Debug)]
pub(super) struct Save {
    /// Its number in [`resume::SLOTS`], the same as in `Action::ReadSlot`.
    pub slot: usize,
    pub kind: Kind,
    /// What the player called it, or empty.
    pub name: String,
    pub place: String,
    pub chapter: String,
    /// Health, experience and what was going on.
    pub detail: String,
    pub when: SystemTime,
    /// Seconds, zero for a save from before the clock.
    pub played: u64,
    pub picture: Option<Arc<Shot>>,
    /// Why it cannot be loaded.
    pub damaged: Option<String>,
    /// Tells whether the files are still the ones that were read.
    seal: read::Seal,
}
impl Save {
    pub fn title(&self) -> String {
        if self.name.is_empty() {
            resume::slot_label(self.slot)
        } else {
            self.name.clone()
        }
    }
    /// "5 minutes ago", or the day once it is a week old.
    pub fn date(&self, now: SystemTime) -> String {
        date::text(self.when, now)
    }
    /// "3 h 25 min", or none if nobody counted.
    pub fn playing_time(&self) -> Option<String> {
        date::span(self.played)
    }
}

/// A deleted save that can come back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Deleted {
    pub file: String,
    pub title: String,
    pub when: SystemTime,
}

/// The list as it was read last, and the work that is on its way.
#[derive(Default)]
pub(super) struct Slots {
    /// The newest first. Arrives a moment after the game started.
    pub saves: Vec<Arc<Save>>,
    /// The one deleted last comes first.
    pub deleted: Vec<Deleted>,
    /// The last result, good or bad, in one sentence.
    pub notice: String,
    /// The list was read at least once.
    pub known: bool,
    dir: Option<PathBuf>,
    stale: bool,
    reading: Option<mpsc::Receiver<read::Found>>,
    /// What the writer still has to do. The list shows at once what will come
    /// of it, so that no place is given away twice and nothing is ordered twice.
    orders: Vec<change::Order>,
    /// Places this game has saved in. A result for another one belongs to the
    /// game before the last loading.
    pub sent: Vec<usize>,
    /// Saves that wait for a picture.
    bare: Vec<usize>,
    /// A window is about to open that could save.
    asked: bool,
    view: Option<Arc<Shot>>,
    viewed: Option<Instant>,
    shots: Vec<mpsc::Receiver<Arc<Shot>>>,
    autosaved: Option<Instant>,
    clock: Option<Instant>,
}
impl Slots {
    pub fn get(&self, slot: usize) -> Option<&Save> {
        self.saves
            .iter()
            .find(|s| s.slot == slot)
            .map(AsRef::as_ref)
    }
    /// The save for "Continue": the newest that loads. The starts of the
    /// chapters are looked for in the list only.
    pub fn newest(&self) -> Option<&Save> {
        self.saves
            .iter()
            .find(|s| s.slot < resume::PREVIOUS && s.damaged.is_none())
            .map(AsRef::as_ref)
    }
    /// A place for one more save of the player. One that is just being emptied
    /// comes last, because saving there has to wait for the disk.
    pub fn free(&self) -> Option<usize> {
        let empty = || (2..resume::PREVIOUS).filter(|&n| self.get(n).is_none());
        let quiet = |n: &usize| self.orders.iter().all(|o| o.slot != *n);
        empty().find(quiet).or_else(|| empty().next())
    }
    /// The save that already has this name.
    fn called(&self, name: &str, but: usize) -> Option<&Save> {
        let name = name.to_lowercase();
        self.saves
            .iter()
            .find(|s| s.slot != but && s.title().to_lowercase() == name)
            .map(AsRef::as_ref)
    }
}

/// The autosave gets a new picture this often. More would cost pictures per
/// second for nothing.
const FRESH: Duration = Duration::from_secs(120);
/// A picture of the world is good for a save made in the next window, not for
/// one made after walking on.
const VIEW: Duration = Duration::from_secs(2);
/// A longer pause between two pictures was a loading screen or a sleeping
/// computer.
const PAUSE: Duration = Duration::from_secs(1);

impl Gate {
    /// Once per frame, see [`Gate::tend_saves`]: the clock, the list and the
    /// results of the work that ended.
    pub(super) fn tend_slots(&mut self) {
        let now = Instant::now();
        let before = self.desk.slots.clock.replace(now);
        if let Some(before) = before
            && !self.startup
        {
            self.play_on(now.duration_since(before));
        }
        self.forget_view(now);
        self.collect_slots();
        self.read_slots();
    }
    fn play_on(&mut self, time: Duration) {
        self.campaign.played.0 += time.min(PAUSE).as_millis() as u64;
        // A second try goes on counting where the first one ended.
        self.checkpoint.played = self.campaign.played;
    }
    fn forget_view(&mut self, now: Instant) {
        let s = &mut self.desk.slots;
        if self.panel == Panel::World && s.viewed.is_none_or(|t| now.duration_since(t) > VIEW) {
            s.view = None;
        }
    }
    fn collect_slots(&mut self) {
        self.collect_errands();
        let s = &mut self.desk.slots;
        s.shots.retain(|rx| match rx.try_recv() {
            Ok(shot) => {
                s.view = Some(shot);
                false
            }
            Err(e) => e == mpsc::TryRecvError::Empty,
        });
        match s.reading.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(found)) => {
                s.saves = found.saves;
                s.deleted = found.deleted;
                s.known = true;
                s.reading = None;
                s.foresee();
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => s.reading = None,
            _ => {}
        }
    }
    /// Reads what has changed, beside the game.
    fn read_slots(&mut self) {
        let dir = self.slot_directory().map(Path::to_path_buf);
        let s = &mut self.desk.slots;
        if s.dir != dir {
            *s = Slots {
                dir: dir.clone(),
                stale: true,
                clock: s.clock,
                ..Slots::default()
            };
        }
        let Some(dir) = dir else { return };
        if s.reading.is_some() || !std::mem::take(&mut s.stale) {
            return;
        }
        // What has ended by now is seen by this reading.
        s.orders.retain(|o| !o.done);
        let (tx, rx) = mpsc::channel();
        s.reading = Some(rx);
        let old = (s.saves.clone(), s.deleted.clone());
        let _ = saver::act(&dir, move |dir| {
            let _ = tx.send(read::scan(dir, &old.0, &old.1));
            Ok(())
        });
    }
    /// The save window opens: files may have come from outside.
    pub(super) fn refresh_slots(&mut self) {
        self.desk.slots.stale = true;
        self.desk.slots.notice.clear();
    }
    /// Waits for the list, for tests and checks.
    pub(super) fn settle_slots(&mut self) {
        for _ in 0..4 {
            saver::flush();
            self.collect_slots();
            if self.desk.slots.known && !self.desk.slots.stale {
                return;
            }
            self.read_slots();
        }
    }
    /// The writer has finished a save of the game.
    pub(super) fn slot_written(&mut self, slot: usize, error: Option<&str>) {
        let s = &mut self.desk.slots;
        s.stale = true;
        let ours = s.sent.contains(&slot);
        s.sent.retain(|n| *n != slot);
        for o in s.orders.iter_mut().filter(|o| o.is_save(slot)) {
            o.done = true;
        }
        let label = resume::slot_label(slot);
        if let Some(e) = error {
            s.notice = format!("Could not save {label}. {e}");
            return;
        }
        if own(slot) {
            s.notice = "Saved.".into();
        }
        // The world of now would be the wrong picture for another game. The
        // autosave is soon written again.
        if ours || slot == 0 {
            self.wish_picture(slot);
        }
    }
}
