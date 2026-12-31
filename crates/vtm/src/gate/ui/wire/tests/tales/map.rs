//! The map with the real hand.
use super::*;
use crate::gate::{
    story::notes::MarkKind,
    ui::windows::parts::map::{State as Plan, row_below},
};

const SURFACE: Id = Id::Button(Button::Other(6700));
const NEARER: Id = Id::Button(Button::Other(6701));
const FARTHER: Id = Id::Button(Button::Other(6702));
const CENTRE: Id = Id::Button(Button::Other(6703));
const NAMES: Id = Id::Button(Button::Other(6704));
const SIGNS: Id = Id::Button(Button::Other(6705));
const MARKING: Id = Id::Button(Button::Other(6706));
const UNSEEN: &str = "Nobody has seen this place yet.";

pub(super) fn map(t: &Table) -> &Plan {
    &t.g.ui.screen.windows.map
}
fn charted(name: &str, seen: bool) -> Table {
    let mut t = table(name);
    if seen {
        see_all(&mut t);
    }
    t.key(Dik::M);
    t.wait(900);
    t
}
fn scale(t: &Table) -> f32 {
    map(t).test_view().expect("a view").scale
}
fn centre(t: &Table) -> [f32; 2] {
    map(t).test_view().expect("a view").centre
}
/// A pixel of the plan that nothing covers, on floor that was seen or not.
fn floor(t: &Table, seen: bool) -> Point {
    let [x, y, w, h] = map(t).test_plan();
    let mut points = (8..32).flat_map(|i| (8..32).map(move |j| (i, j)));
    let at = points.find_map(|(i, j)| {
        let p = [x + w * i as f32 / 40., y + h * j as f32 / 40.];
        let place = map(t).test_place(&t.g, p)?;
        let ground = t.g.map_ground(place, 4.).is_some();
        (t.at(p) == SURFACE && ground == seen).then_some(p)
    });
    at.expect("such a place on the plan")
}
fn rows(t: &Table) -> Vec<String> {
    let menu = t.g.ui.menu.as_ref().expect("a menu");
    menu.rows.iter().map(|r| r.text.clone()).collect()
}
fn pick(t: &mut Table, text: &str) {
    let n = rows(t).iter().position(|r| r == text).expect("that row");
    t.click(Id::Menu(0, n as u8));
    t.wait(300);
}
fn right_click(t: &mut Table, at: Point) {
    t.to(at);
    t.push(RIGHT);
    t.wait(200);
}
fn double_click(t: &mut Table, at: Point) {
    t.to(at);
    t.push(LEFT);
    t.push(LEFT);
    t.wait(400);
}
fn marks(t: &Table) -> Vec<(String, MarkKind)> {
    let name = t.g.campaign.scene().0.to_ascii_lowercase();
    let marks = t.g.campaign.notes.marks(name.trim_end_matches(".nil"));
    marks.iter().map(|m| (m.name.clone(), m.kind)).collect()
}

#[test]
fn m_opens_the_map_and_esc_or_m_closes_it() {
    let mut t = table("world");
    t.key(Dik::M);
    t.wait(300);
    assert!(t.g.ui.windows.open(Win::Map));
    assert!(there(&t, SURFACE));
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert!(!t.g.ui.windows.open(Win::Map));
    t.key(Dik::M);
    t.wait(300);
    t.key(Dik::M);
    t.wait(300);
    assert!(!t.g.ui.windows.open(Win::Map));
}

#[test]
fn the_picture_is_made_once_and_kept() {
    let mut t = charted("world", true);
    t.wait(1500);
    assert!(map(&t).test_drawn());
    t.key(Dik::M);
    t.wait(300);
    t.key(Dik::M);
    assert!(map(&t).test_drawn(), "nothing to wait for the second time");
}

#[test]
fn the_wheel_zooms_at_the_pointer() {
    let mut t = charted("world", true);
    // As near as it goes: the level is larger than the window both ways.
    for _ in 0..12 {
        t.click(NEARER);
    }
    let at = floor(&t, true);
    t.to(at);
    // Back, so that there is room to come nearer again.
    t.wheel(-1.);
    t.wait(100);
    let (before, was) = (scale(&t), map(&t).test_place(&t.g, at).unwrap());
    t.wheel(2.);
    t.wait(100);
    let near = scale(&t);
    assert!(near > before);
    let now = map(&t).test_place(&t.g, at).unwrap();
    // This level is narrower than the window: from west to east it stays in
    // the middle, from south to north it stays under the pointer.
    let off = (now[1] - was[1]).abs() * scale(&t);
    assert!(off < 3., "{was:?} {now:?}");
    t.wheel(-2.);
    t.wait(100);
    assert!(scale(&t) < near);
}

#[test]
fn a_drag_moves_the_look_and_chooses_nothing() {
    let mut t = charted("world", true);
    for _ in 0..3 {
        t.click(NEARER);
    }
    let at = floor(&t, true);
    let was = centre(&t);
    t.to(at);
    t.button(LEFT, true);
    t.frame();
    t.to([at[0] + 90., at[1] + 60.]);
    t.frame();
    t.frame();
    t.button(LEFT, false);
    t.wait(400);
    let now = centre(&t);
    assert!((now[0] - was[0]).hypot(now[1] - was[1]) > 1., "{was:?}");
    assert!(!map(&t).test_chosen());
    assert!(t.g.walk.is_none());
}

#[test]
fn the_zoom_buttons_stop_at_both_ends_and_say_so() {
    let mut t = charted("world", true);
    for _ in 0..20 {
        t.click(FARTHER);
    }
    let far = scale(&t);
    t.to([4., 4.]);
    t.frame();
    t.rest(FARTHER);
    assert!(t.tip(), "the grey button says why");
    for _ in 0..30 {
        t.click(NEARER);
    }
    assert!(scale(&t) > far);
    let near = scale(&t);
    t.click(NEARER);
    assert_eq!(scale(&t), near);
    // Back to where the hero stands.
    let at = floor(&t, true);
    t.to(at);
    t.button(LEFT, true);
    t.frame();
    t.to([at[0] + 200., at[1]]);
    t.frame();
    t.frame();
    t.button(LEFT, false);
    t.wait(300);
    let [x, y, _] = t.g.units[0].at;
    let off = |t: &Table| (centre(t)[0] - x).hypot(centre(t)[1] - y);
    let away = off(&t);
    t.click(CENTRE);
    t.wait(600);
    // The hero may stand at the edge of the level, which the look keeps to.
    assert!(off(&t) < away, "{} {away}", off(&t));
}

#[test]
fn names_and_marks_can_be_hidden() {
    let mut t = charted("world", true);
    assert_eq!(map(&t).test_switches(), [true, true]);
    t.click(NAMES);
    t.click(SIGNS);
    assert_eq!(map(&t).test_switches(), [false, false]);
    t.click(NAMES);
    assert_eq!(map(&t).test_switches(), [true, false]);
}

#[test]
fn a_mark_is_set_with_its_name_and_esc_takes_one_step() {
    let mut t = charted("world", true);
    t.click(MARKING);
    assert!(map(&t).test_setting());
    t.key(Dik::ESCAPE);
    t.wait(100);
    assert!(!map(&t).test_setting());
    assert!(t.g.ui.windows.open(Win::Map), "Esc ended only the mode");
    t.click(MARKING);
    let at = floor(&t, true);
    t.to(at);
    t.push(LEFT);
    t.wait(300);
    assert!(t.g.ui.ask.is_some(), "the name is asked at once");
    assert!(marks(&t).is_empty());
    t.key(Dik::RETURN);
    t.wait(300);
    assert_eq!(marks(&t), [("Mark 1".to_owned(), MarkKind::Note)]);
    assert!(map(&t).test_places().iter().any(|p| p.0 == "Mark 1" && p.1));
    t.key(Dik::ESCAPE);
    t.wait(300);
    assert!(!t.g.ui.windows.open(Win::Map));
}

#[test]
fn the_right_button_on_the_ground_offers_walk_mark_and_ping() {
    let mut t = charted("world", true);
    let at = floor(&t, true);
    right_click(&mut t, at);
    assert_eq!(rows(&t), ["Walk there", "Set a mark here", "Ping here"]);
    pick(&mut t, "Ping here");
    assert!(t.g.hud.ping.is_some());
    right_click(&mut t, at);
    pick(&mut t, "Set a mark here");
    assert!(t.g.ui.ask.is_some());
    t.key(Dik::ESCAPE);
    t.wait(200);
    assert!(t.g.ui.ask.is_none() && t.g.ui.windows.open(Win::Map));
    assert!(marks(&t).is_empty());
}

#[test]
fn a_mark_is_renamed_changed_and_removed() {
    let mut t = table("world");
    see_all(&mut t);
    let at = t.g.units[0].at;
    t.g.mark_place(at, "Door", MarkKind::Note).unwrap();
    t.key(Dik::M);
    t.wait(900);
    let n = map(&t).test_places().iter().position(|p| p.1).unwrap();
    let row = Id::Row(List::Places, n as u32);
    t.menu(row);
    let all = rows(&t);
    assert!(all.contains(&"Walk there".to_owned()), "{all:?}");
    pick(&mut t, "Rename");
    assert!(t.g.ui.ask.is_some());
    t.key(Dik::ESCAPE);
    t.wait(200);
    t.menu(row);
    let other = MarkKind::ALL.into_iter().find(|&k| k != MarkKind::Note);
    let other = other.unwrap();
    pick(&mut t, other.name());
    assert_eq!(marks(&t), [("Door".to_owned(), other)]);
    t.menu(row);
    pick(&mut t, "Remove");
    assert!(marks(&t).is_empty());
}

#[test]
fn a_row_of_the_list_brings_its_place_into_view() {
    let mut t = table("world");
    see_all(&mut t);
    let [x, y, z] = t.g.units[0].at;
    t.g.mark_place([x + 150., y + 90., z], "Far corner", MarkKind::Note)
        .unwrap();
    t.key(Dik::M);
    t.wait(900);
    for _ in 0..4 {
        t.click(NEARER);
    }
    let n = map(&t).test_places().iter().position(|p| p.1).unwrap();
    let far = |t: &Table| (centre(t)[0] - x - 150.).hypot(centre(t)[1] - y - 90.);
    let was = far(&t);
    t.click(Id::Row(List::Places, n as u32));
    t.wait(600);
    assert!(map(&t).test_chosen());
    assert!(far(&t) <= was, "{was} {}", far(&t));
    assert!(t.g.walk.is_none());
}

#[test]
fn the_list_stands_in_the_order_the_wheel_expects() {
    let mut t = table("world");
    see_all(&mut t);
    let [x, y, z] = t.g.units[0].at;
    for (step, name) in [(60., "Near corner"), (150., "Far corner")] {
        t.g.mark_place([x + step, y + step, z], name, MarkKind::Note)
            .unwrap();
    }
    t.key(Dik::M);
    t.wait(900);
    let mut rows: Vec<(f32, u32)> =
        t.g.ui
            .spots
            .iter()
            .filter_map(|s| match s.id {
                Id::Row(List::Places, n) => Some((s.rect[1], n)),
                _ => None,
            })
            .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(rows.len() > 1, "{rows:?}");
    for pair in rows.windows(2) {
        let (above, under) = (pair[0].1, pair[1].1);
        assert!(row_below(&t.g, above, under), "{rows:?}");
        assert!(!row_below(&t.g, under, above), "{rows:?}");
    }
}

#[test]
fn a_row_never_moves_below_the_pointer() {
    let mut t = table("world");
    see_all(&mut t);
    let [x, y, z] = t.g.units[0].at;
    t.key(Dik::M);
    t.wait(900);
    let names = |t: &Table| -> Vec<String> {
        let all = map(t).test_places();
        all.into_iter().filter(|p| !p.1).map(|p| p.0).collect()
    };
    let was = names(&t);
    assert!(was.len() > 2, "{was:?}");
    // Away from the first place: by distance the list would turn round.
    let away = t.g.sites.iter().map(|s| s.at);
    let away = away.max_by(|a, b| {
        (a[0] - x)
            .hypot(a[1] - y)
            .total_cmp(&(b[0] - x).hypot(b[1] - y))
    });
    t.g.units[0].at = away.unwrap_or([x + 400., y, z]);
    t.wait(600);
    let now = names(&t);
    let kept: Vec<_> = now.iter().filter(|n| was.contains(n)).collect();
    let old: Vec<_> = was.iter().filter(|n| now.contains(n)).collect();
    assert_eq!(kept, old);
}

#[test]
fn two_clicks_on_two_places_are_no_double_click() {
    let mut t = charted("world", true);
    let all = map(&t).test_places().len();
    assert!(all > 2);
    let rows = t.g.ui.spots.iter().filter_map(|s| match s.id {
        Id::Row(List::Places, n) => Some(n),
        _ => None,
    });
    let row = { rows }.next().expect("a place in the list");
    let a = t.middle(Id::Row(List::Places, row));
    let other = usize::from(row == 0);
    t.to(a);
    t.push(LEFT);
    // Another place comes under the hand, as after a turn of the wheel.
    t.to([a[0], a[1] + 2.]);
    t.g.ui.screen.windows.map.test_swap(row as usize, other);
    t.push(LEFT);
    t.wait(300);
    assert!(t.g.walk.is_none() && t.g.ui.windows.open(Win::Map));
    assert!(map(&t).test_chosen());
}

#[test]
fn a_foe_on_the_map_tells_his_health_and_the_way() {
    let mut t = charted("world fight", true);
    let foe = t.g.units[t.g.team()].name().to_owned();
    let n = map(&t).test_places().iter().position(|p| p.0 == foe);
    t.rest(Id::Button(Button::Other(6800 + n.expect("a foe") as u16)));
    let tip = t.g.with_ui(|ui, game| ui.tip(ui.wire.now, game));
    let tip = format!("{:?}", tip.expect("a tooltip"));
    let life = crate::gate::ui::view::bits::Life::of(&t.g.units[t.g.team()]);
    assert!(tip.contains(&life.text) && tip.contains("m away"), "{tip}");
}

#[test]
fn a_double_click_walks_there() {
    let mut t = charted("world", true);
    let at = floor(&t, true);
    t.to(at);
    t.push(LEFT);
    t.wait(400);
    assert!(map(&t).test_chosen() && map(&t).test_way());
    assert!(t.g.walk.is_none(), "one click only chooses");
    double_click(&mut t, at);
    assert!(t.g.walk.is_some(), "{}", t.g.note);
}

#[test]
fn in_a_fight_the_map_shows_the_way_but_nobody_sets_out() {
    let mut t = charted("world fight", true);
    let at = floor(&t, true);
    t.to(at);
    t.push(LEFT);
    t.wait(400);
    assert!(map(&t).test_way());
    double_click(&mut t, at);
    assert!(t.g.walk.is_none());
    assert_eq!(t.g.note, "Not during a fight.");
}

#[test]
fn ground_that_nobody_has_seen_says_why() {
    let mut t = charted("world", false);
    let at = floor(&t, false);
    right_click(&mut t, at);
    assert_eq!(rows(&t), ["Walk there", "Set a mark here"]);
    let menu = t.g.ui.menu.as_ref().unwrap();
    let short = UNSEEN.strip_suffix('.');
    assert!(menu.rows.iter().all(|r| r.off.as_deref() == short));
    t.key(Dik::ESCAPE);
    t.wait(200);
    double_click(&mut t, at);
    assert_eq!(t.g.note, UNSEEN);
    assert!(t.g.walk.is_none());
}

#[test]
fn alt_and_the_right_button_ping_without_a_menu() {
    let mut t = charted("world", true);
    let at = floor(&t, true);
    t.to(at);
    let alt = Injection::Key {
        dik: Dik::LMENU,
        down: true,
    };
    t.input.inject(alt, t.now);
    t.frame();
    t.push(RIGHT);
    t.wait(200);
    let alt = Injection::Key {
        dik: Dik::LMENU,
        down: false,
    };
    t.input.inject(alt, t.now);
    t.frame();
    assert!(t.g.ui.menu.is_none());
    assert!(t.g.hud.ping.is_some());
}

#[test]
fn a_low_window_keeps_the_places_and_the_switches_in_the_list() {
    let mut t = Table::shaped("world", Fill::Full, ((1920, 1080), 200), |_| {});
    units_hand(&mut t);
    t.g.ui.wire.probe = None;
    see_all(&mut t);
    t.key(Dik::M);
    t.wait(900);
    let place = |t: &Table| {
        let spots = &t.g.ui.spots;
        spots
            .iter()
            .any(|s| matches!(s.id, Id::Row(List::Places, _)))
    };
    assert!(place(&t), "a place is in sight");
    let [x, y, w, h] = map(&t).test_plan();
    t.to([x + w + 120., y + h / 2.]);
    t.wheel(-20.);
    t.wait(400);
    assert!(map(&t).test_switches()[0]);
    t.click(NAMES);
    assert!(!map(&t).test_switches()[0]);
    assert!(there(&t, MARKING));
}

/// The ways are asked one after the other while the hero stands still, and all
/// at once when he has moved.
#[test]
fn every_way_has_its_right_length() {
    let mut t = charted("world", true);
    let right = |t: &mut Table| {
        let told = map(t).test_ways();
        assert!(!told.is_empty(), "places on the map");
        for (to, far) in told {
            assert_eq!(far, t.g.map_path(to).map(|w| w.1), "{to:?}");
        }
    };
    right(&mut t);
    t.wait(1000);
    right(&mut t);
    let [x, y, z] = t.g.units[0].at;
    t.g.units[0].at = [x + 70., y + 20., z];
    t.frame();
    right(&mut t);
}

/// What have I not seen here? The list says it, and a double click goes on.
#[test]
fn a_way_not_seen_yet_is_listed_and_can_be_walked() {
    let mut t = table("world");
    t.g.map = crate::gate::nav::Map::rooms(
        &[(-600., 600., 400.), (600., 2400., 400.)],
        &[(0, 1, 600., 100.)],
    );
    (t.g.map.min, t.g.map.max) = ([-600., -400., 0.], [2400., 400., 0.]);
    t.g.sites.clear();
    for u in &mut t.g.units {
        u.at = [0., 0., 0.];
    }
    let level = t.g.campaign.scene().0.to_ascii_lowercase();
    let level = level.trim_end_matches(".nil").to_owned();
    t.g.campaign.notes.see(&level, 0);
    t.key(Dik::M);
    t.wait(900);
    let all = map(&t).test_places();
    let n = all.iter().position(|p| p.0 == "Way to the east");
    let row = Id::Row(List::Places, n.expect("a way") as u32);
    let at = t.middle(row);
    double_click(&mut t, at);
    assert!(t.g.walk.is_some(), "{}", t.g.note);
    // Somebody saw the second room: nothing is left.
    t.g.campaign.notes.see(&level, 1);
    t.wait(600);
    let all = map(&t).test_places();
    assert!(all.iter().all(|p| !p.0.starts_with("Way to")), "{all:?}");
}
