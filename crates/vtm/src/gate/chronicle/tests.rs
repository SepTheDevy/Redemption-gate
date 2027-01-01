use super::*;

#[test]
fn confronting_a_challenged_boss_after_a_retry_starts_the_fight() {
    for (room, key, foe) in [(31, 230, Resident::Mercurio), (35, 30, Resident::Ardan)] {
        let (mut g, h) = pack::tests::field([[0.; 3], [-60., 0., 0.]], &[(foe, [160., 0., 0.])]);
        g.campaign.journey.room = P(room);
        g.campaign.journey.story.abbey.unlocked = true;
        g.campaign.journey.story.abbey.challenged = true;
        g.campaign.journey.story.chantry.challenged = true;
        g.phase = Phase::Explore;
        g.order.clear();
        g.round = 0;
        g.units[2].key = key;
        g.units[2].engaged = false;
        g.units[2].condition.facing = [1., 0.];
        assert!(g.chronicle_visit(&h, 0, Event(key)));
        assert!(g.units[2].engaged && g.order.contains(&2));
        assert!(g.story.talk.is_none());
        assert_eq!(g.campaign.journey.story.abbey.fragment, Fragment::Mercurio);
    }
}

/// Check the overlay indices against the installed data. A shifted NSD offset
/// can otherwise put the right stat block on a prop, or assign the wrong XP.
fn original_cast(rooms: impl IntoIterator<Item = u8>) -> usize {
    use vtm_game::{rpg::combat::data::ActorCombatData, world::modifiers};
    let root = std::env::var_os("VTM_DATA").unwrap();
    let mut install = Install::open(std::path::Path::new(&root)).unwrap();
    let mut total = 0;
    for i in rooms {
        let (level, src) = scene(i);
        let w = install
            .chronicle_location(
                level.as_bytes(),
                (!src.is_empty()).then_some(src.as_bytes()),
                0,
                b"christof",
            )
            .unwrap();
        for &(k, name, _, _) in visits(i) {
            assert_eq!(w.things[k].tmpl, name, "{level} marker {k}");
        }
        let mut count = 0;
        for (k, t) in w.things.iter().enumerate() {
            if t.thing_type == 0
                && t.team == 12
                && t.tmpl != "rat_small"
                && !(i == 75 && k == 223 && t.tmpl == "leoworker_first")
            {
                assert!(
                    occupant(i, k).is_some(),
                    "{level} unassigned hostile {k} {}",
                    t.tmpl
                );
                let xp = modifiers::find(&t.modifiers, 53)
                    .map(|_| ActorCombatData::from_mods(&t.modifiers).xp)
                    .unwrap_or_default();
                assert_eq!(reward(i, k), xp as u32, "{level} reward {k}");
                count += 1;
            }
        }
        assert_eq!(count, population(i), "{level} hostile count");
        total += count;
    }
    total
}
#[test]
#[ignore = "uses the local game archives"]
fn cargo_originals() {
    assert_eq!(original_cast([92]), 2);
}
#[test]
#[ignore = "uses the local game archives"]
fn london_tower_originals() {
    assert_eq!(original_cast(80..=83), 68);
}
#[test]
#[ignore = "uses the local game archives"]
fn temple_originals() {
    assert_eq!(original_cast(85..=89), 146);
}
#[test]
#[ignore = "uses the local game archives"]
fn london_originals() {
    assert_eq!(original_cast([78, 79, 84, 90, 91]), 0);
}
#[test]
#[ignore = "uses the local game archives"]
fn society_originals() {
    assert_eq!(original_cast(75..=77), 123);
}
#[test]
#[ignore = "uses the local game archives"]
fn vysehrad_originals() {
    assert_eq!(original_cast(70..=74), 82);
}

#[test]
fn full_pack_preserves_one_fragment_across_a_reload_and_swaps() {
    let mut c = Campaign::default();
    c.recruit_wilhem();
    c.journey.vitae = Some(vitae::Vitae::christof(true));
    c.journey.room = P(31);
    for &item in Item::ALL.iter() {
        c.bag.add(item, 1);
    }
    let full = c.bag.clone();
    let s = &mut c.journey.story;
    s.abbey = Abbey {
        hill: true,
        mission: true,
        catacombs: true,
        key: true,
        open: true,
        skull: true,
        unlocked: true,
        challenged: true,
        ..Default::default()
    };
    assert!(!s.abbey.pickup());
    s.floors.entry(31).or_default().defeated.push(230);
    assert!(!s.abbey.valid(s));
    s.abbey.fragment = Fragment::Ground([23., 4., 5.]);
    assert!(s.abbey.valid(s));
    assert!(s.abbey.pickup());
    c.swap_sheet(1);
    let mut c: Campaign = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
    c.swap_sheet(1);
    assert_eq!(c.bag, full);
    assert_eq!(c.journey.story.abbey.fragment, Fragment::Carried);
    assert!(!c.journey.story.abbey.pickup());
    assert_eq!(c.journey.story.floor(31).defeated, [230]);
}

#[test]
fn staff_sweep_and_longbow_use_their_own_ratings() {
    use vtm_game::rpg::dark_ages::Damage;
    let staff = Resident::Mercurio.fighter();
    assert_eq!(Attack::Sweep.damage_type(staff), Damage::Bashing);
    assert_eq!(Attack::Strike.damage_type(staff), Damage::Bashing);
    assert_eq!(
        staff.attack_pool(Attack::Sweep),
        staff.attack_pool(Attack::Strike) + 2
    );
    assert_eq!(Attack::Sweep.rated_damage(staff), staff.strength + 3);
    let archer = Resident::BoneBow.fighter();
    assert_eq!(Attack::Shot.rated_damage(archer), 4);
    assert_eq!(Attack::Shot.range(archer.weapon), 120.);
    assert_eq!(Attack::Shot.piercing(archer), 4);
    assert!(!archer.ghoul && !archer.vampire && Resident::BoneBow.blood() == 0);
}

#[test]
#[ignore = "uses the local game archives"]
fn both_monastery_seals_block_real_routes_in_order() {
    let root = std::env::var_os("VTM_DATA").unwrap();
    let mut install = Install::open(std::path::Path::new(&root)).unwrap();
    let (level, scene) = scene(31);
    let w = install
        .chronicle_location(level.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
        .unwrap();
    let mut map = nav::Map::new(&w.level, 1, false);
    let p = w
        .entrance_places()
        .iter()
        .find(|e| e.key == 0 && e.order == 0)
        .unwrap()
        .position;
    let mut a = Abbey::default();
    for step in 0..3 {
        a.lock(&mut map);
        let tree = map.tree(p);
        for (k, allowed) in [(206, true), (233, true), (205, step >= 1), (230, step == 2)] {
            let target = map.locate(w.things[k].position).1;
            assert_eq!(
                map.route(&tree, p, target).is_some(),
                allowed,
                "seal {step} key {k}"
            );
        }
        assert!(map.route(&tree, p, [-649., 1980., -256.]).is_some());
        a.unlocked = a.open;
        a.open = true;
    }
}
#[test]
fn university_and_convent_remain_separate_from_the_human_campaign() {
    let mut c = Campaign::default();
    c.journey.room = P(6);
    assert_eq!(c.scene().1, "UNIV_7_7.nsd");
    c.journey.story.abbey.hill = true;
    assert_eq!(c.scene().1, "UNIV_8_1.nsd");
    assert_eq!(c.journey.story.entry(6), Some(Cue::Fealty));
    c.recruit_wilhem();
    c.journey.story.abbey.read = true;
    c.journey.story.abbey.fragment = Fragment::Carried;
    assert_eq!(c.scene().1, "UNIV_9_1.nsd");
    for oath in [true, false] {
        c.journey.oath = Some(oath);
        c.journey.story.abbey.returned = true;
        c.journey.room = P(20);
        assert_eq!(c.scene(), ("p1_anzk.nil".into(), "ANZK_8_4.nsd".into()));
        assert_eq!(c.journey.story.entry(20), Some(Cue::VisitAnezka));
        assert_ne!(c.scene(), Room::Convent.scene(1));
        assert_ne!(c.scene(), Room::Night.scene(1));
        c.journey.story.city.visited = true;
        assert_eq!(c.journey.story.entry(6), Some(Cue::GolemCharge));
        assert!(!c.journey.story.return_valid(20));
        c.journey.story.city.visited = false;
    }
}
#[test]
fn distinct_traders_draw_after_the_twelve_guaranteed_finds() {
    for seed in 0..128 {
        let [first, second, third] = [
            inventory::Stall::Smith,
            inventory::Stall::Unorna,
            inventory::Stall::Orvus,
        ]
        .map(|stall| inventory::merchant(seed, stall));
        assert_eq!(first, inventory::merchant(seed, inventory::Stall::Smith));
        assert_ne!(first, second);
        assert!(![first, second].contains(&third));
    }
}
#[test]
fn clay_is_not_worn_or_alive() {
    use vtm_game::rpg::dark_ages::Damage;
    let r = Resident::Maqqabah;
    let mut f = r.fighter();
    assert_eq!(r.blood(), 0);
    assert!(!f.vampire && !f.ghoul && f.armor == 0);
    assert_eq!(f.soak(Damage::Lethal, 0, false), 3);
    assert_eq!(f.soak(Damage::Lethal, 4, true), 3);
    let dice = f.attack_pool(Attack::Punch);
    f.wounds = 4;
    assert_eq!((f.penalty(), f.attack_pool(Attack::Punch)), (0, dice));
    assert_eq!(reward(21, 132), 400);
}
#[test]
fn a_blessing_leaves_one_shem_and_no_sin_check() {
    let mut s = Story::default();
    assert!(!s.north.valid(&s, 21));
    s.city.warning = Warning::AtOnce;
    s.floors.entry(21).or_default().defeated.push(132);
    assert!(!s.north.valid(&s, 21));
    s.north.shem = Shem::Ground([0.; 3]);
    s.north.blessing = true;
    assert!(!s.north.valid(&s, 21));
    s.north.shem = Shem::Carried;
    assert!(s.north.valid(&s, 21));
    assert_eq!(s.destination(21), Door(P(12)));
    assert_eq!(s.destination(18), Event(53));
    s.north.shem = Shem::Garinol;
    assert_eq!(s.north.reward(), 650);
    s.north.blessing = false;
    assert_eq!(s.north.reward(), 550);
}
#[test]
fn the_shem_recruits_once_and_the_reminder_never_pays() {
    let mut c = Campaign::default();
    c.journey.room = P(18);
    c.journey.vitae = Some(vitae::Vitae::christof(true));
    c.recruit_wilhem();
    c.recruit_serena();
    assert_eq!(c.party.size(), 2);
    c.journey.story.north.shem = Shem::Garinol;
    for _ in 0..2 {
        c.recruit_serena();
    }
    assert_eq!(c.party.size(), 3);
    let s = c.sheet(2);
    assert_eq!(s.party.lead, Person::Serena);
    assert_eq!(s.bag.count(Item::Flask), 4);
    let f = Gate::equipped_fighter(&s, 0);
    assert_eq!(
        (f.weapon, f.potence, f.fortitude, f.wits),
        (Weapon::Dagger, 0, 1, 4)
    );
    assert_eq!(s.vitae().unwrap().limits(), (13, 1));
    let story = &mut c.journey.story;
    story.court.progress = Commission::Ready;
    let xp = story.reward();
    story.court.progress = Commission::Window;
    assert_eq!(story.reward(), xp);
    assert!(!story.court_valid(17));
    assert!(story.court_valid(20));
    story.court.progress = Commission::Carrying;
    let sample = story.reward();
    story.court.progress = Commission::Delivered;
    assert_eq!(story.reward(), sample + 100);
}

/// Whom the original calls innocent: a tracked Cainite who kills one of these
/// loses Humanity there. Ours have to be the same people.
#[test]
#[ignore = "uses the local game archives"]
fn the_innocent_are_those_of_the_original() {
    use vtm_game::rpg::combat::data::ActorCombatData;
    /// The mark in the original's own list of names.
    const HUMANITYLOSS: u32 = 0x4000;
    let root = std::env::var_os("VTM_DATA").unwrap();
    let mut install = Install::open(std::path::Path::new(&root)).unwrap();
    let mut count = 0;
    for i in 6..=114 {
        let (level, src) = scene(i);
        let Ok(w) = install.chronicle_location(
            level.as_bytes(),
            (!src.is_empty()).then_some(src.as_bytes()),
            0,
            b"christof",
        ) else {
            continue;
        };
        for (k, t) in w.things.iter().enumerate() {
            let marked = ActorCombatData::from_mods(&t.modifiers).actor_flags & HUMANITYLOSS != 0;
            // Others with the mark only stand there and never fight.
            if let Some(kind) = occupant(i, k) {
                assert_eq!(kind.neutral(), marked, "{i} {level} {k} {kind:?}");
                count += usize::from(marked);
            }
        }
    }
    assert_eq!(count, 22);
}
