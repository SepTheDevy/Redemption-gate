use super::*;
/// A file as the build before the new interface wrote it: every key it knew.
fn old_file(classic: bool, edit: &[(&str, usize, &str)]) -> Vec<u8> {
    let set = if classic { Set::Mines } else { Set::Classic };
    let base = Keys::preset(set);
    let mut lines = vec![];
    for &b in Bind::ALL {
        let name = match b {
            Bind::Belt1 => "Member2".to_owned(),
            Bind::Belt2 => "Member3".to_owned(),
            Bind::Belt3 => "Member4".to_owned(),
            Bind::Person1 | Bind::Person2 | Bind::Person3 | Bind::Person4 => continue,
            Bind::Slot13 | Bind::Slot14 | Bind::Undo | Bind::Hurry => continue,
            Bind::Interact | Bind::Scout | Bind::Heal => continue,
            _ => format!("{b:?}"),
        };
        for (col, &n) in base.bindings[b as usize].iter().enumerate() {
            let taken = edit.iter().any(|e| n != 0 && code(e.2) == n);
            let own = edit.iter().find(|e| e.0 == name && e.1 == col);
            let key = own.map_or(if taken { 0 } else { n }, |e| code(e.2));
            lines.push(serde_json::json!([name, col, key]));
        }
    }
    serde_json::to_vec(&serde_json::json!({
        "classic": classic, "reaction": "Dodge", "changes": lines,
        "hotbar": vec![serde_json::Value::Null; 12],
    }))
    .unwrap()
}
fn load(bytes: &[u8]) -> Keys {
    Keys::from_profile(Profile::decode(bytes).unwrap())
}
fn key(keys: &Keys, b: Bind) -> String {
    keys.raw_name(b)
}

#[test]
fn an_untouched_old_file_moves_to_the_new_keys() {
    let keys = load(&old_file(false, &[]));
    assert!(keys.bindings == Keys::preset(Set::New).bindings);
    assert_eq!(keys.reaction(), Reaction::Dodge);
    assert_eq!(keys.msg, "");
    assert_eq!(key(&keys, Bind::Person2), "F2");
    assert_eq!(key(&keys, Bind::Belt1), "Shift+F2");
    assert_eq!(key(&keys, Bind::Powers), "K");
    assert_eq!(key(&keys, Bind::Skills), "Shift+K");
    // The set that followed the first release is a choice and stays.
    let mines = load(&old_file(true, &[]));
    assert!(mines.bindings == Keys::preset(Set::Mines).bindings);
    assert_eq!(key(&mines, Bind::Help), "F1");
}
#[test]
fn keys_the_player_changed_stay_and_only_the_others_move() {
    let keys = load(&old_file(
        false,
        &[
            ("Map", 0, "SHIFT+M"),
            ("Member2", 1, "CTRL+B"),
            ("Torch", 0, ""),
        ],
    ));
    assert_eq!(key(&keys, Bind::Map), "Shift+M");
    assert_eq!(
        keys.bindings[Bind::Belt1 as usize],
        [code("SHIFT+F2"), code("CTRL+B")]
    );
    assert_eq!(keys.bindings[Bind::Torch as usize], [0, 0]);
    assert_eq!(key(&keys, Bind::Person1), "F1");
}
#[test]
fn a_clash_is_solved_in_favour_of_the_player() {
    // Shift+F2 is the new place of the belt, Ctrl+Z the new undo, and K moved
    // away from the moves because the player wanted it for the camera.
    let keys = load(&old_file(
        false,
        &[
            ("Aim", 0, "SHIFT+F2"),
            ("Run", 0, "CTRL+Z"),
            ("Camera", 1, "K"),
        ],
    ));
    assert_eq!(key(&keys, Bind::Aim), "Shift+F2");
    assert_eq!(key(&keys, Bind::Run), "Ctrl+Z");
    assert_eq!(key(&keys, Bind::Undo), "");
    assert_eq!(key(&keys, Bind::Belt1), "");
    assert_eq!(keys.lookup(Dik::K), Some(Bind::Camera));
    // Moves lost K only to that choice, so the new default still reaches it,
    // and the powers keep their second key.
    assert_eq!(key(&keys, Bind::Skills), "Shift+K");
    assert_eq!(key(&keys, Bind::Powers), "B");
    assert!(keys.msg.contains("Use the first belt item"), "{}", keys.msg);
}
#[test]
fn the_file_round_trips_and_the_old_lines_stay_in_it() {
    let before = old_file(false, &[("Map", 0, "SHIFT+M")]);
    let mut keys = load(&before);
    keys.assign(Bind::Hurry, 0, code("F1"));
    keys.assign(Bind::Journal, 0, 0);
    let bytes = serde_json::to_vec(&keys.saved()).unwrap();
    let again = load(&bytes);
    assert!(again.bindings == keys.bindings);
    assert_eq!(key(&again, Bind::Person1), "");
    assert_eq!(key(&again, Bind::Journal), "");
    let [old, new] =
        [&before, &bytes].map(|b| serde_json::from_slice::<serde_json::Value>(b).unwrap());
    assert_eq!(old["changes"], new["changes"]);
    assert_eq!(new["version"], 1);
    // Only the choices are listed. The key that Person1 lost is not one.
    assert_eq!(new["keys"].as_array().unwrap().len(), 3);
    // A command of a later build is skipped, the rest is kept.
    let mut later = new.clone();
    later["keys"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(["Levitate", 0, 30]));
    // So are a set and an answer it does not know.
    later["set"] = "Controller".into();
    later["reaction"] = serde_json::json!({"Leap": 2});
    let read = load(&serde_json::to_vec(&later).unwrap());
    assert!(read.bindings == keys.bindings);
    assert_eq!(read.reaction(), Reaction::Ask);
}
#[test]
fn whole_sets_can_be_put_back() {
    let mut keys = load(&old_file(false, &[("Map", 0, "SHIFT+M")]));
    keys.choose(Set::Classic);
    assert_eq!(key(&keys, Bind::Skills), "K");
    assert_eq!(key(&keys, Bind::Powers), "B");
    assert_eq!(key(&keys, Bind::Belt1), "F2");
    assert_eq!(key(&keys, Bind::Map), "M");
    let again = load(&serde_json::to_vec(&keys.saved()).unwrap());
    assert!(again.bindings == Keys::preset(Set::Classic).bindings);
    assert_eq!(again.reaction(), Reaction::Dodge);
    keys.choose(Set::New);
    assert!(keys.bindings == Keys::preset(Set::New).bindings);
}
#[test]
fn number_keys_drive_the_old_bar_until_the_places_are_live() {
    let mut keys = Keys::preset(Set::New);
    keys.profile.hotbar[1] = Some(Plan::Will);
    assert_eq!(keys.name(Bind::Slot9), "9");
    assert_eq!(keys.place_key(0), "");
    assert!(keys.override_plan(Bind::Slot2).is_some());
    keys.places = true;
    assert_eq!(keys.override_plan(Bind::Slot2), None);
    assert_eq!(keys.place_key(11), "=");
    assert_eq!(keys.place_key(12), "");
    assert_eq!(keys.name(Bind::Slot9), "Y");
    assert_eq!(keys.hint(Bind::Slot12), "Z");
    assert_eq!(keys.description(Bind::Slot9), "Place 9");
    keys.choose(Set::Mines);
    assert!(!keys.places_live());
    assert_eq!(keys.name(Bind::Slot9), "W");
}
#[test]
fn removes_obsolete_bindings_and_preserves_equipment_and_aim_chords() {
    for (set, first) in [(Set::New, SHIFT), (Set::Classic, SHIFT), (Set::Mines, 0)] {
        let mut keys = Keys::preset(set);
        keys.modifiers = first;
        assert_eq!(keys.lookup(Dik::Z), Some(Bind::Antidote));
        let aim = if set == Set::Mines { Dik::Y } else { Dik::A };
        assert_eq!(keys.lookup(aim), Some(Bind::Aim));
        keys.modifiers = SHIFT - first;
        assert_eq!(keys.lookup(Dik::V), Some(Bind::Tackle));
    }
}

#[test]
fn old_bindings_preserve_other_keys_and_custom_slots() {
    let p = Profile::decode(
        br#"{"classic":true,"reaction":"Dodge",
        "changes":[["Jump",0,17],["Rest",0,18],["GroupHide",0,19],["Shove",1,22],
        ["Alchemy",0,23],["Step",1,24],["Map",1,34]],
        "hotbar":["Jump","Aim","Rest","Step","Stow",null,"Run",null,null,null,null,"Pain"]}"#,
    )
    .unwrap();
    assert!(p.classic);
    assert_eq!(p.reaction, Reaction::Dodge);
    assert_eq!(
        p.lines(),
        [
            (Bind::Tackle, 1, 22),
            (Bind::Step, 1, 24),
            (Bind::Map, 1, 34)
        ]
    );
    assert_eq!(
        p.hotbar,
        [
            None,
            Some(Plan::Aim),
            None,
            None,
            None,
            None,
            Some(Plan::Run),
            None,
            None,
            None,
            None,
            Some(Plan::Pain)
        ]
    );
}

#[test]
fn no_set_uses_a_key_twice_or_leaves_a_command_out() {
    // Commands of their own for what the letters of the Mines set do already,
    // and the two places without a key.
    let bare = [Bind::Slot13, Bind::Slot14];
    let mines = [Bind::Interact, Bind::Scout, Bind::Heal];
    for set in Set::ALL {
        let keys = Keys::preset(set);
        let mut used = std::collections::BTreeSet::new();
        for &b in Bind::ALL {
            let pair = keys.bindings[b as usize];
            let free = bare.contains(&b) || set == Set::Mines && mines.contains(&b);
            assert_eq!(pair[0] == 0, free, "{set:?} {b:?}");
            for k in pair.into_iter().filter(|&k| k != 0) {
                assert!(used.insert(k), "{set:?} {b:?} collides on {}", label(k));
            }
        }
    }
}
#[test]
fn slot_labels_track_moved_actions_and_reject_invalid_plans() {
    let mut keys = Keys::preset(Set::New);
    keys.profile.hotbar[6] = Some(Plan::Will);
    assert_eq!(keys.hint(Bind::Slot7), "Menu");
    keys.profile.hotbar[3] = Some(Plan::Guard(Defense::Parry(0)));
    assert_eq!(keys.hint(Bind::Slot7), "4");
    assert!(keys.filtered().contains(&Bind::Slot7));
    keys.query = "force a success".into();
    assert_eq!(keys.filtered(), vec![Bind::Slot7]);
    assert!(maneuvers::entry(Plan::Hail(254)).is_none());
}
#[test]
fn expanded_tooltip_can_be_pinned_without_stealing_a_custom_chord() {
    let mut keys = Keys::preset(Set::New);
    keys.update_modifier(Dik::LMENU, true);
    assert_eq!(keys.lookup(Dik::T), Some(Bind::Examine));
    keys.assign(Bind::Camera, 1, code("ALT+T"));
    assert_eq!(keys.lookup(Dik::T), Some(Bind::Camera));
}
#[test]
fn remapped_directions_take_over_walking_and_mines_keeps_its_attacks() {
    use vtm_platform::input::{Injection, InputConfig};
    let mut keys = Keys::preset(Set::New);
    let mut input = Input::new(InputConfig {
        real_input: true,
        ..Default::default()
    });
    let mut hold = |dik| input.inject(Injection::Key { dik, down: true }, 1000);
    hold(Dik::W);
    hold(Dik::UP);
    hold(Dik::T);
    keys.assign(Bind::Forward, 0, code("CTRL+T"));
    assert!(keys.walk_bound());
    assert_eq!(keys.directions(&input, true, true), [0.; 2]);
    assert_eq!(keys.directions(&input, true, false), [1., 0.]);
    keys.update_modifier(Dik::LCONTROL, true);
    assert_eq!(keys.directions(&input, true, true), [1., 0.]);
    keys.quiet = true;
    assert_eq!(keys.directions(&input, true, true), [0.; 2]);
    let mines = Keys::preset(Set::Mines);
    assert!(!mines.walk_bound());
    assert_eq!(mines.lookup(Dik::A), Some(Bind::Slot1));
    assert_eq!(mines.directions(&input, true, true), [0.; 2]);
    assert_eq!(mines.directions(&input, true, false), [1., 0.]);
}
#[test]
fn reassign_chord_and_restore() {
    let mut keys = Keys::preset(Set::New);
    assert_eq!(keys.lookup(Dik::W), Some(Bind::Forward));
    keys.update_modifier(Dik::LSHIFT, true);
    assert_eq!(keys.lookup(Dik::SPACE), Some(Bind::Step));
    keys.assign(Bind::Focus, 1, code("SHIFT+SPACE"));
    assert_eq!(keys.lookup(Dik::SPACE), Some(Bind::Focus));
    assert_eq!(keys.name(Bind::Step), "");
    keys.update_modifier(Dik::LSHIFT, false);
    assert_eq!(keys.lookup(Dik::SPACE), Some(Bind::End));
    assert_eq!(keys.lookup(Dik::NUMPAD0), Some(Bind::Slot10));
}
#[test]
fn keys_that_follow_the_leader_do_not_name_one_hero() {
    for &b in Bind::ALL {
        let name = b.info().1;
        assert!(!name.contains("Christof"), "{b:?} {name}");
    }
}
#[test]
fn every_hint_names_the_key_that_is_set_for_details() {
    let hints = |g: &Gate| {
        let guide = g.keys.gestures().find(|v| v.1.starts_with("Click a power"));
        [
            g.loot_hint(&[(Item::Hewer, 1)]),
            g.training_hint(),
            guide.unwrap().2,
            g.blood_tip(vitae::Power::Hordes)[3].clone(),
        ]
    };
    let mut g = Gate::new(1, Campaign::default(), None);
    g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
    assert_eq!(
        hints(&g),
        [
            "Hover to compare. Hold Alt for stats.",
            "Hold Alt for costs and rewards",
            "Powers on yourself work at once. Hold Alt for the roll.",
            "0 / 4 raised here   ·   Alt shows targets",
        ]
    );
    g.listen(Bind::Labels, 0);
    g.capture_key(Dik::Z, true);
    assert_eq!(
        hints(&g),
        [
            "Hover to compare. Hold Z for stats.",
            "Hold Z for costs and rewards",
            "Powers on yourself work at once. Hold Z for the roll.",
            "0 / 4 raised here   ·   Z shows targets",
        ]
    );
    for (query, found) in [("hold z", 1), ("hold alt", 0)] {
        g.keys.query = query.into();
        assert_eq!(g.keys.gestures().count(), found, "{query}");
    }
}
#[test]
fn hints_leave_out_the_details_key_when_none_is_set() {
    let mut g = Gate::new(1, Campaign::default(), None);
    g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
    for col in 0..2 {
        g.listen(Bind::Labels, col);
        g.capture_key(Dik::BACK, true);
    }
    assert_eq!(g.loot_hint(&[(Item::Hewer, 1)]), "Hover to compare.");
    assert_eq!(g.training_hint(), "");
    assert_eq!(g.blood_tip(vitae::Power::Hordes)[3], "0 / 4 raised here");
    let mut guide = g.keys.gestures();
    assert!(guide.any(|v| v.2 == "Powers on yourself work at once."));
}
#[test]
fn belt_and_target_keys_are_named_after_what_they_do() {
    use Bind::*;
    let names = [Belt1, Belt2, Belt3, Previous, Next].map(|b| b.info().1);
    assert_eq!(
        names,
        [
            "Use the first belt item",
            "Use the second belt item",
            "Use the third belt item",
            "Previous foe",
            "Next foe"
        ]
    );
    assert!(Bind::ALL.iter().all(|b| !b.info().1.contains("portrait")));
}
#[test]
fn a_file_without_the_new_habits_asks_and_a_strange_one_keeps_the_rest() {
    let mut p = Profile::decode(br#"{"classic":true,"reaction":"Parry"}"#).unwrap();
    assert!(!p.never && p.usual == Reaction::Ask && p.reaction == Reaction::Parry);
    p = Profile::decode(br#"{"classic":true,"never":true,"usual":"Later"}"#).unwrap();
    assert!(p.classic && p.never && p.usual == Reaction::Ask);
}

/// A key shows what stands on it, and a letter means the key it stands on.
#[test]
fn the_keys_are_named_as_they_are_printed() {
    use crate::gate::ui::field::Code;
    use vtm_platform::input::printed;
    let names = |k: Dik| (label(u16::from(k.0) | CTRL), Code::of(k));
    assert_eq!(names(Dik::Z), ("Ctrl+Z".into(), Some(Code::Char('Z'))));
    // On other threads other tests read the same names, so only keys that
    // no text of theirs holds are changed here.
    printed::learn(|k| match k {
        Dik::BACKSLASH => Some('#'),
        Dik::SEMICOLON => Some('Ö'),
        _ => None,
    });
    let (hash, o) = (names(Dik::BACKSLASH), names(Dik::SEMICOLON));
    printed::learn(|_| None);
    assert_eq!(hash, ("Ctrl+#".into(), Some(Code::Char('#'))));
    assert_eq!(o, ("Ctrl+Ö".into(), Some(Code::Char('Ö'))));
    assert_eq!(names(Dik::SEMICOLON).0, "Ctrl+;");
    let plain = |k: Dik| label(u16::from(k.0));
    let shown = [Dik::KEY1, Dik::F12, Dik::UP, Dik::NUMPAD1, Dik::NUMPADENTER];
    assert_eq!(shown.map(plain), ["1", "F12", "Up", "Num 1", "Num Enter"]);
    let shown = [Dik::PRIOR, Dik::DELETE, Dik::LEFT, Dik::BACK, Dik::RCONTROL];
    assert_eq!(
        shown.map(plain),
        ["PgUp", "Del", "Left", "Backspace", "R Ctrl"]
    );
}
