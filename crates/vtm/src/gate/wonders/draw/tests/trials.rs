//! Whatever is written on a find has to come true in the region where it was
//! found. Here it is played there, against every kind of foe.
use super::super::super::tests::clash;
use super::*;
use District::{Castle, Vienna};
use vtm_game::rpg::dark_ages::{Defense, Delivery, Fighter};

type Foe = (Kind, Role);
type Blow = (usize, usize, Attack, Defense);
const GUARDS: [Defense; 3] = [Defense::Dodge(0), Defense::Parry(0), Defense::Block(0)];

/// Everybody who fights Christof in this region.
fn roster(region: District) -> Vec<Foe> {
    if region == Mines {
        let mut all = vec![(Kind::WarGhoul, Role::WarGhoul), (Kind::Ahzra, Role::Ahzra)];
        for (kind, roles) in [
            (Kind::Rat, &[Role::Rat, Role::FeverRat][..]),
            (Kind::Leader, &[Role::Leader, Role::FeverLeader]),
            (Kind::Captain, &[Role::Captain, Role::FeverCaptain]),
            (
                Kind::Szlachta,
                &[
                    Role::Guard,
                    Role::Scout,
                    Role::Sentry,
                    Role::Hunter,
                    Role::Carrier,
                ],
            ),
        ] {
            all.extend(roles.iter().map(|&role| (kind, role)));
        }
        return all;
    }
    let here = |room: &u8| {
        let level = chronicle::scene(*room).0.to_ascii_lowercase();
        District::from_scene(&level) == region
    };
    let mut all = Vec::new();
    for room in (0..=255).filter(here) {
        for kind in (0..600).filter_map(|key| chronicle::occupant(room, key)) {
            let foe = (kind, Role::ordinary(kind, 1));
            if !kind.neutral() && !all.contains(&foe) {
                all.push(foe);
            }
        }
    }
    all
}

/// Puts this copy on, with mail, shield and blade where it leaves room.
fn dress(bag: &mut inventory::Bag, p: Piece) {
    let slot = p.item.slot().unwrap();
    let held = matches!(slot, Slot::Main | Slot::Off | Slot::Ranged);
    for (item, room) in [(Item::Mail, slot != Slot::Body), (Item::Shield, !held)] {
        if room {
            bag.add(item, 1);
            assert!(bag.put_on(item, 0));
        }
    }
    if bag.count(p.item) == 0 {
        bag.add(p.item, 1);
    }
    bag.pieces.0.push(p);
    assert!(bag.put_on(p.item, p.mark), "{p:?}");
    // Not a load that would cost him anything.
    if slot == Slot::Ranged {
        bag.add(Item::Arrow, 40);
    }
    if let Some(gun) = p.item.gun() {
        bag.add(gun.ammo(), 60);
        bag.reload(gun);
    }
    assert!(bag.valid(), "{p:?}");
}

/// Christof with this copy against three foes of one kind in the third round.
/// In the mines he is mortal and alone, later a friend stands beside him.
fn stage(p: Piece, foe: Foe) -> (Gate, Handle) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut c = Campaign::default();
    if p.district != Mines {
        c.journey.vitae = Some(vitae::Vitae {
            pool: 4,
            ..vitae::Vitae::christof(true)
        });
        c.recruit_wilhem();
        c.party.others[0].willpower = 3;
    }
    c.willpower = 3;
    dress(&mut c.bag, p);
    let mut g = Gate::new(47, c, None);
    g.map = nav::Map::practice_floor();
    for i in 0..g.team() {
        let sheet = g.campaign.sheet(i);
        let at = [0., 50. * i as f32, 0.];
        let mut u = Unit::new(i as i32 + 1, i + 1, Kind::Christof, at, 0);
        u.f = Gate::equipped_fighter(&sheet, 2 * i as u8);
        u.person = Some(sheet.party.lead);
        g.units.push(u);
    }
    g.turns = (1..g.team()).map(|_| Default::default()).collect();
    g.round = 3;
    face(&mut g, foe);
    (g, h)
}
/// Puts three fresh foes of this kind in the place of the last ones.
fn face(g: &mut Gate, (kind, role): Foe) {
    g.units.truncate(g.team());
    for (n, y) in [0., 58., -58.].into_iter().enumerate() {
        let mut u = Unit::new(11 + n as i32, 900 + n, kind, [40., y, 0.], 0);
        u.assign(role, &g.campaign);
        u.condition.facing = [-1., 0.];
        g.units.push(u);
    }
    for u in &mut g.units {
        u.engaged = true;
        u.rating = u.f.initiative(1).1;
    }
    g.hud.views.visible = vec![true; g.units.len()];
    line_up(g);
}
/// Scores apart, so that every blow is settled at once.
fn line_up(g: &mut Gate) {
    for (i, u) in g.units.iter_mut().enumerate() {
        u.score = 30 - i as i16;
    }
    g.order = (0..g.units.len()).collect();
    (g.turn, g.phase, g.pending, g.timer) = (0, Phase::Player, None, 0);
}

type Photo = (Vec<(Fighter, Condition, u8, bool, bool, Pos)>, Rules);
fn photo(g: &Gate) -> Photo {
    let units = g.units.iter();
    let units = units.map(|u| (u.f, u.condition.clone(), u.blood, u.acted, u.engaged, u.at));
    (units.collect(), g.rules.clone())
}
fn restore(g: &mut Gate, (units, rules): &Photo) {
    for (u, was) in g.units.iter_mut().zip(units) {
        (u.f, u.condition, u.blood, u.acted, u.engaged, u.at) = was.clone();
    }
    g.rules = rules.clone();
    line_up(g);
}
fn dice(seed: u64) -> impl FnMut() -> u8 {
    let mut d = mix(seed);
    move || {
        d = mix(d);
        (d % 10) as u8 + 1
    }
}

/// Puts everybody where this trigger can happen and names the foe it is about.
fn prepare(g: &mut Gate, cue: Cue) -> Option<usize> {
    use Cue::*;
    let team = g.team();
    let foe = (team..g.units.len()).find(|&i| g.units[i].alive())?;
    (g.rules.extra, g.rules.grip) = (None, None);
    let attack = match cue {
        Second => Some(g.primary()),
        Counter => Some(Attack::Riposte),
        _ => None,
    };
    g.rules.extra = attack.map(|attack| tactics::Follow {
        attack,
        step: 2,
        target: foe,
        fixed: true,
        forecast: None,
        relic: None,
    });
    g.rules.riposte_ok = cue == Counter;
    g.rules.willpower = cue == Spend;
    if cue == Start {
        g.round = 1;
    }
    let (round, u) = (g.round, &mut g.units[HERO]);
    let half = u.f.health().div_ceil(2);
    (u.f.bashing, u.f.aggravated) = (0, 0);
    u.f.wounds = match cue {
        First | Pure => 0,
        Brink => half - 1,
        Hurt => half,
        _ => 1,
    };
    u.acted = cue == Brave;
    u.at = [0.; 3];
    u.condition.prone = false;
    u.condition.facing = [1., 0.];
    u.condition.moved = if cue == Charge { 2. * METRE } else { 0. };
    if cue == Fang {
        (u.condition.bite, u.condition.bite_foe) = (round, Some(foe));
    }
    for i in team..g.units.len() {
        g.units[i].engaged = cue != Duel || i == foe;
    }
    // Two Teutons side by side cover each other. A second blow is hard enough
    // without two more foes in reach.
    let alone = matches!(cue, Behind | Second | Counter);
    spread(g, foe, if alone { 200. } else { 58. });
    let u = &mut g.units[foe];
    u.acted = cue == Last;
    u.at = match cue {
        Long => [11. * METRE, 0., 0.],
        // A bow needs a little room.
        Ranged => [150., 0., 0.],
        _ => [40., 0., 0.],
    };
    u.condition.facing = [if cue == Behind { 1. } else { -1. }, 0.];
    u.f.wounds = match cue {
        Fresh => 0,
        Chase => u.f.wounds.max(1),
        Finish => u.f.health() - 2,
        _ => u.f.wounds,
    };
    if cue == Fresh {
        (u.f.bashing, u.f.aggravated) = (0, 0);
    }
    g.target = Some(foe);
    Some(foe)
}

/// Places the two other foes this far to the left and to the right.
fn spread(g: &mut Gate, foe: usize, y: f32) {
    let others = (g.team()..g.units.len()).filter(|&i| i != foe);
    for (i, side) in others.zip([1., -1.]) {
        g.units[i].at = [40., side * y, 0.];
    }
}

/// What this foe can do to him from where it stands. Fire, glass and shrapnel
/// do not count, they do fixed damage.
fn theirs(g: &Gate, foe: usize) -> Vec<Attack> {
    use Attack::*;
    let mut all = vec![g.plain_attack(foe).0];
    if let Some((k, Ok(_))) = g.signature(foe) {
        all.push(k);
    }
    all.extend(g.shots(foe));
    all.retain(|k| !matches!(k, Jet | Grenade | Vial | Water | Stake | StakeBolt));
    all
}

/// The blows that could wake this trigger, as the game would allow them now.
fn blows(g: &Gate, cue: Cue, foe: usize) -> Vec<Blow> {
    use Cue::*;
    let answers = |guards: &[Defense]| -> Vec<Blow> {
        let each = theirs(g, foe).into_iter();
        each.flat_map(|k| guards.iter().map(move |&d| (foe, HERO, k, d)))
            .collect()
    };
    if cue.side() == Side::Defend {
        return match cue {
            Dodge => answers(&GUARDS[..1]),
            Parry => answers(&GUARDS[1..2]),
            Block => answers(&GUARDS[2..]),
            Draw | Turn => answers(&GUARDS),
            _ => answers(&[Defense::None]),
        };
    }
    let own = g.primary();
    let way = own.aimed().map_or(Delivery::Melee, |(way, ..)| way);
    let aim = |zone| Attack::called(way, zone, false);
    let kind = match cue {
        Head => aim(Location::Head),
        Leg => aim(Location::Leg),
        Arm => aim(Location::Arm),
        Hand => aim(Location::Hand),
        Heart => aim(Location::Heart),
        Eye => aim(Location::Eye),
        Gap => Attack::called(way, Location::Body, true),
        Great => Attack::Great,
        Sweep => Attack::Sweep,
        Kick => Attack::Kick,
        Punch => Attack::Punch,
        Grab => Attack::Clinch,
        Fang => Attack::Bite,
        Counter => Attack::Riposte,
        _ => own,
    };
    let guards = if cue == Rebuff {
        &GUARDS[..]
    } else {
        &[Defense::None]
    };
    let mut all: Vec<_> = guards.iter().map(|&d| (HERO, foe, kind, d)).collect();
    all.retain(|_| g.possible(kind, foe));
    if cue == Counter {
        // A parry strikes back at a bare hand by itself.
        all.extend(answers(&GUARDS[1..2]));
    }
    all
}

/// Rolls until the trigger goes off and leaves the wound behind.
fn occasion(g: &mut Gate, cue: Cue) -> Option<usize> {
    let foe = prepare(g, cue)?;
    let ready = photo(g);
    for (who, to, kind, defense) in blows(g, cue, foe) {
        for seed in 1..=250 {
            let s = clash(g, (who, to), kind, defense, dice(seed));
            let follow = g.rules.extra.is_some();
            let e = Effect {
                reeled: false,
                follow,
                who,
                to,
                kind,
                s,
            };
            if cue.matches(g, &e, HERO, foe) {
                let round = g.round;
                g.units[e.victim()].suffer(e.s.damage_type, e.s.lost, round);
                return Some(foe);
            }
            restore(g, &ready);
        }
    }
    None
}

/// Whether the gift does anything right after that blow. A wearer who limps
/// and has lost his balance is common enough in a fight. To strike twice he
/// needs all his dice and no third foe in his way.
fn granted(g: &mut Gate, foe: usize, item: Item, rule: Rule) -> bool {
    let (ready, campaign) = (photo(g), g.campaign.clone());
    let round = g.round;
    if rule.gift == Gift::Again {
        spread(g, foe, 200.);
    } else {
        g.units[HERO].condition.crippled = 1;
        g.units[HERO].condition.unbalance(round);
    }
    g.fire_wonders(vec![Pulse {
        actor: HERO,
        foe,
        item,
        rule,
        socket: false,
    }]);
    let done = g.units[HERO].condition.imprint.spent & rule.gift.bit() != 0;
    restore(g, &ready);
    g.campaign = campaign;
    done
}

/// Plays real blows until this line has given its gift. A light coat can break
/// from the same blow, so it counts only while he still wears the piece.
fn collect(g: &mut Gate, h: &Handle, rule: Rule) -> bool {
    let Some(foe) = prepare(g, rule.cue) else {
        return false;
    };
    let (ready, campaign) = (photo(g), g.campaign.clone());
    for (who, to, kind, defense) in blows(g, rule.cue, foe) {
        for seed in 1..=80 {
            g.rng = mix(seed).max(1);
            g.pending = Some(Impact {
                who,
                to,
                kind,
                defense,
            });
            g.phase = Phase::Resolve;
            choice::tests::step(g, h);
            let given = g.units[HERO].condition.imprint.spent & rule.gift.bit() != 0;
            if given && g.equipped_rules(HERO).any(|(_, r, _)| r == rule) {
                g.phase = Phase::Player;
                return true;
            }
            restore(g, &ready);
            g.campaign = campaign.clone();
        }
    }
    false
}

/// Every trigger with every gift it can lead to, on every kind of gear.
fn play(region: District) {
    let foes = roster(region);
    assert!(foes.len() > 4, "{region:?} {foes:?}");
    let mut broken = Vec::new();
    for p in hosts(region) {
        for cue in p.cues().filter(|&c| (c as usize) < OLD_CUES) {
            // Daybreak answers no blow, it is part of one. See `dawn`.
            let mut left: Vec<_> = [false, true]
                .into_iter()
                .flat_map(|wonder| p.gifts(wonder, cue))
                .filter(|&g| (g as usize) < OLD_GIFTS && g != Gift::Sun)
                .collect();
            for &foe in &foes {
                let (mut g, _) = stage(p, foe);
                if let Some(t) = occasion(&mut g, cue) {
                    left.retain(|&gift| !granted(&mut g, t, p.item, Rule { cue, gift }));
                }
                if left.is_empty() {
                    break;
                }
            }
            if !left.is_empty() {
                broken.push(format!("{:?} {cue:?} {left:?}", p.item));
            }
        }
    }
    assert!(broken.is_empty(), "{region:?}\n{}", broken.join("\n"));
}

#[test]
fn every_line_of_the_mines_comes_true() {
    play(Mines);
}
#[test]
fn every_line_of_prague_comes_true() {
    play(Prague);
}
#[test]
fn every_line_of_vienna_comes_true() {
    play(Vienna);
}
#[test]
fn every_line_of_the_castle_comes_true() {
    play(Castle);
}
#[test]
fn every_line_of_london_comes_true() {
    play(London);
}
#[test]
fn every_line_of_new_york_comes_true() {
    play(District::NewYork);
}

/// A copy for every link between two old lines that this region writes.
fn links(region: District) -> HashMap<(Gift, Cue), (Piece, [Rule; 2])> {
    let old = |r: Rule| (r.cue as usize) < OLD_CUES && (r.gift as usize) < OLD_GIFTS;
    let mut all = HashMap::new();
    for host in hosts(region) {
        for quality in [Quality::Epic, Quality::Relic] {
            for p in copies(host.item, region, quality).take(150) {
                let [a, b] = lines(p)[..] else {
                    panic!("{p:?}")
                };
                if old(a) && old(b) && b.gift != Gift::Sun {
                    all.entry((a.gift, b.cue)).or_insert((p, [a, b]));
                }
            }
        }
    }
    all
}

/// Every link in a real fight, set up in one round and collected in the next.
/// The second blow may come from somebody else than the first.
fn chain(region: District) {
    let foes = roster(region);
    let mut broken = Vec::new();
    for (link, (p, [first, second])) in links(region) {
        let mut half = String::new();
        let works = foes.iter().any(|&foe| {
            let first_foe = foe;
            let (mut g, h) = stage(p, foe);
            if !collect(&mut g, &h, first) {
                return false;
            }
            half += &format!("{foe:?} ");
            // One gift a round. The second line waits for the next one.
            assert!(!g.hero().condition.imprint.allows(second.gift, g.round));
            g.round_start();
            line_up(&mut g);
            assert!(g.hero().condition.imprint.allows(second.gift, g.round));
            // He walks up to the foe.
            g.units[HERO].condition.travel_budget(6., false);
            let (hero, rules) = (photo(&g), g.campaign.clone());
            [first_foe].iter().chain(&foes).any(|&foe| {
                restore(&mut g, &hero);
                g.campaign = rules.clone();
                if foe != first_foe {
                    face(&mut g, foe);
                }
                collect(&mut g, &h, second)
            })
        });
        if !works {
            broken.push(format!(
                "{link:?} {:?} {first:?} {second:?} first ok: {half}",
                p.item
            ));
        }
    }
    assert!(broken.is_empty(), "{region:?}\n{}", broken.join("\n"));
}

#[test]
fn pairs_of_the_mines_hand_over_in_a_real_fight() {
    chain(Mines);
}
#[test]
fn pairs_of_prague_hand_over_in_a_real_fight() {
    chain(Prague);
}
#[test]
fn pairs_of_vienna_hand_over_in_a_real_fight() {
    chain(Vienna);
}
#[test]
fn pairs_of_the_castle_hand_over_in_a_real_fight() {
    chain(Castle);
}
#[test]
fn pairs_of_london_hand_over_in_a_real_fight() {
    chain(London);
}
#[test]
fn pairs_of_new_york_hand_over_in_a_real_fight() {
    chain(District::NewYork);
}

/// Daybreak is part of the blow itself. It comes alone or closes a pair.
#[test]
fn daybreak_burns_somebody_in_every_region() {
    let dawn = Rule {
        cue: Cue::Clean,
        gift: Gift::Sun,
    };
    for region in REGIONS {
        let Some(host) = hosts(region).into_iter().find(|&p| Gift::Sun.fits(p)) else {
            // Nobody finds a blade in New York.
            assert_eq!(region, District::NewYork);
            continue;
        };
        for quality in [Quality::Rare, Quality::Relic] {
            let p = copies(host.item, region, quality)
                .find(|&p| lines(p).last() == Some(&dawn))
                .unwrap();
            assert_eq!(p.paired(), quality == Quality::Relic);
            let burns = roster(region).into_iter().any(|foe| {
                let (mut g, h) = stage(p, foe);
                collect(&mut g, &h, dawn)
            });
            assert!(burns, "{p:?}");
        }
    }
    // It has nothing to hand over, so it never opens one.
    for region in REGIONS {
        for p in hosts(region) {
            assert!(p.openers(true, false).all(|g| g != Gift::Sun));
        }
    }
}

/// Wilhem carries the pair. Christof has no part in it.
#[test]
fn a_friend_plays_both_lines_across_a_saved_game() {
    let p = copies(Item::Sword, Prague, Quality::Epic)
        .find(|&p| {
            let [a, b] = lines(p)[..] else {
                panic!("{p:?}")
            };
            (a.cue, a.gift, b.cue, b.gift) == (Cue::Touch, Gift::Flare, Cue::Clean, Gift::Edge)
        })
        .unwrap();
    let (mut g, h) = relics::tests::fight(&[Kind::Resident(Resident::BoneSword)]);
    let bag = g.kit_bag_mut(1);
    bag.add(p.item, 1);
    bag.pieces.0.push(p);
    assert!(bag.put_on(p.item, p.mark) && bag.valid());
    g.refit(&h, 1);
    let spent = |g: &Gate, i: usize| g.units[i].condition.imprint.spent;
    // He strikes until this gift is given, and again if it should not be.
    let swing = |g: &mut Gate, gift: Gift| {
        let (ready, campaign) = (photo(g), g.campaign.clone());
        for seed in 1..=60 {
            g.rng = mix(seed).max(1);
            g.pending = Some(Impact {
                who: 1,
                to: 2,
                kind: Attack::Strike,
                defense: Defense::None,
            });
            g.phase = Phase::Resolve;
            choice::tests::step(g, &h);
            if spent(g, 1) & gift.bit() != spent_before(&ready) & gift.bit() {
                line_up(g);
                return true;
            }
            restore(g, &ready);
            g.campaign = campaign.clone();
        }
        false
    };
    assert!(swing(&mut g, Gift::Flare));
    assert!(!swing(&mut g, Gift::Edge), "one gift a round");
    let before = spent(&g, 1);
    resume::tests::reloaded(&mut g);
    assert_eq!(spent(&g, 1), before);
    assert!(
        g.kit_bag(1)
            .by_mark(p.mark)
            .is_some_and(|q| lines(q) == lines(p))
    );
    g.round_start();
    line_up(&mut g);
    assert!(swing(&mut g, Gift::Edge));
    assert_eq!(spent(&g, HERO), 0);
    // Both are used up for this fight.
    for later in 1..4 {
        let c = g.units[1].condition.imprint;
        assert!(!c.allows(Gift::Flare, g.round + later) && !c.allows(Gift::Edge, g.round + later));
    }
}
fn spent_before((units, _): &Photo) -> u64 {
    units[1].1.imprint.spent
}

/// How often he outlives these blows at his last health level and collects.
fn outlived(g: &mut Gate, h: &Handle, rule: Rule) -> usize {
    let Some(foe) = prepare(g, rule.cue) else {
        return 0;
    };
    g.units[HERO].f.wounds = g.units[HERO].f.health() - 1;
    let (ready, campaign) = (photo(g), g.campaign.clone());
    let mut n = 0;
    for (who, to, kind, defense) in blows(g, rule.cue, foe) {
        for seed in 1..=80 {
            g.rng = mix(seed).max(1);
            g.pending = Some(Impact {
                who,
                to,
                kind,
                defense,
            });
            g.phase = Phase::Resolve;
            choice::tests::step(g, h);
            n += usize::from(g.units[HERO].condition.imprint.spent & rule.gift.bit() != 0);
            restore(g, &ready);
            g.campaign = campaign.clone();
        }
    }
    n
}

/// How often the trigger goes off in these many rolls.
fn luck(g: &mut Gate, cue: Cue) -> usize {
    let Some(foe) = prepare(g, cue) else {
        return 0;
    };
    let ready = photo(g);
    let mut all = blows(g, cue, foe);
    if cue.side() == Side::Attack && cue != Cue::Counter {
        // He does not only fight foes who stand still.
        let dodged: Vec<_> = all
            .iter()
            .map(|&(a, b, k, _)| (a, b, k, GUARDS[0]))
            .collect();
        all.extend(dodged);
    }
    let mut n = 0;
    for (who, to, kind, defense) in all {
        for seed in 1..=300 {
            let s = clash(g, (who, to), kind, defense, dice(seed));
            let follow = g.rules.extra.is_some();
            let e = Effect {
                reeled: false,
                follow,
                who,
                to,
                kind,
                s,
            };
            n += usize::from(cue.matches(g, &e, HERO, foe));
            restore(g, &ready);
        }
    }
    n
}

#[test]
fn the_first_line_makes_the_trigger_of_the_second_more_likely() {
    use Gift::*;
    let mut all = HashMap::new();
    for region in REGIONS {
        for (link, (p, lines)) in links(region) {
            all.entry(link).or_insert((region, p, lines[1]));
        }
    }
    assert_eq!(all.len(), 42, "{:?}", all.keys());
    let mut idle = Vec::new();
    for ((gift, cue), (region, p, second)) in all {
        let helped = roster(region).into_iter().any(|foe| {
            let after = |set: bool| {
                let (mut g, h) = stage(p, foe);
                let t = g.team();
                g.units[HERO].f.wounds = 1;
                g.units[t].f.wounds = 1;
                let walk = |g: &mut Gate, i: usize| g.units[i].condition.travel_budget(6., false);
                if set {
                    assert!(g.grant(HERO, t, gift).is_some(), "{gift:?} {foe:?}");
                    if gift == Return {
                        // It answers a wound. This one still lands this round.
                        let strike = |g: &mut Gate, seed| {
                            clash(g, (t, HERO), g.plain_attack(t).0, Defense::None, dice(seed))
                        };
                        let ready = photo(&g);
                        for seed in 1..=200 {
                            if strike(&mut g, seed).lost > 0 {
                                break;
                            }
                            restore(&mut g, &ready);
                        }
                    }
                }
                g.round_start();
                line_up(&mut g);
                match (gift, cue) {
                    // Four more metres to run up or to get round a foe.
                    (Rush, _) => walk(&mut g, HERO) as usize,
                    // Whoever is slowed down stays at a distance.
                    (Check, _) => 2000 - walk(&mut g, t) as usize,
                    // The pull itself brings no die. Both foes stay close.
                    (Twins, Cue::Crowd) => usize::from(set),
                    // The ward stops part of a wound that would end him.
                    (Brace, _) => outlived(&mut g, &h, second),
                    _ => luck(&mut g, cue),
                }
            };
            after(true) > after(false)
        });
        if !helped {
            idle.push(format!("{gift:?} {cue:?} {region:?} {:?}", p.item));
        }
    }
    assert!(idle.is_empty(), "\n{}", idle.join("\n"));
}

#[test]
fn a_region_leaves_out_what_nobody_there_can_do() {
    use Cue::*;
    for region in REGIONS {
        let foes = roster(region);
        // One piece for each kind of trigger.
        for (item, cue) in [
            (Item::Boots, Ranged),
            (Item::Mail, Steel),
            (Item::Amulet, Mortal),
            (Item::Amulet, Fang),
        ] {
            let p = copies(item, region, Quality::Fine).next().unwrap();
            let seen = foes
                .iter()
                .any(|&foe| occasion(&mut stage(p, foe).0, cue).is_some());
            assert_eq!(seen, cue.happens(region), "{region:?} {cue:?}");
        }
    }
}
