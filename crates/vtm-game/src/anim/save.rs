//! Saved games: per thing with an animated model only the action layer's clip and options, and only when that
//! clip has `endpause` or is finished; loading plays it on the action layer at speed 30 starting on its last frame.
//!
//! In the files the clip is the model record's overlay animation with its flag word (`save` rev 11 §4.1
//! "Overlay flag word", `animation` rev 16 §12 "The saved option word"; Q160 answered): the options of the clip's
//! motion-set row as bits, plus the finished mark and "start on last frame". O: the five words of the golden saves
//! (`record_words.tsv` part `overlay`): 81 = `noloop endpause nofadein`, 4113 = `noloop endpause`
//! + finished, 4369 = `noloop endpause variable` + finished.

use vtm_formats::nms::{self, MotionSet};

use super::clip::{ClipError, ClipLibrary, ClipSource};
use super::motion::GAME_SPEED;
use super::player::{ClipOptions, LayerId, Player};
use super::random::RandomSource;

/// Save rev 11 §4.1: the bit of the overlay flag word for `noloop`.
pub const WORD_NOLOOP: u32 = 0x1;
/// The bit for `movespeed`.
pub const WORD_MOVESPEED: u32 = 0x2;
/// The bit for `highpriority`.
pub const WORD_HIGHPRIORITY: u32 = 0x4;
/// The bit for `lowpriority`.
pub const WORD_LOWPRIORITY: u32 = 0x8;
/// The bit for `endpause`.
pub const WORD_ENDPAUSE: u32 = 0x10;
/// The bit for `endtag`.
pub const WORD_ENDTAG: u32 = 0x20;
/// The bit for `nofadein`.
pub const WORD_NOFADEIN: u32 = 0x40;
/// The bit for `nofadeout`.
pub const WORD_NOFADEOUT: u32 = 0x80;
/// The bit for `variable`.
pub const WORD_VARIABLE: u32 = 0x100;
/// The bit for `special`.
pub const WORD_SPECIAL: u32 = 0x400;
/// The bit "start on last frame": set by a load, and kept when a clip restored by a load is saved again.
pub const WORD_START_ON_LAST: u32 = 0x800;
/// The bit for a clip held at its end (the layer's finished mark, §3.1, §5.4).
pub const WORD_FINISHED: u32 = 0x1000;
/// The bit for `fidget`.
pub const WORD_FIDGET: u32 = 0x2000;

/// The options with a bit in the word (save rev 11 §4.1). "Keep root rotation" is not a motion-set option and has
/// none.
const WORD_OPTIONS: [(ClipOptions, u32); 12] = [
    (ClipOptions::NOLOOP, WORD_NOLOOP),
    (ClipOptions::MOVESPEED, WORD_MOVESPEED),
    (ClipOptions::HIGHPRIORITY, WORD_HIGHPRIORITY),
    (ClipOptions::LOWPRIORITY, WORD_LOWPRIORITY),
    (ClipOptions::ENDPAUSE, WORD_ENDPAUSE),
    (ClipOptions::ENDTAG, WORD_ENDTAG),
    (ClipOptions::NOFADEIN, WORD_NOFADEIN),
    (ClipOptions::NOFADEOUT, WORD_NOFADEOUT),
    (ClipOptions::VARIABLE, WORD_VARIABLE),
    (ClipOptions::SPECIAL, WORD_SPECIAL),
    (ClipOptions::START_ON_LAST, WORD_START_ON_LAST),
    (ClipOptions::FIDGET, WORD_FIDGET),
];

/// The animation state a saved game keeps for one thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedAction {
    /// The clip name as requested.
    pub clip: Vec<u8>,
    pub options: ClipOptions,
    /// The layer is held at the clip's end.
    pub finished: bool,
}

impl SavedAction {
    /// The overlay flag word of the save files (save rev 11 §4.1): every motion-set option of the clip, "start on last
    /// frame" when a load started it, and the finished mark.
    pub fn word(&self) -> u32 {
        let mut w = WORD_OPTIONS
            .iter()
            .filter(|(o, _)| self.options.has(*o))
            .fold(0, |w, (_, bit)| w | bit);
        if self.finished {
            w |= WORD_FINISHED;
        }
        w
    }

    /// The saved state of a model record's overlay animation and flag word (the inverse of [`SavedAction::word`]; bits
    /// that name no option are ignored).
    pub fn from_word(clip: &[u8], word: u32) -> SavedAction {
        let options = WORD_OPTIONS
            .iter()
            .filter(|(_, bit)| word & bit != 0)
            .fold(ClipOptions::NONE, |a, (o, _)| a.with(*o));
        SavedAction {
            clip: clip.to_vec(),
            options,
            finished: word & WORD_FINISHED != 0,
        }
    }
}

/// VERIFICATION Q180 (m8-saverepair), named default: the motion whose clip a dead actor is given when its saved record
/// holds no overlay animation. `combat` §12.1 chooses the death motion from how
/// the actor died (`deathstaked`, `deathdrained`, `deathquick`, `deahtsun`, else `deathslow`), which the record does not
/// keep; the default is `deathslow`, the motion a death falls back to.
pub const REPAIR_DEATH_MOTION: &str = "deathslow";

/// The death clip a dead actor without a saved overlay animation is given (`save repair` §3, Q180
/// default): the first entry of motion [`REPAIR_DEATH_MOTION`] in the actor's motion set (no random draw among a run of
/// equal keys, `nms` §5), with that entry's options, held at its end as a killed actor's death clip is saved.
/// `None` when the set has no such entry.
pub fn death_action(set: &MotionSet) -> Option<SavedAction> {
    let (id, head) = nms::motion_id(REPAIR_DEATH_MOTION.as_bytes())?;
    let e = set.entries.iter().find(|e| e.id == id && e.head == head)?;
    Some(SavedAction {
        clip: e.clip_name(),
        options: ClipOptions::from_motion_flags(e.flags),
        finished: true,
    })
}

/// What a save stores for a player, `None` when nothing is stored.
pub fn save_action(p: &Player) -> Option<SavedAction> {
    let a = p.action.as_ref()?;
    (a.options.has(ClipOptions::ENDPAUSE) || a.finished).then(|| SavedAction {
        clip: a.clip.name.clone(),
        options: a.options,
        finished: a.finished,
    })
}

/// Restores a saved action: the clip on the action layer at speed
/// 30 with the saved options plus "start on last frame", so it starts at its last frame. A `variable` clip makes the
/// speed draw of §4.3 at this start (one draw per such record, in the order the records are read). With the finished
/// mark the clip is held there and never advances (no tag fires again); without it an `endpause` clip holds at its
/// last frame from its first update, and a clip with neither ends at its first update. The layer keeps "start on
/// last frame", so a later save writes it in the word.
///
/// The record is read with the thing, before anything chooses its clips: a restored thing is not brought alive again
/// and its base clip is chosen once the world and the party are read. So no layer holds a
/// clip when the overlay starts and the start makes no cross-fade; a cross-fade state the caller's player
/// already had is kept as it was.
pub fn restore_action<S: ClipSource>(
    p: &mut Player,
    clips: &mut ClipLibrary<S>,
    saved: &SavedAction,
    rng: &mut dyn RandomSource,
) -> Result<(), ClipError> {
    let clip = clips.get(&saved.clip)?;
    let (weight, keep_root) = (p.weight, p.keep_root);
    let source = std::mem::take(&mut p.fade_source);
    p.start(
        LayerId::Action,
        clip,
        GAME_SPEED,
        saved.options.with(ClipOptions::START_ON_LAST),
        rng,
    );
    p.weight = weight;
    p.keep_root = keep_root;
    p.fade_source = source;
    if saved.finished {
        p.set_finished(LayerId::Action);
    }
    Ok(())
}
