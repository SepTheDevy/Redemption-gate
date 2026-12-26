//! A hundred thousand gestures without sense. No thing may be lost or doubled.
use super::table::held;
use super::*;
use crate::gate::ui::carry::Verdict;
use crate::gate::ui::gesture::{Motion, Side};
use inventory::{District, Piece};
use prague::Visit;

const KEYS: [&str; 26] = [
    "Enter",
    "Enter",
    "T",
    "Z",
    "V",
    "H",
    "Delete",
    "Ctrl+Z",
    "Ctrl+A",
    "Ctrl+F",
    "Space",
    "Left",
    "Right",
    "Up",
    "Down",
    "Shift+Right",
    "Shift+Down",
    "Ctrl+Down",
    "Home",
    "End",
    "PageDown",
    "Esc",
    "Esc",
    "Menu",
    "5",
    "I",
];
const WINDOWS: [Win; 6] = [
    Win::Character,
    Win::Party,
    Win::Loot,
    Win::Storage,
    Win::Trade,
    Win::Examine,
];

struct Luck(u64);
impl Luck {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn one<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())]
    }
    /// Mostly on a thing, sometimes on any spot, sometimes anywhere.
    fn place(&mut self, t: &Table) -> spot::Point {
        let all = &t.ui.spots;
        let anywhere = [self.below(2000) as f32 - 40., self.below(1160) as f32 - 40.];
        if self.below(12) == 0 || all.is_empty() {
            return anywhere;
        }
        let things = |s: &&spot::Spot| matches!(s.id, Id::Cell(_, n) if n < VOID);
        let cells: Vec<spot::Rect> = all.iter().filter(things).map(|s| s.rect).collect();
        let [x, y, w, h] = match self.below(2) {
            0 if !cells.is_empty() => self.one(&cells),
            _ => all[self.below(all.len())].rect,
        };
        let mut part = || self.below(100) as f32 / 100.;
        [x + w * part(), y + h * part()]
    }
}

/// Everything that exists: in bags, chests, on the floor, and set in pieces.
fn wealth(g: &Gate) -> (Vec<u32>, Vec<u64>) {
    let c = &g.campaign;
    let (mut n, marks) = totals(c);
    // The piles on the floor are places to look into as well: count them once.
    let chest = |s: &&Site| !s.used && s.kind == SiteKind::Loot;
    for s in g.sites.iter().filter(chest) {
        for &(i, many) in &s.loot {
            n[i as usize] += u32::from(many);
        }
    }
    let mut set = |p: &Piece| {
        for gem in p.stones.iter().flatten() {
            n[*gem as usize] += 1;
        }
    };
    c.stored.0.iter().for_each(&mut set);
    for p in c.people() {
        let b = c.bag_of(p).expect("a bag");
        b.pieces.0.iter().for_each(&mut set);
    }
    for pile in &c.ground {
        pile.pieces.0.iter().for_each(&mut set);
    }
    (n, marks)
}
/// Who has how many of a kind, for the words of a failure.
fn lies(c: &Campaign, i: Item) -> String {
    let bags = c.people().into_iter().map(|p| (p, c.bag_of(p)));
    let bags: Vec<_> = bags.map(|(p, b)| (p, b.map(|b| b.count(i)))).collect();
    let floor = |s: &(Item, u16)| s.0 == i;
    let floor = c
        .ground
        .iter()
        .flat_map(|p| p.stacks.iter().filter(|s| floor(s)));
    let floor: Vec<u16> = floor.map(|s| s.1).collect();
    format!("{bags:?} {floor:?} stored {}", c.stash[i as usize])
}
fn once(marks: &[u64]) -> bool {
    marks.windows(2).all(|w| w[0] != w[1])
}

struct Storm {
    t: Table,
    luck: Luck,
    shop: bool,
    used: u32,
    moved: u32,
}
impl Storm {
    fn new(seed: u64, shop: bool) -> Self {
        let (mut g, h) = cellar();
        let c = &mut g.campaign;
        for k in 0..12_u64 {
            let i = [Sword, Mail, Boots, Halberd][k as usize % 4];
            let own = match k % 3 {
                0 => Piece::example(i, 8000 + k, Rain),
                _ => Piece::roll(i, District::Mines, 8000 + k),
            };
            if k % 2 == 0 {
                c.bag.pieces.0.push(own);
                c.bag.add(i, 1);
            } else {
                c.stored.0.push(own);
                c.stash[i as usize] += 1;
            }
        }
        for (i, n) in [(Rain, 2), (Thorn, 1), (Torch, 3), (Remedy, 2)] {
            c.bag.add(i, n);
        }
        c.bag.add(Item::SCROLLS[0], 2);
        assert!(c.valid());
        if shop {
            g.story.shop = Some(Visit::Smith);
        }
        let mut t = Table::new((g, h));
        let mut luck = Luck(seed);
        t.show(luck.one(&WINDOWS[..5]));
        t.show(Win::Character);
        Self {
            t,
            luck,
            shop,
            used: 0,
            moved: 0,
        }
    }
    fn gesture(&mut self) {
        let (t, luck) = (&mut self.t, &mut self.luck);
        t.now += [5, 20, 60, 120, 400][luck.below(5)];
        match luck.below(100) {
            0..34 => {
                let at = luck.place(t);
                t.raw(Motion::Move, at);
            }
            34..58 => t.raw(Motion::Down(Side::Left), t.at()),
            58..82 => t.raw(Motion::Up(Side::Left), t.at()),
            82..85 => {
                t.raw(Motion::Down(Side::Right), t.at());
                t.now += 30;
                t.raw(Motion::Up(Side::Right), t.at());
            }
            85..88 => t.raw(Motion::Wheel(luck.one(&[-3., -1., 1., 3.])), t.at()),
            88..90 => t.mods = held(luck.one(&["", "", "", "Ctrl", "Shift", "Ctrl+Shift", "Alt"])),
            90..98 => t.press(luck.one(&KEYS)),
            _ => {
                let win = luck.one(&WINDOWS[..5]);
                if t.ui.windows.open(win) && luck.below(3) == 0 {
                    t.ui.windows.close(win, t.now);
                } else {
                    t.ui.windows.show(win, 0, t.now);
                }
                t.ui.windows.viewed = Some(luck.one(&[Christof, Wilhem, Serena]));
            }
        }
        // Several events may come between two pictures.
        if luck.below(3) > 0 {
            t.picture();
        }
    }
    fn step(&mut self) {
        let before = wealth(&self.t.g);
        let (saves, coins) = (self.t.saves(), self.t.g.campaign.bag.wealth());
        let said = self.t.said.len();
        let on = self.t.g.campaign.clone();
        self.gesture();
        let g = &self.t.g;
        let after = wealth(g);
        let tell = || {
            format!(
                "{:?} {} {:?}",
                &self.t.said[said..],
                g.note,
                self.t.ui.picked
            )
        };
        assert!(g.campaign.valid(), "{}", tell());
        assert!(once(&after.1), "{}", tell());
        assert!(self.t.saves() <= saves + 2, "{}", tell());
        if before == after {
            return;
        }
        assert!(self.t.saves() > saves, "unsaved: {}", tell());
        self.moved += 1;
        if self.shop {
            let now = g.campaign.bag.wealth();
            let coin = |i: Item| matches!(i, Silver | Gold);
            let all = |n: &[u32]| {
                let kinds = Item::ALL.iter().filter(|i| !coin(**i));
                kinds.map(|&i| u64::from(n[i as usize])).sum::<u64>()
            };
            let (had, has) = (all(&before.0), all(&after.0));
            // Things come for coins and go for coins.
            assert!(has <= had || now < coins, "{}", tell());
            return;
        }
        // Without a shop nothing appears, and only what is used up goes.
        let mut gone = 0;
        for &i in Item::ALL {
            let (had, has) = (before.0[i as usize], after.0[i as usize]);
            assert!(
                has <= had,
                "{} {had} {has}: {} {} {}",
                i.name(),
                lies(&on, i),
                lies(&g.campaign, i),
                tell()
            );
            if has < had {
                assert!(bar::USABLE.contains(&i) || i.is_scroll(), "{}", tell());
                gone += had - has;
            }
        }
        assert!(gone <= 1, "{}", tell());
        self.used += gone;
        for m in &before.1 {
            assert!(after.1.contains(m), "piece {m}: {}", tell());
        }
    }
}

fn storm(seeds: std::ops::Range<u64>, each: usize, shop: bool) {
    let (mut moved, mut used, mut saves) = (0, 0, 0);
    for seed in seeds {
        let mut s = Storm::new(seed * 7919 + 1, shop);
        for _ in 0..each {
            s.step();
        }
        // It still works and still saves and loads.
        s.t.g.campaign.number_goods();
        assert!(s.t.g.campaign.valid());
        (moved, used, saves) = (moved + s.moved, used + s.used, saves + s.t.saves());
    }
    println!("{moved} changes, {used} used up, {saves} saves");
    assert!(saves > 20 && used + moved > 0);
}

#[test]
fn a_storm_of_gestures_loses_nothing() {
    storm(0..20, 2500, false);
}
#[test]
fn a_storm_in_a_shop_gives_nothing_away() {
    storm(20..40, 2500, true);
}

/// The word at the pointer is what happens when the thing is let go.
#[test]
fn a_promise_is_kept() {
    let mut luck = Luck(77);
    let mut asked = 0;
    let mut words = std::collections::BTreeMap::<String, u32>::new();
    for shop in [false, true] {
        let mut s = Storm::new(5, shop);
        let other = if shop { Win::Trade } else { Win::Loot };
        for _ in 0..400 {
            let t = &mut s.t;
            t.release();
            t.ui.ask = None;
            t.ui.menu = None;
            for win in [Win::Party, Win::Storage, other] {
                if !t.ui.windows.open(win) {
                    t.show(win);
                }
            }
            t.ui.windows
                .raise(luck.one(&[Win::Party, Win::Storage, other]));
            t.picture();
            let ids: Vec<Id> = t.ui.spots.iter().map(|s| s.id).collect();
            let things = |i: &&Id| match **i {
                Id::Cell(grid, n) => usize::from(n) < t.g.items_order(grid).len(),
                _ => false,
            };
            let from: Vec<Id> = ids.iter().filter(things).copied().collect();
            let (a, b) = (luck.one(&from), luck.one(&ids));
            let Some((a, b)) = t.reach(a).zip(t.reach(b)) else {
                *words.entry("covered".into()).or_default() += 1;
                continue;
            };
            t.wait(400);
            t.pull(a, b);
            let Some(word) = t.ui.carry.as_ref().and_then(|c| c.over.clone()) else {
                *words.entry(format!("{:?}", t.ui.hit(a).id)).or_default() += 1;
                t.key("Esc");
                continue;
            };
            *words.entry(format!("{:?}", word.1)).or_default() += 1;
            let (n, before) = (t.said.len(), wealth(&t.g));
            let on = t.g.campaign.clone();
            t.release();
            let text = format!("{word:?} {:?} {}", &t.said[n..], t.g.note);
            match word.1 {
                Verdict::Yes(w) if w.is_empty() => {
                    assert!(wealth(&t.g) == before, "{text}");
                }
                Verdict::Yes(_) if t.ui.ask.is_none() => {
                    assert_eq!(t.said.last(), Some(&Ok(())), "{text}");
                    assert!(t.g.campaign != on, "{text}");
                    asked += 1;
                }
                Verdict::Yes(_) => t.key("Esc"),
                Verdict::No(_) => assert!(t.g.campaign == on, "{text}"),
            }
        }
    }
    assert!(asked > 60, "{asked} {words:#?}");
}
