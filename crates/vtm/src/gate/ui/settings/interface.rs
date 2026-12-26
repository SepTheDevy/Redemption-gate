//! Sizes, places and looks of what lies over the world.
use super::{
    super::super::interface::{Adjust, INTERFACE_SIZE, TEXT_SIZE},
    super::screen::place::{LogSize, Part},
    Choice, Item, Kind, Source, Unit, free,
};

const LOGS: &[Choice] = &[
    ("Closed", "Only its handle stays."),
    ("Small", ""),
    ("Medium", ""),
    ("Tall", ""),
];
const ROWS: &[Choice] = &[("2", ""), ("3", ""), ("4", "")];
const SIDES: &[Choice] = &[
    ("Colour", ""),
    (
        "Colour and pattern",
        "Friend and foe differ without colour as well.",
    ),
];
const fn percent([least, most, step]: [u32; 3]) -> Kind {
    Kind::Slider {
        least: least as i32,
        most: most as i32,
        step: step as i32,
        unit: Unit::Percent,
    }
}
macro_rules! part {
    ($part:ident, $id:literal, $name:literal, $hint:literal) => {
        Item {
            id: $id,
            group: "Parts of the screen",
            name: $name,
            hint: $hint,
            kind: Kind::Switch,
            source: Source::Settings(|s| s.screen.shows(Part::$part).into()),
            write: |g, _| g.tune(|s| s.screen.toggle(Part::$part)),
            blocked: free,
        }
    };
}
macro_rules! switch {
    ($group:literal, $id:literal, $name:literal, $hint:literal, $($field:ident).+) => {
        Item {
            id: $id,
            group: $group,
            name: $name,
            hint: $hint,
            kind: Kind::Switch,
            source: Source::Settings(|s| s.$($field).+.into()),
            write: |g, v| g.tune(|s| s.$($field).+ = v == 1),
            blocked: free,
        }
    };
}

pub(super) const ITEMS: &[Item] = &[
    Item {
        id: "interface_size",
        group: "Size",
        name: "Interface size",
        hint: "Everything over the world, windows included. A small window limits it.",
        kind: percent(INTERFACE_SIZE),
        source: Source::Settings(|s| s.interface_size as i32),
        write: |g, v| g.tune(|s| s.interface_size = v as u32),
        blocked: free,
    },
    Item {
        id: "text_size",
        group: "Size",
        name: "Text size",
        hint: "Makes the longer texts bigger and leaves the rest alone.",
        kind: percent(TEXT_SIZE),
        source: Source::Settings(|s| s.text_size as i32),
        write: |g, v| g.tune(|s| s.text_size = v as u32),
        blocked: free,
    },
    Item {
        id: "rows",
        group: "Size",
        name: "Hotbar rows",
        hint: "More rows hold more moves, powers and items.",
        kind: Kind::Choice(ROWS),
        source: Source::Settings(|s| s.rows - 2),
        write: |g, v| {
            let by = v + 2 - g.settings.rows;
            g.adjust(Adjust::Rows(by));
        },
        blocked: free,
    },
    part!(
        Party,
        "show_party",
        "Party",
        "Portraits and health of your people."
    ),
    part!(
        Turns,
        "show_turns",
        "Turn order",
        "Who acts next in a fight."
    ),
    part!(
        Target,
        "show_target",
        "Target",
        "The foe you look at and your chance to hit."
    ),
    part!(Map, "show_map", "Map", "The small map in the corner."),
    part!(Goal, "show_goal", "Goal", "What to do next."),
    part!(Log, "show_log", "Log", "What happened in the fight."),
    part!(
        Word,
        "show_word",
        "Messages",
        "Short words such as Your turn or Game saved."
    ),
    part!(
        Dock,
        "show_dock",
        "Bar",
        "Moves, powers and items. All keys work without it."
    ),
    switch!(
        "Layout",
        "swapped",
        "Swap portrait and End turn",
        "The portrait on the right of the bar, End turn on the left.",
        screen.swapped
    ),
    Item {
        id: "log_open",
        group: "Layout",
        name: "Height of the log",
        hint: "How much of the fight you can read at once.",
        kind: Kind::Choice(LOGS),
        source: Source::Settings(|s| s.screen.log as i32),
        write: |g, v| g.tune(|s| s.open_log(LogSize::ALL[v as usize])),
        blocked: free,
    },
    Item {
        id: "locked",
        group: "Layout",
        name: "Lock the bar",
        hint: "Unlock to drag dividers or fill an empty middle slot.",
        kind: Kind::Switch,
        source: Source::Settings(|s| s.locked.into()),
        write: |g, _| g.adjust(Adjust::Lock),
        blocked: free,
    },
    switch!(
        "Look",
        "goal_mark",
        "Goal marker on the maps",
        "Marks where the current goal is, on the maps and in the world.",
        objective
    ),
    switch!(
        "Look",
        "rising",
        "Rising numbers",
        "Damage and healing float up over a figure.",
        taste.rising
    ),
    switch!(
        "Look",
        "less_motion",
        "Less movement",
        "Windows and marks appear at once and nothing floats or shakes.",
        taste.less_motion
    ),
    Item {
        id: "patterns",
        group: "Look",
        name: "Marks of the sides",
        hint: "How friend and foe are told apart.",
        kind: Kind::Choice(SIDES),
        source: Source::Settings(|s| s.taste.patterns.into()),
        write: |g, v| g.tune(|s| s.taste.patterns = v == 1),
        blocked: free,
    },
];
