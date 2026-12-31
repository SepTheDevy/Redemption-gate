//! The talk gestures of the game, sorted by what they say. Models with the same skeleton can use each other's clips,
//! and the number of bones names the skeleton.
use super::super::reading::Tone;

/// A part of a clip in frames, 30 a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Clip {
    pub name: &'static str,
    pub from: u16,
    pub to: u16,
}

impl Clip {
    pub const fn ms(self) -> u32 {
        (self.to - self.from) as u32 * 1000 / 30
    }
}

/// A gesture for some moods, and how strong a sentence must be for it.
#[derive(Clone, Copy, Debug)]
pub struct Gesture {
    pub clip: Clip,
    pub tones: &'static [Tone],
    pub force: f32,
}

/// What a skeleton can do in a talk.
#[derive(Clone, Copy, Debug)]
pub struct Repertoire {
    pub talk: &'static [Gesture],
    /// Kneels or bows.
    pub fealty: Option<Clip>,
    /// Both arms say no.
    pub refuse: Option<Clip>,
    /// Hands to the chest.
    pub startled: Option<Clip>,
}

const fn clip(name: &'static str, from: u16, to: u16) -> Clip {
    Clip { name, from, to }
}
const fn when(name: &'static str, frames: u16, force: f32, tones: &'static [Tone]) -> Gesture {
    Gesture {
        clip: clip(name, 0, frames),
        tones,
        force,
    }
}

use Tone::{Calm, Grief, Question, Tale, Threat, Wonder};

const NOBODY: Repertoire = Repertoire {
    talk: &[],
    fealty: None,
    refuse: None,
    startled: None,
};

/// Christof and most of the men.
const MEN: Repertoire = Repertoire {
    talk: &[
        when("christof_talk_long", 149, 0., &[Calm, Tale, Question]),
        when("christof_talk_short1", 49, 0., &[Calm]),
        when("christof_talk_short2", 49, 0., &[Calm, Question]),
        when("sumnermontague_talk", 149, 0., &[Calm, Question, Tale]),
        when("fredvarney_talk", 159, 0., &[Question, Tale]),
        when("mendel_talk", 119, 0., &[Calm, Tale]),
        when("bartender_talk", 199, 0., &[Calm]),
        when("fatherleopold_talk", 239, 0., &[Tale]),
        when("udolpho_talk", 158, 0., &[Calm, Tale]),
        when("christof_talk_wpurpose", 149, 0.3, &[Threat, Tale, Wonder]),
        when("cosmas_talk_aggressive", 99, 0.45, &[Threat]),
        when("archbishoptalkangry", 134, 0.62, &[Threat]),
        Gesture {
            clip: clip("christof_menacing", 8, 55),
            tones: &[Threat],
            force: 0.78,
        },
        when("christof_talk_distraught", 149, 0.3, &[Grief]),
        when("christof_talk_wpassion1", 249, 0.35, &[Wonder, Grief]),
        when("christof_talk_wpassion2", 249, 0.35, &[Wonder]),
    ],
    fealty: Some(clip("christof_bowfealty2", 10, 62)),
    ..NOBODY
};

const WOMEN: Repertoire = Repertoire {
    talk: &[
        when("serena_talk", 149, 0., &[Calm, Tale]),
        when("anezka_talk", 149, 0., &[Calm, Tale, Question]),
        when("lilytalk_long2", 149, 0., &[Calm, Question]),
        when("lucretia_talkcalm", 139, 0., &[Calm, Tale]),
        when("lucretia_talkangry", 139, 0.5, &[Threat]),
        when("unornatalk", 179, 0.35, &[Threat]),
        when("anezkantalk_wpassion1", 359, 0.35, &[Grief]),
        when("lily_hands2heart", 359, 0.5, &[Grief, Wonder]),
        when("anezkantalk_wpassion2", 359, 0.35, &[Wonder]),
    ],
    startled: Some(clip("anezkatakenaback", 0, 149)),
    ..NOBODY
};

/// Pink, Garinol, Count Orsi and Allesandro.
const LEAN_MEN: Repertoire = Repertoire {
    talk: &[
        when("pink_talk", 149, 0., &[Calm, Tale, Question]),
        when("garinol_talk", 149, 0., &[Calm, Tale, Question, Wonder]),
        when("orsi_talk", 238, 0.2, &[Tale, Threat, Wonder]),
        when("allesandro_talk", 99, 0., &[Calm, Threat]),
    ],
    refuse: Some(clip("pink_justsayno", 0, 59)),
    ..NOBODY
};

const SAMUEL: Repertoire = Repertoire {
    talk: &[
        when("samuel_talk_long", 149, 0., &[Calm, Tale, Question, Threat]),
        when("josef_talk", 149, 0., &[Calm, Tale, Wonder]),
        when("josef_talk2", 149, 0., &[Tale, Threat, Question]),
    ],
    ..NOBODY
};

/// The gestures of a model. `file` is its name without folder and extension.
pub fn of(file: &str, bones: usize) -> &'static Repertoire {
    // These stand in a way that no other clip begins with.
    const OWN_STANCE: &[&str] = &[
        "erik",
        "hank",
        "otto",
        "interpolagent",
        "virstania",
        "alexandra",
        "ecaterina",
        "emeliagerard",
    ];
    if OWN_STANCE.iter().any(|m| file.eq_ignore_ascii_case(m)) {
        return &NOBODY;
    }
    match bones {
        40 => &MEN,
        48 => &WOMEN,
        35 => &LEAN_MEN,
        37 => &SAMUEL,
        _ => &NOBODY,
    }
}

/// Every clip that a talk can ask for, with its number of bones.
pub fn all() -> impl Iterator<Item = (usize, Clip)> {
    [(40, &MEN), (48, &WOMEN), (35, &LEAN_MEN), (37, &SAMUEL)]
        .into_iter()
        .flat_map(|(bones, r)| {
            let more = [r.fealty, r.refuse, r.startled].into_iter().flatten();
            r.talk
                .iter()
                .map(|g| g.clip)
                .chain(more)
                .map(move |c| (bones, c))
        })
}
