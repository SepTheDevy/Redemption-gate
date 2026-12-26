use super::super::super::{
    carry::{Load, Verdict},
    flow::Order,
    gesture::{Kind, Mods, Touch},
    menu::{Does, Line},
    pick::Picked,
    spot::{Grid, Key, Surface},
    tip::{Cost as Price, Row},
    window::Win,
};
use super::*;
use hotbar::Edit;
use party::Person;
use vitae::Power;

const STRIKE: Tile = Tile::Skill(Plan::Single(Attack::Strike));
const POTENCE: Tile = Tile::Blood(Power::Potence);

fn campaign() -> Campaign {
    let mut c = Campaign::starting(true, false, Level::Standard);
    let mut v = vitae::Vitae::christof(true);
    v.instructed = true;
    v.pool = 9;
    (v.celerity, v.potence) = (2, 2);
    c.journey.vitae = Some(v);
    c
}
/// Alone on the practice floor, the lock open.
fn calm() -> (Gate, Handle, Screen) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut g = Gate::new(47, campaign(), None);
    g.map = nav::Map::practice_floor();
    g.panel = Panel::World;
    let mut hero = Unit::new(1, 1, crate::gate::Kind::Christof, [0.; 3], 0);
    hero.f = Gate::equipped_fighter(&g.campaign, 0);
    hero.person = Some(Person::Christof);
    g.units = vec![hero];
    g.settings.tab = 0;
    g.settings.locked = false;
    g.keys.places = true;
    let mut s = Screen::default();
    settle(&mut g, &mut s, None);
    // The powers' own columns are full.
    g.act(&h, Action::Bar(Edit::Put(Source::Window(POTENCE), 12)));
    (g, h, s)
}
/// The first turn against `foes` enemies near by.
fn fight(foes: usize) -> (Gate, Handle, Screen) {
    let (mut g, h, s) = calm();
    g.hud.views.visible = vec![true; foes + 1];
    g.units[0].engaged = true;
    g.units[0].score = 30;
    for n in 0..foes {
        let role = Resident::Adept;
        let at = [38. + 6. * n as f32, 0., 0.];
        let mut foe = Unit::new(2 + n as i32, 2, crate::gate::Kind::Resident(role), at, 0);
        foe.assign(Role::Resident(role), &g.campaign);
        foe.score = 7;
        foe.engaged = true;
        g.units.push(foe);
    }
    g.phase = Phase::Player;
    g.round = 2;
    g.order = (0..=foes).collect();
    g.target = Some(1);
    (g, h, s)
}
fn see(g: &mut Gate, s: &mut Screen) -> View {
    settle(g, s, None);
    view(g, s)
}
fn place(g: &Gate, tile: Tile) -> u8 {
    let n = g.bar_picture().iter().position(|&t| t == tile);
    n.unwrap_or_else(|| panic!("{tile:?} not in {:?}", g.bar_picture())) as u8
}
fn hand(id: Id, kind: Kind, shift: bool) -> Touch {
    Touch {
        id,
        kind,
        at: [0.; 2],
        mods: Mods {
            shift,
            ..Mods::default()
        },
    }
}
fn click(g: &mut Gate, h: &Handle, s: &mut Screen, id: Id) {
    let t = hand(id, Kind::Click(1), false);
    if let Some(Does::Act(a)) = touch(g, s, &t) {
        g.act(h, a);
    }
    settle(g, s, None);
}
fn find<'a>(rows: &'a [Line], text: &str) -> &'a Line {
    rows.iter().find(|l| l.text == text).unwrap_or_else(|| {
        let all: Vec<_> = rows.iter().map(|l| &l.text).collect();
        panic!("no {text} in {all:?}")
    })
}

#[test]
fn a_cell_shows_what_its_key_presses_with_the_reason_of_the_rule() {
    let (mut g, h, mut s) = fight(1);
    for (acted, tab) in [(false, 0), (true, 0), (false, 1), (false, 2), (true, 5)] {
        g.units[0].acted = acted;
        g.settings.tab = tab;
        let v = see(&mut g, &mut s);
        assert_eq!(v.cells.len(), 28);
        for (n, c) in v.cells.iter().enumerate() {
            assert_eq!(c.tile, g.bar_picture()[n]);
            assert_eq!(c.icon.is_some(), c.tile != Tile::Gap);
            assert_eq!(c.key, g.keys.place_key(n));
            assert!(if n < 12 {
                !c.key.is_empty()
            } else {
                n < COLUMNS || c.key.is_empty()
            });
            if c.tile == Tile::Gap {
                continue;
            }
            assert_eq!(c.off, g.tile_reason(c.tile));
            if let Some(why) = c.off {
                g.note.clear();
                g.act(&h, Action::Bar(Edit::Press(n)));
                assert_eq!(g.note, why, "{:?}", c.tile);
            }
        }
    }
}
#[test]
fn count_mark_variants_and_what_lasts() {
    let (mut g, h, mut s) = fight(1);
    let v = see(&mut g, &mut s);
    let strike = place(&g, STRIKE) as usize;
    assert_eq!(v.cells[strike].mark, Some(Toll::Action));
    assert_eq!(v.cells[strike].count, None);
    assert!(v.cells[strike].variants && !v.cells[strike].aimed);
    let potence = place(&g, POTENCE) as usize;
    assert_eq!(v.cells[potence].mark, Some(Toll::Blood));
    assert!(!v.cells[potence].running);
    // A bow: arrows are scarcer than the action, a missing action comes first.
    let shot = Tile::Skill(Plan::Single(Attack::Shot));
    let n = place(&g, shot) as usize;
    assert_eq!(v.cells[n].mark, Some(Toll::Arrows));
    assert_eq!(
        v.cells[n].count,
        Some(g.campaign.bag.count(Item::Arrow)),
        "the arrows left"
    );
    if g.campaign.bag.count(Item::Arrow) > 0 {
        g.units[0].acted = true;
        assert_eq!(see(&mut g, &mut s).cells[n].mark, Some(Toll::Action));
        g.units[0].acted = false;
    }
    g.act(&h, Action::Bar(Edit::Press(potence)));
    assert!(see(&mut g, &mut s).cells[potence].running);
    g.armed = Some(Attack::Strike);
    let v = see(&mut g, &mut s);
    assert!(v.cells[strike].aimed);
    assert_eq!(s.wants, vec![Price::Action(1)], "the aimed one");
    settle(&mut g, &mut s, Some(Id::Bar(potence as u8)));
    assert_eq!(s.wants, vec![Price::Blood(1)], "the one under the pointer");
}
#[test]
fn every_tab_by_hand_and_by_key() {
    let (mut g, h, mut s) = calm();
    let own = see(&mut g, &mut s);
    let names: Vec<_> = own.tabs.iter().map(|t| t.name).collect();
    assert_eq!(
        names,
        ["All", "Moves", "Defense", "Powers", "Custom", "Items"]
    );
    for n in 1..6 {
        click(&mut g, &h, &mut s, tab(n));
        let v = view(&g, &s);
        let on: Vec<_> = (0..6).filter(|&k| v.tabs[k].on).collect();
        assert_eq!(on, [usize::from(n)]);
        assert!(!v.arranged && v.cells.iter().any(|c| c.icon.is_some()));
        assert_eq!(g.settings.tab, LISTS[usize::from(n)].1);
    }
    // The open tab once more, then the key.
    click(&mut g, &h, &mut s, tab(5));
    assert_eq!(view(&g, &s), own);
    g.act(&h, Action::Tab(old::next_tab(0)));
    assert!(see(&mut g, &mut s).tabs[1].on);
}
#[test]
fn a_filter_shows_what_takes_it_and_leads_back() {
    let (mut g, h, mut s) = fight(1);
    click(&mut g, &h, &mut s, tab(1));
    let before = view(&g, &s);
    s.show = Show::Taking(Toll::Blood);
    let v = see(&mut g, &mut s);
    assert_eq!(v.plate, Some("Blood"));
    assert!(!v.arranged && v.tabs.iter().all(|t| !t.on));
    let shown: Vec<_> = (v.cells.iter().map(|c| c.tile))
        .filter(|&t| t != Tile::Gap)
        .collect();
    assert!(shown.contains(&POTENCE));
    assert!(shown.iter().all(|&t| g.costs(t).contains(&Cost::Blood)));
    // The number key presses what is seen.
    let n = place(&g, POTENCE);
    g.act(&h, Action::Bar(Edit::Press(n.into())));
    assert!(g.power_lit(Power::Potence), "{} {n}", g.note);
    assert!(escape(&g, &mut s));
    assert_eq!(see(&mut g, &mut s), before);
    assert!(!escape(&g, &mut s));
    // The cross, another tab and the key of the tabs end it too.
    for how in 0..3 {
        g.settings.tab = 0;
        settle(&mut g, &mut s, None);
        s.show = Show::Taking(Toll::Arrows);
        settle(&mut g, &mut s, None);
        match how {
            0 => click(&mut g, &h, &mut s, PLATE),
            1 => click(&mut g, &h, &mut s, tab(1)),
            _ => {
                g.act(&h, Action::Tab(1));
                settle(&mut g, &mut s, None);
            }
        }
        assert_eq!(g.campaign.bars.filter, None);
        assert_eq!(g.settings.tab, usize::from(how > 0));
    }
    // The tab that was open below the filter comes back with one click.
    s.show = Show::Taking(Toll::Will);
    settle(&mut g, &mut s, None);
    click(&mut g, &h, &mut s, tab(1));
    assert_eq!((g.settings.tab, s.show), (1, Show::Moves));
}
#[test]
fn lock_plus_and_minus_say_what_they_do() {
    let (mut g, h, mut s) = calm();
    let title = |g: &Gate, id| tip(g, id, false).unwrap().title;
    let text = |g: &Gate, id| format!("{:?}", tip(g, id, false).unwrap().rows);
    assert_eq!(title(&g, LOCK), "Unlocked");
    assert!(text(&g, LOCK).contains("drag the red marks"));
    click(&mut g, &h, &mut s, LOCK);
    assert_eq!(title(&g, LOCK), "Locked");
    assert!(text(&g, LOCK).contains("new things can still be dropped in."));
    let v = view(&g, &s);
    assert!(v.locked && v.plus.off.is_none() && v.minus.off.is_some());
    assert_eq!(title(&g, PLUS), "Add a row (2 of 4)");
    click(&mut g, &h, &mut s, MINUS);
    assert_eq!(view(&g, &s).rows, 2);
    click(&mut g, &h, &mut s, PLUS);
    click(&mut g, &h, &mut s, PLUS);
    click(&mut g, &h, &mut s, PLUS);
    let v = view(&g, &s);
    assert_eq!((v.rows, v.cells.len()), (4, 56));
    assert!(v.plus.off.is_some() && v.minus.off.is_none());
    assert_eq!(title(&g, MINUS), "Take a row away (4 of 4)");
    let why = Row::Reason(v.plus.off.unwrap().into());
    assert!(tip(&g, PLUS, false).unwrap().rows.contains(&why));
    // Things that stand in the rows taken away are counted.
    let far = Edit::Put(Source::Place(0), 55);
    click(&mut g, &h, &mut s, LOCK);
    g.act(&h, Action::Bar(far));
    click(&mut g, &h, &mut s, MINUS);
    click(&mut g, &h, &mut s, MINUS);
    assert_eq!(view(&g, &s).waiting, 1);
    assert!(text(&g, PLUS).contains("1 more thing is waiting"));
    for id in [LOCK, PLUS, MINUS] {
        let rows = tip(&g, id, false).unwrap().rows;
        assert!(rows.iter().any(|r| matches!(r, Row::Key(..))), "{id:?}");
    }
}
#[test]
fn the_wheel_scrolls_a_part_and_with_shift_changes_the_rows() {
    let (mut g, h, mut s) = calm();
    let mut roll = |g: &mut Gate, id, by, shift| {
        let t = hand(id, Kind::Wheel(by), shift);
        let does = touch(g, &mut s, &t);
        if let Some(Does::Act(a)) = does {
            g.act(&h, a);
        }
        does.is_some()
    };
    assert!(!view(&g, &Screen::default()).more[0][0]);
    assert!(roll(&mut g, Id::Bar(0), -1., false));
    assert_eq!(g.own_bar().layout().first(hotbar::MOVES), 1);
    assert!(view(&g, &Screen::default()).more[0][0]);
    // Half a step is remembered.
    assert!(!roll(&mut g, Id::Bar(0), 0.5, false));
    assert!(roll(&mut g, Id::Bar(0), 0.5, false));
    assert_eq!(g.own_bar().layout().first(hotbar::MOVES), 0);
    assert!(roll(&mut g, GROUND, 1., true));
    assert_eq!(g.bar_sight().rows, 3);
    assert!(roll(&mut g, Id::Bar(0), -1., true));
    assert!(!roll(&mut g, Id::Bar(0), -1., true));
    assert_eq!(g.bar_sight().rows, 2);
    assert!(!roll(&mut g, Id::World, 1., true));
    g.settings.tab = 1;
    assert!(!roll(&mut g, Id::Bar(0), -1., false));
}
#[test]
fn a_drag_shows_the_result_before_the_drop() {
    let (mut g, h, mut s) = calm();
    let none = Picked::default();
    let was = g.bar_picture();
    let free = (0..8).chain(14..22).find(|&n| was[n] == Tile::Gap);
    let to = free.unwrap_or(1) as u8;
    let load = Load::Bar(0);
    hold(&g, &mut s, Some((load, &none, Id::Bar(to))), None);
    let v = view(&g, &s);
    assert!(v.preview && v.cells[usize::from(to)].changed);
    assert_eq!(v.cells[usize::from(to)].tile, was[0]);
    assert!(v.cells[usize::from(to)].lifted);
    assert!(matches!(
        verdict(&g, load, &none, Id::Bar(to)),
        Some(Verdict::Yes(_))
    ));
    let Some(Does::Act(a)) = drop(&g, &s.bar, load, &none, Id::Bar(to)) else {
        panic!("a drop")
    };
    g.act(&h, a);
    hold(&g, &mut s, None, None);
    let after: Vec<_> = view(&g, &s).cells.iter().map(|c| c.tile).collect();
    assert_eq!(after, v.cells.iter().map(|c| c.tile).collect::<Vec<_>>());
    // Out into the world and back by undo.
    let Some(Does::Act(a)) = drop(&g, &s.bar, Load::Bar(to), &none, Id::World) else {
        panic!("a drop")
    };
    g.act(&h, a);
    assert_eq!(g.bar_picture()[usize::from(to)], Tile::Gap);
    assert_eq!(
        verdict(&g, Load::Bar(to), &none, Id::World),
        Some(Verdict::No("Nothing here.".into()))
    );
    let (_, rows) = menu(&g, Id::Bar(to)).unwrap();
    assert_eq!(rows[0].off, None);
    let Some(Does::Act(a)) = rows[0].does else {
        panic!("undo")
    };
    g.act(&h, a);
    assert_eq!(g.bar_picture()[usize::from(to)], was[0]);
}
#[test]
fn a_closed_lock_moves_nothing_and_lets_new_things_in() {
    let (mut g, h, mut s) = calm();
    let none = Picked::default();
    let gone = place(&g, POTENCE);
    g.act(&h, Action::Bar(Edit::Clear(gone.into())));
    click(&mut g, &h, &mut s, LOCK);
    let was = g.bar_picture();
    for onto in [Id::Bar(1), Id::World] {
        hold(&g, &mut s, Some((Load::Bar(0), &none, onto)), None);
        assert!(!view(&g, &s).preview);
        assert_eq!(
            verdict(&g, Load::Bar(0), &none, onto),
            Some(Verdict::No(hotbar::LOCKED.into()))
        );
    }
    let power = Load::Power(Power::Potence);
    // The place is taken: it goes to the first free one of its part.
    hold(&g, &mut s, Some((power, &none, Id::Bar(11))), None);
    let v = view(&g, &s);
    assert!(v.preview);
    let Some(Does::Act(a)) = drop(&g, &s.bar, power, &none, Id::Bar(11)) else {
        panic!("a drop")
    };
    g.act(&h, a);
    let now = g.bar_picture();
    assert_eq!(now[11], was[11]);
    assert_eq!(now[12], POTENCE);
    assert_eq!(v.cells[12].tile, POTENCE);
    let moved = (0..56).filter(|&n| was[n] != Tile::Gap && now[n] != was[n]);
    assert_eq!(moved.count(), 0);
}
#[test]
fn things_from_the_bag_are_asked_what_they_are() {
    let (mut g, _, _) = calm();
    g.campaign.bag.add(Item::Torch, 1);
    let grid = Grid::Bag(Person::Christof);
    let mut picked = Picked::default();
    let ask = |g: &Gate, p: &Picked| verdict(g, Load::Items(grid), p, Id::Bar(3));
    picked.only(grid, Key::Kind(Item::Sword));
    assert!(matches!(ask(&g, &picked), Some(Verdict::No(why)) if why.contains("used")));
    picked.only(grid, Key::Kind(Item::Torch));
    assert!(matches!(ask(&g, &picked), Some(Verdict::Yes(_))));
    // Other places are asked elsewhere.
    assert_eq!(verdict(&g, Load::Items(grid), &picked, Id::World), None);
    assert_eq!(
        verdict(
            &g,
            Load::Window(super::super::super::window::Win::Map),
            &picked,
            Id::Bar(0)
        ),
        None
    );
}
#[test]
fn a_divider_shows_the_shared_columns_while_it_is_pulled() {
    let (mut g, h, mut s) = calm();
    let none = Picked::default();
    let onto = Id::Block(Surface::Screen);
    let was = view(&g, &s);
    hold(&g, &mut s, Some((Load::Divider(0), &none, onto)), Some(5));
    let v = view(&g, &s);
    assert_eq!(v.cuts, [5, was.cuts[1]]);
    assert_eq!(g.own_bar().layout().dividers()[0], usize::from(was.cuts[0]));
    let Some(Does::Act(a)) = drop(&g, &s.bar, Load::Divider(0), &none, onto) else {
        panic!("a drop")
    };
    g.act(&h, a);
    hold(&g, &mut s, None, None);
    assert_eq!(view(&g, &s).cuts, v.cuts);
    click(&mut g, &h, &mut s, LOCK);
    hold(&g, &mut s, Some((Load::Divider(0), &none, onto)), Some(9));
    assert_eq!(view(&g, &s).cuts, v.cuts);
}
#[test]
fn the_tooltip_has_the_words_of_the_rules() {
    let (mut g, _, mut s) = fight(1);
    let v = see(&mut g, &mut s);
    for (n, c) in v.cells.iter().enumerate() {
        let id = Id::Bar(n as u8);
        if c.tile == Tile::Gap {
            assert_eq!(tip(&g, id, true), None);
            continue;
        }
        for long in [false, true] {
            let t = tip(&g, id, long).unwrap();
            assert!(!t.title.is_empty() && t.icon == c.icon);
            assert!(matches!(t.rows[0], Row::Text(_)), "{:?}", c.tile);
            let why = t.rows.iter().find_map(|r| match r {
                Row::Reason(why) => Some(why.as_str()),
                _ => None,
            });
            assert_eq!(why, c.off);
            let again = |r: &Row| matches!(r, Row::Text(t) if Some(t.as_str()) == c.off);
            assert!(!t.rows.iter().any(again), "said twice: {:?}", c.tile);
            let two = |t: &str| {
                let mut parts = t.split(" / ").skip(1);
                parts.any(|p| p.starts_with(char::is_uppercase))
            };
            let stroke = |r: &Row| matches!(r, Row::Text(t) if two(t));
            assert!(!t.rows.iter().any(stroke), "strokes: {:?}", c.tile);
        }
    }
    let short = tip(&g, Id::Bar(place(&g, STRIKE)), false).unwrap();
    let long = tip(&g, Id::Bar(place(&g, STRIKE)), true).unwrap();
    assert!(short.rows.len() < long.rows.len());
    assert!(short.rows.contains(&Row::Cost(vec![Price::Action(1)])));
}
#[test]
fn the_menu_uses_moves_and_removes() {
    let (mut g, h, mut s) = fight(1);
    let id = Id::Bar(place(&g, STRIKE));
    let (title, rows) = menu(&g, id).unwrap();
    assert_eq!(title, "Strike");
    assert!(rows[0].strong && !rows[0].key.is_empty());
    let ways = &find(&rows, "Variants").sub;
    assert_eq!(menu(&g, more(place(&g, STRIKE))).unwrap().1, *ways);
    // Every row that is off says what the press itself would say.
    let mut open = 0;
    for v in variants(&g, STRIKE) {
        let row = find(ways, &v.name);
        assert_eq!(row.off.as_deref(), v.off);
        match (v.off, v.action) {
            // Lit is what can be armed. The foe may still be out of reach.
            (None, a) => {
                let Action::Select(k) = a else {
                    panic!("{a:?}")
                };
                assert_eq!(g.strike_block(k), None, "{}", v.name);
                open += 1;
            }
            (Some(why), Action::Select(k)) => {
                assert_eq!(why, g.plan_reason(Plan::Single(k)));
            }
            (Some(_), a) => panic!("{a:?}"),
        }
    }
    assert!(open >= 4, "{open} of {}", ways.len());
    let there = find(&rows, "Put on another place").sub.len();
    assert_eq!(there, COLUMNS - 1);
    assert_eq!(find(&rows, "Take off the bar").off, None);
    // The page opens, also when another one is open. It never closes one.
    let page = Order::Open(g.campaign.party.lead, Win::Character, 3);
    assert_eq!(find(&rows, "Open its page").does, Some(Does::Order(page)));
    click(&mut g, &h, &mut s, LOCK);
    let (_, rows) = menu(&g, id).unwrap();
    for text in ["Put on another place", "Take off the bar"] {
        let off = find(&rows, text).off.as_deref();
        assert_eq!(off, hotbar::LOCKED.strip_suffix('.'), "one line, no stop");
    }
    g.settings.tab = 1;
    settle(&mut g, &mut s, None);
    let id = Id::Bar(place(&g, STRIKE));
    let (_, rows) = menu(&g, id).unwrap();
    assert!(find(&rows, "Put on the bar").off.is_some());
    assert!(!rows.iter().any(|l| l.text == "Take off the bar"));
}
#[test]
fn a_rank_of_fire_is_a_variant() {
    let (mut g, h, _) = calm();
    const FIRE: Tile = Tile::Blood(Power::Art(discipline::Art::Flame));
    g.campaign.journey.story.hex.tome = true;
    assert_eq!(g.campaign.has_dots(training::FLAMES), 1);
    assert!(!words::has_variants(&g, FIRE));
    let lesson = |from| serde_json::json!({"slot": training::FLAMES, "from": from, "chapter": 1});
    g.campaign.study = serde_json::from_value([lesson(1), lesson(2)].into()).unwrap();
    assert!(words::has_variants(&g, FIRE));
    let now = |g: &Gate| -> Vec<bool> { variants(g, FIRE).iter().map(|v| v.now).collect() };
    assert_eq!(now(&g), [false, false, true]);
    g.act(&h, variants(&g, FIRE)[0].action);
    assert_eq!(now(&g), [true, false, false]);
    // The way of the old bar is not told again above the way of this one.
    if let Some(n) = g.bar_picture().iter().position(|&t| t == FIRE) {
        let t = tip(&g, Id::Bar(n as u8), true).unwrap();
        let old = |r: &Row| matches!(r, Row::Text(t) if t.contains("ight-click"));
        assert!(!t.rows.iter().any(old) && t.foot.starts_with("Right-click"));
    }
    assert_eq!(g.casting_level(discipline::Art::Flame), 1);
    g.act(&h, Action::FlameRank(3));
    assert_eq!(g.hud.flame_level, 0, "the highest grows with the lessons");
}
#[test]
fn nobody_twenty_enemies_and_nothing_left() {
    let (mut g, _, mut s) = calm();
    g.units.clear();
    let v = see(&mut g, &mut s);
    assert!(
        v.cells
            .iter()
            .all(|c| c.tile == Tile::Gap || c.off.is_some())
    );
    for n in 0..56 {
        assert_eq!(tip(&g, Id::Bar(n), true), None);
        menu(&g, Id::Bar(n));
    }
    let (mut g, _, mut s) = fight(20);
    g.campaign.journey.vitae.as_mut().unwrap().pool = 0;
    g.campaign.willpower = 0;
    g.remaining = 0.;
    g.units[0].acted = true;
    let v = see(&mut g, &mut s);
    let c = &v.cells[usize::from(place(&g, POTENCE))];
    assert_eq!(c.mark, Some(Toll::Blood));
    assert!(c.off.is_some());
}
/// `cargo test --release … -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn how_long_a_picture_takes() {
    let (mut g, _, mut s) = fight(20);
    g.settings.rows = 4;
    for tab in [0, 1, 2, 5] {
        g.settings.tab = tab;
        settle(&mut g, &mut s, Some(Id::Bar(0)));
        let start = std::time::Instant::now();
        for _ in 0..200 {
            settle(&mut g, &mut s, Some(Id::Bar(0)));
        }
        let settle = start.elapsed().as_secs_f64() * 5000.;
        let start = std::time::Instant::now();
        for _ in 0..200 {
            std::hint::black_box(view(&g, &s));
        }
        let view = start.elapsed().as_secs_f64() * 5000.;
        println!("tab {tab}: settle {settle:.1} us, view {view:.1} us");
    }
}
