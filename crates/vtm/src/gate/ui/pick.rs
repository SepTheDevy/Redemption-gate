//! The selection: which things of one grid are marked. It names things, never
//! places, so sorting, filtering and moving do not disturb it.
use super::{
    gesture::Mods,
    spot::{Grid, Key},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picked {
    pub grid: Option<Grid>,
    /// In the order they were marked.
    pub keys: Vec<Key>,
    anchor: Option<Key>,
}
impl Picked {
    pub fn has(&self, grid: Grid, key: Key) -> bool {
        self.grid == Some(grid) && self.keys.contains(&key)
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn only(&mut self, grid: Grid, key: Key) {
        *self = Self {
            grid: Some(grid),
            keys: vec![key],
            anchor: Some(key),
        };
    }
    /// A finished click. `order` is what the grid shows, in that order.
    pub fn click(&mut self, grid: Grid, key: Key, mods: Mods, order: &[Key]) {
        if self.grid != Some(grid) || !(mods.ctrl || mods.shift) {
            return self.only(grid, key);
        }
        if mods.shift {
            let find = |k: Key| order.iter().position(|o| *o == k);
            // Without a visible starting point the range is this one thing.
            let to = find(key);
            let from = self.anchor.and_then(find).or(to);
            if !mods.ctrl {
                self.keys.clear();
            }
            if let (Some(a), Some(b)) = (from, to) {
                for k in &order[a.min(b)..=a.max(b)] {
                    self.add(*k);
                }
                self.anchor = Some(order[a]);
            } else {
                self.add(key);
                self.anchor = Some(key);
            }
            return;
        }
        match self.keys.iter().position(|k| *k == key) {
            Some(i) => {
                self.keys.remove(i);
            }
            None => self.keys.push(key),
        }
        self.anchor = Some(key);
    }
    fn add(&mut self, key: Key) {
        if !self.keys.contains(&key) {
            self.keys.push(key);
        }
    }
    /// A drag or a menu begins on this thing: a marked one takes the whole group
    /// along, any other becomes the selection.
    pub fn grab(&mut self, grid: Grid, key: Key) {
        if !self.has(grid, key) {
            self.only(grid, key);
        }
    }
    /// Ctrl+A: everything the filter shows.
    pub fn all(&mut self, grid: Grid, order: &[Key]) {
        let anchor = self.anchor.filter(|k| self.has(grid, *k));
        *self = Self {
            grid: Some(grid),
            keys: order.to_vec(),
            anchor: anchor.or(order.first().copied()),
        };
    }
    /// A whole row or everything means the loose things: what somebody has on
    /// comes along only where nothing else is marked. The starting point stays.
    pub fn loosen(&mut self, on: impl Fn(Grid, Key) -> bool) {
        let Some(grid) = self.grid else {
            return;
        };
        if self.keys.iter().any(|k| !on(grid, *k)) {
            self.keys.retain(|k| !on(grid, *k));
        }
    }
    /// Things that are no longer shown leave the selection, so that a command
    /// never reaches something the player cannot see.
    pub fn keep(&mut self, order: &[Key]) {
        self.keys.retain(|k| order.contains(k));
        if self.anchor.is_some_and(|k| !order.contains(&k)) {
            self.anchor = self.keys.last().copied();
        }
        if self.keys.is_empty() && self.anchor.is_none() {
            self.grid = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::super::party::Person, *};

    const BAG: Grid = Grid::Bag(Person::Christof);
    fn keys(n: &[u64]) -> Vec<Key> {
        n.iter().copied().map(Key::Exact).collect()
    }
    const CTRL: Mods = Mods {
        ctrl: true,
        shift: false,
        alt: false,
    };
    const SHIFT: Mods = Mods {
        ctrl: false,
        shift: true,
        alt: false,
    };
    const BOTH: Mods = Mods {
        ctrl: true,
        shift: true,
        alt: false,
    };
    fn click(p: &mut Picked, n: u64, mods: Mods, order: &[Key]) {
        p.click(BAG, Key::Exact(n), mods, order);
    }

    #[test]
    fn plain_ctrl_and_shift_clicks() {
        let order = keys(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let mut p = Picked::default();
        click(&mut p, 2, Mods::default(), &order);
        click(&mut p, 5, SHIFT, &order);
        assert_eq!(p.keys, keys(&[2, 3, 4, 5]));
        click(&mut p, 1, SHIFT, &order);
        assert_eq!(p.keys, keys(&[1, 2]), "the anchor stays");
        click(&mut p, 5, CTRL, &order);
        click(&mut p, 7, BOTH, &order);
        assert_eq!(p.keys, keys(&[1, 2, 5, 6, 7]));
        click(&mut p, 6, CTRL, &order);
        assert_eq!(p.keys, keys(&[1, 2, 5, 7]));
        click(&mut p, 3, Mods::default(), &order);
        assert_eq!(p.keys, keys(&[3]));
        p.click(Grid::Storage, Key::Exact(9), BOTH, &keys(&[9]));
        assert_eq!((p.grid, p.keys), (Some(Grid::Storage), keys(&[9])));
    }

    #[test]
    fn a_range_leaves_what_is_worn() {
        let order = keys(&[1, 2, 3, 4]);
        let on = |_: Grid, k: Key| matches!(k, Key::Exact(1 | 2));
        let mut p = Picked::default();
        click(&mut p, 1, Mods::default(), &order);
        click(&mut p, 4, SHIFT, &order);
        p.loosen(on);
        assert_eq!(p.keys, keys(&[3, 4]));
        // The next one starts at the same thing, which is all that is worn.
        click(&mut p, 2, SHIFT, &order);
        p.loosen(on);
        assert_eq!(p.keys, keys(&[1, 2]));
    }

    #[test]
    fn a_range_follows_the_order_shown_after_sorting() {
        let mut p = Picked::default();
        click(&mut p, 2, Mods::default(), &keys(&[1, 2, 3, 4, 5]));
        click(&mut p, 1, SHIFT, &keys(&[5, 2, 4, 1, 3]));
        assert_eq!(p.keys, keys(&[2, 4, 1]));
        // The starting point is filtered away: only the clicked thing.
        click(&mut p, 5, SHIFT, &keys(&[5, 4, 1]));
        assert_eq!(p.keys, keys(&[5]));
    }

    #[test]
    fn grabbing_keeps_a_group_and_what_left_is_forgotten() {
        let order = keys(&[1, 2, 3]);
        let mut p = Picked::default();
        p.all(BAG, &order);
        p.grab(BAG, Key::Exact(2));
        assert_eq!(p.keys.len(), 3);
        p.keep(&keys(&[2, 3]));
        assert_eq!(p.keys, keys(&[2, 3]));
        p.grab(BAG, Key::Exact(9));
        assert_eq!(p.keys, keys(&[9]));
        p.keep(&[]);
        assert_eq!(p, Picked::default());
    }
}
