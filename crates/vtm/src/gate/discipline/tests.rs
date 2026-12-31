use super::*;
use tactics::Follow;

pub(super) fn battle(role: Resident) -> (Gate, Handle) {
    let h = Handle(crate::live::Live::new(Default::default()));
    let mut c = Campaign::default();
    let mut v = Vitae::christof(true);
    v.instructed = true;
    v.pool = 9;
    v.celerity = 2;
    v.potence = 2;
    c.journey.vitae = Some(v);
    let mut g = Gate::new(47, c, None);
    g.map = nav::Map::practice_floor();
    g.hud.views.visible = vec![true; 2];
    let mut hero = Unit::new(1, 1, Kind::Christof, [0.; 3], 0);
    hero.f = Gate::equipped_fighter(&g.campaign, 0);
    hero.person = Some(Person::Christof);
    hero.engaged = true;
    hero.score = 12;
    let mut u = Unit::new(2, 2, Kind::Resident(role), [38., 0., 0.], 0);
    u.assign(Role::Resident(role), &g.campaign);
    u.score = 7;
    u.engaged = true;
    g.units = vec![hero, u];
    g.phase = Phase::Player;
    g.round = 2;
    g.order = vec![0, 1];
    g.target = Some(1);
    g.blood_bar();
    (g, h)
}
/// A power that needs a foe is armed first and then used on the marked one.
fn cast(g: &mut Gate, h: &Handle, p: Power) {
    g.act(h, Action::Blood(p));
    if let (Some(armed), Some(i)) = (g.hud.world.power, g.target) {
        g.act(h, Action::Cast(armed, i));
    }
}

#[test]
fn active_powers_cost_blood_once_then_return_dice_at_the_next_initiative() {
    let (mut g, h) = battle(Resident::Adept);
    let n = g.profile(HERO).attack_pool(Attack::Strike);
    let blood = |g: &Gate| g.campaign.vitae().unwrap();
    assert_eq!(g.profile(HERO).automatic_strength(), 0);
    g.act(&h, Action::Blood(Power::Potence));
    g.act(&h, Action::Blood(Power::Potence));
    assert_eq!(g.profile(HERO).automatic_strength(), 2);
    assert_eq!((blood(&g).pool, blood(&g).spent), (8, 1));
    for cost in 1..=2 {
        g.act(&h, Action::Blood(Power::Celerity));
        assert_eq!(g.profile(HERO).attack_pool(Attack::Strike), n - cost);
        assert_eq!(blood(&g).pool, 8 - cost);
        assert_eq!(blood(&g).spent, 1);
        assert_eq!(g.hero().condition.powers.pending, cost);
    }
    g.act(&h, Action::Blood(Power::Celerity));
    assert_eq!(blood(&g).pool, 6);
    let sent = serde_json::to_string(&g.hero().condition).unwrap();
    g.units[HERO].condition = serde_json::from_str(&sent).unwrap();
    assert!(g.hero().condition.powers.valid(g.hero().f, true));
    g.end_turn();
    assert_eq!(g.current(), 1);
    assert_eq!(g.phase, Phase::Enemy);
    g.timer = 0;
    g.end_turn();
    for left in [1, 0] {
        assert_eq!(g.current(), HERO);
        assert_eq!(g.round, 2);
        assert!(g.late_action());
        assert_eq!(g.hero().condition.powers.pending, left);
        assert!(!g.can_plan(Plan::Hail(2)));
        assert!(!g.usable(Action::Delay));
        assert!(!g.usable(Action::Blood(Power::Celerity)));
        assert!(g.action_free());
        assert_eq!(g.attack_profile(Attack::Strike, 1).mods.step, 0);
        assert_eq!(g.profile(HERO).automatic_strength(), 2);
        g.end_turn();
    }
    assert_eq!(g.round, 3);
    assert_eq!((blood(&g).pool, blood(&g).spent), (6, 0));
    assert_eq!(g.profile(HERO).automatic_strength(), 0);
    assert_eq!(g.profile(HERO).attack_pool(Attack::Strike), n);
}

#[test]
fn splits_resolve_first_then_each_spender_gets_one_turn_per_pass() {
    let (mut g, h) = battle(Resident::Adept);
    g.act(&h, Action::Blood(Power::Celerity));
    g.act(&h, Action::Blood(Power::Celerity));
    g.units[1].f.celerity = 1;
    g.units[1].condition.powers.buy_speed();
    g.rules.queue.push_back(Follow {
        attack: Attack::Punch,
        step: 1,
        target: 1,
        fixed: false,
        forecast: None,
        relic: None,
    });
    g.end_turn();
    assert_eq!(g.current(), 1);
    g.timer = 0;
    g.end_turn();
    assert!(g.rules.extra.is_some());
    assert!(!g.late_action());
    assert_eq!(g.hero().condition.powers.pending, 2);
    g.end_turn();
    for next in [0, 1, 0] {
        assert_eq!(g.current(), next);
        assert!(g.units[next].condition.powers.late);
        assert!(!g.tied(0, 1));
        assert_eq!(g.round, 2);
        assert!(g.rules.extra.is_none());
        g.timer = 0;
        g.end_turn();
    }
    assert_eq!(g.round, 3);
}

#[test]
fn dazed_or_fallen_actors_lose_their_extra_actions() {
    for fallen in [true, false] {
        let (mut g, h) = battle(Resident::Adept);
        g.act(&h, Action::Blood(Power::Celerity));
        g.end_turn();
        if fallen {
            g.units[0].f.wounds = g.units[0].f.health();
        } else {
            g.units[0].condition.dazed = g.round;
        }
        assert!(!g.grant_speed_action());
    }
}

#[test]
fn no_overdraft_or_buying_an_extra_action_in_the_late_pass() {
    let (mut g, h) = battle(Resident::Adept);
    g.campaign.journey.vitae.as_mut().unwrap().pool = 1;
    g.act(&h, Action::Blood(Power::Celerity));
    assert!(!g.usable(Action::Blood(Power::Celerity)));
    assert!(!g.usable(Action::Blood(Power::Potence)));
    g.end_turn();
    g.timer = 0;
    g.end_turn();
    assert!(g.late_action());
    g.campaign.journey.vitae.as_mut().unwrap().pool = 1;
    for p in [
        Power::Potence,
        Power::Celerity,
        Power::Strength,
        Power::Mend,
        Power::Senses,
        Power::Art(Art::Awe),
        Power::Hordes,
    ] {
        assert!(!g.usable(Action::Blood(p)));
        g.blood_power(&h, p);
        assert!(g.note.contains("Physical actions"), "{p:?}");
        assert_eq!(g.campaign.vitae().unwrap().pool, 1);
        assert!(g.action_free());
    }
    g.act(&h, Action::Blood(Power::Celerity));
    assert_eq!(g.campaign.vitae().unwrap().pool, 1);
    g.end_turn();
    assert_eq!(g.round, 3);
}

fn stalked() -> (Gate, Handle) {
    let (mut g, h) = battle(Resident::Stalker);
    g.phase = Phase::Explore;
    g.order.clear();
    g.round = 0;
    g.target = None;
    for u in &mut g.units {
        u.engaged = false;
    }
    (g, h)
}

#[test]
fn an_unseen_attacker_has_no_pin_or_target_and_returns_even_on_a_failed_ambush() {
    let mut cases = [false; 3];
    for seed in 1..=120 {
        let (mut g, h) = stalked();
        g.rng = seed;
        let mut hidden = std::collections::HashSet::new();
        g.conceal_scouted(&h, &mut hidden);
        assert!(hidden.contains(&g.units[1].key));
        assert!(!g.possible(Attack::Strike, 1));
        assert!(!g.can_hit(&h, HERO, 1, Attack::Strike));
        assert!(g.alert(&h, None));
        assert!(g.units[1].unseen());
        assert_eq!(g.target, None);
        g.act(&h, Action::Next);
        g.act(&h, Action::Target(1));
        assert_eq!(g.target, None);
        let tag = match g.rules.enemy_ambush {
            Some((_, true)) => 0,
            Some((_, false)) => 1,
            None => 2,
        };
        cases[tag] = true;
        if g.current() == HERO {
            g.end_turn();
        }
        assert_eq!(g.current(), 1);
        g.advance(&h, 1000);
        assert!(!g.units[1].unseen());
        assert_eq!(g.target, Some(1));
        assert!(g.party_sees(&h, &g.units[1]));
        if cases == [true; 3] {
            break;
        }
    }
    assert_eq!(cases, [true; 3]);
}

#[test]
fn only_equal_or_stronger_auspex_rolls_once_per_observer_through_open_sight() {
    use crate::gate::doors::{Access, Leaf};
    assert_eq!(veil::contest(1, 2), None);
    assert_eq!(veil::contest(2, 2), Some(8));
    assert_eq!(veil::contest(4, 2), Some(6));
    let mut seen = [false; 2];
    for seed in 1..=48 {
        let (mut g, h) = stalked();
        g.rng = seed;
        g.campaign.party.lead = Person::Serena;
        g.units[HERO].person = Some(Person::Serena);
        g.act(&h, Action::Blood(Power::Senses));
        assert_eq!(g.rng, seed);
        assert!(g.units[1].unseen());
        g.campaign.study = serde_json::from_str(r#"[{"slot":13,"from":1,"chapter":1}]"#).unwrap();
        let barrier = Leaf {
            key: 500,
            handle: 500,
            access: Access::Switch,
            pivot: false,
            lo: [9., -40., -60.],
            hi: [11., 40., 110.],
            moving: 0,
        };
        g.map.doors.push(barrier);
        g.search_shadows(&h);
        assert_eq!(g.rng, seed);
        g.map.doors.clear();
        g.search_shadows(&h);
        let after = g.rng;
        assert_ne!(after, seed);
        seen[usize::from(g.units[1].unseen())] = true;
        let s = serde_json::to_string(&g.units[1].condition).unwrap();
        g.units[1].condition = serde_json::from_str(&s).unwrap();
        g.act(&h, Action::Blood(Power::Senses));
        g.act(&h, Action::Blood(Power::Senses));
        assert_eq!(g.rng, after);
        if seen == [true, true] {
            break;
        }
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn a_foe_that_shows_itself_names_the_hero_whose_auspex_fell_short() {
    let (mut g, h) = stalked();
    g.campaign.journey.story.north.shem = chronicle::Shem::Garinol;
    g.campaign.recruit_serena();
    g.turns.push(Default::default());
    let mut mate = Unit::new(3, 3, Kind::Christof, [12., 0., 0.], 0);
    mate.f = Gate::equipped_fighter(&g.campaign, 0);
    mate.person = Some(Person::Serena);
    g.units.insert(1, mate);
    g.hud.views.visible = vec![true; 3];
    g.take_control(1);
    g.act(&h, Action::Blood(Power::Senses));
    g.take_control(1);
    g.search_shadows(&h);
    assert_eq!(
        g.units[2].condition.powers.checks[Person::Serena as usize],
        1
    );
    assert!(g.units[2].unseen());
    g.show_attacker(2);
    assert!(!g.units[2].unseen());
    let line = &g.history[0];
    assert!(line.ends_with("Serena’s Auspex was below rank 2"), "{line}");
    assert_eq!(g.hero().name(), "Christof");
}

#[test]
fn player_silence_retains_vision_but_unseen_presence_allows_an_opening_attack() {
    let (mut g, h) = stalked();
    g.units[1].kind = Kind::Resident(Resident::Whisper);
    g.units[1].at = [56., 0., 0.];
    g.units[1].condition.facing = [-1., 0.];
    g.campaign.party.lead = Person::Samuel;
    g.units[0].person = Some(Person::Samuel);
    g.act(&h, Action::Blood(Power::Silence));
    assert!(g.silence() && !g.in_shadow());
    assert!(!g.usable(Action::Blood(Power::Unseen)));
    g.campaign.study = serde_json::from_str(r#"[{"slot":14,"from":1,"chapter":5}]"#).unwrap();
    g.act(&h, Action::Blood(Power::Unseen));
    assert!(g.in_shadow());
    assert!(!g.alert(&h, None));
    g.open_attack(&h, 1, Attack::Strike);
    assert!(!g.in_shadow());
    assert_eq!(
        g.history
            .iter()
            .filter(|s| s.starts_with("Ambush   "))
            .count(),
        1
    );
}

#[test]
fn read_the_soul_gives_a_finite_shared_opening_and_no_retries() {
    let (mut g, h) = battle(Resident::Whisper);
    g.campaign.party.lead = Person::Serena;
    g.units[HERO].person = Some(Person::Serena);
    assert!(!g.usable(Action::Blood(Power::Soul)));
    g.campaign.study = serde_json::from_str(r#"[{"slot":13,"from":1,"chapter":1}]"#).unwrap();
    let before = g
        .attack_profile(Attack::Strike, 1)
        .attack_pool(Attack::Strike);
    cast(&mut g, &h, Power::Soul);
    let bonus = g.units[1].condition.powers.opening;
    assert!(g.units[1].condition.powers.read);
    assert_eq!(
        g.attack_profile(Attack::Strike, 1)
            .attack_pool(Attack::Strike),
        before + bonus
    );
    assert!(!g.usable(Action::Blood(Power::Soul)));
    assert!(g.action_free());
}

fn caster(role: Resident, dot: u8) -> (Gate, Handle) {
    let (mut g, h) = battle(role);
    g.campaign.journey.vitae.as_mut().unwrap().presence = dot;
    g.blood_bar();
    (g, h)
}

#[test]
fn awe_is_available_immediately_and_only_protects_the_caster() {
    let (mut g, h) = caster(Resident::Adept, 1);
    let price = |g: &Gate| g.campaign.vitae().unwrap().pool;
    assert!(g.blood_reason(Power::Art(Art::Gaze)).is_some());
    let base = g.profile(1).attack_pool(Attack::Strike);
    g.rules.willpower = true;
    for _ in 0..2 {
        g.act(&h, Action::Blood(Power::Art(Art::Awe)));
    }
    assert_eq!(price(&g), 8, "{}", g.note);
    assert!(!g.hero().acted);
    assert!(!g.rules.willpower);
    assert_eq!(
        g.profile(1).attack_pool(Attack::Strike),
        base.saturating_sub(2)
    );
    assert_eq!(g.units[1].condition.powers.magic.penalty(Person::Serena), 0);
    let card = |g: &Gate, more| {
        let mut tip = crate::gate::canvas::Tooltip {
            source: [0; 4],
            title: g.units[1].name().to_owned(),
            lines: vec![],
            badge: None,
            accent: 0,
            more: None,
            peek: None,
        };
        g.finish_tip(Action::Target(1), &mut tip, more);
        tip
    };
    let normal = card(&g, false);
    assert_eq!(normal.badge, Some(Art::Awe.icon()));
    assert!(normal.lines[0].contains("Awe"));
    let awe = "-2 attack dice vs Christof. Lasts this round and the next.";
    assert!(card(&g, true).lines.iter().any(|l| l.contains(awe)));
    g.hud.views.visible[1] = false;
    assert!(g.foe_effects(1).is_empty());
    assert_eq!(card(&g, true).badge, None);
    g.hud.views.visible[1] = true;
    g.break_truce(0, 1);
    assert!(g.foe_effects(1).is_empty());
    assert_eq!(g.profile(1).attack_pool(Attack::Strike), base);
}
#[test]
fn no_spending_through_a_wall_on_mindless_targets_or_in_a_paid_extra_action() {
    let (mut g, h) = caster(Resident::Corpse, 5);
    for a in [Art::Awe, Art::Gaze, Art::Charm, Art::Summon, Art::Majesty] {
        let wp = g.campaign.willpower;
        cast(&mut g, &h, Power::Art(a));
        assert_eq!(g.campaign.vitae().unwrap().pool, 9);
        assert_eq!(g.campaign.willpower, wp);
        assert!(!g.hero().acted);
    }
    let (mut g, h) = caster(Resident::Warden, 5);
    g.hud.views.visible[1] = false;
    cast(&mut g, &h, Power::Art(Art::Charm));
    assert_eq!(g.campaign.vitae().unwrap().pool, 9);
    g.hud.views.visible[1] = true;
    g.units[0].condition.powers.late = true;
    for &a in Art::ALL
        .iter()
        .filter(|a| a.discipline().0 == training::PRESENCE)
    {
        assert!(g.blood_reason(Power::Art(a)).is_some());
    }
}
#[test]
fn presence_never_chains_lost_actions_or_removes_a_boss_turn() {
    for (role, boss) in [(Resident::WatchBlade, false), (Resident::Vaclav, true)] {
        let (mut g, h) = caster(role, 5);
        g.rules.willpower = true;
        cast(&mut g, &h, Power::Art(Art::Charm));
        assert!(g.hero().acted);
        assert_eq!(g.campaign.vitae().unwrap().pool, 8);
        let m = g.units[1].condition.powers.magic.clone();
        let data = serde_json::to_string(&m).unwrap();
        assert_eq!(m, serde_json::from_str(&data).unwrap());
        assert!(m.valid());
        assert!(m.influence.is_some());
        g.turn = 1;
        assert_eq!(g.influenced(&h, 1), !boss);
        if !boss {
            assert!(g.units[1].acted);
            g.break_truce(0, 1);
            assert!(g.units[1].condition.powers.magic.defiant);
            assert!(!g.influenced(&h, 1));
        } else {
            assert!(g.profile(1).mods.attack_penalty > 0);
        }
    }
}

#[test]
fn majesty_costs_one_willpower_and_marks_the_round() {
    let (mut g, h) = caster(Resident::WatchPole, 5);
    g.campaign.willpower = 4;
    for _ in 0..2 {
        g.act(&h, Action::Blood(Power::Art(Art::Majesty)));
    }
    assert_eq!(g.campaign.willpower, 3);
    assert_eq!(g.campaign.vitae().unwrap().pool, 9);
    assert!(g.rules.spent && g.hero().condition.powers.magic.majesty > 0);
    assert!(!g.hero().acted);
}

fn gangrel(role: Resident) -> (Gate, Handle) {
    let (mut g, h) = battle(role);
    g.campaign.party.lead = Person::Erik;
    g.units[0].person = Some(Person::Erik);
    g.campaign.study=serde_json::from_str(r#"[{"slot":16,"from":2,"chapter":1},{"slot":16,"from":3,"chapter":2},{"slot":16,"from":4,"chapter":3},{"slot":17,"from":3,"chapter":1},{"slot":17,"from":4,"chapter":2}]"#).unwrap();
    g.blood_bar();
    (g, h)
}

#[test]
fn animals_wait_once_but_ambient_vermin_work_without_a_wolf() {
    for role in [Resident::Wolf, Resident::WatchBlade] {
        let (mut g, h) = gangrel(role);
        g.rules.willpower = true;
        let before = g.defending(0, 1, Defense::Dodge(0)).mods.difficulty;
        cast(&mut g, &h, Power::Art(Art::Whisper));
        assert!(!g.hero().acted);
        assert!(g.hero().wild().whispered, "{}", g.note);
        assert!(g.blood_reason(Power::Art(Art::Whisper)).is_some());
        if role == Resident::Wolf {
            g.turn = 1;
            assert!(g.influenced(&h, 1));
            assert!(!g.influenced(&h, 1));
        } else {
            assert_eq!(
                g.defending(0, 1, Defense::Dodge(0)).mods.difficulty,
                before + 2
            );
            g.units[1].condition.powers.next_round();
            assert_eq!(g.defending(0, 1, Defense::Dodge(0)).mods.difficulty, before);
        }
        assert_eq!(g.campaign.vitae().unwrap().pool, 9);
    }
}

#[test]
fn pack_moves_night_sight_earth_and_mist_leave_no_permanent_weapon_change() {
    let (mut g, h) = gangrel(Resident::WatchPole);
    // The fight is staged outside a dungeon, where sight reaches twice as far.
    g.act(&h, Action::Blood(Power::Art(Art::Eyes)));
    assert_eq!(g.sight_radius(), 42. * METRE);
    g.act(&h, Action::Blood(Power::Art(Art::Eyes)));
    assert_eq!(g.sight_radius(), 28. * METRE);
    let before = g.campaign.bag.clone();
    g.act(&h, Action::Blood(Power::Art(Art::WolfForm)));
    assert_eq!(g.hero().attack_weapon(), Weapon::Feral);
    assert_eq!(g.primary(), Attack::Strike);
    assert!(!g.can_plan(Plan::Swap));
    assert!(!g.can_plan(Plan::Sheathe));
    assert_eq!(g.series_profile(true).weapon, Weapon::Feral);
    assert_eq!(g.campaign.bag, before);
    assert_eq!(g.profile(0).weapon, Weapon::Feral, "{}", g.note);
    assert_eq!(g.profile(0).damage, g.profile(0).strength + 1);
    assert_eq!(g.hero().rush(), 2.);
    assert!(g.hero().acted);
    assert_eq!(g.campaign.vitae().unwrap().pool, 8);
    g.act(&h, Action::Blood(Power::Art(Art::WolfForm)));
    assert!(!g.hero().wild().wolf);
    assert_eq!(g.campaign.vitae().unwrap().pool, 8);
    assert_ne!(g.profile(0).weapon, Weapon::Feral);
    assert_eq!(g.campaign.bag, before);
    let (mut g, h) = gangrel(Resident::WatchPole);
    g.turn = 1;
    g.phase = Phase::React;
    g.act(&h, Action::Blood(Power::Art(Art::Meld)));
    assert!(g.hero().acted && g.units[1].acted, "{}", g.note);
    assert!(g.hero().wild().ignores(Attack::Strike, g.profile(1)));
    assert_eq!(g.phase, Phase::Resolve);
    let (mut g, h) = gangrel(Resident::WatchPole);
    g.act(&h, Action::Blood(Power::Art(Art::Mist)));
    assert!(g.hero().wild().ignores(Attack::Strike, g.profile(1)));
    assert!(g.hero().wild().ignores(Attack::Clinch, g.profile(1)));
    let mut claws = g.profile(1);
    claws.weapon = Weapon::Feral;
    assert!(!g.hero().wild().ignores(Attack::Strike, claws));
    assert!(!g.hero().wild().ignores(Attack::Jet, g.profile(1)));
    assert!(g.movable() && g.hero().acted && !g.action_free());
}

#[test]
fn higher_animalism_spends_an_action_and_frenzy_has_a_cost() {
    for a in [Art::Call, Art::Song, Art::Subsume, Art::Unleash] {
        let (mut g, h) = gangrel(Resident::WatchPole);
        let wp = g.campaign.willpower;
        if a == Art::Unleash {
            assert!(g.blood_reason(Power::Art(a)).is_some());
            g.units[0].f.wounds = 1;
        }
        g.rules.willpower = true;
        cast(&mut g, &h, Power::Art(a));
        assert!(g.hero().acted, "{a:?} {}", g.note);
        assert_eq!(g.campaign.willpower, wp);
        match a {
            Art::Call => assert_eq!(g.units[1].wild().swarm, 2),
            Art::Song => assert!(g.units[1].wild().calm + g.units[1].wild().pacified > 0),
            Art::Subsume => assert_eq!(g.units[1].condition.powers.opening, 2),
            Art::Unleash => {
                assert_eq!(g.profile(1).mods.attack_bonus, 2);
                assert_eq!(g.enemy_guard(1, Attack::Strike), Defense::None);
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn tomes_teach_the_reader_and_aimed_fire_is_resolved_only_after_a_tie() {
    assert_eq!(
        (1..=5).map(Gate::flame_scale).collect::<Vec<_>>(),
        [(1, 3), (1, 4), (2, 5), (2, 7), (3, 9)]
    );
    let mut seen = [false; 2];
    for seed in 1..=64 {
        let (mut g, h) = battle(Resident::Stalker);
        g.units[1].condition.powers.pierced = true;
        g.rng = seed;
        assert!(!Art::Flame.learned(&g.campaign));
        g.campaign.journey.story.hex.tome = true;
        g.blood_bar();
        assert!(Art::Flame.learned(&g.campaign));
        assert!(!Art::Decay.learned(&g.campaign));
        g.rules.willpower = true;
        g.units[1].score = 12;
        cast(&mut g, &h, Power::Art(Art::Flame));
        assert!(g.hero().acted, "{}", g.note);
        assert_eq!(g.campaign.vitae().unwrap().pool, 8);
        let hit = g.pending_wounds();
        seen[usize::from(hit)] = true;
        assert_eq!(g.units[1].f.wounds, 0);
        if hit {
            let s = serde_json::to_string(&g.units[1].condition).unwrap();
            g.units[1].condition = serde_json::from_str(&s).unwrap();
            assert!(g.units[1].condition.powers.valid(g.units[1].f, false));
            assert_eq!(g.units[1].rites().burn, 1);
            g.sound.voices = Default::default();
            g.resolve_burns(&h, &mut vec![], &mut vec![]);
            assert_eq!(g.sound.voices.waits(), Some(acoustics::Line::Burnt));
            g.resolve_burns(&h, &mut vec![], &mut vec![]);
            assert_eq!(g.units[1].f.wounds, 1);
            assert_eq!(g.units[1].f.aggravated, 1);
        }
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn hands_of_destruction_cannot_decay_a_living_foe_without_equipment() {
    let (mut g, h) = battle(Resident::Wolf);
    g.campaign.journey.story.castle.tome = true;
    let a = Power::Art(Art::Decay);
    assert!(g.blood_reason(a).is_some());
    g.units[1].f.armor = 3;
    g.rules.willpower = true;
    cast(&mut g, &h, a);
    assert_eq!(g.profile(1).armor, 1, "{}", g.note);
    assert_eq!(g.profile(1).wounds, 0);
    assert_eq!(g.campaign.vitae().unwrap().pool, 8);
    assert!(!g.hero().acted);
    assert!(g.blood_reason(a).is_some());
}

#[test]
fn hordes_charges_only_for_a_success_and_cannot_reroll_the_same_action() {
    let cast = Action::Blood(Power::Hordes);
    let mut seen = [false; 2];
    for seed in 1..=64 {
        let (mut g, h) = battle(Resident::Adept);
        g.campaign.party.lead = Person::Serena;
        g.units[HERO].person = Some(Person::Serena);
        g.campaign.journey.room = prague::Room::Place(23);
        g.rng = seed;
        g.remaining = METRE;
        g.act(&h, cast);
        assert!(g.action_free() && g.remaining == METRE && g.rng == seed);
        assert_eq!(g.campaign.vitae().unwrap().pool, 9);
        g.campaign.journey.record_corpse(101, [48., 0., 0.]);
        g.campaign.journey.record_corpse(102, [62., 0., 0.]);
        assert!(
            g.blood_tip(Power::Hordes)
                .iter()
                .any(|line| line.contains("Occult 3") && line.contains("Difficulty 8"))
        );
        assert!(g.blood_reason(Power::Hordes).is_none());
        g.act(&h, cast);
        let raised = g.campaign.journey.remains(101).unwrap().raised;
        seen[usize::from(raised)] = true;
        assert_eq!(raised, g.campaign.journey.remains(102).unwrap().raised);
        assert_eq!(g.campaign.vitae().unwrap().pool, 9 - u8::from(raised));
        assert!(g.hero().acted && !g.action_free() && g.remaining == 0.);
        let after = (g.rng, g.campaign.vitae());
        g.act(&h, cast);
        assert_eq!(after, (g.rng, g.campaign.vitae()));
        if seen == [true, true] {
            break;
        }
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn raising_the_dead_between_fights_rolls_the_gear_its_card_names() {
    use vtm_game::rpg::dark_ages::Edge;
    let mut seen = [false; 2];
    for rounds in 0..5 {
        let (mut g, h) = battle(Resident::Adept);
        g.campaign.party.lead = Person::Serena;
        g.units[HERO].person = Some(Person::Serena);
        g.campaign.journey.room = prague::Room::Place(23);
        g.campaign.journey.record_corpse(101, [48., 0., 0.]);
        g.phase = Phase::Explore;
        g.round = 0;
        g.campaign.rounds = rounds;
        g.units[HERO].f = Gate::equipped_fighter(&g.campaign, 0);
        g.units[HERO].f.mods.kit.add(Edge::Bone, 2);
        let card = g.blood_tip(Power::Hordes).join("\n");
        g.act(&h, Action::Blood(Power::Hordes));
        let log = serde_json::to_string(&g.feed).unwrap();
        assert!(log.contains("Occult 3"), "{log}");
        assert_eq!(
            log.contains("gear"),
            card.contains("gear"),
            "After round {rounds}: {card}"
        );
        seen[usize::from(card.contains("gear"))] = true;
    }
    assert_eq!(seen, [true; 2]);
}

#[test]
fn the_bone_path_checks_for_actual_remains_and_exorcism_respects_immortals() {
    for a in [Art::Seal, Art::Familiar] {
        let (mut g, h) = battle(Resident::Adept);
        g.campaign.party.lead = Person::Serena;
        g.units[0].person = Some(Person::Serena);
        g.campaign.journey.room = prague::Room::Place(23);
        assert!(g.blood_reason(Power::Art(a)).is_some());
        assert!(g.blood_reason(Power::Art(Art::Possess)).is_some());
        g.campaign.journey.record_corpse(101, [48., 0., 0.]);
        g.rules.willpower = true;
        cast(&mut g, &h, Power::Art(a));
        assert_eq!(g.campaign.vitae().unwrap().pool, 8, "{}", g.note);
        if a == Art::Seal {
            assert!(g.hero().rites().ward > 0);
            let f = g.offense(1, Attack::Strike, 0);
            assert_eq!(f.mods.attack_penalty, g.hero().rites().ward);
        } else {
            assert!(g.hero().rites().familiar);
            assert!(g.hero().acted);
        }
    }
    let (mut g, _) = battle(Resident::Mercurio);
    g.campaign.party.lead = Person::Serena;
    g.campaign.study = serde_json::from_str(r#"[{"slot":18,"from":3,"chapter":1}]"#).unwrap();
    assert!(Art::Exorcise.learned(&g.campaign));
    assert!(g.blood_reason(Power::Art(Art::Exorcise)).is_some());
}

fn seer(role: Resident) -> (Gate, Handle) {
    let (mut g, h) = battle(role);
    g.campaign.party.lead = Person::Lily;
    g.campaign.journey.story.warehouse.exposed = true;
    g.units[0].person = Some(Person::Lily);
    g.campaign.study=serde_json::from_str(r#"[{"slot":13,"from":1,"chapter":1},{"slot":13,"from":2,"chapter":2},{"slot":13,"from":3,"chapter":3},{"slot":13,"from":4,"chapter":4},{"slot":14,"from":1,"chapter":1},{"slot":14,"from":2,"chapter":2},{"slot":14,"from":3,"chapter":3},{"slot":14,"from":4,"chapter":4}]"#).unwrap();
    g.blood_bar();
    (g, h)
}

#[test]
fn a_read_attack_keeps_its_dice_until_the_foe_attacks() {
    let dodge = |g: &Gate| {
        let f = g.defending(1, HERO, Defense::Dodge(0));
        f.defense_pool(Defense::Dodge(0))
    };
    let (mut hits, mut misses) = (0, 0);
    for seed in 1..=60 {
        let (mut g, h) = seer(Resident::WatchBlade);
        g.rng = seed;
        let base = dodge(&g);
        cast(&mut g, &h, Power::Art(Art::Touch));
        let dice = g.units[1].thought().memory;
        if dice == 0 {
            continue;
        }
        for _ in 0..4 {
            g.units[1].condition.powers.next_round();
            assert_eq!(dodge(&g), base + dice, "its next attack is still to come");
            assert!(g.units[1].thought().valid());
        }
        g.units[HERO].condition.powers.next_round();
        let refused = g.blood_reason(Power::Art(Art::Touch));
        assert_eq!(refused, Some("Already read their last attack."));
        // The attack itself uses them up, whether it lands or not.
        g.pending = Some(Impact {
            who: 1,
            to: HERO,
            kind: Attack::Strike,
            defense: Defense::Dodge(0),
        });
        (g.phase, g.timer) = (Phase::Resolve, 0);
        g.advance(&h, 1);
        let hit = g.hero().f.wounds > 0 || g.hero().f.bashing > 0;
        *if hit { &mut hits } else { &mut misses } += 1;
        assert_eq!(g.units[1].thought().memory, 0);
    }
    assert!(hits > 0 && misses > 0, "{hits} {misses}");
    // It is just as much their next attack when it goes for somebody else.
    let (mut g, h) = seer(Resident::WatchBlade);
    g.campaign.recruit_wilhem();
    let mut ally = Unit::new(3, 3, Kind::Christof, [11., 0., 0.], 0);
    ally.person = Some(Person::Wilhem);
    ally.engaged = true;
    g.units.insert(1, ally);
    g.turns = vec![Default::default()];
    g.units[2].thought_mut().memory = 2;
    g.pending = Some(Impact {
        who: 2,
        to: 1,
        kind: Attack::Strike,
        defense: Defense::None,
    });
    (g.phase, g.timer) = (Phase::Resolve, 0);
    g.advance(&h, 1);
    assert_eq!(g.units[2].thought().memory, 0);
}

#[test]
fn a_faded_hero_stays_faded_until_the_caster_acts_again() {
    let faded = |g: &Gate, to: usize| {
        let foe = g.units.len() - 1;
        g.offense(foe, Attack::Strike, to).mods.attack_penalty
    };
    let mut seen = 0;
    for seed in 1..=200 {
        let (mut g, h) = seer(Resident::WatchBlade);
        g.campaign.recruit_wilhem();
        let mut ally = Unit::new(3, 3, Kind::Christof, [11., 0., 0.], 0);
        ally.person = Some(Person::Wilhem);
        ally.engaged = true;
        g.units.insert(1, ally);
        g.target = Some(2);
        g.hud.views.visible.push(true);
        g.turns = vec![Default::default()];
        g.order = vec![0, 1, 2];
        g.rng = seed;
        g.act(&h, Action::Blood(Power::Art(Art::Cloak)));
        if g.units[1].thought().fade == 0 {
            continue;
        }
        seen += 1;
        // The foe has the first turn of the next round and Lily the last.
        g.round_start();
        for u in &mut g.units {
            u.acted = false;
        }
        assert_eq!([faded(&g, 0), faded(&g, 1)], [2, 2], "{seed}");
        assert!(g.units.iter().all(|u| u.thought().valid()));
        let at = |g: &Gate, p| g.units.iter().position(|u| u.person == Some(p)).unwrap();
        let (lily, wilhem) = (at(&g, Person::Lily), at(&g, Person::Wilhem));
        (g.order, g.turn, g.phase) = (vec![2, wilhem, lily], 0, Phase::Enemy);
        g.end_turn();
        assert_eq!(g.hero().person, Some(Person::Wilhem));
        assert_eq!([faded(&g, 0), faded(&g, 1)], [2, 2], "not his spell");
        g.end_turn();
        assert_eq!(g.hero().person, Some(Person::Lily));
        assert_eq!([faded(&g, 0), faded(&g, 1)], [0, 0], "her next action");
    }
    assert!(seen > 5, "{seen}");
}

#[test]
fn nobody_stays_faded_after_the_caster_fell() {
    let (mut g, _) = seer(Resident::WatchBlade);
    let m = g.units[HERO].thought_mut();
    (m.fade, m.faded_by) = (1, Some(Person::Wilhem));
    g.round_start();
    assert_eq!(g.hero().thought().fade, 0);
    // A fight saved by an older build names nobody.
    let old = serde_json::from_str(r#"{"fade":1,"memory":1}"#).unwrap();
    *g.units[HERO].thought_mut() = old;
    assert!(g.hero().thought().valid() && g.hero().thought().faded_by.is_none());
    g.round_start();
    assert_eq!(g.hero().thought().fade, 0);
}

#[test]
fn three_reads_require_a_real_foe_and_cannot_repeat_the_same_opening() {
    for a in [Art::Touch, Art::Invade, Art::Mask, Art::Flight] {
        let (mut g, h) = seer(Resident::WatchBlade);
        let wp = g.campaign.willpower;
        let defense = |g: &Gate| {
            g.defending(1, 0, Defense::Dodge(0))
                .defense_pool(Defense::Dodge(0))
        };
        let base = defense(&g);
        g.rules.willpower = true;
        cast(&mut g, &h, Power::Art(a));
        assert!(g.blood_reason(Power::Art(a)).is_some());
        assert_eq!(g.campaign.willpower, wp - u8::from(a == Art::Flight));
        let m = g.hero().thought();
        match a {
            Art::Touch | Art::Flight => assert!(defense(&g) > base, "{a:?} {}", g.note),
            Art::Mask => {
                assert!(g.offense(1, Attack::Strike, 0).mods.attack_penalty > 0 && m.mask > 0)
            }
            Art::Invade => assert!(
                g.units[1].thought().exposed && g.enemy_guard(1, Attack::Strike) == Defense::None
            ),
            _ => unreachable!(),
        }
        for u in &mut g.units {
            u.condition.powers.next_round();
            u.condition.powers.next_round();
        }
        if a == Art::Touch {
            // These dice wait for the foe's attack, not for the clock.
            assert!(defense(&g) > base);
            continue;
        }
        assert_eq!(defense(&g), base);
    }
}
#[test]
fn cards_of_the_senses_name_the_dice_that_wounds_take() {
    let mut seen = std::collections::BTreeSet::new();
    let mut read = |g: &Gate| {
        for card in serde_json::to_value(&g.feed).unwrap().as_array().unwrap() {
            for c in card["checks"].as_array().unwrap() {
                let dice = c["roll"]["dice"].as_array().unwrap().len();
                let own = dice as u64 - c["roll"]["extra_dice"].as_u64().unwrap();
                let source = c["source"].as_str().unwrap();
                assert_eq!(crate::gate::dice::total(source), own as i32, "{card}");
                seen.insert(format!("{} {}", card["friendly"], card["action"]));
            }
        }
    };
    let hurt = |g: &mut Gate| {
        for u in &mut g.units {
            u.f.wounds = 3;
            assert!(u.f.penalty() > 0);
        }
        g.feed.clear();
    };
    for seed in 1..=60 {
        let (mut g, h) = stalked();
        g.rng = seed;
        g.campaign.party.lead = Person::Serena;
        g.units[HERO].person = Some(Person::Serena);
        g.campaign.study = serde_json::from_str(r#"[{"slot":13,"from":1,"chapter":1}]"#).unwrap();
        hurt(&mut g);
        g.act(&h, Action::Blood(Power::Senses));
        g.search_shadows(&h);
        read(&g);

        let (mut g, _) = battle(Resident::Curator);
        g.rng = seed;
        g.campaign.party.lead = Person::Samuel;
        g.units[HERO].person = Some(Person::Samuel);
        g.campaign.study = serde_json::from_str(r#"[{"slot":14,"from":1,"chapter":5}]"#).unwrap();
        hurt(&mut g);
        g.senses_scout(1);
        read(&g);

        let (mut g, _) = battle(Resident::StowawayElder);
        g.rng = seed;
        hurt(&mut g);
        g.try_vanish(1);
        read(&g);

        let (mut g, h) = seer(Resident::WatchBlade);
        g.rng = seed;
        hurt(&mut g);
        g.act(&h, Action::Blood(Power::Art(Art::Vanish)));
        read(&g);
    }
    // The last one is the hero, watched by a foe.
    let wanted = [
        (true, "See the Unseen"),
        (false, "Auspex"),
        (true, "Track"),
        (false, "Vanish"),
        (true, "Vanish"),
    ];
    for (friendly, card) in wanted {
        let key = format!("{friendly} \"{card}\"");
        assert!(seen.contains(&key), "{key} {seen:?}");
    }
}
#[test]
fn a_person_leaving_the_cloak_reveals_only_them_but_the_caster_reveals_everyone() {
    let mut seen = [false; 3];
    for seed in 1..=600 {
        let (mut g, h) = seer(Resident::WatchBlade);
        g.campaign.recruit_wilhem();
        assert_eq!(g.team(), 2);
        let mut ally = Unit::new(3, 3, Kind::Christof, [11., 0., 0.], 0);
        ally.person = Some(Person::Wilhem);
        ally.engaged = true;
        g.units.insert(1, ally);
        g.target = Some(2);
        g.hud.views.visible.push(true);
        g.order = vec![0, 1, 2];
        g.rng = seed;
        g.act(&h, Action::Blood(Power::Art(Art::Cloak)));
        assert!(g.hero().acted && g.hero().thought().vanished, "{}", g.note);
        let m = g.hero().thought();
        if m.shelter() {
            seen[2] = true;
            assert!(g.units[1].thought().shelter());
            g.break_mask(1);
            assert!(g.hero().thought().shelter() && !g.units[1].thought().shelter());
            g.units[1].thought_mut().hidden = Some(Person::Lily);
            g.break_mask(0);
            assert!(!g.hero().thought().shelter() && !g.units[1].thought().shelter());
        } else if m.fade > 0 {
            assert!(g.units[1].thought().fade > 0);
            seen[1] = true;
        } else {
            seen[0] = true;
        }
        if seen.iter().all(|&b| b) {
            break;
        }
    }
    assert_eq!(seen, [true; 3]);
}

#[test]
fn lower_fire_ranks_trade_intensity_for_an_easier_cast_without_spending_an_action() {
    let (mut g, h) = battle(Resident::WatchBlade);
    g.campaign.journey.story.hex.tome = true;
    g.campaign.study = serde_json::from_str(r#"[{"slot":19,"from":1,"chapter":2},{"slot":19,"from":2,"chapter":3},{"slot":19,"from":3,"chapter":4},{"slot":19,"from":4,"chapter":5}]"#).unwrap();
    let fire = Power::Art(Art::Flame);
    g.settings.locked = true;
    g.hud
        .zones
        .push(([100., 200., 40., 40.], Action::Blood(fire)));
    let before = (g.campaign.vitae(), g.rng);
    assert_eq!(g.power_dots(fire), 5);
    for dot in [4, 3, 2, 1, 5, 4] {
        assert!(g.bar_input(
            &h,
            (110, 215),
            MouseEventKind::Button(MouseButton::Right, true)
        ));
        assert_eq!(g.power_dots(fire), dot);
        assert!(
            g.blood_tip(fire)
                .iter()
                .any(|s| s.ends_with(&format!("Difficulty {}", 3 + dot)))
        );
        assert_eq!((g.campaign.vitae(), g.rng), before);
        assert!(!g.hero().acted);
    }
    g.rules.willpower = true;
    cast(&mut g, &h, fire);
    assert!(g.hero().acted);
    assert_eq!(g.campaign.vitae().unwrap().pool, 8);
    let log = serde_json::to_string(&g.feed).unwrap();
    assert!(
        log.contains("Rank 4") && log.contains("\"difficulty\":7"),
        "{log}"
    );
    g.campaign.study.clear();
    assert_eq!(g.casting_level(Art::Flame), 1);
}

#[test]
fn spells_survive_the_real_tome_pickups_and_work_on_their_owners_turn() {
    let Some(paths) = std::env::var_os("VTM_TOME_CHECKPOINTS") else {
        return;
    };
    let paths: Vec<std::path::PathBuf> =
        serde_json::from_slice(&std::fs::read(paths).unwrap()).unwrap();
    assert_eq!(paths.len(), 2);
    for (file, art) in paths.iter().zip([Art::Flame, Art::Decay]) {
        let c = Campaign::read(file).unwrap();
        let c = Campaign::decode(&serde_json::to_vec(&c).unwrap()).unwrap();
        let n = c.party.index(Person::Christof).unwrap();
        let mut reader = c.sheet(n);
        assert!(art.learned(&reader));
        for other in 0..c.party.size() {
            if n != other {
                assert!(!art.learned(&c.sheet(other)));
            }
        }
        let old = reader.vitae().unwrap().pool;
        let old_xp = reader.available_xp();
        // Exercise the acquired power on a practice target. This changes
        // neither the membership nor the encounter in the saved game.
        reader.party.others.clear();
        let mut landed = false;
        for seed in 1..=64 {
            let (mut g, h) = battle(Resident::RedKnight);
            g.campaign = reader.clone();
            g.units[0].f = Gate::equipped_fighter(&g.campaign, g.campaign.wounds);
            g.rng = seed;
            g.blood_bar();
            let act = Action::Blood(Power::Art(art));
            assert!(
                g.usable(act),
                "{art:?} {:?}",
                g.blood_reason(Power::Art(art))
            );
            cast(&mut g, &h, Power::Art(art));
            assert_eq!(old, g.campaign.vitae().unwrap().pool + 1);
            assert_eq!(old_xp, g.campaign.available_xp());
            assert_eq!(g.hero().acted, art == Art::Flame);
            if g.units[1].rites().burn > 0 || g.units[1].rites().decay {
                landed = true;
                break;
            }
        }
        assert!(landed, "No effect from {art:?}");
    }
}

#[test]
fn short_cards_identify_the_foe_and_never_name_a_hidden_target() {
    let (mut g, _) = battle(Resident::WatchBlade);
    g.campaign.journey.story.hex.tome = true;
    g.campaign.journey.story.castle.tome = true;
    g.units[1].at = [5. * METRE, 0., 0.];
    let card = |g: &Gate, p: Power, more: bool| {
        let mut tip = crate::gate::canvas::Tooltip {
            source: [0; 4],
            title: p.label().into(),
            lines: g.blood_tip(p),
            badge: None,
            accent: 0,
            more: None,
            peek: None,
        };
        g.finish_tip(Action::Blood(p), &mut tip, more);
        assert_eq!(tip.badge, Some(p.icon()));
        tip.lines
    };
    let p = Power::Art(Art::Flame);
    let enemy = g.units[1].name().to_owned();
    let lines = card(&g, p, false);
    assert_eq!(lines.len(), 2);
    assert!(
        lines[0].contains(&enemy) && lines[0].contains("5.0 m") && lines[0].contains("1 blood")
    );
    // The guard is a mortal. Only the Kindred burn worse than from a blade.
    assert!(lines[1].contains("1 lethal") && lines[1].contains("Difficulty 4"));
    g.units[1].f.vampire = true;
    let lines = card(&g, p, false);
    assert!(lines[1].contains("1 aggravated"), "{lines:?}");
    g.units[1].f.vampire = false;
    let decay = card(&g, Power::Art(Art::Decay), false);
    assert!(decay[1].contains("Within 2 m"), "{decay:?}");
    assert!(card(&g, p, true).iter().any(|l| l.contains("Willpower")));
    g.hud.views.visible[1] = false;
    for more in [false, true] {
        let blocked = card(&g, p, more);
        assert!(!blocked.iter().any(|l| l.contains(&enemy)));
        assert!(blocked.iter().any(|l| l.contains("visible foe")));
    }
}

#[test]
fn hordes_use_a_bought_willpower_success() {
    for seed in 1..=64 {
        let (mut g, h) = battle(Resident::Adept);
        g.campaign.party.lead = Person::Serena;
        g.units[HERO].person = Some(Person::Serena);
        g.campaign.journey.room = prague::Room::Place(23);
        g.campaign.journey.record_corpse(101, [48., 0., 0.]);
        g.rng = seed;
        g.rules.willpower = true;
        g.act(&h, Action::Blood(Power::Hordes));
        assert!(
            g.campaign.journey.remains(101).unwrap().raised,
            "seed {seed}"
        );
        assert!(!g.rules.willpower);
    }
}

#[test]
fn reading_the_soul_never_shrinks_an_existing_opening() {
    let mut seen = [false; 3];
    for seed in 1..=64 {
        for start in 0..=2 {
            let (mut g, h) = battle(Resident::Whisper);
            g.campaign.party.lead = Person::Serena;
            g.units[HERO].person = Some(Person::Serena);
            g.campaign.study =
                serde_json::from_str(r#"[{"slot":13,"from":1,"chapter":1}]"#).unwrap();
            g.rng = seed;
            g.units[1].condition.powers.opening = start;
            cast(&mut g, &h, Power::Soul);
            assert!(g.units[1].condition.powers.read);
            let feed = serde_json::to_value(&g.feed).unwrap();
            let entry = feed
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["action"] == "Read the Soul")
                .unwrap();
            let gained = match entry["checks"][0]["roll"]["successes"].as_u64().unwrap() {
                0 => 0,
                1 | 2 => 1,
                _ => 2,
            };
            seen[usize::from(gained)] = true;
            let opening = g.units[1].condition.powers.opening;
            assert_eq!(opening, gained.max(start), "seed {seed}");
            // The note names the dice the next attack really gets.
            assert_eq!(
                g.note.contains(&format!("+{opening} dice")),
                gained > 0,
                "{}",
                g.note
            );
        }
    }
    assert_eq!(seen, [true; 3]);
}

#[test]
fn a_withering_spell_never_lightens_a_limb_wound() {
    for art in [Art::Atrophy, Art::Dust] {
        let mut withered = 0;
        for seed in 1..=64 {
            for start in [0, 5] {
                let (mut g, h) = battle(Resident::WatchBlade);
                g.rng = seed;
                g.units[1].condition.arm = start;
                g.units[1].condition.crippled = start;
                g.cast_tome(&h, art, Some(1));
                let c = &g.units[1].condition;
                let (limb, other) = if art == Art::Atrophy {
                    (c.arm, c.crippled)
                } else {
                    (c.crippled, c.arm)
                };
                let won = g.units[1].rites().wither > 0;
                withered += usize::from(won);
                assert_eq!(other, start);
                if start == 0 && won {
                    assert!((1..=3).contains(&limb), "{} seed {seed}", art.label());
                } else {
                    assert_eq!(limb, start, "{} seed {seed}", art.label());
                }
            }
        }
        assert!(withered > 0, "{}", art.label());
    }
}

#[test]
fn the_log_names_the_gear_behind_every_willpower_spell() {
    use vtm_game::rpg::dark_ages::Edge;
    for (art, edge) in [
        (Art::Exorcise, Edge::Bone),
        (Art::Atrophy, Edge::Sorcery),
        (Art::Dust, Edge::Sorcery),
    ] {
        let mut resisted = 0;
        for seed in 1..=64 {
            let (mut g, h) = battle(Resident::WatchBlade);
            g.rng = seed;
            // Ten points of a line are +2 in every round.
            g.units[HERO].f.mods.kit.add(edge, 10);
            if edge == Edge::Bone {
                g.cast_bone(art, Some(1));
            } else {
                g.cast_tome(&h, art, Some(1));
            }
            let feed = serde_json::to_value(&g.feed).unwrap();
            let entry = feed
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["action"] == art.label())
                .unwrap();
            assert_eq!(entry["checks"][0]["source"], "Willpower 6 +2 gear");
            resisted += usize::from(entry["checks"][1].is_object());
        }
        assert!(resisted > 0, "{}", art.label());
    }
}

/// An animal can still be told to wait while something distracts it. Vermin
/// only add a distraction, so somebody already distracted gains nothing.
#[test]
fn whispers_are_not_wasted_on_somebody_already_distracted() {
    for role in [Resident::WatchBlade, Resident::Wolf] {
        let (mut g, _) = gangrel(role);
        let why = |g: &Gate| g.blood_reason(Power::Art(Art::Whisper));
        assert_eq!(why(&g), None);
        g.units[1].condition.distracted = g.round;
        let expected = (role != Resident::Wolf).then_some("Already distracted.");
        assert_eq!(why(&g), expected, "{role:?}");
        // One that only begins next round leaves this round open.
        g.units[1].condition.distracted = g.round + 1;
        assert_eq!(why(&g), None, "{role:?}");
    }
}

#[test]
fn a_power_on_a_foe_waits_for_the_click_and_one_on_oneself_does_not() {
    use ui::world::{Deed, Pointed};
    let (mut g, h) = battle(Resident::Wolf);
    g.campaign.journey.story.castle.tome = true;
    g.units[1].f.armor = 3;
    let decay = Power::Art(Art::Decay);
    g.act(&h, Action::Blood(decay));
    assert_eq!(g.hud.world.power, Some(decay));
    assert_eq!(g.profile(1).armor, 3, "{}", g.note);
    // The same button again puts it away.
    g.act(&h, Action::Blood(decay));
    assert_eq!(g.hud.world.power, None);
    g.act(&h, Action::Blood(decay));
    g.rules.willpower = true;
    let foe = Pointed::at(Action::Target(1));
    let aim = g.aim(&h, foe, Default::default());
    assert_eq!(aim.deed, Deed::Power(decay));
    assert_eq!(aim.cost, decay.price());
    g.press(&h, foe, Default::default());
    assert_eq!(g.profile(1).armor, 1, "{}", g.note);
    assert_eq!(g.hud.world.power, None);
    // Strength needs no target.
    let pool = g.campaign.vitae().unwrap().pool;
    g.act(&h, Action::Blood(Power::Strength));
    assert_eq!(g.campaign.vitae().unwrap().pool, pool - 1, "{}", g.note);
    assert_eq!(g.hud.world.power, None);
}
