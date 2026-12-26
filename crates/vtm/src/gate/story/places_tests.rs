use super::super::super::ui::check::stage::{AWAY, Fill, Stage, scene};
use super::*;
use crate::gate::story::quickest;

/// Two rooms with an opening between them, and a third one without a way in.
fn level() -> Gate {
    let (mut g, _) = scene(Fill::Plain);
    g.map = nav::Map::rooms(
        &[
            (-300., 300., 300.),
            (300., 900., 300.),
            (1000., 1600., 300.),
        ],
        &[(0, 1, 300., 55.)],
    );
    (g.map.min, g.map.max) = ([-300., -300., 0.], [1600., 300., 0.]);
    g.phase = Phase::Explore;
    g.sites.clear();
    for u in &mut g.units {
        u.at = [0., 0., 0.];
        u.engaged = false;
    }
    let site = |key, cell, x, name, kind| Site {
        stand: None,
        container: kind == SiteKind::Loot,
        key,
        id: key as i32,
        at: [x, 50., 0.],
        cell,
        kind,
        name,
        loot: vec![],
        used: false,
    };
    g.sites.push(site(30, 0, 100., "Chest", SiteKind::Loot));
    g.sites[0].loot = vec![(Item::Silver, 40), (Item::Flask, 1)];
    g.sites
        .push(site(31, 1, 600., "Mine lift", SiteKind::Lever));
    g.sites
        .push(site(32, 2, 1300., "Old lever", SiteKind::Lever));
    g.hud.views.visible = vec![false; g.units.len()];
    g
}
/// Look round without a world: the closure says what is in the way.
fn look(g: &mut Gate, frames: usize, sight: impl Fn(Pos) -> bool) {
    let mut known = std::mem::take(&mut g.known);
    for _ in 0..frames {
        let rays = std::cell::Cell::new(0);
        g.look_with(&mut known, |_, _, b| {
            rays.set(rays.get() + 1);
            sight(b)
        });
        assert!(rays.get() <= 2 * LOOKS);
    }
    g.known = known;
}
fn names(g: &mut Gate) -> Vec<String> {
    let mut v: Vec<_> = g
        .map_places()
        .into_iter()
        .filter(|s| s.sign != Sign::Member)
        .map(|s| s.name)
        .collect();
    v.sort();
    v
}

#[test]
fn story_the_small_map_keeps_the_same_secrets() {
    use crate::gate::ui::view::map::Sign as On;
    let mut g = level();
    g.map.doors.clear();
    // Only the goal may be told before anybody has seen it.
    g.settings.objective = false;
    let signs = |g: &Gate| {
        let v = crate::gate::ui::view::map::view(g, &Default::default());
        let all = v.marks.iter().filter(|m| !m.goal);
        let of = |s| all.clone().filter(|m| m.sign == s).count();
        (of(On::Chest), of(On::Lever), v.seen.count())
    };
    assert_eq!(signs(&g), (0, 0, 0));
    look(&mut g, 3, |_| false);
    assert_eq!(signs(&g), (1, 0, 1));
    look(&mut g, 100, |to| to[0] < 950.);
    g.units[0].at = [250., 0., 0.];
    look(&mut g, 100, |to| to[0] < 950.);
    assert_eq!(signs(&g), (1, 1, 2));
}
#[test]
fn story_the_map_ends_where_the_eyes_ended() {
    let mut g = level();
    look(&mut g, 3, |_| false);
    g.map_measure();
    let f = g.map_frame([600., 600.]);
    let end = f.hi[0];
    assert!(end < 900., "nothing tells of the rooms ahead: {f:?}");
    let v = f.on([0., 0.], 0.);
    assert_eq!(v.centre, [0., 0.], "what is known stands in the middle");
    // Another room comes into view, and the map grows with it.
    g.units[0].at = [50., 0., 0.];
    look(&mut g, 3, |to| to[0] < 950.);
    g.map_measure();
    let f = g.map_frame([600., 600.]);
    assert!(f.hi[0] >= 900. && f.hi[0] < 1000. && f.hi[0] > end);
}
#[test]
fn story_every_place_of_the_story_has_its_sign() {
    let of = |room: u8, key: usize| {
        let all = crate::gate::chronicle::visits(room);
        let (_, _, v, name) = *all.iter().find(|p| p.0 == key).unwrap();
        let s = Site {
            stand: None,
            container: false,
            key,
            id: 0,
            at: [0.; 3],
            cell: 0,
            kind: SiteKind::Prague(v),
            name,
            loot: vec![],
            used: false,
        };
        sign(Room::Place(room), &s)
    };
    assert_eq!(of(54, 43), Sign::Person);
    assert_eq!(of(85, 108), Sign::Person);
    assert_eq!(of(111, 33), Sign::Merchant);
    assert_eq!(of(95, 86), Sign::Chest);
    assert_eq!(of(75, 36), Sign::Thing);
    assert_eq!(of(85, 19), Sign::Exit);
    assert_eq!(of(49, 302), Sign::Lever);
    assert_eq!(of(41, 9), Sign::Door);
    assert_eq!(of(51, 203), Sign::Place);
}
#[test]
fn story_the_map_never_shows_an_unseen_place() {
    let mut g = level();
    assert!(names(&mut g).is_empty());
    assert!(!g.map_places().is_empty(), "the group itself is known");
    look(&mut g, 3, |_| false);
    assert_eq!(names(&mut g), ["Chest"]);
    assert_eq!(g.map_ground([600., 0.], 0.), None);
    assert!(g.map_way([600., 0., 0.]).is_err());
    g.units[0].at = [50., 0., 0.];
    look(&mut g, 3, |to| to[0] < 950.);
    assert_eq!(names(&mut g), ["Chest", "Mine lift"]);
    assert!(g.map_ground([600., 0.], 0.).is_some());
    // Every sign lies on a floor that was seen.
    for s in g.map_places() {
        assert!(g.seen_at(s.at), "{s:?}");
    }
    // The third room is only known after somebody stood in it.
    g.units[0].at = [1300., 0., 0.];
    look(&mut g, 1, |_| false);
    assert_eq!(names(&mut g), ["Chest", "Mine lift", "Old lever"]);
}
#[test]
fn story_an_opened_door_shows_the_next_room_while_the_hero_stands() {
    let mut g = level();
    g.map.doors.push(doors::Leaf {
        key: 1,
        handle: 1,
        access: doors::Access::Switch,
        pivot: false,
        lo: [290., -60., 0.],
        hi: [310., 60., 200.],
        moving: 0,
    });
    assert!(g.map_doors().is_empty());
    look(&mut g, 100, |to| to[0] < 300.);
    let door = g.map_doors()[0];
    assert_eq!((door.from, door.to), ([300., -60., 0.], [300., 60., 0.]));
    assert_eq!((g.map_doors().len(), door.name()), (1, "Locked door"));
    assert!(!g.has_seen(1));
    // Nobody moves and nothing opens: no more looks.
    look(&mut g, 3, |_| panic!("no work"));
    g.map.doors.clear();
    look(&mut g, 3, |to| to[0] < 950.);
    assert!(g.has_seen(1) && !g.has_seen(2));
}
/// A new list comes with every step of 40 units. Rooms without a view must not
/// take all the looks from the one that can be seen.
#[test]
fn story_a_hero_who_runs_still_sees_the_rooms_he_passes() {
    let mut g = level();
    let mut rooms = vec![(-300., 300., 300.), (300., 900., 300.)];
    rooms.extend((0..60).map(|n| (-300. + 9. * n as f32, -291. + 9. * n as f32, 300.)));
    g.map = nav::Map::rooms(&rooms, &[(0, 1, 300., 55.)]);
    for step in 0..12 {
        g.units[0].at = [45. * step as f32 - 290., 0., 0.];
        look(&mut g, 1, |to| to[0] > 300.);
    }
    assert!(g.has_seen(1));
}
#[test]
fn story_another_door_of_the_same_number_is_another_view() {
    let mut g = level();
    let leaf = |handle, x: f32| doors::Leaf {
        key: handle,
        handle,
        access: doors::Access::Switch,
        pivot: false,
        lo: [x - 10., -60., 0.],
        hi: [x + 10., 60., 200.],
        moving: 0,
    };
    g.map.doors = vec![leaf(1, 300.)];
    look(&mut g, 100, |to| to[0] < 300.);
    let way = |g: &mut Gate| {
        g.ways();
        g.known.ways.as_ref().unwrap().1.cost[1] < u32::MAX
    };
    assert!(!g.has_seen(1) && !way(&mut g));
    g.map.doors = vec![leaf(2, 950.)];
    look(&mut g, 100, |to| to[0] < 950.);
    assert!(g.has_seen(1) && way(&mut g));
}
#[test]
fn story_a_goal_who_walks_about_shows_only_while_he_is_in_sight() {
    let mut g = level();
    g.campaign.floor = 3;
    let foe = g.team();
    g.units[foe].kind = Kind::Ahzra;
    look(&mut g, 1, |_| false);
    assert!(matches!(g.objective_target(), Some((Action::Target(i), ..)) if i == foe));
    assert_eq!(g.goal_at().unwrap().at, None);
    assert_eq!(g.page_place(goals::Place::Objective), None);
    assert!(g.map_places().iter().all(|s| !s.goal));
    g.hud.views.visible[foe] = true;
    assert_eq!(g.goal_at().unwrap().at, Some(g.units[foe].at));
    assert!(g.map_places()[0].goal);
}
#[test]
fn story_a_closed_way_names_only_a_lever_that_was_seen() {
    let mut g = level();
    look(&mut g, 1, |_| false);
    g.sites[0].container = false;
    g.map.control_links.insert(0, 1);
    let note = |g: &mut Gate| {
        let all = g.map_places();
        all.into_iter().find(|s| s.name == "Chest").unwrap().note
    };
    assert!(!note(&mut g).unwrap().contains("Mine lift"));
    g.units[0].at = [600., 0., 0.];
    look(&mut g, 1, |_| false);
    assert_eq!(note(&mut g).unwrap(), "Closed. Use this first: Mine lift.");
}
#[test]
fn story_out_of_reach_is_not_locked() {
    let mut g = level();
    look(&mut g, 1, |_| false);
    let chest = |g: &mut Gate| {
        let all = g.map_places();
        all.into_iter().find(|s| s.name == "Chest").unwrap()
    };
    // Nobody walks there during a fight, and still it is open.
    g.phase = Phase::Player;
    g.sites[0].container = false;
    g.sites[0].loot.clear();
    let page = chest(&mut g);
    assert_eq!(page.note.as_deref(), Some("Something to read."));
    assert!(page.walk.is_err() && !page.locked);
    // Something else opens it.
    g.map.control_links.insert(0, 1);
    assert!(chest(&mut g).locked);
}
#[test]
fn story_a_closed_chest_does_not_say_what_it_holds() {
    let mut g = level();
    look(&mut g, 1, |_| false);
    let chest = |g: &mut Gate| {
        g.map_places()
            .into_iter()
            .find(|s| s.sign == Sign::Chest)
            .unwrap()
    };
    let told = format!("{:?}", chest(&mut g));
    for i in [Item::Silver, Item::Flask] {
        assert!(!told.contains(i.name()) && !told.contains(&format!("{i:?}")));
    }
    assert_eq!(chest(&mut g).note, None);
    // A thing the story still hides is no empty chest.
    g.sites[0].used = true;
    assert!(names(&mut g).is_empty());
}
#[test]
fn story_foes_show_only_while_they_are_in_sight() {
    let mut g = level();
    look(&mut g, 1, |_| false);
    let foes = |g: &mut Gate| {
        let all = g.map_places();
        all.iter().filter(|s| s.sign == Sign::Foe).count()
    };
    assert_eq!(foes(&mut g), 0);
    let first = g.team();
    g.hud.views.visible[first] = true;
    assert_eq!(foes(&mut g), 1);
    g.units[first].f.wounds = 99;
    assert_eq!(foes(&mut g), usize::from(g.units[first].alive()));
}
#[test]
fn story_the_map_says_why_nobody_can_walk_there() {
    let mut g = level();
    look(&mut g, 200, |_| true);
    g.units[0].at = [1300., 0., 0.];
    look(&mut g, 1, |_| false);
    g.units[0].at = [0., 0., 0.];
    let walk = |g: &mut Gate, name: &str| {
        let all = g.map_places();
        all.into_iter().find(|s| s.name == name).unwrap().walk
    };
    assert_eq!(walk(&mut g, "Mine lift"), Ok(()));
    assert_eq!(walk(&mut g, "Old lever"), Err("There is no open way."));
    // The same answer as the walk itself.
    let tree = g.map.tree(g.units[0].at);
    for s in g.map_places() {
        let way = g.map.route(&tree, g.units[0].at, s.at);
        assert_eq!(s.walk.is_ok(), way.is_some(), "{}", s.name);
        assert_eq!(g.map_way(s.at).is_ok(), way.is_some());
    }
    assert_eq!(g.map_way([600., 0., 0.]).unwrap().1, 11);
    // Another room, another answer.
    g.units[0].at = [1300., 0., 0.];
    assert!(walk(&mut g, "Mine lift").is_err());
    assert_eq!(walk(&mut g, "Old lever"), Ok(()));
    g.phase = Phase::Player;
    assert_eq!(walk(&mut g, "Old lever"), Err("Not during a fight."));
}
#[test]
fn story_the_walk_leads_to_the_place_where_the_hand_reaches_it() {
    let mut g = level();
    look(&mut g, 200, |_| true);
    let lift = |g: &mut Gate| {
        let all = g.map_places();
        all.into_iter().find(|s| s.name == "Mine lift").unwrap()
    };
    assert_eq!(lift(&mut g).walk, Ok(()));
    // It is used from another room, and nobody gets there.
    g.sites[1].stand = Some([1300., 0., 0.]);
    assert_eq!(lift(&mut g).walk, Err("There is no open way."));
    g.sites[1].stand = Some([250., 0., 0.]);
    let spot = lift(&mut g);
    assert_eq!((spot.walk, spot.stand), (Ok(()), [250., 0., 0.]));
    assert_eq!(g.map_way(spot.stand).unwrap().1, metres(250.));
    // Something else opens it: the game does not set out for it.
    g.map.control_links.insert(1, 0);
    let spot = lift(&mut g);
    assert_eq!(spot.walk, Err("It is still closed."));
    assert!(spot.note.is_some() && spot.action == Some(Action::Site(1)));
    // An empty chest has nothing for a click.
    g.sites[0].used = true;
    let pickup = salvage::Pickup {
        id: "box".into(),
        target: [100., 50., 0.],
        document: None,
        height: 74.,
    };
    g.map.pickups.insert(30, pickup);
    g.campaign.searched.insert("box".into(), Default::default());
    let all = g.map_places();
    let chest = all.iter().find(|s| s.sign == Sign::Chest).unwrap();
    assert_eq!((chest.action, chest.walk), (None, Ok(())));
}
#[test]
fn story_a_click_beside_the_floor_still_finds_it() {
    let mut g = level();
    look(&mut g, 1, |_| false);
    // The first room ends at -300.
    assert_eq!(g.map_ground([-320., 0.], 0.), None);
    let edge = g.map_ground([-320., 0.], 25.).unwrap();
    assert!(
        (edge[0] + 300.).abs() < 1. && edge[1].abs() < 1.,
        "{edge:?}"
    );
    assert_eq!(g.map_ground([-320., 0.], 15.), None);
    // Far beside it there is no ground, and an unseen floor is none either.
    assert_eq!(g.map_ground([1300., 0.], 25.), None);
    assert_eq!(g.map_ground([320., 0.], 25.).unwrap()[0].round(), 300.);
    // The floor right under the pointer wins, then the one at the own height.
    let rooms = [(0., 200., 100.), (0., 200., 100.), (210., 400., 100.)];
    g.map = nav::Map::rooms(&rooms, &[]);
    g.map.faces[1].corners.iter_mut().for_each(|p| p[2] = 200.);
    g.map.faces[1].centre[2] = 200.;
    let level = g.level_name();
    (0..3).for_each(|i| {
        g.campaign.notes.see(&level, i);
    });
    g.units[0].at = [50., 0., 180.];
    assert_eq!(g.map_ground([190., 0.], 25.).unwrap(), [190., 0., 200.]);
    g.units[0].at = [50., 0., 20.];
    assert_eq!(g.map_ground([190., 0.], 25.).unwrap(), [190., 0., 0.]);
    assert_eq!(g.map_ground([211., 0.], 25.).unwrap(), [211., 0., 0.]);
}
#[test]
fn story_own_marks_lie_on_seen_ground_and_are_saved() {
    let mut g = level();
    look(&mut g, 1, |_| false);
    let mut mark = |at| g.mark_place(at, "Back door", MarkKind::Way);
    assert!(mark([600., 0., 0.]).is_err());
    assert_eq!(mark([50., 20., 3.]), Ok(0));
    let text = serde_json::to_string(&g.campaign).unwrap();
    g.campaign = serde_json::from_str(&text).unwrap();
    let all = g.map_places();
    let mark = all.last().unwrap();
    assert_eq!((mark.sign, mark.mark), (Sign::Mark(MarkKind::Way), Some(0)));
    assert_eq!((mark.name.as_str(), mark.at), ("Back door", [50., 20., 0.]));
    assert!(g.change_mark(0, "Cellar", MarkKind::Danger) && g.unmark(0) && !g.unmark(0));
    // What was seen is saved with it.
    assert!(g.has_seen(0) && !g.has_seen(1));
}
#[test]
fn story_the_goal_has_no_place_until_it_was_seen() {
    let mut g = level();
    g.units[0].at = [600., 0., 0.];
    look(&mut g, 1, |_| false);
    let Some(aim) = g.goal_at() else {
        panic!("the first mine has a goal");
    };
    assert_eq!((aim.name, aim.at), ("Chest", None));
    assert_eq!(g.page_place(goals::Place::Objective), None);
    g.units[0].at = [0., 0., 0.];
    look(&mut g, 1, |_| false);
    assert_eq!(g.goal_at().unwrap().at, Some([100., 50., 0.]));
    assert!(g.map_places()[0].goal);
}
#[test]
fn story_the_list_of_places_costs_little() {
    let mut g = level();
    look(&mut g, 200, |_| true);
    for n in 0..60 {
        let mut s = chest(n);
        s.cell = n % 2;
        g.sites.push(s);
    }
    let one = quickest(|| assert!(g.map_places().len() > 60));
    println!("60 places: {one:?} a picture");
    assert!(one < Duration::from_millis(1), "{one:?}");
}
/// The floors of the old map window and of the new sheet, pixel by pixel. Only
/// places count where both are the same all round, because the old window
/// moves every corner to a whole pixel. Returns how many were compared and how
/// many are different.
fn beside_the_old_map(g: &mut Gate, stage: &mut Stage) -> (usize, usize) {
    g.panel = Panel::Map;
    g.display.pixels = (1280, 720);
    g.sites.clear();
    g.map.doors.clear();
    g.hud.views.visible = vec![false; g.units.len()];
    let hero = g.units[0].at;
    g.units.iter_mut().for_each(|u| u.at = hero);
    // The old window repaints what another height has lit a few tiles at a time.
    for _ in 0..15 {
        stage.draw(g, AWAY);
    }
    let img = stage.picture();
    let old = |x: i32, y: i32| {
        let i = y as usize * img.width as usize + x as usize;
        let [r, g, b, a] = img.rgba[4 * i..4 * i + 4].try_into().unwrap();
        u32::from_be_bytes([a, r, g, b])
    };
    let mut seen = super::super::notes::Seen::default();
    (0..g.map.faces.len()).for_each(|i| {
        seen.add(i);
    });
    let (lo, hi) = picture::floor(&g.map);
    let size = picture::wanted(&Frame::new(lo, hi, [684., 482.]), f32::MAX);
    let mut p = Picture::default();
    p.step(&g.map, Some(&seen), hero[2], size, || true);
    let sheet = p.sheet().unwrap();
    let span = [hi[0] - lo[0], hi[1] - lo[1]];
    let (min, max) = (g.map.min, g.map.max);
    let scale = (638. / (max[0] - min[0])).min(445. / (max[1] - min[1]));
    let new = |x: i32, y: i32| {
        let part = [
            0.5 + (x - 451) as f32 / scale / span[0],
            0.5 + (y - 367) as f32 / scale / span[1],
        ];
        let at: [i32; 2] = std::array::from_fn(|k| (part[k] * size[k] as f32).floor() as i32);
        if (0..2).any(|k| at[k] < 0 || at[k] >= size[k] as i32) {
            return 0;
        }
        // The new one has colours of its own: what counts is where floor is.
        sheet.pixels[at[1] as usize * size[0] as usize + at[0] as usize] >> 24
    };
    let one = |f: &dyn Fn(i32, i32) -> u32, x, y| {
        let all = (-1..=1).flat_map(|b| (-1..=1).map(move |a| (a, b)));
        let c = f(x, y);
        all.into_iter()
            .all(|(a, b)| f(x + a, y + b) == c)
            .then_some(c)
    };
    let sign = [
        451 + ((hero[0] - (lo[0] + hi[0]) / 2.) * scale) as i32,
        367 - ((hero[1] - (lo[1] + hi[1]) / 2.) * scale) as i32,
    ];
    let (mut all, mut other) = (0, 0);
    // Every third pixel of every third line, all over the map.
    let columns = |y| (112..790).step_by(3).map(move |x| (x, y));
    for (x, y) in (130..600).step_by(3).flat_map(columns) {
        let near = |[a, b]: [i32; 2], d| (x - a).abs() < d && (y - b).abs() < d;
        if near(sign, 26) || near([451, 143], 16) {
            continue;
        }
        let (Some(a), Some(b)) = (one(&old, x, y), one(&new, x, y)) else {
            continue;
        };
        // Ground outside the level: the old window has its background there.
        let (a, b) = (a != 0xff12_1117, b == 0xff);
        (all, other) = (all + 1, other + usize::from(a != b));
    }
    (all, other)
}
#[test]
fn story_the_map_picture_has_the_floors_of_the_old_map() {
    let mut g = level();
    let mut stage = Stage::bare();
    // Floors over each other, one under water and one a little higher.
    let rooms = [(0., 800.), (400., 1200.), (1000., 1800.), (1700., 2400.)];
    g.map = nav::Map::rooms(&rooms.map(|(a, b)| (a, b, 700.)), &[]);
    for (f, z) in g.map.faces.iter_mut().zip([0., 200., 420., 40.]) {
        f.corners.iter_mut().for_each(|p| p[2] = z);
        f.centre[2] = z;
    }
    g.map.faces[3].locked = true;
    (g.map.min, g.map.max) = ([0., -700., 0.], [2400., 700., 420.]);
    // The old window looks at the height in steps of 24.
    for height in [0., 48., 144., 312.] {
        g.units[0].at = [60., 640., height];
        let (all, other) = beside_the_old_map(&mut g, &mut stage);
        assert!(all > 16_000 && other == 0, "{height}: {other} of {all}");
    }
    let near = |height| picture::near(&g.map, 1, height);
    assert!(near(51.) && !near(50.) && near(349.) && !near(350.));
}
#[test]
#[ignore = "Read campaign levels in VTM_DATA"]
fn story_installed_map_pictures_have_the_colours_of_the_old_map() {
    let data = std::env::var_os("VTM_DATA").unwrap();
    let mut install = vtm_game::world::Install::open(std::path::Path::new(&data)).unwrap();
    let mut stage = Stage::bare();
    let mut g = level();
    let (mut levels, mut worst) = (0, (0., String::new()));
    let (mut every, mut wrong) = (0, 0);
    for file in install.res.list(&install.fs, b"Levels", b"nil") {
        let name = String::from_utf8_lossy(&file).to_ascii_lowercase();
        let Ok(world) = install.developer_start(&file, None, 0) else {
            continue;
        };
        let map = nav::Map::new(&world.level, 1, true);
        let Some(top) = (0..map.faces.len())
            .filter(|&i| !map.faces[i].corners.is_empty())
            .max_by(|&a, &b| map.faces[a].centre[2].total_cmp(&map.faces[b].centre[2]))
        else {
            continue;
        };
        let places = [map.faces[top].centre, map.faces[0].centre];
        g.map = map;
        for at in places {
            g.units[0].at = at;
            let (all, other) = beside_the_old_map(&mut g, &mut stage);
            (every, wrong) = (every + all, wrong + other);
            let part = other as f32 / all.max(1) as f32;
            if part > worst.0 {
                worst = (part, format!("{name} {other} of {all}"));
            }
        }
        levels += 1;
    }
    println!("{levels} levels, {wrong} of {every} pixels differ, worst {worst:?}");
    assert!(levels > 50 && worst.0 < 0.01);
}
fn chest(n: usize) -> Site {
    Site {
        stand: None,
        container: true,
        key: 500 + n,
        id: 500 + n as i32,
        at: [n as f32, 0., 0.],
        cell: 0,
        kind: SiteKind::Loot,
        name: "Chest",
        loot: vec![],
        used: false,
    }
}
