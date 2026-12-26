//! The key sets and `controls.json`.
//!
//! The file of the earlier builds lists every key, defaults included. Those
//! lines stay in the file as they are, so an earlier build still finds them.
//! What this build needs stands beside them and names only the keys the player
//! chose, so that a new default reaches everybody who did not choose.
use super::*;
use serde_json::Value;
use std::path::Path;

const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::gate) enum Set {
    /// The keys of the new interface.
    #[default]
    New,
    /// The keys before the new interface.
    Classic,
    /// The keys of the first Mines release.
    Mines,
}
/// Where the classic set differs from the table: primary and secondary key.
/// A command that is new gets a key here only if that key was free.
const CLASSIC: &[(Bind, &str, &str)] = &[
    (Bind::Skills, "K", ""),
    (Bind::Powers, "B", ""),
    (Bind::PlanRound, "SHIFT+K", ""),
    (Bind::Focus, "F1", ""),
    (Bind::Belt1, "F2", ""),
    (Bind::Belt2, "F3", ""),
    (Bind::Belt3, "F4", ""),
    (Bind::Person1, "SHIFT+F1", ""),
    (Bind::Person2, "SHIFT+F2", ""),
    (Bind::Person3, "SHIFT+F3", ""),
    (Bind::Person4, "SHIFT+F4", ""),
];
impl Set {
    pub const ALL: [Self; 3] = [Self::New, Self::Classic, Self::Mines];
    pub fn label(self) -> &'static str {
        match self {
            Self::New => "New keys",
            Self::Classic => "Classic keys",
            Self::Mines => "Mines keys",
        }
    }
    pub(super) fn pair(self, b: Bind) -> [&'static str; 2] {
        let (_, _, primary, alt, mines) = b.info();
        match self {
            Self::New => [primary, alt],
            Self::Classic => CLASSIC
                .iter()
                .find(|c| c.0 == b)
                .map_or([primary, alt], |c| [c.1, c.2]),
            Self::Mines => {
                let alt = match b {
                    Bind::Slot1
                    | Bind::Slot2
                    | Bind::Slot3
                    | Bind::Slot4
                    | Bind::Slot5
                    | Bind::Slot6
                    | Bind::Slot7
                    | Bind::Slot8 => primary,
                    Bind::Inventory => "C",
                    Bind::QuickLoad => "F8",
                    Bind::Next => "RBRACKET",
                    _ if mines == primary => alt,
                    _ => "",
                };
                [mines, alt]
            }
        }
    }
    pub(super) fn bindings(self) -> Vec<[u16; 2]> {
        Bind::ALL
            .iter()
            .map(|&b| {
                let [a, z] = self.pair(b).map(code);
                [a, if a == z { 0 } else { z }]
            })
            .collect()
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub(super) struct Profile {
    pub classic: bool,
    #[serde(default)]
    pub reaction: Reaction,
    /// Attacks are taken without a question. Older builds ignore this.
    #[serde(default)]
    pub never: bool,
    /// The defense that comes back when attacks are answered by themselves.
    #[serde(default)]
    pub usual: Reaction,
    /// Where the answer to one kind of attack is another. Older builds ignore this.
    #[serde(default)]
    pub kinds: [Option<super::kinds::Answer>; 4],
    /// What an earlier build wrote, untouched. Only read when no newer list exists.
    #[serde(default)]
    changes: Vec<Value>,
    #[serde(default)]
    pub hotbar: [Option<Plan>; 12],
    #[serde(default)]
    version: u32,
    #[serde(default)]
    pub set: Set,
    /// The keys that differ from the set, by name of the command.
    #[serde(default)]
    keys: Vec<Value>,
}
/// Reads one line of either list. A command this build does not know is
/// skipped, so that it cannot reset all the others.
fn entry(line: &Value) -> Option<(Bind, usize, u16)> {
    let name = match line.get(0)?.as_str()? {
        "Shove" => "Tackle",
        "Member2" => "Belt1",
        "Member3" => "Belt2",
        "Member4" => "Belt3",
        name => name,
    };
    let bind = Bind::ALL
        .iter()
        .copied()
        .find(|b| format!("{b:?}") == name)?;
    let col = line.get(1)?.as_u64()? as usize;
    let key = u16::try_from(line.get(2)?.as_u64()?).ok()?;
    (col < 2 && key < 2048 && key != Dik::ESCAPE.0 as u16).then_some((bind, col, key))
}
/// Gives a key to one command and takes it from every other.
fn put(bindings: &mut [[u16; 2]], bind: Bind, col: usize, key: u16) {
    if key != 0 {
        for n in bindings.iter_mut().flatten().filter(|n| **n == key) {
            *n = 0;
        }
    }
    bindings[bind as usize][col] = key;
}
/// The set with the player's own keys on top. They win every clash.
fn overlay(set: Set, chosen: &[(Bind, usize, u16)]) -> Vec<[u16; 2]> {
    let mut bindings = set.bindings();
    for &(b, col, key) in chosen {
        put(&mut bindings, b, col, key);
    }
    bindings
}
/// What the player chose. A command that only lost its key to such a choice is
/// not one itself.
fn chosen(set: Set, bindings: &[[u16; 2]]) -> Vec<(Bind, usize, u16)> {
    let base = set.bindings();
    let mut list = vec![];
    for &b in Bind::ALL {
        for col in 0..2 {
            let (now, before) = (bindings[b as usize][col], base[b as usize][col]);
            let lost = now == 0 && bindings.iter().flatten().any(|&k| k == before);
            if now != before && !lost {
                list.push((b, col, now));
            }
        }
    }
    list
}
impl Profile {
    pub fn decode(bytes: &[u8]) -> serde_json::Result<Self> {
        // Drop just what is retired or unknown. One obsolete name must not
        // reset all keys.
        let mut raw: Value = serde_json::from_slice(bytes)?;
        if let Some(slots) = raw.get_mut("hotbar").and_then(|v| v.as_array_mut()) {
            for plan in slots.iter_mut() {
                if serde_json::from_value::<Plan>(plan.clone()).is_err() {
                    *plan = Value::Null;
                }
            }
        }
        if let Some(lines) = raw.as_object_mut() {
            if lines
                .get("set")
                .is_some_and(|v| Set::deserialize(v).is_err())
            {
                lines.remove("set");
            }
            let known = <[Option<super::kinds::Answer>; 4]>::deserialize;
            if lines.get("kinds").is_some_and(|v| known(v).is_err()) {
                lines.remove("kinds");
            }
            for name in ["reaction", "usual"] {
                if (lines.get(name)).is_some_and(|v| Reaction::deserialize(v).is_err()) {
                    lines.remove(name);
                }
            }
        }
        serde_json::from_value(raw)
    }
    fn old(&self) -> bool {
        self.version == 0
    }
    /// The set of the earlier build that wrote the file, and its keys.
    fn before(&self) -> (Set, Vec<(Bind, usize, u16)>) {
        let set = if self.classic {
            Set::Mines
        } else {
            Set::Classic
        };
        (set, self.lines())
    }
    pub fn lines(&self) -> Vec<(Bind, usize, u16)> {
        self.changes.iter().filter_map(entry).collect()
    }
    /// The keys the player chose. An old file is compared with the defaults of
    /// its own time first.
    pub fn choices(&self) -> Vec<(Bind, usize, u16)> {
        if self.old() {
            let (set, lines) = self.before();
            chosen(set, &overlay(set, &lines))
        } else {
            self.keys.iter().filter_map(entry).collect()
        }
    }
    fn target(&self) -> Set {
        if self.old() && self.classic {
            Set::Mines
        } else if self.old() {
            Set::New
        } else {
            self.set
        }
    }
}
impl Keys {
    pub fn from_dir(dir: Option<&Path>) -> Self {
        dir.and_then(|d| saver::read(&d.join("controls.json")).ok())
            .and_then(|b| Profile::decode(&b).ok())
            .map_or_else(|| Self::preset(Set::New), Self::from_profile)
    }
    pub(super) fn from_profile(mut profile: Profile) -> Self {
        let set = profile.target();
        let bindings = overlay(set, &profile.choices());
        for p in &mut profile.hotbar {
            *p = p.filter(|&p| maneuvers::entry(p).is_some());
        }
        let moved = profile.old();
        profile.set = set;
        let mut keys = Self {
            profile,
            bindings,
            ..Self::default()
        };
        if moved {
            keys.report();
        }
        keys
    }
    pub(super) fn preset(set: Set) -> Self {
        Self {
            profile: Profile {
                classic: set == Set::Mines,
                set,
                version: VERSION,
                ..Profile::default()
            },
            bindings: set.bindings(),
            ..Self::default()
        }
    }
    /// Puts a whole set in place. The keys of an earlier build stay in the file
    /// unless the player asks for its set.
    pub(super) fn choose(&mut self, set: Set) {
        self.bindings = set.bindings();
        self.profile.set = set;
        self.profile.hotbar = Default::default();
        if set != Set::New {
            self.profile.classic = set == Set::Mines;
            self.profile.changes.clear();
        }
    }
    /// Names the new commands that found their key taken.
    fn report(&mut self) {
        let without: Vec<_> = Bind::ALL
            .iter()
            .filter(|&&b| self.bindings[b as usize] == [0; 2])
            .filter(|&&b| !self.profile.set.pair(b)[0].is_empty())
            .map(|&b| b.info().1)
            .collect();
        if !without.is_empty() {
            self.msg = format!(
                "Your keys were kept. Without a key: {}.",
                without.join(", ")
            );
        }
    }
    pub(super) fn assign(&mut self, bind: Bind, col: usize, k: u16) {
        put(&mut self.bindings, bind, col, k);
    }
    /// What goes into the file now.
    pub(super) fn saved(&self) -> Profile {
        Profile {
            version: VERSION,
            keys: chosen(self.profile.set, &self.bindings)
                .into_iter()
                .map(|(b, col, key)| serde_json::json!([format!("{b:?}"), col, key]))
                .collect(),
            ..self.profile.clone()
        }
    }
    pub(super) fn persist(&mut self, dir: Option<&Path>) {
        let Some(dir) = dir else {
            return;
        };
        let profile = self.saved();
        saver::put(&dir.join("controls.json"), saver::When::Soon, move || {
            saver::bytes(&profile)
        });
    }
    pub(in crate::gate) fn save_failed(&mut self, e: &str) {
        self.msg = format!("Controls could not be saved. {e}");
    }
    /// Compares the loaded keys with a file on disk, for the replay checks.
    pub(in crate::gate) fn verify_profile(&self, path: &Path) -> Result<usize, String> {
        let bytes = saver::read(path).map_err(|e| e.to_string())?;
        let old = Profile::decode(&bytes).map_err(|e| e.to_string())?;
        if self.profile.set != old.target()
            || self.profile.reaction != old.reaction
            || self.profile.hotbar != old.hotbar
        {
            return Err("Changed preset, guard preference or hotbar on profile load".into());
        }
        let choices = old.choices();
        for &(bind, col, key) in &choices {
            if self.bindings[bind as usize][col] != key {
                return Err(format!("Lost binding for {bind:?} in column {col}"));
            }
        }
        Ok(choices.len())
    }
}
