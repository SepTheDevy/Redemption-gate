//! The rules, without a game around them.
use super::*;
use crate::gate::{
    transfer::{Line, Pick},
    ui::{
        spot::{Button, Grid, Surface},
        window::Win,
    },
};
use Sound::*;

/// Past the calm at the start.
fn awake() -> Sounds {
    Sounds {
        from: Some(0),
        ..Default::default()
    }
}
/// What is heard of these in one frame at this time.
fn frame(s: &mut Sounds, now: Ms, asked: &[Sound]) -> Vec<Sound> {
    asked.iter().for_each(|&a| s.hear(a));
    s.due(now).into_iter().flatten().collect()
}
fn button(b: Button, traits: Traits) -> (Id, Option<Action>, Traits) {
    (Id::Button(b), None, traits)
}

#[test]
fn a_sound_starts_in_its_frame_or_never() {
    let mut s = awake();
    assert_eq!(frame(&mut s, 1000, &[No]), [No]);
    assert_eq!(frame(&mut s, 1016, &[]), []);
    // Too early for a second one, and it does not come later either.
    assert_eq!(frame(&mut s, 1032, &[No]), []);
    assert_eq!(frame(&mut s, 1200, &[]), []);
}

#[test]
fn two_in_a_frame_are_the_most() {
    let mut s = awake();
    assert_eq!(frame(&mut s, 1000, &[Bag, Hero, Trade]), [Bag, Hero]);
    assert_eq!(frame(&mut s, 1016, &[]), []);
    let all: Vec<_> = Sound::all().filter(|s| !s.touch()).collect();
    assert_eq!(frame(&mut s, 2000, &all).len(), 2);
}

#[test]
fn the_same_one_waits_sixty_ms() {
    let mut s = awake();
    assert_eq!(frame(&mut s, 1000, &[Press, Press]), [Press]);
    assert_eq!(frame(&mut s, 1059, &[Press]), []);
    assert_eq!(frame(&mut s, 1060, &[Press]), [Press]);
    // Another one does not have to.
    assert_eq!(frame(&mut s, 1064, &[Release]), [Release]);
    // A level that is dragged ticks at half that pace.
    assert_eq!(frame(&mut s, 2000, &[Level]), [Level]);
    assert_eq!(frame(&mut s, 2100, &[Level]), []);
    assert_eq!(frame(&mut s, 2120, &[Level]), [Level]);
}

#[test]
fn a_deed_speaks_for_its_button() {
    let mut s = awake();
    assert_eq!(frame(&mut s, 1000, &[Release, Trade]), [Trade]);
    assert_eq!(frame(&mut s, 1100, &[Trade, Row]), [Trade]);
    // Even one that was heard a moment ago.
    assert_eq!(frame(&mut s, 1116, &[Release, Trade]), []);
}

#[test]
fn nothing_is_heard_just_after_the_start() {
    let mut s = Sounds::default();
    assert_eq!(frame(&mut s, 0, &[Press]), []);
    s.from = Some(CALM);
    assert_eq!(frame(&mut s, CALM - 1, &[Press, Bag]), []);
    assert_eq!(frame(&mut s, CALM, &[Bag]), [Bag]);
}

#[test]
fn a_deed_for_ten_things_sounds_once() {
    let line = |item| Line {
        pick: Pick::Kind(item, 1),
        item,
        n: 1,
    };
    let moved = |items: &[Item]| {
        Ok(Moved {
            done: items.iter().copied().map(line).collect(),
            ..Default::default()
        })
    };
    let mut s = awake();
    s.moved(&moved(&[Item::Sword; 10]), false);
    assert_eq!(frame(&mut s, 1000, &[]), [Put(Stuff::Blade)]);
    s.moved(&moved(&[Item::Sword, Item::Minor, Item::Arrow]), true);
    assert_eq!(frame(&mut s, 2000, &[]), [Many]);
    // Out of a chest with a click it is taken, by hand it is put down.
    s.moved(&moved(&[Item::Minor]), true);
    assert_eq!(frame(&mut s, 3000, &[]), [Pick(Stuff::Bottle)]);
    s.lifted(Load::Items(Grid::Storage), Some(Item::Minor));
    assert_eq!(frame(&mut s, 4000, &[]), [Pick(Stuff::Bottle)]);
    s.moved(&moved(&[Item::Minor]), true);
    assert_eq!(frame(&mut s, 5000, &[]), [Put(Stuff::Bottle)]);
    // Nothing moved, nothing heard. The refusal speaks for itself.
    s.moved(&moved(&[]), false);
    s.moved(&Err("No room.".into()), false);
    assert_eq!(frame(&mut s, 6000, &[]), []);
}

#[test]
fn a_sweep_over_the_bar_does_not_rattle() {
    let mut s = awake();
    let (id, act, traits) = (Id::Bar(1), None, Traits::LIFT);
    // One place every 30 ms for three seconds.
    let mut heard = vec![];
    for n in 0..100 {
        let now = 1000 + 30 * n;
        s.reached(id, act, traits, now);
        heard.extend(s.due(now).into_iter().flatten().map(|_| now));
    }
    assert!(heard.windows(2).all(|w| w[1] - w[0] >= HOVER[0]));
    let within = |a, b| heard.iter().filter(|&&t| (a..b).contains(&t)).count();
    assert_eq!(heard[0], 1000);
    assert!((3..=6).contains(&within(1000, 2000)), "{heard:?}");
    assert!((3..=4).contains(&within(2000, 3000)), "{heard:?}");
    // After a rest every single one is heard again.
    for now in [5000, 5500, 6000, 6500] {
        s.reached(id, act, traits, now);
        assert_eq!(s.due(now)[0], Some(Hover));
    }
}

#[test]
fn only_what_is_pressed_sounds_like_a_button() {
    let grid = Grid::Bag(crate::gate::Person::Christof);
    let silent = [
        Id::World,
        Id::Cell(grid, 3),
        Id::Title(Win::Map),
        Id::Grip(Win::Map),
        Id::Block(Surface::Win(Win::Map)),
        Id::Bar(4),
        Id::Act(Action::Block),
    ];
    for id in silent {
        assert!(!control(id, None, Traits::NONE), "{id:?}");
    }
    assert!(!control(Id::Act(Action::End), None, Traits::SLIDE));
    let loud = [
        Id::Button(Button::EndTurn),
        Id::Close(Win::Map),
        Id::Page(Win::Journal, 1),
        Id::Menu(0, 2),
        Id::Answer(0),
        Id::Act(Action::End),
    ];
    for id in loud {
        assert!(control(id, None, Traits::NONE), "{id:?}");
    }
    let mut s = awake();
    let (id, act, traits) = button(Button::Sell, Traits::NONE);
    s.pressed(id, act, traits, true);
    assert_eq!(
        frame(&mut s, 1000, &[]),
        [],
        "a grey one waits for its word"
    );
    s.pressed(id, act, traits, false);
    assert_eq!(frame(&mut s, 1000, &[]), [Press]);
}

#[test]
fn a_refusal_says_which_kind_it_is() {
    for (why, sound) in [
        ("Not enough actions.", No),
        ("Not enough silver.", Broke),
        (super::super::hotbar::LOCKED, Locked),
    ] {
        let mut s = awake();
        s.refused(why);
        assert_eq!(frame(&mut s, 1000, &[]), [sound]);
    }
}

#[test]
fn a_torch_and_an_unknown_thing_leave_it_to_the_world() {
    let mut s = awake();
    s.used(Item::Torch, true);
    s.dressed(None, true);
    assert_eq!(frame(&mut s, 1000, &[]), []);
    s.used(Item::Elixir, false);
    assert_eq!(frame(&mut s, 2000, &[]), [Drink]);
    s.used(Item::Sword, true);
    assert_eq!(frame(&mut s, 3000, &[]), [Wear(Stuff::Blade)]);
    s.used(Item::Sword, false);
    assert_eq!(frame(&mut s, 4000, &[]), [Off(Stuff::Blade)]);
}

#[test]
fn a_new_power_is_no_ordinary_step() {
    let mut s = awake();
    s.trained(false);
    assert_eq!(frame(&mut s, 1000, &[]), [Rank]);
    s.trained(true);
    assert_eq!(frame(&mut s, 2000, &[]), [Learned]);
}

#[test]
fn what_was_asked_of_a_lent_one_is_not_lost() {
    let (mut own, mut lent) = (awake(), Sounds::default());
    lent.hear(Trade);
    own.hear(Release);
    own.join(&lent);
    assert_eq!(frame(&mut own, 1000, &[]), [Trade]);
}

/// Every thing of the game has a sound, and all of them are soft: gain of the
/// file times this stays below half of what a blow has.
#[test]
fn everything_has_a_file_and_a_quiet_level() {
    for sound in Sound::all() {
        let p = sound.play();
        assert!(!p.file.is_empty() && !p.file.contains(['/', '\\', '.']));
        assert!((1..=70).contains(&p.loud), "{sound:?}");
        assert!(p.skip < 130, "{sound:?}");
    }
    for &i in Item::ALL {
        assert!(Stuff::ALL.contains(&Stuff::of(i)));
    }
}

/// Somebody one can strike has a sound when he is struck, not when he is
/// pointed at.
#[test]
fn a_figure_in_the_world_is_no_button() {
    use crate::gate::ui::spot::Spot;
    for (on, act, heard) in [
        (Surface::World, Action::Target(1), vec![]),
        // Between two pictures the marks of the world count as the screen.
        (Surface::Screen, Action::Target(1), vec![]),
        (Surface::World, Action::End, vec![]),
        (Surface::Screen, Action::End, vec![Hover, Press]),
    ] {
        let mut ui = Ui {
            sounds: awake(),
            ..Default::default()
        };
        let id = Id::Act(act);
        ui.spots.push(Spot {
            rect: [0., 0., 40., 40.],
            id,
            act: None,
            traits: Traits::TIP,
            wheel: None,
            off: None,
            on,
            key: None,
        });
        ui.hot = Some((id, 1000));
        ui.hear_reach(true, 1000);
        ui.hear_press(id);
        assert_eq!(frame(&mut ui.sounds, 1000, &[]), heard);
    }
}

/// The names are those of the original game.
#[test]
#[ignore = "needs the game data in VTM_DATA"]
fn every_file_is_there() {
    let data = std::env::var_os("VTM_DATA").expect("VTM_DATA");
    let data = crate::data::GameData::open(std::path::Path::new(&data), None);
    let mut system = SoundSystem::new(data, Default::default(), None, None);
    let missing: Vec<_> = Sound::all()
        .map(|s| s.play().file)
        // The laboratory's own list misspells these two (`sound::true_name`).
        .chain(["Screams_Anezka_tk8.wav", "Screams_Anezka_tk10.wav"])
        .filter(|f| !system.has_sound(f))
        .collect();
    assert_eq!(missing, Vec::<&str>::new());
}

/// Buying, selling and learning have their hook where every window ends up.
#[test]
fn trade_and_training_are_heard_from_everywhere() {
    use crate::gate::{Person, SiteKind, prague::Visit, transfer::tests::gate};
    fn asked(g: &mut Gate) -> Vec<Sound> {
        let waiting = std::mem::take(&mut g.ui.sounds.waiting);
        waiting.into_iter().flatten().collect()
    }
    let me = Person::Christof;
    let (mut g, h) = gate();
    g.story.shop = Some(Visit::Smith);
    let one = [
        (me, Pick::Kind(Item::Minor, 1)),
        (me, Pick::Kind(Item::Kettle, 1)),
    ];
    g.campaign.bag.add(Item::Kettle, 2);
    g.sell(&h, &one).unwrap();
    assert_eq!(asked(&mut g), [Trade], "{}", g.note);
    g.buy_back_some(&h, &[0], None).unwrap();
    assert_eq!(asked(&mut g), [Trade], "{}", g.note);
    g.campaign.bag.add(Item::Silver, 100);
    let goods = g.goods();
    let cheap = goods.iter().filter(|r| r.price.is_some());
    let cheap = cheap.min_by_key(|r| r.price.as_ref().map(|p| p.coins));
    let item = cheap.expect("goods").item;
    g.buy(&h, &[(item, 1)], me).unwrap();
    assert_eq!(asked(&mut g), [Trade], "{}", g.note);

    // A lesson is refused away from the haven and heard in it.
    let (mut g, h) = gate();
    let works = |i: &usize| g.campaign.clone().purchase(*i).is_ok();
    let i = (0..21).find(works).expect("something can be learned");
    g.sites.clear();
    g.train(&h, i);
    assert_eq!(asked(&mut g), [No], "{}", g.note);
    g.sites.push(crate::gate::Site {
        stand: None,
        container: false,
        key: 1,
        id: 1,
        at: g.units[0].at,
        cell: g.units[0].cell,
        kind: SiteKind::Prague(Visit::Coffin),
        name: "Sarcophagus",
        loot: Vec::new(),
        used: false,
    });
    g.train(&h, i);
    let all = asked(&mut g);
    assert!(all == [Rank] || all == [Learned], "{all:?} {}", g.note);
}
