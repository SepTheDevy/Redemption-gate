//! What the places around the bar say and mean, at the moments that matter.
use super::super::screen::place::LogSize;
use super::{super::*, *};
use crate::gate::{
    Action, Attack, FireMode, Gate, Gun, HERO, Item, Lasts, Panel, Phase, Plan, Site, SiteKind,
    discipline::{Gift, Spell},
    keys::{Bind, Habit, Reaction},
    prague::Visit,
    tactics::Follow,
    turns::Maneuver as _,
    ui::check::stage::{self, Fill},
};
use crate::live::Handle;
use gesture::{Kind, Mods, Touch};
use line::plain;
use menu::Does;
use spot::Id;
use tip::{Cost, Row as Say};
use vtm_platform::input::Dik;

fn open(name: &str, fill: Fill) -> (Gate, Handle) {
    let window = stage::WINDOWS.iter().find(|w| w.0 == name).unwrap().1;
    let (mut g, h) = stage::open(window, (1920, 1080), fill);
    g.keys.places = true;
    (g, h)
}
fn fight() -> (Gate, Handle) {
    open("world fight", Fill::Plain)
}
fn on(kind: Kind, id: Id) -> Touch {
    Touch {
        kind,
        id,
        at: [0.; 2],
        mods: Mods::default(),
    }
}
fn click(id: Id) -> Touch {
    on(Kind::Click(1), id)
}
fn act(does: Option<Does>) -> Option<Action> {
    match does {
        Some(Does::Act(a)) => Some(a),
        _ => None,
    }
}
fn smg(g: &mut Gate) {
    let b = &mut g.campaign.bag;
    b.add(Item::Smg, 1);
    b.add(Item::Nine, 48);
    b.equip(Item::Smg);
    b.reload(Gun::Smg);
    b.ranged = true;
}

#[test]
fn nobody_there_is_no_mistake() {
    let (mut g, _h) = fight();
    g.units.clear();
    let mut s = State::default();
    assert!(portrait::view(&g, &s).face.is_none());
    assert!(cost::view(&g, &s).parts.is_empty());
    assert_eq!(line::view(&g, &s).text, "");
    assert!(choice::view(&g, &s).is_none());
    let (a, c) = (arms::view(&g, &s), close::view(&g, &s));
    for id in [
        arms::MELEE,
        arms::RANGED,
        arms::CHANGE,
        close::ID,
        close::SIDE,
    ] {
        assert_eq!(act(arms::touch(&a, &mut s, &click(id))), None);
        assert_eq!(act(close::touch(&c, &mut s, &click(id))), None);
    }
}

#[test]
fn portrait_tells_health_blood_and_states() {
    let (mut g, _h) = fight();
    let mut s = State::default();
    let whole = portrait::view(&g, &s);
    assert_eq!(whole.veil(), 0.);
    g.units[HERO].f.wounds = 3;
    g.campaign.infected = true;
    let v = portrait::view(&g, &s);
    assert_eq!(v.health + 3, v.most);
    assert!(v.veil() > 0. && v.count().starts_with(&v.health.to_string()));
    assert_eq!(v.marks[0].title, "Fever");
    let tip = portrait::tip(&g, &v, portrait::mark(0)).unwrap();
    assert_eq!(tip.title, "Fever");
    let went = portrait::touch(&v, &mut s, &click(portrait::ID));
    assert!(matches!(
        act(went),
        Some(Action::Open(crate::gate::Panel::Sheet))
    ));
    // Blood is spent here, and what is refused says why in the words of the rule.
    if v.blood.is_some() {
        let (_, rows) = portrait::menu(&g, &v, portrait::ID).unwrap();
        for l in &rows {
            if let Some(Does::Act(Action::Blood(p))) = l.does {
                assert_eq!(l.off, g.blood_reason(p).map(plain));
            }
        }
        assert!(rows.iter().any(|l| l.text == "Character"));
    }
}

#[test]
fn more_states_than_places_are_counted_in_the_last() {
    let (g, _h) = fight();
    let mut v = portrait::view(&g, &State::default());
    v.marks = (0..8)
        .map(|n| portrait::Mark {
            icon: "AtrophyIcon",
            title: format!("State {n}"),
            text: "Text.".into(),
            live: true,
            rank: 0,
            lasts: if n == 0 { Lasts::Fight } else { Lasts::Next },
        })
        .collect();
    // One alone keeps its words and its time apart, a row holds both.
    let tip = portrait::tip(&g, &v, portrait::mark(0)).unwrap();
    assert_eq!(tip.foot, "Lasts until the fight ends.");
    let tip = portrait::tip(&g, &v, portrait::mark(portrait::MARKS - 1)).unwrap();
    assert_eq!(tip.title, "4 more");
    assert_eq!(tip.rows.len(), 4);
    let row = "State 4: Text. Lasts for the next round.";
    assert!(
        matches!(&tip.rows[0], Say::Text(t) if t == row),
        "{:?}",
        tip.rows
    );
}

/// Everything that is off says exactly what the action itself would answer.
#[test]
fn reasons_are_those_of_the_rules() {
    for name in ["world", "world fight", "world reaction"] {
        for fill in [Fill::Plain, Fill::Full] {
            for spent in [false, true] {
                let (mut g, _h) = open(name, fill);
                g.units[HERO].acted = spent;
                let s = State::default();
                let a = arms::view(&g, &s);
                let hands = [&a.melee, &a.ranged].map(|h| (h.act, &h.off));
                let knobs = [&a.change, &a.sheathe, &a.off].map(|k| (k.act, &k.off));
                for (act, off) in hands.into_iter().chain(knobs) {
                    let act = act.unwrap();
                    let real = (!g.usable(act)).then(|| plain(&g.reason(act)));
                    assert_eq!(*off, real, "{name} {act:?}");
                    assert!(off.as_ref().is_none_or(|t| !t.is_empty()));
                }
                if let Some(c) = choice::view(&g, &s) {
                    for r in c.rows.iter().filter(|r| r.off.is_some()) {
                        let real = plain(&g.reason(r.act));
                        assert_eq!(r.off.as_ref(), Some(&real), "{name} {}", r.name);
                    }
                }
            }
        }
    }
}

#[test]
fn both_weapon_places_swap_and_attack() {
    let (mut g, _h) = fight();
    let mut s = State::default();
    smg(&mut g);
    let v = arms::view(&g, &s);
    assert!(v.ranged.held && !v.melee.held);
    assert!(v.ranged.shots > Some(0) && v.ranged.spare.is_some());
    let took = act(arms::touch(&v, &mut s, &click(arms::RANGED)));
    assert!(matches!(took, Some(Action::Select(k)) if k == g.primary()));
    let took = act(arms::touch(&v, &mut s, &click(arms::MELEE)));
    assert!(matches!(took, Some(Action::Plan(Plan::Swap))));
    // The second click of a double click does not swap back.
    let twice = on(Kind::Click(2), arms::MELEE);
    assert_eq!(act(arms::touch(&v, &mut s, &twice)), None);
}

#[test]
fn shield_goes_round_and_never_takes_the_hit_at_once() {
    let (mut g, h) = fight();
    let mut s = State::default();
    let mut seen = vec![];
    for _ in 0..4 {
        let v = arms::view(&g, &s);
        seen.push(v.guard.state);
        let does = act(arms::touch(&v, &mut s, &click(arms::GUARD))).unwrap();
        g.act(&h, does);
    }
    use arms::Shield::{Ask, Auto, Never};
    assert_eq!(seen, [Ask, Auto, Never, Ask]);
    let v = arms::view(&g, &s);
    let page = act(arms::touch(&v, &mut s, &on(Kind::Menu, arms::GUARD)));
    assert!(matches!(
        page,
        Some(Action::Open(crate::gate::Panel::Maneuvers(1)))
    ));

    // Without the new screen the old cycle stays.
    g.keys.places = false;
    g.choose_habit(Habit::Ask);
    g.act(&h, Action::ReactionMode);
    assert_eq!(g.keys.reaction(), Reaction::Parry);
}

#[test]
fn costs_light_up_and_what_lacks_is_said() {
    let (mut g, _h) = fight();
    let s = State {
        wants: vec![Cost::Action(1), Cost::Move(900.), Cost::Will(1)],
        ..State::default()
    };
    let v = cost::view(&g, &s);
    let want = |t| v.part(t).unwrap().want;
    assert_eq!(want(Toll::Action), cost::Want::Enough(1.));
    assert_eq!(want(Toll::Move), cost::Want::Short(900.));
    if let Some(b) = v.part(Toll::Blood) {
        assert_eq!(b.want, cost::Want::No);
        let left = g.campaign.vitae().unwrap().allowance();
        assert_eq!(b.note, format!("{left} this turn"));
    }
    g.campaign.willpower = 0;
    let v = cost::view(&g, &s);
    assert_eq!(v.part(Toll::Will).unwrap().want, cost::Want::Short(1.));

    // Nothing left: still the same groups.
    let many = v.parts.len();
    (g.remaining, g.units[HERO].acted) = (0., true);
    let v = cost::view(&g, &s);
    assert_eq!(v.parts.len(), many);
    let action = v.part(Toll::Action).unwrap();
    assert_eq!((action.have, action.text.as_str()), (0., "No action"));
    assert_eq!(v.part(Toll::Move).unwrap().have, 0.);
}

#[test]
fn click_on_a_cost_reduces_the_bar_and_escape_ends_it() {
    let (g, _h) = fight();
    let mut s = State::default();
    let v = cost::view(&g, &s);
    cost::touch(&v, &mut s, &click(Toll::Will.id()));
    assert!(s.show == Show::Taking(Toll::Will));
    let v = cost::view(&g, &s);
    assert!(v.part(Toll::Will).unwrap().chosen);
    assert!(cost::escape(&mut s));
    assert!(s.show == Show::All);
    // The next Esc belongs to the rest of the game.
    assert!(!cost::escape(&mut s));
    cost::touch(&v, &mut s, &click(Toll::Will.id()));
    // So does a second click on the same cost.
    cost::touch(&v, &mut s, &click(Toll::Will.id()));
    assert!(s.show == Show::All);
}

#[test]
fn line_says_what_is_aimed_and_no_more() {
    let (mut g, _h) = fight();
    let s = State::default();
    g.armed = Some(Attack::Strike);
    let v = line::view(&g, &s);
    assert_eq!(v.kind, line::Kind::Aim);
    assert!(v.text.contains(Attack::Strike.label()));
    // Several foes around him change neither this line nor hide the next note.
    let at = g.units[HERO].at;
    for (n, i) in (g.team()..g.units.len()).enumerate() {
        g.units[i].at = [at[0] + 4., at[1] + 4. * n as f32, at[2]];
        g.units[i].engaged = true;
    }
    assert!(g.outnumbered(None) > 0, "{} foes", g.units.len() - g.team());
    assert_eq!(line::view(&g, &s).text, v.text);
    g.armed = None;
    g.note = "Too far away.".into();
    assert_eq!(line::view(&g, &s).text, "Too far away.");
    g.units[HERO].acted = true;
    g.note.clear();
    // The empty diamond says it, and the order of the turns who acts.
    assert_eq!(line::view(&g, &s).kind, line::Kind::Nothing);
    g.phase = Phase::Enemy;
    g.turn = g.team();
    assert_eq!(line::view(&g, &s).kind, line::Kind::Nothing);
    assert_eq!(turns::view(&g, &s).unwrap().status, g.units[g.turn].name());
    // What the log shows stands there alone, a refusal has only this line.
    g.note = "Giant Rat misses.".into();
    g.history.insert(0, g.note.clone());
    assert_eq!(line::view(&g, &s).kind, line::Kind::Nothing);
    g.settings.screen.log = LogSize::Shut;
    assert_eq!(line::view(&g, &s).text, "Giant Rat misses.");
    g.settings.screen.log = LogSize::Small;
    g.note = "Too far away.".into();
    assert_eq!(line::view(&g, &s).kind, line::Kind::Note);
    assert_eq!(plain("One   /   Two   three"), "One. Two. three");
    assert_eq!(plain("Fine."), "Fine.");
}
#[test]
fn whoever_lies_on_the_ground_is_told_how_to_stand_up() {
    let (mut g, h) = fight();
    let (s, mut held) = (State::default(), State::default());
    g.hud.new_screen = true;
    g.units[HERO].condition.prone = true;
    g.remaining = 0.;
    for note in ["", "Prone   /   Shoot or stand [Shift+K]"] {
        g.note = note.into();
        let v = line::view(&g, &s);
        assert_eq!(
            v.text,
            "On the ground. Click here to stand up and end your turn."
        );
        assert_eq!(line::tip(&g, &v, line::ID).unwrap().title, "Stand up");
    }
    assert_eq!(g.walk_reason(), "Stand up first.");
    // A refusal is read first, then the line is back.
    g.note = "Too far away.".into();
    assert_eq!(line::view(&g, &s).text, "Too far away.");
    g.note.clear();
    let v = line::view(&g, &s);
    let stand = act(line::touch(&v, &mut held, &click(line::ID))).unwrap();
    g.act(&h, stand);
    assert!(!g.units[HERO].condition.prone, "{}", g.note);
    g.note.clear();
    assert_eq!(line::view(&g, &s).kind, line::Kind::Nothing);
}
#[test]
fn line_does_not_repeat_the_question() {
    let mut g = attacked(Habit::Ask);
    let s = State::default();
    assert!(choice::view(&g, &s).is_some());
    assert!(!g.note.is_empty());
    assert_eq!(line::view(&g, &s).kind, line::Kind::Nothing);
    // A refusal is still said.
    g.note = "No cover in reach.".into();
    assert_eq!(line::view(&g, &s).text, "No cover in reach.");
}

#[test]
fn medallion_ends_the_turn_at_once() {
    let (mut g, h) = fight();
    let mut s = State::default();
    let v = close::view(&g, &s);
    assert_eq!((v.word, v.lit, v.gem), ("End turn", true, true));
    let end = act(close::touch(&v, &mut s, &click(close::ID))).unwrap();
    assert_eq!(end, Action::End);
    let before = (g.round, g.turn);
    g.act(&h, end);
    assert_ne!((g.round, g.turn), before);
}

#[test]
fn medallion_shows_movement_and_whose_turn_it_is() {
    let (mut g, _h) = fight();
    let s = State::default();
    let (_, most) = cost::metres(&g);
    g.remaining = most * crate::gate::METRE / 2.;
    let v = close::view(&g, &s);
    assert!((v.ring - 0.5).abs() < 0.01 && !v.calls);
    g.units[HERO].acted = true;
    let v = close::view(&g, &s);
    assert!(!v.gem && v.calls, "nothing else is left to do");
    g.phase = Phase::Enemy;
    g.turn = g.team();
    let v = close::view(&g, &s);
    assert_eq!((v.word, v.who), ("Wait", g.units[g.current()].name()));
    // A click lets them hurry, so nothing is refused.
    assert!(v.off.is_none());
    assert_eq!(
        act(close::touch(&v, &mut State::default(), &click(close::ID))),
        Some(Action::End)
    );
}

/// The own blow is still the own turn: the click is kept until it has landed.
#[test]
fn medallion_stays_open_during_the_own_blow() {
    let (mut g, _h) = fight();
    g.phase = Phase::Resolve;
    assert!(!g.others_act());
    let v = close::view(&g, &State::default());
    assert_eq!((v.word, v.off), ("End turn", None));
}

/// The key stands in the tooltip even where the line itself leaves it out.
#[test]
fn tooltip_of_a_place_names_the_key_that_does_the_same() {
    let (mut g, _h) = open("world", Fill::Plain);
    let s = State::default();
    let at = g.units[HERO].at;
    let place = |kind, name| Site {
        stand: None,
        container: false,
        key: 9002,
        id: 9002,
        at,
        cell: 0,
        kind,
        name,
        loot: vec![],
        used: false,
    };
    for (kind, name, line) in [
        (
            SiteKind::Prague(Visit::Sword),
            "Broadsword",
            "Take broadsword",
        ),
        (SiteKind::Loot, "Chest", "Chest"),
    ] {
        g.sites = vec![place(kind, name)];
        let v = line::view(&g, &s);
        assert_eq!((v.kind, v.text.as_str()), (line::Kind::Offer, line));
        // Its name and key over the thing itself are enough.
        let named = State {
            named: Some(0),
            ..State::default()
        };
        assert_eq!(line::view(&g, &named).kind, line::Kind::Nothing);
        let tip = line::tip(&g, &v, line::ID).unwrap();
        assert_eq!(tip.title, name);
        assert_eq!(
            tip.foot,
            format!("Click or {}", g.keys.name(Bind::Interact))
        );
    }
}

/// The planner is one click away, and only when the round has room for it.
#[test]
fn several_moves_start_at_the_line() {
    let (mut g, _h) = fight();
    let mut s = State::default();
    let v = line::view(&g, &s);
    assert!(v.plan);
    let open = act(line::touch(&v, &mut s, &click(line::PLAN)));
    assert_eq!(open, Some(Action::Open(Panel::Planner)));
    assert!(line::tip(&g, &v, line::PLAN).is_some());
    g.units[HERO].acted = true;
    let v = line::view(&g, &s);
    assert!(!v.plan);
    assert_eq!(act(line::touch(&v, &mut s, &click(line::PLAN))), None);
}

#[test]
fn small_button_starts_turns_and_sets_the_speed_of_the_others() {
    let (g, _h) = open("world", Fill::Plain);
    let mut s = State::default();
    let v = close::view(&g, &s);
    assert_eq!(
        (v.side.word, v.side.fight, v.side.on),
        ("Steps", false, false)
    );
    let does = act(close::touch(&v, &mut s, &click(close::SIDE)));
    assert_eq!(does, Some(Action::ToggleTurns));
    let (mut g, h) = fight();
    for (n, (word, _)) in world::pace::SPEEDS.into_iter().enumerate() {
        let v = close::view(&g, &s);
        assert_eq!((v.side.word, v.side.fight, v.side.on), (word, true, n > 0));
        assert!(close::tip(&g, &v, close::SIDE).is_some());
        let does = act(close::touch(&v, &mut s, &click(close::SIDE))).unwrap();
        g.act(&h, does);
    }
    assert_eq!(g.settings.foes, 0);
}

#[test]
fn an_attack_asks_with_keys() {
    let (g, _h) = open("world reaction", Fill::Plain);
    let mut s = State::default();
    let v = choice::view(&g, &s).unwrap();
    assert!(v.kind == choice::Kind::React && !v.flat && v.foe);
    assert!((4..=6).contains(&v.rows.len()));
    for (n, r) in v.rows.iter().enumerate() {
        assert_eq!(usize::from(r.key), n + 1);
        assert_eq!(
            act(choice::press(&v, &mut s, Dik(n as u8 + 2))),
            Some(r.act)
        );
        assert_eq!(
            act(choice::touch(&v, &mut s, &click(choice::row(n)))),
            Some(r.act)
        );
    }
    // Another number and any other key stay with the game.
    assert_eq!(act(choice::press(&v, &mut s, Dik(10))), None);
    assert_eq!(act(choice::press(&v, &mut s, Dik::ESCAPE)), None);
    let last = v.rows.last().unwrap();
    assert_eq!((last.act, last.name.as_ref()), (Action::End, "Take it"));
    assert_eq!(v.rows.iter().filter(|r| r.best).count(), 1);

    // The best answer is the marked one from the start.
    assert!(v.rows[v.hot.unwrap()].best);
    // Two short columns, and the side keys go from one to the other.
    let split = v.split().unwrap();
    assert!(split.max(v.rows.len() - split) <= 3, "{split}");
    let mut other = State::default();
    choice::point(&v, &mut other, Some(choice::row(0)));
    let first = choice::view(&g, &other).unwrap();
    choice::press(&first, &mut other, Dik::RIGHT);
    let side = choice::view(&g, &other).unwrap();
    assert_eq!(side.hot, Some(split));
    choice::press(&side, &mut other, Dik::LEFT);
    assert_eq!(choice::view(&g, &other).unwrap().hot, Some(0));

    // Enter takes the row under the pointer.
    choice::point(&v, &mut s, Some(choice::row(v.rows.len() - 1)));
    let v = choice::view(&g, &s).unwrap();
    assert_eq!(
        act(choice::press(&v, &mut s, Dik::RETURN)),
        Some(Action::End)
    );
}

#[test]
fn after_a_lost_turn_the_box_says_that_a_defense_is_free() {
    let (mut g, _h) = open("world reaction", Fill::Plain);
    let s = State::default();
    let guard = |r: &&choice::Row| matches!(r.act, Action::Defend(_));
    let pair = |r: &choice::Row| matches!(r.act, Action::Plan(_));
    let v = choice::view(&g, &s).unwrap();
    assert!(v.more && !v.head.contains("costs none"), "{}", v.head);
    assert!(v.rows.iter().filter(guard).all(|r| r.cost == "your turn"));
    assert!(v.rows.iter().any(pair));
    // The round before went by without a turn.
    g.round = 5;
    g.units[HERO].condition.denied = 4;
    let v = choice::view(&g, &s).unwrap();
    let says = "The last turn was lost, so a defense costs none.";
    assert!(v.head.ends_with(says), "{}", v.head);
    assert!(!v.more && !v.rows.iter().any(pair));
    assert!(v.rows.iter().filter(guard).count() > 1);
    assert!(v.rows.iter().all(|r| r.cost == "no turn"));
}

/// The foe of the open fight comes to its blow.
fn attacked(habit: Habit) -> Gate {
    let (mut g, h) = fight();
    g.choose_habit(habit);
    g.phase = Phase::Enemy;
    g.turn = g.team();
    g.units[HERO].acted = false;
    let at = g.units[HERO].at;
    g.units[g.turn].at = [at[0] + 40., at[1], at[2]];
    g.units[g.turn].condition.prone = false;
    g.enemy_attack(&h);
    g
}

#[test]
fn never_takes_the_blow_without_a_question() {
    assert!(attacked(Habit::Ask).phase == Phase::React);
    let g = attacked(Habit::Never);
    assert!(g.phase != Phase::React);
    assert!(choice::view(&g, &State::default()).is_none());
}

#[test]
fn do_this_every_time_becomes_the_habit() {
    let (mut g, h) = open("world reaction", Fill::Plain);
    let mut s = State::default();
    let v = choice::view(&g, &s).unwrap();
    assert_eq!(v.every, Some(false));
    choice::touch(&v, &mut s, &click(choice::EVERY));
    let v = choice::view(&g, &s).unwrap();
    assert_eq!(v.every, Some(true));
    let n = v.rows.len() - 1;
    let took = act(choice::touch(&v, &mut s, &click(choice::row(n))));
    assert_eq!(took, Some(Action::Habit(Habit::Never)));
    g.act(&h, took.unwrap());
    assert_eq!(g.keys.habit(), Habit::Never);
    assert!(g.phase != Phase::React);
    // The next attack starts with the switch off.
    g.phase = Phase::React;
    g.round += 1;
    assert_eq!(choice::view(&g, &s).unwrap().every, Some(false));
}

/// Two blows of the same foe are two questions, and nothing is carried over.
#[test]
fn the_next_blow_is_a_new_question() {
    let (g, _h) = open("world reaction", Fill::Plain);
    let mut s = State::default();
    let v = choice::view(&g, &s).unwrap();
    choice::touch(&v, &mut s, &click(choice::EVERY));
    choice::point(&v, &mut s, Some(choice::row(v.rows.len() - 1)));
    let v = choice::view(&g, &s).unwrap();
    assert_eq!(v.every, Some(true));
    let free = v.rows.iter().position(|r| r.off.is_none()).unwrap();
    assert!(act(choice::touch(&v, &mut s, &click(choice::row(free)))).is_some());
    let next = choice::view(&g, &s).unwrap();
    let fresh = choice::view(&g, &State::default()).unwrap();
    assert_eq!((next.every, next.hot), (Some(false), fresh.hot));
}

/// A pointer that happens to rest in the box does not take the arrow keys away.
#[test]
fn the_pointer_chooses_a_row_only_when_it_comes_to_it() {
    let (g, _h) = open("world reaction", Fill::Plain);
    let mut s = State::default();
    let v = choice::view(&g, &s).unwrap();
    let last = v.rows.len() - 1;
    let rests = Some(choice::row(last));
    choice::point(&v, &mut s, rests);
    let v = choice::view(&g, &s).unwrap();
    assert_eq!(v.hot, Some(last));
    choice::press(&v, &mut s, Dik::UP);
    choice::point(&v, &mut s, rests);
    let v = choice::view(&g, &s).unwrap();
    assert_ne!(v.hot, Some(last));
}

/// The old pages stand where the box would be.
#[test]
fn old_pages_hide_the_box() {
    let (mut g, _h) = fight();
    smg(&mut g);
    g.armed = Some(Gun::Smg.shot(FireMode::Burst));
    let s = State::default();
    assert!(choice::view(&g, &s).is_some());
    g.panel = Panel::Planner;
    assert!(choice::view(&g, &s).is_none());
}

#[test]
fn drinking_asks_and_escape_lets_go() {
    for name in ["feeding offer", "feeding foe"] {
        let (g, _h) = open(name, Fill::Plain);
        let mut s = State::default();
        let v = choice::view(&g, &s).unwrap();
        assert!(v.kind == choice::Kind::Feed);
        for r in &v.rows {
            if let Action::Drink(n) = r.act {
                assert_eq!(r.name, format!("Drink {n}"));
            }
        }
        assert_eq!(v.rows.last().unwrap().act, Action::Close);
        let left = act(choice::press(&v, &mut s, Dik::ESCAPE));
        assert_eq!(left, Some(Action::Close));
    }
}

fn second(g: &mut Gate, fixed: bool) {
    g.rules.extra = Some(Follow {
        attack: Attack::Strike,
        step: 2,
        target: g.team(),
        fixed,
        forecast: None,
        relic: None,
    });
}
#[test]
fn second_blow_of_a_split_turn_asks() {
    let (mut g, _h) = fight();
    second(&mut g, false);
    let s = State::default();
    let v = choice::view(&g, &s).unwrap();
    assert!(v.kind == choice::Kind::Follow);
    // Two foes have this name: the question tells which one, and the panel at
    // the upper edge has nothing to add.
    assert!(v.name.ends_with(" 1"), "{}", v.name);
    let panel = target::view(&g, &s).unwrap();
    assert_eq!(panel.strike, None);
    // What cannot be done has a reason and no chance.
    assert!(v.rows[0].off.is_some() != v.rows[0].chance.is_some());
    let acts: Vec<_> = v.rows.iter().map(|r| r.act).collect();
    assert_eq!(acts, [Action::QuickAttack, Action::End]);
    assert_eq!(cost::view(&g, &s).parts[0].text, "1 action");
}

/// Both answers to the Beast, what each one brings, and no third one.
#[test]
fn the_beast_asks_for_a_point_of_willpower() {
    use crate::gate::frenzy::{Spur, tests::loose};
    let (mut g, h) = fight();
    let foe = g.team();
    loose(&mut g, Spur::Wound, foe);
    let mut s = State::default();
    let v = choice::view(&g, &s).unwrap();
    assert!(v.kind == choice::Kind::Beast);
    assert_eq!(acts(&v), [Action::Plan(Plan::Will), Action::End]);
    let names: Vec<_> = v.rows.iter().map(|r| r.name.as_ref()).collect();
    assert_eq!(names, ["Hold it back", "Let it rage"]);
    assert!(v.head.starts_with("is driven by rage. Gravely wounded."));
    assert!(v.rows[1].note.starts_with("Attacks "), "{}", v.rows[1].note);
    for (n, r) in v.rows.iter().enumerate() {
        assert_eq!(r.off, None);
        assert!(choice::tip(&g, &v, choice::row(n)).is_some());
        let does = act(choice::press(&v, &mut s, Dik(n as u8 + 2)));
        assert_eq!(does, Some(r.act));
    }
    assert_eq!(act(choice::press(&v, &mut s, Dik::ESCAPE)), None);
    // Terror has another word for the second one.
    loose(&mut g, Spur::Burned, foe);
    let v = choice::view(&g, &s).unwrap();
    assert_eq!(v.rows[1].name, "Let it run");
    // Without Willpower there is nothing to decide, not even how a gun fires.
    smg(&mut g);
    assert!(choice::view(&g, &s).unwrap().kind == choice::Kind::Beast);
    g.campaign.willpower = 0;
    assert!(choice::view(&g, &s).is_none());
    assert!(!line::view(&g, &s).plan);
    g.campaign.willpower = 1;
    g.act(&h, Action::Plan(Plan::Will));
    assert!(choice::view(&g, &s).unwrap().kind == choice::Kind::Gun);
    assert!(line::view(&g, &s).plan);
}

fn spell(g: &mut Gate, art: Gift) {
    g.units[HERO].hostile_mut().spell = Some(Spell {
        art,
        dice: 1,
        left: 2,
    });
}
fn acts(v: &choice::ChoiceView) -> Vec<Action> {
    v.rows.iter().map(|r| r.act).collect()
}

/// The old strips kept "Break free" in reach while an attack or a second blow
/// asked. It is no answer: the question stays, and what was set stays too.
#[test]
fn a_spell_can_be_broken_in_front_of_every_question() {
    let will = Action::Plan(Plan::Will);
    let (mut g, h) = open("world reaction", Fill::Plain);
    let before = acts(&choice::view(&g, &State::default()).unwrap());
    spell(&mut g, Gift::Call);
    let mut s = State::default();
    let v = choice::view(&g, &s).unwrap();
    let n = v.rows.len() - 1;
    // The answers keep their numbers.
    assert_eq!(acts(&v)[..n], before[..]);
    assert_eq!((v.rows[n].act, &v.rows[n].off), (will, &None));
    // Short in the row, whole in the tooltip.
    assert!(v.rows[n].note.ends_with("Harder to defend"));
    let tip = choice::tip(&g, &v, choice::row(n)).unwrap();
    assert!(
        tip.rows
            .iter()
            .any(|r| matches!(r, Say::Text(t) if t.contains("Willpower")))
    );
    choice::touch(&v, &mut s, &click(choice::EVERY));
    let v = choice::view(&g, &s).unwrap();
    let does = act(choice::press(&v, &mut s, Dik(n as u8 + 2)));
    assert_eq!(does, Some(will));
    g.act(&h, will);
    assert!(g.phase == Phase::React && g.hero().hostile().spell.is_none());
    let v = choice::view(&g, &s).unwrap();
    assert_eq!((acts(&v), v.every), (before, Some(true)));

    // Without Willpower it says why.
    spell(&mut g, Gift::Call);
    g.rules.spent = false;
    g.campaign.willpower = 0;
    let v = choice::view(&g, &s).unwrap();
    assert_eq!(v.rows[n].off.as_deref(), Some("No Willpower left."));

    let (mut g, _h) = fight();
    second(&mut g, false);
    spell(&mut g, Gift::Command);
    let v = choice::view(&g, &State::default()).unwrap();
    assert_eq!(acts(&v), [Action::QuickAttack, Action::End, will]);
}

/// Without a hold there is nothing to drink, but nobody is full of blood.
#[test]
fn only_a_full_vessel_is_called_full() {
    let (mut g, _h) = open("feeding foe", Fill::Plain);
    let head = |g: &Gate| choice::view(g, &State::default()).unwrap().head;
    let most = g.campaign.vitae().unwrap().limits().0;
    g.campaign.journey.vitae.as_mut().unwrap().pool = 5;
    assert_eq!(head(&g), format!("Blood 5 of {most}."));
    g.campaign.journey.vitae.as_mut().unwrap().pool = most;
    let full = format!("Your blood is full. Blood {most} of {most}.");
    assert_eq!(head(&g), full);
}

/// The blood oath and a foreign spell have one line together.
#[test]
fn spell_and_blood_oath_show_both() {
    use crate::gate::{Kind as Body, Person, Resident, prague::Room};
    let (mut g, _h) = fight();
    let foe = g.team();
    g.campaign.journey.room = Room::Place(89);
    g.campaign.party.lead = Person::Lily;
    g.units[foe].kind = Body::Resident(Resident::Lucretia);
    g.units[foe].engaged = true;
    let s = State::default();
    let v = choice::view(&g, &s).unwrap();
    assert_eq!(acts(&v), [Action::ResistBond]);
    spell(&mut g, Gift::Command);
    let v = choice::view(&g, &s).unwrap();
    assert_eq!(acts(&v), [Action::Plan(Plan::Will), Action::ResistBond]);
    g.campaign.willpower = 0;
    let v = choice::view(&g, &s).unwrap();
    assert!(v.rows.len() == 1 && v.rows[0].off.is_some());
    assert!(v.head.contains("Lucretia"), "{}", v.head);
}

/// What a player has to know to choose, beside the dice.
#[test]
fn the_question_names_risk_distance_and_ward() {
    let (mut g, _h) = open("world reaction", Fill::Plain);
    let who = g.current();
    let head = |g: &Gate| choice::view(g, &State::default()).unwrap().head;
    for (k, part) in [
        (Attack::Tackle, "test balance"),
        (Attack::Clinch, "in a grapple"),
        (Attack::Great, "No defense for the attacker"),
    ] {
        g.units[who].condition.settled = Some((g.round, k));
        assert!(head(&g).contains(part), "{}", head(&g));
        assert!(!head(&g).contains("m away"));
    }
    let gun = Gun::Smg.shot(FireMode::Burst);
    g.units[who].condition.settled = Some((g.round, gun));
    assert_eq!(g.maneuver(), gun);
    assert!(head(&g).contains(" m away, "), "{}", head(&g));
}

/// The first blow took its foe: the box stays and says what to do.
#[test]
fn a_follow_up_without_a_foe_asks_for_one() {
    let (mut g, _h) = fight();
    second(&mut g, false);
    g.target = None;
    let v = choice::view(&g, &State::default()).unwrap();
    assert_eq!(v.head, "Choose a foe for move 2 of your turn.");
    assert_eq!(v.rows[0].off.as_deref(), Some("Choose a foe first."));
    assert_eq!((v.rows[1].act, v.hot), (Action::End, Some(1)));
    second(&mut g, true);
    let v = choice::view(&g, &State::default()).unwrap();
    assert!(v.head.ends_with("The target is fixed."), "{}", v.head);
}

/// A declared blow that fails names the rule that stops it.
#[test]
fn a_late_blow_names_its_rule() {
    let (mut g, _h) = fight();
    second(&mut g, true);
    let why = |g: &Gate| {
        let v = choice::view(g, &State::default()).unwrap();
        v.rows[0].off.clone()
    };
    g.units[HERO].condition.prone = true;
    assert_eq!(why(&g).as_deref(), Some("Stand first."));
    g.units[HERO].condition.prone = false;
    let foe = g.team();
    g.units[foe].at[0] += 4000.;
    assert_eq!(why(&g).as_deref(), Some("Out of reach."));
}

#[test]
fn gun_offers_its_modes_in_one_line() {
    let (mut g, _h) = fight();
    smg(&mut g);
    let mode = Gun::Smg.shot(FireMode::Burst);
    g.armed = Some(mode);
    let mut s = State::default();
    let v = choice::view(&g, &s).unwrap();
    assert!(v.kind == choice::Kind::Gun && v.flat);
    let lit: Vec<_> = v.rows.iter().filter(|r| r.on).map(|r| r.act).collect();
    assert_eq!(lit, [Action::Select(mode)]);
    // An offer takes no keys: the numbers stay with the bar.
    assert_eq!(act(choice::press(&v, &mut s, Dik(2))), None);
    assert!(v.rows.iter().all(|r| r.key == 0));
}

/// No strokes, no gaps and no exclamation marks in anything the player reads.
#[test]
fn words_are_plain() {
    for (name, window) in stage::WINDOWS {
        if !(name.starts_with("world") || name.starts_with("feeding")) {
            continue;
        }
        for fill in [Fill::Plain, Fill::Full] {
            let (g, _h) = stage::open(*window, (1920, 1080), fill);
            let s = State::default();
            let mut all = vec![line::view(&g, &s).text];
            let a = arms::view(&g, &s);
            all.extend(
                [a.melee.off, a.ranged.off, a.change.off, a.off.off]
                    .into_iter()
                    .flatten(),
            );
            all.extend(close::view(&g, &s).off);
            if let Some(v) = choice::view(&g, &s) {
                all.push(v.head.clone());
                for r in &v.rows {
                    all.extend([r.name.to_string(), r.note.clone(), r.cost.to_string()]);
                    all.extend(r.off.clone());
                }
            }
            for t in all {
                let bad = ["   ", " / ", "!", "\u{2014}"]
                    .iter()
                    .any(|b| t.contains(b));
                assert!(!bad, "{name}: {t}");
            }
        }
    }
}

/// Measures all six views of one picture. The test build is slow and other
/// tests run beside it, so the limit is loose and the quickest round counts.
#[test]
fn views_are_quick() {
    for name in ["world", "world fight", "world reaction"] {
        let (g, _h) = open(name, Fill::Full);
        let s = State::default();
        let mut one = f64::MAX;
        for _ in 0..200 {
            let start = std::time::Instant::now();
            std::hint::black_box((
                portrait::view(&g, &s),
                arms::view(&g, &s),
                cost::view(&g, &s),
                line::view(&g, &s),
                close::view(&g, &s),
                choice::view(&g, &s),
            ));
            one = one.min(start.elapsed().as_secs_f64() * 1000.);
        }
        println!("{name}: {one:.3} ms");
        assert!(one < 3., "{name}: {one} ms");
    }
}
