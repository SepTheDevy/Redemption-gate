//! Each relic is found once, whatever the party did before.
use super::*;
use inventory::{Bag, District, Piece, Stock};
use relics::tests::{fight, logged};
use salvage::Hoard;
mod road;
mod rooms;

/// The whole party of this campaign, on their feet.
fn gate(c: Campaign) -> (Gate, Handle) {
    let mut g = Gate::new(1, c, None);
    for i in 0..g.team() {
        let sheet = g.campaign.sheet(i);
        let at = [40. * i as f32, 0., 0.];
        let mut u = Unit::new(i as i32 + 1, i + 1, Kind::Christof, at, 0);
        u.f = Gate::equipped_fighter(&sheet, sheet.wounds);
        u.person = Some(sheet.party.lead);
        g.units.push(u);
    }
    (g, Handle(crate::live::Live::new(Default::default())))
}
/// Christof and Wilhem in this room.
fn party(room: u8) -> (Gate, Handle) {
    let mut c = Campaign::with_wilhem();
    c.journey.room = Place(room);
    gate(c)
}
/// The party of the story when it first stands in this room, fit to be saved.
/// The inn, Orsi's house and the hall of the Society once the sleeper has got
/// away lie a few steps off the road.
fn arrival(room: u8) -> Campaign {
    let c = crate::gate::turns::story(|c| {
        c.valid()
            && match room {
                14 => c.journey.room == Place(12),
                54 => c.journey.story.vienna.mission,
                76 => c.journey.story.escaped(),
                _ => c.journey.room == Place(room),
            }
    });
    if c.journey.room == Place(room) {
        return c;
    }
    let (entry, ..) = Place(room).exits().next().unwrap();
    let c = c.enter(Place(room), entry);
    assert!(c.valid(), "{room}");
    c
}
fn spot(id: &str) -> &'static Spot {
    SPOTS.iter().find(|s| s.id == id).unwrap()
}

/// The find as the party meets it when it enters the room now. `old` is what
/// the game puts there. All but the first two came later, with the armoury.
fn lay(g: &mut Gate, id: &str, old: &[(Item, u16)]) -> Option<usize> {
    let s = spot(id);
    g.sites.retain(|o| o.key != s.key);
    let site = |due| s.site(due, 900, 0, [0.; 3]);
    let site = if stays(id) {
        let due = s.due(&g.campaign);
        if due.is_empty() {
            return None;
        }
        site(due)
    } else {
        let hoard = Hoard {
            label: "Old find",
            original: old.len().min(2),
            loot: old.to_vec(),
        };
        let (name, loot) = g.campaign.left_in(id, hoard);
        if loot.is_empty() {
            return None;
        }
        Site {
            container: s.form == Chest,
            name,
            loot,
            ..site(vec![s.relics[0]])
        }
    };
    let pickup = Pickup {
        id: id.into(),
        height: 0.,
        target: [0.; 3],
        document: None,
    };
    g.map.pickups.insert(s.key, pickup);
    g.sites.push(site);
    Some(g.sites.len() - 1)
}
/// Enters the room anew, and takes this or everything. Answers with what lay
/// there before.
fn take(
    g: &mut Gate,
    h: &Handle,
    id: &str,
    old: &[(Item, u16)],
    wanted: Option<Item>,
) -> Vec<(Item, u16)> {
    let Some(i) = lay(g, id, old) else {
        return Vec::new();
    };
    let shown = g.sites[i].loot.clone();
    g.panel = Panel::Loot(i);
    g.take_loot(h, wanted);
    shown
}

/// Every copy of it, wherever it is.
fn copies(c: &Campaign, relic: Item) -> usize {
    c.live_pieces()
        .chain(c.away_pieces())
        .filter(|p| p.item == relic)
        .count()
}
/// Takes it out of the leader's pack.
fn pull(c: &mut Campaign, relic: Item) -> Stock {
    let mut out = Stock::default();
    assert!(c.bag.move_one(relic, &mut out));
    out
}
fn give(c: &mut Campaign, to: Person, relic: Item) {
    let p = pull(c, relic);
    let bag = &mut c.party.others.iter_mut().find(|m| m.person == to);
    let bag = &mut bag.as_mut().unwrap().bag;
    bag.add(relic, 1);
    bag.pieces.0.extend(p.0);
}
fn store(c: &mut Campaign, relic: Item) {
    let p = pull(c, relic);
    c.stash[relic as usize] += 1;
    c.stored.0.extend(p.0);
}
fn drop_here(g: &mut Gate, h: &Handle, relic: Item) {
    g.panel = Panel::Inventory;
    g.drop_stack(h, relic, 1);
    assert_eq!(g.campaign.bag.count(relic), 0);
    g.panel = Panel::World;
}
/// Erik has it, and the Tremere have turned him to stone.
fn petrify(c: &mut Campaign, relic: Item) {
    let mut erik = party::Partner::cast(false).pop().unwrap();
    erik.bag.add(relic, 1);
    erik.bag.pieces.0.extend(pull(c, relic).0);
    c.journey.story.hex.erik = Some(Box::new(erik));
}
/// The party had it before it came here.
fn owner(g: &mut Gate, relic: Item) {
    g.campaign.receive("somewhere else", relic, 1);
}

#[test]
fn the_table_knows_every_relic_and_no_thing_twice() {
    for &r in Item::RELICS {
        let found = SPOTS.iter().filter(|s| !s.again && s.relics.contains(&r));
        // Unorna, Josef and Orsi. The axe has the Red Knight alone.
        let given = [GiantsBlood, LongCount, Manipulation].contains(&r) || r.heir().is_some();
        let places = if matches!(r, EvilAxe | IvoryBow | BerserkerHammer | BloodPearl)
            || r.heir().is_some()
        {
            1
        } else {
            2
        };
        assert_eq!(found.count() + usize::from(given), places, "{r:?}");
        // Whatever stays behind in one age turns up in the next.
        let london = SPOTS.iter().any(|s| s.room == 77 && s.relics.contains(&r));
        assert_eq!(london, MEDIEVAL.contains(&r), "{r:?}");
    }
    let mut c = Campaign::default();
    for s in SPOTS {
        let (scene, _) = s.id.split_once('#').unwrap();
        let (_, level, story) = chronicle::location(s.room);
        assert!(scene == level || scene == story.to_lowercase(), "{}", s.id);
        assert!(c.searched.insert(s.id.into(), s.relics.to_vec()).is_none());
        let twins = SPOTS.iter().filter(|o| (o.form, o.key) == (Body, s.key));
        assert!(twins.count() <= 1, "{}", s.id);
        // A chest of the story is emptied by the story, not by this table.
        let told = chronicle::visits(s.room).iter().any(|m| m.0 == s.key);
        assert_eq!(told && s.form != Body, s.form == Cache, "{}", s.id);
    }
    // A save may say that all of them were taken.
    assert!(c.valid());
    assert!(Campaign::decode(&serde_json::to_vec(&c).unwrap()).is_ok());
}

#[test]
fn a_chest_gives_its_relic_on_top_and_everything_once() {
    let id = "arc2_17_1#12";
    let old = [(Flask, 1), (Silver, 4), (Helm, 1)];
    let start = arrival(33);
    for order in 0..24 {
        let (mut g, h) = gate(start.clone());
        g.campaign.bag = Bag::empty();
        let (mut rest, mut k) = (vec![Wraps, Flask, Silver, Helm], order);
        while !rest.is_empty() {
            let next = rest[k % rest.len()];
            k /= rest.len();
            let shown = take(&mut g, &h, id, &old, Some(next));
            let kinds: Vec<Item> = shown.iter().map(|l| l.0).collect();
            assert_eq!(kinds, rest, "{order}");
            rest.retain(|&i| i != next);
            assert!(g.campaign.valid(), "{order} {next:?}");
            // Saved and loaded between two visits.
            let saved = serde_json::to_vec(&g.campaign).unwrap();
            assert_eq!(Campaign::decode(&saved).unwrap(), g.campaign);
        }
        assert!(take(&mut g, &h, id, &old, None).is_empty(), "{order}");
        let got = [Wraps, Flask, Silver, Helm].map(|i| g.campaign.bag.count(i));
        assert_eq!(got, [1, 1, 4, 1], "{order}");
        assert!(g.campaign.armoury.partial.is_empty());
    }
}
#[test]
fn an_older_save_finds_the_relic_in_a_chest_it_has_emptied() {
    let id = "jos1_15_1#18";
    let old = [(Flask, 1), (Silver, 4), (Helm, 1)];
    let (mut g, h) = party(36);
    // Emptied before there was an armoury. The helmet stays out of it.
    g.campaign.searched.insert(id.into(), vec![Flask, Silver]);
    assert_eq!(take(&mut g, &h, id, &old, None), [(LongCount, 1)]);
    assert!(logged(&g, "Found Old find   /   The Long Count x1"));
    assert!(take(&mut g, &h, id, &old, None).is_empty());
    // Half emptied.
    let (mut g, h) = party(36);
    g.campaign.searched.insert(id.into(), vec![Silver]);
    g.campaign.armoury.partial.push(id.into());
    let shown = take(&mut g, &h, id, &old, None);
    assert_eq!(shown, [(LongCount, 1), (Flask, 1), (Helm, 1)]);
    assert!(take(&mut g, &h, id, &old, None).is_empty());
    // Whoever has the ring finds what always lay there.
    let (mut g, h) = party(36);
    owner(&mut g, LongCount);
    assert_eq!(take(&mut g, &h, id, &old, None), old);
    assert!(take(&mut g, &h, id, &old, None).is_empty());
    assert_eq!(copies(&g.campaign, LongCount), 1);
    // The old goods stay gone, however often one comes back for the relics.
    let id = "soc2_27_2#81";
    let (mut g, h) = gate(arrival(76));
    g.campaign.searched.insert(id.into(), vec![Flask, Silver]);
    for (n, &r) in MEDIEVAL.iter().enumerate() {
        let shown = take(&mut g, &h, id, &old, Some(r));
        assert!(shown.iter().map(|l| &l.0).eq(&MEDIEVAL[n..]), "{shown:?}");
        assert!(g.campaign.valid());
    }
    assert!(take(&mut g, &h, id, &old, None).is_empty());
}

#[test]
fn a_loose_find_gives_the_relic_or_what_it_always_gave() {
    let finds = [
        (30, "mon2_8_2#8", Femur, (Hammer, 1)),
        (45, "ste3_21_1#4", HeartShield, (Shield, 1)),
        (61, "hhx3_23_1#12", GiantsBlood, (Flask, 2)),
    ];
    for (room, id, relic, old) in finds {
        for (owned, taken) in [(false, false), (false, true), (true, false), (true, true)] {
            let (mut g, h) = party(room);
            if owned {
                owner(&mut g, relic);
            }
            if taken {
                g.campaign.searched.insert(id.into(), vec![old.0]);
            }
            let had = g.campaign.bag.count(old.0);
            let shown = take(&mut g, &h, id, &[old], None);
            match (owned, taken) {
                (false, _) => {
                    assert_eq!(shown, [(relic, 1)]);
                    let line = format!("Found  {} x1", relic.name());
                    assert_eq!(g.note, line);
                }
                (true, false) => {
                    assert_eq!(shown, [old]);
                    assert!(g.note.starts_with("Found Old find   /   "), "{}", g.note);
                }
                (true, true) => assert!(shown.is_empty()),
            }
            let got = if owned && !taken { old.1 } else { 0 };
            assert_eq!(g.campaign.bag.count(old.0), had + got, "{id}");
            assert_eq!(copies(&g.campaign, relic), 1, "{id}");
            // Nothing else ever lies there, not even once the relic is gone.
            assert!(take(&mut g, &h, id, &[old], None).is_empty(), "{id}");
            petrify(&mut g.campaign, relic);
            assert!(take(&mut g, &h, id, &[old], None).is_empty(), "{id}");
        }
    }
}

#[test]
fn scenery_with_a_relic_is_named_after_what_one_sees() {
    for s in SPOTS.iter().filter(|s| stays(s.id) && s.form != Body) {
        let (mut g, h) = gate(arrival(s.room));
        let before: Vec<_> = s.relics.iter().map(|&r| copies(&g.campaign, r)).collect();
        let i = lay(&mut g, s.id, &[]).unwrap();
        let site = &g.sites[i];
        let all: Vec<_> = s.relics.iter().map(|&r| (r, 1)).collect();
        assert_eq!((site.key, &site.loot), (s.key, &all));
        // Only what opens has a window. The gloves hang there for all to see.
        assert_eq!(site.container, s.form != Trophy, "{}", s.id);
        assert_eq!(labelled(site.name), s.form == Trophy, "{}", s.id);
        g.panel = Panel::Loot(i);
        g.take_loot(&h, None);
        let what = s.relics[0].name();
        let line = match s.form {
            Case(name) => format!("Found {name}   /   {what} x1"),
            _ => format!("Found  {what} x1"),
        };
        assert!(g.note.starts_with(&line), "{}", g.note);
        assert!(g.sites[i].used && lay(&mut g, s.id, &[]).is_none());
        for (&r, n) in s.relics.iter().zip(before) {
            assert_eq!(copies(&g.campaign, r), n + 1);
        }
        assert!(g.campaign.valid(), "{}", s.id);
    }
    // A thing or a chest of the game goes the way it always went.
    for s in SPOTS {
        assert_eq!(
            stays(s.id),
            !matches!(s.form, Thing | Chest | Cache),
            "{}",
            s.id
        );
    }
    assert!(!stays("jos2_15_1#4"));
}

/// The knights of the Teutons. Both can be passed without a fight.
const KNIGHTS: [(u8, usize, Resident, Item, &str); 2] = [
    (49, 342, Resident::BlackKnight, HeartShield, "teu1_22_1#40"),
    (50, 272, Resident::RedKnight, EvilAxe, "teu2_22_1#62"),
];

#[test]
fn a_knight_leaves_his_relic_when_he_falls_runs_or_gives_up() {
    use nerve::Way;
    for (room, key, who, relic, id) in KNIGHTS {
        for way in [None, Some(Way::Run), Some(Way::Yield)] {
            let ends = [false, true].map(|owned| {
                let (mut g, h) = fight(&[Kind::Resident(who)]);
                g.campaign.journey.room = Place(room);
                g.units[2].key = key;
                if owned {
                    owner(&mut g, relic);
                    give(&mut g.campaign, Person::Wilhem, relic);
                }
                assert!(lay(&mut g, id, &[]).is_none(), "he still stands");
                match way {
                    Some(way) => g.leave(&h, 2, way),
                    None => {
                        g.units[2].f.wounds = g.units[2].f.health();
                        g.phase = Phase::Resolve;
                        g.finish(&h);
                    }
                }
                assert!(g.campaign.level().defeated.contains(&key));
                assert_eq!(copies(&g.campaign, relic), 1, "{way:?} {owned}");
                assert_eq!(g.campaign.bag.count(relic), u16::from(!owned));
                assert_eq!(logged(&g, relic.name()), !owned, "{way:?}");
                // Nothing is left on him, and he does not pay twice.
                assert!(lay(&mut g, id, &[]).is_none());
                assert_eq!(g.relic_spoils(key), None);
                (g.rng, g.wits)
            });
            // The find costs no dice.
            assert_eq!(ends[0], ends[1], "{way:?}");
        }
    }
}
#[test]
fn a_knight_who_fell_in_an_older_save_still_has_his_relic() {
    for (room, key, _, relic, id) in KNIGHTS {
        let (mut g, h) = party(room);
        assert!(lay(&mut g, id, &[]).is_none());
        g.campaign.level_mut().defeated.push(key);
        let i = lay(&mut g, id, &[]).unwrap();
        assert_eq!(
            (g.sites[i].name, g.sites[i].container),
            (relic.name(), false)
        );
        assert_eq!(take(&mut g, &h, id, &[], None), [(relic, 1)]);
        assert_eq!(g.note, format!("Found  {} x1", relic.name()));
        assert!(lay(&mut g, id, &[]).is_none());
        // Only in his own room, and only he.
        let (mut g, _) = party(room + 1);
        g.campaign.level_mut().defeated.push(key);
        assert_eq!(g.relic_spoils(key), None);
        let (mut g, _) = party(room);
        assert_eq!(g.relic_spoils(key + 1), None);
        assert_eq!(copies(&g.campaign, relic), 0);
    }
}
#[test]
fn mercurio_and_lucretia_have_what_was_missed_before_them() {
    let foes = [
        (31, 230, "mon3_8_3#56", Femur),
        (89, 176, "set4_29_2#15", SisterBlades),
    ];
    for (room, key, id, relic) in foes {
        for owned in [false, true] {
            let (mut g, _) = party(room);
            if owned {
                owner(&mut g, relic);
            }
            g.campaign.level_mut().defeated.push(key);
            assert_eq!(lay(&mut g, id, &[]).is_some(), !owned);
            let name = (!owned).then_some(relic.name());
            assert_eq!(g.relic_spoils(key), name);
            assert_eq!(copies(&g.campaign, relic), 1);
            // The place on his body closes with it.
            assert!(g.sites.iter().all(|s| s.used));
        }
    }
}

/// The party of the story in the fight with a named foe and a man of his who
/// goes on without him.
fn clash(s: &Spot) -> (Gate, Handle) {
    let (mut g, _) = gate(crate::gate::turns::story(|c| {
        let ready = c.journey.room == Place(s.room) && !c.journey.scene_waiting(s.key);
        ready && !c.level().defeated.contains(&s.key) && c.valid()
    }));
    let story = &g.campaign.journey.story;
    let fell = &g.campaign.level().defeated;
    let lives = |k: &usize| !fell.contains(k) && story.resident(s.room, *k).is_some();
    let keys = [s.key, (0..600).rfind(|k| *k != s.key && lives(k)).unwrap()];
    let (mut other, h) = fight(&keys.map(|k| story.resident(s.room, k).unwrap()));
    for (mut u, key) in other.units.drain(2..).zip(keys) {
        (u.id, u.key) = (g.units.len() as i32 + 1, key);
        u.f = u.kind.opponent(&g.campaign);
        g.units.push(u);
    }
    for u in &mut g.units {
        u.engaged = true;
        u.rating = u.f.initiative(1).1;
    }
    g.map = other.map;
    g.turns = vec![Default::default(); g.team() - 1];
    g.order = (0..g.units.len()).collect();
    g.hud.views.visible = vec![true; g.units.len()];
    (g.round, g.target) = (2, Some(g.team()));
    (g, h)
}
#[test]
fn a_fight_saved_after_he_has_fallen_has_one_relic() {
    for s in SPOTS.iter().filter(|s| s.form == Body) {
        let relic = s.relics[0];
        let (mut g, h) = clash(s);
        let foe = g.team();
        for (i, then) in [(foe, Phase::Player), (foe + 1, Phase::Explore)] {
            g.units[i].f.wounds = g.units[i].f.health();
            g.phase = Phase::Resolve;
            g.finish(&h);
            assert_eq!(g.phase, then, "{}", s.id);
            assert_eq!(copies(&g.campaign, relic), 1, "{}", s.id);
            // Lucretia speaks at once, and a save waits for the end of a scene.
            g.story.queued = None;
            resume::tests::reloaded(&mut g);
            assert_eq!(copies(&g.campaign, relic), 1, "{}", s.id);
        }
        assert!(lay(&mut g, s.id, &[]).is_none() && g.relic_spoils(s.key).is_none());
    }
}

/// Someone to talk to, as the first site of the room.
fn meet(g: &mut Gate, name: &'static str, v: Visit) {
    let site = Site {
        kind: SiteKind::Prague(v),
        name,
        loot: Vec::new(),
        ..SPOTS[0].site(vec![Wraps], 900, 0, [0.; 3])
    };
    g.sites.insert(0, site);
}
#[test]
fn josef_gives_the_ring_when_he_has_the_vitae() {
    for owned in [false, true] {
        let (mut g, h) = party(21);
        g.campaign.journey.story.court.progress = Commission::Carrying;
        if owned {
            owner(&mut g, LongCount);
        }
        assert!(g.end_chronicle_talk(&h, Cue::Exchange, b"", 0));
        assert_eq!(copies(&g.campaign, LongCount), 1);
        assert_eq!(logged(&g, "Josef gave you a ring, The Long Count."), !owned);
        // He says what he always said from then on.
        meet(&mut g, "Josef", Visit::Event(105));
        for _ in 0..2 {
            g.visit(&h, 0, Visit::Event(105));
            assert_eq!(g.note, "The way into the tunnels is open.");
        }
        assert_eq!(copies(&g.campaign, LongCount), 1);
    }
}
#[test]
fn josef_pays_an_older_save_when_it_asks_him_again() {
    let (mut g, h) = party(21);
    g.campaign.journey.story.court.progress = Commission::Delivered;
    meet(&mut g, "Josef", Visit::Event(105));
    for (line, n) in [
        ("Josef gave you a ring, The Long Count.", 1),
        ("The way into the tunnels is open.", 1),
    ] {
        g.visit(&h, 0, Visit::Event(105));
        assert_eq!(g.note, line);
        assert_eq!(copies(&g.campaign, LongCount), n);
    }
    // The coffin behind him is just a coffin now.
    g.campaign.journey.room = Place(36);
    let old = [(Flask, 1), (Silver, 4)];
    assert_eq!(take(&mut g, &h, "jos1_15_1#18", &old, None), old);
    assert_eq!(copies(&g.campaign, LongCount), 1);
}
#[test]
fn orsi_gives_the_ring_from_his_strongbox() {
    let line = "Orsi gave you the Ring of Manipulation.";
    for (cue, first) in [(Cue::OrsiMission, true), (Cue::OrsiReturn, false)] {
        for (seen, owned) in [(false, false), (true, false), (true, true)] {
            let (mut g, h) = party(54);
            let v = &mut g.campaign.journey.story.vienna;
            (v.met, v.mission) = (true, !first);
            if seen {
                lay(&mut g, "orsi_20_5#0", &[]).unwrap();
            }
            if owned {
                owner(&mut g, Manipulation);
                g.sites.clear();
            }
            assert!(g.end_chronicle_talk(&h, cue, b"", 0));
            assert_eq!(copies(&g.campaign, Manipulation), 1);
            assert_eq!(logged(&g, line), !owned);
            // The strongbox stands open and empty.
            assert!(g.sites.iter().all(|s| s.used));
            assert!(lay(&mut g, "orsi_20_5#0", &[]).is_none());
            // He has only the one.
            assert!(g.end_chronicle_talk(&h, Cue::OrsiReturn, b"", 0));
            assert_eq!(copies(&g.campaign, Manipulation), 1);
        }
    }
    // Before he has asked for anything, he gives nothing.
    let (mut g, h) = party(54);
    g.end_chronicle_talk(&h, Cue::OrsiReturn, b"", 0);
    g.end_chronicle_talk(&h, Cue::Exchange, b"", 0);
    assert_eq!(copies(&g.campaign, Manipulation), 0);
    assert_eq!(copies(&g.campaign, LongCount), 0);
}

/// Goes to one place of a relic and takes what it has. 21 is Josef, 40 Orsi.
fn call(g: &mut Gate, h: &Handle, place: u8) {
    g.sites.clear();
    if let 21 | 40 = place {
        g.campaign.journey.room = Place(if place == 40 { 54 } else { place });
        g.campaign.journey.story.court.progress = Commission::Delivered;
        g.campaign.journey.story.vienna.mission = true;
        let cue = if place == 40 {
            Cue::OrsiMission
        } else {
            Cue::Exchange
        };
        g.talk_gift(h, cue);
        return;
    }
    g.campaign.journey.room = Place(place);
    for s in SPOTS.iter().filter(|s| s.room == place) {
        if s.form == Body {
            g.campaign.level_mut().defeated.push(s.key);
            g.relic_spoils(s.key);
        }
        take(g, h, s.id, &[(Silver, 1)], None);
    }
}
#[test]
fn the_second_place_never_gives_a_second_copy() {
    type Fate = fn(&mut Gate, &Handle, Item);
    let fates: [(&str, Fate); 5] = [
        ("kept", |_, _, _| ()),
        ("given to Wilhem", |g, _, r| {
            give(&mut g.campaign, Person::Wilhem, r)
        }),
        ("stored", |g, _, r| store(&mut g.campaign, r)),
        ("dropped", drop_here),
        ("gone with Erik", |g, _, r| petrify(&mut g.campaign, r)),
    ];
    let places = [
        (Femur, [30, 31]),
        (Wraps, [14, 33]),
        (LongCount, [21, 36]),
        (Manipulation, [54, 40]),
        (HeartShield, [45, 49]),
        (EvilAxe, [50, 50]),
        (GiantsBlood, [61, 61]),
        (SisterBlades, [85, 89]),
    ];
    for (relic, [a, b]) in places {
        for (first, second) in [(a, b), (b, a)] {
            for (name, fate) in fates {
                let (mut g, h) = party(1);
                call(&mut g, &h, first);
                assert_eq!(g.campaign.bag.count(relic), 1, "{relic:?} {first}");
                fate(&mut g, &h, relic);
                let saved = serde_json::to_vec(&g.campaign).unwrap();
                g.campaign = serde_json::from_slice(&saved).unwrap();
                for place in [second, first, second] {
                    call(&mut g, &h, place);
                    let n = copies(&g.campaign, relic);
                    assert_eq!(n, 1, "{relic:?} {first} {place} {name}");
                }
            }
        }
    }
}

/// `owns_relic` is for the places of one age, `at_hand` for the next age.
#[test]
fn what_stays_behind_is_owned_but_out_of_reach() {
    let relic = LongCount;
    let start = |room| {
        let (mut g, h) = party(room);
        owner(&mut g, relic);
        (g, h)
    };
    let both = |g: &Gate| {
        let c = &g.campaign;
        (c.owns_relic(relic), c.at_hand(relic))
    };
    for room in [36, 77, 106] {
        let (mut g, h) = start(room);
        assert_eq!(both(&g), (true, true));
        drop_here(&mut g, &h, relic);
        // Nobody comes back to the monks from London.
        assert_eq!(both(&g), (true, room >= 75), "{room}");
        // Nor from New York to London.
        g.campaign.journey.room = Place(93);
        assert_eq!(both(&g), (true, room >= 93), "{room}");
        let (mut g, _) = start(room);
        store(&mut g.campaign, relic);
        assert_eq!(both(&g), (true, true));
        let (mut g, _) = start(room);
        give(&mut g.campaign, Person::Wilhem, relic);
        assert_eq!(both(&g), (true, true));
        petrify_all(&mut g.campaign);
        assert_eq!(both(&g), (true, false));
    }
    let (g, _) = party(36);
    assert_eq!(both(&g), (false, false));
}
/// Everyone who is with Christof leaves for good, with all they carry.
fn petrify_all(c: &mut Campaign) {
    c.journey.story.hex.erik = c.party.others.pop().map(Box::new);
    assert!(c.party.others.is_empty());
}

#[test]
fn the_cases_only_offer_what_is_out_of_reach() {
    let id = "soc1_27_2#15";
    let (mut g, h) = party(77);
    owner(&mut g, Femur);
    owner(&mut g, Wraps);
    petrify_all(&mut g.campaign);
    let shown = take(&mut g, &h, id, &[], Some(EvilAxe));
    let kinds: Vec<Item> = shown.iter().map(|l| l.0).collect();
    assert_eq!(
        kinds,
        MEDIEVAL
            .iter()
            .copied()
            .filter(|i| !matches!(i, Femur | Wraps))
            .collect::<Vec<_>>()
    );
    // One at a time, over several visits, and never the same again.
    drop_here(&mut g, &h, EvilAxe);
    assert_eq!(take(&mut g, &h, id, &[], None).len(), MEDIEVAL.len() - 3);
    assert!(take(&mut g, &h, id, &[], None).is_empty());
    // The box in the hall only opens to them after the escape.
    let chest = "soc2_27_2#81";
    let old = [(Flask, 1), (Silver, 4)];
    let (mut g, h) = party(76);
    assert_eq!(take(&mut g, &h, chest, &old, Some(Flask)), old);
    g.campaign.journey.story.society.spilled = true;
    let shown = take(&mut g, &h, chest, &old, None);
    assert_eq!(shown.len(), MEDIEVAL.len() + 1);
    assert_eq!(shown.last(), Some(&(Silver, 4)));
    assert!(take(&mut g, &h, chest, &old, None).is_empty());
    // Whoever took them there finds the Cases empty.
    g.campaign.journey.room = Place(77);
    assert!(take(&mut g, &h, id, &[], None).is_empty());
}

/// Two copies with one mark would end the story when Wilhem comes back.
#[test]
fn a_copy_from_a_later_age_has_a_mark_of_its_own() {
    let (mut g, h) = party(77);
    for &r in MEDIEVAL {
        let site = g.campaign.pickup_source(Some("soc1_27_2#15"), 94);
        g.campaign.receive(&site, r, 1);
    }
    petrify_all(&mut g.campaign);
    let old = g.campaign.journey.story.hex.erik.as_mut().unwrap();
    std::mem::swap(&mut old.bag, &mut g.campaign.bag);
    assert_eq!(
        take(&mut g, &h, "soc1_27_2#15", &[], None).len(),
        MEDIEVAL.len()
    );
    let mut marks = std::collections::HashSet::new();
    for p in g.campaign.live_pieces().chain(g.campaign.away_pieces()) {
        assert!(marks.insert(p.mark), "{:?}", p.item);
    }
    for &r in MEDIEVAL {
        assert_eq!(copies(&g.campaign, r), 2);
        let p = Piece::roll(r, District::London, 1);
        assert!(p.stats.iter().all(Option::is_none));
    }
}

/// A party that takes nothing of all this has the old game before it.
#[test]
fn without_a_relic_every_other_thing_is_as_it_was() {
    for room in 1..=117 {
        let (mut g, _) = party(room);
        let mut loot = vec![(Flask, 1), (Silver, 4)];
        let old = loot.clone();
        for id in ["mon2_8_2#9", "arc2_17_1#13", "jos2_15_1#4", "p1_inn4#4"] {
            assert_eq!(g.campaign.relic_at(id, "Old find", &mut loot), "Old find");
            assert_eq!(loot, old);
        }
        for key in 0..600 {
            let named = SPOTS.iter().any(|s| s.form == Body && s.key == key);
            assert!(named || g.relic_spoils(key).is_none());
        }
        for cue in [Cue::AfterFeed, Cue::JosefFirst, Cue::Friedrich] {
            g.talk_gift(&Handle(crate::live::Live::new(Default::default())), cue);
        }
        assert!(
            Item::RELICS
                .iter()
                .all(|&r| g.campaign.owns_relic(r) == (r == Conrad))
        );
    }
}
