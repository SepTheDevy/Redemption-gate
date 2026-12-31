//! Small scenes made by hand. Every row has to name what really won, and why.
use super::super::tactics::Grip;
use super::*;
use crate::gate::doors::{Access, Leaf};
use Resident::*;
use discipline::{Art, Gift::*};

/// Christof with vitae, then foes within reach in initiative order, round two.
pub(in crate::gate) fn scene(foes: &[Kind]) -> (Gate, Handle) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut c = Campaign::default();
    let mut v = vitae::Vitae::christof(true);
    v.instructed = true;
    c.journey.vitae = Some(v);
    c.journey.story.fealty = 2;
    c.floor = 1;
    let mut g = Gate::new(47, c, None);
    g.map = nav::Map::practice_floor();
    let mut hero = Unit::new(1, 1, Kind::Christof, [0.; 3], 0);
    hero.f = Gate::equipped_fighter(&g.campaign, 0);
    hero.person = Some(Person::Christof);
    hero.score = 20;
    g.units.push(hero);
    for (i, &kind) in foes.iter().enumerate() {
        let at = [40., 58. * i as f32, 0.];
        let mut u = Unit::new(i as i32 + 2, 50 + i, kind, at, 0);
        let role = match kind {
            Kind::Resident(r) => Role::Resident(r),
            k => Role::ordinary(k, 1),
        };
        u.assign(role, &g.campaign);
        u.condition.facing = [-1., 0.];
        u.score = 15 - i as i16;
        g.units.push(u);
    }
    for u in &mut g.units {
        u.engaged = true;
        u.rating = u.f.initiative(1).1;
    }
    g.order = (0..g.units.len()).collect();
    g.hud.views.visible = vec![true; g.units.len()];
    g.round = 2;
    g.phase = Phase::Player;
    g.target = Some(1);
    (g, h)
}

/// The same with a second hero in slot one, so the foe stands in slot two.
pub(in crate::gate) fn company() -> (Gate, Handle) {
    let (mut g, h) = scene(&[Kind::Szlachta]);
    g.campaign.recruit_wilhem();
    let mut u = Unit::new(9, 9, Kind::Knight, [0., 50., 0.], 0);
    u.person = Some(Person::Wilhem);
    u.engaged = true;
    u.score = 18;
    g.units.insert(1, u);
    g.turns = vec![Default::default()];
    g.order = vec![0, 1, 2];
    g.turn = 2;
    assert_eq!(g.team(), 2);
    (g, h)
}

pub(in crate::gate) fn hold(foe: usize, clinch: bool, holder: usize) -> Option<Grip> {
    Some(Grip {
        foe,
        clinch,
        holder,
    })
}

pub(in crate::gate) fn wall(x: f32) -> Leaf {
    Leaf {
        key: 500,
        handle: 500,
        access: Access::Switch,
        pivot: false,
        lo: [x - 1., -400., -60.],
        hi: [x + 1., 400., 110.],
        moving: 0,
    }
}

/// Nothing left to roll, with or without wounds.
pub(in crate::gate) fn spent(g: &mut Gate) {
    let f = &mut g.units[1].f;
    (f.dex, f.skill, f.brawl, f.athletics, f.celerity) = (0, 0, 0, 0, 0);
}

/// Rows of one kind, options only.
pub(in crate::gate) fn read(g: &mut Gate, ask: Ask) -> Vec<Vec<Reason>> {
    let rows = g.choices.drain().into_iter();
    rows.filter(|c| c.ask == ask).map(|c| c.options).collect()
}

pub(in crate::gate) fn step(g: &mut Gate, h: &Handle) {
    if g.phase == Phase::React {
        g.enemy_swing(h);
    } else {
        g.advance(h, 10_000);
    }
}

/// The hero passes. Everything the foes put on record until the next round.
pub(in crate::gate) fn play(g: &mut Gate, h: &Handle) -> Vec<Choice> {
    let round = g.round;
    g.end_turn();
    for _ in 0..500 {
        let over = matches!(g.phase, Phase::Player | Phase::Explore | Phase::Defeat);
        if over || g.round != round {
            break;
        }
        step(g, h);
    }
    let mut rows = g.choices.drain();
    rows.retain(|c| c.round == round);
    rows
}

/// The one account of the first foe's turn in a scene.
pub(in crate::gate) fn turn_of(kind: Kind, set: impl Fn(&mut Gate)) -> Vec<Reason> {
    let (mut g, h) = scene(&[kind]);
    set(&mut g);
    let mut rows = play(&mut g, &h);
    rows.retain(|c| c.ask == Ask::Turn);
    assert_eq!(rows.len(), 1, "{rows:#?}\n{:#?}", g.history);
    rows.remove(0).options
}

pub(in crate::gate) fn act(act: Act, why: Why) -> Reason {
    Pick::Turn(act).why(why)
}

#[test]
fn every_reason_reads_as_its_own_plain_phrase() {
    let mut seen = std::collections::BTreeSet::new();
    for &why in Why::ALL {
        let text = why.label();
        assert!(!text.trim().is_empty(), "{why:?}");
        assert!(!text.ends_with('.') && text.trim() == text, "{text}");
        assert!(seen.insert(text), "{why:?} repeats {text}");
    }
}

#[test]
fn a_row_reads_as_one_line_and_the_ledger_keeps_the_latest() {
    let (mut g, _) = scene(&[Kind::Szlachta]);
    let options: Vec<_> = [
        Defense::Block(0),
        Defense::Dodge(0),
        Defense::Parry(0),
        Defense::None,
        Defense::None,
    ]
    .map(|d| Pick::Defense(d).why(Why::Odds))
    .into();
    g.chose(1, Ask::Defense, options);
    g.chose(1, Ask::Stance, vec![]);
    g.chose(
        HERO,
        Ask::Stance,
        vec![Pick::Stance(Intent::Press).why(Why::Leads)],
    );
    let rows = g.choices.drain();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].options.len(), 4);
    assert_eq!((rows[0].key, rows[0].hero), (50, Person::Christof));
    assert_eq!(
        rows[0].line(),
        format!(
            "Round 2   {} [50]   Defense   Block (best odds)   over   \
             Dodge (best odds), Parry (best odds), No defense (best odds)",
            g.units[1].name()
        )
    );
    for n in 0..200 {
        g.round = n;
        g.chose(
            1,
            Ask::Target,
            vec![Pick::Hero(Person::Lily).why(Why::Only)],
        );
    }
    let rows = g.choices.drain();
    assert_eq!((rows.len(), rows[0].round), (Ledger::ROWS, 104));
}

#[test]
fn target_rows_name_the_first_difference_between_two_heroes() {
    use Intent::{Guard, Press};
    type Set = fn(&mut Gate);
    // A foe on guard turns to the nearest. One that presses weighs its heroes,
    // unless covering fire or a hold leaves it no choice.
    let cases: [(Set, Why, Why); 6] = [
        (|_| (), Why::Nearest, Why::Farther),
        (|g| g.units[1].at = [80., 0., 0.], Why::Nearest, Why::AsNear),
        (
            |g| g.units[HERO].wild_mut().shelter = Some(Art::Meld),
            Why::Open,
            Why::Sheltered,
        ),
        (
            |g| g.turns[0].rules.suppression = Some(2),
            Why::Covering,
            Why::Quiet,
        ),
        (
            |g| g.turns[0].rules.grip = hold(2, true, 0),
            Why::Held,
            Why::Loose,
        ),
        (
            |g| {
                // Both hold it or cover it, so distance is what is left.
                g.rules.suppression = Some(2);
                g.turns[0].rules.suppression = Some(2);
            },
            Why::Nearest,
            Why::Farther,
        ),
    ];
    for (n, (set, won, lost)) in cases.into_iter().enumerate() {
        let tactics: &[Intent] = if n < 3 { &[Guard] } else { &[Guard, Press] };
        for &intent in tactics {
            let (mut g, _) = company();
            g.units[2].condition.intent = intent;
            set(&mut g);
            let draws = g.wits;
            g.focus_next_actor();
            assert_eq!(g.wits, draws, "nothing to draw for");
            let first = g.hero().person.unwrap();
            let other = g.units[1].person.unwrap();
            let expected = vec![Pick::Hero(first).why(won), Pick::Hero(other).why(lost)];
            assert_eq!(read(&mut g, Ask::Target), [expected], "case {n}");
            let wilhem = matches!(n, 2..=4);
            assert_eq!(first == Person::Wilhem, wilhem, "case {n}");
        }
    }
}

#[test]
fn a_lone_hero_and_an_ambush_have_their_own_target_reason() {
    let (mut g, _) = scene(&[Kind::Szlachta]);
    g.focus_next_actor();
    assert!(g.choices.drain().is_empty(), "the hero's own turn");
    g.turn = 1;
    g.focus_next_actor();
    let christof = Pick::Hero(Person::Christof);
    assert_eq!(read(&mut g, Ask::Target), [[christof.why(Why::Only)]]);
    let (mut g, _) = company();
    g.rules.enemy_ambush = Some((2, true));
    g.focus_next_actor();
    assert_eq!(read(&mut g, Ask::Target), [[christof.why(Why::Ambush)]]);
    // The last one standing is not the nearest of anything.
    let (mut g, _) = company();
    g.units[HERO].f.wounds = 99;
    g.focus_next_actor();
    let wilhem = Pick::Hero(Person::Wilhem);
    assert_eq!(read(&mut g, Ask::Target), [[wilhem.why(Why::Only)]]);
}

#[test]
fn stance_rows_follow_the_branch_that_chose_the_tactic() {
    use Intent::*;
    type Set = fn(&mut Gate);
    type Case = (Set, usize, Kind, Vec<(Intent, Why)>);
    let none: Set = |_| ();
    // Here a second one may join in against a hero without friends.
    let two: Set = |g| g.campaign.level = Level::Ruthless;
    let foe = Kind::Resident;
    // Scene, which foe, its kind, its row.
    let cases: Vec<Case> = vec![
        (none, 1, Kind::Szlachta, vec![(Press, Why::Leads)]),
        (
            none,
            2,
            Kind::Szlachta,
            vec![(Circle, Why::Space), (Press, Why::Crowded)],
        ),
        (
            two,
            2,
            Kind::Szlachta,
            vec![(Circle, Why::Space), (Press, Why::NoOpening)],
        ),
        (
            |g| {
                g.campaign.level = Level::Ruthless;
                g.round = 1;
            },
            2,
            Kind::Szlachta,
            vec![(Circle, Why::Space), (Press, Why::Early)],
        ),
        (
            |g| {
                g.campaign.level = Level::Ruthless;
                g.units[2].condition.intent = Circle;
            },
            2,
            Kind::Szlachta,
            vec![
                (Guard, Why::HeldOff),
                (Press, Why::NoOpening),
                (Circle, Why::HeldOff),
            ],
        ),
        (
            |g| {
                g.campaign.level = Level::Ruthless;
                g.units[2].condition.crippled = 2;
            },
            2,
            Kind::Szlachta,
            vec![
                (Guard, Why::Lame),
                (Press, Why::NoOpening),
                (Circle, Why::Lame),
            ],
        ),
        (
            |g| {
                g.campaign.level = Level::Ruthless;
                g.units[HERO].condition.prone = true;
            },
            2,
            Kind::Szlachta,
            vec![(Press, Why::Opening)],
        ),
        (
            |g| {
                g.round = 1;
                g.units[2].role = Role::Feeder;
            },
            2,
            Kind::Szlachta,
            vec![(Guard, Why::Feeding), (Press, Why::Led)],
        ),
        (
            |g| g.rules.grip = hold(1, true, 0),
            1,
            Kind::Szlachta,
            vec![(Press, Why::Held)],
        ),
        (
            |g| g.units[1].condition.prone = true,
            1,
            Kind::Szlachta,
            vec![(Press, Why::Prone)],
        ),
        (none, 1, Kind::Ahzra, vec![(Press, Why::Boss)]),
        (none, 1, foe(Sorcerer), vec![(Earth, Why::Earth)]),
        (
            |g| {
                g.units[1].blood = 1;
                g.units[1].f.wounds = g.units[1].f.boxes(3);
            },
            1,
            Kind::Szlachta,
            vec![(Mend, Why::Mends)],
        ),
        (
            |g| {
                g.units[1].blood = 0;
                // It has already gone wild once and can do no more harm.
                g.units[1].condition.nerve.spent = true;
                spent(g);
            },
            1,
            Kind::Szlachta,
            vec![(Flee, Why::Runs), (Press, Why::Second)],
        ),
        // The mindless never run.
        (
            |g| {
                g.units[1].blood = 0;
                spent(g);
            },
            1,
            foe(Corpse),
            vec![(Guard, Why::Helpless), (Press, Why::NoDice)],
        ),
        (
            |g| {
                g.round = 1;
                g.units[1].at = [200., 0., 0.];
                g.units[2].at = [40., 0., 0.];
            },
            1,
            foe(TeutonSword),
            vec![(Guard, Why::Veteran), (Press, Why::Led)],
        ),
        (
            |g| {
                g.units[1].f.mods.ignore_pain = true;
                g.units[1].f.wounds = g.units[1].f.boxes(2);
            },
            1,
            foe(TeutonSword),
            vec![(Guard, Why::Veteran), (Press, Why::Hurt)],
        ),
    ];
    for (n, (set, who, kind, expected)) in cases.into_iter().enumerate() {
        let (mut g, _) = scene(&[kind, Kind::Szlachta]);
        set(&mut g);
        let dice = g.rng;
        g.plan_pack();
        assert_eq!(g.units[who].condition.intent, expected[0].0, "case {n}");
        assert_eq!(g.rng, dice);
        // Whoever loses heart has a second line about that.
        let mut rows = g.choices.drain();
        rows.retain(|c| c.ask == Ask::Stance);
        assert_eq!(rows.len(), 2, "one row for each foe");
        let row = rows.iter().find(|c| c.key == 49 + who).unwrap();
        let expected = options(Pick::Stance, expected);
        assert_eq!(
            (row.ask, &row.options),
            (Ask::Stance, &expected),
            "case {n}"
        );
    }
}

#[test]
fn late_arrivals_record_the_place_they_take() {
    use Intent::*;
    let join = |set: fn(&mut Gate)| {
        let (mut g, _) = scene(&[Kind::Szlachta, Kind::Szlachta]);
        set(&mut g);
        g.join_pack(2);
        let row = read(&mut g, Ask::Stance).remove(0);
        assert_eq!(row[0].pick, Pick::Stance(g.units[2].condition.intent));
        row
    };
    let stance = |rows: &[(Intent, Why)]| options(Pick::Stance, rows.to_vec());
    assert_eq!(
        join(|_| ()),
        stance(&[(Circle, Why::Space), (Press, Why::Led)])
    );
    assert_eq!(
        join(|g| g.campaign.floor = 2),
        stance(&[(Press, Why::Joins)])
    );
    assert_eq!(
        join(|g| g.rules.grip = hold(2, true, 0)),
        stance(&[(Press, Why::Held)])
    );
    let alone = |g: &mut Gate| {
        for u in &mut g.units {
            u.condition.intent = Guard;
        }
    };
    assert_eq!(join(alone), stance(&[(Press, Why::Leads)]));
    // A fighter that still has to get up is not leading anything.
    let down = |g: &mut Gate| {
        g.units[1].condition.prone = true;
        g.units[2].condition.intent = Guard;
    };
    assert_eq!(join(down), stance(&[(Press, Why::Leads)]));
}

/// Commit one attack and read why it was that one.
fn blow(kind: Kind, set: impl Fn(&mut Gate)) -> Vec<Reason> {
    let (mut g, h) = scene(&[kind]);
    g.turn = 1;
    g.phase = Phase::Enemy;
    set(&mut g);
    let chosen = g.maneuver();
    assert!(g.choices.drain().is_empty(), "asking is not deciding");
    g.enemy_attack(&h);
    let mut rows = read(&mut g, Ask::Attack);
    // Only a clinch leaves nothing to answer.
    assert_eq!(g.phase == Phase::React, g.rules.grip.is_none());
    if g.phase == Phase::React {
        assert!(g.pending.is_none());
        g.enemy_swing(&h);
    }
    assert_eq!(g.pending.as_ref().unwrap().kind, chosen);
    assert!(read(&mut g, Ask::Attack).is_empty(), "one row for one blow");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][0].pick, Pick::Attack(chosen));
    rows.remove(0)
}

#[test]
fn attack_rows_carry_the_reason_of_the_committed_attack() {
    use Attack::*;
    let k = Kind::Resident;
    let rows = |x: &[(Attack, Why)]| options(Pick::Attack, x.to_vec());
    assert_eq!(blow(Kind::Szlachta, |_| ()), rows(&[(Strike, Why::Usual)]));
    let held = |g: &mut Gate| g.rules.grip = hold(1, true, 0);
    assert_eq!(blow(Kind::Szlachta, held), rows(&[(Crush, Why::Held)]));
    // A captain tackles, but nobody who is still getting up.
    assert_eq!(
        blow(Kind::Captain, |_| ()),
        rows(&[(Tackle, Why::Rhythm), (Strike, Why::Second)])
    );
    assert_eq!(
        blow(Kind::Captain, |g| g.units[HERO].condition.floored = 1),
        rows(&[(Strike, Why::Usual), (Tackle, Why::Reeling)])
    );
    // The hunter brings a stake for a vampire only.
    assert_eq!(
        blow(k(StakeHunter), |_| ()),
        rows(&[(Stake, Why::Vampire), (Strike, Why::Second)])
    );
    assert_eq!(
        blow(k(StakeHunter), |g| g.units[HERO].f.vampire = false),
        rows(&[(Strike, Why::Usual), (Stake, Why::Mortal)])
    );
    // One flask, then whatever is left.
    assert_eq!(
        blow(k(HolyAide), |_| ()),
        rows(&[(Vial, Why::Unspent), (Punch, Why::Second)])
    );
    assert_eq!(
        blow(k(HolyAide), |g| g.campaign.level_mut().spent.push(50)),
        rows(&[(Punch, Why::Bare), (Vial, Why::Used)])
    );
    assert_eq!(
        blow(k(Grenadier), |_| ()),
        rows(&[(Punch, Why::Bare), (Grenade, Why::TooClose)])
    );
    assert_eq!(
        blow(k(BoneBow), |g| g.units[1].at = [200., 0., 0.]),
        rows(&[(Shot, Why::Room), (Punch, Why::Second)])
    );
    let shot = blow(k(LeopoldAide), |_| ());
    assert!(matches!(shot[0].pick, Pick::Attack(k) if k.fire().is_some()));
    assert_eq!((shot[0].why, shot.len()), (Why::Loaded, 1));
    let empty = blow(k(LeopoldAide), |g| {
        let mut a = g.ammo(1).unwrap();
        (a.loaded, a.spare) = (Default::default(), 0);
        g.store_ammo(a);
    });
    assert_eq!(empty[0], Pick::Attack(Punch).why(Why::Bare));
    assert_eq!(empty[1].why, Why::Empty);
    // Ahzra bites in the round after her clinch has opened the way.
    let bite = |g: &mut Gate| {
        g.rules.grip = hold(1, true, 1);
        g.units[1].condition.bite = g.round;
    };
    assert_eq!(
        blow(Kind::Ahzra, bite),
        rows(&[(Bite, Why::Bites), (Crush, Why::Second)])
    );
}

#[test]
fn at_the_defense_prompt_the_last_attack_row_names_the_blow_that_lands() {
    for (n, foes) in PACKS.into_iter().enumerate() {
        let (mut g, h) = scene(foes);
        let mut prompts = 0;
        for _ in 0..500 {
            match g.phase {
                Phase::Explore | Phase::Defeat => break,
                Phase::Player => {
                    g.end_turn();
                    g.units[HERO].acted = false;
                    continue;
                }
                Phase::React => prompts += 1,
                _ => {
                    step(&mut g, &h);
                    continue;
                }
            }
            let who = g.current();
            let mut rows = g.choices.rows.iter().rev();
            let row = rows.find(|c| c.ask == Ask::Attack).unwrap().clone();
            assert_eq!((row.round, row.key), (g.round, g.units[who].key));
            step(&mut g, &h);
            let hit = g.pending.as_ref().unwrap();
            assert_eq!((hit.who, hit.to), (who, HERO));
            assert_eq!(row.options[0].pick, Pick::Attack(hit.kind), "pack {n}");
        }
        assert!(prompts > 1, "pack {n}, {prompts} prompts");
    }
}

#[test]
fn a_blow_the_prompt_did_not_name_gets_its_own_row() {
    use Attack::{Strike, Tackle};
    let rows = |x: &[(Attack, Why)]| options(Pick::Attack, x.to_vec());
    // The reach of a spear takes the last die of a tackle.
    let (mut g, h) = scene(&[Kind::Captain]);
    g.campaign.party.lead = Person::Erik;
    g.campaign.bag.add(Item::Spear, 1);
    assert!(g.campaign.bag.equip(Item::Spear));
    g.refresh(&h);
    let f = &mut g.units[1].f;
    (f.strength, f.potence, f.brawl) = (1, 0, 0);
    (g.round, g.turn, g.phase) = (3, 1, Phase::Enemy);
    g.enemy_attack(&h);
    assert_eq!(g.phase, Phase::React);
    assert_eq!(
        read(&mut g, Ask::Attack),
        [rows(&[(Strike, Why::Fallback), (Tackle, Why::NoDice)])]
    );
    // Claws put the spear away, and the captain tackles after all.
    g.blood_power(&h, vitae::Power::Feral);
    g.enemy_swing(&h);
    assert_eq!(g.pending.as_ref().unwrap().kind, Tackle);
    assert_eq!(
        read(&mut g, Ask::Attack),
        [rows(&[(Tackle, Why::Rhythm), (Strike, Why::Second)])]
    );

    // A save made at the prompt comes back without its record.
    let (mut g, h) = scene(&[Kind::Szlachta]);
    (g.turn, g.phase) = (1, Phase::Enemy);
    g.enemy_attack(&h);
    assert_eq!(g.phase, Phase::React);
    g.choices = Default::default();
    g.enemy_swing(&h);
    assert_eq!(read(&mut g, Ask::Attack), [rows(&[(Strike, Why::Usual)])]);
}

/// Ask for a defense against a blow and read the reason for the answer.
fn guard(kind: Kind, blow: Attack, set: impl Fn(&mut Gate)) -> (Defense, Vec<Reason>) {
    let (mut g, _) = scene(&[kind]);
    g.units[1].condition.intent = Intent::Press;
    set(&mut g);
    let dice = g.rng;
    let seen = g.enemy_guard(1, blow);
    assert!(g.choices.drain().is_empty(), "a preview is not a decision");
    let d = g.enemy_defense(1, blow);
    assert_eq!((d, g.rng), (seen, dice));
    let mut rows = read(&mut g, Ask::Defense);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0][0].pick, Pick::Defense(d));
    (d, rows.remove(0))
}

#[test]
fn defense_rows_say_why_an_action_was_kept_or_spent() {
    use Attack::Strike;
    type Set = fn(&mut Gate);
    let bare = Pick::Defense(Defense::None);
    // Nothing to decide: one option, one reason.
    let cases: [(Set, Why); 8] = [
        (|g| g.units[1].thought_mut().exposed = true, Why::Invaded),
        (|g| g.units[1].wild_mut().rage = 2, Why::Frenzied),
        (|g| g.rules.surprise = Some((1, true)), Why::Surprised),
        (|g| g.rules.grip = hold(1, true, 0), Why::Held),
        (|g| g.units[1].condition.prone = true, Why::Prone),
        (|g| g.units[1].condition.dazed = g.round, Why::Dazed),
        (|g| g.units[1].acted = true, Why::Acted),
        (
            |g| {
                g.units[1].score = g.units[HERO].score;
                g.units[1].rating = g.units[HERO].rating;
            },
            Why::Tied,
        ),
    ];
    for (set, why) in cases {
        let (d, row) = guard(Kind::Szlachta, Strike, set);
        assert_eq!((d, row), (Defense::None, vec![bare.why(why)]));
    }

    // It means to attack. The best defense was real, and too dear.
    let (_, row) = guard(Kind::Szlachta, Strike, |_| ());
    assert_eq!(row[0], bare.why(Why::Saves));
    assert_eq!((row.len(), row[1].why), (2, Why::Costs));
    let best = row[1].pick;

    // The same fighter on guard spends it on that same defense. Claws and
    // bare skin leave nothing else against a blade.
    let on_guard = |g: &mut Gate| g.units[1].condition.intent = Intent::Guard;
    let dodge = Pick::Defense(Defense::Dodge(0));
    let only = [dodge.why(Why::Sole), bare.why(Why::Defensive)];
    let (_, row) = guard(Kind::Szlachta, Strike, on_guard);
    assert_eq!((row[0].pick, row), (best, only.to_vec()));
    // With a sword it could also parry or block a kick. The best odds win,
    // and among equals the parry, because it hits back.
    let armed = |dots: [u8; 3]| {
        move |g: &mut Gate| {
            on_guard(g);
            let f = &mut g.units[1].f;
            f.weapon = Weapon::Sword;
            [f.skill, f.brawl, f.athletics] = dots;
        }
    };
    let kick = |set: &dyn Fn(&mut Gate)| guard(Kind::Szlachta, Attack::Kick, set);
    let (d, row) = kick(&armed([2, 3, 2]));
    let whys = |row: &[Reason]| row.iter().map(|r| r.why).collect::<Vec<_>>();
    let rest = [Why::Worse, Why::Worse, Why::Defensive];
    assert_eq!(d, Defense::Block(0));
    assert_eq!(whys(&row), [&[Why::Odds], &rest[..]].concat());
    let (d, row) = kick(&armed([3, 3, 3]));
    assert_eq!(d, Defense::Parry(0));
    assert_eq!(whys(&row), [&[Why::Counter], &rest[..]].concat());
    // Bent by a rite the same fighter can only dodge.
    let (_, row) = kick(&|g| {
        armed([3, 3, 3])(g);
        g.units[1].rites_mut().bent = 1;
    });
    assert_eq!(row, only);
    let empty = |g: &mut Gate| {
        on_guard(g);
        spent(g);
    };
    let (_, row) = guard(Kind::Szlachta, Strike, empty);
    assert_eq!(row[0], bare.why(Why::NoneWorks));
    assert!(row[1..].iter().all(|r| r.why == Why::NoGuard), "{row:?}");

    // On its last level it covers up, one level earlier it still attacks.
    let left = |levels| {
        move |g: &mut Gate| {
            let f = &mut g.units[1].f;
            f.mods.ignore_pain = true;
            f.wounds = f.boxes(f.track.levels() - levels);
        }
    };
    let (d, row) = guard(Kind::Szlachta, Strike, left(1));
    assert_ne!(d, Defense::None);
    assert_eq!(*row.last().unwrap(), bare.why(Why::Dying));
    let (_, row) = guard(Kind::Szlachta, Strike, left(2));
    assert_eq!(row[0], bare.why(Why::Saves));

    // A trained captain covers up once hurt, or against a stake.
    let hurt = |g: &mut Gate| g.units[1].f.wounds = g.units[1].f.boxes(2);
    let (d, row) = guard(Kind::Captain, Strike, hurt);
    assert!(d != Defense::None && *row.last().unwrap() == bare.why(Why::Hurt));
    let (d, row) = guard(Kind::Captain, Attack::Great, |_| ());
    assert!(d != Defense::None && *row.last().unwrap() == bare.why(Why::Danger));

    // Full defense goes on until the dice run out.
    let full = |g: &mut Gate| {
        g.units[1].acted = true;
        g.units[1].condition.full_guard = Some(Defense::Dodge(0));
    };
    let (_, row) = guard(Kind::Szlachta, Strike, full);
    assert_eq!(row, [dodge.why(Why::Guarding)]);
    let empty = |g: &mut Gate| {
        full(g);
        spent(g);
    };
    let (_, row) = guard(Kind::Szlachta, Strike, empty);
    assert_eq!(row, [bare.why(Why::Misfit), dodge.why(Why::NoGuard)]);
}

#[test]
fn power_rows_record_a_spent_gift_and_what_it_beat() {
    let cast = |kind, set: fn(&mut Gate)| {
        let (mut g, h) = scene(&[Kind::Resident(kind)]);
        g.turn = 1;
        g.phase = Phase::Enemy;
        g.units[1].condition.intent = Intent::Circle;
        set(&mut g);
        // The strip over its head asks the same question all the time.
        let ready = g.ready_gift(1);
        assert!(g.choices.drain().is_empty());
        g.enemy_disciplines(&h, 1);
        let used = g.units[1].hostile().used.last().copied();
        let mut rows = read(&mut g, Ask::Power);
        assert_eq!(rows.first().map(|r| r[0].pick), used.map(Pick::Power));
        assert_eq!(ready, used);
        rows.pop().unwrap_or_default()
    };
    let rows = |x: &[(Gift, Why)]| options(Pick::Power, x.to_vec());
    // Its kind stiffens a foe before it does anything else.
    assert_eq!(
        cast(Mercurio, |_| ()),
        rows(&[
            (Rigor, Why::Ready),
            (Call, Why::Second),
            (Read, Why::Second)
        ])
    );
    assert_eq!(
        cast(Mercurio, |g| {
            let mut u = Unit::new(9, 90, Kind::Szlachta, [0., 58., 0.], 0);
            u.engaged = true;
            g.units.push(u);
            g.hud.views.visible.push(true);
        }),
        rows(&[
            (Rigor, Why::Ready),
            (Call, Why::Second),
            (Read, Why::Second)
        ])
    );
    assert_eq!(
        cast(Mercurio, |g| g.units[1].hostile_mut().used.push(Rigor)),
        rows(&[(Read, Why::Ready), (Rigor, Why::Used), (Call, Why::Second)])
    );
    assert_eq!(
        cast(Magus, |g| {
            // Fire needs room.
            g.units[1].at = [200., 0., 0.];
            g.campaign.journey.vitae.as_mut().unwrap().generation = 10;
        }),
        rows(&[(Flame, Why::Ready), (Command, Why::Second)])
    );
    assert_eq!(
        cast(TzimElder, |g| g.units[1].blood = 0),
        rows(&[(Call, Why::Ready), (Bone, Why::NoBlood)])
    );
    // Nothing spent, nothing recorded.
    assert_eq!(cast(Adept, |g| g.round = 0), rows(&[(Read, Why::Ready)]));
    assert_eq!(
        cast(Adept, |g| g.units[1].condition.prone = true),
        rows(&[])
    );
}

#[test]
fn blood_behind_a_blow_or_a_wound_is_a_power_row_too() {
    let spend = |set: fn(&mut Gate), soak: bool| {
        let (mut g, h) = scene(&[Kind::Resident(TzimElder)]);
        g.turn = 1;
        g.phase = Phase::Enemy;
        let f = &mut g.units[1].f;
        (f.potence, f.celerity, f.fortitude) = (2, 0, 0);
        set(&mut g);
        let blood = g.units[1].blood;
        if soak {
            g.enemy_soak(1, Attack::Strike);
        } else {
            g.enemy_physical(&h, 1, Attack::Strike);
        }
        let mut rows = read(&mut g, Ask::Power);
        assert_eq!(rows.len(), usize::from(blood - g.units[1].blood));
        rows.pop().unwrap_or_default()
    };
    let rows = |x: &[(Gift, Why)]| options(Pick::Power, x.to_vec());
    assert_eq!(spend(|_| (), false), rows(&[(Might, Why::Settled)]));
    assert_eq!(spend(|g| g.round = 1, false), rows(&[]));
    assert_eq!(
        spend(|g| g.units[1].f.wounds = 1, false),
        rows(&[(Might, Why::Hurt)])
    );
    let fast = |g: &mut Gate| g.units[1].f.celerity = 1;
    assert_eq!(
        spend(fast, false),
        rows(&[(Might, Why::Settled), (Speed, Why::Unhurt)])
    );
    let fast = |g: &mut Gate| {
        g.units[1].f.celerity = 1;
        g.units[1].f.wounds = 1;
    };
    assert_eq!(
        spend(fast, false),
        rows(&[(Speed, Why::Hurt), (Might, Why::Second)])
    );
    assert_eq!(spend(|_| (), true), rows(&[]));
    let tough = |g: &mut Gate| {
        g.units[1].f.fortitude = 1;
        g.units[1].f.wounds = 1;
    };
    assert_eq!(spend(tough, true), rows(&[(Endurance, Why::Hurt)]));
}

#[test]
fn an_attack_turn_says_how_the_target_came_into_reach() {
    let plain = turn_of(Kind::Szlachta, |_| ());
    assert_eq!(plain, [act(Act::Attack, Why::InReach)]);
    let walked = turn_of(Kind::Szlachta, |g| g.units[1].at = [250., 0., 0.]);
    assert_eq!(walked, [act(Act::Attack, Why::Closed)]);
    let held = turn_of(Kind::Szlachta, |g| g.rules.grip = hold(1, true, 1));
    assert_eq!(held, [act(Act::Attack, Why::Held)]);
    let from = |x: f32| turn_of(Kind::Resident(LeopoldAide), |g| g.units[1].at = [x, 0., 0.]);
    assert_eq!(from(250.), [act(Act::Attack, Why::Shot)]);
    // Too close to a blade it takes a few steps back first.
    assert_eq!(from(150.), [act(Act::Attack, Why::Vantage)]);
}

#[test]
fn a_walk_that_ends_short_is_an_advance_and_no_walk_is_idle() {
    let far = |g: &mut Gate| {
        g.units[HERO].at = [-290., -290., 0.];
        g.units[1].at = [290., 290., 0.];
        g.units[1].condition.hobbled = true;
    };
    let attack = |why| Pick::Turn(Act::Attack).why(why);
    let short = turn_of(Kind::Szlachta, far);
    assert_eq!(
        short,
        [act(Act::Advance, Why::Closing), attack(Why::TooFar)]
    );
    // Too badly hurt to strike, it does not walk up to be struck.
    let lame = turn_of(Kind::Szlachta, |g| {
        far(g);
        g.units[1].blood = 0;
        g.units[1].f.wounds = g.units[1].f.boxes(4);
    });
    assert_eq!(lame, [act(Act::Guard, Why::NoDice)]);
    let rooted = turn_of(Kind::Szlachta, |g| {
        far(g);
        g.units[1].f.mods.speed_divisor = 0;
    });
    assert_eq!(rooted, [act(Act::Guard, Why::NoRoute)]);
    let cut_off = turn_of(Kind::Szlachta, |g| {
        far(g);
        // Two floors without a passage between them.
        let mut there = nav::Map::practice_floor().faces.remove(0);
        for p in &mut there.corners {
            p[0] += 600.;
        }
        there.centre[0] = 600.;
        g.map.faces.push(there);
        g.units[HERO].at = [290., 0., 0.];
        g.units[1].at = [500., 0., 0.];
    });
    assert_eq!(cut_off, [act(Act::Guard, Why::NoRoute)]);
}

#[test]
fn an_unseen_or_untouchable_target_is_a_lost_turn() {
    let walled = turn_of(Kind::Szlachta, |g| {
        g.map.doors.push(wall(20.));
    });
    assert_eq!(walled, [act(Act::Lost, Why::NoSight)]);
    let hidden = turn_of(Kind::Szlachta, |g| {
        g.units[HERO].thought_mut().hidden = Some(Person::Lily)
    });
    assert_eq!(hidden, [act(Act::Lost, Why::Hidden)]);
    let mist = turn_of(Kind::Szlachta, |g| {
        // The hero's own turn would end the shelter, so begin after it.
        g.turn = 0;
        g.units[HERO].wild_mut().shelter = Some(Art::Meld);
    });
    assert_eq!(mist, [act(Act::Lost, Why::Untouchable)]);
}

#[test]
fn a_shelter_raised_against_the_blow_loses_the_target() {
    let (mut g, h) = scene(&[Kind::Szlachta]);
    g.end_turn();
    g.units[HERO].acted = false;
    g.choices.drain();
    while g.phase != Phase::React {
        assert_eq!(g.phase, Phase::Enemy);
        g.advance(&h, 10_000);
    }
    assert!(read(&mut g, Ask::Turn).is_empty());
    g.units[HERO].wild_mut().shelter = Some(Art::Meld);
    g.pass_enemy();
    assert_eq!(
        read(&mut g, Ask::Turn),
        [[act(Act::Lost, Why::Untouchable)]]
    );
    while g.phase == Phase::Resolve {
        g.advance(&h, 10_000);
    }
    assert!(read(&mut g, Ask::Turn).is_empty());
}

#[test]
fn turns_taken_away_say_who_took_them() {
    let foe = Kind::Resident(TzimNeonate);
    let obeys = turn_of(foe, |g| g.units[1].wild_mut().obey = true);
    assert_eq!(obeys, [act(Act::Swayed, Why::Obeys)]);
    for art in ["Charm", "Summon"] {
        let charmed = turn_of(foe, |g| {
            let spell = serde_json::json!({
                "art": art, "source": "Christof", "strength": 1, "rounds": 3,
            });
            let magic = serde_json::json!({ "influence": spell });
            g.units[1].at = [200., 0., 0.];
            g.units[1].condition.powers.magic = serde_json::from_value(magic).unwrap();
        });
        assert_eq!(charmed, [act(Act::Swayed, Why::Charmed)]);
    }
    // Majesty is a roll. Either it falters or it does what it came for.
    let mut seen = std::collections::BTreeSet::new();
    for seed in 1..40 {
        let row = turn_of(foe, |g| {
            g.rng = seed;
            g.wits = wits::Wits::from_dice(seed);
            g.units[HERO].condition.powers.magic.majesty = 9;
        });
        assert_ne!(row[0].pick, Pick::Turn(Act::Idle));
        if row[0].pick == Pick::Turn(Act::Swayed) {
            assert_eq!(row, [act(Act::Swayed, Why::Awed)]);
        }
        seen.insert(row[0].pick == Pick::Turn(Act::Swayed));
    }
    assert_eq!(seen.len(), 2);
}

#[test]
fn covering_fire_pins_or_lets_the_turn_go_on() {
    let mut seen = std::collections::BTreeMap::new();
    let mut own = 0;
    for seed in 1..200 {
        let (mut g, h) = scene(&[Kind::Szlachta]);
        g.rng = seed;
        g.wits = wits::Wits::from_dice(seed);
        g.campaign.bag.ranged = true;
        g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
        g.units[1].at = [250., 0., 0.];
        g.rules.suppression = Some(1);
        let from = g.history.len();
        let mut rows = play(&mut g, &h);
        // Caught in its own turn, not by a tie.
        assert!(rows.iter().all(|c| c.options[0].why != Why::Tied));
        own += rows
            .iter()
            .filter(|c| c.options[0].why == Why::OwnTurn)
            .count();
        rows.retain(|c| c.ask == Ask::Turn);
        assert_eq!(rows.len(), 1, "seed {seed} {rows:#?}\n{:#?}", g.history);
        let log = g.history[..g.history.len() - from].join("\n");
        let r = rows[0].options[0];
        let held = r == act(Act::Pinned, Why::Covered);
        assert_eq!(
            held,
            log.contains("holds back under suppressive fire"),
            "{log}"
        );
        if r.why == Why::CutDown {
            assert!(!g.units[1].alive());
        }
        *seen.entry(format!("{:?} {:?}", r.pick, r.why)).or_insert(0) += 1;
    }
    assert!(seen.keys().any(|k| k.contains("Covered")));
    assert!(seen.keys().any(|k| k.contains("Attack")));
    assert!(own > 0);
}

#[test]
fn quiet_turns_have_their_own_accounts() {
    let k = Kind::Resident;
    let reload = turn_of(k(LeopoldAide), |g| {
        let mut a = g.ammo(1).unwrap();
        a.loaded = Default::default();
        a.spare = 3;
        g.store_ammo(a);
    });
    assert_eq!(reload, [act(Act::Reload, Why::Empty)]);
    let cast = turn_of(k(Cantor), |g| g.units[1].at = [200., 0., 0.]);
    assert_eq!(cast, [act(Act::Cast, Why::Ready)]);
    let earth = turn_of(k(Sorcerer), |g| g.units[1].condition.intent = Intent::Earth);
    assert_eq!(earth, [act(Act::Earth, Why::Earth)]);
    let circle = turn_of(Kind::Szlachta, |g| {
        g.units[1].condition.intent = Intent::Circle
    });
    assert_eq!(circle, [act(Act::Circle, Why::Space)]);
    let narrow = turn_of(Kind::Szlachta, |g| {
        g.units[1].condition.intent = Intent::Circle;
        g.map.faces.clear();
    });
    assert_eq!(narrow, [act(Act::Guard, Why::NoWay)]);
    let mend = turn_of(Kind::Szlachta, |g| {
        g.units[1].condition.intent = Intent::Mend;
        g.units[1].blood = 1;
        g.units[1].f.wounds = g.units[1].f.boxes(3);
    });
    assert_eq!(mend, [act(Act::Guard, Why::Mends)]);
    // Planned to mend, but the blood of the round went elsewhere.
    let paid = turn_of(Kind::Szlachta, |g| {
        g.units[1].condition.intent = Intent::Mend;
        g.units[1].blood = 1;
        g.units[1].f.wounds = g.units[1].f.boxes(3);
        g.units[1].hostile_mut().paid = true;
    });
    assert_eq!(paid, [act(Act::Guard, Why::Paid)]);
    let dry = turn_of(Kind::Szlachta, |g| {
        g.units[1].condition.intent = Intent::Mend;
        g.units[1].blood = 0;
    });
    assert_eq!(dry, [act(Act::Guard, Why::NoBlood)]);
    let guard = turn_of(Kind::Szlachta, |g| {
        g.units[1].condition.intent = Intent::Guard
    });
    assert_eq!(guard, [act(Act::Guard, Why::Stance)]);
    // Getting up comes first, even with an empty gun in hand.
    for kind in [Kind::Szlachta, Kind::Ahzra, k(LeopoldAide)] {
        let rise = turn_of(kind, |g| {
            g.units[1].condition.prone = true;
            if let Some(mut a) = g.ammo(1) {
                a.loaded = Default::default();
                a.spare = 3;
                g.store_ammo(a);
            }
        });
        assert_eq!(rise, [act(Act::Rise, Why::Prone)], "{kind:?}");
    }
    // It meant to guard, with nothing left to guard with. It gets away while
    // it can.
    let empty = |g: &mut Gate| {
        g.units[1].condition.intent = Intent::Guard;
        spent(g);
    };
    let flees = turn_of(Kind::Szlachta, empty);
    assert_eq!(flees, [act(Act::Retreat, Why::Helpless)]);
    let rooted = turn_of(Kind::Szlachta, |g| {
        empty(g);
        g.units[1].f.mods.speed_divisor = 0;
    });
    assert_eq!(rooted, [act(Act::Idle, Why::NoGuard)]);
}

#[test]
fn an_enemy_that_drops_its_plan_says_so() {
    let stance = |set: fn(&mut Gate)| {
        let (mut g, h) = scene(&[Kind::Szlachta]);
        g.units[1].condition.intent = Intent::Circle;
        set(&mut g);
        g.end_turn();
        // Stop where the plan is dropped. The next round makes a new one.
        for _ in 0..500 {
            let rows = read(&mut g, Ask::Stance);
            if g.round != 2 {
                return (None, g.units[1].condition.intent);
            }
            if let [row] = rows.as_slice() {
                return (Some(row.clone()), g.units[1].condition.intent);
            }
            assert!(rows.is_empty(), "{rows:#?}");
            step(&mut g, &h);
        }
        panic!("the round never ends")
    };
    let dropped = |why| {
        let press = Pick::Stance(Intent::Press).why(why);
        let plan = Pick::Stance(Intent::Circle).why(Why::Second);
        (Some(vec![press, plan]), Intent::Circle)
    };
    let rage = stance(|g| g.units[1].wild_mut().rage = 2);
    assert_eq!(rage, dropped(Why::Frenzied));
    let calm = stance(|g| g.units[1].wild_mut().pacified = 2);
    assert_eq!(calm, dropped(Why::Silenced));
    let unseen = stance(|g| g.units[1].condition.powers.veil = true);
    assert_eq!(unseen, dropped(Why::Unseen));
    let same = stance(|g| {
        g.units[1].wild_mut().rage = 2;
        g.units[1].condition.intent = Intent::Press;
    });
    assert_eq!(same, (None, Intent::Press));
}

#[test]
fn a_boss_that_heals_and_attacks_leaves_both_rows() {
    let (mut g, h) = scene(&[Kind::Ahzra]);
    g.units[1].condition.intent = Intent::Press;
    g.units[1].blood = 4;
    g.units[1].f.wounds = g.units[1].f.boxes(3);
    let rows = play(&mut g, &h);
    let mend = Pick::Stance(Intent::Mend).why(Why::Mends);
    let place = |f: &dyn Fn(&Choice) -> bool| rows.iter().position(f);
    let healed = place(&|c| c.ask == Ask::Power && c.options == [mend]);
    let struck = place(&|c| c.options[0].pick == Pick::Turn(Act::Attack));
    assert!(healed.is_some() && healed < struck, "{rows:#?}");
}

#[test]
fn a_turn_without_dice_goes_into_getting_away() {
    assert_eq!(
        turn_of(Kind::Szlachta, spent),
        [act(Act::Retreat, Why::Helpless)]
    );
    let rooted = turn_of(Kind::Szlachta, |g| {
        spent(g);
        g.units[1].f.mods.speed_divisor = 0;
    });
    assert_eq!(rooted, [act(Act::Idle, Why::NoGuard)]);
    let stumbles = turn_of(Kind::Szlachta, |g| {
        spent(g);
        g.units[1].condition.stumble = true;
    });
    // Steady again, and that is the whole turn.
    assert_eq!(stumbles, [act(Act::Rise, Why::Footing)]);
    // In a clinch it tries to break free, if it still can.
    let feeble = |g: &mut Gate| {
        g.rules.grip = hold(1, true, 1);
        g.units[1].f.strength = 0;
        g.units[1].f.potence = 0;
        g.units[1].f.damage = 0;
    };
    let tries = turn_of(Kind::Szlachta, |g| {
        feeble(g);
        g.units[1].f.brawl = 3;
    });
    assert_eq!(tries, [act(Act::Struggle, Why::TooWeak)]);
    let limp = turn_of(Kind::Szlachta, |g| {
        feeble(g);
        g.units[1].f.brawl = 0;
    });
    assert_eq!(limp, [act(Act::Struggle, Why::TooWeak)]);
}

#[test]
fn a_hurt_master_of_shadows_vanishes() {
    let gone = turn_of(Kind::Resident(Underprince), |g| {
        g.units[1].f.wounds = g.units[1].f.boxes(2);
    });
    assert_eq!(gone, [act(Act::Vanish, Why::Hurt)]);
}

#[test]
fn a_celerity_action_belongs_to_the_turn_that_bought_it() {
    let swift = |kind, set: fn(&mut Gate)| {
        turn_of(kind, |g| {
            g.units[1].f.celerity = 1;
            g.units[1].condition.powers.buy_speed();
            set(g);
        })
    };
    let twice = swift(Kind::Szlachta, |_| ());
    assert_eq!(twice, [act(Act::Attack, Why::InReach)]);
    // The blow counts for more than the watch it kept before, or the spell.
    let guard = swift(Kind::Szlachta, |g| {
        g.units[1].condition.intent = Intent::Guard
    });
    assert_eq!(guard, [act(Act::Attack, Why::InReach)]);
    let cast = swift(Kind::Resident(Cantor), |g| g.units[1].at = [200., 0., 0.]);
    assert_eq!(cast, [act(Act::Attack, Why::Closed)]);
    let nothing = swift(Kind::Szlachta, spent);
    assert_eq!(nothing, [act(Act::Retreat, Why::Helpless)]);
}

#[test]
fn a_dazed_foe_has_no_turn_and_a_free_ambush_has_its_own() {
    let told = |g: &mut Gate, h: &Handle| {
        let mut rows = play(g, h);
        rows.retain(|c| c.ask == Ask::Turn);
        rows.len()
    };
    let (mut g, h) = scene(&[Kind::Szlachta]);
    g.units[1].condition.dazed = 3;
    assert_eq!((told(&mut g, &h), g.round), (1, 3));
    assert_eq!((told(&mut g, &h), g.round), (0, 4));
    assert_eq!((told(&mut g, &h), g.round), (1, 5));
    let (mut g, h) = scene(&[Kind::Szlachta]);
    g.rules.enemy_ambush = Some((1, true));
    g.order = vec![0, 1, 1];
    assert_eq!(told(&mut g, &h), 2);
}

/// A battle to its end. The hero follows a fixed script.
struct Bout {
    end: String,
    rows: Vec<Choice>,
    /// Round and key of every turn an enemy began.
    turns: Vec<(u32, usize)>,
}

fn bout(foes: &[Kind], seed: u64, drain: bool) -> Bout {
    let (mut g, h) = scene(foes);
    g.rng = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    g.wits = wits::Wits::from_dice(g.rng);
    let mut rows = vec![];
    let mut slots = std::collections::BTreeSet::new();
    for n in 0..2_000 {
        if drain {
            rows.extend(g.choices.drain());
        }
        let who = g.current();
        if matches!(g.phase, Phase::Enemy | Phase::React)
            && who >= g.team()
            && !g.units[who].condition.powers.late
        {
            slots.insert((g.round, g.units[who].key, g.turn));
        }
        if g.round > 25 || matches!(g.phase, Phase::Explore | Phase::Defeat) {
            break;
        }
        if g.give_in(&h) {
            continue;
        }
        let parry = Defense::Parry(0);
        match g.phase {
            _ if g.walk.is_some() => g.advance(&h, 10_000),
            Phase::React if n % 2 == 0 && g.can_guard(parry, 0) => g.defend(&h, parry),
            Phase::Player if g.hero().acted => g.end_turn(),
            Phase::Player if g.can_plan(Plan::Escape) => g.declare(&h, Plan::Escape),
            Phase::Player if g.can_plan(Plan::Rise(false)) => g.declare(&h, Plan::Rise(false)),
            Phase::Player => {
                let to = g.target.filter(|&i| g.possible(g.primary(), i));
                match to {
                    Some(_) => g.attack(&h, g.primary()),
                    None => g.end_turn(),
                }
            }
            _ => step(&mut g, &h),
        }
    }
    rows.extend(g.choices.drain());
    let units: Vec<_> = g
        .units
        .iter()
        .map(|u| (u.key, u.at, u.f.wounds, u.blood, u.condition.intent))
        .collect();
    let end = format!("{:#?}", (g.rng, g.phase, g.round, units, &g.history));
    let turns = slots.into_iter().map(|(round, key, _)| (round, key));
    Bout {
        end,
        rows,
        turns: turns.collect(),
    }
}

const PACKS: [&[Kind]; 5] = [
    &[Kind::Szlachta, Kind::Szlachta, Kind::Szlachta],
    &[
        Kind::Resident(TeutonSword),
        Kind::Resident(LeopoldAide),
        Kind::Szlachta,
    ],
    &[Kind::Resident(RedKnight), Kind::Resident(Cantor)],
    &[Kind::Resident(TzimElder), Kind::Resident(Underprince)],
    &[Kind::Resident(Sorcerer), Kind::Szlachta],
];

#[test]
fn reading_the_ledger_never_changes_a_battle() {
    for (n, foes) in PACKS.into_iter().enumerate() {
        for seed in 1..=8 {
            let (read, left) = (bout(foes, seed, true), bout(foes, seed, false));
            assert_eq!(read.end, left.end, "pack {n}, seed {seed}");
            let tail = &read.rows[read.rows.len().saturating_sub(Ledger::ROWS)..];
            assert_eq!(tail, left.rows, "pack {n}, seed {seed}");
        }
    }
}

#[test]
fn every_enemy_turn_in_a_battle_has_exactly_one_account() {
    let mut acts = std::collections::BTreeMap::new();
    for (n, foes) in PACKS.into_iter().enumerate() {
        for seed in 1..=8 {
            let mut b = bout(foes, seed, true);
            let turns = b.rows.iter().filter(|c| c.ask == Ask::Turn);
            let mut told: Vec<_> = turns.map(|c| (c.round, c.key)).collect();
            told.sort_unstable();
            b.turns.sort_unstable();
            assert_eq!(told, b.turns, "pack {n}, seed {seed}\n{}", b.end);
            for c in &b.rows {
                assert!(!c.options.is_empty() && c.options.len() <= Gate::OPTIONS);
                if c.ask == Ask::Turn {
                    *acts.entry(c.options[0].pick.label()).or_insert(0) += 1;
                }
            }
        }
    }
    assert!(acts.len() >= 5, "{acts:?}");
}

#[test]
fn a_row_names_the_hero_it_is_about() {
    // Christof cannot be seen, so the foe turns to Wilhem.
    let (mut g, h) = company();
    g.units[HERO].wild_mut().shelter = Some(Art::Meld);
    g.focus_next_actor();
    assert_eq!(g.hero().person, Some(Person::Wilhem));
    g.phase = Phase::Enemy;
    for _ in 0..3 {
        g.advance(&h, 10_000);
    }
    let rows = g.choices.drain();
    assert!(rows.len() > 1);
    for c in rows {
        assert_eq!(c.hero, Person::Wilhem, "{c:?}");
    }
}

#[test]
fn a_single_round_is_not_called_rounds() {
    for (spare, told) in [(1, "1 round"), (2, "2 rounds")] {
        let (mut g, _) = scene(&[Kind::Resident(LeopoldAide)]);
        let mut a = g.ammo(1).unwrap();
        (a.loaded, a.spare) = (Default::default(), spare);
        g.store_ammo(a);
        assert!(g.enemy_reload(1));
        let log = serde_json::to_string(&g.feed).unwrap();
        assert!(log.contains(&format!("reloads / {told}")), "{log}");
        assert!(!log.contains("1 rounds"), "{log}");
    }
}

/// Whoever follows a command leaves the gun alone.
#[test]
fn a_commanded_gunman_does_not_reload_first() {
    let empty = |g: &mut Gate| {
        let mut a = g.ammo(1).unwrap();
        (a.loaded, a.spare) = (Default::default(), 3);
        g.store_ammo(a);
    };
    let free = turn_of(Kind::Resident(LeopoldAide), empty);
    let told = turn_of(Kind::Resident(LeopoldAide), |g| {
        empty(g);
        g.units[1].wild_mut().obey = true;
    });
    assert!(format!("{free:?}").contains("Reload"), "{free:?}");
    assert!(!format!("{told:?}").contains("Reload"), "{told:?}");
}

/// Whoever cannot take a single step says so instead of advancing.
#[test]
fn a_foe_that_cannot_move_does_not_claim_to_advance() {
    let far = |g: &mut Gate| {
        g.units[HERO].at = [-290., -290., 0.];
        g.units[1].at = [290., 290., 0.];
    };
    let told = |set: &dyn Fn(&mut Gate)| {
        let (mut g, h) = scene(&[Kind::Szlachta]);
        set(&mut g);
        play(&mut g, &h);
        serde_json::to_string(&g.feed).unwrap()
    };
    let walks = told(&|g| {
        far(g);
        g.units[1].condition.hobbled = true;
    });
    assert!(
        walks.contains("advances") && !walks.contains("cannot reach"),
        "{walks}"
    );
    let rooted = told(&|g| {
        far(g);
        g.units[1].f.mods.speed_divisor = 0;
    });
    let cut_off = told(&|g| {
        // Two floors without a passage between them.
        let mut there = nav::Map::practice_floor().faces.remove(0);
        for p in &mut there.corners {
            p[0] += 600.;
        }
        there.centre[0] = 600.;
        g.map.faces.push(there);
        g.units[HERO].at = [290., 0., 0.];
        g.units[1].at = [500., 0., 0.];
    });
    // A dive earlier in the round is no step towards anybody.
    let dived = told(&|g| {
        far(g);
        g.units[1].f.mods.speed_divisor = 0;
        g.units[1].condition.moved = 60.;
    });
    // It covers up where it stands.
    for feed in [&rooted, &cut_off, &dived] {
        assert!(
            feed.contains("guards") && !feed.contains("advances"),
            "{feed}"
        );
    }
    // Behind a closed door there is nobody to cover up against.
    let blind = told(&|g| {
        g.map.doors.push(wall(20.));
        g.units[1].f.mods.speed_divisor = 0;
    });
    assert!(
        blind.contains("cannot reach") && !blind.contains("advances"),
        "{blind}"
    );
}
