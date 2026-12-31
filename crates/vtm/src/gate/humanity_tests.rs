//! Who is innocent, what a sin costs and how a dot comes back.
use super::*;
use crate::gate::choice::tests::{company, scene};
use Resident::*;

const WATCH: [Kind; 3] = [
    Kind::Resident(WatchBlade),
    Kind::Resident(WatchPole),
    Kind::Resident(WatchBow),
];

fn kill(g: &mut Gate, h: &Handle, who: usize) {
    let f = &mut g.units[who].f;
    f.wounds = f.health();
    g.finish(h);
}
fn rating(g: &Gate, who: Person) -> u8 {
    g.campaign.humanity_of(who).unwrap()
}
fn rate(c: &mut Campaign, who: Person, humanity: u8, conscience: u8) {
    let v = c.vitae_mut_of(who).unwrap();
    (v.humanity, v.conscience) = (humanity, conscience);
}
/// Christof in the second chapter with the experience of the mines.
fn learned() -> Campaign {
    let mut c = Campaign::default();
    for (n, floor) in (1..).zip(&mut c.floors) {
        let paid = |&key: &usize| training::enemy_xp(n, key) > 0;
        floor.defeated = (0..256).filter(paid).collect();
    }
    c.journey.room = prague::Room::Place(17);
    c.journey.vitae = Some(vitae::Vitae::christof(true));
    c
}
fn deeds(g: &Gate) -> Vec<(Person, Cause)> {
    let all = g.campaign.road.deeds.iter();
    all.map(|d| (d.who, d.cause)).collect()
}

#[test]
fn whoever_fights_the_party_never_weighs_on_it() {
    let foes = [
        Kind::Szlachta,
        Kind::Leader,
        Kind::WarGhoul,
        Kind::Resident(Whisper),
        Kind::Resident(BoneBow),
        Kind::Resident(Mercurio),
        Kind::Resident(Vukodlak),
    ];
    for kind in foes {
        assert_eq!(innocent(kind), None, "{kind:?}");
        // Killed, sent running, and killed after giving up.
        for left in [None, Some(nerve::Way::Run), Some(nerve::Way::Yield)] {
            let (mut g, h) = scene(&[kind, Kind::Szlachta]);
            rate(&mut g.campaign, Person::Christof, 10, 1);
            g.units[1].condition.nerve.gone = left;
            g.units[1].condition.grudge = Some(Person::Christof);
            kill(&mut g, &h, 1);
            assert!(!g.units[1].engaged);
            assert_eq!(rating(&g, Person::Christof), 10, "{kind:?} {left:?}");
            assert!(g.campaign.road.is_empty(), "{kind:?} {left:?}");
        }
    }
}

#[test]
fn an_innocent_death_tests_the_one_who_struck() {
    for kind in WATCH.into_iter().chain([Kind::Knight]) {
        let cause = if kind == Kind::Knight {
            Cause::Knight
        } else {
            Cause::Watch
        };
        assert_eq!(innocent(kind), Some(cause));
        let mut seen = [false; 2];
        for seed in 1..60 {
            let (mut g, h) = scene(&[kind, Kind::Szlachta]);
            g.rng = seed;
            rate(&mut g.campaign, Person::Christof, 7, 3);
            // A wound alone is no death.
            g.units[1].f.wounds = 1;
            g.finish(&h);
            assert!(g.campaign.road.is_empty());
            kill(&mut g, &h, 1);
            assert_eq!(deeds(&g), [(Person::Christof, cause)]);
            let left = rating(&g, Person::Christof);
            assert!((6..=7).contains(&left));
            seen[usize::from(left == 6)] = true;
        }
        assert_eq!(seen, [true; 2], "{kind:?} is rolled");
    }
}

#[test]
fn a_companion_answers_for_their_own_blow() {
    // On their own turn, and with a counter in the turn of somebody else.
    for (turn, grudge) in [
        (1, None),
        (1, Some(Person::Christof)),
        (2, Some(Person::Wilhem)),
    ] {
        let (mut g, h) = company();
        g.units[2].kind = WATCH[0];
        g.turn = turn;
        g.units[2].condition.grudge = grudge;
        kill(&mut g, &h, 2);
        assert_eq!(deeds(&g), [(Person::Wilhem, Cause::Watch)], "turn {turn}");
        let d = g.campaign.road.deeds[0];
        assert_eq!(d.to, rating(&g, Person::Wilhem));
    }
    // Nobody of the party laid a hand on them.
    let (mut g, h) = company();
    g.units[2].kind = WATCH[0];
    kill(&mut g, &h, 2);
    assert!(g.campaign.road.is_empty());
    // The priest is on Christof, whoever struck.
    let (mut g, h) = company();
    g.units[2].kind = Kind::Resident(Allatius);
    g.turn = 1;
    kill(&mut g, &h, 2);
    assert_eq!(deeds(&g), [(Person::Christof, Cause::Allatius)]);
}

#[test]
fn conscience_rolls_as_the_book_has_it() {
    let (mut g, _) = scene(&[Kind::Szlachta]);
    let test = |g: &mut Gate, humanity, conscience, sin| {
        rate(&mut g.campaign, Person::Christof, humanity, conscience);
        let test = g.conscience_test(Person::Christof, sin);
        test.map(|(_, dice, difficulty)| (dice, difficulty))
    };
    // Difficulty 6, and one more for each dot above the sin.
    assert_eq!(test(&mut g, 7, 3, 7), Some((3, 6)));
    assert_eq!(test(&mut g, 7, 3, 4), Some((3, 9)));
    assert_eq!(test(&mut g, 7, 3, 3), Some((3, 10)));
    assert_eq!(test(&mut g, 10, 3, 1), Some((3, 10)));
    // Only what stands at the rating or below is a sin for it.
    assert_eq!(test(&mut g, 6, 3, 7), None);
    // Never more dice than Humanity has dots.
    assert_eq!(test(&mut g, 3, 5, 3), Some((3, 6)));
    assert_eq!(g.conscience_test(Person::Wilhem, 1), None);
}

#[test]
fn a_story_weighs_once_and_small_sins_do_not_trouble_the_hardened() {
    let (mut g, _) = scene(&[Kind::Szlachta]);
    rate(&mut g.campaign, Person::Christof, 5, 3);
    let feed = g.feed.len();
    g.weigh(Person::Christof, Cause::Lily);
    assert_eq!(rating(&g, Person::Christof), 5);
    assert_eq!(g.feed.len(), feed, "nothing was rolled");
    let line = g.campaign.road_history().pop().unwrap();
    assert!(
        line.ends_with("Too small a sin to trouble Humanity 5."),
        "{line}"
    );
    rate(&mut g.campaign, Person::Christof, 10, 1);
    g.weigh(Person::Christof, Cause::Lily);
    assert_eq!((deeds(&g).len(), rating(&g, Person::Christof)), (1, 10));
    // The test stands in the log with its dice.
    g.weigh(Person::Christof, Cause::Sisters);
    assert!(g.feed.len() > feed);
}

#[test]
fn mercy_and_a_withstood_sin_make_the_next_dot_cheaper() {
    let mut c = learned();
    rate(&mut c, Person::Christof, 6, 3);
    assert_eq!((c.moment(), c.road_price()), (None, (6, 120)));
    c.mark(Person::Christof, Cause::Luther, 0);
    assert_eq!(
        c.vitae().unwrap().humanity,
        6,
        "mercy gives no dot by itself"
    );
    assert_eq!(c.moment(), Some("Spared Luther"));
    assert_eq!(c.road_price(), (6, 60));
    // The next story starts afresh.
    c.journey.room = prague::Room::Place(41);
    assert_eq!((c.moment(), c.road_price()), (None, (6, 120)));
    // So does a grave sin that Conscience withstood, but no smaller one.
    c.mark(Person::Christof, Cause::Allatius, 0);
    assert_eq!(c.moment(), None);
    c.mark(Person::Christof, Cause::Companion, -1);
    assert_eq!(c.moment(), None);
    c.mark(Person::Christof, Cause::Companion, 0);
    assert_eq!(c.moment(), Some("Offered a companion to Mercurio"));
    // It belongs to the one who did it.
    c.recruit_wilhem();
    c.swap_sheet(1);
    assert_eq!(c.moment(), None);
}

#[test]
fn a_dot_costs_experience_and_comes_once_a_story() {
    let mut c = learned();
    rate(&mut c, Person::Christof, 6, 3);
    let xp = c.available_xp();
    c.purchase(HUMANITY).unwrap();
    assert_eq!(c.vitae().unwrap().humanity, 7);
    assert_eq!((c.spent_xp(), c.available_xp()), (120, xp - 120));
    assert_eq!(c.purchase(HUMANITY), Err("Already raised this story."));
    assert!(c.valid_training() && c.road.valid());
    let line = c.road_history().pop().unwrap();
    assert!(
        line.ends_with("Raised with experience. Humanity 6 to 7."),
        "{line}"
    );
    // In the next story, after a Moment of Truth.
    c.journey.room = prague::Room::Place(41);
    c.mark(Person::Christof, Cause::Luther, 0);
    let offered = |c: &Campaign| c.road_words().iter().any(|l| l.contains("costs half"));
    assert!(offered(&c));
    c.purchase(HUMANITY).unwrap();
    assert!(!offered(&c), "the dot of this story is taken");
    assert_eq!(c.spent_xp(), 120 + 70);
    assert!(c.valid_training() && c.road.valid());
    // Companions raise their own, and pay with their own share.
    c.recruit_wilhem();
    assert_eq!(c.xp_left(1), c.xp());
    c.swap_sheet(1);
    assert_eq!(c.spent_xp(), 0);
    let from = c.vitae().unwrap().humanity;
    c.purchase(HUMANITY).unwrap();
    assert_eq!(c.spent_xp(), 20 * u32::from(from));
    assert!(c.valid_training());
    // The limits.
    for (humanity, why) in [(0, "Lost to the Beast."), (10, "Maximum rating.")] {
        let mut c = learned();
        rate(&mut c, Person::Christof, humanity, 3);
        assert_eq!(c.purchase(HUMANITY), Err(why));
    }
    let mut poor = learned();
    for floor in &mut poor.floors {
        floor.defeated.clear();
    }
    assert_eq!(poor.purchase(HUMANITY), Err("Need more XP."));
    poor.journey.vitae = None;
    assert_eq!(poor.purchase(HUMANITY), Err("Requires the Embrace."));
}

#[test]
fn a_save_keeps_the_road_and_nothing_can_be_smuggled_in() {
    let mut c = learned();
    rate(&mut c, Person::Christof, 6, 3);
    // A chronicle without deeds looks as it always did.
    let old = serde_json::to_string(&c).unwrap();
    assert!(!old.contains("\"road\""));
    let old: Campaign = serde_json::from_str(&old).unwrap();
    assert!(old.road.is_empty() && old.valid_training());
    c.purchase(HUMANITY).unwrap();
    c.mark(Person::Christof, Cause::Watch, -1);
    let read: Campaign = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    assert_eq!(read.road, c.road);
    assert!(
        read.road.news.is_empty(),
        "a loaded game tells nothing twice"
    );
    assert_eq!(read.road_history(), c.road_history());
    assert!(read.road.valid() && read.valid_training());
    assert_eq!(read.spent_xp(), 120);
    // A free dot, two in one story and an impossible fall are refused.
    let learned = c.road.deeds[0];
    for bad in [
        Deed {
            paid: None,
            ..learned
        },
        Deed {
            paid: Some(10),
            ..learned
        },
        Deed {
            change: 2,
            ..learned
        },
        learned,
        Deed {
            change: -4,
            ..c.road.deeds[1]
        },
        Deed {
            change: 1,
            ..c.road.deeds[1]
        },
        Deed {
            chapter: 6,
            ..c.road.deeds[1]
        },
    ] {
        let mut road = c.road.clone();
        road.deeds.push(bad);
        assert!(!road.valid(), "{bad:?}");
    }
}

#[test]
fn the_record_stays_short_and_keeps_every_paid_dot() {
    let mut c = learned();
    rate(&mut c, Person::Christof, 6, 3);
    c.purchase(HUMANITY).unwrap();
    for _ in 0..KEPT * 2 {
        c.mark(Person::Christof, Cause::Watch, 0);
    }
    assert_eq!(c.road.deeds.len(), KEPT);
    assert!(c.road.valid());
    assert_eq!(c.spent_xp(), 120);
}

#[test]
fn bearing_moves_only_what_is_said_to_mortals() {
    let all = [2, 2, 1, 1, 0, 0, 0, 0, -1, -1, -2];
    assert_eq!(std::array::from_fn(|n| bearing(n as u8)), all);
    assert_eq!(facing(6, Some(1), true), 8);
    assert_eq!(facing(6, Some(10), true), 4);
    assert_eq!(facing(10, Some(1), true), 10);
    assert_eq!(facing(6, Some(1), false), 6);
    assert_eq!(facing(6, None, true), 6);
}

#[test]
fn a_change_is_told_once_and_not_into_a_dialogue() {
    let (mut g, h) = scene(&[Kind::Szlachta]);
    g.startup = false;
    rate(&mut g.campaign, Person::Christof, 7, 3);
    g.campaign.mark(Person::Christof, Cause::Watch, -1);
    let told = "Christof   /   Killed a man of the Vienna watch. Humanity 7 to 6.";
    let count = |g: &Gate| g.history.iter().filter(|l| l.contains(told)).count();
    g.story.voices = Some(Default::default());
    g.story.talk = Some(story::talk::tests::commission());
    assert!(g.cinematic());
    g.tell_humanity(&h);
    assert_eq!(count(&g), 0);
    g.story.talk = None;
    g.story.voices = None;
    g.tell_humanity(&h);
    assert_eq!(count(&g), 1);
    g.tell_humanity(&h);
    assert_eq!(count(&g), 1);
    assert_ne!(g.phase, Phase::Defeat);
}

#[test]
fn the_last_dot_ends_the_chronicle_and_saves_nothing() {
    let (mut g, h) = scene(&[Kind::Szlachta]);
    g.startup = false;
    g.phase = Phase::Explore;
    rate(&mut g.campaign, Person::Christof, 3, 3);
    g.checkpoint = g.campaign.clone();
    g.weigh(Person::Christof, Cause::Heart);
    assert_eq!(rating(&g, Person::Christof), 0);
    assert!(g.campaign.road.falling());
    g.save(false);
    assert_eq!(g.checkpoint.humanity_of(Person::Christof), Some(3));
    g.tell_humanity(&h);
    assert_eq!(g.phase, Phase::Defeat);
    assert_eq!(g.lost_soul(), Some(HERO));
    assert_eq!(g.defeat(), "Christof is lost to the Beast");
    // Whoever falls to wounds is told so, as ever.
    g.units[HERO].f.wounds = g.units[HERO].f.health();
    assert_eq!(g.defeat(), "Christof has fallen");
    // Somebody with a dot more goes on.
    let (mut g, h) = scene(&[Kind::Szlachta]);
    g.startup = false;
    rate(&mut g.campaign, Person::Christof, 4, 3);
    g.weigh(Person::Christof, Cause::Heart);
    g.tell_humanity(&h);
    assert_eq!((rating(&g, Person::Christof), g.lost_soul()), (1, None));
    assert_ne!(g.phase, Phase::Defeat);
}

#[test]
fn older_saves_still_know_what_the_story_did() {
    let mut c = learned();
    c.journey.oath = Some(false);
    c.journey.story.tunnels.mercy = true;
    let told = c.road_history();
    assert_eq!(told[0], "Refused Anezka the oath. Began at Humanity 5.");
    assert_eq!(told[1], "Prague: Returned the reliquary. Humanity +1.");
    // The same deed after this build is not told twice.
    c.mark(Person::Christof, Cause::Reliquary, 0);
    let told = c.road_history();
    assert_eq!(told.len(), 2);
    assert!(
        told[1].ends_with("Returned the reliquary. A Moment of Truth."),
        "{told:?}"
    );
    // Others have a road of their own.
    c.recruit_wilhem();
    c.swap_sheet(1);
    assert!(c.road_history().is_empty());
}
