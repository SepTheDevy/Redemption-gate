//! What the marks say about their owners, and for how long.
use super::*;

/// How long the effect of this name stays with a fighter.
fn lasts(g: &Gate, who: usize, title: &str) -> Option<Lasts> {
    let mut all = g.buffs(who).into_iter();
    all.find(|b| b.title == title).map(|b| b.lasts)
}
/// What the mark of this name says about a fighter, and for how long.
pub(in crate::gate) fn mark(g: &Gate, who: usize, title: &str) -> Option<(String, Lasts)> {
    let mut all = g.buffs(who).into_iter();
    all.find(|b| b.title == title)
        .map(|b| (g.badge_words(who, b), b.lasts))
}
/// The number on that mark.
pub(in crate::gate) fn number(g: &Gate, who: usize, title: &str) -> Option<u8> {
    let mut all = g.buffs(who).into_iter();
    all.find(|b| b.title == title).map(|b| b.rank)
}

#[test]
fn badges_stay_with_their_owner_and_expire_with_the_live_effect() {
    let mut c = Campaign::default();
    let mut v = vitae::Vitae::christof(true);
    v.instructed = true;
    v.strength = 2;
    c.journey.vitae = Some(v);
    c.journey.story.fealty = 2;
    c.recruit_wilhem();
    let mut g = Gate::new(1, c, None);
    for i in 0..2 {
        let mut u = Unit::new(15 + i as i32, 100 + i, Kind::Christof, [0.; 3], 0);
        let c = g.campaign.sheet(i);
        u.person = Some(c.party.lead);
        u.f = Gate::equipped_fighter(&c, i as u8);
        u.engaged = true;
        g.units.push(u);
    }
    g.order = vec![0, 1];
    g.phase = Phase::Player;
    g.rules.willpower = true;
    let active = |g: &Gate, i| {
        g.buffs(i)
            .into_iter()
            .filter(|b| b.state == State::Active)
            .map(|b| b.label())
            .collect::<Vec<_>>()
    };
    let names = active(&g, 0);
    assert!(names.iter().any(|n| n == "Blood strength  2"));
    assert!(names.iter().any(|n| n == "Willpower"));
    assert!(active(&g, 1).is_empty());
    g.take_control(1);
    assert!(active(&g, 0).is_empty());
    assert_eq!(names, active(&g, 1));
    assert!(g.buffs(0).iter().any(|b| b.state == State::Passive));
    g.turns[0].rules.willpower = false;
    g.campaign.party.others[0]
        .vitality
        .as_mut()
        .unwrap()
        .strength = 0;
    assert!(active(&g, 1).is_empty());
    assert!(g.buffs(2).is_empty());
}

/// The trigger "Hit while a Discipline is active" and the badges agree.
#[test]
fn a_discipline_runs_as_long_as_its_own_badge_shows() {
    type Sets = fn(&mut Gate, usize);
    let runs: [(&str, Sets); 9] = [
        ("Heightened", |g, i| match i {
            0 => g.campaign.journey.vitae.as_mut().unwrap().eyes = true,
            _ => {
                let v = &mut g.campaign.party.others[i - 1].vitality;
                v.as_mut().unwrap().eyes = true;
            }
        }),
        ("Majesty", |g, i| {
            g.units[i].condition.powers.magic.majesty = 2;
        }),
        ("Mask", |g, i| g.units[i].thought_mut().mask = 2),
        ("Astral", |g, i| {
            let t = g.units[i].thought_mut();
            (t.sight, t.astral) = (1, true);
        }),
        ("Wolf", |g, i| g.units[i].wild_mut().wolf = true),
        ("Acid", |g, i| g.units[i].rites_mut().acid = true),
        ("Seal", |g, i| g.units[i].rites_mut().ward = 2),
        ("Familiar", |g, i| g.units[i].rites_mut().familiar = true),
        ("Possess", |g, i| g.units[i].rites_mut().possessed = true),
    ];
    let others: [(&str, Sets); 5] = [
        ("Nothing", |_, _| ()),
        ("Willpower", |g, i| g.rules_mut(i).willpower = true),
        ("Hobbled", |g, i| g.units[i].condition.hobbled = true),
        ("Decay", |g, i| g.units[i].rites_mut().decay = true),
        ("Rage", |g, i| g.units[i].wild_mut().rage = 2),
    ];
    let runs = runs.into_iter().map(|x| (x, true));
    let others = others.into_iter().map(|x| (x, false));
    for ((name, set), own) in runs.chain(others) {
        for i in 0..2 {
            let foe = Kind::Resident(Resident::BoneSword);
            let (mut g, _) = relics::tests::fight(&[foe]);
            let active = |g: &Gate| {
                let b = g.buffs(i).into_iter();
                b.filter(|b| b.state == State::Active).count()
            };
            let before = active(&g);
            assert!(!g.discipline_runs(i), "{name} {i}");
            set(&mut g, i);
            assert_eq!(g.discipline_runs(i), own, "{name} {i}");
            assert!(!g.discipline_runs(1 - i), "{name} {i}");
            assert_eq!(active(&g) > before, name != "Nothing", "{name} {i}");
        }
    }
}

/// The rifle's optic adds two dice. The badge, the glance and the gun
/// tray all promise what the shot gets.
#[test]
fn aiming_promises_the_dice_that_the_shot_gets() {
    let guns = Gun::ALL.into_iter().map(|g| g.item());
    for item in guns.chain([Item::Bow]) {
        let (mut g, h) = choice::tests::company();
        g.turn = 0;
        g.target = Some(2);
        let b = &mut g.campaign.bag;
        b.add(item, 1);
        b.add(Item::Arrow, 10);
        assert!(b.worn(item) || b.equip(item));
        if let Some(gun) = item.gun() {
            b.add(gun.ammo(), 20);
            b.reload(gun);
        }
        b.ranged = true;
        g.refresh(&h);
        g.units[HERO].f.mods.firearms = 3;
        g.units[2].at = [6. * METRE, 0., 0.];
        let k = g.primary();
        let plain = g.attack_profile(k, 2).attack_pool(k);
        for turns in 1..=3 {
            g.aim = Some((2, turns));
            let gain = g.attack_profile(k, 2).attack_pool(k) - plain;
            assert!(gain >= turns, "{item:?}");
            let shown = |g: &Gate, i| {
                g.buffs(i)
                    .into_iter()
                    .find(|b| b.title == "Aim")
                    .map(|b| b.rank)
            };
            assert_eq!(shown(&g, HERO), Some(gain), "{item:?}");
            g.take_control(1);
            assert_eq!(shown(&g, 1), Some(gain), "{item:?} of a companion");
            g.take_control(1);
            if turns == 3 {
                g.aim = None;
                let mut t = Tooltip {
                    source: [0; 4],
                    title: String::new(),
                    lines: vec![],
                    badge: None,
                    accent: 0,
                    more: None,
                    peek: None,
                };
                g.finish_tip(Action::Plan(Plan::Aim), &mut t, true);
                let told = t.lines.join(" ");
                assert!(
                    told.contains(&format!("Up to +{gain}.")),
                    "{item:?}: {told}"
                );
                assert!(told.contains("moved more than 7 m"), "{told}");
                if let Some(gun) = item.gun() {
                    let tray = g.aim_tip(gun);
                    assert!(tray.contains(&format!("Up to {gain} dice")), "{tray}");
                }
            }
        }
    }
}

/// Christof and a visible rat leader in a fight. The gifts wait on one of them.
fn duel(who: usize, gifts: &[wonders::Gift]) -> Gate {
    let mut g = Gate::new(1, Campaign::default(), None);
    let mut u = Unit::new(15, 100, Kind::Christof, [0.; 3], 0);
    u.person = Some(g.campaign.party.lead);
    u.f = Gate::equipped_fighter(&g.campaign, 0);
    g.units.push(u);
    g.units
        .push(Unit::new(16, 101, Kind::Leader, [METRE, 0., 0.], 0));
    for u in &mut g.units {
        u.engaged = true;
    }
    g.hud.views.visible = vec![true; 2];
    g.round = 3;
    g.phase = Phase::Player;
    let primed = gifts.iter().fold(0u64, |n, &x| n | 1 << (x as u64));
    g.units[who].condition.imprint = serde_json::from_value(serde_json::json!({
        "spent": 0, "primed": primed, "last": 0
    }))
    .unwrap();
    g
}
fn told(g: &Gate, who: usize, title: &str) -> Option<String> {
    g.buffs(who)
        .into_iter()
        .find(|b| b.title == title)
        .map(|b| b.explain(&g.units[who]))
}

#[test]
fn a_waiting_gift_is_described_for_the_one_who_holds_it() {
    use wonders::Gift;
    // Toll is what Last Dance and Saint's Ash leave on their own wearer.
    // The numbers come from the rules that use the gifts up.
    let mut g = duel(0, &[Gift::Lead, Gift::Rescue, Gift::Toll]);
    let mut f = g.units[0].f;
    let before = f.mods.attack_bonus;
    g.charm_attack(0, None, Attack::Strike, Default::default(), &mut f);
    g.charm_protection(0, false, &mut f);
    let text = |g: &Gate, x: Gift| told(g, 0, x.name()).unwrap();
    assert_eq!(
        text(&g, Gift::Lead),
        format!(
            "Your next hit roll gets +{} dice",
            f.mods.attack_bonus - before
        )
    );
    assert_eq!(
        text(&g, Gift::Rescue),
        format!("Wards the next {} damage", f.mods.charm.ward)
    );
    let toll = text(&g, Gift::Toll);
    let lost = -g.units[0].condition.imprint.initiative();
    assert_eq!(toll, format!("Lose {lost} initiative next round"));

    let g = duel(0, &[Gift::Hearth]);
    let mut f = g.units[0].f;
    g.charm_protection(0, false, &mut f);
    assert_eq!(
        text(&g, Gift::Hearth),
        format!("Wards the next {} damage", f.mods.charm.ward)
    );
    // Every other gift keeps the sentence of its rule.
    let g = duel(0, &[Gift::Edge]);
    assert_eq!(text(&g, Gift::Edge), Gift::Edge.effect());
}

#[test]
fn a_waiting_gift_on_a_foe_speaks_of_the_foe() {
    use wonders::Gift;
    let g = duel(1, &[Gift::Toll]);
    assert_eq!(
        told(&g, 1, Gift::Toll.name()).unwrap(),
        "Foe loses 2 initiative next round"
    );
    assert!(told(&g, 0, Gift::Toll.name()).is_none());
}

#[test]
fn every_waiting_gear_effect_has_a_badge_with_its_number() {
    for who in [0, 1] {
        let mut g = duel(who, &[]);
        for title in ["Long stride", "Stumbling", "Unbalanced", "Distracted"] {
            assert!(told(&g, who, title).is_none(), "{title}");
        }
        let metres = |g: &Gate| {
            let mut c = g.units[who].condition.clone();
            c.travel_budget(5., false) / METRE
        };
        let base = metres(&g);
        for n in 1..=4 {
            g.units[who].condition.next_stride = n;
            assert_eq!(metres(&g) - base, f32::from(n));
            assert_eq!(
                told(&g, who, "Long stride").unwrap(),
                format!("+{n} m on the next move")
            );
        }
        g.units[who].condition.travel_budget(5., false);
        assert!(told(&g, who, "Long stride").is_none());

        let dice = g.profile(who).mods.attack_penalty;
        g.units[who].condition.stumble = true;
        assert_eq!(g.profile(who).mods.attack_penalty - dice, 1);
        assert_eq!(
            told(&g, who, "Stumbling").unwrap(),
            "One die less on the next attack"
        );
    }
}

#[test]
fn a_penalty_badge_names_the_rounds_it_covers() {
    for who in [0, 1] {
        let mut g = duel(who, &[]);
        let costs = |g: &Gate| {
            [
                g.profile(who).mods.difficulty,
                g.defending(1 - who, who, Defense::Dodge(0)).mods.difficulty,
            ]
        };
        let clean = costs(&g);
        let lines = |g: &Gate| ["Unbalanced", "Distracted"].map(|t| lasts(g, who, t));
        assert_eq!(lines(&g), [None, None]);

        let round = g.round;
        g.units[who].condition.unbalance(round);
        assert_eq!(costs(&g), clean);
        assert_eq!(lines(&g), [Some(Lasts::Next), None]);
        assert_eq!(
            told(&g, who, "Unbalanced").as_deref(),
            Some("+1 attack and defense difficulty")
        );
        g.round += 1;
        assert_eq!(costs(&g), clean.map(|n| n + 1));
        assert_eq!(lines(&g), [Some(Lasts::Rounds(1)), None]);
        let round = g.round;
        g.units[who].condition.unbalance(round);
        assert_eq!(lines(&g), [Some(Lasts::Rounds(2)), None]);
        g.round += 2;
        assert_eq!(costs(&g), clean);
        assert_eq!(lines(&g), [None, None]);

        let round = g.round;
        g.units[who].condition.distract(round);
        assert_eq!(costs(&g), clean);
        assert_eq!(lines(&g), [None, Some(Lasts::Next)]);
        assert_eq!(
            told(&g, who, "Distracted").as_deref(),
            Some("+2 defense difficulty")
        );
        g.round += 1;
        assert_eq!(costs(&g), [clean[0], clean[1] + 2]);
        assert_eq!(lines(&g), [None, Some(Lasts::Rounds(1))]);
        let round = g.round;
        g.units[who].condition.distract(round);
        assert_eq!(lines(&g), [None, Some(Lasts::Rounds(2))]);
        g.round += 2;
        assert_eq!(lines(&g), [None, None]);
    }
}

/// A mark counts down with the rounds and leaves together with its effect.
#[test]
fn the_rounds_told_are_the_rounds_left() {
    use discipline::{Art, Gift, Spell};
    type Sets = fn(&mut Unit, u8);
    let timed: [(&str, u8, Sets); 13] = [
        (Art::Flight.label(), 2, |u, n| u.thought_mut().sight = n),
        (Art::Call.label(), 2, |u, n| u.wild_mut().swarm = n),
        (Art::Unleash.label(), 3, |u, n| u.wild_mut().rage = n),
        (Art::Song.label(), 3, |u, n| u.wild_mut().pacified = n),
        (Art::Gnarl.label(), 3, |u, n| u.rites_mut().bent = n),
        (Art::Atrophy.label(), 3, |u, n| u.rites_mut().wither = n),
        (Art::Acid.label(), 1, |u, _| u.rites_mut().acid = true),
        (Art::Awe.label(), 2, |u, n| {
            u.condition.powers.magic.awe = Some((Person::Christof, n));
        }),
        (Gift::Skin.label(), 2, |u, n| u.hostile_mut().scales = n),
        (Gift::Cold.label(), 2, |u, n| u.hostile_mut().cold = n),
        (Gift::Maw.label(), 1, |u, _| u.hostile_mut().fangs = true),
        (Gift::Command.label(), 2, |u, left| {
            u.hostile_mut().spell = Some(Spell {
                art: Gift::Command,
                dice: 1,
                left,
            });
        }),
        ("Strength of the Earth", 3, |u, n| {
            u.condition.earth = n;
            Unit::apply_earth(&mut u.f);
        }),
    ];
    for (title, most, set) in timed {
        for (who, rounds) in (0..2).flat_map(|who| (1..=most).map(move |n| (who, n))) {
            let mut g = duel(who, &[]);
            assert_eq!(lasts(&g, who, title), None, "{title}");
            set(&mut g.units[who], rounds);
            for left in (1..=rounds).rev() {
                let told = lasts(&g, who, title);
                assert_eq!(told, Some(Lasts::Rounds(left)), "{title} {who}");
                g.round_start();
            }
            assert_eq!(lasts(&g, who, title), None, "{title} {who}");
        }
    }
}

/// Blood paid for Potence and Celerity is spent with the round. What is always
/// there stays on the list, without a time.
#[test]
fn powers_bought_with_blood_last_this_round() {
    for who in [0, 1] {
        let mut g = duel(who, &[]);
        let told = |g: &Gate| ["Potence", "Celerity"].map(|t| lasts(g, who, t));
        let u = &mut g.units[who];
        (u.f.potence, u.f.celerity) = (2, 1);
        assert_eq!(told(&g), [Some(Lasts::Unsaid); 2]);
        let p = &mut g.units[who].condition.powers;
        p.potence = true;
        p.buy_speed();
        assert_eq!(told(&g), [Some(Lasts::Rounds(1)); 2]);
        g.round_start();
        assert_eq!(told(&g), [Some(Lasts::Unsaid); 2]);
    }
}

/// The earth makes whoever calls on it as strong as the mark says.
#[test]
fn the_strength_of_the_earth_is_on_the_mage_who_called_it() {
    let mut g = duel(1, &[]);
    let title = "Strength of the Earth";
    assert_eq!(mark(&g, 1, title), None);
    let plain = g.units[1].f;
    let u = &mut g.units[1];
    u.condition.earth = 2;
    Unit::apply_earth(&mut u.f);
    let strong = g.units[1].f;
    let gain = [
        strong.strength - plain.strength,
        strong.stamina - plain.stamina,
    ];
    assert_eq!(
        mark(&g, 1, title),
        Some((
            format!("+{} Strength and +{} Stamina", gain[0], gain[1]),
            Lasts::Rounds(2)
        ))
    );
    assert_eq!(mark(&g, 0, title), None);
}

/// The Whisper is used up when the animal would act, whenever that is.
#[test]
fn a_whisper_promises_no_round() {
    let mut g = duel(1, &[]);
    g.units[1].wild_mut().obey = true;
    let title = discipline::Art::Whisper.label();
    let told = Some(("Gives up its next turn".into(), Lasts::Unsaid));
    assert_eq!(mark(&g, 1, title), told);
    g.round_start();
    assert_eq!(mark(&g, 1, title), told);
}

#[test]
fn a_fall_or_a_daze_that_costs_the_next_round_has_a_badge() {
    let mut g = duel(0, &[]);
    let lines = |g: &Gate, who| ["Slow rise", "Dazed"].map(|t| lasts(g, who, t));
    for who in [0, 1] {
        assert_eq!(lines(&g, who), [None, None]);
        g.units[who].condition.rise_slow = g.round + 1;
        assert_eq!(lines(&g, who), [Some(Lasts::Next), None]);
        assert_eq!(told(&g, who, "Slow rise").unwrap(), "-2 initiative");
    }
    // The next initiative roll uses it up.
    g.round += 1;
    assert_eq!(lines(&g, 0), [None, None]);
    assert_eq!(lines(&g, 1), [None, None]);

    for u in &mut g.units {
        u.condition.dazed = g.round + 1;
    }
    assert_eq!(lines(&g, 0), [None, Some(Lasts::Next)]);
    assert_eq!(told(&g, 0, "Dazed").unwrap(), "Cannot act or defend");
    // The plate of a foe says so beside its name.
    assert!(g.caption(1).contains("Dazed"));
    assert_eq!(lines(&g, 1), [None, None]);
    g.round += 1;
    assert_eq!(lines(&g, 0), [None, Some(Lasts::Rounds(1))]);
    g.round += 1;
    assert_eq!(lines(&g, 0), [None, None]);
    // Between fights no round is running.
    g.round = 0;
    g.units[0].condition.dazed = 0;
    assert_eq!(lines(&g, 0), [None, None]);
}

#[test]
fn a_hero_who_keeps_the_next_turn_is_not_called_dazed() {
    let mut g = duel(1, &[]);
    let round = g.round;
    g.units[0].condition.denied = round;
    g.units[0].condition.dazed = round + 1;
    assert_eq!(told(&g, 0, "Dazed"), None);
    g.round_start();
    assert!(!g.hero().acted);
    g.units[0].condition.dazed = g.round + 1;
    assert!(told(&g, 0, "Dazed").is_some());
    g.round_start();
    assert!(g.hero().acted);
    assert!(told(&g, 0, "Dazed").is_some());
}

#[test]
fn a_distraction_the_ravens_already_show_is_not_listed_twice() {
    let mut g = duel(1, &[]);
    let ravens = discipline::Art::Call.label();
    let round = g.round;
    g.units[1].condition.distract(round);
    g.units[1].condition.distracted_now = round;
    g.units[1].wild_mut().swarm = 2;
    assert_eq!(lasts(&g, 1, ravens), Some(Lasts::Rounds(2)));
    assert_eq!(lasts(&g, 1, "Distracted"), None);
    // The birds leave before the next round. The penalty itself stays.
    g.units[1].wild_mut().swarm = 1;
    assert_eq!(lasts(&g, 1, ravens), Some(Lasts::Rounds(1)));
    assert_eq!(lasts(&g, 1, "Distracted"), Some(Lasts::Next));
}

#[test]
fn the_mark_of_grudge_is_shown_under_its_own_name() {
    use wonders::Gift::{self, Quench, Vendetta};
    let shown = |gifts: &[Gift]| {
        let g = duel(1, gifts);
        [Quench, Vendetta].map(|gift| told(&g, 1, gift.name()).is_some())
    };
    assert_eq!(shown(&[Quench]), [true, false]);
    assert_eq!(shown(&[Quench, Vendetta]), [false, true]);
}
