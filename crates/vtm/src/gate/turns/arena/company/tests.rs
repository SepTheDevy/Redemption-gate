use super::*;
use prague::dialogue::Cue;
use route::Step;
use std::sync::atomic::Ordering;
use vtm_game::rpg::dark_ages::Damage;

/// One member's own ratings on arrival.
struct Sheet {
    who: Person,
    c: Campaign,
    f: Fighter,
}
fn sheets(c: &Campaign) -> Vec<Sheet> {
    let sheet = |who| {
        let mut c = c.clone();
        let i = c.party.index(who).unwrap();
        c.swap_sheet(i);
        let f = Gate::equipped_fighter(&c, c.wounds);
        Sheet { who, c, f }
    };
    members(c).into_iter().map(sheet).collect()
}
impl Sheet {
    fn attack(&self) -> Attack {
        let gun = self.c.bag.gun().filter(|_| self.c.bag.ranged);
        gun.map_or(Attack::Strike, |g| g.shot(FireMode::Single))
    }
    fn pool(&self) -> u8 {
        self.f.attack_pool(self.attack())
    }
    fn soak(&self) -> u8 {
        self.f.soak(Damage::Lethal, 0, false)
    }
    /// Nothing in the hands may be empty, and nobody drags his feet.
    fn check(&self, modern: bool) {
        let (who, room, b) = (self.who, self.c.journey.room, &self.c.bag);
        assert!(
            !self.f.mods.overburdened,
            "{who:?} is overburdened in {room:?}"
        );
        assert!(self.pool() > 0, "{who:?} cannot attack in {room:?}");
        assert!(
            b.gun().is_some() || !modern,
            "{who:?} has no gun in {room:?}"
        );
        assert!(b.gun().is_some() || !b.ranged);
        if let Some(g) = b.gun() {
            assert!(b.load(g).total() > 0, "{who:?} has no round in {room:?}");
            assert!(b.count(g.ammo()) > 0, "{who:?} has no spares in {room:?}");
        }
        let main = |i: &Item| i.slot() == Some(inventory::Slot::Main);
        assert!(
            b.ranged || Item::ALL.iter().any(|i| main(i) && b.worn(*i)),
            "{who:?} is unarmed in {room:?}"
        );
    }
}
impl std::fmt::Display for Sheet {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (c, f, b) = (&self.c, &self.f, &self.c.bag);
        let hit = self.attack().rated_damage(self.f);
        write!(
            out,
            "{:?}: attack {}, damage {hit}, ",
            self.who,
            self.pool()
        )?;
        write!(out, "soak {} (armour {}), ", self.soak(), f.armor)?;
        write!(out, "health {}/{}, ", c.health() - c.wounds, c.health())?;
        if let Some(v) = c.vitae() {
            write!(out, "blood {}/{}, ", v.pool, v.limits().0)?;
            write!(out, "Potence {} Celerity {} ", f.potence, f.celerity)?;
            write!(out, "Fortitude {}, ", f.fortitude)?;
        }
        write!(out, "Str {} Dex {} Sta {}, ", f.strength, f.dex, f.stamina)?;
        write!(out, "Melee {} Firearms {}, ", f.skill, f.mods.firearms)?;
        write!(out, "spent {}, ", c.spent_xp())?;
        for i in Item::ALL.iter().filter(|&&i| b.worn(i)) {
            write!(out, "{}, ", i.name())?;
        }
        if let Some(g) = b.gun() {
            write!(out, "{}+{} rounds, ", b.load(g).total(), b.count(g.ammo()))?;
        }
        for i in Item::ALL.iter().filter(|&&i| !b.worn(i) && b.count(i) > 0) {
            write!(out, "{} {}, ", b.count(*i), i.name())?;
        }
        write!(out, "willpower {}, {:.0} kg", c.willpower, b.weight())
    }
}

/// See the party arrive at every fight of the story.
fn arrivals(mut see: impl FnMut(&Campaign)) {
    let end = route::play(|c, step| {
        if matches!(step, Step::Fight(_)) {
            let mut c = c.clone();
            arrive(&mut c);
            see(&c);
        }
        false
    });
    assert!(end.is_none());
}

/// Who the story puts at Christof's side in this room.
fn expected(c: &Campaign) -> &'static [Person] {
    let prague::Room::Place(n) = c.journey.room else {
        return &[Christof];
    };
    match n {
        21 | 29..=31 => &[Christof, Wilhem],
        32..=34 | 36..=38 | 71..=73 => &[Christof, Wilhem, Serena],
        59 if c.journey.story.hex.chamber => &[Christof, Wilhem, Serena],
        35 | 43..=62 => &[Christof, Wilhem, Serena, Erik],
        75..=77 => &[Christof],
        80..=93 => &[Christof, Pink, Lily],
        99..=105 => &[Christof, Pink, Lily, Samuel],
        95..=98 | 106..=108 | 114 => &[Christof, Wilhem, Lily, Samuel],
        _ => unreachable!("no fight in room {n}"),
    }
}

#[test]
fn company_is_valid_at_every_beat_of_the_story() {
    let mut n = 0;
    route::play(|c, step| {
        n += 1;
        // A talk may be the aftermath of the fight before it.
        let ready = matches!(step, Step::Tell(_)) || c.valid();
        assert!(ready, "beat {n} in {:?}", c.journey.room);
        false
    });
}

#[test]
fn company_arrives_armed_and_in_the_right_company() {
    arrivals(|c| {
        let room = c.journey.room;
        assert!(c.valid(), "{room:?}");
        assert_eq!(members(c), expected(c), "{room:?}");
        for s in sheets(c) {
            s.check(c.journey.story.legacy.is_some());
            assert_eq!(s.c.vitae().is_some(), c.journey.vitae.is_some());
            assert!(s.c.spent_xp() * 4 <= c.xp() * 3);
        }
    });
}

#[test]
fn a_worn_company_has_three_open_wounds_each() {
    arrivals(|c| {
        let mut c = c.clone();
        wear(&mut c);
        assert!(c.valid(), "{:?}", c.journey.room);
        for s in sheets(&c) {
            let aggravated = s.c.vitae().map(|v| v.aggravated);
            assert_eq!((s.c.wounds, s.c.bashing), (3, 0), "{:?}", s.who);
            // Only the undead have such wounds.
            assert!(aggravated.is_none_or(|n| n == 2), "{:?}", s.who);
        }
    });
}

/// Whatever `VTM_AI_FINDS` names is in use from the first blow on, whoever gets
/// it and wherever the party stands in the story.
#[test]
fn every_woken_piece_fits_every_company() {
    let all: Vec<Item> = Item::ALL.iter().copied().filter(|i| i.woken()).collect();
    let mut n = 0;
    arrivals(|c| {
        for &item in &all {
            n += 1;
            let i = n % members(c).len();
            let mut sets = vec![vec![]; i];
            sets.push(vec![item]);
            let mut c = c.clone();
            gear(&mut c, &sets);
            assert!(c.valid(), "{sets:?} in {:?}", c.journey.room);
            let s = &sheets(&c)[i];
            // Only somebody who can shoot gets a gun.
            let able = item.gun().is_none() || s.f.mods.firearms > 0;
            let in_use = s.c.bag.ruled().any(|r| r == item);
            assert_eq!(in_use, able, "{item:?} {:?} {:?}", s.who, c.journey.room);
        }
    });
    assert!(n > 21 * 30);
}

#[test]
fn company_grows_from_chapter_to_chapter() {
    // The first fight of each chapter with the usual party around.
    let marks = [
        prague::Room::Night,
        prague::Room::Mines,
        prague::Room::Place(29),
        prague::Room::Place(43),
        prague::Room::Place(71),
        prague::Room::Place(86),
        prague::Room::Place(99),
        prague::Room::Place(106),
    ];
    let mut seen = Vec::new();
    arrivals(|c| {
        let room = c.journey.room;
        if marks.get(seen.len()).is_none_or(|m| *m != room) {
            return;
        }
        let all = sheets(c);
        let blood = |s: &Sheet| s.f.potence + s.f.celerity + s.f.fortitude;
        let lead = &all[0];
        seen.push((
            c.xp(),
            lead.c.spent_xp(),
            u32::from(lead.pool() + lead.soak()),
            u32::from(blood(lead)),
            all.iter().map(|s| u32::from(s.pool())).sum::<u32>(),
        ));
    });
    assert_eq!(seen.len(), marks.len());
    for (w, m) in seen.windows(2).zip(&marks[1..]) {
        let (a, b) = (w[0], w[1]);
        assert!(a.0 < b.0 && a.1 <= b.1, "experience at {m:?}: {a:?} {b:?}");
        assert!(a.2 <= b.2 && a.3 <= b.3, "Christof at {m:?}: {a:?} {b:?}");
    }
    // Health levels never grow in these rules. Erik is lost in Vienna, so the
    // castle is the only later chapter with a smaller party.
    let party: Vec<_> = seen.iter().map(|s| s.4).collect();
    assert!(party[2] > party[1] && party[3] > party[2], "{party:?}");
    assert!(party[7] >= party[4] && party[6] > party[4], "{party:?}");
}

/// The lift is the only way to the office, and it wakes his first dot.
#[test]
fn samuel_leaves_the_lift_with_celerity() {
    let mut seen = 0;
    arrivals(|c| {
        let all = sheets(c);
        if let Some(s) = all.iter().find(|s| s.who == Samuel) {
            let tossed = c.journey.story.factory.tossed;
            assert_eq!(s.f.celerity, u8::from(tossed), "{:?}", c.journey.room);
            seen += u32::from(tossed);
        }
    });
    assert!(seen > 0);
}

#[test]
fn company_reaches_every_listed_fight_the_same_way_twice() {
    for e in rooms::ENCOUNTERS {
        let c = campaign(e);
        assert!(c.journey.room == e.room, "{}", e.id);
        assert_eq!(members(&c), expected(&c), "{}", e.id);
        let level = c.level();
        assert!(e.foes.iter().all(|k| !level.defeated.contains(k)));
        let save = serde_json::to_vec(&c).unwrap();
        assert!(save == serde_json::to_vec(&campaign(e)).unwrap());
        let back = Campaign::decode(&save).expect(e.id);
        assert!(save == serde_json::to_vec(&back).unwrap(), "{}", e.id);
    }
}

/// Old and new reports only compare when the same party arrives. Whoever
/// changes one of these numbers on purpose has to measure the old game again.
#[test]
fn the_party_is_the_one_that_was_measured() {
    let of = |id: &str| {
        let e = rooms::ENCOUNTERS.iter().find(|e| e.id == id).unwrap();
        let c = campaign(e);
        let all = sheets(&c);
        let items = |s: &Sheet| {
            Item::ALL
                .iter()
                .map(|&i| u32::from(s.c.bag.count(i)))
                .sum::<u32>()
        };
        (
            c.xp(),
            all.iter().map(|s| s.c.spent_xp()).collect::<Vec<_>>(),
            all.iter().map(|s| s.c.willpower).collect::<Vec<_>>(),
            all.iter().map(items).collect::<Vec<_>>(),
        )
    };
    // Experience in all, then for each hero: experience spent, willpower, things carried.
    let row = |xp, spent: &[u32], will: &[u8], items: &[u32]| {
        (xp, spent.to_vec(), will.to_vec(), items.to_vec())
    };
    assert_eq!(of("convent"), row(0, &[0], &[6], &[1]));
    assert_eq!(
        of("chantry"),
        row(523, &[360, 330, 260], &[5; 3], &[57, 29, 8])
    );
    assert_eq!(
        of("tower"),
        row(1144, &[800, 520, 410], &[5; 3], &[57, 604, 154])
    );
    let last = row(
        1522,
        &[1040, 1070, 1090, 1090],
        &[5; 4],
        &[57, 605, 154, 79],
    );
    assert_eq!(of("vukodlak"), last);
}

/// This party in its room, with nobody else there yet.
fn stage(c: &Campaign) -> Gate {
    let mut g = Gate::new(5, c.clone(), None);
    for i in 0..g.campaign.party.size() {
        let sheet = g.campaign.sheet(i);
        let at = [40. * i as f32, 0., 0.];
        let mut u = Unit::new(i as i32 + 1, i + 1, Kind::Christof, at, 0);
        u.f = Gate::equipped_fighter(&sheet, sheet.wounds);
        g.units.push(u);
    }
    g
}

/// Save the turn and load it again.
fn reload(g: &Gate, name: &str) -> Result<serde_json::Value, String> {
    let file = std::env::temp_dir().join(format!("gate-{name}-{}.json", std::process::id()));
    let turn = g.write_turn(&file).and_then(|()| resume::read_slot(&file));
    let _ = std::fs::remove_file(file);
    let turn = turn?.1.ok_or("The turn is lost.")?;
    Ok(serde_json::to_value(turn).unwrap())
}

/// A guard of Vyšehrad has seven health levels. The game took him for a convent
/// ghoul with three and refused to save once he had lost as many.
#[test]
fn a_wounded_castle_guard_stops_no_save() {
    let e = rooms::ENCOUNTERS.iter().find(|e| e.id == "vysehrad");
    for doubled in [false, true] {
        let mut c = campaign(e.unwrap());
        c.double_health = doubled;
        let mut g = stage(&c);
        let team = g.team();
        let mut guard = Unit::new(9, 226, Kind::Szlachta, [0., 90., 0.], 0);
        guard.assign(Role::Guard, &g.campaign);
        g.units.push(guard);
        let health = g.units[team].f.health();
        for wounds in 0..=health {
            g.units[team].f.wounds = wounds;
            if wounds == health {
                g.campaign.level_mut().defeated.push(226);
            }
            let turn = reload(&g, "guard").unwrap_or_else(|e| panic!("{wounds} wounds: {e}"));
            assert_eq!(turn["actors"][team]["wounds"], wounds);
        }
        // Loading once cut a dead one to three wounds, and the next save kept them.
        let mut old = reload(&g, "guard").unwrap();
        old["actors"][team]["wounds"] = (3 * (1 + u8::from(doubled))).into();
        let file = std::env::temp_dir().join(format!("gate-old-{}.json", std::process::id()));
        std::fs::write(&file, old.to_string()).unwrap();
        let turn = resume::read_slot(&file).unwrap().1.expect("an old save");
        std::fs::remove_file(file).unwrap();
        let turn = serde_json::to_value(turn).unwrap();
        assert_eq!(turn["actors"][team]["wounds"], health);
    }
}

/// Some enemies speak before they fight.
struct Scene {
    room: prague::Room,
    cue: Cue,
    speakers: &'static [usize],
    /// Set the story to the moment before or after it.
    tell: fn(&mut prague::Journey, bool),
}
const SCENES: [Scene; 11] = [
    Scene {
        room: prague::Room::Place(29),
        cue: Cue::FirstCapp,
        speakers: &[347, 348],
        tell: |j, met| {
            j.story.abbey.heard = (j.story.abbey.heard & !2) | (u16::from(met) << 1);
        },
    },
    Scene {
        room: prague::Room::Place(60),
        cue: Cue::Virstania,
        speakers: &[162],
        tell: |j, met| j.story.hex.virstania = met,
    },
    Scene {
        room: prague::Room::Place(62),
        cue: Cue::HexLibrary,
        speakers: &[314, 317],
        tell: |j, met| j.story.hex.library = met,
    },
    Scene {
        room: prague::Room::Place(75),
        cue: Cue::MeetMembers,
        speakers: &[242, 246, 247],
        tell: |j, met| j.story.society.members = met,
    },
    Scene {
        room: prague::Room::Patrol,
        cue: Cue::Raid,
        speakers: &[118, 119, 130],
        tell: |j, met| j.watch.raid = met,
    },
    Scene {
        room: prague::Room::Place(31),
        cue: Cue::Mercurio,
        speakers: &[230],
        tell: |j, met| j.story.abbey.challenged = met,
    },
    Scene {
        room: prague::Room::Place(38),
        cue: Cue::Vaclav,
        speakers: &[211],
        tell: |j, met| j.story.tunnels.met = met,
    },
    Scene {
        room: prague::Room::Place(71),
        cue: Cue::Revenants,
        speakers: &[201, 222, 223, 224],
        tell: |j, met| j.story.castle.guards = met,
    },
    Scene {
        room: prague::Room::Place(77),
        cue: Cue::Father,
        speakers: &[126],
        tell: |j, met| j.story.society.father = met,
    },
    Scene {
        room: prague::Room::Place(87),
        cue: Cue::Setites,
        speakers: &[290, 365],
        tell: |j, met| j.story.temple.warning = met,
    },
    Scene {
        room: prague::Room::Place(89),
        cue: Cue::Lucretia,
        speakers: &[176],
        tell: |j, met| j.story.temple.met = met,
    },
];
/// The campaign right before and right after each scene, once per speaker.
fn scenes(mut see: impl FnMut(&Campaign, &Campaign, &Scene, usize)) {
    let mut seen = 0;
    route::play(|now, step| {
        let Step::Fight(group) = step else {
            return false;
        };
        let open = group.open(now);
        for scene in &SCENES {
            let here = now.journey.room == scene.room;
            if !here || !scene.speakers.iter().all(|k| open.contains(k)) {
                continue;
            }
            let [mut before, mut after] = [now.clone(), now.clone()];
            (scene.tell)(&mut before.journey, false);
            (scene.tell)(&mut after.journey, true);
            assert!(before.valid() && after.valid() && before != after);
            for &key in scene.speakers {
                see(&before, &after, scene, key);
                seen += 1;
            }
        }
        false
    });
    assert_eq!(seen, 21);
}
fn speaker(c: &Campaign, key: usize, at: Pos) -> Unit {
    let prague::Room::Place(n) = c.journey.room else {
        let mut raider = Unit::new(80, key, Kind::Szlachta, at, 0);
        raider.assign(Role::Revenant, c);
        return raider;
    };
    let kind = c.journey.story.resident(n, key).unwrap();
    let mut u = Unit::new(80, key, kind, at, 0);
    u.f = kind.opponent(c);
    u
}

/// A fight right beside them must not draw them in, or they could fall before
/// the story has met them.
#[test]
fn nobody_joins_a_neighbours_fight_before_their_own_scene() {
    scenes(|before, after, scene, key| {
        for (c, met) in [(before, false), (after, true)] {
            let h = Handle(crate::live::Live::new(Default::default()));
            let mut g = stage(c);
            let team = g.team();
            g.map = nav::Map::practice_floor();
            g.campaign.bag.sheathed = false;
            for (i, u) in g.units.iter_mut().enumerate() {
                u.at = [-39. - 30. * i as f32, 0., 0.];
            }
            let mut other = Unit::new(81, 500, Kind::Szlachta, [0.; 3], 0);
            other.f = other.kind.opponent(&g.campaign);
            g.units.push(other);
            g.units.push(speaker(c, key, [290., 0., 0.]));
            for u in &mut g.units {
                u.condition.facing = [1., 0.];
            }
            g.hud.views.visible = vec![true; g.units.len()];
            g.open_attack(&h, team, Attack::Strike);
            assert!(g.units[team].engaged, "{key}: {}", g.note);
            g.report_gunfire(&h, HERO);
            // Father Allatius only fights whoever attacks him.
            let joins = met && key != 126;
            assert_eq!(g.units[team + 1].engaged, joins, "{key} after {met}");
            if met {
                continue;
            }
            // With the neighbour beaten they have their say, and then their fight.
            g.units[team].f.wounds = g.units[team].f.health();
            g.finish(&h);
            assert_eq!(g.phase, Phase::Explore, "{key}");
            g.units[HERO].at = [260., 0., 0.];
            g.detect(&h);
            assert_eq!(g.story.queued, Some(scene.cue), "{key}");
            assert!(!g.units[team + 1].engaged);
        }
    });
}

/// Files of older builds hold people who fell in a neighbour's fight before
/// they had spoken. Nobody can play that scene any more, so it counts as seen.
#[test]
fn a_save_loads_with_somebody_beaten_before_their_scene() {
    let file = std::env::temp_dir().join(format!("gate-early-{}.json", std::process::id()));
    scenes(|before, after, scene, key| {
        let [mut early, mut right] = [before.clone(), after.clone()];
        for c in [&mut early, &mut right] {
            c.level_mut().defeated.push(key);
            if key == 230 {
                c.journey.story.abbey.fragment = chronicle::Fragment::Ground([0.; 3]);
            }
        }
        assert!(right.valid(), "{key}");
        // These four only lose their words. The others also stopped the save.
        let mute = matches!(scene.room, prague::Room::Place(29 | 60 | 62 | 75));
        assert_eq!(early.valid(), mute, "{key}");
        let back = Campaign::decode(&serde_json::to_vec(&early).unwrap());
        assert!(back.expect("a checkpoint") == right, "{key}");

        // An exact turn holds the journey twice.
        stage(&right).write_turn(&file).unwrap();
        let mut turn: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        for part in ["expedition", "checkpoint"] {
            turn[part]["journey"] = serde_json::to_value(&early.journey).unwrap();
        }
        std::fs::write(&file, turn.to_string()).unwrap();
        let (back, turn) = resume::read_slot(&file).expect("an exact turn");
        assert!(turn.is_some(), "{key}: the turn is lost");
        assert_eq!(back.journey, right.journey, "{key}");
    });
    std::fs::remove_file(file).unwrap();
}

/// A turn saved by an older build can hold them in the middle of such a fight.
#[test]
fn a_fight_can_be_saved_after_it_kills_somebody_who_never_spoke() {
    scenes(|before, _, _, key| {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = stage(before);
        let team = g.team();
        let mut foe = speaker(before, key, [60., 60., 0.]);
        foe.engaged = true;
        foe.f.wounds = foe.f.health();
        g.units.push(foe);
        g.phase = Phase::Player;
        g.finish(&h);
        assert!(g.campaign.level().defeated.contains(&key));
        assert!(g.snapshot().valid(), "{key}");
        assert!(!g.units[team].alive());
    });
}

/// Fire and grenades also kill enemies nobody can see. The body must not stop
/// the saves of the rest of the fight, nor those after it.
#[test]
fn an_enemy_who_dies_unseen_stops_no_save() {
    let mut seen = Vec::new();
    route::play(|c, step| {
        let (Step::Fight(group), prague::Room::Place(n)) = (step, c.journey.room) else {
            return false;
        };
        let open = group.open(c);
        for &key in &open {
            let kind = c.journey.story.resident(n, key).unwrap();
            let hides = matches!(Unit::new(80, key, kind, [0.; 3], 0).shroud(), 2 | 4);
            if !hides || seen.contains(&(n, kind)) {
                continue;
            }
            seen.push((n, kind));
            for other in [None, open.iter().copied().find(|k| *k != key)] {
                let h = Handle(crate::live::Live::new(Default::default()));
                let mut g = stage(c);
                let team = g.team();
                g.map = nav::Map::practice_floor();
                g.units.push(speaker(c, key, [60., 60., 0.]));
                g.units[team].condition.powers.veil = true;
                g.units[team].condition.powers.vanished_once = true;
                // An elder with blood left would stand up again.
                g.units[team].blood = 0;
                if let Some(k) = other {
                    g.units.push(speaker(c, k, [-60., 60., 0.]));
                }
                for u in &mut g.units {
                    u.engaged = true;
                }
                g.round_start();
                g.activate();
                g.units[team].rites_mut().burn = 21;
                g.phase = Phase::Resolve;
                let mut left = 2000;
                // A fight can end in a scene. The next save comes after its last word.
                let talks = |g: &Gate| g.phase == Phase::Explore && g.mid_scene();
                while g.phase != Phase::Defeat && !g.can_save_turn() && !talks(&g) {
                    redraw(&mut g, &h);
                    g.advance(&h, 10_000);
                    left -= 1;
                    let what = format!("{n} {kind:?} beside {other:?}");
                    assert!(left > 0, "{what} goes on for ever: {:?}", g.phase);
                }
                assert!(!g.units[team].alive(), "{n} {kind:?}");
                if other.is_none() {
                    assert_eq!(g.phase, Phase::Explore, "{n} {kind:?}");
                }
                if g.phase != Phase::Defeat && !talks(&g) {
                    let turn = reload(&g, "unseen");
                    turn.unwrap_or_else(|e| panic!("{n} {kind:?} beside {other:?}: {e}"));
                }
            }
        }
        false
    });
    assert!(seen.len() > 4, "{seen:?}");
}

/// The bridge is open from the first night on, so nobody has to see the haven
/// then. Later Serena's scene plays there instead of Wilhem's.
#[test]
fn whoever_first_enters_the_haven_with_serena_can_save_there() {
    let mut c =
        route::play(|c, step| matches!(step, Step::Go(17, _)) && c.journey.story.awaiting_serena())
            .unwrap();
    c.journey.story.haven = false;
    c.journey.story.coffin = false;
    let c = c.enter(prague::Room::Place(17), 0);
    assert!(c.valid());
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut g = stage(&c);
    g.sites.push(growth::sarcophagus());
    g.story.queued = c.journey.story.entry(17);
    assert_eq!(g.story.queued, Some(Cue::SerenaHaven));
    rooms::frame(&mut g, &h, 16);
    assert!(g.snapshot().valid());
    g.visit(&h, 0, prague::Visit::Coffin);
    assert!(g.at_coffin() && g.panel == Panel::Training);
    assert!(g.snapshot().valid(), "beside the sarcophagus");
    // From there the story goes on to Anezka's empty room.
    g.act(&h, Action::AdvanceStory);
    let next = g.reload.take().expect("the next chapter");
    assert!(next.journey.room == prague::Room::Place(20) && next.valid());
}

/// Each enemy of the story, one blow from the end and then beaten.
#[test]
#[ignore = "uses the local game archives"]
fn every_enemy_of_the_story_can_be_saved() {
    let mut rooms: Vec<Campaign> = Vec::new();
    arrivals(|c| {
        let here = |o: &Campaign| o.journey.room == c.journey.room && o.floor == c.floor;
        if !rooms.iter().any(here) {
            rooms.push(c.clone());
        }
    });
    let next = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                while let Some(c) = rooms.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let (room, floor) = (c.journey.room, c.floor);
                    let name = format!("{room:?}-{floor}").replace(['(', ')'], "-");
                    let (mut g, _h) = performance_check::rehearsal(c.clone());
                    let foes = g.team()..g.units.len();
                    let (all, mut early) = (foes.len(), 0);
                    for i in foes {
                        let (key, role, f) = (g.units[i].key, g.units[i].role, g.units[i].f);
                        let check = |g: &Gate, state: &str, fine: bool| {
                            let turn = reload(g, &name);
                            if turn.is_ok() != fine {
                                let e = turn.err().unwrap_or("The save went through.".into());
                                let what = format!("{room:?} {floor} {key} {role:?} {state}: {e}");
                                wrong.lock().unwrap().push(what);
                            }
                        };
                        g.units[i].f.wounds = f.health() - 1;
                        check(&g, "one blow from the end", true);
                        g.units[i].f.wounds = f.health();
                        g.campaign.level_mut().defeated.push(key);
                        // Some fall only after a scene that this walk has not
                        // played. Unlisted, a beaten one must stop the save.
                        let ready = g.campaign.valid();
                        if !ready {
                            g.campaign.level_mut().defeated.pop();
                            early += 1;
                        }
                        check(&g, "beaten", ready);
                        g.campaign.level_mut().defeated.retain(|k| *k != key);
                        g.units[i].f = f;
                    }
                    println!("{room:?} floor {floor}: {all} enemies, {early} before their scene");
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore = "prints the party at every fight of the story"]
fn company_on_the_road() {
    arrivals(|c| {
        let (room, floor) = (c.journey.room, c.floor);
        println!("\n{room:?} floor {floor}, {} XP earned", c.xp());
        for s in sheets(c) {
            println!("  {s}");
        }
    });
}

/// A chapter ends with a file of its own. Without it nobody travels.
#[test]
fn a_write_error_at_the_end_of_a_chapter_keeps_the_company_there() {
    let ready = |c: &mut Campaign, step: &route::Step| {
        c.journey.story.departure.ready && matches!(step, route::Step::Study)
    };
    let mut c = route::play(ready)
        .unwrap()
        .enter(prague::Room::Place(12), 1);
    c.journey.story.departure.farewell = true;
    assert!(c.valid());
    let dir = std::env::temp_dir().join(format!("gate-chapter-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut g = Gate::new(5, c, Some(dir.clone()));
    let mut hero = Unit::new(1, 0, Kind::Christof, [0.; 3], 0);
    hero.f = Gate::equipped_fighter(&g.campaign, 0);
    g.units.push(hero);
    let file = dir.join(resume::DEPARTURE);
    std::fs::create_dir(saver::unfinished(&file)).unwrap();
    g.panel = Panel::Departure;
    g.depart();
    assert!(g.reload.is_none());
    let told = "Still in Prague. Departure save failed.";
    assert!(g.note.starts_with(told), "{}", g.note);
    std::fs::remove_dir(saver::unfinished(&file)).unwrap();
    g.panel = Panel::Departure;
    g.depart();
    assert!(g.reload.is_some() && file.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// A foe can fall in the second action it bought with Celerity. Nothing of that
/// may be left when the quiet room is saved.
#[test]
fn a_foe_who_falls_in_its_extra_action_stops_no_save() {
    let hounds = rooms::ENCOUNTERS.iter().find(|e| e.id == "hounds").unwrap();
    let c = campaign(hounds);
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut g = stage(&c);
    g.map = nav::Map::practice_floor();
    let foe = g.team();
    g.units.push(speaker(&c, 43, [38., 0., 0.]));
    for u in &mut g.units {
        u.engaged = true;
    }
    g.round_start();
    g.activate();
    let u = &mut g.units[foe];
    u.condition.powers.late = true;
    (u.f.wounds, u.blood) = (u.f.health(), 0);
    g.phase = Phase::Resolve;
    g.finish(&h);
    assert_eq!(g.phase, Phase::Explore);
    reload(&g, "late").unwrap();
}

/// Whoever gets away while a blow of the same instant still has to land is gone
/// all the same, and the turn can be saved.
#[test]
fn a_runner_who_gets_away_in_a_tie_stops_no_save() {
    use chronicle::Resident::*;
    let mut away = 0;
    route::play(|c, step| {
        let (Step::Fight(group), prague::Room::Place(n)) = (step, c.journey.room) else {
            return false;
        };
        let open = group.open(c);
        let runs = |k: usize| {
            let kind = c.journey.story.resident(n, k).unwrap();
            let Kind::Resident(r) = kind else {
                return false;
            };
            [
                Buried, Magus, Apprentice, Stalker, Whisper, Cultist, SewerGun,
            ]
            .contains(&r)
        };
        let Some(key) = open.iter().copied().find(|&k| runs(k)) else {
            return false;
        };
        let Some(other) = open.iter().copied().find(|&k| k != key) else {
            return false;
        };
        for seed in 1..=10 {
            let h = Handle(crate::live::Live::new(Default::default()));
            let mut g = stage(c);
            let team = g.team();
            g.map = nav::Map::practice_floor();
            g.units.push(speaker(c, key, [-38., 0., 0.]));
            g.units.push(speaker(c, other, [0., 38., 0.]));
            for u in &mut g.units {
                u.engaged = true;
            }
            g.target = Some(team);
            g.blood_bar();
            g.round_start();
            g.activate();
            // The second turn of its run. Christof strikes at the same instant.
            (g.rng, g.round, g.turn, g.remaining) = (seed * 7919, 3, 0, 200.);
            let rest = (1..g.units.len()).filter(|&i| i != team);
            g.order = [HERO, team].into_iter().chain(rest).collect();
            for (i, u) in g.units.iter_mut().enumerate() {
                u.acted = i != HERO && i != team;
                (u.score, u.rating) = if u.acted { (3, 3) } else { (15, 9) };
            }
            let runner = &mut g.units[team].condition;
            runner.nerve.broke = Some((3, nerve::Way::Run));
            (runner.nerve.shock, runner.nerve.ran) = (9, 1);
            runner.intent = instinct::Intent::Flee;
            g.units[team + 1].condition.intent = instinct::Intent::Press;
            redraw(&mut g, &h);
            g.phase = Phase::Player;
            g.attack(&h, Attack::Strike);
            for _ in 0..400 {
                redraw(&mut g, &h);
                let over = g.units[team].acted || !g.units[team].alive() || g.round > 3;
                if g.phase == Phase::Defeat || over && g.can_save_turn() {
                    break;
                }
                match g.phase {
                    Phase::Player if g.ready() => g.end_turn(),
                    Phase::React if g.ready() => g.act(&h, Action::End),
                    _ => g.advance(&h, 10_000),
                }
            }
            if g.units[team].condition.nerve.gone.is_some() && g.can_save_turn() {
                assert!(!g.units[team].alive(), "stands in the fight again");
                reload(&g, "runner").unwrap();
                away += 1;
            }
        }
        away > 20
    });
    assert!(away > 20, "{away}");
}

/// Too much to carry, the divisor of the stride and the metres in a turn: as
/// this fighter feels them now, and as they are after a load.
fn burden(g: &Gate, i: usize) -> [(bool, u8, f32); 2] {
    let u = &g.units[i];
    let loaded = Gate::equipped_fighter(&g.campaign.sheet(i), u.f.wounds);
    [u.f, loaded].map(|f| (f.mods.overburdened, f.mods.speed_divisor, f.movement()))
}

/// Christof can carry this pack and nothing more.
fn just_full(c: &mut Campaign) {
    let room = c.capacity().saturating_sub(c.bag.weight_tenths());
    c.bag.add(Item::Arrow, room as u16);
}

#[test]
fn loot_and_finds_weigh_on_the_finder_at_once() {
    let mut heavy = 0;
    route::play(|c, step| {
        let Step::Fight(group) = step else {
            return false;
        };
        let prague::Room::Place(n) = c.journey.room else {
            return false;
        };
        let open = group.open(c);
        if open.is_empty() {
            return false;
        }
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut c = c.clone();
        arrive(&mut c);
        just_full(&mut c);
        let mut g = stage(&c);
        for (k, &key) in open.iter().enumerate() {
            let mut foe = speaker(&c, key, [60., 60., 0.]);
            foe.id += k as i32;
            foe.engaged = true;
            (foe.f.wounds, foe.blood) = (foe.f.health(), 0);
            g.units.push(foe);
        }
        g.phase = Phase::Player;
        g.finish(&h);
        assert_eq!(g.phase, Phase::Explore, "{n}");
        let [felt, loaded] = burden(&g, 0);
        assert_eq!(felt, loaded, "{n}");
        heavy += usize::from(felt.0);

        // A bottle that stood in the same room.
        let mut g = stage(&c);
        let find = prague::Visit::Event(9_999);
        g.sites.push(crate::gate::Site {
            stand: None,
            container: false,
            key: 9_999,
            id: 99,
            at: [0.; 3],
            cell: 0,
            kind: crate::gate::SiteKind::Prague(find),
            name: "Vitae",
            loot: vec![],
            used: false,
        });
        assert!(!burden(&g, 0)[0].0);
        g.visit(&h, 0, find);
        assert!(g.sites[0].used);
        assert!(burden(&g, 0).iter().all(|b| b.0), "{n}");
        false
    });
    assert!(heavy > 20, "{heavy}");
}

#[test]
fn a_gift_weighs_on_the_companion_at_once() {
    use bench::Edit::{Give, Hand, Select};
    let c = route::play(|c, _| c.party.index(Person::Wilhem).is_some()).unwrap();
    for armoury in [false, true] {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = stage(&c);
        g.phase = Phase::Explore;
        for k in 0..9 {
            let p = inventory::Piece::roll(Item::Mail, inventory::District::Prague, 77_000 + k);
            g.campaign.bag.add(p.item, 1);
            g.campaign.bag.pieces.0.push(p);
            if armoury {
                g.open_bench(None);
                for e in [Select(p.mark), Give(p.mark), Hand(p.mark, Person::Wilhem)] {
                    g.edit_bench(&h, e);
                }
            } else {
                g.transfer(&h, Person::Wilhem, p.item);
            }
            let [felt, loaded] = burden(&g, 1);
            assert_eq!(felt, loaded, "{k} mail, armoury {armoury}: {}", g.note);
            if felt.0 {
                break;
            }
        }
        assert!(burden(&g, 1)[0].0, "armoury {armoury}: {}", g.note);
    }
}

/// A read attack and a fade can wait for several rounds, in a save too.
#[test]
fn a_waiting_fade_and_a_read_attack_can_be_saved() {
    let mut c = story(|c| c.journey.room == prague::Room::Place(36) && c.party.size() > 1);
    arrive(&mut c);
    let mut g = stage(&c);
    let foe = g.team();
    let kind = Some(Kind::Resident(Resident::Stalker));
    let key = (0..512).find(|k| c.journey.story.resident(36, *k) == kind);
    g.units.push(speaker(&c, key.unwrap(), [60., 60., 0.]));
    for u in &mut g.units {
        u.engaged = true;
    }
    g.target = Some(foe);
    g.blood_bar();
    g.round_start();
    (g.order, g.phase) = ((0..=foe).collect(), Phase::Player);
    g.units[foe].thought_mut().memory = 2;
    for u in &mut g.units[..foe] {
        let m = u.thought_mut();
        (m.fade, m.faded_by) = (1, Some(Person::Wilhem));
    }
    for _ in 0..3 {
        for u in &mut g.units {
            u.condition.powers.next_round();
        }
        let turn = reload(&g, "faded").unwrap();
        let mind = |i: usize| {
            let now = turn["actors"][i]["condition"].clone();
            let c: Condition = serde_json::from_value(now).unwrap();
            c.powers.magic.mind
        };
        assert_eq!(mind(foe).memory, 2);
        for i in 0..foe {
            assert_eq!(&mind(i), g.units[i].thought());
            assert_eq!(mind(i).fade, 1);
        }
    }
}

/// Three act at the same instant. Christof has struck, a foe runs from the
/// fight, and the companion is up before the blow lands.
#[test]
fn a_companion_can_save_between_a_runner_and_the_end_of_the_tie() {
    let mut c = story(|c| c.journey.room == prague::Room::Place(36) && c.party.size() > 1);
    arrive(&mut c);
    let kind = Some(Kind::Resident(Resident::Stalker));
    let stalkers = |k: &usize| c.journey.story.resident(36, *k) == kind;
    let keys: Vec<usize> = (0..512).filter(stalkers).take(2).collect();
    for way in [nerve::Way::Run, nerve::Way::Yield] {
        let h = Handle(crate::live::Live::new(Default::default()));
        let mut g = stage(&c);
        g.map = nav::Map::practice_floor();
        let (who, other) = (g.team(), g.team() + 1);
        g.units.push(speaker(&c, keys[0], [200., 100., 0.]));
        g.units.push(speaker(&c, keys[1], [20., -70., 0.]));
        for u in &mut g.units {
            u.engaged = true;
        }
        g.target = Some(other);
        g.blood_bar();
        g.round_start();
        for (i, u) in g.units.iter_mut().enumerate() {
            u.acted = false;
            (u.score, u.rating) = if i == other { (3, 3) } else { (25, 6) };
        }
        g.order = vec![HERO, who, 1];
        g.order.extend(2..g.team());
        g.order.push(other);
        g.units[HERO].acted = true;
        g.rules.effects.push(tactics::Effect {
            reeled: false,
            follow: false,
            who: HERO,
            to: other,
            kind: Attack::Strike,
            s: Default::default(),
        });
        let xp = g.campaign.xp();
        g.turn = 1;
        g.leave(&h, who, way);
        assert_eq!((g.phase, g.turn), (Phase::Player, 2), "{}", g.note);
        assert!(!g.rules.effects.is_empty() && !g.units[who].alive());
        assert!(!g.campaign.level().defeated.contains(&keys[0]));
        let turn = reload(&g, "tied-three").unwrap();
        assert_eq!(turn["actors"][who]["key"], keys[0]);
        let effects = std::mem::take(&mut g.rules.effects);
        assert!(reload(&g, "tied-three").is_err(), "nothing is pending");
        g.rules.effects = effects;
        // The end of the tie settles it, once.
        for _ in 0..200 {
            redraw(&mut g, &h);
            if g.phase == Phase::Defeat || g.campaign.level().defeated.contains(&keys[0]) {
                break;
            }
            match g.phase {
                Phase::Player if g.ready() => g.end_turn(),
                _ => g.advance(&h, 10_000),
            }
        }
        let level = g.campaign.level();
        let times = |l: &[usize]| l.iter().filter(|&&k| k == keys[0]).count();
        assert_eq!((times(&level.defeated), times(&level.left)), (1, 1));
        let paid = g.campaign.xp();
        assert!(paid > xp, "{xp} {paid}");
        g.finish(&h);
        assert_eq!(g.campaign.xp(), paid, "paid once");
    }
}
