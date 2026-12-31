//! From the dead foe to the merchant with the real hand: where found things
//! go, whose the coins are, and what the windows say about it.
use super::{crew::*, *};
use crate::gate::{
    Panel, Phase,
    acoustics::Line,
    inventory::{Item, Slot},
    transfer::Holder,
    ui::{
        sounds::Sound,
        spot::{self, List},
        tip::Row,
    },
};

/// The setting "Loot to the storage" is on.
fn storing(t: &mut Table) {
    t.g.settings.taste.to_storage = true;
}
fn stash(t: &Table, i: Item) -> u16 {
    t.g.campaign.count_in(Holder::Storage, i)
}

#[test]
fn loot_goes_to_the_storage_when_the_setting_says_so() {
    let mut t = table(Fill::Plain);
    storing(&mut t);
    let who = lead(&t.g);
    let i = chest(&mut t, &TEN);
    let had: Vec<_> = TEN
        .map(|(i, _)| (stash(&t, i), carried(&t.g, who, i)))
        .into();
    // One click, then the key for the rest.
    let saves = t.g.shelf.saves;
    let cell = found(&t)[0];
    // The tooltip names the click that is really needed.
    let tip = t.g.items_tip(cell, false).expect("a tooltip");
    let says = |r: &Row| matches!(r, Row::Key(k, does) if k == "Click" && does == "Take");
    assert!(tip.rows.iter().any(says), "{tip:?}");
    t.click(cell);
    t.wait(300);
    assert_eq!(t.g.sites[i].loot.len(), 9);
    t.key(Dik::SPACE);
    t.wait(300);
    // The word counts as the window did: nine stacks, not all their pieces.
    assert!(t.g.note.contains(": 9 items"), "{}", t.g.note);
    assert!(t.g.sites[i].loot.is_empty());
    assert_eq!(t.g.shelf.saves, saves + 2);
    for ((item, n), (kept, own)) in TEN.into_iter().zip(had) {
        // Coins are worth something only in the purse.
        let (a, b) = if item == Item::Silver { (0, n) } else { (n, 0) };
        assert_eq!(stash(&t, item), kept + a, "{item:?}");
        assert_eq!(carried(&t.g, who, item), own + b, "{item:?}");
    }
    // A pile on the floor goes there too, and undo lays it back.
    let feet = Holder::Ground(t.g.units[0].at);
    let kept = stash(&t, Item::Flask);
    t.g.campaign.bag.add(Item::Flask, 2);
    let two = [crate::gate::transfer::Pick::Kind(Item::Flask, 2)];
    let from = Holder::Person(who);
    t.g.campaign.move_items(&two, from, feet).expect("dropped");
    let list = [(feet, two[0])];
    t.g.take(&t.h, &list, t.g.loot_home()).expect("taken");
    assert_eq!(stash(&t, Item::Flask), kept + 2);
    t.g.undo(&t.h).expect("undone");
    assert_eq!(stash(&t, Item::Flask), kept);
}

/// Behind a large window the line above the bar cannot be read. The answer to
/// a click stands in the window then, once, and goes again.
#[test]
fn a_refusal_is_said_where_the_window_does_not_hide_it() {
    const WHY: &str = "Items can only be taken out in a haven.";
    // Only what is written at the lower edge of the window.
    fn said(t: &mut Table) -> usize {
        let all = crate::gate::ui::look::words::listen(|| t.frame());
        let [_, y, _, h] = t.g.ui.windows.place(STORAGE);
        let foot = [y + h - 50., y + h].map(|y| y * t.g.ui.unit.scale);
        let low = |s: &Rect| s[1] > foot[0] && s[1] + s[3] < foot[1];
        all.iter()
            .filter(|s| s.whole == WHY && low(&s.rect))
            .count()
    }
    let mut t = table(Fill::Plain);
    t.g.campaign.stash[Item::Flask as usize] = 1;
    open_storage(&mut t);
    let cell = stored(&t)[0];
    // The tooltip promises nothing that a double-click does not do.
    let tip = t.g.items_tip(cell, true).expect("a tooltip");
    assert!(tip.rows.contains(&Row::Reason(WHY.into())), "{tip:?}");
    assert!(!tip.rows.iter().any(|r| matches!(r, Row::Key(..))));
    assert_eq!(said(&mut t), 0);
    twice(&mut t, cell);
    // Without the tooltip, which says it as well. The line above the bar lies
    // behind the window: nothing of it is seen there.
    t.to([2., 2.]);
    t.wait(300);
    assert_eq!(said(&mut t), 1);
    t.wait(4500);
    assert_eq!(said(&mut t), 0);
}

/// What was said before a window opened does not lie on its buttons.
#[test]
fn an_older_word_does_not_cover_the_window() {
    const WORD: &str = "Choose a connected slope at least half a metre higher or lower.";
    let mut t = table(Fill::Plain);
    let seen = |t: &mut Table| {
        let all = crate::gate::ui::look::words::listen(|| t.frame());
        all.iter().any(|s| s.whole == WORD)
    };
    t.g.note = WORD.into();
    assert!(seen(&mut t) || seen(&mut t));
    open_storage(&mut t);
    assert!(!seen(&mut t));
    // Said in the storage, it does not wait in the bag that opens next, and
    // that whether Esc closed the storage before or not.
    for esc in [false, true] {
        let mut t = table(Fill::Plain);
        t.g.campaign.stash[Item::Flask as usize] = 1;
        open_storage(&mut t);
        let cell = stored(&t)[0];
        twice(&mut t, cell);
        assert!(!t.g.note.is_empty());
        let word = t.g.note.clone();
        t.to([2., 2.]);
        if esc {
            t.key(Dik::ESCAPE);
            t.wait(300);
        }
        t.key(Dik::I);
        t.wait(400);
        let all = crate::gate::ui::look::words::listen(|| t.frame());
        let place = t.g.ui.windows.place(Win::Character);
        let scale = t.g.ui.unit.scale;
        let foot = (place[1] + place[3] - 50.) * scale;
        let low = |s: &Rect| s[1] > foot && s[1] + s[3] < foot + 50. * scale;
        assert!(is_open(&t, Win::Character));
        assert!(
            !all.iter().any(|s| s.whole == word && low(&s.rect)),
            "{esc}"
        );
    }
}

/// Where nothing can be taken out, no row of the menu asks how many first.
#[test]
fn a_shut_storage_offers_no_way_out() {
    let mut t = table(Fill::Plain);
    t.g.campaign.stash[Item::Flask as usize] = 5;
    open_storage(&mut t);
    let shut = t.g.storage_shut().expect("not in a haven");
    let cell = stored(&t)[0];
    t.menu(cell);
    let picked = t.g.ui.picked.clone();
    let (_, rows) = t.g.items_menu(cell, &picked).expect("a menu");
    for word in ["Take", "Split", "Give to"] {
        let row = rows.iter().find(|r| r.text == word).expect(word);
        let why = row.off.as_deref().expect(word);
        assert_eq!(why, shut.trim_end_matches('.'), "{word}");
    }
}

/// Either way the menu offers the other place too.
#[test]
fn the_key_of_the_storage_says_what_it_needs() {
    let mut t = table(Fill::Plain);
    open_storage(&mut t);
    t.to([2., 2.]);
    t.wait(300);
    t.key(Dik::Z);
    t.wait(100);
    let words = crate::gate::ui::look::words::listen(|| t.frame());
    let said = |text: &str| words.iter().any(|w| w.whole == text);
    assert!(said("Select items in the bag first."), "{}", t.g.note);
    assert!(is_open(&t, STORAGE));
}
#[test]
fn the_menu_of_a_found_thing_offers_bag_and_storage() {
    let mut t = table(Fill::Plain);
    chest(&mut t, &[(Item::Flask, 1), (Item::Torch, 2)]);
    let who = lead(&t.g);
    let kept = stash(&t, Item::Flask) + stash(&t, Item::Torch);
    let cell = found(&t)[0];
    t.menu(cell);
    pick(&mut t, "To storage");
    t.wait(300);
    assert!(stash(&t, Item::Flask) + stash(&t, Item::Torch) > kept);
    storing(&mut t);
    let had = carried(&t.g, who, Item::Flask) + carried(&t.g, who, Item::Torch);
    let cell = found(&t)[0];
    t.menu(cell);
    pick(&mut t, &format!("To {}'s bag", who.name()));
    t.wait(300);
    let now = carried(&t.g, who, Item::Flask) + carried(&t.g, who, Item::Torch);
    assert!(now > had);
}

/// A single thing is picked up by walking to it: into the bag of the leader,
/// and it stays where it is when it is too heavy.
#[test]
fn a_single_thing_is_picked_up_at_once_and_never_put_away_in_secret() {
    let mut t = table(Fill::Plain);
    let who = lead(&t.g);
    let i = t.g.sites.len();
    sack(&mut t.g, 1, &[(Item::Mail, 1)]);
    let (had, kept) = (carried(&t.g, who, Item::Mail), stash(&t, Item::Mail));
    t.g.panel = Panel::Loot(i);
    t.g.pick_up(&t.h, i);
    assert_eq!(carried(&t.g, who, Item::Mail), had + 1);
    assert!(t.g.sites[i].used && t.g.panel == Panel::World);
    let i = t.g.sites.len();
    sack(&mut t.g, 2, &[(Item::Mail, 1)]);
    while t.g.campaign.room_for(who.into(), Item::Mail) > 0 {
        t.g.campaign.bag.add(Item::Mail, 1);
    }
    t.g.panel = Panel::Loot(i);
    t.g.sound.voices = Default::default();
    t.g.pick_up(&t.h, i);
    t.wait(300);
    assert!(!t.g.sites[i].used && is_open(&t, Win::Loot));
    assert_eq!(t.g.note, format!("{} cannot carry more.", who.name()));
    assert_eq!(t.g.sound.voices.waits(), Some(Line::Laden));
    assert_eq!(stash(&t, Item::Mail), kept);
    // With the setting on it goes to the storage, as said.
    storing(&mut t);
    t.g.pick_up(&t.h, i);
    assert_eq!(stash(&t, Item::Mail), kept + 1);
}

/// With one click everything goes that fits. Whoever has to leave the rest says so, and when
/// nothing went the click was refused as any other is.
#[test]
fn what_stays_of_everything_is_answered() {
    let mut t = table(Fill::Plain);
    let who = lead(&t.g);
    while t.g.campaign.room_for(who.into(), Item::Mail) > 0 {
        t.g.campaign.bag.add(Item::Mail, 1);
    }
    chest(&mut t, &[(Item::Silver, 5), (Item::Mail, 1)]);
    let full = format!("{} cannot carry more.", who.name());
    for went in [true, false] {
        t.g.sound.voices = Default::default();
        t.g.ui.sounds.log.clear();
        t.click(TAKE_ALL);
        t.wait(100);
        assert_eq!(t.g.note != full, went, "{}", t.g.note);
        assert!(t.g.note.ends_with(&full), "{}", t.g.note);
        assert_eq!(t.g.sound.voices.waits(), Some(Line::Laden));
        assert_eq!(t.g.ui.sounds.log.contains(&Sound::No), !went);
    }
}

/// Coins can be spent only from the bag of the leader, so all of them are
/// there: when taken, when another leads and when a shop opens.
#[test]
fn the_company_has_one_purse() {
    let mut t = table(Fill::Plain);
    let (first, second) = (lead(&t.g), friend(&t.g));
    let had = t.g.campaign.bag.wealth();
    chest(&mut t, &[(Item::Silver, 5), (Item::Gold, 1)]);
    t.g.take_all(&t.h, second).expect("taken");
    assert_eq!(t.g.campaign.bag.wealth(), had + 25);
    t.g.lead_from_afar(&t.h, second);
    assert_eq!(lead(&t.g), second);
    assert_eq!(t.g.campaign.bag.wealth(), had + 25);
    assert_eq!(carried(&t.g, first, Item::Silver), 0);
    if t.g.snapshot().valid() {
        assert_eq!(t.g.checkpoint.bag.wealth(), had + 25);
        assert_eq!(t.g.checkpoint.party.lead, second);
    }
}

/// What lies there is shown in a fight as well, with the reason for leaving
/// it there.
#[test]
fn a_fight_shows_the_loot_and_says_why_it_stays() {
    let mut t = table(Fill::Plain);
    t.g.phase = Phase::Player;
    let i = chest(&mut t, &TEN);
    let cells = found(&t);
    assert_eq!(cells.len(), TEN.len());
    t.click(cells[0]);
    assert_eq!(t.g.note, "Not during a fight.");
    t.menu(cells[1]);
    let why = t.g.ui.menu.as_ref().and_then(|m| m.lines(0)[0].off.clone());
    assert_eq!(why.as_deref(), Some("Not during a fight"));
    assert_eq!(t.g.sites[i].loot, TEN.to_vec());
}

/// Every name in a tooltip says what it does, how many stones of the colour
/// are worn, and what is worn already.
#[test]
fn a_tooltip_explains_the_names_in_it() {
    use crate::gate::inventory::Piece;
    let mut t = table(Fill::Plain);
    let who = lead(&t.g);
    let near = |mark| {
        let mut p = Piece::example(Item::Mail, mark, Item::Breaker);
        (p.slots, p.stones) = (2, [Some(Item::Breaker), Some(Item::Silence), None, None]);
        p
    };
    // Two finds of one make: the same power on both.
    let power = |p: &Piece| p.inscription().map(|r| r.gift.name());
    let first = (1..9999).map(near).find(|p| power(p).is_some());
    let first = first.expect("a piece with a power");
    let second = (first.mark + 1..99999).map(near);
    let second = { second }
        .find(|p| power(p) == power(&first))
        .expect("a twin");
    let name = power(&first).unwrap();
    let bag = &mut t.g.campaign.bag;
    let worn = bag.pieces.0.iter().any(|p| p.item == Item::Mail);
    assert!(!worn, "the scene has no worked mail");
    bag.add(Item::Mail, 2);
    bag.pieces.0.extend([first, second]);
    let said = |mark: u64, long| {
        let key = spot::Key::Exact(mark);
        let tip = t.g.thing_tip(Grid::Bag(who), key, long).expect("a tooltip");
        format!("{:?}", tip.rows)
    };
    let short = said(first.mark, false);
    for part in [
        "Silken garrotte: +2 heart, -1 body.",
        "Quiet cloister: ",
        &format!("{name}. "),
        "0 of 3 emeralds equipped",
        "0 of 3 sapphires equipped",
        "With 3: ",
    ] {
        assert!(short.contains(part), "{part} in {short}");
    }
    assert!(!short.contains("counts once"), "{short}");
    let long = said(first.mark, true);
    assert!(
        long.contains("With 5: ") && long.contains("of 5 colours"),
        "{long}"
    );
    // Once one of them is worn, both know about it.
    let list = &mut t.g.campaign.bag.pieces.0;
    list.iter_mut()
        .find(|p| p.mark == second.mark)
        .unwrap()
        .worn = true;
    let said = |mark: u64| {
        let tip = t.g.thing_tip(Grid::Bag(who), spot::Key::Exact(mark), false);
        format!("{:?}", tip.expect("a tooltip").rows)
    };
    let (other, own) = (said(first.mark), said(second.mark));
    let twice = format!("{name} is on {}'s {}", who.name(), Item::Mail.name());
    assert!(other.contains(&twice), "{twice} in {other}");
    assert!(!own.contains("counts once"), "{own}");
    assert!(own.contains("1 of 3 emeralds equipped"), "{own}");
}

/// The rules write short; a player reads words.
#[test]
fn no_shorthand_of_the_rules_reaches_the_player() {
    use crate::gate::{ui::windows::kinds::plain, wonders::Gift};
    assert_eq!(
        plain("+2d on the next hit, -1d after."),
        "+2 dice on the next hit, -1 die after."
    );
    assert_eq!(plain("Heal 1 ordinary HP"), "Heal 1 ordinary health");
    assert_eq!(plain("+1 block / -1 parry"), "+1 block, -1 parry");
    let gems = Item::ALL.iter().filter(|i| i.is_stone()).map(|i| i.note());
    for text in Gift::ALL.iter().map(|g| g.effect()).chain(gems) {
        let said = plain(text);
        let short = said.split([' ', ',', '.']).find(|w| {
            let dice = w
                .strip_suffix('d')
                .is_some_and(|n| n.ends_with(|c: char| c.is_ascii_digit()));
            dice || matches!(*w, "HP" | "WP" | "vs" | "/")
        });
        assert_eq!(short, None, "{said}");
    }
}

/// Where a list rests, every row in sight is whole: at the start, after the
/// wheel and at the end.
#[test]
fn no_list_rests_with_half_a_row() {
    fn full(t: &mut Table) {
        haven(&mut t.g);
        t.g.campaign.stash.fill(3);
        for i in Item::ALL.iter().copied().filter(|i| *i != Item::Silver) {
            t.g.campaign.bag.add(i, 1);
        }
    }
    fn halves(t: &Table) -> Vec<(Id, f32, f32)> {
        let cells = t.g.ui.spots.iter().filter_map(|s| match s.id {
            Id::Cell(grid, n) if n < crate::gate::ui::windows::VOID => Some((grid, s.id, s.rect)),
            _ => None,
        });
        let cells: Vec<_> = cells.collect();
        let whole = |grid| {
            let same = cells.iter().filter(|c| c.0 == grid).map(|c| c.2[3]);
            same.fold(0., f32::max)
        };
        let shop = t.g.story.shop.is_some();
        // The headings of the bags stand between the rows here, so the rows
        // cannot end at both edges at once.
        let headed = |grid| match grid {
            Grid::Found(_) => true,
            Grid::Bag(_) | Grid::Goods => shop,
            _ => false,
        };
        let mut cut: Vec<_> = { cells.iter() }
            .filter(|c| c.2[3] < whole(c.0) - 1.)
            .collect();
        // One row at one edge may be cut there, never one at both.
        let first: Vec<_> = { cut.iter() }
            .filter(|c| headed(c.0))
            .map(|c| (c.0, c.2[1]))
            .collect();
        cut.retain(|c| {
            let row = first.iter().find(|f| f.0 == c.0);
            row.is_none_or(|f| (f.1 - c.2[1]).abs() > 1.)
        });
        cut.iter().map(|c| (c.1, c.2[3], whole(c.0))).collect()
    }
    type Way = (&'static str, fn(&mut Table));
    let opens: [Way; 4] = [
        ("party", open_party),
        ("storage", open_storage),
        ("loot", |t| {
            let all: Vec<_> = Item::ALL.iter().map(|&i| (i, 1)).collect();
            chest(t, &all);
        }),
        ("trade", |t| {
            t.g.story.shop = Some(crate::gate::prague::Visit::Smith);
            t.wait(400);
        }),
    ];
    for (size, percent) in [
        ((1280, 720), 80),
        ((1280, 720), 100),
        ((1920, 1080), 100),
        ((1920, 1080), 150),
        ((2560, 1600), 200),
    ] {
        for (name, open) in opens {
            let mut t = Table::shaped("world", Fill::Plain, (size, percent), haven);
            full(&mut t);
            open(&mut t);
            t.wait(600);
            let at = format!("{name} at {size:?} {percent} %");
            assert_eq!(halves(&t), [], "{at}");
            let mut lists: Vec<Grid> =
                t.g.ui
                    .spots
                    .iter()
                    .filter_map(|s| match s.id {
                        Id::Cell(grid, _) => Some(grid),
                        _ => None,
                    })
                    .collect();
            lists.dedup();
            for steps in [1., 1., 2., 40., -1.] {
                for &grid in &lists {
                    let now = t.g.ui.wire.now;
                    t.g.ui.scrolls.wheel(Track::Grid(grid), steps, now);
                }
                t.wait(700);
                assert_eq!(halves(&t), [], "{at} after {steps} steps");
            }
        }
    }
}

/// A place whose name does not fit says it in the tooltip.
#[test]
fn the_heading_of_a_place_says_its_whole_name() {
    let mut t = table(Fill::Plain);
    chest(&mut t, &TEN);
    let head = t.g.ui.spots.iter().map(|s| s.id);
    let head = head
        .into_iter()
        .find(|id| matches!(id, Id::Cell(Grid::Found(_), n) if *n == u16::MAX));
    t.rest(head.expect("a heading"));
    let tip = t.g.with_ui(|ui, game| ui.tip(ui.wire.now, game));
    let tip = tip.expect("a tooltip").0;
    let i = t.g.sites.len() - 1;
    assert_eq!(tip.title.to_string(), t.g.sites[i].name);
    assert!(format!("{tip:?}").contains("10 items"), "{tip:?}");
}

/// A thing let go on another of the same bag changes places with it.
#[test]
fn two_things_of_a_bag_change_places() {
    let mut t = table(Fill::Plain);
    let who = lead(&t.g);
    for x in &TEN {
        t.g.campaign.bag.add(x.0, x.1);
    }
    open_party(&mut t);
    let bag = Grid::Bag(who);
    let mut order = t.g.items_order(bag);
    let mine = bag_of(&t, who);
    t.g.note.clear();
    let aim = t.middle(mine[4]);
    t.carry(mine[1], aim);
    t.release();
    t.wait(300);
    order.swap(1, 4);
    assert_eq!(t.g.items_order(bag), order);
    assert_eq!(t.g.campaign.tags.sort.name(), "By hand");
    assert_eq!(t.g.note, "");
}

/// Windows ask for the face of a member by name, the bar by the figure. Both
/// have to mean the one picture that is made.
#[test]
fn every_member_has_one_face_in_all_windows() {
    let t = table(Fill::Plain);
    let mut faces = 0;
    for u in &t.g.units {
        let Some(who) = u.person else { continue };
        assert_eq!(crate::gate::portrait::Face::from(who), u.portrait());
        faces += 1;
    }
    assert!(faces > 1);
}

/// Empty places never make a bag scroll, however low its window is.
#[test]
fn a_bag_scrolls_only_for_its_things() {
    for (size, percent) in [((1280, 720), 100), ((1280, 720), 150), ((1920, 1080), 200)] {
        let mut t = Table::shaped("world", Fill::Plain, (size, percent), calm);
        let who = lead(&t.g);
        t.key(Dik::I);
        t.wait(600);
        let bar = |t: &Table| {
            let track = Track::Grid(Grid::Bag(who));
            t.g.ui.spots.iter().any(|s| s.id == Id::Thumb(track))
        };
        assert!(!bar(&t), "{size:?} at {percent}: {}", bag_of(&t, who).len());
    }
}

/// What lies in a body is put on straight from there: one thing, one choice.
#[test]
fn a_thing_is_worn_from_the_body() {
    use crate::gate::transfer::Pick;
    let mut t = table(Fill::Plain);
    let who = lead(&t.g);
    let i = chest(&mut t, &[(Item::Boots, 1), (Item::Helm, 1)]);
    let bag = t.g.campaign.bag_of(who).unwrap();
    assert!(!bag.worn(Item::Boots));
    for (item, slot) in [(Item::Boots, Slot::Feet), (Item::Helm, Slot::Head)] {
        let had = carried(&t.g, who, item);
        let list = found(&t);
        let of = |t: &Table, id: &Id| match *id {
            Id::Cell(g, n) => t.g.items_order(g)[usize::from(n)] == spot::Key::Kind(item),
            _ => false,
        };
        let cell = list.into_iter().find(|id| of(&t, id)).expect("in the body");
        if item == Item::Boots {
            t.menu(cell);
            pick(&mut t, &format!("{} equips it", who.name()));
        } else {
            t.g.wear(&t.h, Holder::Site(i), Pick::Kind(item, 1), who, slot)
                .expect("worn");
        }
        t.wait(300);
        assert_eq!(carried(&t.g, who, item), had + 1);
        assert!(t.g.campaign.bag_of(who).unwrap().worn(item), "{item:?}");
        assert!(!t.g.sites[i].loot.iter().any(|l| l.0 == item));
    }
    assert!(!is_open(&t, LOOT), "nothing is left");
}

/// The list of a worn place ends with a whole line at every size, stops at one
/// when it is scrolled, and what is better in every way stands on top.
#[test]
fn the_list_of_a_place_shows_whole_lines_and_the_better_first() {
    let lines = |t: &Table| -> Vec<f32> {
        let rows = t.g.ui.spots.iter();
        let rows = rows.filter(|s| matches!(s.id, Id::Row(List::Fits, _)));
        rows.map(|s| s.rect[3]).collect()
    };
    for shape in [((1280, 720), 80), ((1920, 1080), 100), ((1920, 1080), 200)] {
        let mut t = Table::shaped("world", Fill::Full, shape, calm);
        let me = lead(&t.g);
        t.key(Dik::I);
        t.wait(400);
        t.click(Id::Worn(me, Slot::Main));
        t.wait(400);
        let all = t.g.wearable(me, Slot::Main);
        let better = |c: &crate::gate::transfer::Choice| {
            let mut by = c.change().filter(|c| c.0 != "Weight").peekable();
            c.reason.is_none() && by.peek().is_some() && by.all(|c| c.1 > 0.)
        };
        let marks: Vec<_> = all.iter().filter(|c| !c.on).map(better).collect();
        assert!(marks.is_sorted_by(|a, b| a >= b), "{marks:?}");
        assert!(marks[0]);
        for _ in 0..2 {
            let seen = lines(&t);
            let most = seen.iter().copied().fold(0., f32::max);
            assert!(
                seen.len() > 1 && seen.iter().all(|h| *h > most - 4.),
                "{shape:?} {seen:?}"
            );
            let mut rows = t.g.ui.spots.iter().map(|s| s.id);
            let row = rows.rfind(|id| matches!(id, Id::Row(List::Fits, _)));
            t.over(row.expect("a line"));
            t.wheel(-1.);
            t.wait(900);
        }
    }
}

/// What was dropped has a name and no lid, and no half name looks out from
/// under a window. Once taken it leaves nothing behind.
#[test]
fn the_name_of_what_was_dropped_is_whole_or_away() {
    let mut t = table(Fill::Plain);
    let name = |t: &mut Table| {
        let all = crate::gate::ui::look::words::listen(|| t.frame());
        let mut all = all.into_iter().map(|s| (s.whole, s.rect));
        // The heading in the window is another one.
        let page =
            t.g.ui
                .windows
                .open(LOOT)
                .then(|| t.g.ui.windows.place(LOOT));
        let scale = t.g.ui.unit.scale;
        all.find(|(s, r)| {
            s.starts_with("Dropped items")
                && page.is_none_or(|p| {
                    let [x, y] = [r[0] / scale - p[0], r[1] / scale - p[1]];
                    !(0. ..p[2]).contains(&x) || !(0. ..p[3]).contains(&y)
                })
        })
    };
    let me = lead(&t.g);
    let at = t.g.hero().at;
    t.g.campaign
        .bag_of_mut(me)
        .expect("a bag")
        .add(Item::Torch, 1);
    let one = [crate::gate::transfer::Pick::Kind(Item::Torch, 1)];
    let to = Holder::Ground(at);
    (t.g.transfer_batch(&t.h, &one, Holder::Person(me), to, true)).expect("dropped");
    t.wait(300);
    let site = (t.g.sites.iter())
        .position(|s| s.kind == crate::gate::SiteKind::Dropped)
        .expect("a pile");
    let Some((word, [x, y, w, h])) = name(&mut t) else {
        panic!("no name")
    };
    assert_eq!(word, "Dropped items");
    // A window over half of it.
    let scale = t.g.ui.unit.scale;
    open_site(&mut t, site);
    let [_, _, wide, high] = t.g.ui.windows.place(LOOT);
    let edge = (x + w / 2.) / scale;
    let left = if edge > wide { edge - wide } else { edge };
    let top = ((y + h / 2.) / scale - high / 2.).max(0.);
    t.g.ui.windows.put(LOOT, [left, top, wide, high]);
    t.wait(600);
    assert_eq!(name(&mut t), None);
    t.click(TAKE_ALL);
    t.wait(600);
    assert!(!is_open(&t, LOOT));
    assert_eq!(name(&mut t), None);
    assert!(t.g.names(&t.h).iter().all(|n| n.text != "Dropped items"));
}

/// Of a boss's three rewards one goes. Beside a chest they never keep the
/// rest of the things from being taken at once.
#[test]
fn a_reward_never_goes_with_everything_and_never_stops_it() {
    use crate::gate::ground::KEEP_ONE;
    let mut t = table(Fill::Plain);
    let i = t.g.sites.len() - 1;
    t.g.sites[i].loot = TEN.to_vec();
    let at = t.g.hero().at;
    assert!(t.g.lay_trophy(62, at, "the captain"));
    let mark = t.g.campaign.ground.last().expect("a pile").pieces.0[0].mark;
    t.g.shelf.offered.push(mark);
    let laid = |t: &Table| t.g.campaign.ground.iter().filter(|p| p.one).count();
    open_site(&mut t, i);
    assert_eq!(t.spot(TAKE_ALL).off, None);
    t.click(TAKE_ALL);
    t.wait(600);
    assert!(t.g.sites[i].loot.is_empty(), "{}", t.g.note);
    // The window stays for the choice, and says why the button is dead.
    assert_eq!(laid(&t), 1);
    assert!(is_open(&t, LOOT));
    assert_eq!(t.spot(TAKE_ALL).off.as_deref(), Some(KEEP_ONE));
    t.key(Dik::SPACE);
    assert_eq!(t.g.note, KEEP_ONE);
    assert_eq!(laid(&t), 1);
    let cell = found(&t)[0];
    t.click(cell);
    t.wait(600);
    assert_eq!(laid(&t), 0);
    assert!(!is_open(&t, LOOT));
}

/// While others act the right button on somebody opens nothing. It never falls
/// back to the menu of the old screen.
#[test]
fn the_right_button_never_opens_the_old_menu() {
    let mut t = Table::with("world fight", Fill::Plain, calm);
    t.g.phase = Phase::Enemy;
    t.frame();
    let who = |s: &spot::Spot| match s.id {
        Id::Act(a @ crate::gate::Action::Target(_)) => Some(Id::Act(a)),
        _ => None,
    };
    let mut all: Vec<_> = t.g.ui.spots.iter().filter_map(who).collect();
    all.dedup();
    assert!(!all.is_empty());
    for id in all {
        if shows(&t, id) {
            t.menu(id);
        }
        assert_eq!(t.g.panel, Panel::World, "{id:?}");
    }
}

/// Four rows in the hotbar: every window of things keeps out of them.
const FOUR: &[album::Shot] = &[
    ("four-bag", "world", Fill::Full, |t| {
        four(t);
        t.key(Dik::I);
    }),
    ("four-party", "world", Fill::Full, |t| {
        four(t);
        open_party(t);
    }),
    ("four-loot", "world", Fill::Plain, |t| {
        four(t);
        chest(t, &TEN);
    }),
    ("four-storage", "world", Fill::Full, |t| {
        four(t);
        t.g.campaign.stash.fill(3);
        open_storage(t);
    }),
    ("four-trade", "world", Fill::Full, |t| {
        four(t);
        trade::busy(t, crate::gate::prague::Visit::Smith);
    }),
];
/// Moments of the way that no other list of pictures has.
const MOMENTS: &[album::Shot] = &[
    ("moment-refused", "world", Fill::Full, |t| {
        calm(&mut t.g);
        t.g.campaign.stash.fill(3);
        open_storage(t);
        let cell = stored(t)[0];
        twice(t, cell);
        t.to([2., 2.]);
        t.wait(300);
    }),
    ("moment-floor", "world", Fill::Plain, |t| {
        calm(&mut t.g);
        for n in 0..4 {
            sack(&mut t.g, n, &TEN[usize::from(n)..usize::from(n) + 4]);
        }
        chest(t, &TEN);
    }),
    ("moment-face", "world", Fill::Plain, |t| {
        calm(&mut t.g);
        chest(t, &TEN);
        t.wait(300);
        let cell = found(t)[1];
        let face = Id::Button(Button::Other(6011));
        let aim = t.middle(face);
        t.carry(cell, aim);
        t.wait(300);
    }),
];
fn four(t: &mut Table) {
    calm(&mut t.g);
    t.g.settings.rows = 4;
    t.wait(100);
    assert_eq!(t.g.bar_sight().rows, 4);
}
#[test]
fn four_rows_leave_every_window_whole() {
    album::fits(FOUR, &[]);
}
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_SHOTS"]
fn shots() {
    album::album(FOUR);
    album::album(MOMENTS);
}
