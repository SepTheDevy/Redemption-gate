//! What the conversation system needs from the rest of the game: the data it reads,
//! the world's things, the sound system, the screen and the script host. The engine implements them (m5-int); tests
//! use fakes. Every method takes `&self`: an implementation keeps its state behind interior mutability. Only
//! [`ConvScripts::deliver`] may call back into the conversation system (a callback's natives); the system never holds
//! its own state borrowed across that call.

use vtm_formats::voice::Voice;
use vtm_script::bridge::{Guid, InstanceId};
use vtm_script::events::{Event, ScriptHost};

/// A sound loaded for a line or an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedSound {
    /// The sound system's handle.
    pub id: u32,
    /// The stream length in ms.
    pub length_ms: u64,
    /// The resource locator of the file (the `voice` of the `dialogue` stream, `neutral dump` §6.3).
    pub locator: String,
}

/// Game data the conversations read.
pub trait ConvData {
    /// The line pieces of the conversation file requested as `file` (`conversation` §2, §3: request family
    /// "conversation", `nco` appended when the name has no extension, 1,023-byte pieces), `None` when not found.
    fn conversation_file(&self, file: &[u8]) -> Option<Vec<Vec<u8>>>;
    /// The voice-table lookup of a key.
    fn voice(&self, key: &[u8]) -> Voice;
    /// The string-table text of a key.
    fn text(&self, key: &[u8]) -> Vec<u8>;
    /// The main character's name: the running chronicle manifest's `SPEAKER` record; empty when no
    /// manifest was read (a level-mode start).
    fn main_character(&self) -> Vec<u8>;
    /// The `ForceSubtitles` option.
    fn force_subtitles(&self) -> bool;
}

/// The world's things as the conversations use them.
pub trait ConvWorld {
    /// The thing of a cast id (`natives thing` §3.1, the lookup of `GuidFromCastID`: party list, then the location's
    /// cast list, ASCII case ignored); 0 when none.
    fn cast_lookup(&self, name: &[u8]) -> Guid;
    /// `CONV_XFLAG_STOPACTORS`: every walker of the world stops once, at the next world update (natives_codex §7).
    fn stop_walkers(&self);
    /// Cancel the thing's current action.
    fn cancel_action(&self, thing: Guid);
    /// Stop the thing's walk.
    fn stop_walk(&self, thing: Guid);
    /// A motion request on the base layer at `speed`.
    fn play_motion(&self, thing: Guid, motion: i32, speed: i32);
    /// Whether the thing's motion set has the motion.
    fn has_motion(&self, thing: Guid, motion: i32) -> bool;
    /// Set or clear the actor flag `THING_AF2_CONVERSATION`.
    fn set_conversation_flag(&self, thing: Guid, on: bool);
    /// The thing returns to its idle animation.
    fn return_to_idle(&self, thing: Guid);
    /// Whether the thing is the player character (weapon rule of natives_codex §7).
    fn is_player_character(&self, thing: Guid) -> bool;
    /// Show or hide the player character's wielded weapon (`CONV_XFLAG_NOREMOVEWEAPONS`, `NORESTOREWEAPONS`).
    fn set_weapon_shown(&self, thing: Guid, shown: bool);
}

/// The sound system as the conversations use it.
pub trait ConvSound {
    /// Load `sound` (a voice-table sound name; empty for an unknown key) as a stream with its lip-sync file;
    /// `None` when the name is empty or no sound is found.
    fn load(&self, sound: &[u8]) -> Option<LoadedSound>;
    /// Start a loaded sound as a 2D, centred, streamed voice at `volume`.
    fn play(&self, sound: u32, volume: f32);
    /// Stop a voice started by [`ConvSound::play`] and free it. A voice that has finished by itself is only freed:
    /// the `sound` stream shows its `end` and no `stop`, one closing event per voice.
    fn stop(&self, sound: u32);
    /// Free a loaded sound that will not be played (the other offered answers, §5.3).
    fn release(&self, sound: u32);
    /// Start the lip synchronisation of `thing` with the voice of `sound`.
    fn start_lip_sync(&self, thing: Guid, sound: u32);
    /// Duck the music and ambient voices (single player), or end the duck; both first cut the music and ambient
    /// levels to whole percents and keep the cut levels ([`super::timing::cut_level`], §2.2, §7.6; natives_misc §4.4
    /// rule 2 revision 4: on every switch, so each start and each end can lower a level by one percent, O).
    fn set_ducked(&self, on: bool);
}

/// The conversation screen: the subtitle strip and the answer list.
pub trait ConvScreen {
    /// The start: close the escape menu, the HUD's status-bar pane, both description panes and the
    /// character, quest, inventory and discipline panes, the cursor of its normal kind, load the conversation pane
    /// without showing it, open the subtitle pane (untimed, on top, never hit by the cursor) with an empty strip.
    fn begin(&self);
    /// Append a line to the subtitle strip in `color`.
    fn add_subtitle(&self, text: &[u8], color: [u8; 3]);
    /// Append an answer to the answer list and show the conversation pane with the mouse cursor.
    fn add_answer(&self, text: &[u8]);
    /// Clear the answer list and hide the conversation pane and the cursor.
    fn clear_answers(&self);
    /// The end: clear the answer list, close the conversation pane and the subtitle pane, the cursor of its
    /// normal kind.
    fn end(&self);
}

/// The script host as the conversations use it.
pub trait ConvScripts {
    /// Whether the owner instance still exists.
    fn instance_exists(&self, id: InstanceId) -> bool;
    /// Deliver a `convreached`, `convchosen` or `convended` event to its owner.
    fn deliver(&self, event: &Event);
    /// A network game: the running conversation reached a node (action 0: `a` the
    /// node, `b` the event, `c` the speaker thing, `d` the duration), an answer was picked (1: `a` the answer's node, `b`
    /// the event, `c` the speaking thing, `d` the duration) or it ended (2: `a` the return value, `b` aborted), whatever
    /// its flags; `line` the node's speaker token (none for an answer) and key. Nothing in
    /// single player.
    #[allow(clippy::too_many_arguments)]
    fn net_progress(
        &self,
        action: u8,
        a: u32,
        b: u32,
        c: u32,
        d: u32,
        line: Option<(Option<&[u8]>, &[u8])>,
    ) {
        let _ = (action, a, b, c, d, line);
    }
}

impl ConvScripts for ScriptHost {
    fn instance_exists(&self, id: InstanceId) -> bool {
        self.instance(id).is_some()
    }

    fn deliver(&self, event: &Event) {
        ScriptHost::deliver(self, event);
    }
}
