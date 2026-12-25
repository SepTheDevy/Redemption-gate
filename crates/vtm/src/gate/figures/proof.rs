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
        (m.precision, m.bone) = (d.some(2), d.some(2));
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

const KINDS: [Attack; 18] = [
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
    if !k.legal_roll(a, v) {
        return;
    }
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
            dice, difficulty, ..
        } => {
            assert_eq!(s.attack.dice.len(), usize::from(dice), "{}", told("attack"));
            assert_eq!(s.difficulty, difficulty, "{}", told("difficulty"));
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
            assert_eq!(
                s.soak.dice.len(),
                usize::from(dice - sure),
                "{}",
                told("soak")
            );
            assert_eq!(
                k.soak_difficulty(v),
                difficulty,
                "{}",
                told("soak difficulty")
            );
            known[2] += 1;
        }
    }
}

/// Whether the real defense rolls the dice that the figure names.
fn same_guard(g: &Gate, who: usize, to: usize, k: Attack, known: &mut [usize; 4]) {
    for s in g.stands(to, Some(who), k) {
        sound(&s.roll);
        let mut a = g.offense(who, k, to);
        let mut v = g.defending(who, to, s.defense);
        if !k.legal_roll(a, v) || a.attack_pool(k) == 0 && !v.mods.immobile && k != Attack::Crush {
            continue;
        }
        a.mods.charm.dispel = false;
        let r = strike(&mut a, &mut v, s.defense, k, || 2);
        let told = || format!("{k:?} of {who} on {to}\n{s:?}\n{r:?}");
        assert_eq!(r.defended_by.is_some(), s.why.is_none(), "{}", told());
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
