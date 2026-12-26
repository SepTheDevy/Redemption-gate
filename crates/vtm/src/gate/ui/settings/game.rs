//! How the game itself behaves.
use super::{
    super::super::{
        keys::{Habit, Reaction},
        level::Level,
    },
    Choice, Item, Kind, Source, free,
};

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
