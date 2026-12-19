//! Foley sets `.nag`: lines, entries, the event words and the summary.

use std::collections::BTreeSet;

use super::Assets;
use super::common::{
    KeywordShape, LineRule, SumValue, Summary, Unknown, Ws, fraction, member_lines, name_text,
    real_prefix, tokens,
};

/// The actor event words of the game's order: the 141 words the shipped files use, `swing2` (index 6, rev 4:
/// the mode-2 swing of a weapon, `combat` §3.3) and `hitkevlar` (index 14, rev 5: the hit event of material 7,
/// `combat` §1.2); no shipped file uses those two. The game's full order has 151 events: these 143 words and 8
/// unnamed places ([`UNUSED_INDICES`]; `VOLUMETEST` shares its list with `swing2`, `DISCIPLINESELECT` with
/// `hitkevlar`).
pub const ACTOR_EVENTS: [&str; 143] = [
    "create",
    "activate",
    "startmove",
    "stopmove",
    "moving",
    "swing",
    "swing2",
    "hitflesh",
    "hitstone",
    "hitmetal",
    "hitleather",
    "hitcloth",
    "hitmail",
    "hitmagic",
    "hitkevlar",
    "hitwood",
    "hitbone",
    "outofammo",
    "drop",
    "pickup",
    "wear",
    "remove",
    "use",
    "kiss",
    "kissattack",
    "detach",
    "suck",
    "bloodpointdrain",
    "walk_carpet",
    "walk_dirt",
    "walk_metal",
    "walk_puddle",
    "walk_snow",
    "walk_stone",
    "walk_street",
    "walk_wood",
    "walk_woodcreaky",
    "run_carpet",
    "run_dirt",
    "run_metal",
    "run_puddle",
    "run_snow",
    "run_stone",
    "run_street",
    "run_wood",
    "run_woodcreaky",
    "scuff_carpet",
    "scuff_dirt",
    "scuff_metal",
    "scuff_puddle",
    "scuff_snow",
    "scuff_stone",
    "scuff_street",
    "scuff_wood",
    "scuff_woodcreaky",
    "damage",
    "damage_electric",
    "damage_fire",
    "damage_sun",
    "damage_holy",
    "damage_cold",
    "damage_poison",
    "damage_disease",
    "death",
    "death_lethal",
    "death_aggravated",
    "death_electric",
    "death_fire",
    "death_sun",
    "death_holy",
    "death_cold",
    "death_poison",
    "death_disease",
    "death_bodyfall",
    "death_awaken",
    "anim_idle",
    "anim_idle2",
    "vox_alert",
    "vox_greet",
    "vox_fear",
    "vox_bored",
    "vox_taunt",
    "vox_worried",
    "vox_attack",
    "vox_critical",
    "vox_frenzy",
    "vox_unfrenzy",
    "vox_nearfrenzy",
    "vox_damage",
    "vox_damage_lethal",
    "vox_damage_aggravated",
    "vox_damage_electric",
    "vox_damage_fire",
    "vox_damage_sun",
    "vox_damage_holy",
    "vox_damage_cold",
    "vox_damage_poison",
    "vox_damage_disease",
    "vox_death",
    "vox_death_lethal",
    "vox_death_aggravated",
    "vox_death_electric",
    "vox_death_fire",
    "vox_death_sun",
    "vox_death_holy",
    "vox_death_cold",
    "vox_death_poison",
    "vox_death_disease",
    "staked",
    "unstaked",
    "vox_staked",
    "vox_unstaked",
    "flap",
    "vox_losthumanity",
    "vox_lostallhumanity",
    "vox_gainhumanity",
    "vox_lowhumanity",
    "vox_notenoughblood",
    "vox_lowblood",
    "vox_endfeed",
    "vox_endfeedwrist",
    "vox_endfeedkill",
    "vox_endfeedkillinnocent",
    "vox_cannotfeed",
    "vox_sated",
    "vox_feedchase",
    "vox_partyfeedok",
    "vox_partyfeedno",
    "vox_partyfeedstop",
    "vox_regroup",
    "vox_startfollow",
    "vox_stopfollow",
    "vox_attackmode",
    "vox_neutral",
    "vox_defendmode",
    "vox_attackmodeok",
    "vox_neutralok",
    "vox_defendmodeok",
    "vox_inventoryfull",
    "vox_cannotafford",
    "vox_newplayer",
    "vox_cannotwear",
    "vox_wakeup",
];

/// The UI events, in order: the k-th is the same event as the k-th actor event of the game's order.
pub const UI_EVENTS: [&str; 22] = [
    "BUTTONDEPRESS",
    "BUTTONRELEASE",
    "BUTTONROLLOVER",
    "LISTSELECTCHANGED",
    "LISTCURRENTCHANGED",
    "NEGATIVE",
    "VOLUMETEST",
    "AFTERPURCHASEDA",
    "AFTERPURCHASEMD",
    "AFTERSELLDA",
    "AFTERSELLMD",
    "CANTBUY",
    "CHARACTERCHANGE",
    "NEWDISCIPLINE",
    "DISCIPLINESELECT",
    "MPMESSAGE1",
    "MPMESSAGE2",
    "STMESSAGE1",
    "STMESSAGE2",
    "NEWRANK",
    "STPOSSESS",
    "STCREATEOBJ",
];

/// An event of a set: its position in the game's actor order (1-based; the 0-based index of the foley natives plus
/// one, [`Event::index`]). Positions 1..22 are shared with the UI events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Event(pub u16);

/// The number of events of the game's actor order.
pub const ACTOR_ORDER_LEN: usize = 151;

/// The 0-based indices of the 8 actor events that have no word here. The other
/// two events no shipped file uses are `swing2` (index 6, rev 4) and `hitkevlar` (index 14, rev 5), in
/// [`ACTOR_EVENTS`].
pub const UNUSED_INDICES: [u16; 8] = [56, 57, 76, 135, 142, 143, 146, 147];

impl Event {
    /// The 0-based index of the event in the game's actor order: the number the natives `CodexThing.PlayFoleyMode`
    /// and `CodexActor.PlayActorFoleyMode` take.
    pub fn index(self) -> u16 {
        self.0 - 1
    }

    /// The event the foley natives name by `index`: 0..150 in the game's actor order, unused places
    /// included; any other index (−1, 151, …) names no event.
    pub fn from_index(index: i64) -> Option<Event> {
        (0..ACTOR_ORDER_LEN as i64)
            .contains(&index)
            .then(|| Event(index as u16 + 1))
    }

    /// The actor event word of this event, `None` for an unused place.
    pub fn actor_word(self) -> Option<&'static str> {
        let i = self.index();
        (0..ACTOR_EVENTS.len())
            .find(|&k| actor_index(k) == i)
            .map(|k| ACTOR_EVENTS[k])
    }
}

/// The 0-based index in the game's order of the k-th (0-based) word of [`ACTOR_EVENTS`]: the 143
/// words fill the 151 indices in their order around the 8 [`UNUSED_INDICES`].
fn actor_index(k: usize) -> u16 {
    let mut i = k as u16;
    for &u in &UNUSED_INDICES {
        if u <= i {
            i += 1;
        }
    }
    i
}

/// The position (1-based) of the k-th word of [`ACTOR_EVENTS`] in the game's order.
fn actor_position(k: usize) -> u16 {
    actor_index(k) + 1
}

/// The event of a first token: the actor events, then the UI events, compared without regard to ASCII case.
pub fn event_of(word: &[u8]) -> Option<Event> {
    if let Some(i) = ACTOR_EVENTS
        .iter()
        .position(|e| e.as_bytes().eq_ignore_ascii_case(word))
    {
        return Some(Event(actor_position(i)));
    }
    UI_EVENTS
        .iter()
        .position(|e| e.as_bytes().eq_ignore_ascii_case(word))
        .map(|k| Event(k as u16 + 1))
}

/// Whether a word is a UI event.
pub fn is_ui_event(word: &[u8]) -> bool {
    UI_EVENTS
        .iter()
        .any(|e| e.as_bytes().eq_ignore_ascii_case(word))
}

/// Entry flags.
pub mod flag {
    pub const LOOPING: u8 = 1;
    pub const HIPRIORITY: u8 = 2;
    pub const LINKTOTHING: u8 = 4;
    pub const LINKTOPOS: u8 = 8;
    pub const LOCAL: u8 = 16;
    pub const TRUE3D: u8 = 32;
    pub const VOICE: u8 = 64;
}

/// The flag words with their bits.
pub const FLAG_WORDS: [(&str, u8); 7] = [
    ("looping", flag::LOOPING),
    ("hipriority", flag::HIPRIORITY),
    ("linktothing", flag::LINKTOTHING),
    ("linktopos", flag::LINKTOPOS),
    ("local", flag::LOCAL),
    ("true3d", flag::TRUE3D),
    ("voice", flag::VOICE),
];

/// One entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub event: Event,
    /// The sound token as written.
    pub sound: Vec<u8>,
    pub volume: f32,
    pub rate: f32,
    pub inner_range: f32,
    pub range: f32,
    pub flags: u8,
    /// Numeric values stored (0..4).
    pub numbers: usize,
    /// The flag words of the line (folded), in order.
    pub flag_words: Vec<String>,
}

/// A foley set with its line census.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FoleySet {
    pub entries: Vec<Entry>,
    pub data_lines: usize,
    /// Per data line with a known event: the event word (folded).
    pub event_lines: Vec<String>,
    pub ui_event_lines: usize,
    /// Entries dropped because no sound file was found.
    pub sound_missing: usize,
    pub unknown: Vec<Unknown>,
}

impl FoleySet {
    pub fn parse(bytes: &[u8], assets: &dyn Assets) -> FoleySet {
        let mut s = FoleySet::default();
        for line in member_lines(bytes, LineRule::L510) {
            if !is_data_line(&line) {
                continue;
            }
            s.data_lines += 1;
            let t = tokens(&line, Ws::Ws4);
            if is_ui_event(t[0]) {
                s.ui_event_lines += 1;
            }
            let Some(event) = event_of(t[0]) else {
                s.unknown
                    .push(Unknown::new(name_text(t[0]), "event", "line ignored"));
                continue;
            };
            s.event_lines.push(name_text(t[0]));
            let Some(sound) = t.get(1) else {
                s.unknown.push(Unknown::new(
                    format!("{} (no sound)", name_text(t[0])),
                    "event line",
                    "line ignored (no sound token)",
                ));
                continue;
            };
            if !assets.sound(sound) {
                s.sound_missing += 1;
                s.unknown.push(Unknown::new(
                    name_text(sound),
                    "sound not found",
                    "entry dropped",
                ));
                continue;
            }
            let mut e = Entry {
                event,
                sound: sound.to_vec(),
                volume: 0.75,
                rate: 1.0,
                inner_range: 200.0,
                range: 1000.0,
                flags: flag::LINKTOPOS,
                numbers: 0,
                flag_words: Vec::new(),
            };
            for tok in &t[2..] {
                if let Some((v, _)) = real_prefix(tok) {
                    let v = v as f32;
                    match e.numbers {
                        0 => e.volume = fraction(v),
                        1 => e.rate = v,
                        2 => e.inner_range = v,
                        3 => e.range = v,
                        _ => continue,
                    }
                    e.numbers += 1;
                    continue;
                }
                let Some(&(w, bit)) = FLAG_WORDS
                    .iter()
                    .find(|(w, _)| w.as_bytes().eq_ignore_ascii_case(tok))
                else {
                    s.unknown.push(Unknown::new(
                        name_text(tok),
                        "word after sound",
                        "word ignored",
                    ));
                    continue;
                };
                e.flag_words.push(w.to_string());
                match bit {
                    flag::LOCAL => e.flags &= !(flag::LINKTOPOS | flag::LINKTOTHING),
                    flag::LINKTOPOS | flag::LINKTOTHING => e.flags &= !flag::LOCAL,
                    _ => {}
                }
                e.flags |= bit;
            }
            s.entries.push(e);
        }
        s
    }

    /// The entries of an event, in file order.
    pub fn entries_of(&self, event: Event) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(move |e| e.event == event)
    }

    /// The number of distinct folded sound tokens among the kept entries.
    pub fn sounds_distinct(&self) -> usize {
        self.entries
            .iter()
            .map(|e| name_text(&e.sound))
            .collect::<BTreeSet<_>>()
            .len()
    }
}

/// The data-line rule of §2: not starting with `;`, at least one token (WS4).
pub fn is_data_line(line: &[u8]) -> bool {
    line.first() != Some(&b';') && !tokens(line, Ws::Ws4).is_empty()
}

/// The summary of §7: keyword shape plus `sounds_distinct` (which depends on the sound lookup).
pub fn summary(bytes: &[u8], assets: &dyn Assets) -> Summary {
    let mut shape = KeywordShape::new();
    for line in member_lines(bytes, LineRule::L510) {
        if is_data_line(&line) {
            shape.line(&tokens(&line, Ws::Ws4));
        }
    }
    let mut s = shape.finish();
    let set = FoleySet::parse(bytes, assets);
    s.put(
        "sounds_distinct",
        SumValue::Int(set.sounds_distinct() as i64),
    );
    s
}
