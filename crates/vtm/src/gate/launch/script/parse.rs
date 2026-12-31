//! Reads the text of a script. Nothing here knows the game's state, so every
//! mistake in a file is found before the first level loads.
use super::super::*;
use super::expect::Condition;
use super::target::Target;
use crate::gate::frenzy::Spur;
use crate::gate::prague::dialogue::Cue;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub no: usize,
    pub text: String,
    pub cmd: Command,
}
/// A key with its modifiers, held in the order they are written.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Chord {
    pub mods: Vec<Dik>,
    pub key: Dik,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Start {
    Title,
    Mine,
    Training,
    Camp,
    Chapter(u8),
    /// A room of the first act by its name, and whether the mines are free.
    Prague(String, bool),
    /// The place and the moment where this conversation begins by itself.
    Before(Cue),
    Save(String),
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Probe {
    Click(Target),
    Key(Chord),
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Command {
    Start(Start),
    Company(Vec<Person>),
    Seed(u64),
    /// About this much experience to spend.
    Learned(u32),
    NewScreen,
    /// The player's own settings and keys go along, from the folder with their saves.
    Settings(String),
    Step(u32),
    Size(u32, u32),
    Shapes,
    Move(Target),
    Button(MouseButton, bool, Option<Target>),
    Click {
        target: Target,
        button: MouseButton,
        times: u8,
        mods: Vec<Dik>,
    },
    Drag {
        from: Target,
        to: Target,
        slow: bool,
        mods: Vec<Dik>,
    },
    Key(Chord),
    Hold(Chord, u32),
    /// A key that stays down or is let go, for pictures of what it shows.
    Stay(Chord, bool),
    Type(String),
    Wheel(i32, Option<Target>),
    Wait(u32),
    Until(Condition, u32),
    Expect(Condition),
    Shot(String),
    /// A moving picture under this name, or the end of the one that runs.
    Film(Option<String>),
    /// A conversation of the room the script stands in.
    Scene(Cue),
    CostOn,
    CostReport(String),
    Response(Probe),
    Random(u32, u64),
    Stand(f32, Target),
    SkipScene,
    /// The test window with this many things on each side.
    Crowd(usize),
    /// The Beast breaks loose in whoever is in control.
    Beast(Spur),
    /// The blood pool of whoever is in control.
    Blood(u8),
    /// The wounds somebody has already taken.
    Wounds(u8, Target),
    Regions,
    Life,
}
impl Command {
    /// The commands that choose the starting point of a run.
    pub fn opens(&self) -> bool {
        matches!(
            self,
            Self::Start(_)
                | Self::Company(_)
                | Self::Seed(_)
                | Self::Learned(_)
                | Self::NewScreen
                | Self::Settings(_)
        )
    }
}

pub(super) fn read(text: &str) -> Result<Vec<Line>, String> {
    let mut lines: Vec<Line> = vec![];
    for (i, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let text = plain(raw);
        if text.is_empty() {
            continue;
        }
        let cmd = command(text).map_err(|e| format!("line {}: {e}   [{text}]", i + 1))?;
        if cmd == Command::Shapes && lines.iter().any(|l| l.cmd == Command::Shapes) {
            return Err(format!("line {}: \"shapes\" may stand only once", i + 1));
        }
        if let Command::Step(_) = cmd
            && lines.iter().any(|l| !l.cmd.opens())
        {
            return Err(format!("line {}: \"step\" belongs at the top", i + 1));
        }
        lines.push(Line {
            no: i + 1,
            text: text.into(),
            cmd,
        });
    }
    if lines.is_empty() {
        return Err("the script holds no command".into());
    }
    Ok(lines)
}
/// Drops a remark, unless the two strokes stand inside quotes.
fn plain(raw: &str) -> &str {
    let mut quoted = false;
    let mut last = ' ';
    for (i, c) in raw.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '/' if last == '/' && !quoted => return raw[..i - 1].trim(),
            _ => {}
        }
        last = c;
    }
    raw.trim()
}

fn command(text: &str) -> Result<Command, String> {
    let (word, rest) = split(text);
    let none = |c: Command| {
        if rest.is_empty() {
            Ok(c)
        } else {
            Err(format!("\"{word}\" takes nothing after it"))
        }
    };
    Ok(match word {
        "title" => return none(Command::Start(Start::Title)),
        "mine" => return none(Command::Start(Start::Mine)),
        "training" => return none(Command::Start(Start::Training)),
        "camp" => return none(Command::Start(Start::Camp)),
        "chapter" => Command::Start(Start::Chapter(number(rest, "a chapter number")?)),
        "before" => Command::Start(Start::Before(
            Cue::named(rest).ok_or_else(|| format!("no conversation is called \"{rest}\""))?,
        )),
        "prague" => {
            let (room, later) = match rest.split_once(' ') {
                Some((room, "later")) => (room, true),
                Some(_) => return Err("write a room of Prague, then perhaps \"later\"".into()),
                None => (rest, false),
            };
            Command::Start(Start::Prague(filled(room, "a room of Prague")?, later))
        }
        "save" => Command::Start(Start::Save(filled(rest, "a file")?)),
        "company" => Command::Company(
            rest.split([' ', ','])
                .filter(|s| !s.is_empty())
                .map(person)
                .collect::<Result<_, _>>()?,
        ),
        "new-screen" => return none(Command::NewScreen),
        "settings" => Command::Settings(filled(rest, "a folder")?),
        "xp" => Command::Learned(number(rest, "experience")?),
        "seed" => Command::Seed(number::<u64>(rest, "a seed")?.max(1)),
        "step" => match number(rest, "milliseconds")? {
            n @ 5..=100 => Command::Step(n),
            _ => return Err("a frame lasts 5 to 100 ms".into()),
        },
        "size" => {
            let (w, h) = rest.split_once('x').ok_or("write the size as 1280x720")?;
            let (w, h): (u32, u32) = (number(w, "a width")?, number(h, "a height")?);
            if !(320..=5120).contains(&w) || !(240..=2880).contains(&h) {
                return Err("the size must lie between 320x240 and 5120x2880".into());
            }
            Command::Size(w, h)
        }
        "shapes" => return none(Command::Shapes),
        "move" => Command::Move(Target::read(rest)?),
        "press" | "release" => {
            let (b, at) = button(rest);
            let at = (!at.is_empty()).then(|| Target::read(at)).transpose()?;
            Command::Button(b, word == "press", at)
        }
        "click" | "double" | "right" => {
            let (rest, mods) = modifiers(rest);
            Command::Click {
                target: Target::read(rest)?,
                button: if word == "right" {
                    MouseButton::Right
                } else {
                    MouseButton::Left
                },
                times: 1 + u8::from(word == "double"),
                mods,
            }
        }
        "drag" | "marquee" => {
            let (rest, mods) = modifiers(rest);
            let (from, to) = rest.split_once("->").ok_or("write it as A -> B")?;
            Command::Drag {
                from: Target::read(from)?,
                to: Target::read(to)?,
                slow: word == "marquee",
                mods,
            }
        }
        "key" => Command::Key(chord(rest)?),
        "hold" => {
            let (k, ms) = last(rest).ok_or("write it as hold KEY 500")?;
            Command::Hold(chord(k)?, number(ms, "milliseconds")?)
        }
        "down" | "up" => Command::Stay(chord(rest)?, word == "down"),
        "type" => Command::Type(unquoted(&filled(rest, "a text")?).into()),
        "wheel" => {
            let (n, at) = split(rest);
            let at = (!at.is_empty()).then(|| Target::read(at)).transpose()?;
            Command::Wheel(number(n, "notches")?, at)
        }
        "wait" => Command::Wait(number(rest, "milliseconds")?),
        "until" => {
            let (c, ms) = last(rest).ok_or("write it as until CONDITION 3000")?;
            Command::Until(Condition::read(c)?, number(ms, "the longest wait in ms")?)
        }
        "expect" => Command::Expect(Condition::read(rest)?),
        "shot" => Command::Shot(name(rest)?),
        "film" => Command::Film((rest != "end").then(|| name(rest)).transpose()?),
        "scene" => Command::Scene(
            // A page is a talk with a number.
            rest.strip_prefix("Document ")
                .and_then(|n| n.trim().parse().ok().map(Cue::Document))
                .or_else(|| Cue::named(rest))
                .ok_or_else(|| format!("no conversation is called \"{rest}\""))?,
        ),
        "cost" => match split(rest) {
            ("on", "") => Command::CostOn,
            ("report", n) => Command::CostReport(name(n)?),
            _ => return Err("write \"cost on\" or \"cost report NAME\"".into()),
        },
        "response" => Command::Response(match split(rest) {
            ("key", k) => Probe::Key(chord(k)?),
            // Keys are written in capitals, so END is a key and End an action.
            _ if rest == rest.to_ascii_uppercase() && chord(rest).is_ok() => {
                Probe::Key(chord(rest)?)
            }
            _ => Probe::Click(Target::read(rest)?),
        }),
        "random" => {
            let (n, seed) = split(rest);
            Command::Random(number(n, "a count")?, number(seed, "a seed")?)
        }
        "stand" => {
            let (m, at) = split(rest);
            Command::Stand(number(m, "metres")?, Target::read(at)?)
        }
        "skip" if rest == "scene" => Command::SkipScene,
        "crowd" => Command::Crowd(number(rest, "how many things")?),
        "beast" => Command::Beast(match rest {
            "hunger" => Spur::Taste,
            "rage" => Spur::Wound,
            "terror" => Spur::Burned,
            _ => return Err("hunger, rage or terror is missing".into()),
        }),
        "blood" => Command::Blood(number(rest, "blood")?),
        "wounds" => {
            let (n, who) = split(rest);
            Command::Wounds(number(n, "a count")?, Target::read(who)?)
        }
        "regions" => return none(Command::Regions),
        "life" => return none(Command::Life),
        _ => return Err(format!("unknown command \"{word}\"")),
    })
}
pub(super) fn split(s: &str) -> (&str, &str) {
    let s = s.trim();
    s.split_once(char::is_whitespace)
        .map_or((s, ""), |(a, b)| (a, b.trim()))
}
fn last(s: &str) -> Option<(&str, &str)> {
    s.trim()
        .rsplit_once(char::is_whitespace)
        .map(|(a, b)| (a.trim(), b))
}
pub(super) fn number<T: std::str::FromStr>(s: &str, what: &str) -> Result<T, String> {
    s.trim().parse().map_err(|_| {
        if s.trim().is_empty() {
            format!("{what} is missing")
        } else {
            format!("\"{}\" is not {what}", s.trim())
        }
    })
}
pub(super) fn filled(s: &str, what: &str) -> Result<String, String> {
    if s.is_empty() {
        Err(format!("{what} is missing"))
    } else {
        Ok(s.into())
    }
}
/// Names become file names, so they stay plain.
fn name(s: &str) -> Result<String, String> {
    let s = filled(s, "a name")?;
    if s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        Ok(s)
    } else {
        Err("use only letters, digits and - in a name".into())
    }
}
pub(super) fn unquoted(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(s)
}
pub(super) fn person(s: &str) -> Result<Person, String> {
    use Person::*;
    [Christof, Wilhem, Serena, Erik, Pink, Lily, Samuel]
        .into_iter()
        .find(|p| p.name().eq_ignore_ascii_case(s))
        .ok_or_else(|| format!("nobody is called \"{s}\""))
}
fn button(s: &str) -> (MouseButton, &str) {
    match split(s) {
        ("left", r) => (MouseButton::Left, r),
        ("right", r) => (MouseButton::Right, r),
        ("middle", r) => (MouseButton::Middle, r),
        _ => (MouseButton::Left, s),
    }
}
fn modifier(s: &str) -> Option<Dik> {
    Some(match s.to_ascii_lowercase().as_str() {
        "ctrl" => Dik::LCONTROL,
        "shift" => Dik::LSHIFT,
        "alt" => Dik::LMENU,
        _ => return None,
    })
}
/// Takes the words ctrl, shift and alt from the end of a line.
fn modifiers(mut s: &str) -> (&str, Vec<Dik>) {
    let mut found = vec![];
    while let Some((a, b)) = last(s)
        && let Some(m) = modifier(b)
    {
        found.insert(0, m);
        s = a;
    }
    (s, found)
}
pub(super) fn chord(s: &str) -> Result<Chord, String> {
    let parts: Vec<_> = s.trim().split('+').map(str::trim).collect();
    let (key, mods) = parts.split_last().ok_or("a key is missing")?;
    let mods = mods
        .iter()
        .map(|m| modifier(m).ok_or_else(|| format!("\"{m}\" is not ctrl, shift or alt")))
        .collect::<Result<_, _>>()?;
    let upper = key.to_ascii_uppercase();
    let key = match upper.as_str() {
        "CTRL" => Some(Dik::LCONTROL),
        "SHIFT" => Some(Dik::LSHIFT),
        "ALT" => Some(Dik::LMENU),
        "ESC" => Some(Dik::ESCAPE),
        n => Dik::from_key_name(n),
    }
    .filter(|k| k.to_scancode().is_some())
    .ok_or_else(|| format!("unknown key \"{key}\""))?;
    Ok(Chord { mods, key })
}
