//! The levels and the switch for everything.
use super::{
    super::{
        super::{Gate, menu::Audio},
        sounds::Sound as Heard,
    },
    Item, Kind, Source, Unit, free,
};

const LEVEL: Kind = Kind::Slider {
    least: 0,
    most: 100,
    step: 5,
    unit: Unit::Percent,
};
macro_rules! level {
    ($n:literal, $id:literal, $name:literal, $hint:literal) => {
        Item {
            id: $id,
            group: "Volume",
            name: $name,
            hint: $hint,
            kind: LEVEL,
            source: Source::Settings(|s| s.audio.values[$n].into()),
            write: |g, v| sound(g, |a| a.values[$n] = v as u8),
            blocked: free,
        }
    };
}
pub(super) const ITEMS: &[Item] = &[
    Item {
        id: "sound",
        group: "Volume",
        name: "Sound",
        hint: "Turns everything off and on again.",
        kind: Kind::Switch,
        source: Source::Settings(|s| (!s.audio.muted).into()),
        write: |g, v| sound(g, |a| a.muted = v == 0),
        blocked: free,
    },
    level!(0, "master", "Master", "The volume of everything together."),
    level!(1, "music", "Music", "Music of the places and fights."),
    level!(2, "dialogue", "Dialogue", "Spoken words."),
    level!(3, "effects", "Effects", "Steps, blows, shots and powers."),
    level!(4, "ambience", "Ambience", "Wind, water, fire and crowds."),
    Item {
        id: "interface",
        group: "Volume",
        name: "Interface",
        hint: "Buttons, windows and items.",
        kind: LEVEL,
        source: Source::Settings(|s| s.audio.interface.into()),
        write: |g, v| {
            sound(g, |a| a.interface = v as u8);
            g.hear(Heard::Level);
        },
        blocked: free,
    },
];

fn sound(g: &mut Gate, f: impl FnOnce(&mut Audio)) {
    g.tune(|s| f(&mut s.audio));
    g.apply_audio();
}
