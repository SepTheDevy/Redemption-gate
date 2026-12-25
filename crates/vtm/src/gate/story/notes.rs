//! What the player has read, heard, seen and marked. It travels in the
//! campaign file. An earlier build skips it, and a damaged part is left out
//! instead of keeping the save from loading.
use super::*;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Own marks on one level. More would hide the picture below them.
pub const MARKS: usize = 40;
/// Letters in the name of a mark.
pub const NAME: usize = 32;

#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
pub(in crate::gate) enum MarkKind {
    #[default]
    Note,
    Danger,
    Loot,
    Way,
    Person,
}
impl MarkKind {
    pub const ALL: [Self; 5] = [
        Self::Note,
        Self::Danger,
        Self::Loot,
        Self::Way,
        Self::Person,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Note => "Note",
            Self::Danger => "Danger",
            Self::Loot => "Loot",
            Self::Way => "Way",
            Self::Person => "Person",
        }
    }
}
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) struct Mark {
    pub name: String,
    pub at: Pos,
    #[serde(default)]
    pub kind: MarkKind,
}
/// The faces of a level that somebody of the group has seen.
#[derive(Clone, Default, PartialEq, Debug)]
pub(in crate::gate) struct Seen(Vec<u64>);
impl Seen {
    pub fn has(&self, face: usize) -> bool {
        self.0
            .get(face / 64)
            .is_some_and(|w| w >> (face % 64) & 1 == 1)
    }
    /// True when the face was not seen before.
    pub fn add(&mut self, face: usize) -> bool {
        if self.has(face) {
            return false;
        }
        if self.0.len() <= face / 64 {
            self.0.resize(face / 64 + 1, 0);
        }
        self.0[face / 64] |= 1 << (face % 64);
        true
    }
    pub fn count(&self) -> usize {
        self.0.iter().map(|w| w.count_ones() as usize).sum()
    }
    fn write(&self) -> String {
        let words: Vec<_> = self.0.iter().map(|w| format!("{w:x}")).collect();
        words.join(".")
    }
    fn read(text: &str) -> Option<Self> {
        // No level has a million faces. A broken file must not fill the memory.
        if text.len() > 270_000 {
            return None;
        }
        text.split('.')
            .map(|w| u64::from_str_radix(w, 16).ok())
            .collect::<Option<_>>()
            .map(Self)
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(from = "Value", into = "Value")]
pub(in crate::gate) struct Notes {
    /// False for a campaign of an earlier build: what it knows is not news.
    begun: bool,
    pub hide_finished: bool,
    /// Entry of the journal and the state in which it was read.
    read: BTreeMap<String, u16>,
    /// Answers given in talks, by the name of their node.
    said: BTreeSet<String>,
    seen: BTreeMap<String, Seen>,
    marks: BTreeMap<String, Vec<Mark>>,
}
impl Notes {
    pub fn started() -> Self {
        Self {
            begun: true,
            ..Self::default()
        }
    }
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
    pub(super) fn begun(&self) -> bool {
        self.begun
    }
    pub(super) fn begin(&mut self) {
        self.begun = true;
    }
    pub fn is_read(&self, id: &str, stamp: u16) -> bool {
        self.read.get(id) == Some(&stamp)
    }
    pub fn set_read(&mut self, id: &str, stamp: u16) {
        self.read.insert(id.to_owned(), stamp);
    }
    pub fn has_said(&self, answer: &str) -> bool {
        self.said.contains(answer)
    }
    pub fn say(&mut self, answer: &str) {
        self.said.insert(answer.to_owned());
    }
    pub fn seen(&self, level: &str) -> Option<&Seen> {
        self.seen.get(level)
    }
    pub fn see(&mut self, level: &str, face: usize) -> bool {
        match self.seen.get_mut(level) {
            Some(s) => s.add(face),
            None => self.seen.entry(level.to_owned()).or_default().add(face),
        }
    }
    /// Takes over every face that `other` has seen.
    pub fn learn(&mut self, other: &Self) {
        for (level, seen) in &other.seen {
            let mine = &mut self.seen.entry(level.clone()).or_default().0;
            mine.resize(mine.len().max(seen.0.len()), 0);
            for (a, b) in mine.iter_mut().zip(&seen.0) {
                *a |= b;
            }
        }
    }
    /// For comparing two moments: the map learns with every drawn picture.
    pub fn forget_floors(&mut self) {
        self.seen.clear();
    }
    pub fn marks(&self, level: &str) -> &[Mark] {
        self.marks.get(level).map_or(&[], Vec::as_slice)
    }
    /// Adds a mark, or says why not.
    pub fn mark(
        &mut self,
        level: &str,
        name: &str,
        at: Pos,
        kind: MarkKind,
    ) -> Result<usize, &'static str> {
        let mark = Mark {
            name: tidy(name).unwrap_or_else(|| kind.name().to_owned()),
            at,
            kind,
        };
        if !at.iter().all(|v| v.is_finite()) {
            return Err("There is no ground here.");
        }
        let marks = self.marks.entry(level.to_owned()).or_default();
        if marks.len() >= MARKS {
            return Err("This map is full. Remove a mark first.");
        }
        marks.push(mark);
        Ok(marks.len() - 1)
    }
    /// A new name or kind for a mark. An empty name changes nothing.
    pub fn change_mark(&mut self, level: &str, i: usize, name: &str, kind: MarkKind) -> bool {
        let Some(m) = self.marks.get_mut(level).and_then(|m| m.get_mut(i)) else {
            return false;
        };
        if let Some(name) = tidy(name) {
            m.name = name;
        }
        m.kind = kind;
        true
    }
    /// Asked for by the window before this is called.
    pub fn unmark(&mut self, level: &str, i: usize) -> Option<Mark> {
        let marks = self.marks.get_mut(level)?;
        let gone = (i < marks.len()).then(|| marks.remove(i));
        if marks.is_empty() {
            self.marks.remove(level);
        }
        gone
    }
}
/// One line without control letters, as long as a name may be.
fn tidy(name: &str) -> Option<String> {
    let clean: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let short: String = clean.trim().chars().take(NAME).collect();
    let short = short.trim_end();
    (!short.is_empty()).then(|| short.to_owned())
}
fn object<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = (&'a String, &'a Value)> {
    value
        .get(key)
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
}
fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}
impl From<Value> for Notes {
    fn from(v: Value) -> Self {
        Self {
            begun: flag(&v, "begun"),
            hide_finished: flag(&v, "hide_finished"),
            read: object(&v, "read")
                .filter_map(|(k, n)| Some((k.clone(), u16::try_from(n.as_u64()?).ok()?)))
                .collect(),
            said: v
                .get("said")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect(),
            seen: object(&v, "seen")
                .filter_map(|(k, s)| Some((k.clone(), Seen::read(s.as_str()?)?)))
                .collect(),
            marks: object(&v, "marks")
                .map(|(k, list)| (k.clone(), read_marks(list)))
                .filter(|(_, m)| !m.is_empty())
                .collect(),
        }
    }
}
fn read_marks(list: &Value) -> Vec<Mark> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let at: Pos = serde_json::from_value(m.get("at")?.clone()).ok()?;
            // A number that is too long for a place becomes infinite.
            if !at.iter().all(|v| v.is_finite()) {
                return None;
            }
            // A kind this build does not know becomes a plain note.
            let kind: MarkKind = m
                .get("kind")
                .and_then(|k| serde_json::from_value(k.clone()).ok())
                .unwrap_or_default();
            let name = m.get("name").and_then(Value::as_str).unwrap_or_default();
            Some(Mark {
                name: tidy(name).unwrap_or_else(|| kind.name().to_owned()),
                at,
                kind,
            })
        })
        .take(MARKS)
        .collect()
}
impl From<Notes> for Value {
    fn from(n: Notes) -> Self {
        let seen: Map<_, _> = n
            .seen
            .into_iter()
            .map(|(k, s)| (k, json!(s.write())))
            .collect();
        json!({
            "begun": n.begun,
            "hide_finished": n.hide_finished,
            "read": n.read,
            "said": n.said,
            "seen": seen,
            "marks": n.marks,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn full() -> Notes {
        let mut n = Notes::started();
        n.hide_finished = true;
        n.set_read("goal/The golem", 900);
        n.say("ev_3");
        for face in [0, 63, 64, 700] {
            assert!(n.see("one", face));
            assert!(!n.see("one", face));
        }
        n.mark("one", "  A bad\nplace ", [1., 2., 3.], MarkKind::Danger)
            .unwrap();
        n
    }
    #[test]
    fn everything_comes_back_from_the_file() {
        let mut c = Campaign::default();
        c.notes = full();
        let text = serde_json::to_string(&c).unwrap();
        let back: Campaign = serde_json::from_str(&text).unwrap();
        assert_eq!(back.notes, full());
        assert_eq!(back.notes.marks("one")[0].name, "A bad place");
        assert_eq!(back.notes.seen("one").unwrap().count(), 4);
        assert!(!back.notes.seen("one").unwrap().has(1));
    }
    #[test]
    fn an_old_save_has_no_notes_and_keeps_none() {
        let text = serde_json::to_string(&Campaign::default()).unwrap();
        assert!(!text.contains("\"notes\""));
        let c: Campaign = serde_json::from_str(&text).unwrap();
        assert!(c.notes.is_empty() && !c.notes.begun());
        assert!(
            Campaign::starting(false, false, Level::Standard)
                .notes
                .begun()
        );
    }
    #[test]
    fn a_damaged_part_never_loses_the_rest() {
        let n: Notes = serde_json::from_value(json!({
            "begun": true, "read": {"a": "x", "b": 4, "c": 99999}, "said": [1, "yes"],
            "seen": {"bad": "zz", "good": "3"},
            "marks": {"l": [{"name": "x"}, {"at": [0., 0., 0.], "kind": "Later"}, 7,
                {"name": "far", "at": [1e300, 0., 0.]}]}
        }))
        .unwrap();
        assert!(n.is_read("b", 4) && !n.is_read("a", 0) && n.has_said("yes"));
        assert!(n.seen("bad").is_none() && n.seen("good").unwrap().has(1));
        assert_eq!(n.marks("l").len(), 1);
        assert_eq!(n.marks("l")[0].kind, MarkKind::Note);
        for odd in [json!(null), json!([1]), json!({"seen": 3, "marks": []})] {
            assert!(serde_json::from_value::<Notes>(odd).unwrap().is_empty());
        }
    }
    #[test]
    fn a_level_takes_only_so_many_marks() {
        let mut n = Notes::default();
        for i in 0..MARKS {
            assert_eq!(n.mark("a", "", [0.; 3], MarkKind::Way), Ok(i));
        }
        assert!(n.mark("a", "more", [0.; 3], MarkKind::Way).is_err());
        assert!(n.mark("b", "x", [f32::NAN; 3], MarkKind::Way).is_err());
        assert_eq!(n.marks("a")[0].name, "Way");
        assert!(n.change_mark("a", 0, "Home", MarkKind::Note));
        assert!(!n.change_mark("a", MARKS, "Home", MarkKind::Note));
        assert_eq!(n.unmark("a", 0).unwrap().name, "Home");
        assert!(n.unmark("a", MARKS).is_none());
        assert!(n.mark("a", "more", [0.; 3], MarkKind::Way).is_ok());
    }
}
