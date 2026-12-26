//! A blow at a part of the body, chosen under a real hand.
use super::*;
use crate::gate::{
    Attack, FireMode, Gun, HERO, Item, Location,
    targeting::Origin,
    ui::{
        look::words,
        view::choice::{
            self, ChoiceView, GROUND, Kind,
            called::{self, PARTS},
            row,
        },
        world::{Held, Pointed},
    },
};

fn shown(t: &Table) -> Option<ChoiceView> {
    let v = choice::view(&t.g, &t.g.ui.screen)?;
    (v.kind == Kind::Aim).then_some(v)
}
/// The foe, the marked part, and whether the blow goes for a gap.
fn marked(t: &Table) -> Option<(usize, Location, bool)> {
    let Panel::Targeting(i, k, _) = t.g.panel else {
        return None;
    };
    let (_, part, gap) = k.aimed()?;
    Some((i, part, gap))
}
/// What the last blow went for.
fn struck(t: &Table) -> Option<(Location, bool)> {
    let (_, part, gap) = t.g.hud.world.last?.0.aimed()?;
    Some((part, gap))
}
fn ready(t: &mut Table, foe: usize, k: Attack) {
    t.g.act(&t.h, Action::Body(foe, k));
    assert!(marked(t).is_some(), "{}", t.g.note);
    // Until then a key may have been meant for something else.
    t.wait(400);
}
/// The box for a foe within reach, who wears so much armour.
fn begun(armour: u8) -> (Table, usize, Point) {
    let mut t = Table::duel();
    t.wait(400);
    let (foe, at) = t.foe();
    t.g.units[foe].f.armor = armour;
    ready(&mut t, foe, Attack::Strike);
    (t, foe, at)
}
fn click_at(t: &mut Table, at: Point) {
    t.to(at);
    t.frame();
    t.push(LEFT);
}

/// Every part of the body is one button and tells the same chance as the menu.
#[test]
fn every_part_has_a_chance_of_its_own() {
    let (mut t, foe, _) = begun(2);
    assert!(!t.g.ui.windows.any());
    let v = shown(&t).expect("the box");
    assert_eq!(
        v.rows.len(),
        PARTS + 2,
        "the parts, the switch, the way back"
    );
    assert_eq!(v.hot, Some(0), "the body is the start");
    for (r, part) in v.rows.iter().zip(Location::ALL) {
        assert!(r.off.is_none(), "{part:?}: {:?}", r.off);
        let k = Attack::called(Attack::Strike.aimed().unwrap().0, part, false);
        assert_eq!(r.act, Action::Against(foe, k));
        let aim = t.g.aim(&t.h, Pointed::at(r.act), Held::default());
        let told = aim.chance.map(crate::gate::figures::hundredths);
        assert!(
            told.is_some() && r.chance == told,
            "{part:?}: {told:?} {:?}",
            r.chance
        );
    }
    let chance = |n: usize| v.rows[n].chance.unwrap();
    assert!(
        chance(0) > chance(5),
        "an eye is harder to hit than the body"
    );
    // The bar cannot be used by mistake meanwhile.
    assert!(t.g.ui.spot(Id::Bar(0)).is_none() && t.g.ui.spot(END).is_none());
}

#[test]
fn one_click_strikes_the_part() {
    let (mut t, _, _) = begun(0);
    let v = shown(&t).unwrap();
    assert_eq!(v.rows.len(), PARTS + 1, "without armour there is no switch");
    t.click(row(2));
    assert_eq!(t.g.panel, Panel::World);
    assert!(
        t.g.hero().acted || t.g.phase == Phase::Resolve,
        "{}",
        t.g.note
    );
    assert_eq!(struck(&t), Some((Location::Arm, false)));
}

#[test]
fn numbers_arrows_and_enter_do_the_same() {
    let (mut t, _, _) = begun(0);
    t.key(Dik(4));
    assert_eq!(struck(&t), Some((Location::Arm, false)), "{}", t.g.note);

    let (mut t, foe, _) = begun(0);
    t.key(Dik::RIGHT);
    t.key(Dik::DOWN);
    t.key(Dik::RIGHT);
    t.key(Dik::LEFT);
    assert_eq!(marked(&t), Some((foe, Location::Arm, false)));
    assert!(!t.g.hero().acted);
    t.key(Dik::RETURN);
    assert_eq!(struck(&t), Some((Location::Arm, false)), "{}", t.g.note);
}

/// Esc and the button cost nothing.
#[test]
fn the_way_back_is_free() {
    let ways: [fn(&mut Table); 2] = [|t| t.key(Dik::ESCAPE), |t| t.click(row(PARTS))];
    for way in ways {
        let (mut t, _, _) = begun(0);
        way(&mut t);
        assert_eq!(t.g.panel, Panel::World);
        assert!(shown(&t).is_none() && !t.g.ui.windows.any());
        assert!(!t.g.hero().acted && struck(&t).is_none());
        assert_eq!(t.g.phase, Phase::Player);
    }
}

/// The gap is a switch: the marked part stays, bare parts do not care.
#[test]
fn a_gap_in_the_armour_can_be_chosen() {
    let (mut t, foe, _) = begun(2);
    t.key(Dik::RIGHT);
    t.key(Dik::RIGHT);
    let plain = shown(&t).unwrap();
    t.key(Dik::G);
    assert_eq!(marked(&t), Some((foe, Location::Arm, true)));
    let gap = shown(&t).unwrap();
    assert!(gap.rows[PARTS].on && gap.hot == Some(2));
    assert_eq!(
        (&*plain.rows[2].note, &*gap.rows[2].note),
        ("Armour 2", "Gap")
    );
    assert_eq!(
        (&*plain.rows[4].note, &*gap.rows[4].note),
        (called::BARE, called::BARE)
    );
    assert!(gap.rows[2].chance <= plain.rows[2].chance);
    assert_eq!(gap.rows[4].chance, plain.rows[4].chance);
    t.click(row(PARTS));
    assert_eq!(marked(&t), Some((foe, Location::Arm, false)), "off again");
    t.click(row(PARTS));
    t.key(Dik::RETURN);
    assert_eq!(struck(&t), Some((Location::Arm, true)), "{}", t.g.note);
}

/// A click on the foe goes for the part the pointer has marked last.
#[test]
fn a_click_on_the_foe_strikes_the_marked_part() {
    let (mut t, foe, at) = begun(0);
    t.over(row(4));
    t.wait(50);
    assert_eq!(marked(&t), Some((foe, Location::Hand, false)));
    click_at(&mut t, at);
    assert_eq!(struck(&t), Some((Location::Hand, false)), "{}", t.g.note);
}

/// Space ends no turn and the ground takes no step while a part is chosen.
#[test]
fn nothing_happens_by_accident() {
    let (mut t, foe, _) = begun(0);
    let turn = (t.g.round, t.g.turn, t.g.hero().at);
    t.key(Dik::SPACE);
    t.key(Dik(9));
    let ground = (0..40)
        .map(|n| [40. + 30. * n as f32, 300.])
        .find(|&at| t.at(at) == Id::World)
        .expect("free ground");
    click_at(&mut t, ground);
    t.wait(400);
    assert_eq!((t.g.round, t.g.turn, t.g.hero().at), turn);
    assert_eq!(marked(&t).map(|m| m.0), Some(foe));
    assert!(!t.g.hero().acted);
}

/// Whoever opens the bag has put the blow away. It costs nothing.
#[test]
fn a_window_takes_the_place_of_the_box() {
    let (mut t, _, _) = begun(0);
    t.key(Dik::I);
    t.wait(400);
    assert!(t.g.ui.windows.open(Win::Character) && shown(&t).is_none());
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert!(!t.g.ui.windows.any() && shown(&t).is_none());
    assert_eq!((t.g.panel, t.g.hero().acted), (Panel::World, false));
}

/// A window that stood there before stays. Esc closes it first, then the box.
#[test]
fn a_window_beside_the_box_goes_first() {
    let mut t = Table::duel();
    // The large window may lie over the foe, so he is looked for before.
    let (foe, _) = t.foe();
    t.key(Dik::I);
    t.wait(400);
    ready(&mut t, foe, Attack::Strike);
    assert!(t.g.ui.windows.open(Win::Character) && shown(&t).is_some());
    t.key(Dik::ESCAPE);
    t.wait(400);
    assert!(
        !t.g.ui.windows.any() && shown(&t).is_some(),
        "the box stays"
    );
    t.key(Dik::ESCAPE);
    assert_eq!(t.g.panel, Panel::World);
    assert!(!t.g.ui.windows.any() && !t.g.hero().acted);
}

/// What cannot be done says why and the box stays.
#[test]
fn a_refused_part_keeps_the_box_open() {
    let (mut t, foe, _) = begun(0);
    t.g.units[HERO].acted = true;
    t.g.hud.world.called = None;
    t.wait(50);
    let v = shown(&t).unwrap();
    assert!(v.rows[..PARTS].iter().all(|r| r.off.is_some()));
    let facts = called::facts(&t.g).unwrap();
    assert!(facts.warn.is_some_and(|w| w.1));
    t.click(row(1));
    t.key(Dik(3));
    assert_eq!(marked(&t).map(|m| m.0), Some(foe));
    assert!(struck(&t).is_none());
}

/// A sweep has no parts: one button fires, and it names a friend in the way.
#[test]
fn a_sweep_is_one_button() {
    for mode in [FireMode::Auto, FireMode::Strafe] {
        let mut t = Table::duel();
        t.wait(400);
        let (foe, _) = t.foe();
        let b = &mut t.g.campaign.bag;
        b.add(Item::Smg, 1);
        b.add(Item::Nine, 48);
        b.equip(Item::Smg);
        b.reload(Gun::Smg);
        b.ranged = true;
        let k = Gun::Smg.shot(mode);
        t.g.panel = Panel::Targeting(foe, k, Origin::World);
        t.wait(400);
        let v = shown(&t).expect("the box");
        assert_eq!(v.rows.len(), 2);
        assert_eq!(v.hot, Some(0));
        t.key(Dik(3));
        assert!(marked(&t).is_some(), "a number means nothing here");
    }
}

/// Every word of the box is whole, at every size of the picture.
#[test]
fn every_word_fits() {
    let shapes: [album::Shape; 6] = [
        ((1920, 1080), 100),
        ((1280, 720), 100),
        ((1280, 960), 100),
        ((2560, 1600), 100),
        ((1920, 1080), 150),
        ((2560, 1440), 200),
    ];
    let mut faults = Vec::new();
    for shape in shapes {
        for armour in [0, 3] {
            let mut t = Table::shaped("world fight", Fill::Full, shape, |g| {
                let foe = g.team();
                let [x, y, z] = g.units[0].at;
                g.units[foe].at = [x + 45., y, z];
                g.units[foe].engaged = true;
                g.target = Some(foe);
            });
            let foe = t.g.team();
            t.g.units[foe].f.armor = armour;
            ready(&mut t, foe, Attack::Strike);
            for n in 0..PARTS {
                t.over(row(n));
                t.wait(50);
                let said = words::listen(|| t.frame());
                let [x, y, w, h] = t.spot(GROUND).rect;
                for s in &said {
                    let [a, b, c, d] = s.rect;
                    let inside = a >= x && b >= y && a + c <= x + w + 1. && b + d <= y + h + 1.;
                    if inside && (s.shown != s.whole || s.clipped) {
                        faults.push(format!("{shape:?} {armour} {n}: {:?}", s.whole));
                    }
                }
            }
        }
    }
    faults.dedup();
    assert!(faults.is_empty(), "{faults:#?}");
}
const SHOTS: &[album::Shot] = &[
    ("called", "world fight", Fill::Full, |t| {
        let foe = t.g.team();
        t.g.units[foe].f.armor = 0;
        let [x, y, z] = t.g.units[0].at;
        t.g.units[foe].at = [x + 45., y, z];
        ready(t, foe, Attack::Strike);
        t.over(row(5));
    }),
    ("called armour", "world fight", Fill::Full, |t| {
        let foe = t.g.team();
        t.g.units[foe].f.armor = 3;
        let [x, y, z] = t.g.units[0].at;
        t.g.units[foe].at = [x + 45., y, z];
        ready(t, foe, Attack::Strike);
        t.key(Dik::RIGHT);
        t.key(Dik::RIGHT);
        t.key(Dik::G);
    }),
];
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album::album(SHOTS);
}
