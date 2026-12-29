//! How the game itself behaves.
use super::{
    super::super::{
        keys::{Habit, Reaction},
        level::Level,
    },
    Choice, Item, Kind, Source, free,
};
use crate::gate::party::Formation;

const SPEEDS: &[Choice] = &[("Normal", ""), ("Quick", ""), ("Fastest", "")];
const LEVELS: &[Choice] = &[
    (Level::Story.name(), Level::Story.hint()),
    (Level::Standard.name(), Level::Standard.hint()),
    (Level::Ruthless.name(), Level::Ruthless.hint()),
];
const ANSWERS: &[Choice] = &[
    ("Ask", "Ask before each attack."),
    ("Parry", "Parry by itself while you can."),
    ("Dodge", "Dodge by itself while you can."),
    ("Block", "Block by itself while you can."),
    ("Never", "Take every attack without a question."),
];
const HEALTH: &[Choice] = &[
    ("Standard", "As the rules have it."),
    ("Double", "Everybody can take twice as much."),
];
const TENS: &[Choice] = &[
    ("Specialties", "Only a specialty rolls a ten again."),
    ("Exploding", "Every ten is rolled again."),
];
const TILT: &[Choice] = &[
    ("Default", "The usual follow camera."),
    ("25°", "Look ahead along the street."),
    ("45°", "See faces and nearby ground."),
    ("65°", "Look down on the party."),
    ("80°", "Look almost straight down."),
];
const FORMATIONS: &[Choice] = &[
    ("Trail", "Follow each other in single file."),
    ("Wedge", "The leader goes first, flanked by two companions."),
    ("Pairs", "Two abreast, with the others close behind."),
    ("Line", "Spread out beside the leader on open ground."),
];

pub(super) const ITEMS: &[Item] = &[
    Item {
        id: "enemies",
        group: "Fight",
        name: "Foes",
        hint: "How well they fight. Their traits and health stay the same.",
        kind: Kind::Choice(LEVELS),
        source: Source::Level,
        write: |g, v| g.choose_level([Level::Story, Level::Standard, Level::Ruthless][v as usize]),
        blocked: free,
    },
    Item {
        id: "confirm",
        group: "Fight",
        name: "Second click confirms",
        hint: "The first click on a foe shows the strike, the second does it.",
        kind: Kind::Switch,
        source: Source::Settings(|s| s.confirm.into()),
        write: |g, v| g.tune(|s| s.confirm = v == 1),
        blocked: free,
    },
    Item {
        id: "foes",
        group: "Fight",
        name: "Enemy turns",
        hint: "How fast foes move and strike. Your own figures keep their pace.",
        kind: Kind::Choice(SPEEDS),
        source: Source::Settings(|s| s.foes as i32),
        write: |g, v| g.tune(|s| s.foes = v as usize),
        blocked: free,
    },
    Item {
        id: "answer",
        group: "Fight",
        name: "When you are attacked",
        hint: "What your people do against an attack.",
        kind: Kind::Choice(ANSWERS),
        source: Source::Keys(|k| match k.habit() {
            Habit::Ask => 0,
            Habit::Auto(r) => r as i32,
            Habit::Never => 4,
        }),
        write: |g, v| {
            g.set_answer(match v {
                1 => Habit::Auto(Reaction::Parry),
                2 => Habit::Auto(Reaction::Dodge),
                3 => Habit::Auto(Reaction::Block),
                4 => Habit::Never,
                _ => Habit::Ask,
            });
        },
        blocked: free,
    },
    Item {
        id: "pause",
        group: "World",
        name: "World waits",
        hint: "Nobody moves while a window is open. Always so in a fight.",
        kind: Kind::Switch,
        source: Source::Settings(|s| s.taste.pause.into()),
        write: |g, v| g.tune(|s| s.taste.pause = v == 1),
        blocked: free,
    },
    Item {
        id: "to_storage",
        group: "World",
        name: "Loot to the storage",
        hint: "What you take goes to the storage and not into the bag.",
        kind: Kind::Switch,
        source: Source::Settings(|s| s.taste.to_storage.into()),
        write: |g, v| g.tune(|s| s.taste.to_storage = v == 1),
        blocked: free,
    },
    Item {
        id: "hints",
        group: "World",
        name: "Hints",
        hint: "A line on the screen names a key when it helps. Each comes once.",
        kind: Kind::Switch,
        source: Source::Settings(|s| s.taste.hints.into()),
        write: |g, v| g.tune(|s| s.taste.hints = v == 1),
        blocked: free,
    },
    Item {
        id: "walk_keys",
        group: "World",
        name: "WASD moves the leader",
        hint: "Use your direction keys to walk. Arrow keys still pan the camera.",
        kind: Kind::Switch,
        source: Source::Settings(|s| s.taste.walking.into()),
        write: |g, v| g.tune(|s| s.taste.walking = v == 1),
        blocked: |g, v| {
            (v == 1 && !g.keys.walk_bound())
                .then_some("Choose New or Classic keys, or assign non-arrow directions.")
        },
    },
    Item {
        id: "formation",
        group: "World",
        name: "Party formation",
        hint: "Linked companions use single file where the formation will not fit.",
        kind: Kind::Choice(FORMATIONS),
        source: Source::Settings(|s| s.taste.formation as i32),
        write: |g, v| g.tune(|s| s.taste.formation = Formation::ALL[v as usize]),
        blocked: free,
    },
    Item {
        id: "tilt",
        group: "World",
        name: "Camera tilt",
        hint: "Starting angle. Drag the middle button up or down to adjust it as you play.",
        kind: Kind::Choice(TILT),
        source: Source::Settings(|s| i32::from(s.taste.tilt)),
        write: |g, v| g.tune(|s| s.taste.tilt = v as u8),
        blocked: free,
    },
    Item {
        id: "health",
        group: "New games only",
        name: "Health",
        hint: "Counts for the next game you start.",
        kind: Kind::Choice(HEALTH),
        source: Source::Settings(|s| s.double_health.into()),
        write: |g, v| g.tune(|s| s.double_health = v == 1),
        blocked: free,
    },
    Item {
        id: "tens",
        group: "New games only",
        name: "Tens",
        hint: "Counts for the next game you start.",
        kind: Kind::Choice(TENS),
        source: Source::Settings(|s| s.exploding.into()),
        write: |g, v| g.tune(|s| s.exploding = v == 1),
        blocked: free,
    },
];
