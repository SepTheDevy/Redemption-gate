//! The three outfits beside the figure with the real hand.
use super::*;
use crate::gate::{
    transfer::{OUTFITS, Outfit, Part, Pick},
    ui::{tip::Tip, windows::parts::character::bag::outfits::id as medal},
};

fn worn(t: &Table) -> Outfit {
    Outfit::of(t.g.campaign.bag_of(shown(t)).expect("in the party"))
}
fn kept(t: &Table, n: usize) -> Option<Outfit> {
    t.g.campaign.wardrobe.get(shown(t), n).cloned()
}
fn tip(t: &mut Table, id: Id) -> Tip {
    t.to([2., 2.]);
    t.wait(100);
    t.rest(id);
    let tip =
        t.g.with_ui(|ui, game| ui.tip(ui.wire.now, game).map(|t| t.0));
    tip.expect("a tooltip")
}
/// What it says of the buttons of the mouse.
fn keys(tip: &Tip) -> Vec<(&str, &str)> {
    fn key(r: &Row) -> Option<(&str, &str)> {
        match r {
            Row::Key(k, does) => Some((k, does)),
            _ => None,
        }
    }
    tip.rows.iter().filter_map(key).collect()
}
fn reasons(tip: &Tip) -> Vec<&str> {
    fn why(r: &Row) -> Option<&str> {
        match r {
            Row::Reason(why) => Some(why),
            _ => None,
        }
    }
    tip.rows.iter().filter_map(why).collect()
}
/// What the open menu offers, and why it does not.
fn offers(t: &Table) -> Vec<(String, Option<String>)> {
    let menu = t.g.ui.menu.as_ref().expect("a menu");
    let row = |r: &crate::gate::ui::menu::Line| (r.text.clone(), r.off.clone());
    menu.rows.iter().map(row).collect()
}
fn twice(t: &mut Table, id: Id) {
    t.over(id);
    t.push(LEFT);
    t.push(LEFT);
    t.wait(DOUBLE as u32 + FRAME);
}
/// Everything of one of the parts of an outfit goes from one place to another.
fn carry(t: &mut Table, x: Part, from: Holder, to: Holder) {
    let what = match x.mark {
        0 => Pick::Kind(x.item, 1),
        mark => Pick::Exact(mark),
    };
    let c = &mut t.g.campaign;
    c.move_items(&[what], from, to).expect("moved");
    t.frame();
}
/// He takes another weapon and puts his neckwear away, if he has some.
fn change(t: &mut Table) {
    let blade = weapon(t);
    twice(t, blade);
    if on(t, shown(t), Slot::Neck).is_some() {
        let neck = place(t, Slot::Neck);
        twice(t, neck);
    }
}
/// The first outfit is what he had on, the second is what he has on now.
fn two(t: &mut Table) -> [Outfit; 2] {
    t.click(medal(0));
    let first = worn(t);
    change(t);
    let second = worn(t);
    assert_ne!(first, second, "{}", t.g.note);
    t.click(medal(1));
    assert_eq!(kept(t, 0).as_ref(), Some(&first));
    assert_eq!(kept(t, 1).as_ref(), Some(&second));
    [first, second]
}

#[test]
fn a_click_keeps_an_outfit_and_puts_it_on_again() {
    let mut t = world(Fill::Full, |_| {});
    let who = lead(&t).name();
    let empty = tip(&mut t, medal(0));
    assert_eq!((&*empty.title, &*empty.kind), ("Outfit I", "Empty"));
    assert_eq!(keys(&empty), [("Click", "Save what is worn")]);
    let saves = t.g.shelf.saves;
    t.click(medal(0));
    assert_eq!(t.g.note, format!("{who}   /   Outfit I saved"));
    assert_eq!(t.g.shelf.saves, saves + 1);
    let now = tip(&mut t, medal(0));
    assert_eq!(&*now.kind, "Worn now");
    assert_eq!(keys(&now), [("Right-click", "Menu")]);

    let [first, second] = two(&mut t);
    let saves = t.g.shelf.saves;
    t.click(medal(0));
    assert_eq!(worn(&t), first, "{}", t.g.note);
    assert_eq!(t.g.note, format!("{who}   /   Outfit I"));
    assert_eq!(t.g.shelf.saves, saves + 1, "one save for all of it");
    t.g.undo(&t.h).expect("one step takes it back");
    t.frame();
    assert_eq!(worn(&t), second);
    // A double click is one order and no second one.
    let saves = t.g.shelf.saves;
    twice(&mut t, medal(0));
    assert_eq!(worn(&t), first, "{}", t.g.note);
    assert_eq!(t.g.note, format!("{who}   /   Outfit I"));
    assert_eq!(t.g.shelf.saves, saves + 1);
    // What is worn already costs nothing.
    t.click(medal(0));
    assert_eq!(t.g.note, format!("{who} is wearing it already."));
    assert_eq!(t.g.shelf.saves, saves + 1);
}

#[test]
fn the_right_button_saves_over_an_outfit_and_clears_it() {
    let mut t = world(Fill::Full, |_| {});
    // A menu writes its reasons without the full stop.
    let there = Some("It is worn now".to_owned());
    let line = |text: &str, off: &Option<String>| (text.to_owned(), off.clone());
    t.menu(medal(2));
    assert_eq!(offers(&t), [line("Save what is worn", &None)]);
    choose(&mut t, "Save what is worn", None);
    let first = worn(&t);
    assert_eq!(kept(&t, 2).as_ref(), Some(&first), "{}", t.g.note);
    t.menu(medal(2));
    let all = [
        line("Put on", &there),
        line("Save what is worn", &there),
        line("Clear", &None),
    ];
    assert_eq!(offers(&t), all);
    t.key(Dik::ESCAPE);
    t.frame();
    assert!(is_open(&t) && t.g.ui.menu.is_none(), "Esc: first the menu");

    change(&mut t);
    let second = worn(&t);
    t.menu(medal(2));
    assert!(offers(&t).iter().all(|(_, off)| off.is_none()));
    choose(&mut t, "Save what is worn", None);
    assert_eq!(kept(&t, 2).as_ref(), Some(&second), "{}", t.g.note);
    t.menu(medal(2));
    choose(&mut t, "Clear", None);
    assert_eq!(kept(&t, 2), None, "{}", t.g.note);
    assert_eq!(worn(&t), second, "nothing is taken off");
    assert_eq!(&*tip(&mut t, medal(2)).kind, "Empty");
}

/// The numbers beside the figure change while the pointer rests on an outfit.
/// They are what the numbers are once it is on.
#[test]
fn an_outfit_shows_what_it_does_before_it_goes_on() {
    let mut t = world(Fill::Full, |_| {});
    two(&mut t);
    // The first loses the coat, so that the soak has to change too.
    let coat = on(&t, lead(&t), Slot::Body).expect("he wears a coat");
    let body = place(&t, Slot::Body);
    twice(&mut t, body);
    assert_ne!(on(&t, lead(&t), Slot::Body), Some(coat), "{}", t.g.note);
    let off = worn(&t);
    t.menu(medal(2));
    choose(&mut t, "Save what is worn", None);
    t.click(medal(0));
    t.to([2., 2.]);
    t.wait(300);
    let before = line(&mut t, "Soak");
    assert_eq!(before.len(), 1, "{before:?}");
    let bare = worn(&t);
    t.over(medal(2));
    t.wait(100);
    let both = line(&mut t, "Soak");
    assert_eq!(both.len(), 2, "the old number and the new one: {both:?}");
    // While two numbers stand there the unit is left out.
    let same = |line: &[String], n: &String| line[0].starts_with(&format!("{n} "));
    assert!(same(&before, &both[0]), "{before:?} {both:?}");
    assert_eq!(worn(&t), bare, "nothing has moved");
    t.click(medal(2));
    assert_eq!(worn(&t), off, "{}", t.g.note);
    t.to([2., 2.]);
    t.wait(300);
    let after = line(&mut t, "Soak");
    assert!(same(&after, &both[1]), "promised {both:?}, got {after:?}");
}

#[test]
fn an_outfit_says_what_it_needs_and_where_it_is() {
    let mut t = crew::at_haven(Fill::Plain);
    opened(&mut t);
    let me = lead(&t);
    let [first, _] = two(&mut t);
    let old = first.at(Slot::Main).expect("he held a weapon");
    let (mine, his) = (Holder::Person(me), Holder::Person(Person::Wilhem));
    let name = old.item.name();
    let texts = |tip: &Tip| -> Vec<String> {
        let text = |r: &Row| match r {
            Row::Text(text) => Some(text.clone()),
            _ => None,
        };
        tip.rows.iter().filter_map(text).collect()
    };
    carry(&mut t, old, mine, his);
    let says = tip(&mut t, medal(0));
    assert!(
        texts(&says).contains(&format!("From Wilhem: {name}")),
        "{says:?}"
    );
    carry(&mut t, old, his, Holder::Storage);
    let says = tip(&mut t, medal(0));
    let from = format!("From the storage: {name}");
    assert!(texts(&says).contains(&from), "{says:?}");
    t.click(medal(0));
    assert_eq!(worn(&t), first, "{}", t.g.note);

    // Away from the haven the same outfit misses it.
    t.click(medal(1));
    carry(&mut t, old, mine, Holder::Storage);
    t.g.campaign.journey.room = crate::gate::prague::Room::Place(9);
    t.frame();
    let says = tip(&mut t, medal(0));
    let why = format!("{name}: It is in the storage.");
    assert_eq!(&*says.kind, "1 item is missing");
    assert_eq!(reasons(&says), [&*why]);
    assert_eq!(keys(&says)[0], ("Click", "Put on"));
    t.click(medal(0));
    assert!(t.g.note.contains(&why), "{}", t.g.note);
    let but = worn(&t);
    assert_ne!(but, first);
    let rest = |o: &Outfit| Slot::ALL.map(|s| o.at(s).filter(|x| *x != old));
    assert_eq!(rest(&but)[..4], rest(&first)[..4], "the rest is on");
}

#[test]
fn an_outfit_waits_for_the_end_of_a_fight() {
    let mut t = Table::with("world fight", Fill::Full, prepared);
    opened(&mut t);
    let before = worn(&t);
    let saves = t.g.shelf.saves;
    for n in 0..OUTFITS {
        assert!(reasons(&tip(&mut t, medal(n))).contains(&FIGHT), "{n}");
        t.click(medal(n));
        assert_eq!(t.g.note, FIGHT);
        t.menu(medal(n));
        for (text, off) in offers(&t) {
            assert_eq!(off.as_deref(), FIGHT.strip_suffix('.'), "{n}: {text}");
        }
        t.key(Dik::ESCAPE);
        t.frame();
    }
    assert_eq!(worn(&t), before);
    assert_eq!(t.g.shelf.saves, saves);
    assert_eq!(kept(&t, 2), None);
}
const FIGHT: &str = "Not during a fight.";
/// Two outfits from before the fight: what is worn, and that without a weapon.
fn prepared(g: &mut Gate) {
    let (me, phase) = (g.campaign.party.lead, g.phase);
    g.phase = Phase::Explore;
    g.keep_outfit(me, 1).expect("kept");
    let bag = g.campaign.bag.clone();
    g.campaign.take_off_for(me, Slot::Main).expect("put away");
    g.keep_outfit(me, 0).expect("kept");
    g.campaign.bag = bag;
    g.phase = phase;
}

// --- the pictures ---------------------------------------------------------------
const SHOTS: &[Shot] = &[
    ("bag-outfit", "world", Fill::Full, |t| {
        opened(t);
        two(t);
        t.rest(medal(0));
    }),
    ("bag-outfit-few", "world", Fill::Plain, |t| {
        opened(t);
        t.click(medal(0));
        t.to([2., 2.]);
    }),
    ("bag-outfit-menu", "world", Fill::Full, |t| {
        opened(t);
        two(t);
        t.menu(medal(0));
    }),
    ("bag-outfit-lack", "world", Fill::Full, |t| {
        opened(t);
        let [first, _] = two(t);
        let me = Holder::Person(lead(t));
        for slot in [Slot::Main, Slot::Neck] {
            if let Some(x) = first.at(slot) {
                carry(t, x, me, Holder::Storage);
            }
        }
        t.rest(medal(0));
    }),
    ("bag-outfit-fight", "world fight", Fill::Full, |t| {
        opened(t);
        t.rest(medal(1));
    }),
];
#[test]
fn everything_fits() {
    fits(SHOTS, &[]);
}
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album(SHOTS);
}
