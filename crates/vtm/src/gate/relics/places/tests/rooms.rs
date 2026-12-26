//! The places as they stand in the rooms of the game.
use super::*;
use crate::gate::turns::retell;
use performance_check::rehearsal;

/// Whether a way leads there, through doors that are open now. The ship and
/// the fall into the cavern are the two ways without a door.
fn reaches(c: &Campaign, goal: u8) -> bool {
    let Place(start) = c.journey.room else {
        return false;
    };
    let s = &c.journey.story;
    let (mut seen, mut next) = (vec![start], 0);
    while let Some(&at) = seen.get(next) {
        next += 1;
        let doors = Place(at).exits().filter_map(|(_, to, _)| match to {
            Place(n) if s.sealed(at, n).is_none() => Some(n),
            _ => None,
        });
        let carried = match at {
            92 if s.voyage.debrief => Some(93),
            107 if s.cathedral.duel => Some(108),
            _ => None,
        };
        for n in doors.chain(carried).collect::<Vec<_>>() {
            if !seen.contains(&n) {
                seen.push(n);
            }
        }
    }
    seen.contains(&goal)
}

/// Whoever wakes up in London or loads any later save has a place ahead that
/// brings back what he left behind.
#[test]
fn a_way_leads_from_every_later_beat_to_what_was_left_behind() {
    let mut rooms = std::collections::BTreeSet::new();
    retell(|c| {
        let Place(at @ 75..) = c.journey.room else {
            return;
        };
        rooms.insert(at);
        let s = &c.journey.story;
        let goal = match at {
            75..=92 if !s.voyage.debrief => 77,
            108 => 108,
            106 | 107 if s.cathedral.help => 106,
            107 if s.cathedral.duel => 108,
            _ => 93,
        };
        assert!(reaches(c, goal), "{at} {goal}");
        let mut c = c.clone();
        c.journey.room = Place(goal);
        let spot = SPOTS.iter().find(|s| s.again && s.room == goal).unwrap();
        assert!(spot.open(&c));
    });
    assert!(rooms.len() > 25, "{rooms:?}");
}

/// This place in the room as it stands now.
fn shown(g: &Gate, s: &Spot) -> Option<usize> {
    let here = |o: &Site| o.key == s.key && o.kind == SiteKind::Loot && !o.used;
    g.sites.iter().position(here)
}
/// Whether the thing itself has left the room, now or with the next frame.
fn gone(h: &Handle, s: &Spot) -> bool {
    h.run(|r, i| {
        let flags = r.world.things[s.key].flags;
        r.gone[s.key] || flags & i.codex.flag("REMOVE") != 0
    })
    .unwrap()
}
/// Stands before it and takes everything, as a click on it does. The switch on
/// the way has been thrown.
fn reach_for(g: &mut Gate, h: &Handle, i: usize) {
    g.units[HERO].at = g.sites[i].at;
    g.map.control_links.remove(&i);
    g.use_site(h, i);
    if g.sites[i].container {
        assert!(g.panel == Panel::Loot(i), "{}", g.note);
        g.take_loot(h, None);
    }
    assert!(g.sites[i].used, "{}", g.note);
}
/// The same party with a save from before there were relics. It has taken
/// everything the game keeps in this thing.
fn older(c: &Campaign, s: &Spot) -> Campaign {
    let mut rich = c.clone();
    for &r in s.relics {
        rich.receive("somewhere else", r, 1);
    }
    let (mut g, h) = rehearsal(rich);
    let i = shown(&g, s).expect(s.id);
    // Whoever has the relic finds what always lay there.
    assert!(g.sites[i].loot.iter().all(|l| !l.0.relic()), "{}", s.id);
    reach_for(&mut g, &h, i);
    assert!(g.campaign.searched.contains_key(s.id));
    let mut c = c.clone();
    c.searched = g.campaign.searched;
    // Which chests hold the later finds. Without it one would pay out twice.
    c.armoury.dealt = g.campaign.armoury.dealt;
    c
}

/// The story when it first and when it last stands in this room. Whoever has
/// his relic on him was beaten there: the first time he went away, later he
/// lies there. Lucretia is elsewhere once her heart is found.
fn visits(s: &Spot) -> Vec<Campaign> {
    let mut all = Vec::new();
    retell(|c| {
        let j = &c.journey;
        let there = match s.form {
            Body => !j.story.heart.found,
            _ => s.open(c),
        };
        if j.room == Place(s.room) && there {
            all.push(c.clone());
        }
    });
    if all.is_empty() {
        all.push(arrival(s.room));
    }
    let last = all.pop().unwrap();
    all.truncate(1);
    all.push(last);
    // The last hall as whoever has heard the eight voices leaves it.
    if s.room == 108 {
        let t = &mut all.last_mut().unwrap().journey.story.cathedral;
        (t.wall, t.memories) = (true, u8::MAX);
    }
    if s.form == Body {
        for (n, c) in all.iter_mut().enumerate() {
            let floor = c.level_mut();
            if !floor.defeated.contains(&s.key) {
                floor.defeated.push(s.key);
            }
            if n == 0 {
                floor.left.push(s.key);
            }
        }
    }
    all
}
/// One can walk there, or to the switch the game itself names on the way.
fn walks(g: &Gate, i: usize) -> bool {
    let tree = g.map.tree(g.hero().at);
    let steps = |i: usize| tree.cost[g.sites[i].cell];
    let switch = g.map.control_links.get(&i).copied();
    println!("{} {:?}", steps(i), switch.map(steps));
    steps(switch.unwrap_or(i)) != u32::MAX
}

/// The story keeps its own marker on Mercurio when he is dead. Lucretia's room
/// has fewer things in it once her heart is found.
#[test]
#[ignore = "uses the local game archives"]
fn two_of_the_fallen_belong_to_the_story() {
    let (mercurio, lucretia) = (spot("mon3_8_3#56"), spot("set4_29_2#15"));
    for c in visits(mercurio) {
        assert!(!mercurio.due(&c).is_empty());
        assert!(shown(&rehearsal(c).0, mercurio).is_none());
    }
    let mut later = None;
    retell(|c| {
        if c.journey.room == Place(89) && c.journey.story.heart.found {
            later = Some(c.clone());
        }
    });
    let later = later.unwrap();
    assert!(!lucretia.due(&later).is_empty());
    assert!(shown(&rehearsal(later).0, lucretia).is_none());
}

/// Every relic lies where one can walk to it, shows what it is, and is not
/// there again when the party comes back.
#[test]
#[ignore = "uses the local game archives"]
fn every_relic_lies_within_reach_in_its_room() {
    for s in SPOTS.iter().filter(|s| s.room != 31) {
        let mut visits = visits(s);
        println!("{} {} visits", s.id, visits.len());
        for c in &visits {
            let (g, _) = rehearsal(c.clone());
            let i = shown(&g, s).expect(s.id);
            // The iris in the last hall opens once the eight voices are heard.
            // Libussa waits behind it, so nobody leaves without passing it.
            let shut = s.room == 108 && c.journey.story.cathedral.memories != u8::MAX;
            assert_eq!(walks(&g, i), !shut, "{}", s.id);
        }
        let c = visits.pop().unwrap();
        let mut saves = vec![c.clone()];
        if !stays(s.id) {
            saves.push(older(&c, s));
        }
        for (n, c) in saves.into_iter().enumerate() {
            let (mut g, h) = rehearsal(c);
            let i = shown(&g, s).expect(s.id);
            let loot = g.sites[i].loot.clone();
            let (relics, old) = loot.split_at(s.relics.len());
            assert!(relics.iter().map(|l| &l.0).eq(s.relics), "{}", s.id);
            assert_eq!(old.is_empty(), s.form != Chest || n == 1, "{}", s.id);
            println!("{} {loot:?}", g.sites[i].name);

            let had: Vec<u16> = old.iter().map(|l| g.campaign.bag.count(l.0)).collect();
            reach_for(&mut g, &h, i);
            for &r in s.relics {
                assert_eq!(copies(&g.campaign, r), 1, "{}", s.id);
            }
            for (&(item, n), had) in old.iter().zip(had) {
                let now = g.campaign.bag.count(item) + g.campaign.stash[item as usize];
                assert_eq!(now, had + n, "{}", s.id);
            }
            // Scenery, chests and the fallen stay. A loose find goes.
            assert_eq!(gone(&h, s), s.form == Thing, "{}", s.id);

            let saved = serde_json::to_vec(&g.campaign).unwrap();
            let (g, h) = rehearsal(Campaign::decode(&saved).unwrap());
            assert!(shown(&g, s).is_none(), "{}", s.id);
            assert_eq!(gone(&h, s), s.form == Thing, "{}", s.id);
        }
    }
}
