//! The settings window without its picture: one table of everything the player
//! can set, and what he can do with it. A page lists its part of the table in
//! the order of the window. A choice acts at once and goes to the place on the
//! disk it always had.
use super::super::{Gate, interface::Settings, keys::Keys};
use std::sync::LazyLock;

mod change;
mod controls;
mod game;
mod interface;
mod picture;
mod safe;
mod sound;
mod taste;
#[cfg(test)]
pub(in crate::gate) mod tests;
pub use change::Undo;
#[allow(unused_imports)] // the window draws them
pub use safe::{Rescue, Way, shown_size};
pub use taste::Taste;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Picture,
    Interface,
    Controls,
    Sound,
    Game,
}
impl Page {
    pub const ALL: [Self; 5] = [
        Self::Picture,
        Self::Interface,
        Self::Controls,
        Self::Sound,
        Self::Game,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Picture => "Picture",
            Self::Interface => "Interface",
            Self::Controls => "Controls",
            Self::Sound => "Sound",
            Self::Game => "Game",
        }
    }
    /// The settings of the page. The keys have a list of their own, see
    /// [`Keys::book`](super::super::keys::Keys::book).
    fn items(self) -> &'static [Item] {
        match self {
            Self::Picture => picture::ITEMS,
            Self::Interface => interface::ITEMS,
            Self::Controls => controls::ITEMS,
            Self::Sound => sound::ITEMS,
            Self::Game => game::ITEMS,
        }
    }
}

/// One of several values: its name and a sentence about it, which may be empty.
pub type Choice = (&'static str, &'static str);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Percent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 0 is off, 1 is on.
    Switch,
    /// The value is the place in the list.
    Choice(&'static [Choice]),
    Slider {
        least: i32,
        most: i32,
        step: i32,
        unit: Unit,
    },
}
impl Kind {
    /// The nearest value this kind can hold.
    fn fit(self, v: i32) -> i32 {
        match self {
            Self::Switch => v.clamp(0, 1),
            Self::Choice(list) => v.clamp(0, list.len() as i32 - 1),
            Self::Slider {
                least, most, step, ..
            } => (least + (v.clamp(least, most) - least + step / 2) / step * step).min(most),
        }
    }
    fn step(self) -> i32 {
        match self {
            Self::Slider { step, .. } => step,
            _ => 1,
        }
    }
    /// The value in words.
    pub fn text(self, v: i32) -> String {
        match self {
            Self::Switch => if v == 0 { "Off" } else { "On" }.into(),
            Self::Choice(list) => list.get(v as usize).map_or("", |c| c.0).into(),
            Self::Slider { unit, .. } => match unit {
                Unit::Percent => format!("{v}%"),
            },
        }
    }
}
/// Where a value is kept.
enum Source {
    /// interface.json
    Settings(fn(&Settings) -> i32),
    /// controls.json
    Keys(fn(&Keys) -> i32),
    /// How well the enemies fight: the running campaign has its own choice.
    Level,
    /// The mode the window has, or the one it was just asked for.
    Window,
}
struct Item {
    id: &'static str,
    /// The heading above it. Settings of one group follow each other.
    group: &'static str,
    name: &'static str,
    hint: &'static str,
    kind: Kind,
    source: Source,
    /// Changes the value with all its effects and saves it.
    write: fn(&mut Gate, i32),
    /// Why a value cannot be chosen now.
    blocked: fn(&Gate, i32) -> Option<&'static str>,
}
/// For settings that always work.
const fn free(_: &Gate, _: i32) -> Option<&'static str> {
    None
}
impl Item {
    fn find(id: &str) -> Option<&'static Self> {
        (Page::ALL.iter().flat_map(|p| p.items())).find(|i| i.id == id)
    }
    fn read(&self, g: &Gate) -> i32 {
        match self.source {
            Source::Settings(read) => read(&g.settings),
            Source::Keys(read) => read(&g.keys),
            Source::Level => g.shown_level() as i32,
            Source::Window => g.display.request.unwrap_or(g.settings.mode) as i32,
        }
    }
    fn start(&self, new: &Start) -> i32 {
        match self.source {
            Source::Settings(read) => read(&new.0),
            Source::Keys(read) => read(&new.1),
            Source::Level => new.0.level as i32,
            Source::Window => new.0.mode as i32,
        }
    }
    fn row(&self, page: Page, g: &Gate, new: &Start) -> Row {
        let (value, start) = (self.read(g), self.start(new));
        let open: Vec<bool> = match self.kind {
            Kind::Choice(list) => (0..list.len() as i32)
                .map(|v| (self.blocked)(g, v).is_none())
                .collect(),
            _ => vec![],
        };
        Row {
            id: self.id,
            page,
            group: self.group,
            name: self.name,
            hint: self.hint,
            kind: self.kind,
            value,
            start,
            text: self.kind.text(value),
            changed: value != start,
            blocked: (self.blocked)(g, value),
            open,
        }
    }
}
/// The values of a new player. An open page compares with them every picture.
struct Start(Settings, Keys);
static START: LazyLock<Start> = LazyLock::new(|| Start(Settings::default(), Keys::default()));
/// One setting as the window shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: &'static str,
    pub page: Page,
    pub group: &'static str,
    pub name: &'static str,
    /// One sentence that says what it does.
    pub hint: &'static str,
    pub kind: Kind,
    pub value: i32,
    /// The value of a new player.
    pub start: i32,
    pub text: String,
    pub changed: bool,
    /// Why it does nothing on this computer.
    pub blocked: Option<&'static str>,
    /// Which of the choices can be taken now. Empty for the other kinds.
    pub open: Vec<bool>,
}
impl Row {
    fn holds(&self, words: &[String]) -> bool {
        let mut text = format!(
            "{} {} {} {} {}",
            self.page.name(),
            self.group,
            self.name,
            self.hint,
            also(self.id)
        );
        if let Kind::Choice(list) = self.kind {
            for (name, _) in list {
                text = format!("{text} {name}");
            }
        }
        let text = text.to_lowercase();
        words.iter().all(|w| text.contains(w.as_str()))
    }
}
/// What else a player may call a setting when he searches it.
fn also(id: &str) -> &'static str {
    match id {
        "interface_size" => {
            "ui hud scale scaling zoom letters font bigger larger smaller too small"
        }
        "text_size" => "letters font words reading bigger larger smaller too small scale",
        "rows" => "action bar slots",
        "log_open" => "combat log messages size",
        "locked" => "action bar hotbar move slots",
        "patterns" => "colour color blind outlines shapes",
        "screen" => "display resolution full screen monitor",
        "window" => "display resolution screen",
        "sync" => "vsync tearing fps frame rate",
        "rays" => "raytracing rt graphics performance fps shadows",
        "dlss" => "upscaling graphics performance fps",
        "world_detail" => "upscaling retina camera graphics performance fps",
        "textures" => "graphics hd quality",
        "sound" => "audio mute volume loud",
        "music" | "effects" | "voice" | "voices" | "interface" => "audio volume loud quiet",
        "names" => "labels highlight items loot",
        "tips" => "hover delay info",
        "enemies" => "difficulty hard easy ai",
        "confirm" => "double click attack mistake",
        "foes" => "speed combat faster animation skip",
        "answer" => "defense defend dodge parry automatic reaction",
        "pause" => "time stop inventory",
        "walk_keys" => "walk keyboard movement controls pan camera directions",
        "formation" => "party group marching order followers spacing",
        "tilt" => "angle pitch camera zoom",
        "to_storage" => "chest camp pick up",
        "hints" => "tutorial help tips",
        "health" => "difficulty hit points life",
        "tens" => "dice difficulty roll",
        _ => "",
    }
}
/// The words of a search, in any order.
pub fn words(query: &str) -> Vec<String> {
    query
        .to_lowercase()
        .split_whitespace()
        .map(Into::into)
        .collect()
}

impl Gate {
    /// The settings of one page, in the order of the window.
    pub(in crate::gate) fn settings_page(&self, page: Page) -> Vec<Row> {
        let rows = page.items().iter();
        rows.map(|i| i.row(page, self, &START)).collect()
    }
    /// Every setting that has all the words, from all pages.
    pub(in crate::gate) fn find_settings(&self, query: &str) -> Vec<Row> {
        let words = words(query);
        let mut rows: Vec<_> = (Page::ALL.into_iter())
            .flat_map(|p| self.settings_page(p))
            .collect();
        rows.retain(|r| r.holds(&words));
        rows
    }
    /// The value of one setting, by its name in the table.
    pub(in crate::gate) fn setting(&self, id: &str) -> Option<i32> {
        Item::find(id).map(|i| i.read(self))
    }
}
