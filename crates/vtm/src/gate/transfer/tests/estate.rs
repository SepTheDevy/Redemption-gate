//! Everything at once, by chance. People, storage, the floor, chests and a
//! shop hand things round in fixed random order. Nothing may get lost or
//! doubled on the way, and an older window must come to the same end.
use super::*;
use inventory::Stall;
use prague::Visit;
use serde_json::Value;

const CREW: usize = 20;
const SEQUENCES: usize = 20_000;
const LONGEST: usize = 3;
const PEOPLE: [Person; 3] = [Person::Christof, Person::Wilhem, Person::Serena];

struct Luck(u64);
impl Luck {
    fn of(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        (mix(self.0) >> 8) as usize % n.max(1)
    }
    fn one<T: Copy>(&mut self, list: &[T]) -> Option<T> {
        let k = self.of(list.len());
        list.get(k).copied()
    }
    /// A part of it, sometimes more than there is.
    fn part(&mut self, p: Pick) -> Pick {
        match p {
            Pick::Kind(i, n) if self.of(3) > 0 => Pick::Kind(i, self.of(usize::from(n) + 2) as u16),
            p => p,
        }
    }
}

/// What there is in all places together, the goods in the shop included.
/// Money is one sum, because paying breaks gold.
#[derive(Clone, Debug, PartialEq)]
struct Estate {
    kinds: Vec<u32>,
    marks: Vec<u64>,
    silver: i64,
}
fn estate(g: &Gate) -> Estate {
    let (mut kinds, mut marks) = totals(&g.campaign);
    let mut silver = 0;
    for gem in g.campaign.live_pieces().flat_map(|p| p.stones).flatten() {
        kinds[gem as usize] += 1;
    }
    for s in &g.shelf.sold {
        kinds[s.item as usize] += u32::from(s.n);
        marks.extend(s.piece.map(|p| p.mark));
        silver -= i64::from(s.coins);
    }
    let chests = g.sites.iter().filter(|s| s.kind == SiteKind::Loot);
    for &(i, n) in chests.flat_map(|s| &s.loot) {
        kinds[i as usize] += u32::from(n);
    }
    for (i, worth) in [(Item::Silver, 1), (Item::Gold, 20)] {
        silver += worth * i64::from(std::mem::take(&mut kinds[i as usize]));
    }
    marks.sort_unstable();
    Estate {
        kinds,
        marks,
        silver,
    }
}

/// The parts of two saves that are not alike, for the message of a failure.
fn differ(a: &Value, b: &Value, way: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) if x.keys().eq(y.keys()) => {
            for (k, v) in x {
                differ(v, &y[k], &format!("{way}/{k}"), out);
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (k, v) in x.iter().enumerate() {
                differ(v, &y[k], &format!("{way}/{k}"), out);
            }
        }
        _ if a != b => out.push(format!("{way}: {a} / {b}")),
        _ => (),
    }
}
/// In which order rolled copies lie in a heap means nothing.
fn tidy(mut c: Campaign) -> Campaign {
    let sort = |s: &mut inventory::Stock| s.0.sort_by_key(|p| p.mark);
    sort(&mut c.bag.pieces);
    sort(&mut c.stored);
    c.party
        .others
        .iter_mut()
        .for_each(|m| sort(&mut m.bag.pieces));
    c.ground.iter_mut().for_each(|g| sort(&mut g.pieces));
    c
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Stash(#[serde(with = "inventory::counts")] [u16; Item::ALL.len()]);
/// The save gives the same campaign back. `known` is what was read last. Only
/// the parts that changed since then are written and read, and with them it
/// must be the whole campaign again.
fn reads_back(now: &Campaign, known: &mut Campaign) {
    fn again<T>(now: &T, known: &mut T)
    where
        T: PartialEq + serde::Serialize + serde::de::DeserializeOwned,
    {
        if now != known {
            *known = serde_json::from_slice(&serde_json::to_vec(now).unwrap()).unwrap();
        }
    }
    let others = now.party.others.iter().zip(&mut known.party.others);
    others.for_each(|(m, old)| again(&m.bag, &mut old.bag));
    again(&now.bag, &mut known.bag);
    again(&now.stored, &mut known.stored);
    again(&now.ground, &mut known.ground);
    again(&now.tags, &mut known.tags);
    again(&now.armoury, &mut known.armoury);
    again(&now.floors, &mut known.floors);
    let city = &mut known.journey.story.city;
    again(&now.journey.story.city, city);
    if now.stash != known.stash {
        let file = serde_json::to_vec(&Stash(now.stash)).unwrap();
        known.stash = serde_json::from_slice::<Stash>(&file).unwrap().0;
    }
    if known != now {
        *known = whole(now);
    }
}
/// The same with the whole file, by the way a saved game is loaded.
fn whole(c: &Campaign) -> Campaign {
    let read = Campaign::decode(&serde_json::to_vec(c).unwrap()).unwrap();
    assert!(read == *c, "the save reads back differently");
    read
}

/// Goods of every other kind in all places, rolled ones among them.
fn stocked(mut c: Campaign, luck: &mut Luck) -> Campaign {
    let mut mark = 5_000;
    for &i in Item::ALL {
        if luck.of(2) == 0 {
            continue;
        }
        let n = 1 + luck.of(4) as u16;
        match luck.of(5) {
            0 => c.bag.add(i, n),
            1 => {
                let p = PEOPLE[1 + luck.of(2)];
                c.bag_of_mut(p).unwrap().add(i, n);
            }
            _ => c.stash[i as usize] += n,
        }
        let rolled = luck.of(5).saturating_sub(2);
        let own = Item::ALL.iter().copied().filter(|_| rolled > 0);
        let own: Vec<Item> = own
            .filter(|s| s.cut().is_some_and(|cut| cut.fits(i)))
            .collect();
        for _ in 0..rolled {
            let Some(stone) = luck.one(&own) else { break };
            mark += 1;
            let p = Piece::example(i, mark, stone);
            if luck.of(2) == 0 {
                c.bag.add(i, 1);
                c.bag.pieces.0.push(p);
            } else {
                c.stash[i as usize] += 1;
                c.stored.0.push(p);
            }
        }
    }
    c.bag.add(Item::Gold, 9);
    c.bag.reload(Gun::Pistol);
    c.number_goods();
    assert!(c.valid());
    c
}

/// One crew: a company in its haven, with chests, a shop and its own luck.
struct Day {
    g: Gate,
    h: Handle,
    luck: Luck,
    start: Campaign,
    base: Estate,
    /// The bags before the last step that can be taken back.
    back: Option<Kept>,
    known: Campaign,
    done: [u32; 11],
}
impl Day {
    fn new(seed: u64) -> Self {
        let (g, h) = loot::cellar();
        let luck = Luck(seed);
        let mut start = g.campaign.clone();
        // The one accessory of each shop was bought long ago.
        for v in [Visit::Smith, Visit::Unorna] {
            let i = g.unique(v).expect("a haven with shops");
            start.bag.add(i, 1);
        }
        start.journey.story.city.trade(Stall::Smith);
        start.journey.story.city.trade(Stall::Unorna);
        let (base, back, done) = (estate(&g), None, [0; 11]);
        let known = start.clone();
        Self {
            g,
            h,
            luck,
            start,
            base,
            back,
            known,
            done,
        }
    }
    fn morning(&mut self) {
        let g = &mut self.g;
        g.campaign = stocked(self.start.clone(), &mut self.luck);
        g.shelf = Shelf::default();
        g.sites = loot::chests();
        g.shelf.open(0);
        g.shelf.open(2);
        g.story.shop = self.luck.one(&[Visit::Smith, Visit::Unorna]);
        g.rules.stepping = self.luck.of(8) == 0;
        g.refresh(&self.h);
        self.base = estate(g);
        self.back = None;
        self.known.clone_from(&g.campaign);
    }
    fn holder(&mut self) -> Holder {
        let feet = Holder::Ground(self.g.units[HERO].at);
        let all = [CHRISTOF, WILHEM, ALL[2], Holder::Storage, feet, THERE];
        self.luck.one(&all).unwrap_or(CHRISTOF)
    }
    fn list(&mut self, from: Holder, most: usize) -> Vec<Pick> {
        let have = goods(&self.g.campaign, from);
        let n = 1 + self.luck.of(most);
        let picks = (0..n).filter_map(|_| self.luck.one(&have));
        let picks: Vec<Pick> = picks.collect();
        picks.into_iter().map(|p| self.luck.part(p)).collect()
    }

    fn step(&mut self) {
        let before = self.g.campaign.clone();
        self.g.units[HERO].acted = false;
        let k = self.luck.of(18);
        let (way, went) = match k {
            0..=3 => (0, self.carry()),
            4..=6 => (1, self.dress()),
            7 => (2, self.undress()),
            8 => (3, self.sell()),
            9 | 10 => (4, self.buy_back()),
            11 | 12 => (5, self.undo()),
            13 => (6, self.loot()),
            14 => (7, self.tag()),
            15 => (8, self.counter()),
            _ => (9, self.twice()),
        };
        self.done[way] += u32::from(went);
        self.done[10] += 1;
        let c = &self.g.campaign;
        assert!(went || *c == before, "step {k} failed and left a trace");
        assert!(c.valid(), "step {k}: {}", self.g.note);
        assert_eq!(estate(&self.g), self.base, "step {k}: {}", self.g.note);
        reads_back(c, &mut self.known);
        if matches!(way, 0..=2 | 6) && went {
            let last = self.g.shelf.last.is_some();
            self.back = last.then(|| Kept::of(&before));
        }
    }
    fn carry(&mut self) -> bool {
        let (from, to) = (self.holder(), self.holder());
        let list = self.list(from, 4);
        let sure = self.luck.of(3) > 0;
        let m = self.g.transfer_batch(&self.h, &list, from, to, sure);
        m.is_ok_and(|m| !m.done.is_empty())
    }
    fn dress(&mut self) -> bool {
        let p = PEOPLE[self.luck.of(3)];
        let owner = match self.luck.of(2) {
            0 => Holder::Person(p),
            _ => self.holder(),
        };
        let have = goods(&self.g.campaign, owner);
        let c = &self.g.campaign;
        let gear: Vec<(Pick, Slot)> = have
            .iter()
            .filter_map(|&p| Some((p, c.item_of(owner, p)?.slot()?)))
            .collect();
        let Some((pick, mut s)) = self.luck.one(&gear) else {
            return false;
        };
        if c.item_of(owner, pick) == Some(Item::Dagger) && self.luck.of(2) == 0 {
            s = Slot::Off;
        }
        let old = Kept::of(c);
        self.g.wear(&self.h, owner, pick, p, s).is_ok() && old != Kept::of(&self.g.campaign)
    }
    fn undress(&mut self) -> bool {
        let p = PEOPLE[self.luck.of(3)];
        let s = Slot::ALL[self.luck.of(Slot::ALL.len())];
        self.g.take_off(&self.h, p, s).is_ok()
    }
    fn sell(&mut self) -> bool {
        self.back = None;
        if self.luck.of(6) == 0 {
            return self.g.sell_wares(&self.h).is_ok_and(|s| !s.sold.is_empty());
        }
        let p = PEOPLE[self.luck.of(3)];
        let mut list = self.list(Holder::Person(p), 3);
        if let Some(i) = self.g.story.shop.and_then(|v| self.g.unique(v)) {
            list.push(Pick::Kind(i, 1));
        }
        let list: Vec<_> = list.into_iter().map(|x| (p, x)).collect();
        self.g
            .sell(&self.h, &list)
            .is_ok_and(|s| !s.sold.is_empty())
    }
    fn buy_back(&mut self) -> bool {
        let k = self.luck.of(self.g.sold_here().len());
        let went = self.g.buy_back(&self.h, k).is_ok();
        if went {
            self.back = None;
        }
        went
    }
    fn undo(&mut self) -> bool {
        let went = self.g.undo(&self.h).is_ok();
        if let Some(old) = self.back.take() {
            assert!(went, "{}", self.g.note);
            assert!(old == Kept::of(&self.g.campaign), "not the same as before");
        }
        went
    }
    /// What comes out of a chest may be rolled then, so new marks are fine.
    fn loot(&mut self) -> bool {
        let p = PEOPLE[self.luck.of(3)];
        let took = if self.luck.of(3) == 0 {
            self.g.take_all(&self.h, p)
        } else {
            let places = self.g.loot_places();
            let all = places.iter().filter(|p| !p.closed);
            let all = all.flat_map(|p| p.goods.iter().map(|c| (p.from, c.pick)));
            let all: Vec<_> = all.collect();
            let one: Vec<_> = self.luck.one(&all).into_iter().collect();
            self.g.take(&self.h, &one, p)
        };
        let now = estate(&self.g).marks;
        assert!(self.base.marks.iter().all(|m| now.contains(m)));
        self.base.marks = now;
        took.is_ok_and(|m| !m.done.is_empty())
    }
    fn tag(&mut self) -> bool {
        let list = self.list(CHRISTOF, 1);
        let Some(&p) = list.first() else { return false };
        let on = self.luck.of(3) > 0;
        if self.luck.of(3) == 0 {
            self.g.mark_favourite(p.into(), on);
        } else {
            self.g.mark_ware(p.into(), on);
        }
        true
    }
    /// Buy over the counter, or leave the shop with what was sold there.
    fn counter(&mut self) -> bool {
        let Some(v) = self.g.story.shop else {
            self.g.story.shop = self.luck.one(&[Visit::Smith, Visit::Unorna]);
            return true;
        };
        let mut want = self.base.clone();
        if self.luck.of(4) == 0 {
            for s in std::mem::take(&mut self.g.shelf.sold) {
                want.kinds[s.item as usize] -= u32::from(s.n);
                want.marks.retain(|&m| s.piece.is_none_or(|p| p.mark != m));
                want.silver += i64::from(s.coins);
            }
            self.g.trade(&self.h, v, Action::Close);
            assert!(self.g.story.shop.is_none() && estate(&self.g) == want);
            self.base = want;
            return true;
        }
        let rows = self.g.rows(v);
        let k = self.luck.of(rows.len());
        let (item, n, price) = rows[k];
        let had = self.g.campaign.count_in(CHRISTOF, item);
        self.g.trade(&self.h, v, Action::Trade(k, false));
        if self.g.campaign.count_in(CHRISTOF, item) == had {
            return false;
        }
        // Bought gear can be rolled in the hands of the smith.
        want.kinds[item as usize] += u32::from(n);
        want.silver -= i64::from(price);
        let now = estate(&self.g).marks;
        assert!(want.marks.iter().all(|m| now.contains(m)));
        want.marks = now;
        self.base = want;
        self.back = None;
        true
    }

    /// The same step through an older window and through the new way.
    fn twice(&mut self) -> bool {
        let lead = Person::Christof;
        let p = PEOPLE[1 + self.luck.of(2)];
        let here = Holder::Ground(self.g.units[HERO].at);
        let way = self.luck.of(9);
        let from = match way {
            2 | 4 => Holder::Storage,
            7 => here,
            _ => CHRISTOF,
        };
        let have = goods(&self.g.campaign, from);
        let Some(pick) = self.luck.one(&have) else {
            return false;
        };
        let c = &self.g.campaign;
        let b = &c.bag;
        let Some(i) = c.item_of(from, pick) else {
            return false;
        };
        let all = c.count_in(from, i);
        let n = match self.luck.part(Pick::Kind(i, all)) {
            Pick::Kind(_, n) => n.clamp(1, all),
            Pick::Exact(_) => 1,
        };
        // Ordinary copies first, even a worn one, is new. Compare the rest.
        let (every, idle) = holder::ordinary(b, i);
        let alike = |n: u16| n <= b.spare(i) && (n <= idle || every == idle);
        let own = c.pieces_in(from).iter().any(|p| p.item == i);
        // The old way out of storage counts light things as heavy ones.
        let fits = |p, n| {
            let heavy = |b: &Bag| b.weight_tenths() + u32::from(i.weight()) * u32::from(n);
            let (b, most) = (c.bag_of(p).unwrap(), c.capacity_of(p).unwrap());
            heavy(b) < 2 * most
        };
        let light = b.weight_tenths() + u32::from(i.weight()) * u32::from(n) <= c.capacity();
        let list = [Pick::Kind(i, n)];
        let new = |g: &mut Gate, h: &Handle, list: &[Pick], from, to| {
            let m = g.transfer_batch(h, list, from, to, true);
            assert!(m.is_ok(), "{list:?}: {}", g.note);
        };
        match (way, pick) {
            (0, Pick::Kind(..)) if alike(1) && fits(p, 1) => self.both(
                "give",
                |g, h| g.transfer(h, p, i),
                |g, h| new(g, h, &[Pick::Kind(i, 1)], CHRISTOF, Holder::Person(p)),
            ),
            (1, Pick::Kind(..)) if alike(n) => self.both(
                "store",
                |g, h| g.storage(h, i, n, true),
                |g, h| new(g, h, &list, CHRISTOF, Holder::Storage),
            ),
            (2, Pick::Kind(..)) if (n == all || !own) && fits(lead, n) => self.both(
                "fetch",
                |g, h| g.storage(h, i, n, false),
                |g, h| new(g, h, &list, Holder::Storage, CHRISTOF),
            ),
            (3, Pick::Exact(m)) if !b.by_mark(m).unwrap().in_use(b) => self.both(
                "store a piece",
                |g, _| _ = g.campaign.bank_piece(m, false).unwrap(),
                |g, h| new(g, h, &[pick], CHRISTOF, Holder::Storage),
            ),
            (4, Pick::Exact(m)) if fits(lead, 1) => self.both(
                "fetch a piece",
                |g, _| _ = g.campaign.bank_piece(m, true).unwrap(),
                |g, h| new(g, h, &[pick], Holder::Storage, CHRISTOF),
            ),
            (5, Pick::Exact(m)) if !b.by_mark(m).unwrap().in_use(b) && fits(p, 1) => self.both(
                "hand over a piece",
                |g, _| g.campaign.hand_piece(m, p).unwrap(),
                |g, h| new(g, h, &[pick], CHRISTOF, Holder::Person(p)),
            ),
            (6, Pick::Kind(..)) if alike(n) || n == all => self.both(
                "drop",
                |g, h| {
                    g.panel = Panel::Inventory;
                    g.drop_stack(h, i, n);
                },
                |g, h| new(g, h, &list, CHRISTOF, here),
            ),
            (7, Pick::Kind(..)) if n == all && light => self.both(
                "pick up",
                |g, h| {
                    let Holder::Ground(at) = here else { return };
                    let pile = |s: &Site| s.kind == SiteKind::Dropped && !s.used && s.at == at;
                    let k = g.sites.iter().position(pile).unwrap();
                    g.take_dropped(h, k, Some(i));
                },
                |g, h| drop(g.take(h, &[(here, list[0])], lead).unwrap()),
            ),
            (_, Pick::Kind(..)) if self.luck.of(2) == 0 => self.counter_twice(),
            _ => self.wear_twice(i),
        }
    }
    fn wear_twice(&mut self, i: Item) -> bool {
        let b = &self.g.campaign.bag;
        let Some(s) = i.slot().filter(|_| b.count(i) > 0) else {
            return false;
        };
        let (worn, shown) = (b.worn(i), b.displayed(i));
        let pick = shown.map_or(Pick::Kind(i, 1), |p| Pick::Exact(p.mark));
        self.both(
            "wear",
            |g, _| _ = g.campaign.bag.equip(i),
            |g, h| {
                let lead = Person::Christof;
                if worn {
                    g.take_off(h, lead, s).unwrap();
                } else {
                    g.wear(h, CHRISTOF, pick, lead, s).unwrap();
                }
            },
        )
    }
    fn counter_twice(&mut self) -> bool {
        let g = &self.g;
        let Some(v) = g.story.shop else { return false };
        let rows = g.rows(v);
        let k = self.luck.of(rows.len());
        let (i, n, _) = rows[k];
        let b = &g.campaign.bag;
        let taken = g.unique(v) != Some(i) || !g.in_stock(v, i);
        if !taken || holder::ordinary(b, i).1 < n || g.campaign.tags.favourite(Key::Kind(i)) {
            return false;
        }
        self.both(
            "sell",
            |g, h| g.trade(h, v, Action::Trade(k, true)),
            |g, h| {
                let s = g.sell(h, &[(Person::Christof, Pick::Kind(i, n))]).unwrap();
                assert_eq!((s.sold.len(), s.refused.len()), (1, 0));
            },
        )
    }
    fn both(
        &mut self,
        what: &str,
        old: impl FnOnce(&mut Gate, &Handle),
        new: impl FnOnce(&mut Gate, &Handle),
    ) -> bool {
        let (g, h) = (&mut self.g, &self.h);
        g.lay_piles();
        let start = g.campaign.clone();
        old(g, h);
        g.campaign.number_goods();
        let end = std::mem::replace(&mut g.campaign, start);
        g.units[HERO].acted = false;
        g.lay_piles();
        new(g, h);
        let (end, now) = (tidy(end), tidy(g.campaign.clone()));
        if now != end {
            let mut odd = vec![];
            let [a, b] = [&end, &now].map(|c| serde_json::to_value(c).unwrap());
            differ(&a, &b, what, &mut odd);
            panic!("{odd:#?}");
        }
        self.back = None;
        true
    }
}

#[test]
fn estate_stays_whole_through_every_way_there_is() {
    let clock = std::time::Instant::now();
    let crews = std::thread::scope(|s| {
        let crew = |k: usize| {
            s.spawn(move || {
                let mut day = Day::new(0xe57a7e + k as u64);
                for n in 0..SEQUENCES / CREW {
                    if n % 5 == 0 {
                        whole(&day.g.campaign);
                        day.morning();
                    }
                    for _ in 0..=day.luck.of(LONGEST) {
                        day.step();
                    }
                }
                day.done
            })
        };
        let all: Vec<_> = (0..CREW).map(crew).collect();
        all.into_iter()
            .map(|t| t.join().expect("a crew lost something"))
            .collect::<Vec<_>>()
    });
    let mut done = [0; 11];
    for crew in crews {
        done.iter_mut().zip(crew).for_each(|(a, b)| *a += b);
    }
    println!(
        "estate: {SEQUENCES} sequences in {} ms, {done:?}",
        clock.elapsed().as_millis()
    );
    let least = [4000, 1500, 500, 500, 200, 500, 300, 2000, 1000, 2000];
    assert!(done.iter().zip(least).all(|(a, b)| *a > b), "{done:?}");
}
