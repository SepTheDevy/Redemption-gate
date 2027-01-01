//! Check the interaction on the original night maps with their geometry,
//! starting at a real entrance and using the same order as a world click.
use super::*;
use crate::gate::{
    feeding::{Citizen, Hunt, Source},
    prague::{Room::Place, Visit},
};

fn city(mut c: Campaign, room: u8) -> (Gate, Handle) {
    c = c.enter(Place(room), if room == 12 { 8 } else { 0 });
    c.at = None;
    c.journey.vitae.as_mut().unwrap().pool = 2;
    assert!(c.valid(), "{room}");
    let mut access = files();
    let world = scene(&mut access.0, &c);
    let (mut g, h) = load_scene(access, world, c, None, seed(1));
    for _ in 0..FRAMES {
        if g.walk.is_none() && !g.cinematic() && g.ready() {
            return (g, h);
        }
        frame(&mut g, &h, FRAME);
    }
    panic!("{} waited at the entrance. {}", room, g.note);
}

fn find(g: &Gate, who: Citizen) -> usize {
    g.sites
        .iter()
        .position(|s| s.kind == SiteKind::Prague(Visit::Hunt(who)))
        .unwrap_or_else(|| panic!("{who:?} not found in {}", g.campaign.title()))
}

fn approach(g: &mut Gate, h: &Handle, who: Citizen) -> (usize, bool) {
    let i = find(g, who);
    g.act(h, Action::Site(i));
    for _ in 0..FRAMES {
        if let Panel::Feeding(Source::Hunt { site, seen }) = g.panel {
            assert_eq!(site, i);
            assert_eq!(g.nearest_vessel(), Some(i));
            return (i, seen);
        }
        if g.walk.is_none() && !g.cinematic() {
            break;
        }
        frame(g, h, FRAME);
    }
    panic!(
        "{who:?} not reached at {:?} from {:?}. {} {:?}",
        g.sites[i].at,
        g.hero().at,
        g.note,
        g.panel
    );
}

#[test]
#[ignore = "Checks Prague at night with VTM_DATA"]
fn a_draught_belongs_to_the_drinker_and_cannot_be_farmed() {
    use Citizen::*;
    for (room, who) in [
        (12, Woman),
        (12, OldMan),
        (12, Beggar),
        (14, Drinker),
        (14, Patron),
        (24, Merchant),
        (24, Milkmaid),
    ] {
        let c = Campaign::with_wilhem();
        let (mut g, h) = city(c, room);
        if who == OldMan {
            g.lead(&h, Person::Wilhem);
            assert_eq!(g.campaign.party.lead, Person::Wilhem);
            g.vitae_mut(HERO).unwrap().pool = 2;
        }
        let other = g.vitae_of(1);
        let feed = g
            .crafts(HERO)
            .into_iter()
            .find(|c| c.power == vitae::Power::Feed)
            .unwrap();
        assert!(
            feed.effect.contains("nearest vessel") && !feed.effect.contains("Tackle"),
            "{}",
            feed.effect
        );
        let (i, seen) = approach(&mut g, &h, who);
        println!("{room} {who:?} seen={seen} at {:?}", g.sites[i].at);
        let n = if who == OldMan { 3 } else { 2 };
        assert_eq!(g.drink_limit(Source::Hunt { site: i, seen }), 3);
        let view = crate::gate::ui::view::choice::view(&g, &Default::default()).unwrap();
        let third = view
            .rows
            .iter()
            .find(|r| r.act == Action::Drink(3))
            .unwrap();
        assert_eq!(third.key, 3);
        assert_eq!(third.name.contains("Humanity"), g.overfeeding_test());
        assert!(view.head.contains("Drinking 3 wounds them."));
        assert!(view.head.contains(Hunt::warning(seen)));
        assert!(
            view.rows
                .iter()
                .take(2)
                .all(|r| r.note.contains("no wound"))
        );
        g.act(&h, Action::Drink(n));
        assert_eq!(g.vitae_of(HERO).unwrap().pool, 2 + n);
        assert_eq!(g.vitae_of(1), other);
        assert_eq!(g.campaign.road.is_empty(), n <= 2);
        let s = &g.campaign.journey.story;
        assert_eq!(s.hunts.len(), 1);
        assert_eq!(s.hunts[&who], if seen { Hunt::Seen } else { Hunt::Quiet });
        let saved = g.snapshot();
        assert!(saved.valid(), "save after {who:?}");
        let bytes = serde_json::to_vec(&saved).unwrap();
        let loaded = Campaign::decode(&bytes).unwrap();
        assert_eq!(loaded.journey.story.hunts, s.hunts);
        let (g, _) = city(loaded, room);
        assert!(g.sites[find(&g, who)].used);
        assert_eq!(g.nearest_vessel().is_none(), seen);
    }
}

#[test]
#[ignore = "Checks Prague at night with VTM_DATA"]
fn the_lesson_is_enough_and_cancelling_or_losing_contact_costs_nothing() {
    let mut c = Campaign::with_wilhem();
    c.journey.story.fed = false;
    c.journey.story.crossed = false;
    let (mut g, h) = city(c, 12);
    let (i, seen) = approach(&mut g, &h, Citizen::Beggar);
    assert!(!seen);
    g.act(&h, Action::Close);
    assert!(g.campaign.journey.story.hunts.is_empty());
    assert_eq!(g.campaign.vitae().unwrap().pool, 2);
    g.act(&h, Action::Blood(vitae::Power::Feed));
    assert_eq!(g.panel, Panel::Feeding(Source::Hunt { site: i, seen }));
    g.sites[i].at[0] += 10. * METRE;
    g.act(&h, Action::Drink(3));
    assert_eq!(g.panel, Panel::World);
    assert!(!g.sites[i].used);
    assert!(g.campaign.journey.story.hunts.is_empty());
    assert!(g.campaign.road.is_empty());
    assert_eq!(g.campaign.vitae().unwrap().pool, 2);
    assert!(!g.campaign.journey.story.fed);
}
