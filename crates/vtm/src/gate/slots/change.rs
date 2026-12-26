//! Saving under a name, renaming, deleting and taking that back.
//!
//! No step here can lose a save. A new file is complete on the disk before it
//! takes the place of the old one, a new name is checked against the old
//! bytes, and deleting only moves the file. If the disk refuses, the files
//! stay as they were and the player reads why.
use super::{Facts, Gate, PLACES, Save, Slots, file_name, own, own_places, picture, read};
use crate::gate::{resume, saver};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};

/// Deleted saves lie in this folder below the saves.
pub(super) const BIN: &str = "Deleted";
/// So many of them are kept.
const KEPT: usize = 20;
/// Letters of a name.
const LONGEST: usize = 40;

/// Work on the files, and what to say when it ends.
struct Errand {
    good: String,
    bad: &'static str,
    end: mpsc::Receiver<Result<(), String>>,
}
/// Something the writer was asked to do with one place.
pub(super) struct Order {
    pub slot: usize,
    /// What the place will hold.
    save: Option<Arc<Save>>,
    /// The deleted save that comes back to it.
    back: Option<String>,
    /// None for a save of the game, see [`Gate::slot_written`].
    errand: Option<Errand>,
    /// It has ended, but the list was not read since.
    pub done: bool,
}
impl Order {
    pub fn is_save(&self, slot: usize) -> bool {
        self.slot == slot && self.errand.is_none()
    }
}
impl Slots {
    fn order(&mut self, slot: usize, save: Option<Save>, errand: Option<Errand>) {
        self.bring(slot, save, errand, None);
    }
    fn bring(
        &mut self,
        slot: usize,
        save: Option<Save>,
        errand: Option<Errand>,
        back: Option<String>,
    ) {
        self.orders.push(Order {
            slot,
            save: save.map(Arc::new),
            back,
            errand,
            done: false,
        });
        self.foresee();
    }
    /// Shows the list as the orders will leave it.
    pub(super) fn foresee(&mut self) {
        for o in &self.orders {
            self.saves.retain(|s| s.slot != o.slot);
            self.saves.extend(o.save.clone());
            self.deleted.retain(|d| Some(&d.file) != o.back.as_ref());
        }
        read::sort(&mut self.saves);
    }
}

/// One line without control characters, not too long.
pub(super) fn tidy(name: &str) -> String {
    let words: Vec<_> = name.split_whitespace().collect();
    let clean = words.join(" ");
    let short: String = clean.chars().filter(|c| !c.is_control()).collect();
    let short: String = short.chars().take(LONGEST).collect();
    short.trim_end().to_owned()
}

impl Gate {
    /// A free name for a new save: the place, with a number if needed.
    pub(in crate::gate) fn suggest_name(&self) -> String {
        self.numbered(&tidy(self.campaign.title()), PLACES)
    }
    /// This name, with a number behind it if a save other than `but` has it.
    fn numbered(&self, name: &str, but: usize) -> String {
        let with = |n: usize| {
            let end = format!(" ({n})");
            let short: String = name.chars().take(LONGEST - end.len()).collect();
            short.trim_end().to_owned() + &end
        };
        std::iter::once(name.to_owned())
            .chain((2..=PLACES + 1).map(with))
            .find(|n| self.desk.slots.called(n, but).is_none())
            .unwrap_or_else(|| name.to_owned())
    }
    /// Why this name does not go, if it does not. A save without a name shows
    /// the number of its place, and another one could be called just that.
    pub(in crate::gate) fn name_problem(&self, slot: usize, name: &str) -> Option<String> {
        let mut name = tidy(name);
        if name.is_empty() {
            name = resume::slot_label(slot);
        }
        let other = self.desk.slots.called(&name, slot)?;
        Some(format!(
            "Another save is called {}. Choose a different name.",
            other.title()
        ))
    }
    /// Saves the game in one of the player's places. An empty name shows the
    /// number of the place. The caller asks before a save is replaced.
    pub(in crate::gate) fn save_as(&mut self, slot: usize, name: &str) -> Result<(), String> {
        let path = self.changeable(slot)?.join(file_name(slot));
        let s = &self.desk.slots;
        let listed = s.get(slot).is_some();
        // A save that is being deleted must be gone before its place is used.
        // The disk could still refuse that.
        if !s.known || s.orders.iter().any(|o| o.slot == slot && o.save.is_none()) {
            self.settle_slots();
        }
        if let Some(e) = self.name_problem(slot, name) {
            return Err(e);
        }
        // Nobody was asked about a save the list did not show.
        if !listed && !matches!(path.try_exists(), Ok(false)) {
            self.desk.slots.stale = true;
            return Err("Another save has just come to this place. Look again.".into());
        }
        let mut turn = self.capture_turn()?;
        turn.name = tidy(name);
        let c = &self.campaign;
        let shown = Save {
            name: turn.name.clone(),
            place: c.title().into(),
            chapter: c.region().into(),
            detail: resume::slot_detail(c, Some(&turn)),
            facts: Facts::of(c),
            played: c.played.0 / 1000,
            picture: self.desk.slots.view.clone(),
            ..Save::blank(slot, SystemTime::now())
        };
        turn.hand_over(&path);
        let s = &mut self.desk.slots;
        s.sent.push(slot);
        s.order(slot, Some(shown), None);
        s.notice = "Saving.".into();
        Ok(())
    }
    /// Loads any save of the list.
    pub(in crate::gate) fn load_slot(&mut self, slot: usize) -> Result<(), String> {
        let dir = self.slot_directory().ok_or("There are no saves here.")?;
        match resume::read_slot(&dir.join(file_name(slot))) {
            Ok((c, q)) => {
                self.last_xp = c.xp();
                self.reload = Some(c);
                self.resume = q;
                Ok(())
            }
            Err(e) => {
                self.desk.slots.stale = true;
                let title = self.desk.slots.get(slot).map(|s| s.title());
                let title = title.unwrap_or_else(|| resume::slot_label(slot));
                Err(format!("Cannot load {title}. {e}"))
            }
        }
    }
    pub(in crate::gate) fn rename_slot(&mut self, slot: usize, name: &str) -> Result<(), String> {
        let dir = self.changeable(slot)?;
        let name = tidy(name);
        let save = self.desk.slots.get(slot).ok_or("There is no such save.")?;
        if save.damaged.is_some() {
            return Err("This save is damaged and cannot get a new name.".into());
        }
        if save.name == name {
            return Ok(());
        }
        if let Some(e) = self.name_problem(slot, &name) {
            return Err(e);
        }
        let mut shown = save.clone();
        shown.name = name.clone();
        // An empty seal has the file read again, whatever becomes of this.
        shown.seal = Default::default();
        let errand = Errand {
            good: String::new(),
            bad: "Could not rename. The save is unchanged.",
            end: saver::act(&dir.join(file_name(slot)), move |path| rename(path, &name)),
        };
        self.desk.slots.order(slot, Some(shown), Some(errand));
        Ok(())
    }
    /// Everything but the autosave can be deleted. It can be brought back.
    pub(in crate::gate) fn delete_slot(&mut self, slot: usize) -> Result<(), String> {
        let dir = self.own_folder()?;
        if slot == 0 {
            return Err("The autosave belongs to the running game.".into());
        }
        let save = self.desk.slots.get(slot).ok_or("There is no such save.")?;
        let good = format!("Deleted {}.", save.title());
        let errand = Errand {
            good,
            bad: "Could not delete. The save is unchanged.",
            end: saver::act(&dir.join(file_name(slot)), move |path| delete(path, slot)),
        };
        let s = &mut self.desk.slots;
        s.bare.retain(|n| *n != slot);
        s.order(slot, None, Some(errand));
        Ok(())
    }
    /// Brings a deleted save back to its place, or to a free one.
    pub(in crate::gate) fn restore_slot(&mut self, file: &str) -> Result<(), String> {
        let dir = self.own_folder()?;
        let s = &self.desk.slots;
        let old = s.deleted.iter().find(|d| d.file == file);
        let title = old.ok_or("There is no such save.")?.title.clone();
        let (from, _) = read::origin(file).ok_or("There is no such save.")?;
        let place = Some(from).filter(|&n| s.get(n).is_none()).or(s.free());
        let place = place.ok_or("All places are taken. Delete another save first.")?;
        // Another save may have got its name meanwhile.
        let named = own(place) && title != resume::slot_label(from);
        let name = named.then(|| self.numbered(&title, place));
        let shown = Save {
            name: name.clone().unwrap_or_default(),
            ..Save::blank(place, SystemTime::now())
        };
        let new = name.filter(|n| *n != title);
        let good = format!("{} is back.", new.as_ref().unwrap_or(&title));
        let from = file.to_owned();
        let errand = Errand {
            good,
            bad: "Could not bring it back. It is still among the deleted saves.",
            end: saver::act(&dir, move |dir| restore(dir, &from, place, new.as_deref())),
        };
        let back = Some(file.to_owned());
        (self.desk.slots).bring(place, Some(shown), Some(errand), back);
        Ok(())
    }
    /// Work on the saves is on its way.
    pub(in crate::gate) fn slots_busy(&self) -> bool {
        self.desk.slots.orders.iter().any(|o| !o.done)
    }
    /// The saves of the preview are only for loading.
    fn own_folder(&self) -> Result<std::path::PathBuf, String> {
        let dir = self
            .slot_directory()
            .filter(|d| self.saves.as_deref() == Some(*d));
        Ok(dir
            .ok_or("These saves cannot be changed here.")?
            .to_path_buf())
    }
    fn changeable(&self, slot: usize) -> Result<std::path::PathBuf, String> {
        if !own(slot) {
            return Err("The game writes this save itself.".into());
        }
        self.own_folder()
    }
    pub(super) fn collect_errands(&mut self) {
        let s = &mut self.desk.slots;
        let (mut good, mut bad) = (None, None);
        for o in s.orders.iter_mut().filter(|o| !o.done) {
            let Some(e) = &o.errand else { continue };
            match e.end.try_recv() {
                Ok(Ok(())) => good = Some(e.good.clone()),
                Ok(Err(why)) => bad = Some(format!("{} {why}", e.bad)),
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => bad = Some(format!("{} The writer has stopped.", e.bad)),
            }
            o.done = true;
            s.stale = true;
        }
        // What went well in the same moment does not cover a failure.
        if let Some(line) = bad.or(good) {
            s.notice = line;
        }
    }
}

/// The same save with another name. Every other byte stays.
pub(super) fn renamed(bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let strange = || "This save has an unknown form.".to_owned();
    let text = std::str::from_utf8(bytes).map_err(|_| strange())?;
    let mut rest = text.strip_prefix('{').ok_or_else(strange)?;
    if let Some((line, after)) = rest.trim_start_matches(['\r', '\n']).split_once('\n')
        && line.starts_with("  \"name\": ")
        && line.trim_end().ends_with(',')
    {
        rest = after;
    }
    let rest = rest.trim_start_matches(['\r', '\n']);
    let line = if name.is_empty() {
        String::new()
    } else {
        let name = serde_json::to_string(name).map_err(|e| e.to_string())?;
        format!("  \"name\": {name},\n")
    };
    let new = format!("{{\n{line}{rest}").into_bytes();
    // Nothing is written that is not the same save.
    let bare = |b: &[u8]| -> Result<serde_json::Value, String> {
        let mut v: serde_json::Value = serde_json::from_slice(b).map_err(|e| e.to_string())?;
        v.as_object_mut().ok_or_else(strange)?.remove("name");
        Ok(v)
    };
    if bare(&new)? != bare(bytes)? || read::name(&new) != name {
        return Err(strange());
    }
    resume::decode_slot(&new)?;
    Ok(new)
}
fn rename(path: &Path, name: &str) -> Result<(), String> {
    let old = saver::patient(|| std::fs::read(path)).map_err(|e| e.to_string())?;
    let new = renamed(&old, name)?;
    let when = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    saver::replace_by(path, |mut f| {
        f.write_all(&new)?;
        // The date is that of the game, not of the name. The order of the list
        // and the picture depend on it.
        if let Some(when) = when {
            let _ = f.set_modified(when);
        }
        f.sync_all()
    })
}

fn delete(path: &Path, slot: usize) -> Result<(), String> {
    let bin = path.parent().ok_or("There is no folder.")?.join(BIN);
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let mut stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    // Two in the same moment, or a clock that was set back.
    while bin.join(format!("{stamp}-{}", file_name(slot))).exists() {
        stamp += 1;
    }
    let target = bin.join(format!("{stamp}-{}", file_name(slot)));
    saver::patient(|| std::fs::rename(path, &target)).map_err(|e| e.to_string())?;
    let _ = std::fs::rename(picture::file(path), picture::file(&target));
    prune(&bin);
    Ok(())
}
/// The oldest go for good when there are too many.
fn prune(bin: &Path) {
    let files = std::fs::read_dir(bin).into_iter().flatten().flatten();
    let mut all: Vec<_> = files
        .filter_map(|e| Some((read::origin(e.file_name().to_str()?)?.1, e.path())))
        .collect();
    all.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    for (_, path) in all.iter().skip(KEPT) {
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(picture::file(path));
    }
}
fn restore(dir: &Path, file: &str, place: usize, name: Option<&str>) -> Result<(), String> {
    let from = dir.join(BIN).join(file);
    // A place that cannot be looked at counts as taken.
    let empty = |n: &usize| matches!(dir.join(file_name(*n)).try_exists(), Ok(false));
    let place = std::iter::once(place)
        .chain(own_places())
        .find(empty)
        .ok_or("All places are taken. Delete another save first.")?;
    let to = dir.join(file_name(place));
    saver::patient(|| std::fs::rename(&from, &to)).map_err(|e| e.to_string())?;
    // An older picture of that place must not show up with this save.
    if std::fs::rename(picture::file(&from), picture::file(&to)).is_err() {
        let _ = std::fs::remove_file(picture::file(&to));
    }
    // It is back, with the new name or without.
    if let Some(Err(e)) = name.map(|n| rename(&to, n)) {
        log::warn!("{} keeps its name. {e}", file_name(place));
    }
    Ok(())
}
