//! Reading the save folder. Runs on the thread of the writer.
use super::{Deleted, Facts, Kind, PLACES, Save, change::BIN, file_name, own, picture, place_of};
use crate::gate::{resume, saver};
use serde::Deserialize;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Size and time of the save and of its picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct Seal {
    save: Option<(u64, SystemTime)>,
    picture: Option<(u64, SystemTime)>,
}
impl Seal {
    fn of(path: &Path) -> Self {
        Self {
            save: stamp(path),
            picture: stamp(&picture::file(path)),
        }
    }
    /// The picture was taken for this very save. The autosave is written too
    /// often for a picture each time, so one of the last minutes is right.
    fn shows(&self, slot: usize) -> bool {
        let late = Duration::from_secs(if slot == 0 { 600 } else { 0 });
        matches!((self.save, self.picture), (Some((_, s)), Some((_, p))) if p + late >= s)
    }
}
fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    Some((m.len(), m.modified().unwrap_or(UNIX_EPOCH)))
}

pub(super) struct Found {
    pub saves: Vec<Arc<Save>>,
    pub deleted: Vec<Deleted>,
}

/// Only files that changed since the last time are opened.
pub(super) fn scan(dir: &Path, saves: &[Arc<Save>], deleted: &[Deleted]) -> Found {
    let mut found: Vec<_> = (0..PLACES)
        .filter_map(|slot| {
            let path = dir.join(file_name(slot));
            let seal = Seal::of(&path);
            let (_, when) = seal.save?;
            let same = |s: &&Arc<Save>| s.slot == slot && s.seal == seal;
            Some(match saves.iter().find(same) {
                Some(old) => old.clone(),
                None => Arc::new(open(&path, slot, seal, when)),
            })
        })
        .collect();
    sort(&mut found);
    Found {
        saves: found,
        deleted: bin(&dir.join(BIN), deleted),
    }
}
/// The newest first. Two of the same moment stand in the order of their numbers.
pub(super) fn sort(saves: &mut [Arc<Save>]) {
    saves.sort_by_key(|s| (std::cmp::Reverse(s.when), s.slot));
}
impl Save {
    /// Nothing known but the place. The empty seal has the file read again.
    pub(super) fn blank(slot: usize, when: SystemTime) -> Self {
        Self {
            slot,
            kind: Kind::of(slot),
            name: String::new(),
            place: String::new(),
            chapter: String::new(),
            detail: String::new(),
            facts: Facts::default(),
            when,
            played: 0,
            picture: None,
            damaged: None,
            seal: Seal::default(),
        }
    }
}
fn open(path: &Path, slot: usize, seal: Seal, when: SystemTime) -> Save {
    let mut save = Save {
        seal,
        ..Save::blank(slot, when)
    };
    let bytes = saver::patient(|| std::fs::read(path)).map_err(|e| e.to_string());
    match bytes.and_then(|b| shown(&b)) {
        Ok(([place, chapter, detail, name], played, facts)) => {
            save.facts = facts;
            (save.place, save.chapter, save.detail) = (place, chapter, detail);
            save.played = played;
            if own(slot) {
                save.name = name;
            }
        }
        Err(e) => save.damaged = Some(e),
    }
    if seal.shows(slot) {
        let bytes = std::fs::read(picture::file(path)).ok();
        save.picture = bytes.and_then(|b| picture::decode(&b)).map(Arc::new);
    }
    save
}

/// Place, chapter, detail and name of a save, how long it was played, and
/// what else the window tells about it.
pub(super) fn shown(bytes: &[u8]) -> Result<([String; 4], u64, Facts), String> {
    let (c, q) = resume::decode_slot(bytes)?;
    let detail = resume::slot_detail(&c, q.as_ref());
    let words = [c.title().into(), c.region().into(), detail, name(bytes)];
    Ok((words, c.played.0 / 1000, Facts::of(&c)))
}
/// The name the player gave this save, or empty.
pub(super) fn name(bytes: &[u8]) -> String {
    #[derive(Deserialize)]
    struct Named {
        #[serde(default)]
        name: String,
    }
    let read = serde_json::from_slice::<Named>(bytes);
    super::change::tidy(&read.map(|n| n.name).unwrap_or_default())
}

/// The number of the place and the time a file in the folder of deleted
/// saves carries in its name.
pub(super) fn origin(file: &str) -> Option<(usize, u128)> {
    let (stamp, name) = file.split_once('-')?;
    let slot = place_of(name)?;
    Some((slot, stamp.parse().ok()?))
}
fn bin(dir: &Path, old: &[Deleted]) -> Vec<Deleted> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<_> = files
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            let (slot, stamp) = origin(&file)?;
            let known = old.iter().find(|d| d.file == file).cloned();
            Some((
                stamp,
                known.unwrap_or_else(|| {
                    let bytes = std::fs::read(e.path()).unwrap_or_default();
                    let title = Some(name(&bytes)).filter(|n| !n.is_empty());
                    Deleted {
                        title: title.unwrap_or_else(|| resume::slot_label(slot)),
                        when: UNIX_EPOCH + Duration::from_nanos(stamp as u64),
                        file,
                    }
                }),
            ))
        })
        .collect();
    all.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    all.into_iter().map(|(_, d)| d).collect()
}
