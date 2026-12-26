//! What the window says, from what is known about the creature. Nothing here
//! is worked out anew.
use super::*;
use crate::gate::{
    HERO, Phase,
    dice::attack_name,
    figures::{Figure, Worth},
    ui::tip::Row,
};

/// Rows of one window: its number times this, plus the row.
const ROWS: u32 = 100;
pub(super) const HEALTH: u32 = 0;
pub(super) const AFTER: u32 = 1;
pub(super) const CHANCE: u32 = 2;
const STATE: u32 = 10;
const FIGHT: u32 = 30;
const TRAIT: u32 = 50;
const POWER: u32 = 60;

pub(super) fn row(n: u8, key: u32) -> Id {
    Id::Row(List::Creature, u32::from(n) * ROWS + key)
}

/// One thing below the top, in the order it is read.
pub(super) enum Block {
    Head(&'static str),
    After {
        who: Option<Person>,
        name: String,
        why: String,
    },
    /// A name and its value, with a picture for what works on it.
    Pair {
        key: u32,
        icon: Option<&'static str>,
        name: String,
        value: String,
    },
    Boxes([(u32, &'static str, String); 5]),
    Power {
        key: u32,
        icon: &'static str,
        name: &'static str,
        dots: u8,
    },
    Title(&'static str),
    Words(String),
}

/// What stands beside the picture.
#[derive(Default)]
pub(super) struct Top {
    pub kind: &'static str,
    /// The word for its wounds, what is left and the most.
    pub health: Option<(&'static str, i32, i32)>,
    pub penalty: u8,
    pub turn: String,
    pub away: String,
    /// The chance to hit it, or why it cannot be struck now.
    pub chance: Option<Result<String, String>>,
}

fn turn(g: &Gate, i: usize) -> String {
    if g.phase == Phase::Explore {
        return String::new();
    }
    let (live, _) = g.turn_tiles();
    let Some(at) = live.iter().position(|&j| j == i) else {
        return String::new();
    };
    if g.current() == i {
        "Acts now".into()
    } else if g.units[i].acted {
        "Has acted this round".into()
    } else if at > 0 {
        format!("Acts after {}", g.log_name(live[at - 1]))
    } else {
        "Acts first".into()
    }
}

/// The attack a plain click makes, and how likely it is to hit.
struct Chance {
    roll: Figure,
    /// Why it cannot be done now.
    off: Option<String>,
    /// It is the one at the pointer, with the guard this foe would choose.
    guarded: bool,
}
fn chance(g: &Gate, i: usize) -> Option<Chance> {
    if i < g.team() || !g.units[i].alive() {
        return None;
    }
    let k = g.usual_blow(i);
    let mut roll = g.blow(HERO, k, Some(i)).roll;
    roll.name = attack_name(k, g.hero().f.weapon).to_owned().into();
    let aim = g.weighed(i).filter(|aim| aim.toward == Some(k));
    let told = aim.and_then(|aim| aim.chance);
    let why = match aim {
        _ if g.phase != Phase::Player || told.is_some() => None,
        Some(aim) => {
            let far = aim.warn.last().map(String::as_str);
            aim.reason().or(far).map(Into::into)
        }
        None => g.at_rest(|g| g.strike_reason(k, i)),
    };
    roll.chance = told.or(roll.chance);
    Some(Chance {
        roll,
        off: why.map(|why: String| g.brief(&why)),
        guarded: told.is_some(),
    })
}

pub(super) fn top(g: &Gate, i: usize) -> Top {
    let d = g.dossier(i);
    let health = d.health.known().and_then(|f| match f.worth {
        Worth::Left { now, most } => Some((g.profile(i).wound(), now.into(), most.into())),
        _ => None,
    });
    Top {
        kind: d.nature.known().copied().unwrap_or("Nature unknown"),
        health,
        penalty: health.map_or(0, |_| g.profile(i).penalty()),
        turn: turn(g, i),
        away: d
            .distance
            .known()
            .filter(|_| i >= g.team())
            .map_or_else(String::new, |m| format!("{m:.0} m away")),
        chance: chance(g, i).and_then(|c| match c.off {
            Some(why) => Some(Err(why)),
            None => c.roll.percent().map(Ok),
        }),
    }
}

/// A rounds note such as "2 rounds".
fn rounds(n: Option<u8>) -> String {
    match n {
        Some(1) => "1 round".into(),
        Some(n) => format!("{n} rounds"),
        None => String::new(),
    }
}

/// The lines of the fight, with their figures for the tooltips.
fn fight(g: &Gate, i: usize) -> Vec<(&'static str, String, Option<Figure>)> {
    let d = g.dossier(i);
    let mut list = Vec::new();
    let mut add = |name, f: Option<&Figure>| {
        if let Some(f) = f {
            list.push((name, f.value(), Some(f.clone())));
        }
    };
    add("Attack", d.attack.known());
    add("Damage", d.harm.known().and_then(Option::as_ref));
    for (name, soak) in ["Soak bashing", "Soak lethal", "Soak claws"]
        .into_iter()
        .zip(&d.soak)
    {
        add(name, soak.known());
    }
    add("Spot an ambush", d.alert.known());
    add("Move", d.walk.known());
    add("Willpower", d.willpower.known());
    add("Courage", d.courage.known());
    add("Blood", d.blood.known().and_then(Option::as_ref));
    if let Some(&weapon) = d.weapon.known() {
        list.insert(0, ("Weapon", weapon.to_owned(), None));
    }
    list
}

pub(super) fn blocks(g: &Gate, i: usize) -> Vec<Block> {
    let d = g.dossier(i);
    let mut all = Vec::new();
    if let Some(Some(aim)) = d.aim.known() {
        all.push(Block::Head("Is after"));
        all.push(Block::After {
            who: aim.whom,
            name: aim
                .whom
                .map_or_else(|| aim.text.clone(), |p| p.name().into()),
            why: aim.why.into(),
        });
    }
    let states = d.states.known().map_or(&[][..], Vec::as_slice);
    if !states.is_empty() {
        all.push(Block::Head("On it now"));
        all.extend((STATE..).zip(states).map(|(key, s)| Block::Pair {
            key,
            icon: Some(s.icon),
            name: s.name.into(),
            value: rounds(s.rounds),
        }));
    }
    let lines = fight(g, i);
    if !lines.is_empty() {
        all.push(Block::Head("In a fight"));
        all.extend(
            (FIGHT..)
                .zip(lines)
                .map(|(key, (name, value, _))| Block::Pair {
                    key,
                    icon: None,
                    name: name.into(),
                    value,
                }),
        );
    }
    if let Some(Some(deed)) = d.deed.known() {
        let at = match deed.target.as_str() {
            "" => String::new(),
            whom => format!(" on {whom}"),
        };
        all.push(Block::Words(format!(
            "Did last, round {}: {}{at}. {}.",
            deed.round,
            deed.action,
            deed.outcome.trim_end_matches('.')
        )));
    }
    if let Some(traits) = d.traits.known()
        && let [a, b, c, e, f] = traits.as_slice()
    {
        all.push(Block::Head("Traits"));
        let mut key = TRAIT;
        all.push(Block::Boxes([a, b, c, e, f].map(|t| {
            key += 1;
            (key - 1, trait_name(key - 1), t.value())
        })));
    }
    let powers = d.powers.known().map_or(&[][..], Vec::as_slice);
    if !powers.is_empty() {
        all.push(Block::Head("Powers"));
        all.extend((POWER..).zip(powers).map(|(key, p)| Block::Power {
            key,
            icon: p.icon,
            name: p.name,
            dots: p.dots,
        }));
    }
    against(&d, &mut all);
    all
}

fn trait_name(key: u32) -> &'static str {
    ["Strength", "Dexterity", "Stamina", "Wits", "Brawl"][(key - TRAIT) as usize % 5]
}

/// What marks its kind and what helps against it.
fn against(d: &crate::gate::figures::known::Dossier, all: &mut Vec<Block>) {
    let habit = d.habit.known().copied().flatten();
    let faction = d.faction.known().copied().flatten();
    let boss = d.boss.known().map_or(&[][..], Vec::as_slice);
    if habit.is_none() && faction.is_none() && boss.is_empty() {
        return;
    }
    all.push(Block::Head("Against it"));
    for (title, text) in habit.into_iter().chain(faction) {
        all.push(Block::Title(title));
        all.push(Block::Words(text.into()));
    }
    all.extend(boss.iter().map(|line| Block::Words(line.clone())));
}

fn made(title: String, kind: &str, lines: impl IntoIterator<Item = String>) -> Tip {
    Tip {
        title,
        kind: kind.into(),
        rows: lines
            .into_iter()
            .filter(|l| !l.is_empty())
            .map(Row::Text)
            .collect(),
        ..Tip::default()
    }
}

fn explain(f: &Figure) -> [String; 3] {
    let hard = f.hard_sum();
    let hard = if hard.is_empty() {
        hard
    } else {
        format!("Difficulty {hard}")
    };
    [f.sum(), hard, f.note.to_string()]
}

pub(super) fn tip(g: &Gate, id: Id) -> Option<Tip> {
    if let Id::Button(Button::Other(n)) = id {
        let i = usize::from(n.checked_sub(SELECT)?);
        let text = "Your attacks and powers go to this one.";
        return (i < g.units.len()).then(|| made("Select target".into(), "Target", [text.into()]));
    }
    let Id::Row(List::Creature, at) = id else {
        return None;
    };
    let (i, key) = ((at / ROWS) as usize, at % ROWS);
    g.units.get(i)?;
    let d = g.dossier(i);
    Some(match key {
        HEALTH => {
            let f = d.health.known()?;
            made(format!("Health {}", f.value()), "Health", explain(f))
        }
        AFTER => {
            let aim = d.aim.known()?.as_ref()?;
            made(aim.text.clone(), "Is after", [aim.why.into()])
        }
        CHANCE => {
            let Chance { roll, off, guarded } = chance(g, i)?;
            let odds = roll.percent().unwrap_or_default();
            let mut lines = vec![roll.value()];
            lines.extend(explain(&roll));
            let guard = if guarded {
                "The chance counts how it would defend."
            } else {
                "The chance is the one before it defends."
            };
            lines.push(guard.into());
            let mut tip = made(format!("{} {odds}", roll.name), "To hit", lines);
            tip.rows.extend(off.map(Row::Reason));
            tip
        }
        STATE..FIGHT => {
            let states = d.states.known()?;
            let s = states.get((key - STATE) as usize)?;
            made(
                s.name.into(),
                "On it now",
                [s.text.clone(), rounds(s.rounds)],
            )
        }
        FIGHT..TRAIT => {
            let (name, value, figure) = fight(g, i).into_iter().nth((key - FIGHT) as usize)?;
            let lines = figure.as_ref().map(explain).into_iter().flatten();
            made(format!("{name} {value}"), "In a fight", lines)
        }
        TRAIT..POWER => {
            let f = d.traits.known()?.get((key - TRAIT) as usize)?;
            let title = format!("{} {}", trait_name(key), f.value());
            made(title, "Trait", explain(f))
        }
        _ => {
            let power = d.powers.known()?.get((key - POWER) as usize)?;
            let title = format!("{} {}", power.name, power.dots);
            made(title, "Power", [power.text.into()])
        }
    })
}
