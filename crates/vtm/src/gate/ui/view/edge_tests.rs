//! The parts at the edges of the main screen: what they say and what a hand on
//! them does, at the moments of `check::stage`.
use super::super::super::{Action, Attack, Gate, HERO, Handle, Kind as Figure, Phase, Unit};
use super::super::world::{Aim, Deed, Target, aim};
use super::super::{
    check::stage::{Fill, WINDOWS, open},
    ease::BANNER,
    flow::Order,
    gesture::{Kind, Mods, Touch},
    menu::{Does, Line},
    screen::place::{LogSize, Part},
    spot::Id,
    tip::{Row, Tip},
};
use super::{bits::Knob, *};
use crate::gate::{Adjust, combat_log::say, party::Person};

const SEEN: (u32, u32) = (1920, 1080);

fn at(moment: &str, fill: Fill) -> (Gate, Handle) {
    let window = WINDOWS.iter().find(|w| w.0 == moment).unwrap();
    open(window.1, SEEN, fill)
}
/// So many small foes more.
fn crowd(g: &mut Gate, all: usize) {
    for n in g.units.len()..all {
        let place = [40. * n as f32, 80., 0.];
        g.units.push(Unit::new(
            100 + n as i32,
            100 + n,
            Figure::Szlachta,
            place,
            0,
        ));
    }
    g.hud.views.visible = vec![true; g.units.len()];
    g.order = (0..g.units.len()).collect();
}
fn touch(kind: Kind, id: Id) -> Touch {
    Touch {
        kind,
        id,
        at: [0.; 2],
        mods: Mods::default(),
    }
}
fn click(id: Id) -> Touch {
    touch(Kind::Click(1), id)
}
fn moments() -> impl Iterator<Item = (String, Gate, Handle)> {
    let names = [
        "world",
        "world fight",
        "world reaction",
        "targeting strike",
        "world defeat",
    ];
    names.into_iter().flat_map(|name| {
        [Fill::Plain, Fill::Full]
            .into_iter()
            .enumerate()
            .map(move |(n, fill)| {
                let (g, h) = at(name, fill);
                (format!("{name} {n}"), g, h)
            })
    })
}
/// All parts at once, as the drawing asks for them.
struct All {
    party: party::View,
    turns: Option<turns::View>,
    target: Option<target::View>,
    map: map::View,
    goal: goal::View,
    log: log::View,
}
fn all(g: &Gate, s: &mut State) -> All {
    map::refresh(g, &mut s.map);
    All {
        party: party::view(g, s),
        turns: turns::view(g, s),
        target: target::view(g, s),
        map: map::view(g, s),
        goal: goal::view(g),
        log: log::view(g, s, 8),
    }
}
impl All {
    fn knobs(&self) -> Vec<&Knob> {
        let mut knobs: Vec<_> = self.party.knobs().chain(self.goal.knobs()).collect();
        knobs.extend(self.map.rim());
        knobs.extend(self.log.knobs());
        knobs
    }
    fn menus(&self) -> Vec<&Line> {
        let cards = self.party.cards.iter().flat_map(|c| &c.menu);
        let tiles = self
            .turns
            .iter()
            .flat_map(|v| v.tiles.iter().flat_map(|t| &t.menu));
        let turns = self.turns.iter().flat_map(|v| &v.ground);
        let target = self.target.iter().flat_map(|v| &v.menu);
        cards
            .chain(tiles)
            .chain(turns)
            .chain(target)
            .chain(&self.party.ground)
            .chain(&self.map.menu)
            .chain(&self.goal.menu)
            .chain(&self.log.menu)
            .collect()
    }
    fn tips(&self) -> Vec<&Tip> {
        let mut tips: Vec<_> = self.knobs().into_iter().map(|k| &k.tip).collect();
        for c in &self.party.cards {
            tips.push(&c.tip);
            tips.extend(c.blood.iter().map(|b| &b.tip));
            tips.extend(c.marks.iter().map(|m| &m.tip));
        }
        for t in self.turns.iter().flat_map(|v| &v.tiles) {
            tips.push(&t.tip);
            tips.extend(t.marks.iter().map(|m| &m.tip));
        }
        tips.extend(self.target.iter().map(|v| &v.tip));
        tips
    }
}
/// The words of a tooltip.
fn words(t: &Tip) -> Vec<&str> {
    let mut all = vec![t.title.as_str(), t.kind.as_str(), t.foot.as_str()];
    for r in &t.rows {
        match r {
            Row::Big(a, b, c) => all.extend([a.as_str(), b, c]),
            Row::Text(a) | Row::Reason(a) | Row::Lore(a) => all.push(a),
            Row::Key(a, b) => all.extend([a.as_str(), b]),
            _ => {}
        }
    }
    all
}

#[test]
fn a_reason_is_there_exactly_when_the_action_refuses() {
    let (mut off, mut on) = (0, 0);
    for (name, mut g, h) in moments() {
        let v = all(&g, &mut State::default());
        let knobs = v
            .knobs()
            .into_iter()
            .map(|k| (k.text.clone(), k.does, k.off.clone(), false));
        let rows = v
            .menus()
            .into_iter()
            .map(|l| (l.text.clone(), l.does, l.off.clone(), true));
        let all: Vec<_> = knobs.chain(rows).collect();
        for (text, does, why, listed) in all {
            // The rest are changes of the picture. They have reasons of their own.
            let Some(Does::Act(
                a @ (Action::Route
                | Action::Supplies
                | Action::Link(_)
                | Action::Plan(_)
                | Action::WaitFor(_)),
            )) = does
            else {
                continue;
            };
            let Some(why) = why else {
                on += 1;
                continue;
            };
            off += 1;
            let before = (g.panel, g.phase, g.campaign.party.lead);
            g.act(&h, a);
            assert_eq!(
                (g.panel, g.phase, g.campaign.party.lead),
                before,
                "{name}: {text}"
            );
            // After a defeat every hand is refused without a word.
            let bare = |s: &str| s.strip_suffix('.').unwrap_or(s).to_owned();
            if g.phase != Phase::Defeat {
                assert_eq!(bare(&g.note), bare(&why), "{name}: {text}");
            }
            // One sentence below the name of a row stands there without its stop.
            let stop = !listed || why.contains(". ");
            assert!(
                why.len() > 8 && why.ends_with('.') == stop,
                "{name}: {text}: {why:?}"
            );
        }
    }
    assert!(off > 10 && on > 10, "{off} {on}");
}
#[test]
fn every_word_is_plain() {
    for (name, g, _h) in moments() {
        let v = all(&g, &mut State::default());
        let mut said: Vec<&str> = v.tips().into_iter().flat_map(words).collect();
        said.extend(v.knobs().into_iter().map(|k| k.text.as_str()));
        said.extend(v.menus().into_iter().map(|l| l.text.as_str()));
        said.extend(
            v.log
                .entries
                .iter()
                .flat_map(|e| &e.words)
                .map(|w| w.text.as_str()),
        );
        assert!(said.len() > 60, "{name}");
        for s in said {
            assert!(!s.contains(['!', '\u{2014}', '_']), "{name}: {s:?}");
        }
        for k in v.knobs() {
            assert!(!k.tip.title.is_empty(), "{name}: {:?}", k.id);
        }
    }
}
#[test]
fn every_part_can_be_hidden_with_the_right_button() {
    let (mut g, h) = at("world fight", Fill::Plain);
    let v = all(&g, &mut State::default());
    let turns = v.turns.as_ref().unwrap();
    let target = v.target.as_ref().unwrap();
    let menus = [
        (Part::Party, v.party.menu(v.party.party.id)),
        (Part::Turns, turns.menu(turns::PLATE)),
        (Part::Target, target.menu(target.id)),
        (Part::Map, v.map.menu(v.map.map.id)),
        (Part::Goal, v.goal.menu(v.goal.goal.id)),
        (Part::Log, v.log.menu(v.log.ground())),
    ];
    for (part, menu) in menus {
        let (title, rows) = menu.unwrap();
        assert!(!title.is_empty());
        let hide = rows.iter().find(|l| l.text == "Hide this part").unwrap();
        let Some(Does::Act(a)) = hide.does else {
            panic!("{part:?}")
        };
        g.act(&h, a);
        assert!(!g.settings.screen.shows(part), "{part:?}");
        assert!(
            rows.iter()
                .any(|l| l.does == Some(Does::Act(Action::Adjust(Adjust::Swap))))
        );
    }
}

#[test]
fn a_click_on_a_card_looks_leads_or_aims() {
    let (mut g, _h) = at("world", Fill::Full);
    let s = State::default();
    let v = party::view(&g, &s);
    let people: Vec<_> = v.cards.iter().map(|c| c.person).collect();
    assert_eq!(people, g.members());
    let (own, other) = (&v.cards[0], &v.cards[2]);
    let look = |c: &party::Card| Does::Order(Order::Look(c.person));
    assert_eq!(party::touch(&g, &v, &click(own.id)), [look(own)]);
    let lead = Does::Act(Action::Lead(other.person));
    assert_eq!(party::touch(&g, &v, &click(other.id)), [look(other), lead]);
    let twice = touch(Kind::Click(2), other.id);
    let centre = [Does::Act(Action::Centre(other.unit))];
    assert_eq!(party::touch(&g, &v, &twice), centre);

    g = at("world fight", Fill::Full).0;
    let v = party::view(&g, &s);
    assert_eq!(
        party::touch(&g, &v, &click(v.cards[2].id)),
        [look(&v.cards[2])]
    );
    g = at("targeting strike", Fill::Full).0;
    let v = party::view(&g, &s);
    let aim = [Does::Act(Action::Target(v.cards[2].unit))];
    assert_eq!(party::touch(&g, &v, &click(v.cards[2].id)), aim);
}
#[test]
fn cards_follow_who_is_there() {
    let (mut g, _h) = at("world", Fill::Full);
    let mut s = State::default();
    s.party.viewed = Some(Person::Serena);
    s.hover = g.campaign.party.index(Person::Erik);
    let v = party::view(&g, &s);
    let one = |v: &party::View, f: fn(&party::Card) -> bool| {
        let mut all = v.cards.iter().filter(|c| f(c)).map(|c| c.person);
        (all.next(), all.next())
    };
    assert_eq!(one(&v, |c| c.selected), (Some(Person::Serena), None));
    assert_eq!(one(&v, |c| c.hot), (Some(Person::Erik), None));
    assert_eq!(one(&v, |c| c.leader), (Some(Person::Christof), None));
    assert!(v.group.is_some() && v.cards.iter().all(|c| c.link.is_some()));
    // The chain is a thing of the way, not of the fight.
    let (fight, _h) = at("world fight", Fill::Full);
    assert!(
        party::view(&fight, &s)
            .cards
            .iter()
            .all(|c| c.link.is_none())
    );
    // Alone there is nobody to be linked with. An unknown choice is the leader.
    g.campaign.party.others.clear();
    g.units.truncate(1);
    g.turns.clear();
    let v = party::view(&g, &s);
    assert_eq!(v.cards.len(), 1);
    assert!(v.group.is_none() && v.cards[0].link.is_none() && v.cards[0].selected);
    // Down: the card stays and nobody is ready.
    let life = v.cards[0].life.most;
    g.units[0].f.wounds = life;
    let v = party::view(&g, &s);
    assert!(v.cards[0].down && !v.cards[0].ready);
    assert_eq!(v.cards[0].life.left, 0);
}

#[test]
fn twenty_fighters_and_the_wheel() {
    let (mut g, _h) = at("world fight", Fill::Full);
    crowd(&mut g, 20);
    let mut s = State::default();
    assert_eq!(turns::view(&g, &s).unwrap().tiles.len(), 20);
    s.turns.room = 9;
    let ids = |v: &turns::View| v.tiles.iter().map(|t| t.id).collect::<Vec<_>>();
    for turn in 0..20 {
        g.turn = turn;
        let v = turns::view(&g, &s).unwrap();
        assert_eq!(v.tiles.len(), 9, "{turn}");
        assert_eq!(v.hidden[0] + v.hidden[1] + 9, 20, "{turn}");
        assert_eq!(v.tiles.iter().filter(|t| t.acting).count(), 1, "{turn}");
    }
    g.turn = 0;
    let first = turns::view(&g, &s).unwrap();
    let down = touch(Kind::Wheel(-1.), first.tiles[3].id);
    let mut v = first.clone();
    for _ in 0..40 {
        assert_eq!(turns::touch(&g, &v, &mut s.turns, &down), None);
        v = turns::view(&g, &s).unwrap();
        assert!(v.tiles.iter().any(|t| t.acting));
    }
    assert_eq!(v.hidden[1], 0);
    assert_ne!(ids(&v), ids(&first));
    // One step back works at once, and the next turn begins at its own place.
    turns::touch(&g, &v, &mut s.turns, &touch(Kind::Wheel(1.), down.id));
    assert_eq!(turns::view(&g, &s).unwrap().hidden[1], 1);
    g.turn = 1;
    let fresh = turns::view(&g, &s).unwrap();
    s.turns = turns::State::default();
    s.turns.room = 9;
    assert_eq!(turns::view(&g, &s).unwrap(), fresh);
    assert!(turns::view(&at("world", Fill::Full).0, &s).is_none());
}
#[test]
fn a_tile_means_its_fighter() {
    let (mut g, _h) = at("world fight", Fill::Full);
    let mut s = State::default();
    let foe = g.team();
    s.hover = Some(foe);
    let v = turns::view(&g, &s).unwrap();
    let t = v.tiles.iter().find(|t| t.unit == Some(foe)).unwrap();
    assert!(t.hot && v.tiles.iter().filter(|t| t.hot).count() == 1);
    // The same spot stands for the figure and for the tile.
    assert_eq!(bits::fighter(&g, t.id), Some(foe));
    let mut hand = click(t.id);
    let centre = Does::Act(Action::Centre(foe));
    assert_eq!(turns::touch(&g, &v, &mut s.turns, &hand), Some(centre));
    hand.mods.shift = true;
    let wait = Does::Act(Action::WaitFor(foe));
    assert_eq!(turns::touch(&g, &v, &mut s.turns, &hand), Some(wait));
    hand.mods.shift = false;
    g.panel = at("targeting strike", Fill::Full).0.panel;
    let aim = Does::Act(Action::Target(foe));
    assert_eq!(turns::touch(&g, &v, &mut s.turns, &hand), Some(aim));
    // Nobody can point at what nobody sees.
    g.units[foe].condition.powers.veil = true;
    let v = turns::view(&g, &s).unwrap();
    let t = v
        .tiles
        .iter()
        .find(|t| t.unit == Some(foe))
        .or(v.tiles.iter().find(|t| t.face.is_none()));
    assert!(t.is_none_or(|t| t.face.is_none() && t.life.is_none() && t.menu.is_empty()));
    assert_eq!(bits::fighter(&g, hand.id), None);
}

/// A small spot on a card or a tile has its own words, and every other gesture
/// goes to what lies behind it.
#[test]
fn blood_and_states_belong_to_their_card_and_tile() {
    let (g, _h) = at("world fight", Fill::Full);
    let mut s = State::default();
    let v = party::view(&g, &s);
    let mut seen = 0;
    for c in &v.cards {
        let small = c
            .marks
            .iter()
            .map(|m| m.id)
            .chain(c.blood.as_ref().map(|b| b.id));
        for id in small {
            assert_eq!(
                party::touch(&g, &v, &click(id)),
                party::touch(&g, &v, &click(c.id))
            );
            assert_eq!(v.menu(id), v.menu(c.id));
            assert_eq!(bits::fighter(&g, id), Some(c.unit));
            seen += 1;
        }
        for knob in [c.learn.as_ref(), c.link.as_ref().map(|l| &l.knob)]
            .into_iter()
            .flatten()
        {
            assert_eq!(bits::fighter(&g, knob.id), None);
        }
    }
    assert!(seen > v.cards.len(), "blood and at least one state");
    let v = turns::view(&g, &s).unwrap();
    let t = v
        .tiles
        .iter()
        .find(|t| t.unit.is_some() && !t.marks.is_empty())
        .unwrap();
    let mut on = |id| turns::touch(&g, &v, &mut s.turns, &click(id));
    assert_eq!(on(t.marks[0].id), on(t.id));
    assert!(v.menu(t.id).is_some() && v.menu(t.marks[0].id) == v.menu(t.id));
}

#[test]
fn the_target_is_the_one_pointed_at_else_the_chosen_one() {
    let (mut g, _h) = at("world fight", Fill::Full);
    let foe = g.team();
    g.target = Some(foe);
    let mut s = State::default();
    let v = target::view(&g, &s).unwrap();
    assert_eq!((v.unit, v.passing), (foe, false));
    assert_eq!(
        target::touch(&v, &click(v.id)),
        Some(Does::Act(Action::Centre(foe)))
    );
    s.hover = Some(foe + 1);
    let v = target::view(&g, &s).unwrap();
    assert_eq!((v.unit, v.passing), (foe + 1, true));
    // A member is no target.
    s.hover = Some(HERO);
    assert_eq!(target::view(&g, &s).unwrap().unit, foe);
    // The numbers of an aimed move are taken as they are.
    let harm = aim::Harm {
        least: 1,
        usual: 2,
        most: 3,
    };
    let mut told = Aim::new(Target::Foe(foe), Deed::Strike(Attack::Strike));
    (told.chance, told.harm) = (Some(0.7), Some(harm));
    told.why = vec![(aim::Sign::Minus, "Guarded")];
    g.hud.world.aim = Some(told.clone().into());
    let v = target::view(&g, &s).unwrap();
    let strike = v.strike.as_ref().unwrap();
    assert_eq!((strike.chance, strike.harm), (Some(70), Some((1, 2, 3))));
    assert_eq!(strike.reasons, [(false, "Guarded".to_owned())]);
    // The figure pointed at in the world counts like its tile, others do not.
    assert_eq!(bits::pointed(&g, None), Some(foe));
    assert_eq!(
        bits::pointed(&g, Some(bits::actor(&g.units[HERO]))),
        Some(HERO)
    );
    let blocked = told.clone().no("Out of sight");
    g.hud.world.aim = Some(blocked.into());
    let off = target::view(&g, &s).unwrap().strike.unwrap();
    assert_eq!(
        (off.chance, off.off.as_deref()),
        (None, Some("Out of sight"))
    );
    g.hud.world.aim = Some(told.into());
    let v = target::view(&g, &s).unwrap();
    let (to, from) = v.loss.unwrap();
    assert!(to < from);
    let life = &v.life;
    assert_eq!(from, f32::from(life.left) / f32::from(life.most));
    // Nobody there, nobody chosen.
    g.units.truncate(foe);
    assert!(target::view(&g, &s).is_none());
}
#[test]
fn a_wound_is_seen_for_a_moment() {
    let mut s = target::State::default();
    assert_eq!(s.fresh(4, 1., 1000), 0.);
    assert_eq!(s.fresh(4, 0.5, 1010), 1.);
    assert_eq!(s.fresh(4, 0.5, 3000), 0.);
    // Another one has no fresh wound.
    assert_eq!(s.fresh(5, 0.2, 3010), 0.);
}

#[test]
fn the_map_stops_at_both_ends_and_has_one_spot_each() {
    let (mut g, h) = at("world", Fill::Full);
    let mut s = State::default();
    for (wheel, last) in [(1., 3), (-1., 0)] {
        for _ in 0..6 {
            let v = all(&g, &mut s).map;
            match map::touch(&v, &touch(Kind::Wheel(wheel), v.map.id)) {
                Some(Does::Act(a)) => g.act(&h, a),
                other => assert_eq!(other, None),
            }
        }
        assert_eq!(g.settings.zoom, last);
        let v = all(&g, &mut s).map;
        let end = if wheel > 0. { &v.plus } else { &v.minus };
        assert!(end.off.is_some());
    }
    let v = all(&g, &mut s).map;
    let mut ids: Vec<_> = v.rim().map(|k| k.id).into();
    ids.push(v.map.id);
    ids.sort_by_key(|id| format!("{id:?}"));
    ids.dedup();
    assert_eq!(ids.len(), 11);
    assert!(
        v.marks
            .iter()
            .all(|m| m.at[0].is_finite() && m.at[1].is_finite())
    );
}
#[test]
fn the_goal_walks_only_between_fights() {
    let v = goal::view(&at("world fight", Fill::Plain).0);
    assert!(v.go.is_none() && !v.goal.text.is_empty());
    let v = goal::view(&at("world", Fill::Plain).0);
    let go = v.go.as_ref().unwrap();
    let does = goal::touch(&v, &click(go.id));
    assert_eq!(does, go.does.filter(|_| go.off.is_none()));
    assert!(matches!(
        goal::touch(&v, &click(v.goal.id)),
        Some(Does::Order(_))
    ));
}

#[test]
fn the_log_has_three_heights_filters_and_a_way_back() {
    let (mut g, h) = at("world fight", Fill::Full);
    let mut s = State::default();
    let mut seen = Vec::new();
    for _ in 0..4 {
        let v = log::view(&g, &s, 8);
        seen.push(v.size);
        let Some(Does::Act(a)) = log::touch(&v, &mut s, &click(v.height.id)) else {
            panic!("no other height")
        };
        g.act(&h, a);
    }
    assert_eq!(
        seen,
        [
            LogSize::Small,
            LogSize::Middle,
            LogSize::Tall,
            LogSize::Small
        ]
    );

    let v = log::view(&g, &s, 8);
    assert_eq!((v.entries.len(), v.newer), (8, 0));
    assert_eq!(v.entries[7].n, g.feed.len() - 1);
    let row = v.entries[2].id;
    let whole = Does::Act(Action::LogRow(v.entries[2].n));
    assert_eq!(
        log::touch(&v, &mut s, &touch(Kind::Click(2), row)),
        Some(whole)
    );
    assert!(v.tip(&g, row).is_some_and(|t| !t.rows.is_empty()));
    // A name is somebody on the field.
    let (id, who) = (v.entries.iter())
        .find_map(|e| (0..e.words.len()).find_map(|n| Some((e.name(n)?, e.words[n].who?))))
        .unwrap();
    assert_eq!(v.named(id), Some(who));
    let centre = Does::Act(Action::Centre(who));
    assert_eq!(log::touch(&v, &mut s, &click(id)), Some(centre));

    // Back through the whole history and down again.
    let mut v = v;
    for (wheel, end) in [(1., 0), (-1., g.feed.len() - 8)] {
        for _ in 0..g.feed.len() {
            if let Some(Does::Act(a)) = log::touch(&v, &mut s, &touch(Kind::Wheel(wheel), row)) {
                g.act(&h, a);
            }
            v = log::view(&g, &s, 8);
            assert_eq!(v.entries.len(), 8);
            assert_eq!(v.older + v.newer + 8, g.feed.len());
        }
        assert_eq!(v.older, end);
    }
    assert!(v.latest.is_none());
    // The filters leave out the others only.
    log::touch(&v, &mut s, &click(v.chips[2].id));
    let loot = log::view(&g, &s, 8);
    assert!(loot.chips[2].on && loot.entries.iter().all(|e| g.feed[e.n].loot()));
    log::touch(&v, &mut s, &click(v.chips[1].id));
    let fight = log::view(&g, &s, 8);
    assert!(!fight.entries.is_empty());
    assert!(fight.entries.iter().all(|e| g.feed[e.n].fight()));
    // Shut and empty.
    g.act(&h, Action::Adjust(Adjust::LogSize(LogSize::Shut)));
    let v = log::view(&g, &s, 8);
    assert!(v.entries.is_empty() && !v.button.on);
    g.act(&h, Action::Adjust(Adjust::LogSize(LogSize::Small)));
    g.feed.clear();
    let v = log::view(&g, &State::default(), 8);
    assert!(v.entries.is_empty() && !v.empty.is_empty());
}
#[test]
fn a_line_of_the_log_names_both_sides_in_their_colours() {
    let (g, _h) = at("world fight", Fill::Full);
    let mut named = 0;
    for e in &g.feed {
        let words = e.sentence(&g);
        assert!(!words.is_empty());
        for w in &words {
            assert!(!w.text.is_empty());
            let Some(who) = w.who else { continue };
            named += 1;
            let want = if who < g.team() {
                say::Ink::Friend
            } else {
                say::Ink::Foe
            };
            assert_eq!(w.ink, want, "{}", w.text);
        }
    }
    assert!(named > 100);
}

#[test]
fn the_word_tells_each_turn_once() {
    let (mut g, _h) = at("world", Fill::Plain);
    let mut s = word::State::default();
    let mut now = 0;
    let mut step = |g: &Gate, s: &mut word::State, by| {
        now += by;
        word::refresh(g, s, now);
        word::view(s, now + BANNER, false).map(|v| (v.word.title.clone(), v.by))
    };
    // What was there before the first picture is not news.
    assert_eq!(step(&g, &mut s, 10), None);
    g.phase = Phase::Player;
    g.round = 1;
    assert_eq!(step(&g, &mut s, 10), Some(("Fight".into(), 1.)));
    let name = g.units[g.current()].name().to_owned();
    assert_eq!(s_under(&s, 20), format!("Your turn, {name}"));
    assert_eq!(step(&g, &mut s, 4000), None);
    // A question in between does not begin the turn anew.
    g.phase = Phase::React;
    assert_eq!(step(&g, &mut s, 10), None);
    g.phase = Phase::Player;
    assert_eq!(step(&g, &mut s, 10), None);
    g.round = 2;
    assert_eq!(step(&g, &mut s, 10).unwrap().0, "Your turn");
    assert_eq!(s_under(&s, 4020), format!("{name}, round 2"));
    // What happened is told, a refusal is not.
    g.note = "Too far away.".into();
    assert_eq!(step(&g, &mut s, 4000), None);
    g.note = "Game saved.".into();
    g.history.insert(0, g.note.clone());
    // In a fight the figure and the log tell it.
    assert_eq!(step(&g, &mut s, 10), None);
    g.phase = Phase::Explore;
    for u in g.units.iter_mut().skip(1) {
        u.engaged = false;
    }
    assert_eq!(step(&g, &mut s, 10).unwrap().0, "Fight won");
    g.note = "Game saved again.".into();
    g.history.insert(0, g.note.clone());
    assert_eq!(step(&g, &mut s, 4000).unwrap().0, "Game saved again.");
    // Another place, as after loading, begins without a word.
    g.phase = Phase::Player;
    g.map.serial += 1;
    assert_eq!(step(&g, &mut s, 4000), None);
}
fn s_under(s: &word::State, now: u64) -> String {
    word::view(s, now + BANNER, false)
        .map(|v| v.word.under.clone())
        .unwrap_or_default()
}

/// One picture asks for everything once. Prints the time, for a build with
/// optimisation.
#[test]
#[ignore = "Measures"]
fn speed() {
    let (mut g, _h) = at("world fight", Fill::Full);
    crowd(&mut g, 12);
    let mut s = State::default();
    s.turns.room = 12;
    let mut best = f64::MAX;
    for _ in 0..200 {
        let start = std::time::Instant::now();
        std::hint::black_box(all(&g, &mut s).tips().len());
        best = best.min(start.elapsed().as_secs_f64() * 1000.);
    }
    println!("all views of the edges: {best:.3} ms");
    let mut parts: [(&str, &dyn Fn()); 6] = [
        ("party", &|| drop(party::view(&g, &s))),
        ("turns", &|| drop(turns::view(&g, &s))),
        ("target", &|| drop(target::view(&g, &s))),
        ("map", &|| drop(map::view(&g, &s))),
        ("goal", &|| drop(goal::view(&g))),
        ("log", &|| drop(log::view(&g, &s, 8))),
    ];
    for (name, f) in &mut parts {
        let start = std::time::Instant::now();
        (0..200).for_each(|_| f());
        println!("{name}: {:.4} ms", start.elapsed().as_secs_f64() * 5.);
    }
}
