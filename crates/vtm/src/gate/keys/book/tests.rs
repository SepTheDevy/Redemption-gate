use super::super::super::{saver, ui::settings::tests::*};
use super::*;

fn press(g: &mut Gate, b: Bind, col: usize, k: Dik) -> Press {
    g.listen(b, col);
    assert_eq!(g.try_key(k, false), None, "only the press counts");
    g.try_key(k, true).unwrap()
}
fn name(g: &Gate, b: Bind) -> [String; 2] {
    g.keys.line(b).keys
}
fn reload(dir: &std::path::Path) -> Vec<[u16; 2]> {
    saver::flush();
    Keys::from_dir(Some(dir)).bindings
}

#[test]
fn a_key_in_use_waits_for_the_player_and_both_answers_work() {
    let f = Folder::new();
    let mut g = game(&f.0);
    let start = g.keys.bindings.clone();
    let Press::Clash(clash) = press(&mut g, Bind::Journal, 0, Dik::I) else {
        panic!("I opens the inventory")
    };
    assert_eq!(clash.owner, Bind::Inventory);
    assert_eq!(clash.text(&g.keys), "I belongs to Bag.");
    assert!(g.keys.bindings == start, "nothing moved yet");

    g.settle_key(clash, Settle::Swap);
    assert_eq!(name(&g, Bind::Journal)[0], "I");
    assert_eq!(name(&g, Bind::Inventory)[0], "J");
    assert!(reload(&f.0) == g.keys.bindings);
    assert!(g.keys.gaps().is_empty());
    assert!(g.undo_keys() && g.keys.bindings == start);
    assert!(reload(&f.0) == start && !g.undo_keys());

    g.settle_key(clash, Settle::Take);
    assert_eq!(name(&g, Bind::Inventory)[0], "");
    let gaps = g.keys.gaps();
    assert_eq!(gaps.len(), 1);
    assert_eq!(
        (gaps[0].bind, gaps[0].offer.as_str()),
        (Bind::Inventory, "Ctrl+I")
    );
    g.fill_gap(&gaps[0]);
    assert_eq!(name(&g, Bind::Inventory)[0], "Ctrl+I");
    assert!(g.keys.gaps().is_empty() && reload(&f.0) == g.keys.bindings);
}

#[test]
fn escape_and_the_keys_of_the_system_stay_free() {
    let f = Folder::new();
    let mut g = game(&f.0);
    let start = g.keys.bindings.clone();
    assert_eq!(press(&mut g, Bind::Keys, 0, Dik::ESCAPE), Press::Cancelled);
    g.keys.modifiers = CTRL;
    assert_eq!(press(&mut g, Bind::Keys, 0, Dik::ESCAPE), Press::Cancelled);
    g.keys.modifiers = ALT;
    assert_eq!(press(&mut g, Bind::Keys, 0, Dik::F4), Press::Reserved);
    g.keys.modifiers = 0;
    assert_eq!(press(&mut g, Bind::Keys, 0, Dik::LWIN), Press::Reserved);
    assert!(g.keys.bindings == start);
    // The page of the keys without its key: Esc still leads there.
    assert_eq!(press(&mut g, Bind::Keys, 0, Dik::BACK), Press::Cleared);
    for set in Set::ALL {
        g.use_set(set);
        assert!(matches!(g.bound_key(Dik::ESCAPE), Some(Action::Close)));
    }
}

#[test]
fn a_held_modifier_waits_and_a_lone_one_counts() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.listen(Bind::Journal, 1);
    assert_eq!(g.try_key(Dik::LCONTROL, true), None);
    g.keys.modifiers = CTRL;
    assert_eq!(g.try_key(Dik::Q, true), Some(Press::Given));
    assert_eq!(name(&g, Bind::Journal), ["J", "Ctrl+Q"]);
    g.keys.modifiers = 0;
    // The same command may move its own key.
    assert_eq!(press(&mut g, Bind::Journal, 1, Dik::J), Press::Given);
    assert_eq!(name(&g, Bind::Journal), ["", "J"]);
}

#[test]
fn search_finds_names_sections_keys_and_gestures() {
    let k = Keys::from_dir(None);
    let find = |q: &str| -> Vec<_> { k.book(q).iter().map(|l| l.bind).collect() };
    assert_eq!(find("i"), [Bind::Inventory]);
    assert_eq!(find("quick save"), [Bind::QuickSave]);
    assert_eq!(find("storage panels"), [Bind::Camp]);
    assert_eq!(find("f8"), [Bind::QuickLoad]);
    assert!(find("no such thing").is_empty());
    let all = find("");
    assert_eq!(all.len(), Bind::ALL.len() - WAITING.len());
    assert_eq!(k.mouse_book("").len(), MOUSE.len());
    assert!((k.mouse_book("portrait party").iter()).any(|g| g.1 == "Click a portrait"));
}

#[test]
fn the_new_page_uses_short_words_and_still_finds_the_old_ones() {
    let mut k = Keys::from_dir(None);
    k.places = true;
    for l in k.book("") {
        assert!(l.name.chars().count() <= 20, "{}", l.name);
        assert!(!l.name.contains('/'), "{}", l.name);
    }
    let first = |q: &str| k.book(q).first().map(|l| l.bind);
    for (words, bind) in [
        ("toggle melee", Bind::Swap),
        ("change weapon", Bind::Swap),
        ("inventory", Bind::Inventory),
        ("spellbook", Bind::Powers),
        ("stealth crouch", Bind::Sneak),
        ("split group", Bind::Party),
    ] {
        assert_eq!(first(words), Some(bind), "{words}");
    }
    for (_, how, what) in MOUSE {
        assert!(how.len() <= 24 && what.len() <= 36, "{how}: {what}");
        assert!(what.ends_with('.') && !how.ends_with('.'), "{how}");
    }
    // The old page keeps its names.
    k.places = false;
    assert_eq!(k.description(Bind::Swap), "Toggle melee / ranged");
}

#[test]
fn each_set_comes_back_whole_and_can_be_undone() {
    let f = Folder::new();
    let mut g = game(&f.0);
    press(&mut g, Bind::Sneak, 0, Dik::F6);
    g.set_answer(Habit::Auto(Reaction::Dodge));
    let own = g.keys.bindings.clone();
    let line = g.keys.line(Bind::Sneak);
    assert!(line.changed && line.start[0] == "C");
    g.use_set(Set::Classic);
    assert!(g.keys.bindings == Set::Classic.bindings());
    assert!(g.keys.book("").iter().all(|l| !l.changed));
    g.set_answer(Habit::Auto(Reaction::Block));
    assert!(g.undo_keys() && g.keys.bindings == own && g.keys.set() == Set::New);
    assert_eq!(g.keys.reaction(), Reaction::Block);
    assert!(reload(&f.0) == own);
    g.reset_key(Bind::Sneak);
    assert!(!g.keys.line(Bind::Sneak).changed);
    assert!(reload(&f.0) == Set::New.bindings());
}

#[test]
fn undo_keeps_a_slot_that_was_filled_since() {
    let f = Folder::new();
    let mut g = game(&f.0);
    let plan = Some(Plan::Series(crate::gate::series::Series::default()));
    press(&mut g, Bind::Sneak, 0, Dik::F6);
    g.set_slot(0, plan);
    assert!(g.undo_keys() && g.keys.old_slots()[0] == plan);
    // A set empties the slots, and its undo fills them again.
    g.use_set(Set::Classic);
    assert_eq!(g.keys.old_slots()[0], None);
    assert!(g.undo_keys() && g.keys.old_slots()[0] == plan);
}

#[test]
fn an_offered_key_reaches_the_game() {
    let f = Folder::new();
    let mut g = game(&f.0);
    g.use_set(Set::Classic);
    // Every plain key of the set gets another command.
    let all = Bind::ALL.iter().filter(|b| !WAITING.contains(b));
    for &b in all {
        g.keys.bindings[b as usize] = [0; 2];
    }
    for gap in g.keys.gaps() {
        let (k, held) = (Dik((gap.key & 255) as _), gap.key & !255);
        assert!(!reserved(k, gap.key), "{}", gap.offer);
        assert!(held == 0 || !modifier(k), "{}", gap.offer);
    }
    for key in ["ALT+TAB", "ALT+SPACE"] {
        let key = code(key);
        assert!(reserved(Dik(key as u8 as _), key));
    }
}

/// The page does not show this command, so the player could not follow a question about it.
#[test]
fn a_command_without_a_function_does_not_hold_its_key() {
    let f = Folder::new();
    let mut g = game(&f.0);
    assert_eq!(name(&g, Bind::Hurry)[0], "H");
    assert_eq!(press(&mut g, Bind::Journal, 1, Dik::H), Press::Given);
    assert_eq!(name(&g, Bind::Journal), ["J", "H"]);
    assert_eq!(name(&g, Bind::Hurry)[0], "");
}
