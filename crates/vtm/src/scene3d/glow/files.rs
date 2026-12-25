//! Opens many small files of the game in a short time. The game looks for every file in ten folders on the disk
//! before it turns to its archives, and each look takes longer than reading the file. Here a folder is listed once.

use std::collections::{HashMap, HashSet};

use vtm_formats::archive::{MemberStream, ResStream, Resource};
use vtm_game::world::Install;

pub(super) struct Files<'a> {
    install: &'a Install,
    /// The names in every folder that was asked for so far, in lower case.
    folders: HashMap<Vec<u8>, HashSet<Vec<u8>>>,
}

impl<'a> Files<'a> {
    pub(super) fn new(install: &'a Install) -> Self {
        Self {
            install,
            folders: HashMap::new(),
        }
    }

    /// Opens the same file that the game would open.
    pub(super) fn open(&mut self, resource: &Resource) -> Option<ResStream> {
        let res = &self.install.res;
        for request in resource.requests() {
            for probe in res.roots().probes(request.kind, &request.name) {
                if self.on_disk(&probe.loose_path) {
                    return Some(res.open_resource(&self.install.fs, resource)?.stream);
                }
                for mounted in res.archives(probe.root) {
                    if let Some(member) = mounted.archive.find(&probe.candidate) {
                        let bytes = mounted.archive.member_bytes(member).ok()?;
                        return Some(ResStream::Member(MemberStream::new(bytes)));
                    }
                }
            }
        }
        None
    }

    fn on_disk(&mut self, path: &[u8]) -> bool {
        let cut = path.iter().rposition(|b| b"\\/".contains(b));
        let (folder, name) = path.split_at(cut.map_or(0, |i| i + 1));
        let fs = &self.install.fs;
        let names = self
            .folders
            .entry(folder.to_ascii_lowercase())
            .or_insert_with(|| {
                let all = fs.find([folder, b"*"].concat()).into_iter().flatten();
                all.map(|e| e.name.to_ascii_lowercase()).collect()
            });
        names.contains(&name.to_ascii_lowercase())
    }
}
