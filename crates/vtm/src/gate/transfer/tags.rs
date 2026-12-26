//! Marks the player puts on things: favourite, ware, and new until seen.
//! Ordinary goods are marked by kind, rolled copies one by one, so a mark
//! follows its thing to every bag. All of it is one field of the save that
//! older builds ignore and that can never make a save unreadable.
use super::*;
use ballistics::Equipment;
use serde::{Deserializer, Serializer};

/// Names a thing and never its place, so it survives sorting and moving. The
/// marks here and the selection in the windows use it. A `Pick` is the same
/// with a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(in crate::gate) enum Key {
    Kind(Item),
    /// One rolled piece, by its `mark`.
    Exact(u64),
}
impl Key {
    /// So many of it. A rolled piece is always one.
    pub fn pick(self, n: u16) -> Pick {
        match self {
            Self::Kind(i) => Pick::Kind(i, n),
            Self::Exact(m) => Pick::Exact(m),
        }
    }
}
impl From<Pick> for Key {
    fn from(p: Pick) -> Self {
        match p {
            Pick::Kind(i, _) => Self::Kind(i),
            Pick::Exact(m) => Self::Exact(m),
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Mark {
    key: Key,
    #[serde(default)]
    favourite: bool,
    #[serde(default)]
    ware: bool,
    #[serde(default)]
    seen: bool,
    /// Running number of the last time more of it came in.
    #[serde(default)]
    number: u32,
    /// How many there were at the last look.
    #[serde(default)]
    count: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::gate) struct Tags {
    marks: Vec<Mark>,
    /// One order for every bag. It stays until the player changes it.
    pub sort: Sort,
    /// The order by hand, one row for every bag.
    row: Vec<Key>,
}
#[derive(serde::Serialize)]
struct Out<'a> {
    sort: Sort,
    marks: &'a [Mark],
    #[serde(skip_serializing_if = "<[Key]>::is_empty")]
    row: &'a [Key],
}
impl serde::Serialize for Tags {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let (sort, marks, row) = (self.sort, &self.marks[..], &self.row[..]);
        Out { sort, marks, row }.serialize(s)
    }
}
/// A mark this build does not know is dropped. The rest of the save counts.
impl<'de> serde::Deserialize<'de> for Tags {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        let marks = v.get("marks").and_then(|m| m.as_array());
        let own = |m: &serde_json::Value| serde_json::from_value(m.clone()).ok();
        let sort = v.get("sort").cloned();
        let row = v.get("row").and_then(|r| r.as_array());
        let known = |k: &serde_json::Value| serde_json::from_value(k.clone()).ok();
        let row = row.into_iter().flatten().filter_map(known).collect();
        let mut marks: Vec<Mark> = marks.into_iter().flatten().filter_map(own).collect();
        let mut known = Vec::new();
        marks.retain(|m| {
            !known.contains(&m.key) && {
                known.push(m.key);
                true
            }
        });
        Ok(Self {
            marks,
            row,
            sort: sort
                .and_then(|s| serde_json::from_value(s).ok())
                .unwrap_or_default(),
        })
    }
}
impl Tags {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
    fn get(&self, key: Key) -> Option<&Mark> {
        self.marks.iter().find(|m| m.key == key)
    }
    pub fn favourite(&self, key: Key) -> bool {
        self.get(key).is_some_and(|m| m.favourite)
    }
    pub fn ware(&self, key: Key) -> bool {
        self.get(key).is_some_and(|m| m.ware)
    }
    /// Came in since the save was started and nobody has looked at it yet.
    pub fn unseen(&self, key: Key) -> bool {
        self.get(key).is_some_and(|m| !m.seen)
    }
    pub fn number(&self, key: Key) -> u32 {
        self.get(key).map_or(0, |m| m.number)
    }
    /// Where the order by hand has it. What came in since stands behind.
    pub fn place(&self, key: Key) -> usize {
        self.row
            .iter()
            .position(|&k| k == key)
            .unwrap_or(usize::MAX)
    }
    fn entry(&mut self, key: Key) -> &mut Mark {
        let k = self.marks.iter().position(|m| m.key == key);
        let k = k.unwrap_or_else(|| {
            self.marks.push(Mark {
                key,
                favourite: false,
                ware: false,
                seen: true,
                number: 0,
                count: 0,
            });
            self.marks.len() - 1
        });
        &mut self.marks[k]
    }
    /// Nothing is both kept for good and meant for sale.
    pub fn set_favourite(&mut self, key: Key, on: bool) {
        let m = self.entry(key);
        m.favourite = on;
        m.ware &= !on;
    }
    pub fn set_ware(&mut self, key: Key, on: bool) {
        let m = self.entry(key);
        m.ware = on;
        m.favourite &= !on;
    }
    pub fn see(&mut self, key: Key) {
        if let Some(m) = self.marks.iter_mut().find(|m| m.key == key) {
            m.seen = true;
        }
    }
    /// Compare with what is owned now. Growth gets the next running number.
    /// What a save already held when marks came in counts as seen.
    fn look(&mut self, owned: &[(Key, u32)], away: &[Key]) {
        let first = self.marks.iter().all(|m| m.number == 0);
        let mut next = self.marks.iter().map(|m| m.number).max().unwrap_or(0);
        for &(key, n) in owned {
            let known = self.get(key).is_some_and(|m| m.number > 0);
            let m = self.entry(key);
            if n > m.count {
                next = next.saturating_add(1);
                m.number = next;
                m.seen = known && m.seen || first;
            }
            m.count = n;
        }
        self.marks.retain_mut(|m| {
            if owned.iter().any(|o| o.0 == m.key) {
                return true;
            }
            m.count = 0;
            // A kind is only new once. A rolled copy that is gone never comes
            // back, unless it waits somewhere for a later chapter.
            matches!(m.key, Key::Kind(_)) || m.favourite || m.ware || away.contains(&m.key)
        });
    }
}

impl Campaign {
    /// Everything in every bag, in storage and on the ground, by mark.
    fn owned(&self) -> Vec<(Key, u32)> {
        let mut count = vec![0_u32; Item::ALL.len()];
        let mut out = Vec::new();
        let mut add = |n: u32, i: Item| count[i as usize] += n;
        let people: Vec<_> = self
            .people()
            .iter()
            .filter_map(|&p| self.bag_of(p))
            .collect();
        for b in &people {
            Item::ALL.iter().for_each(|&i| add(b.count(i).into(), i));
            Gun::ALL
                .into_iter()
                .for_each(|g| add(b.load(g).total().into(), g.ammo()));
        }
        Item::ALL
            .iter()
            .for_each(|&i| add(self.stash[i as usize].into(), i));
        for &(i, n) in self.ground.iter().flat_map(|p| &p.stacks) {
            add(n.into(), i);
        }
        for p in self.live_pieces() {
            let n = &mut count[p.item as usize];
            *n = n.saturating_sub(1);
            out.push((Key::Exact(p.mark), 1));
        }
        let kinds = Item::ALL.iter().map(|&i| (Key::Kind(i), count[i as usize]));
        out.extend(kinds.filter(|k| k.1 > 0));
        out
    }
    /// Lays things of one bag where another lies: one changes places with it,
    /// several move in before it. On free ground they go to the end. Every
    /// other thing stays where it was seen last.
    pub(in crate::gate) fn lay_out(&mut self, h: Holder, moved: &[Key], onto: Option<Key>) {
        let holders = self.people().into_iter().map(Holder::Person);
        let holders = std::iter::once(h).chain(holders).chain([Holder::Storage]);
        let mut known = std::collections::HashSet::new();
        let mut cells: Vec<Cell> = holders.flat_map(|h| self.cells(h)).collect();
        // The bag at hand counts first, so that nothing in it jumps.
        cells.retain(|c| known.insert(c.key()));
        view::sort(&mut cells, self.tags.sort);
        let mut row: Vec<Key> = cells.iter().map(Cell::key).collect();
        if self.tags.sort == Sort::Own {
            row.sort_by_cached_key(|&k| self.tags.place(k));
        }
        let at = |row: &[Key], key| row.iter().position(|&k| k == key);
        match (moved, onto.and_then(|k| at(&row, k))) {
            (&[one], Some(to)) => {
                if let Some(from) = at(&row, one) {
                    row.swap(from, to);
                }
            }
            (_, to) => {
                let end = match to {
                    Some(to) => row[to..].iter().find(|k| !moved.contains(k)).copied(),
                    None => None,
                };
                let shown: Vec<Key> = { row.iter().copied() }
                    .filter(|k| moved.contains(k))
                    .collect();
                row.retain(|k| !moved.contains(k));
                let to = end.and_then(|k| at(&row, k)).unwrap_or(row.len());
                row.splice(to..to, shown);
            }
        }
        (self.tags.row, self.tags.sort) = (row, Sort::Own);
    }
    /// Called before every save: number what came in since the last one.
    pub(in crate::gate) fn number_goods(&mut self) {
        let owned = self.owned();
        let away = self.away_pieces().map(|p| Key::Exact(p.mark));
        let away: Vec<Key> = away.collect();
        self.tags.look(&owned, &away);
    }
}

impl Gate {
    fn keep_mark(&mut self) {
        self.save(false);
    }
    pub(in crate::gate) fn mark_favourite(&mut self, key: Key, on: bool) {
        self.campaign.tags.set_favourite(key, on);
        self.keep_mark();
    }
    pub(in crate::gate) fn mark_ware(&mut self, key: Key, on: bool) {
        self.campaign.tags.set_ware(key, on);
        self.keep_mark();
    }
    /// The same mark on several things, one save.
    pub(in crate::gate) fn mark_all(
        &mut self,
        keys: &[Key],
        set: fn(&mut Tags, Key, bool),
        on: bool,
    ) {
        for &key in keys {
            set(&mut self.campaign.tags, key, on);
        }
        self.keep_mark();
    }
    /// Looking at a thing is not worth a save of its own.
    pub(in crate::gate) fn mark_seen(&mut self, key: Key) {
        self.campaign.tags.see(key);
    }
    pub(in crate::gate) fn set_sort(&mut self, sort: Sort) {
        self.campaign.tags.sort = sort;
        self.keep_mark();
    }
}
