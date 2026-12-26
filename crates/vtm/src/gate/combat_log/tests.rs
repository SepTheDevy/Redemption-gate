use super::*;

fn entry(s: &Strike, d: Defense) -> Entry {
    let mut row = Entry::action("Christof".into(), true, "Sword strike", "Fever Rat".into());
    row.resolve(Attack::Strike, d, KNIGHT, RAT, s);
    row
}

fn roll(faces: &[u8]) -> Roll {
    let mut dice = faces.iter().copied();
    Roll::make(faces.len() as u8, 6, false, &mut || dice.next().unwrap())
}

#[test]
fn faces_are_in_original_order_with_bonus_dice_and_cancellations() {
    let mut faces = [8, 1, 6, 10, 3, 7].into_iter();
    let action = Roll::action(5, 6, false, false, true, &mut || faces.next().unwrap());
    let s = Strike {
        connected: true,
        difficulty: 6,
        defense_difficulty: 6,
        attack: action,
        defense: roll(&[4, 6]),
        damage: roll(&[10, 7, 5, 8]),
        soak: roll(&[7, 1, 2]),
        lost: 3,
        damage_type: Damage::Lethal,
        ..Default::default()
    };
    let row = entry(&s, Defense::Dodge(0));
    assert!(row.full_sequence());
    assert_eq!(row.checks[0].roll.dice, [8, 1, 6, 10, 3, 7]);
    assert_eq!(row.checks[0].roll.extra_dice, 1);
    assert_eq!(row.checks[0].roll.cancelled, 1);
    assert_eq!(
        row.checks[0].explanations(),
        ["A 10 gave one extra die.", "A 1 cancelled one success."]
    );
    assert_eq!(row.checks[0].result(), "3 successes");
    assert_eq!(row.checks[1].result(), "1 success");
    assert_eq!(row.checks[3].result(), "0 successes");
    assert_eq!(row.outcome, "3 lethal");
    let bytes = serde_json::to_vec(&row).unwrap();
    let copy: Entry = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(bytes, serde_json::to_vec(&copy).unwrap());
}

#[test]
fn miss_botch_dodge_and_harmless_hit_do_not_invent_soak() {
    let mut s = Strike {
        attack: roll(&[3, 4]),
        difficulty: 6,
        ..Default::default()
    };
    assert_eq!(entry(&s, Defense::None).outcome, "Miss");
    s.attack = Roll::make(1, 6, true, &mut || 1);
    assert_eq!(entry(&s, Defense::None).outcome, "Botch");
    s.attack = roll(&[8]);
    s.defense = roll(&[9]);
    let row = entry(&s, Defense::Dodge(0));
    assert_eq!((row.outcome.as_str(), row.checks.len()), ("Dodged", 2));
    s.defense = Roll::default();
    s.connected = true;
    s.damage = roll(&[3, 5]);
    let row = entry(&s, Defense::None);
    assert_eq!(row.outcome, "No damage");
    assert_eq!(row.checks.last().unwrap().stage, Stage::Damage);
    s.damage = roll(&[7, 7]);
    s.soak = roll(&[8, 2]);
    s.automatic_soak = 1;
    let row = entry(&s, Defense::None);
    assert_eq!(row.outcome, "Soaked");
    assert_eq!(row.checks.last().unwrap().total(), 2);
    assert_eq!(row.checks.last().unwrap().roll.successes, 1);
}

#[test]
fn parry_counter_reverses_the_victim_and_uses_the_offhand() {
    let (mut rat, mut hero) = (RAT, KNIGHT);
    hero.mods.parrying_dagger = true;
    let before = (rat, hero);
    let mut dice = rat.attack_pool(Attack::Strike);
    let d = Defense::Parry(0);
    let s = strike(&mut rat, &mut hero, d, Attack::Strike, || {
        if dice > 0 {
            dice -= 1;
            2
        } else {
            10
        }
    });
    let mut row = Entry::action("Giant Rat".into(), false, "Fangs", "Christof".into());
    row.resolve(Attack::Strike, d, before.0, before.1, &s);
    assert!(s.counter && s.lost > 0);
    assert_eq!(row.tone, Tone::Outgoing);
    assert!(row.outcome.contains("Counter"));
    assert_eq!(row.actor, "Christof");
    assert_eq!(row.target, "Giant Rat");
    assert_eq!(row.roller(Stage::Attack), "Giant Rat");
    assert_eq!(row.roller(Stage::Defense), "Christof");
    assert_eq!(row.roller(Stage::Damage), "Christof");
    assert_eq!(row.roller(Stage::Soak), "Giant Rat");
    assert!(row.action.contains("Fangs"));
    assert!(row.checks[2].source.contains("Dagger"));
}

#[test]
fn torch_is_fixed_fire_and_only_lists_checks_that_occurred() {
    let mut row = Entry::torch("Szlachta".into(), &roll(&[6, 8, 2]), 3);
    row.fire(None, 1);
    assert_eq!(row.outcome, "1 aggravated");
    assert_eq!(row.checks.len(), 2);
    assert_eq!(row.checks[1].stage, Stage::Damage);
    assert!(row.checks[1].roll.dice.is_empty());
    assert_eq!(row.checks[1].outcome(), "1 fire");
    let mut row = Entry::torch("Szlachta".into(), &roll(&[6, 8, 2]), 3);
    row.torch_dodge(&roll(&[7, 8]), 6, "Dodge".into());
    assert_eq!(row.outcome, "Dodged");
    assert_eq!(row.checks.len(), 2);
}

#[test]
fn older_turns_recover_one_whole_action_without_guessing_dice() {
    let raw = [
        "Round 7    Christof 13   Fever Rat 4",
        "Fever Rat   /   Full defense   /   Dodge",
        "Christof   Strike   5d10 [691X8] +1 extra [2] vs 6 = 3 (1 cancels one success)   /   Dexterity 4 + Melee 1",
        "Dodge   1d10 [3] vs 6 = 0   /   Dexterity 2 + Athletics 3 +1 Celerity -5 wounds",
        "Damage   7d10 [5348XX2] vs 6 = 3   /   Strength 3 +2 Spear +2 net",
        "Soak   2d10 [21] vs 6 = 0 (no successes to cancel)   /   Stamina 2 + armour 0   /   3 lethal",
        "Hit   /   Fever Rat suffers 3 lethal",
    ];
    let rows = restore(&raw.into_iter().rev().map(String::from).collect::<Vec<_>>());
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].tone, Tone::Round);
    let row = &rows[1];
    assert!(row.full_sequence());
    assert_eq!(row.round, 7);
    assert_eq!(row.actor, "Christof");
    assert_eq!(row.target, "Fever Rat");
    assert_eq!(row.outcome, "3 lethal");
    assert_eq!(row.checks[0].roll.dice, [6, 9, 1, 10, 8, 2]);
    assert_eq!(row.checks[0].roll.extra_dice, 1);
    assert_eq!(row.checks[0].roll.cancelled, 1);
    assert_eq!(row.checks[2].result(), "3 successes");
    assert_eq!(row.checks[3].roll.cancelled, 0);
}

#[test]
fn save_notifications_do_not_displace_actions_and_xp_stays_with_the_kill() {
    let rows = restore(&[
        "Saved turn restored.".into(),
        "Quicksave written.".into(),
        "Fever Rat   +1 XP.   61 XP available.".into(),
        "Fever Rat defeated.".into(),
        "Round 7    Christof 13   Fever Rat 4".into(),
    ]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].action, "Fever Rat defeated");
    assert_eq!(rows[1].outcome, "+1 XP");
    assert!(rows[1].notes[0].contains("61 XP available"));
}

#[test]
fn lethal_soak_uses_gear_from_before_impact_and_never_awards_mortal_stamina() {
    let (mut knight, mut foe) = (KNIGHT, Fighter { armor: 3, ..RAT });
    let before = (knight, foe);
    let s = strike(&mut knight, &mut foe, Defense::None, Attack::Shot, || 10);
    let mut row = Entry::action("Christof".into(), true, "Shortbow", "Rat".into());
    row.resolve(Attack::Shot, Defense::None, before.0, before.1, &s);
    assert!(s.broken && foe.armor == 0);
    let soak = row.checks.last().unwrap();
    assert_eq!(soak.stage, Stage::Soak);
    assert_eq!(soak.roll.dice.len(), 1);
    assert!(soak.source.contains("Stamina 0 + armour 1"));
    assert!(row.notes.iter().any(|s| s.contains("rating 3")));
}

#[test]
fn no_soak_dice_names_what_became_of_the_armour() {
    let worn = Fighter { armor: 2, ..RAT };
    let bare = Fighter { armor: 0, ..RAT };
    let note = |k: Attack, a: Fighter, v: Fighter| {
        let (mut x, mut y) = (a, v);
        let s = strike(&mut x, &mut y, Defense::None, k, || 10);
        let mut row = Entry::action("Christof".into(), true, "Strike", "Rat".into());
        row.resolve(k, Defense::None, a, v, &s);
        assert!(s.soak.dice.is_empty(), "{k:?}");
        row.notes.into_iter().find(|n| n.contains("soak")).unwrap()
    };
    let pierce = Fighter {
        weapon: Weapon::Dagger,
        ..KNIGHT
    };
    assert_eq!(
        note(Attack::Strike, pierce, worn),
        "Armour pierced. No soak dice."
    );
    let mut bypass = KNIGHT;
    bypass.mods.charm.bypass = true;
    assert_eq!(
        note(Attack::Strike, bypass, worn),
        "Armour bypassed. No soak dice."
    );
    assert_eq!(
        note(Attack::Bypass, KNIGHT, worn),
        "Armour bypassed. No soak dice."
    );
    assert_eq!(
        note(Attack::Strike, pierce, bare),
        "No armour. Mortals cannot soak lethal with Stamina."
    );
}

#[test]
fn a_crush_names_no_attack_pool() {
    let (mut foe, mut hero) = (RAT, KNIGHT);
    let s = strike(&mut foe, &mut hero, Defense::None, Attack::Crush, || 7);
    assert!(s.connected && s.attack.dice.is_empty());
    let mut row = Entry::action("Rat".into(), false, "Crush", "Christof".into());
    row.resolve(Attack::Crush, Defense::None, RAT, KNIGHT, &s);
    assert_eq!(row.checks[0].label, "Automatic");
    assert_eq!(row.checks[0].source, "");
}

#[test]
fn false_death_only_claims_a_health_level_that_is_left() {
    for (wounds, note) in [
        (5, "False Death left 1 HP."),
        (7, "False Death stopped the whole blow."),
    ] {
        let mut foe = KNIGHT;
        let mut hero = Fighter {
            vampire: true,
            stamina: 0,
            armor: 0,
            wounds,
            bashing: wounds,
            ..KNIGHT
        };
        hero.mods.charm.reprieve = true;
        let before = (foe, hero);
        let s = strike(&mut foe, &mut hero, Defense::None, Attack::Strike, || 9);
        assert!(hero.conscious());
        let mut row = Entry::action("Knight".into(), false, "Sword", "Christof".into());
        row.resolve(Attack::Strike, Defense::None, before.0, before.1, &s);
        assert!(row.notes.iter().any(|n| n == note), "{:?}", row.notes);
    }
}

/// A foe's punch without a success. The hero parries and strikes back.
fn struck_back(mut foe: Fighter, mut hero: Fighter) -> Entry {
    let before = (foe, hero);
    let (d, k) = (Defense::Parry(0), Attack::Punch);
    let miss = vec![2; foe.attack_pool(k).into()];
    let mut dice = miss.into_iter().chain(std::iter::repeat(8));
    let s = strike(&mut foe, &mut hero, d, k, || dice.next().unwrap());
    assert!(s.counter);
    let mut row = Entry::action("Knight".into(), false, "Punch", "Christof".into());
    row.resolve(k, d, before.0, before.1, &s);
    row
}

#[test]
fn a_blow_struck_back_names_the_gifts_that_helped() {
    let mut foe = Fighter {
        armor: 8,
        vampire: true,
        ..KNIGHT
    };
    let mut hero = KNIGHT;
    hero.mods.charm.ignite = true;
    hero.mods.charm.bypass = true;
    hero.mods.charm.brittle = true;
    hero.mods.charm.damage = 2;
    let row = struck_back(foe, hero);
    for note in [
        "Cinder / lethal to aggravated before soak",
        "Hairline bypassed the armour.",
        "Stress Fracture weakened the armour.",
    ] {
        assert!(row.notes.iter().any(|n| n == note), "{:?}", row.notes);
    }
    let damage = row.checks.iter().find(|c| c.stage == Stage::Damage);
    assert!(damage.unwrap().source.contains("+2 Whetstone"));

    // The gift belongs to the one who punched, and that blow never landed.
    foe.armor = 2;
    foe.mods.charm.brittle = true;
    let row = struck_back(foe, KNIGHT);
    assert!(row.notes.iter().any(|n| n.contains("broke on this hit")));
    assert!(!row.notes.iter().any(|n| n.contains("Stress Fracture")));
}

#[test]
fn a_blow_changed_by_both_sides_names_both_gifts() {
    let mut foe = Fighter {
        vampire: true,
        ..KNIGHT
    };
    foe.mods.charm.halo = true;
    let mut hero = KNIGHT;
    hero.mods.charm.ignite = true;
    let notes = struck_back(foe, hero).notes;
    let changes = notes.iter().filter(|n| n.contains("before soak"));
    assert_eq!(
        changes.collect::<Vec<_>>(),
        [
            "Cinder / lethal to aggravated before soak",
            "White Halo / aggravated to lethal before soak",
        ]
    );
}

#[test]
fn a_flame_jet_names_the_halo_that_softened_it() {
    let burn = |fortitude| {
        let mut foe = KNIGHT;
        let mut hero = Fighter {
            fortitude,
            vampire: true,
            ..KNIGHT
        };
        hero.mods.charm.halo = true;
        let before = (foe, hero);
        let (d, k) = (Defense::None, Attack::Jet);
        let s = strike(&mut foe, &mut hero, d, k, || 8);
        let mut row = Entry::action("Incinerator".into(), false, "Flame jet", "Christof".into());
        row.resolve(k, d, before.0, before.1, &s);
        let trace = dice::strike_log("Incinerator", k, d, before.0, before.1, &s);
        (row, trace.join(" "))
    };
    let note = "White Halo / aggravated to lethal before soak";
    let (row, trace) = burn(0);
    assert!(row.notes.iter().any(|n| n == note), "{:?}", row.notes);
    assert_eq!(row.outcome, "1 lethal");
    assert!(trace.contains("1 lethal") && !trace.contains("aggravated"));
    // Fortitude stopped the flames, so the gift did nothing.
    let (row, _) = burn(1);
    assert!(!row.notes.iter().any(|n| n == note), "{:?}", row.notes);
    assert_eq!(row.outcome, "Soaked");
}

#[test]
fn the_counter_in_the_playtest_explains_every_extra_die() {
    let mut faces = [6, 4, 10, 3, 3, 10, 8, 10, 1].into_iter();
    let roll = Roll::action(6, 6, false, false, true, &mut || faces.next().unwrap());
    let c = Check::new(
        Stage::Defense,
        "Parry",
        &roll,
        6,
        "Dexterity 4 + Melee 3 -1 armour",
    );
    assert_eq!(c.result(), "4 successes");
    assert_eq!(
        c.explanations(),
        ["3 tens gave 3 extra dice.", "A 1 cancelled one success."]
    );
    let mut faces = [10, 1, 1].into_iter();
    let specialty = Roll::action(3, 6, true, true, false, &mut || faces.next().unwrap());
    let c = Check::new(Stage::Defense, "Parry", &specialty, 6, "Dexterity + Melee");
    assert_eq!(c.result(), "1 success");
    assert_eq!(
        c.explanations(),
        [
            "Specialty made each 10 count twice.",
            "2 ones cancelled 2 successes.",
            "Willpower added one guaranteed success."
        ]
    );
}

#[test]
fn pages_read_downwards_and_anchor_at_the_newest_action() {
    use view::window;
    assert_eq!(window(0, 10, 0), 0..0);
    assert_eq!(window(7, 10, 10), 0..7);
    assert_eq!(window(30, 10, 0), 20..30);
    assert_eq!(window(30, 10, 10), 10..20);
    assert_eq!(window(31, 10, 11), 10..20);
    assert_eq!(window(30, 10, 100), 0..10);
}

#[test]
fn a_hit_without_wounds_is_called_what_it_was() {
    let hit = |damage: &[u8], soak: &[u8], automatic_soak| Strike {
        connected: true,
        damage: roll(damage),
        soak: roll(soak),
        automatic_soak,
        ..Default::default()
    };
    assert_eq!(unhurt(&hit(&[3, 5], &[8], 0)), "No damage");
    assert_eq!(unhurt(&hit(&[7, 7], &[8, 2], 1)), "Soaked");
    // Something else kept the wounds away, such as a gift.
    assert_eq!(unhurt(&hit(&[7, 7], &[8, 2], 0)), "No wounds");
}

#[test]
fn a_guard_taken_away_is_not_credited_to_one_gift() {
    let mut s = Strike {
        connected: true,
        ..Default::default()
    };
    s.charm.dispelled = true;
    let row = entry(&s, Defense::None);
    assert!(
        row.notes
            .iter()
            .any(|n| n == "Equipment: the guard is gone.")
    );
    assert!(row.notes.iter().all(|n| !n.contains("Dowsing")));
}

#[test]
fn a_plain_line_does_not_tell_itself_twice() {
    for line in [
        "The fight begins. 2 foes.",
        "Entered Uptown.",
        "Christof defeated.",
    ] {
        let row = Entry::notice(line);
        assert!(row.whole().notes.is_empty(), "{:?}", row.whole());
        assert!(!row.has_more());
    }
}
