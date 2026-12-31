//! The turn order of a fight.
use super::super::super::{
    Action, Gate, HERO, Phase, Unit, dice::attack_name, marks::Stance, portrait::Face,
    tactics::Follow,
};
use super::super::{
    gesture::{Kind, Touch},
    menu::{Does, Line},
    screen::place::Part,
    spot::{Button, Id, Traits},
    tip::{Row, Tip, Tone},
};
use super::bits::{self, Life, Mark, who};
use super::party::member_menu;
use crate::gate::METRE;

/// Squares for lasting effects below one tile.
pub const MARKS: usize = 3;

/// What this part remembers between two pictures.
#[derive(Default)]
pub struct State {
    /// How many tiles fit. Written by the drawing, zero for all.
    pub room: usize,
    /// Moved by the wheel in this round and turn. The next turn forgets it.
    shift: Option<(u32, usize, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Party,
    Foe,
    Ally,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub id: Id,
    /// Its place among the fighters, not for allies without one.
    pub unit: Option<usize>,
    pub name: String,
    /// Tells it from others of the same name.
    pub number: Option<usize>,
    /// `None` for somebody nobody can see: a question mark.
    pub face: Option<Face>,
    pub side: Side,
    /// Acts at this moment: the larger tile.
    pub acting: bool,
    /// Comes after that one.
    pub next: bool,
    /// Had the turn already.
    pub done: bool,
    /// A small tile of somebody without an own turn.
    pub small: bool,
    pub life: Option<Life>,
    /// Initiative.
    pub score: Option<i16>,
    pub stance: Option<Stance>,
    pub marks: Vec<Mark>,
    /// The chosen target.
    pub target: bool,
    pub hot: bool,
    pub traits: Traits,
    pub tip: Tip,
    pub menu: Vec<Line>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// `Round 3`.
    pub round: String,
    /// `Your turn`, or the name of the one who acts.
    pub status: String,
    /// Only those that fit.
    pub tiles: Vec<Tile>,
    /// How many are out of sight before and after them.
    pub hidden: [usize; 2],
    /// The right button on the plate with the round.
    pub ground: Vec<Line>,
}
/// The plate with the round.
pub const PLATE: Id = Id::Button(Button::Other(FIRST + 999));
impl View {
    pub fn tip(&self, id: Id) -> Option<&Tip> {
        for t in &self.tiles {
            if t.id == id {
                return Some(&t.tip);
            }
            if let Some(m) = t.marks.iter().find(|m| m.id == id) {
                return Some(&m.tip);
            }
        }
        None
    }
    pub fn menu(&self, id: Id) -> Option<(String, Vec<Line>)> {
        if id == PLATE {
            return Some(("Turn order".into(), self.ground.clone()));
        }
        let t = self.tile(id)?;
        (!t.menu.is_empty()).then(|| (full(&t.name, t.number), t.menu.clone()))
    }
    /// The tile with this spot. Its states mean the tile too.
    fn tile(&self, id: Id) -> Option<&Tile> {
        self.tiles
            .iter()
            .find(|t| t.id == id || t.marks.iter().any(|m| m.id == id))
    }
}
fn full(name: &str, number: Option<usize>) -> String {
    match number {
        Some(n) => format!("{name} {n}"),
        None => name.to_owned(),
    }
}

/// Small spots of the marks: the place in the order, then the mark.
const FIRST: u16 = 2000;

#[derive(Clone, Copy)]
enum Who {
    Unit(usize),
    Torch,
    Servants(usize, usize),
    /// The other moves of a combined turn, after everybody.
    Later(usize),
}

/// `None` between fights.
pub fn view(g: &Gate, s: &super::State) -> Option<View> {
    if g.phase == Phase::Explore {
        return None;
    }
    let (live, torch) = g.turn_tiles();
    let mut all = Vec::with_capacity(live.len() + 2);
    for (k, &i) in live.iter().enumerate() {
        if torch == Some(k) {
            all.push(Who::Torch);
        }
        all.push(Who::Unit(i));
        let raised = g.units[i].person.map_or(0, |p| g.servants(p));
        if raised > 0 {
            all.push(Who::Servants(i, raised));
        }
    }
    if torch.is_some_and(|k| k >= live.len()) {
        all.push(Who::Torch);
    }
    let team = 0..g.team();
    all.extend((team.filter(|&i| !waiting(g, i).is_empty())).map(Who::Later));
    let own = |w: &Who| match w {
        Who::Torch => g.phase == Phase::Ally,
        Who::Unit(i) => g.phase != Phase::Ally && !g.following() && *i == g.current(),
        Who::Servants(..) => false,
        Who::Later(i) => g.following() && *i == HERO,
    };
    let acting = all.iter().position(own);
    let next =
        acting.and_then(|a| (a + 1..all.len()).find(|&n| !matches!(all[n], Who::Servants(..))));
    let shift = match s.turns.shift {
        Some((round, turn, by)) if (round, turn) == (g.round, g.turn) => by,
        _ => 0,
    };
    let (shown, hidden) = window(all.len(), s.turns.room, acting, next, shift);
    let tiles: Vec<_> = shown
        .iter()
        .map(|&n| {
            let mut t = match all[n] {
                Who::Unit(i) => tile(g, i, n),
                Who::Torch => anezka(g),
                Who::Servants(i, count) => servants(g, i, count),
                Who::Later(i) => later(g, i, n),
            };
            (t.acting, t.next) = (acting == Some(n), next == Some(n));
            t.done &= !t.acting;
            t.hot = t.unit.is_some() && t.unit == s.hover;
            t
        })
        .collect();
    Some(View {
        round: format!("Round {}", g.round),
        // The own blow is still the own turn, or that of the Beast.
        status: if g.following() || g.phase == Phase::Resolve && !g.others_act() {
            let ridden = g.ridden(HERO);
            let word = if ridden {
                g.beast_title(HERO)
            } else {
                "Your turn"
            };
            word.into()
        } else {
            g.turn_status().into()
        },
        tiles,
        hidden,
        ground: bits::ground(g, Part::Turns),
    })
}

/// Which tiles stand in the strip. The one who acts and the next one are
/// always there, the wheel moves the others past them. Then how many of the
/// others are out of sight on each side.
fn window(
    all: usize,
    room: usize,
    acting: Option<usize>,
    next: Option<usize>,
    shift: i32,
) -> (Vec<usize>, [usize; 2]) {
    if room == 0 || all <= room {
        return ((0..all).collect(), [0; 2]);
    }
    let fixed: Vec<usize> = acting.into_iter().chain(next).take(room).collect();
    let others: Vec<usize> = (0..all).filter(|n| !fixed.contains(n)).collect();
    let free = room - fixed.len();
    // Without the wheel: those who come next.
    let start = others.partition_point(|&n| n < acting.unwrap_or(0)) as i32;
    let last = others.len() - free;
    let from = (start + shift).clamp(0, last as i32) as usize;
    let mut shown = fixed;
    shown.extend_from_slice(&others[from..from + free]);
    shown.sort_unstable();
    (shown, [from, last - from])
}

fn tile(g: &Gate, i: usize, n: usize) -> Tile {
    let u = &g.units[i];
    let side = if i < g.team() { Side::Party } else { Side::Foe };
    let blank = Tile {
        id: bits::actor(u),
        unit: Some(i),
        name: u.name().into(),
        number: None,
        face: None,
        side,
        acting: false,
        next: false,
        done: u.acted,
        small: false,
        life: None,
        score: Some(u.score),
        stance: None,
        marks: Vec::new(),
        target: false,
        hot: false,
        traits: Traits::TIP | Traits::MENU,
        tip: Tip::default(),
        menu: Vec::new(),
    };
    if u.unseen() {
        return Tile {
            unit: None,
            name: "Unseen".into(),
            traits: Traits::TIP,
            tip: Tip {
                rows: vec![Row::Text(
                    "Reveals on attack. Active Auspex may pierce it.".into(),
                )],
                ..who("Unseen".into(), Tone::Foe, "Obfuscate")
            },
            ..blank
        };
    }
    let number = g.same_name(i);
    let life = Life::of(u);
    let stance = g.stance(i);
    let mark = |m| Id::Button(Button::Other(FIRST + (n * 10 + m) as u16));
    let mut menu = if side == Side::Foe {
        bits::foe_menu(g, i)
    } else {
        member_menu(g, i)
    };
    if side == Side::Party {
        menu.extend(bits::delay(g, i));
    }
    Tile {
        number,
        face: Some(u.portrait()),
        stance,
        marks: Mark::row(g, i, MARKS, mark),
        target: g.marked_foe() == Some(i),
        tip: tip(g, i, full(u.name(), number), &life, stance),
        life: Some(life),
        menu,
        ..blank
    }
}

/// What a fighter is about to do, in the words of the marker above the head.
pub(in crate::gate) fn plan(g: &Gate, i: usize, stance: Option<Stance>) -> Option<String> {
    if let Some(Stance::Power(art)) = stance {
        return Some(format!("Ready: {}", art.label()));
    }
    g.plan_text(i)
        .or_else(|| stance.map(|s| s.hint().replace("   /   ", ". ")))
}

fn tip(g: &Gate, i: usize, name: String, life: &Life, stance: Option<Stance>) -> Tip {
    let u: &Unit = &g.units[i];
    let friend = i < g.team();
    let mut rows = vec![Row::Big(
        life.left.to_string(),
        format!("/ {}", life.most),
        life.word.clone(),
    )];
    if u.f.aggravated > 0 && (u.f.vampire || u.f.ghoul) {
        rows.push(Row::Text(format!("{} aggravated", u.f.aggravated)));
    }
    rows.extend(plan(g, i, stance).map(Row::Text));
    let near = match i {
        HERO => String::new(),
        _ => format!("    {:.1} m away", g.range(i) / METRE),
    };
    rows.push(Row::Text(format!("Initiative {}{near}", u.score)));
    if bits::armed(g) {
        rows.push(match g.target_choice(i) {
            Some((_, true)) => Row::Key("Click".into(), "Aim at this foe".into()),
            Some((_, false)) => Row::Key("Click".into(), "Attack".into()),
            None if friend => Row::Reason("Choose a foe.".into()),
            None => Row::Reason("Out of reach or unavailable".into()),
        });
    } else {
        rows.push(Row::Key("Click".into(), "Show on screen".into()));
        if i != HERO && g.delay_block(i).is_none() {
            let text = "Act after this turn";
            rows.push(Row::Key("Shift + click".into(), text.into()));
        }
    }
    let tone = if friend { Tone::Friend } else { Tone::Foe };
    Tip {
        rows,
        ..who(name, tone, "")
    }
}

fn ally(id: Id, name: &str, face: Face, rows: &[&str]) -> Tile {
    Tile {
        id,
        unit: None,
        name: name.into(),
        number: None,
        face: Some(face),
        side: Side::Ally,
        acting: false,
        next: false,
        done: false,
        small: false,
        life: None,
        score: None,
        stance: None,
        marks: Vec::new(),
        target: false,
        hot: false,
        traits: Traits::TIP,
        tip: Tip {
            rows: rows.iter().map(|&r| Row::Text(r.into())).collect(),
            ..who(name.into(), Tone::Friend, "Ally")
        },
        menu: Vec::new(),
    }
}
fn anezka(g: &Gate) -> Tile {
    let rows = [
        "Torch: 1 aggravated level on hit",
        "Acts on her own: Dexterity 2 + Melee 1",
    ];
    let a = g.ally.as_ref();
    Tile {
        done: a.is_some_and(|a| a.acted),
        score: a.map(|a| a.score),
        ..ally(bits::TORCH, "Anezka", Face::Anezka, &rows)
    }
}
fn servants(g: &Gate, i: usize, count: usize) -> Tile {
    let master = format!("Raised by {}", g.units[i].name());
    Tile {
        small: true,
        number: (count > 1).then_some(count),
        ..ally(
            bits::SERVANTS,
            "Shambling Hordes",
            Face::Revenant,
            &["Servants in this area", &master],
        )
    }
}

/// The moves somebody of the own side still has after everybody has acted.
fn waiting(g: &Gate, i: usize) -> Vec<Follow> {
    let rules = match i {
        HERO => Some(&g.rules),
        _ => g.turns.get(i - 1).map(|t| &t.rules),
    };
    let now = rules.and_then(|r| r.extra).filter(|_| g.following());
    let all = now
        .into_iter()
        .chain(rules.iter().flat_map(|r| r.queue.iter().copied()));
    all.filter(|_| g.units.get(i).is_some_and(Unit::alive))
        .collect()
}
fn later(g: &Gate, i: usize, n: usize) -> Tile {
    let u = &g.units[i];
    let moves = waiting(g, i);
    let mut rows: Vec<Row> = (moves.iter())
        .map(|a| {
            let what = attack_name(a.attack, u.f.weapon);
            Row::Text(match g.units.get(a.target).filter(|t| t.alive()) {
                Some(t) => format!("{what}: {}", full(t.name(), g.same_name(a.target))),
                None => what.into(),
            })
        })
        .collect();
    rows.push(Row::Text("Comes when everyone has acted.".into()));
    let id = Id::Button(Button::Other(FIRST + (n * 10 + 9) as u16));
    Tile {
        small: true,
        side: Side::Party,
        number: (moves.len() > 1).then_some(moves.len()),
        tip: Tip {
            rows,
            ..who(u.name().into(), Tone::Friend, "Combined turn")
        },
        ..ally(id, u.name(), u.portrait(), &[])
    }
}

/// What a hand on this part does.
pub fn touch(g: &Gate, v: &View, s: &mut State, t: &Touch) -> Option<Does> {
    match t.kind {
        Kind::Wheel(steps) => {
            let by = match s.shift {
                Some((round, turn, by)) if (round, turn) == (g.round, g.turn) => by,
                _ => 0,
            };
            // Up goes back to those who came before. A side without anybody
            // does not count further.
            let step = -steps.signum() as i32;
            let room = if step < 0 { v.hidden[0] } else { v.hidden[1] };
            if room > 0 {
                s.shift = Some((g.round, g.turn, by + step));
            }
            None
        }
        Kind::Click(1) => {
            let i = v.tile(t.id)?.unit?;
            Some(Does::Act(if bits::armed(g) {
                Action::Target(i)
            } else if t.mods.shift && i != HERO {
                Action::WaitFor(i)
            } else {
                Action::Centre(i)
            }))
        }
        _ => None,
    }
}
