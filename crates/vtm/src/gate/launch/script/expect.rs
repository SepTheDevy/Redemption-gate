//! What a script may ask about the game. Every answer says what was found
//! instead, so a failed line can be read without a second run.
use super::super::*;
use super::parse::{filled, number, person, split, unquoted};
use super::target::{hit, named, place, region, squeezed, zones};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}
impl Op {
    fn read(s: &str) -> Option<Self> {
        Some(match s {
            "=" | "==" => Self::Eq,
            "!=" => Self::Ne,
            "<" => Self::Lt,
            "<=" => Self::Le,
            ">" => Self::Gt,
            ">=" => Self::Ge,
            _ => return None,
        })
    }
    fn holds(self, a: i64, b: i64) -> bool {
        match self {
            Self::Eq => a == b,
            Self::Ne => a != b,
            Self::Lt => a < b,
            Self::Le => a <= b,
            Self::Gt => a > b,
            Self::Ge => a >= b,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Name {
    Player,
    Foe,
    Called(String),
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Condition {
    Not(Box<Condition>),
    Panel(String),
    Selected(Op, i64),
    Bag(Item, Op, i64, Option<Person>),
    Note(String),
    Aim(String),
    Menu(String),
    Text(String),
    Hit(String),
    Count(String, Op, i64),
    Turn(Name),
    Phase(String),
    Worn(Item, Option<Person>),
    Fight(bool),
    Scene(bool),
    Hp(String, Op, i64),
    Moved(String),
    Ready(String),
    Region(String),
    Spot(String),
}
/// What the script itself remembers for its questions.
#[derive(Default)]
pub(super) struct Seen {
    /// Where everybody stood when the last gesture began.
    pub places: Vec<Pos>,
    pub pointer: (i32, i32),
}

pub(super) fn item(s: &str) -> Result<Item, String> {
    let key = squeezed(s);
    Item::ALL
        .iter()
        .copied()
        .find(|i| squeezed(&format!("{i:?}")) == key || squeezed(i.name()) == key)
        .ok_or_else(|| format!("no item is called \"{s}\""))
}
fn onoff(s: &str) -> Result<bool, String> {
    match s {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err("write on or off".into()),
    }
}
fn action(s: &str) -> Result<String, String> {
    match squeezed(s) {
        s if s.is_empty() => Err("an action is missing".into()),
        s => Ok(s),
    }
}
/// Reads "OP N", or a bare "N" as an exact number.
fn amount(s: &str, what: &str) -> Result<(Op, i64), String> {
    let (a, b) = split(s);
    match Op::read(a) {
        Some(op) => Ok((op, number(b, what)?)),
        None => Ok((Op::Eq, number(s, what)?)),
    }
}
/// Splits "NAME OP N" at the comparison, since names may hold spaces.
fn compared(s: &str, what: &str) -> Result<(String, Op, i64), String> {
    let words: Vec<_> = s.split_whitespace().collect();
    if let Some(i) = words.iter().position(|w| Op::read(w).is_some()) {
        let op = Op::read(words[i]).unwrap_or(Op::Eq);
        return Ok((
            words[..i].join(" "),
            op,
            number(&words[i + 1..].join(" "), what)?,
        ));
    }
    let (n, name) = words
        .split_last()
        .ok_or_else(|| format!("{what} is missing"))?;
    Ok((name.join(" "), Op::Eq, number(n, what)?))
}
/// A wrong name would otherwise pass as "not".
fn phase(s: &str) -> Result<String, String> {
    use Phase::*;
    let all = [Explore, Player, Enemy, Ally, React, Resolve, Defeat].map(|p| format!("{p:?}"));
    all.iter()
        .find(|p| p.eq_ignore_ascii_case(s))
        .cloned()
        .ok_or_else(|| format!("write one of {}", all.join(", ")))
}
fn owner(rest: &str) -> Result<(&str, Option<Person>), String> {
    Ok(match rest.rsplit_once(char::is_whitespace) {
        Some((a, b)) if person(b).is_ok() => (a, Some(person(b)?)),
        _ => (rest, None),
    })
}
/// What somebody carries, the leader without a name.
fn bag(g: &Gate, who: Option<Person>) -> Result<&inventory::Bag, String> {
    match who {
        Some(p) if g.campaign.party.lead != p => g
            .campaign
            .party
            .others
            .iter()
            .find(|m| m.person == p)
            .map(|m| &m.bag)
            .ok_or_else(|| format!("nobody called {} is here", p.name())),
        _ => Ok(&g.campaign.bag),
    }
}
fn contains(s: &str) -> Result<String, String> {
    let s = unquoted(s.strip_prefix("contains").unwrap_or(s));
    if s.is_empty() {
        Err("the words are missing".into())
    } else {
        Ok(s.to_lowercase())
    }
}
impl Condition {
    pub fn read(s: &str) -> Result<Self, String> {
        let (word, rest) = split(s);
        Ok(match word {
            "not" => Self::Not(Box::new(Self::read(rest)?)),
            "panel" => Self::Panel(action(rest)?),
            "selected" => {
                let (op, n) = amount(rest.strip_prefix("count").unwrap_or(rest), "a count")?;
                Self::Selected(op, n)
            }
            "bag" => {
                let (rest, who) = owner(rest)?;
                let (name, op, n) = compared(rest, "a count")?;
                Self::Bag(item(&name)?, op, n, who)
            }
            "worn" => {
                let (name, who) = owner(rest)?;
                Self::Worn(item(name)?, who)
            }
            "note" => Self::Note(contains(rest)?),
            "menu" => Self::Menu(contains(rest)?),
            "aim" => Self::Aim(contains(rest)?),
            "text" => Self::Text(contains(
                rest.strip_suffix("visible").unwrap_or(rest).trim(),
            )?),
            "hit" => match split(rest) {
                ("count", r) => {
                    let (a, op, n) = compared(r, "a count")?;
                    Self::Count(action(&a)?, op, n)
                }
                _ => Self::Hit(action(rest)?),
            },
            "count" => {
                let (a, op, n) = compared(rest, "a count")?;
                Self::Count(action(&a)?, op, n)
            }
            "turn" => match rest.strip_prefix("of").unwrap_or(rest).trim() {
                "" => return Err("a name is missing".into()),
                "player" => Self::Turn(Name::Player),
                "foe" => Self::Turn(Name::Foe),
                n => Self::Turn(Name::Called(n.into())),
            },
            "phase" => Self::Phase(phase(rest)?),
            "fight" => Self::Fight(onoff(rest)?),
            "scene" => Self::Scene(onoff(rest)?),
            "hp" => {
                let (name, op, n) = compared(rest, "a number of boxes")?;
                Self::Hp(name, op, n)
            }
            "position" => match rest.rsplit_once(char::is_whitespace) {
                Some((n, "moved")) => Self::Moved(n.trim().into()),
                Some((n, "still")) => Self::Not(Box::new(Self::Moved(n.trim().into()))),
                _ => return Err("write it as position NAME moved".into()),
            },
            "action" => match rest.rsplit_once(char::is_whitespace) {
                Some((a, "ready")) => Self::Ready(action(a)?),
                Some((a, "blocked")) => Self::Not(Box::new(Self::Ready(action(a)?))),
                _ => return Err("write it as action NAME ready or blocked".into()),
            },
            "region" => {
                let rest = rest.strip_suffix("exists").unwrap_or(rest).trim();
                match rest.strip_suffix(" not") {
                    Some(r) => Self::Not(Box::new(Self::Region(action(r)?))),
                    None => Self::Region(action(rest)?),
                }
            }
            "spot" => Self::Spot(squeezed(&filled(rest, "a name")?)),
            "" => return Err("a condition is missing".into()),
            _ => return Err(format!("unknown condition \"{word}\"")),
        })
    }
    /// Err says what the game shows instead.
    pub fn check(&self, g: &Gate, seen: &Seen) -> Result<(), String> {
        let found = |ok: bool, what: String| if ok { Ok(()) } else { Err(what) };
        match self {
            Self::Not(c) => match c.check(g, seen) {
                // A name that is not known is a mistake, not a "no".
                Err(e) if e.starts_with("nobody") => Err(e),
                Err(_) => Ok(()),
                Ok(()) => Err("it is so".into()),
            },
            Self::Panel(p) => {
                let now = squeezed(&format!("{:?}", g.panel));
                let same = now == *p || now.split('(').next() == Some(p);
                found(same, format!("the panel is {:?}", g.panel))
            }
            Self::Selected(op, n) => {
                let have = selected(g);
                found(op.holds(have, *n), format!("{have} selected"))
            }
            Self::Bag(i, op, n, who) => {
                let have = i64::from(bag(g, *who)?.count(*i));
                found(op.holds(have, *n), format!("{have} in the bag"))
            }
            Self::Worn(i, who) => {
                let worn = bag(g, *who)?.worn(*i);
                found(worn, format!("{} lies in the bag", i.name()))
            }
            Self::Note(s) => found(
                g.note.to_lowercase().contains(s),
                format!("the note is \"{}\"", g.note),
            ),
            Self::Aim(s) => found(
                aim(g).to_lowercase().contains(s),
                format!("the pointer says \"{}\"", aim(g)),
            ),
            Self::Menu(s) => found(menu(g, s), "no line of the menu says so".into()),
            Self::Text(s) => found(
                texts(g).any(|t| t.to_lowercase().contains(s)),
                "no known text says so".into(),
            ),
            Self::Hit(a) => match hit(g, seen.pointer) {
                Some(b) if named(b, a) => Ok(()),
                b => Err(format!("under the pointer lies {b:?}")),
            },
            Self::Count(a, op, n) => {
                let have = zones(g).iter().filter(|(_, b)| named(*b, a)).count() as i64;
                found(op.holds(have, *n), format!("{have} regions"))
            }
            Self::Turn(who) => {
                let now = g.units.get(g.current()).map_or("nobody", Unit::name);
                let fighting = g.phase != Phase::Explore;
                let ok = match who {
                    Name::Player => g.phase == Phase::Player,
                    Name::Foe => fighting && g.current() >= g.team(),
                    Name::Called(n) => fighting && now.eq_ignore_ascii_case(n),
                };
                found(ok, format!("{:?}, turn of {now}", g.phase))
            }
            Self::Phase(p) => found(
                format!("{:?}", g.phase) == *p,
                format!("the phase is {:?}", g.phase),
            ),
            Self::Fight(on) => found(
                (g.phase != Phase::Explore) == *on,
                format!("the phase is {:?}", g.phase),
            ),
            Self::Scene(on) => found(
                g.cinematic() == *on,
                format!(
                    "a scene {}",
                    if *on { "is not playing" } else { "is playing" }
                ),
            ),
            Self::Hp(name, op, n) => {
                let f = &g.units[called(g, name)?].f;
                let have = i64::from(f.health()) - i64::from(f.wounds);
                found(op.holds(have, *n), format!("{have} boxes left"))
            }
            Self::Moved(name) => {
                let i = called(g, name)?;
                let was = seen.places.get(i).ok_or("nobody has made a gesture yet")?;
                let far = distance(*was, g.units[i].at) / METRE;
                found(far > 0.1, format!("{name} moved {far:.2} m"))
            }
            Self::Ready(a) => {
                let act = known(g, a).ok_or_else(|| format!("nobody knows the action {a}"))?;
                found(g.usable(act), "the action is blocked".into())
            }
            Self::Region(a) => region(g, a, None).map(|_| ()),
            Self::Spot(name) => place(g, name).map(|_| ()),
        }
    }
}
/// Today only the leader takes orders. A later selection answers here.
fn selected(g: &Gate) -> i64 {
    i64::from(!g.units.is_empty())
}
/// "hero", "foe 2", "near" or a name. Living bearers of a name come first.
pub(super) fn called(g: &Gate, name: &str) -> Result<usize, String> {
    let nobody = || format!("nobody called {name} is here");
    let foe = name.strip_prefix("foe").map(str::trim);
    if name == "hero" && !g.units.is_empty() {
        return Ok(HERO);
    }
    if foe == Some("near") {
        return super::target::Target::NearestFoe.unit(g);
    }
    if let Some(n) = foe.and_then(|n| n.parse::<usize>().ok()) {
        let i = (g.team() + n).checked_sub(1).filter(|_| n > 0);
        return i.filter(|i| *i < g.units.len()).ok_or_else(nobody);
    }
    let mut all = (0..g.units.len()).filter(|&i| g.units[i].name().eq_ignore_ascii_case(name));
    let first = all.clone().next();
    all.find(|&i| g.units[i].alive())
        .or(first)
        .ok_or_else(nobody)
}
/// Finds the action of a name among the painted boxes, then among those that
/// need no box.
fn known(g: &Gate, name: &str) -> Option<Action> {
    use Action::*;
    let common = [
        End,
        Heal,
        Aim,
        Delay,
        Sprint,
        Interact,
        Next,
        Route,
        Guide,
        Supplies,
        Examine,
        ToggleTurns,
    ];
    zones(g)
        .into_iter()
        .map(|r| r.1)
        .chain(common)
        .chain(crate::gate::Item::ALL.iter().map(|i| Action::Item(*i)))
        .find(|a| named(*a, name))
}
/// The lines of an open menu, by the name of their action and by its tooltip.
fn menu(g: &Gate, words: &str) -> bool {
    let bare = squeezed(words);
    zones(g)
        .iter()
        .any(|(_, a)| squeezed(&format!("{a:?}")).contains(&bare))
        || tips(g).any(|t| t.to_lowercase().contains(words))
        || matches!(g.panel, crate::gate::Panel::Context(..))
            && (g.hud.world.menu.iter())
                .flat_map(|m| m.texts())
                .any(|t| t.to_lowercase().contains(words))
        || (g.menu_words().iter()).any(|t| t.to_lowercase().contains(words))
}
/// What the pointer means in the world: the deed, and the reason when it is
/// not possible.
fn aim(g: &Gate) -> String {
    let Some(aim) = &g.hud.world.aim else {
        return String::new();
    };
    let mut all = vec![g.deed_name(aim)];
    if let Some(c) = aim.chance {
        all.push(format!("{:.0}%", c * 100.));
    }
    all.extend(aim.reason().map(str::to_owned));
    all.extend(aim.warn.iter().cloned());
    all.extend(aim.why.iter().map(|w| w.1.to_owned()));
    all.join(". ")
}
fn tips(g: &Gate) -> impl Iterator<Item = &str> {
    let last = g.hud.last_tip.as_ref().map(|t| &t.1);
    [last, g.hud.pinned.as_ref()]
        .into_iter()
        .flatten()
        .flat_map(|t| std::iter::once(&t.title).chain(&t.lines))
        .map(String::as_str)
}
/// The canvas keeps no record of its letters. These are the texts the game
/// itself holds: notes, messages, tooltips, the log and the slots.
fn texts(g: &Gate) -> impl Iterator<Item = String> + '_ {
    [
        &g.note,
        &g.hud.bar_message,
        &g.hud.slot_message,
        &g.display.message,
    ]
    .into_iter()
    .cloned()
    .chain(g.history.iter().rev().take(12).cloned())
    .chain(tips(g).map(str::to_owned))
    .chain(g.menu_words())
    .chain(g.tip_words())
    .chain(
        g.hud
            .slots
            .iter()
            .map(|s| format!("{} {}", s.label, s.detail)),
    )
}
