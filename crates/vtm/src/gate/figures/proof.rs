//! The proof that every figure is what the fight rolls. Random fighters meet
//! random foes. The rules that resolve a blow roll it, and the figures have to
//! name the same dice.
use super::body::Trait;
use super::*;
use party::Partner;
use std::collections::HashSet;
use vtm_game::rpg::dark_ages::{UNKNOWN, strike};

/// Seeded chance, so that a failure can be repeated.
pub(super) struct Dice(pub u64);
impl Dice {
    pub fn below(&mut self, n: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as u32) % n
    }
    fn upto(&mut self, n: u8) -> u8 {
        self.below(u32::from(n) + 1) as u8
    }
    /// Once in six.
    fn rarely(&mut self) -> bool {
        self.below(6) == 0
    }
    fn some(&mut self, n: u8) -> u8 {
        if self.rarely() {
            1 + self.upto(n - 1)
        } else {
            0
        }
    }
}

/// Four members and three kinds of foes in the middle of a fight.
pub(super) fn company() -> Gate {
    let mut g = Gate::new(1, Campaign::default(), None);
    g.campaign.party.others = Partner::cast(false);
    g.turns = vec![Default::default(); g.team() - 1];
    for i in 0..g.team() {
        let mut u = Unit::new(1 + i as i32, i, Kind::Christof, [0., 30. * i as f32, 0.], 0);
        let c = g.campaign.sheet(i);
        u.person = Some(c.party.lead);
        u.f = Gate::equipped_fighter(&c, 0);
        g.units.push(u);
    }
    for (n, kind) in [Kind::Leader, Kind::Captain, Kind::WarGhoul]
        .into_iter()
        .enumerate()
    {
        let i = g.units.len();
        let at = [1.2 * METRE, 60. * n as f32, 0.];
        g.units.push(Unit::new(1 + i as i32, 100 + i, kind, at, 0));
    }
    for (i, u) in g.units.iter_mut().enumerate() {
        u.engaged = true;
        u.score = 20 - i as i16;
    }
    g.order = (0..g.units.len()).collect();
    g.hud.views.visible = vec![true; g.units.len()];
    g.target = Some(g.team());
    g.round = 3;
    g.phase = Phase::Player;
    g
}

/// Christof after his death, with the first dots of his blood.
pub(super) fn embrace(g: &mut Gate) {
    let mut v = vitae::Vitae::christof(true);
    (v.pool, v.potence, v.celerity) = (v.limits().0, 1, 2);
    g.campaign.journey.vitae = Some(v);
    g.units[HERO].f = Gate::equipped_fighter(&g.campaign.sheet(HERO), 0);
}

/// A figure must be complete: right sums, a name everywhere, no idle parts and
/// no part without a cause.
pub(super) fn sound(f: &Figure) {
    assert!(f.adds_up(), "{f:?}");
    assert!((1..=40).contains(&f.name.chars().count()), "{f:?}");
    for p in f.parts.iter().chain(&f.hard) {
        assert!((1..=40).contains(&p.name.chars().count()), "{p:?} in {f:?}");
        assert!(p.n.abs() > 0.001, "{p:?} in {f:?}");
        assert!(p.name != UNKNOWN, "{f:?}");
    }
    assert!(f.chance.is_none_or(|c| (0. ..=1.).contains(&c)), "{f:?}");
}

/// The weapons and the clothes the game has.
fn stock(slot: impl Fn(Slot) -> bool) -> Vec<Item> {
    let all = Item::ALL.iter().copied();
    all.filter(|i| i.slot().is_some_and(&slot)).collect()
}

/// Gives a member another weapon and other clothes.
fn dress(g: &mut Gate, d: &mut Dice, i: usize, weapon: Item, coat: Item, seen: &mut HashSet<Item>) {
    let mut bag = inventory::Bag::empty();
    let more = stock(|s| !matches!(s, Slot::Main | Slot::Ranged));
    let mut worn = vec![weapon, coat];
    for _ in 0..d.upto(4) {
        worn.push(more[d.below(more.len() as u32) as usize]);
    }
    for &item in &worn {
        if bag.count(item) == 0 {
            bag.add(item, 1);
        }
        bag.equip(item);
    }
    bag.add(Item::Arrow, 9);
    for gun in Gun::ALL {
        bag.add(gun.ammo(), 30);
    }
    bag.ranged = weapon.slot() == Some(Slot::Ranged);
    if let Some(gun) = bag.gun() {
        bag.reload(gun);
    }
    bag.sheathed = !bag.ranged && d.rarely();
    seen.extend(worn.into_iter().filter(|&w| bag.worn(w)));
    match i {
        HERO => g.campaign.bag = bag,
        _ => g.campaign.party.others[i - 1].bag = bag,
    }
    let wounds = g.units[i].f.wounds;
    g.units[i].f = Gate::equipped_fighter(&g.campaign.sheet(i), wounds);
}

/// Wounds, conditions, powers and gifts for everybody.
fn stir(g: &mut Gate, d: &mut Dice) {
    let round = g.round;
    let team = g.team();
    for i in 0..g.units.len() {
        let u = &mut g.units[i];
        let most = u.f.health() - 1;
        u.f.wounds = if d.below(3) == 0 { 0 } else { d.upto(most) };
        u.f.bashing = d.upto(u.f.wounds);
        u.f.aggravated = d.upto(u.f.wounds - u.f.bashing);
        u.at[0] = METRE * d.below(if i < team { 2 } else { 7 }) as f32;
        let primed = u64::from(d.below(1 << 30)) & u64::from(d.below(1 << 30));
        let primed = primed & ((1 << wonders::Gift::ALL.len()) - 1);
        let fresh = Unit::new(1, 1, u.kind, u.at, 0);
        u.condition = fresh.condition.clone();
        if d.below(3) == 0 {
            let charges = serde_json::json!({"spent": 0, "primed": primed, "last": 0});
            u.condition.imprint = serde_json::from_value(charges).unwrap();
        }
        let c = &mut u.condition;
        c.prone = d.rarely();
        c.stumble = d.rarely();
        c.disarmed = d.rarely();
        c.blinded = d.some(2);
        c.crippled = d.some(2);
        c.arm = d.some(2);
        c.cover = d.some(3);
        c.shooter_cover = d.some(3);
        c.moved = if d.rarely() { 60. } else { 0. };
        c.unbalanced = if d.rarely() { round } else { 0 };
        c.distracted = if d.rarely() { round } else { 0 };
        c.dazed = if d.rarely() { round } else { 0 };
        c.powers.opening = d.some(2);
        c.powers.faded = d.rarely();
        c.powers.potence = d.rarely();
        c.powers.speed = d.some(1).min(u.f.celerity);
        if d.rarely() {
            c.nerve.mood = nerve::Mood::Shaken;
        }
        c.nerve.adrift = d.rarely();
        u.wild_mut().rage = d.some(2);
        u.wild_mut().swarm = d.some(2);
        u.wild_mut().wolf = i < team && d.below(20) == 0;
        let t = u.thought_mut();
        (t.mask, t.fade, t.memory, t.sight) = (d.some(3), d.some(2), d.some(2), d.some(2));
        let z = u.rites_mut();
        (z.ward, z.bent, z.wither) = (d.some(3), d.some(2), d.some(2));
        (z.familiar, z.decay, z.acid) = (d.rarely(), d.rarely(), d.rarely());
        let m = u.hostile_mut();
        (m.precision, m.bone, m.iron) = (d.some(2), d.some(2), d.rarely());
    }
    g.rules = Default::default();
    g.rules.willpower = d.rarely();
    g.rules.pain = d.rarely();
    g.rules.fortified = d.rarely();
    if d.rarely() {
        let foe = team + d.below(3) as usize;
        g.rules.grip = Some(Grip {
            foe,
            clinch: d.below(2) == 0,
            holder: if d.below(2) == 0 { HERO } else { foe },
        });
    }
    g.aim = d.rarely().then(|| (team, 1 + d.upto(2)));
    g.target = Some(team + d.below(3) as usize);
}

const KINDS: [Attack; 23] = [
    Attack::Strike,
    Attack::Head,
    Attack::Great,
    Attack::Shot,
    Attack::Limb,
    Attack::Precise,
    Attack::Kick,
    Attack::Punch,
    Attack::Tackle,
    Attack::Sweep,
    Attack::Clinch,
    Attack::Hold,
    Attack::Bite,
    Attack::Throw,
    Attack::Crush,
    Attack::Disarm,
    Attack::Riposte,
    Attack::Stake,
    Attack::Impale,
    Attack::Water,
    Attack::Vial,
    Attack::Suppress,
    Attack::Jet,
];

/// Whether the real blow rolls the dice that the figure names.
fn same_blow(g: &Gate, who: usize, to: usize, k: Attack, known: &mut [usize; 4]) {
    let b = g.blow(who, k, Some(to));
    for f in [Some(&b.roll), b.harm.as_ref(), b.soak.as_ref()]
        .into_iter()
        .flatten()
    {
        sound(f);
    }
    let mut a = g.offense(who, k, to);
    let mut v = g.defending(who, to, Defense::None);
    // This arena has no scenery. The protection of held charms still
    // applies just as it does in Gate::shelter, before the dice are cast.
    g.charm_protection(to, k.ranged(), &mut v);
    g.charm_protection(who, false, &mut a);
    // The short lines name the same damage as the figure.
    let short = match &b.harm {
        Some(Figure {
            worth: Worth::Damage { dice, sure, .. },
            ..
        }) => (*dice, *sure),
        _ => (0, 0),
    };
    assert_eq!(dice::hit_dice(k, a, v), short, "{k:?} of {who} on {to}");
    if !k.legal_roll(a, v) {
        return;
    }
    // Without a lucky die only the sure successes are left.
    let dry = strike(&mut { a }, &mut { v }, Defense::None, k, || 2).attack;
    // One success, then every wound die counts and every soak die fails.
    let pool = a.attack_pool(k);
    let (mut n, mut hits) = (0u32, 0u32);
    let s = strike(&mut a, &mut v, Defense::None, k, || {
        n += 1;
        let hit = n == 1 || n > u32::from(pool) && hits < 1_000;
        hits += u32::from(hit);
        if hit { 9 } else { 2 }
    });
    let told = |why: &str| format!("{why}: {k:?} of {who} on {to}\n{b:?}\n{s:?}");
    match b.roll.worth {
        Worth::Automatic => assert!(s.attack.dice.is_empty(), "{}", told("no roll")),
        Worth::Dice {
            dice,
            difficulty,
            sure,
        } => {
            assert_eq!(s.attack.dice.len(), usize::from(dice), "{}", told("attack"));
            assert_eq!(s.difficulty, difficulty, "{}", told("difficulty"));
            assert!(dice == 0 || dry.successes == sure, "{}", told("sure"));
            known[0] += 1;
        }
        _ => panic!("{}", told("kind")),
    }
    // The figure speaks of one success above the defense.
    let one = s.attack.successes == 1;
    if !one || !s.connected {
        return;
    }
    if let Some(Figure {
        worth: Worth::Damage { dice, sure, kind },
        ..
    }) = b.harm
    {
        assert_eq!(s.damage.dice.len(), usize::from(dice), "{}", told("damage"));
        assert_eq!(s.damage_type, kind, "{}", told("damage kind"));
        if k != Attack::Jet {
            assert_eq!(s.damage.successes, dice + sure, "{}", told("sure damage"));
        }
        known[1] += 1;
        if let Some(Figure {
            worth:
                Worth::Dice {
                    dice,
                    difficulty,
                    sure,
                },
            ..
        }) = b.soak
            && s.damage.successes > 0
        {
            let real = (s.soak.dice.len(), s.automatic_soak);
            assert_eq!(real, (dice.into(), sure), "{}", told("soak"));
            let hard = if k == Attack::Jet {
                FIRE_SOAK
            } else {
                k.soak_difficulty(v)
            };
            assert_eq!(hard, difficulty, "{}", told("soak difficulty"));
            known[2] += 1;
        }
    }
}

/// Whether the real defense rolls the dice that the figure names.
fn same_guard(g: &Gate, who: usize, to: usize, k: Attack, known: &mut [usize; 4]) {
    let foe = to >= g.team();
    let pick = (foe && who == HERO).then(|| g.enemy_guard(to, k));
    for s in g.stands(to, Some(who), k) {
        sound(&s.roll);
        // A foe only takes a defense that its figure allows.
        assert!(pick != Some(s.defense) || s.why.is_none(), "{k:?} {s:?}");
        let mut a = g.offense(who, k, to);
        let mut v = g.defending(who, to, s.defense);
        if !k.legal_roll(a, v) || a.attack_pool(k) == 0 && !v.mods.immobile && k != Attack::Crush {
            continue;
        }
        a.mods.charm.dispel = false;
        let r = strike(&mut a, &mut v, s.defense, k, || 2);
        let told = || format!("{k:?} of {who} on {to}\n{s:?}\n{r:?}");
        let barred = foe && g.units[to].rites().bars(s.defense);
        let works = r.defended_by.is_some() && !barred;
        assert_eq!(works, s.why.is_none(), "{}", told());
        let Worth::Dice {
            dice, difficulty, ..
        } = s.roll.worth
        else {
            panic!("{}", told())
        };
        if s.why.is_none() {
            assert_eq!(r.defense.dice.len(), usize::from(dice), "{}", told());
            assert_eq!(r.defense_difficulty, difficulty, "{}", told());
            known[3] += 1;
        }
    }
}

#[test]
fn every_figure_is_what_the_fight_rolls() {
    let start = std::time::Instant::now();
    let mut d = Dice(20_261_224);
    let mut g = company();
    let weapons = stock(|s| matches!(s, Slot::Main | Slot::Ranged));
    let coats = stock(|s| !matches!(s, Slot::Main | Slot::Ranged));
    let (mut worn, mut known, mut combined) = (HashSet::new(), [0; 4], 0);
    let catalog = maneuvers::catalog();
    for n in 0..3_200usize {
        if n == 1_600 {
            embrace(&mut g);
        }
        if n % 4 == 0 {
            let i = n / 4 % g.team();
            let at = n / 16;
            let (w, c) = (weapons[at % weapons.len()], coats[at % coats.len()]);
            dress(&mut g, &mut d, i, w, c, &mut worn);
        }
        stir(&mut g, &mut d);
        let member = n % g.team();
        let foe = g.team() + d.below(3) as usize;
        for _ in 0..3 {
            let k = KINDS[d.below(KINDS.len() as u32) as usize];
            same_blow(&g, member, foe, k, &mut known);
            same_blow(&g, foe, member, k, &mut known);
            same_guard(&g, foe, member, k, &mut known);
            same_guard(&g, member, foe, k, &mut known);
        }
        if let Some(gun) = g.sheet_of(member).bag.gun() {
            same_blow(&g, member, foe, gun.shot(FireMode::Single), &mut known);
        }
        // The list of moves belongs to whoever acts now.
        for step in 0..3 {
            let plan = catalog[(n * 3 + step) % catalog.len()].0;
            for b in g.move_figures(plan) {
                sound(&b.roll);
                b.harm.iter().for_each(sound);
            }
            let Ok(series) = Gate::as_series(plan) else {
                continue;
            };
            let series = g.aim_riposte(series);
            let Ok(costs) = g.series_preview(series) else {
                continue;
            };
            let beats = g.combined_figures(plan).unwrap();
            assert_eq!(beats.len(), costs.len());
            for (b, cost) in beats.iter().zip(costs) {
                match b.roll.worth {
                    Worth::Dice {
                        dice, difficulty, ..
                    } => assert_eq!((dice, difficulty), cost),
                    _ => assert!(cost.0 == 0 || b.foe.is_some(), "{b:?} {cost:?}"),
                }
                combined += 1;
            }
        }
        body_is_sound(&g, member);
        for x in known::figures(&g.dossier(foe)) {
            sound(x);
        }
    }
    let missing: Vec<_> = weapons.iter().filter(|w| !worn.contains(w)).collect();
    assert!(missing.is_empty(), "never tried: {missing:?}");
    assert!(coats.iter().filter(|c| worn.contains(c)).count() * 10 >= coats.len() * 9);
    assert!(
        known.iter().all(|&k| k > 2_000) && combined > 400,
        "{known:?} {combined}"
    );
    // Two seconds alone. No limit here, a busy computer would miss it.
    println!(
        "{known:?} rolls and {combined} steps in {:?}",
        start.elapsed()
    );
}

/// The sheet of a member in any state.
fn body_is_sound(g: &Gate, i: usize) {
    let c = g.sheet_of(i);
    let live = g.profile(i);
    for t in Trait::ATTRIBUTES.into_iter().chain(Trait::ABILITIES) {
        let f = g.trait_on(&c, i, t);
        sound(&f);
        assert_eq!(f.worth, Worth::Count(t.of(&live).into()));
    }
    let mut all = vec![
        g.health_figure(i),
        g.willpower_figure(i),
        g.initiative_figure(i),
        body::limit(&c),
    ];
    for kind in [Damage::Bashing, Damage::Lethal, Damage::Aggravated] {
        all.push(g.soak_figure(i, kind));
    }
    all.extend(g.stride_figures(i));
    all.extend(g.blood_figures(i));
    all.extend(g.virtues(i));
    all.extend(g.disciplines(i).into_iter().map(|d| d.dots));
    all.iter().for_each(sound);
    let walk = g.stride_figures(i)[0].worth.total();
    assert!((walk - g.walk_metres(i)).abs() < 0.001);
    let boxes = g.health_boxes(i);
    let full = boxes.iter().filter(|b| b.filled.is_some()).count();
    assert_eq!(
        (boxes.len(), full),
        (live.health().into(), live.wounds.into())
    );
}

/// The same with real turns: the battle log shows what was rolled.
#[test]
fn a_real_blow_rolls_the_dice_of_its_figure() {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut d = Dice(7);
    let mut seen = 0;
    for n in 0..240usize {
        let mut g = company();
        stir(&mut g, &mut d);
        g.rng = 1 + n as u64 * 7919;
        let member = n % g.team();
        let foe = g.team() + d.below(3) as usize;
        let (who, to) = if n % 2 == 0 {
            (member, foe)
        } else {
            (foe, member)
        };
        let kind = [Attack::Strike, Attack::Kick, Attack::Punch, Attack::Head][n / 2 % 4];
        let defense = [Defense::None, Defense::Dodge(0), Defense::Parry(0)][n % 3];
        let blow = g.blow(who, kind, Some(to));
        let guard = g
            .stands(to, Some(who), kind)
            .into_iter()
            .find(|s| s.defense == defense);
        g.pending = Some(Impact {
            who,
            to,
            kind,
            defense,
        });
        g.phase = Phase::Resolve;
        g.timer = 0;
        g.feed.clear();
        g.advance(&h, 1);
        let Some([attack, block]) = g.feed.iter().find_map(|e| e.rolled()) else {
            continue;
        };
        if let (
            Some(real),
            Worth::Dice {
                dice, difficulty, ..
            },
        ) = (attack, blow.roll.worth)
        {
            assert_eq!(real, (dice, difficulty), "{kind:?} {who} {to}\n{blow:?}");
            seen += 1;
        }
        if let (Some(real), Some(s)) = (block, guard)
            && let Worth::Dice {
                dice, difficulty, ..
            } = s.roll.worth
        {
            assert_eq!(real, (dice, difficulty), "{kind:?} {who} {to}\n{s:?}");
            seen += 1;
        }
    }
    assert!(seen > 200, "{seen}");
}

/// The question about a defense has no world to look through. It has to name
/// the roll of the real blow all the same, with a crate between the two.
#[test]
fn the_question_about_a_defense_counts_the_cover() {
    use crate::gate::choice::tests::scene;
    use crate::gate::field::CrateCover;
    use crate::gate::ui::view::choice;
    let mut hard = Vec::new();
    // Nothing, a low crate before the hero and one before the gunman.
    for at in [None, Some(30.), Some(220.)] {
        let (mut g, h) = scene(&[Kind::Resident(Resident::LeopoldAide)]);
        g.units[1].at = [250., 0., 0.];
        let tall = Kind::Christof.height() * 0.55;
        g.crates = Vec::from_iter(at.map(|x| CrateCover::block([x, 0., 0.], [5., 60., tall])));
        (g.turn, g.phase) = (1, Phase::React);
        g.sample_cover(&h);
        let k = g.maneuver();
        assert!(k.ranged(), "{k:?}");
        let mut hit = Impact {
            who: 1,
            to: HERO,
            kind: k,
            defense: Defense::None,
        };
        // Both sides as the blow itself finds them.
        let real = |g: &Gate, hit: &Impact| {
            let mut a = g.offense(1, k, HERO);
            let mut v = g.defending(1, HERO, hit.defense);
            g.shelter(&h, hit, &mut a, &mut v);
            (a, v)
        };
        let (a, v) = real(&g, &hit);
        let (dice, diff) = (a.attack_pool(k), k.difficulty(a, v));
        assert_eq!(v.mods.cover > 0, at == Some(30.), "{at:?}");
        hard.push((dice, diff));
        let seen = choice::view(&g, &Default::default()).unwrap();
        let roll = format!("{dice} dice at {diff}.");
        assert!(seen.head.contains(&roll), "{roll} {}", seen.head);
        assert_eq!(g.threat_roll(), format!("{dice} dice   /   {diff}+ to hit"));
        let hint = g.defense_hint(Defense::Dodge(0), 0, true).join(" ");
        assert!(hint.contains(&format!("{dice}d10 at {diff}")), "{hint}");
        let mut told = 0;
        for row in &seen.rows {
            hit.defense = match row.act {
                Action::Defend(d) => d,
                Action::End => Defense::None,
                _ => continue,
            };
            let Some(chance) = row.chance else { continue };
            let (a, v) = real(&g, &hit);
            let guard = odds::Throw::guard(v, hit.defense, k, a);
            let open = odds::hit(a, v, k, guard);
            assert_eq!(chance, hundredths(open), "{at:?} {}", row.name);
            told += 1;
            // The character sheet says the same the other way round.
            let answers = g.answers().unwrap();
            let same = answers.iter().find(|s| s.defense == hit.defense);
            if let Some(stops) = same.and_then(|s| s.stops) {
                assert!((stops - (1. - open)).abs() < 1e-5, "{at:?} {}", row.name);
            }
        }
        assert!(told > 1, "{:?}", seen.rows.len());
    }
    let [open, covered, _] = hard[..] else {
        unreachable!()
    };
    assert_ne!(open, covered, "a crate makes the shot harder");
}

/// Dice and difficulty of a figure.
fn thrown(f: &Figure) -> (u8, u8) {
    match f.worth {
        Worth::Dice {
            dice, difficulty, ..
        } => (dice, difficulty),
        _ => panic!("{f:?}"),
    }
}

/// Every power is really cast by every member. The battle log shows its dice.
#[test]
fn a_real_cast_rolls_the_dice_of_its_figure() {
    use discipline::Art;
    use vitae::Power;
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut d = Dice(31);
    let weapons = stock(|s| matches!(s, Slot::Main | Slot::Ranged));
    let coats = stock(|s| !matches!(s, Slot::Main | Slot::Ranged));
    let arts = Art::ALL.iter().map(|&a| Power::Art(a));
    let powers: Vec<_> = arts.chain([Power::Soul, Power::Hordes]).collect();
    let (mut rolled, mut silent, mut resisted) = (HashSet::new(), HashSet::new(), HashSet::new());
    let mut longest = [0; 3];
    for n in 0..powers.len() * 16 {
        let p = powers[n % powers.len()];
        let mut g = company();
        g.rng = 1 + n as u64 * 7919;
        g.map = nav::Map::practice_floor();
        embrace(&mut g);
        let blood = g.campaign.journey.vitae;
        for m in &mut g.campaign.party.others {
            m.vitality = blood;
        }
        // Its figure in the company is the one it has when it leads.
        let member = n / powers.len() % g.team();
        let dice = |f: Figure| thrown(&f).0;
        let before = g.craft(member, p).roll.map(dice);
        g.campaign.swap_sheet(member);
        g.units.swap(HERO, member);
        assert_eq!(before, g.craft(HERO, p).roll.map(dice), "{p:?} {member}");
        if n / powers.len() >= g.team() {
            let w = weapons[d.below(weapons.len() as u32) as usize];
            let c = coats[d.below(coats.len() as u32) as usize];
            dress(&mut g, &mut d, HERO, w, c, &mut HashSet::new());
            stir(&mut g, &mut d);
        }
        g.campaign.journey.room = prague::Room::Place(3);
        g.campaign.journey.record_corpse(900, g.hero().at);
        let to = g.focus_foe().unwrap();
        let told = g.craft(HERO, p);
        g.feed.clear();
        match p {
            Power::Art(a) => g.use_art(&h, a),
            Power::Soul => g.read_soul(&h),
            _ => g.mortis_power(&h, p),
        }
        let Some([attack, answer]) = g.feed.iter().find_map(|e| e.rolled()) else {
            assert!(told.roll.is_none(), "{p:?} {}", g.note);
            silent.insert(p.label());
            continue;
        };
        rolled.insert(p.label());
        let roll = told.roll.unwrap_or_else(|| panic!("{p:?} rolls"));
        // Without a die nothing is written down.
        let empty = thrown(&roll).0 == 0 && attack.is_none();
        assert!(empty || attack == Some(thrown(&roll)), "{p:?} {roll:?}");
        if let (Some(f), Some(real)) = (&told.against, answer) {
            sound(f);
            assert_eq!(real, thrown(f), "{p:?} {f:?}");
            resisted.insert(p.label());
        }
        let hold = g.units[to].condition.powers.magic.influence;
        let slot = [Art::Gaze, Art::Charm, Art::Summon].map(Power::Art);
        if let (Some(v), Some(i)) = (hold, slot.iter().position(|&s| s == p)) {
            longest[i] = longest[i].max(v.rounds);
        }
    }
    let quiet = [
        Art::Majesty,
        Art::Possess,
        Art::Eyes,
        Art::Meld,
        Art::WolfForm,
        Art::Mist,
    ];
    assert_eq!(silent, HashSet::from(quiet.map(Art::label)));
    assert_eq!(rolled.len(), powers.len() - quiet.len());
    assert_eq!(resisted.len(), 2, "{resisted:?}");
    // Only one of the three commands can last for a second turn.
    assert_eq!(longest, [1, 2, 1]);
}

/// The chance of a power is how often its cast really works. Every cast meets
/// another state of the fight, so the promises are added up.
#[test]
fn a_power_works_as_often_as_its_figure_says() {
    use discipline::Art;
    use vitae::Power;
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut d = Dice(20_261_226);
    let weapons = stock(|s| matches!(s, Slot::Main | Slot::Ranged));
    let coats = stock(|s| !matches!(s, Slot::Main | Slot::Ranged));
    let arts = Art::ALL.iter().map(|&a| Power::Art(a));
    let (mut powers, mut wrong) = (0, Vec::new());
    for p in arts.chain([Power::Soul, Power::Hordes]) {
        // Something stands against these, or they have to hit as well.
        let answered = matches!(
            p,
            Power::Art(
                Art::Exorcise | Art::Atrophy | Art::Dust | Art::Flame | Art::Vanish | Art::Cloak
            )
        );
        let casts = if answered { 360 } else { 60 };
        // What is promised, how far luck can lead away from it, and what came.
        let (mut told, mut spread, mut came) = (0f64, 0f64, 0u32);
        for _ in 0..casts {
            let mut g = company();
            g.rng = u64::from(d.below(1 << 30)) << 30 | u64::from(d.below(1 << 30)) | 1;
            g.map = nav::Map::practice_floor();
            embrace(&mut g);
            let w = weapons[d.below(weapons.len() as u32) as usize];
            let c = coats[d.below(coats.len() as u32) as usize];
            dress(&mut g, &mut d, HERO, w, c, &mut HashSet::new());
            stir(&mut g, &mut d);
            g.hud.flame_level = d.upto(5);
            g.campaign.journey.room = prague::Room::Place(3);
            g.campaign.journey.record_corpse(900, g.hero().at);
            g.hud.world.around = Some(g.around(&h));
            let k = g.craft(HERO, p);
            assert!(!k.casts, "{p:?} has somebody to work on");
            let Some(chance) = k.roll.and_then(|r| r.chance) else {
                break;
            };
            g.casts.clear();
            match p {
                Power::Art(a) => g.use_art(&h, a),
                Power::Soul => g.read_soul(&h),
                _ => g.mortis_power(&h, p),
            }
            // The dead rise only in a real place. Their cue stays away here.
            assert!(
                p == Power::Hordes || !g.casts.is_empty(),
                "{p:?} {}",
                g.note
            );
            came += u32::from(g.casts.iter().all(spells::Cue::worked));
            told += f64::from(chance);
            spread += f64::from(chance * (1. - chance));
        }
        if spread == 0. {
            continue;
        }
        powers += 1;
        let off = f64::from(came) - told;
        println!("{p:?}: {came} of {casts}, promised {told:.1}");
        if off.abs() > 3.5 * spread.sqrt() {
            wrong.push(format!(
                "{p:?}: {came} of {casts} worked, {told:.1} promised"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(powers > 20, "{powers}");
}
