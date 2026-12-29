//! The relics on the main road through the story, from the first night to the
//! last fight. A walk may start late. Then it is an older save, from before
//! there were relics, in which the party has taken all it could find.
use super::*;
use crate::gate::turns::retell;
use prague::Room;

/// What becomes of a relic once it is found.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Kept,
    Stored,
    Dropped,
    /// As soon as he is there. Until then the leader has it.
    Given(Person),
}
use Fate::*;

#[derive(Clone, Copy, Debug)]
struct Walk {
    /// The first beat with relics in the game.
    from: usize,
    fate: Fate,
    /// Places the party walks past, named by their room. 21 is Josef, 54 Orsi.
    skips: &'static [u8],
}
const WHOLE: Walk = Walk {
    from: 0,
    fate: Kept,
    skips: &[],
};
type Find = (u8, Item);

/// Where the road leads past each relic.
const ROAD: [(Item, &[u8]); 19] = [
    (HeartShield, &[45, 49]),
    (Manipulation, &[54]),
    (Femur, &[30, 31]),
    (Wraps, &[33]),
    (LongCount, &[21, 36]),
    (GiantsBlood, &[61]),
    (EvilAxe, &[50]),
    (SisterBlades, &[85, 89]),
    (Finger, &[]),
    (Pelt, &[]),
    (IvoryBow, &[32]),
    (Nail, &[45, 60]),
    (ThiefHand, &[52, 60]),
    (BerserkerHammer, &[72]),
    (BloodPearl, &[72]),
    (SixthBullet, &[82, 88]),
    (Soles, &[86, 87]),
    (Charisma, &[100, 101]),
    (Gauntlets, &[103, 105]),
];
/// What was left behind comes back here.
const LATER: [u8; 5] = [77, 76, 93, 106, 108];

fn number(room: Room) -> u8 {
    if let Place(n) = room { n } else { 0 }
}
/// The nights before London, the nights there, and New York.
fn age(room: u8) -> usize {
    usize::from(room >= 75) + usize::from(room >= 93)
}

/// What can be found at one beat, whoever looks for it.
#[derive(Clone, Default)]
struct Beat {
    room: u8,
    /// Mercurio, Lucretia, Josef or Orsi has just given his relic away.
    news: Vec<u8>,
    escaped: bool,
}
impl Beat {
    /// What has happened between these two moments.
    fn of(before: &Campaign, c: &Campaign) -> Self {
        let room = number(c.journey.room);
        let fell = |place: u8, key: usize| {
            let down = |c: &Campaign| c.level().defeated.contains(&key);
            place == room && down(c) && !(before.journey.room == c.journey.room && down(before))
        };
        let [a, b] = [before, c].map(|c| &c.journey.story);
        let vitae = |s: &chronicle::Story| s.court.progress == Commission::Delivered;
        let news = [
            (31, fell(31, 230)),
            (89, fell(89, 176)),
            (21, vitae(b) && !vitae(a)),
            (54, b.vienna.mission && !a.vienna.mission),
        ];
        Beat {
            room,
            news: news.iter().filter(|n| n.1).map(|n| n.0).collect(),
            escaped: b.escaped(),
        }
    }
    fn offers(&self, place: u8) -> bool {
        match place {
            31 | 89 | 21 | 54 => self.news.contains(&place),
            76 => self.room == 76 && self.escaped,
            _ => self.room == place,
        }
    }
    fn holds_something(&self) -> bool {
        let mut all = ROAD.iter().flat_map(|r| r.1).chain(&LATER);
        all.any(|&p| self.offers(p))
    }
}
fn beats() -> Vec<Beat> {
    let (mut all, mut past) = (Vec::new(), Campaign::default());
    retell(|c| {
        all.push(Beat::of(&past, c));
        past = c.clone();
    });
    all
}

/// What this walk must find, worked out from the road alone. A pack does not
/// come along to London, but it does to New York.
fn ahead(beats: &[Beat], w: &Walk) -> Vec<Find> {
    let mut finds = Vec::new();
    for (relic, own) in ROAD {
        let mut at_hand = false;
        for time in 0..3 {
            let again = LATER.iter().filter(|&&p| match p {
                76 | 77 => MEDIEVAL.contains(&relic),
                93 => LONDON.contains(&relic),
                _ => NEW_YORK.contains(&relic),
            });
            let places: Vec<u8> = own.iter().chain(again).copied().collect();
            let open = |b: &Beat| {
                let mut here = places.iter().filter(|p| !w.skips.contains(p));
                here.find(|&&p| b.offers(p)).copied()
            };
            let mut beats = beats[w.from..].iter().filter(|b| age(b.room) == time);
            if !(at_hand && time == 2)
                && let Some(place) = beats.find_map(open)
            {
                finds.push((place, relic));
                at_hand = time == 1;
            }
        }
    }
    sorted(finds)
}
fn sorted(mut finds: Vec<Find>) -> Vec<Find> {
    finds.sort_by_key(|&(place, relic)| (place, relic as usize));
    finds
}

/// An older version takes everything the game had there.
fn old_loot(c: &mut Campaign) {
    let here = |s: &&Spot| Place(s.room) == c.journey.room && matches!(s.form, Thing | Chest);
    for s in SPOTS.iter().filter(here) {
        c.searched.insert(s.id.into(), vec![Silver]);
    }
}
/// Everything the party can find at this beat.
fn search(w: &Walk, now: &Beat, g: &mut Gate, h: &Handle, finds: &mut Vec<Find>) {
    let mut look = |g: &mut Gate, place: u8, act: &dyn Fn(&mut Gate)| {
        if w.skips.contains(&place) {
            return;
        }
        let owned = |g: &Gate| {
            Item::RELICS
                .iter()
                .map(|&r| copies(&g.campaign, r))
                .collect()
        };
        let before: Vec<usize> = owned(g);
        act(g);
        let after: Vec<usize> = owned(g);
        for (i, &r) in Item::RELICS.iter().enumerate() {
            assert!(after[i] >= before[i]);
            finds.extend((before[i]..after[i]).map(|_| (place, r)));
        }
    };
    for &place in &now.news {
        look(g, place, &|g| match place {
            31 => drop(g.relic_spoils(230)),
            89 => drop(g.relic_spoils(176)),
            21 => g.talk_gift(h, Cue::Exchange),
            _ => g.talk_gift(h, Cue::OrsiMission),
        });
    }
    for s in SPOTS.iter().filter(|s| s.room == now.room) {
        look(g, s.room, &|g| match (s.form, s.room) {
            // A marker of the story lies on these two.
            (Body, 31 | 89) => (),
            // The road leads past both knights. This party fights them.
            (Body, _) if !g.campaign.level().defeated.contains(&s.key) => {
                g.campaign.level_mut().defeated.push(s.key);
                g.relic_spoils(s.key);
            }
            (Cache, _) => {
                g.campaign.cache_bonus(s.key);
            }
            _ => drop(take(g, h, s.id, &[(Silver, 1)], None)),
        });
    }
}
fn stow(w: &Walk, g: &mut Gate, h: &Handle) {
    for (r, _) in ROAD {
        if g.campaign.bag.count(r) == 0 {
            continue;
        }
        match w.fate {
            Stored => store(&mut g.campaign, r),
            Dropped => drop_here(g, h, r),
            Given(who) if g.campaign.party.index(who).is_some() => {
                give(&mut g.campaign, who, r);
            }
            _ => (),
        }
    }
}

/// Plays the whole story and answers with every find. After every beat the
/// save is as good as it was, and each relic is there as often as it was found.
fn walk(w: Walk) -> Vec<Find> {
    let (mut beat, mut past, mut finds) = (0, Campaign::default(), Vec::new());
    retell(|c| {
        if beat < w.from {
            old_loot(c);
        } else {
            let old = c.clone();
            let (mut g, h) = gate(old.clone());
            search(&w, &Beat::of(&past, &old), &mut g, &h, &mut finds);
            stow(&w, &mut g, &h);
            *c = g.campaign;
            if *c != old {
                let sound = c.valid();
                assert_eq!(sound, old.valid(), "{w:?} {beat} {:?}", c.journey.room);
                let saved = serde_json::to_vec(c).unwrap();
                assert!(!sound || Campaign::decode(&saved).unwrap() == *c);
            }
            for (r, _) in ROAD {
                let found = finds.iter().filter(|f| f.1 == r).count();
                let gift = usize::from(c.heirlooms.iter().any(|g| g.item == r && g.given));
                assert_eq!(copies(c, r), found + gift, "{w:?} {beat} {r:?}");
            }
        }
        past = c.clone();
        beat += 1;
    });
    // Nothing is lost for good. It is all there for the last fight.
    let missing = NEW_YORK.iter().filter(|&&r| !past.at_hand(r));
    assert_eq!(missing.count(), 0, "{w:?} {finds:?}");
    sorted(finds)
}

/// Kept, stored, laid down or given away to somebody who leaves.
#[test]
fn whatever_the_party_does_with_a_relic_there_is_one() {
    use Person::*;
    let road = [
        (21, LongCount),
        (30, Femur),
        (32, IvoryBow),
        (33, Wraps),
        (45, HeartShield),
        (45, Nail),
        (50, EvilAxe),
        (52, ThiefHand),
        (54, Manipulation),
        (61, GiantsBlood),
        (72, BerserkerHammer),
        (72, BloodPearl),
    ];
    let cases: Vec<Find> = MEDIEVAL.iter().map(|&r| (77, r)).collect();
    // The shortest route through the Tower skips its optional gallery.
    let blades = [(85, SisterBlades), (86, Soles), (88, SixthBullet)];
    let ship: Vec<Find> = LONDON.iter().map(|&r| (93, r)).collect();
    for (fate, back, left) in [
        (Kept, true, false),
        (Stored, true, false),
        // What lies on a floor in London stays there too.
        (Dropped, true, true),
        // Wilhem brings back what he was given. The Finger and Pelt
        // stayed with their original owners.
        (Given(Wilhem), false, false),
        (Given(Serena), true, false),
        (Given(Erik), true, false),
        (Given(Pink), true, false),
    ] {
        let mut wanted = road.to_vec();
        if back {
            wanted.extend(&cases);
        } else {
            wanted.extend([(77, Finger), (77, Pelt)]);
        }
        wanted.extend(blades);
        if left {
            wanted.extend(&ship);
        }
        wanted.extend([(100, Charisma), (103, Gauntlets)]);
        assert_eq!(walk(Walk { fate, ..WHOLE }), sorted(wanted), "{fate:?}");
    }
}

/// Starts right before and right after every place on the road.
fn older_saves(time: usize) {
    let beats = beats();
    let full = |i: usize| beats[i].holds_something();
    let mut starts = 0;
    for from in 1..beats.len() {
        let moved = beats[from].room != beats[from - 1].room;
        let edge = full(from) != full(from - 1) || full(from) && moved;
        if edge && age(beats[from].room) == time {
            let w = Walk { from, ..WHOLE };
            assert_eq!(walk(w), ahead(&beats, &w), "{from}");
            starts += 1;
        }
    }
    assert!(starts >= [16, 7, 5][time], "{starts}");
}
#[test]
fn an_older_save_from_prague_or_vienna_finds_what_is_ahead() {
    older_saves(0);
}
#[test]
fn an_older_save_from_london_finds_what_is_ahead() {
    older_saves(1);
}
#[test]
fn an_older_save_from_new_york_finds_what_is_ahead() {
    older_saves(2);
}

/// The first places and even the later ones may be missed.
#[test]
fn what_the_party_walks_past_waits_further_on() {
    let beats = beats();
    let skips: &[&[u8]] = &[
        &[21, 30, 32, 33, 45, 50, 52, 54, 61, 72, 82, 85, 86, 100, 103],
        &[
            21, 30, 31, 32, 33, 36, 45, 49, 50, 52, 54, 60, 61, 72, 82, 85, 86, 87, 88, 89,
        ],
        &[
            21, 30, 31, 32, 33, 36, 45, 49, 50, 52, 54, 60, 61, 72, 77, 82, 85, 86, 87, 88, 89,
        ],
        &[
            21, 30, 31, 32, 33, 36, 45, 49, 50, 52, 54, 60, 61, 72, 76, 77, 82, 85, 86, 87, 88, 89,
            93, 100, 101, 103, 105,
        ],
        &[
            21, 30, 31, 32, 33, 36, 45, 49, 50, 52, 54, 60, 61, 72, 76, 77, 82, 85, 86, 87, 88, 89,
            93, 100, 101, 103, 105, 106,
        ],
    ];
    for (n, &skips) in skips.iter().enumerate() {
        let w = Walk { skips, ..WHOLE };
        let wanted = ahead(&beats, &w);
        match n {
            0 => {
                for f in [
                    (31, Femur),
                    (36, LongCount),
                    (49, HeartShield),
                    (89, SisterBlades),
                    (101, Charisma),
                    (105, Gauntlets),
                ] {
                    assert!(wanted.contains(&f), "{f:?}");
                }
            }
            1 => assert!(MEDIEVAL.iter().all(|&r| wanted.contains(&(77, r)))),
            2 => assert!(LONDON.iter().all(|&r| wanted.contains(&(93, r)))),
            _ => {
                let last = if n == 3 { 106 } else { 108 };
                assert_eq!(
                    wanted,
                    sorted(NEW_YORK.iter().map(|&r| (last, r)).collect())
                );
            }
        }
        assert_eq!(walk(w), wanted, "{skips:?}");
    }
}
