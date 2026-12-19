//! Story screens of the scripts over the live state: the episode texts of the chronicle manifest and the reading
//! screen of `Codex.ExecuteText` and note items (`natives codex` §9.1, `strings` §6,
//! `items` §5), and the script videos of `Codex.PlayVideo` (natives_codex §9.2,
//! `startup loop` §6.4).

use vtm_formats::strings::ntx::{EpisodeTexts, NtxFile, Overflow, PIECE, TextBlock};
use vtm_script::bridge::{Guid, InstanceId};

use super::{Handle, UiCommand};

/// The reading screen's layout (`ReadTextBox.nui`, a dialog pane) and its elements.
pub const READING_PANE: &str = "ReadTextBox.nui";
/// The paragraph box (word-wrapped, with its scroll bar).
pub const READING_TEXT: &str = "readTextBox";
/// The title box.
pub const READING_TITLE: &str = "mpReadTextTitle";
/// The level of the text's sound (natives codex rev 7 §9.1: the entry's SOUND field as a 2-D voice at level 0.8,
/// centred, not looped).
pub const READING_SOUND_VOLUME: f32 = 0.8;

/// Script-only state of the story screens.
#[derive(Default)]
pub struct StoryState {
    /// Full-screen videos are on (no `-nocutscenes`, scenario `videos: true`; startup_loop §6.3); set at the module
    /// start. Off: a script video is not played and its owner is told at once.
    pub videos_on: bool,
    /// The script video requested in this frame.
    pub video: Option<VideoRequest>,
    /// The script video playing now (its owner is told when it ends).
    pub playing: Option<VideoRequest>,
    /// The episode texts of the current manifest.
    pub texts: EpisodeTexts,
    /// The reading screen open now.
    pub reading: Option<Reading>,
}

/// A script video request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoRequest {
    pub owner: InstanceId,
    pub file: Vec<u8>,
    pub param: i32,
}

/// The open reading screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    /// The script instance that showed the text (`None`: a note item used, `items` §5).
    pub owner: Option<InstanceId>,
    pub reader: Guid,
    /// The text's sound while it plays (the sound system's voice handle).
    pub sound: Option<u32>,
}

/// One paragraph entry of the reading screen: its text and its colour.
pub type ParagraphLine = (Vec<u8>, [u8; 3]);

/// The lines the reading screen shows for a text (natives_codex rev 7 §9.1): the title, then one entry per paragraph in
/// file order with the paragraph's own colour. A paragraph keeps the line ends of its text lines;
/// whether they break the line in the box is open: the word-wrapping box gets them as spaces and the
/// paragraph's trailing line end is dropped ([`PARAGRAPH_DEFAULT`]).
pub fn reading_lines(block: &TextBlock) -> (Vec<u8>, Vec<ParagraphLine>) {
    let paragraphs = block
        .paragraphs
        .iter()
        .map(|p| {
            let mut t: Vec<u8> = p
                .text
                .iter()
                .filter(|&&b| b != b'\r')
                .map(|&b| if b == b'\n' { b' ' } else { b })
                .collect();
            while t.last() == Some(&b' ') {
                t.pop();
            }
            (t, paragraph_colour(p.colour))
        })
        .collect();
    (block.title.clone(), paragraphs)
}

/// The text colour of a paragraph's 32-bit COLOUR value: alpha, red, green, blue from the most
/// significant byte down (`natives codex` rev 8 §9.1, Q97: the packing of a message-log line's own colour, the
/// opaque red (255, 0, 0) of the death line; every shipped value is `0xFFFFFFFF`); alpha unused.
pub fn paragraph_colour(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// Named default (natives_codex rev 7 §9.1, open): the line ends kept in a paragraph do not break the line in the box.
pub const PARAGRAPH_DEFAULT: &str = "line ends as spaces in one word-wrapped entry per paragraph";

impl Handle {
    /// The module start: whether full-screen videos are on for this run.
    pub fn set_videos_on(&self, on: bool) {
        self.st().sys.story.videos_on = on;
    }

    /// A manifest load begins: every episode text is discarded.
    pub fn begin_episode_texts(&self) {
        self.st().sys.story.texts.begin_manifest();
    }

    /// The bytes of an episode-text file read for an `NTX` line: its blocks join the set (the first definition of a
    /// name wins, strings §6.1; lines in 2,046-byte pieces, the rest of a longer line the next line, §6.2).
    pub fn add_episode_texts(&self, bytes: &[u8]) {
        let pieces = vtm_formats::story_text::split_pieces(bytes, PIECE, Overflow::Split);
        let file = NtxFile::parse(&pieces);
        self.st().sys.story.texts.add(file);
    }

    /// `ExecuteText` and a note item (natives_codex §9.1, `items` §5): shows episode text `name` to `reader`
    /// in the reading screen. Every call switches the music duck on (also a failed one, whose duck stays, natives_misc
    /// §4.4 rule 2). `false` when a reading screen is open or the name is not a text of the current set. Opening it:
    /// the floating texts are cleared, every open pane closes, the camera returns to the follow camera, the screen
    /// opens with the text, its sound plays, and the game is paused until it closes (the UI's pause, `menus` §2.5).
    pub fn open_reading(&self, owner: Option<InstanceId>, reader: Guid, name: &[u8]) -> bool {
        vtm_game::rpg::conversation::ports::ConvSound::set_ducked(self, true);
        let block = {
            let st = self.st();
            if st.sys.story.reading.is_some() {
                return false;
            }
            st.sys.story.texts.get(name).cloned()
        };
        let Some(block) = block else {
            log::debug!(
                "ExecuteText {}: no episode text of that name",
                String::from_utf8_lossy(name)
            );
            return false;
        };
        self.st().sys.codex.float_texts.clear();
        self.camera_release();
        let sound = self.start_reading_sound(&block.sound);
        self.st().sys.story.reading = Some(Reading {
            owner,
            reader,
            sound,
        });
        let (title, paragraphs) = reading_lines(&block);
        self.0
            .ui
            .borrow_mut()
            .commands
            .push(UiCommand::Reading { title, paragraphs });
        true
    }

    /// The text's sound: a 2D streamed voice; `None` when
    /// the text has none or the file is missing (11 shipped texts are silent).
    fn start_reading_sound(&self, sound: &[u8]) -> Option<u32> {
        if sound.is_empty() {
            return None;
        }
        let snd = self.0.sound.borrow().clone()?;
        let name = String::from_utf8_lossy(sound).into_owned();
        let (h, _, _) = snd.borrow_mut().load_voice(&name)?;
        let t = self.st().t;
        let mut log = crate::hooks::EventLog::default();
        snd.borrow_mut()
            .play_voice(&mut log, t, h, READING_SOUND_VOLUME);
        self.st().streams.extend(log.events);
        Some(h)
    }

    /// Whether a reading screen is open (opened by a script or a note, until it closes).
    pub fn reading_open(&self) -> bool {
        self.st().sys.story.reading.is_some()
    }

    /// The reading screen closed (OK or the cancel key, natives_codex §9.1): the sound stops, the music is no longer
    /// ducked, and when the reader is an actor or player and the owner instance still exists, `textended(reader)` goes
    /// to the owner and the reader's capturers (contract §9). A used note item has no owner instance, so its closing
    /// sends no `textended` (rev 7; the duck still ends). The pause ends with the screen.
    pub fn reading_closed(&self) {
        let Some(r) = self.st().sys.story.reading.take() else {
            return;
        };
        if let Some(h) = r.sound
            && let Some(snd) = self.0.sound.borrow().clone()
        {
            let t = self.st().t;
            let mut log = crate::hooks::EventLog::default();
            snd.borrow_mut().stop_voice_stream(&mut log, t, h);
            snd.borrow_mut().release_voice(h);
            self.st().streams.extend(log.events);
        }
        vtm_game::rpg::conversation::ports::ConvSound::set_ducked(self, false);
        let reader_kind = vtm_game::services::seq::Things::thing_type(self, r.reader);
        let actor = matches!(
            reader_kind,
            Some(
                vtm_script::natives::seq::THING_TYPE_ACTOR
                    | vtm_script::natives::seq::THING_TYPE_PLAYER
            )
        );
        if let Some(owner) = r.owner
            && actor
            && self.host().is_some_and(|h| h.instance(owner).is_some())
        {
            self.deliver_now(&vtm_script::events::Event::textended(owner, r.reader));
            self.0.ui.borrow_mut().dirty = true;
        }
    }

    /// `PlayVideo` (natives_codex §9.2): with videos on, the request of this frame, played at the end of the frame; with
    /// videos off the owner is told at once (startup_loop §6.3), as before. Rev 8:
    /// the video takes the one request slot of the frame: an earlier video request is replaced and its owner never
    /// told, and a location request made earlier in the frame (`Jump`, `TakeExit`, a teleport use, …) is dropped.
    pub fn request_video(&self, owner: InstanceId, file: &[u8], param: i32) {
        // Rev 13 (natives_codex §9.2): with videos off the request is stored like any other (one request per frame)
        // and ends when it is carried out, in the requesting frame's end-of-frame work (or at the tick point of a
        // driver's request), where `videoended` is delivered ([`Handle::script_video_not_played`]).
        if !self.st().sys.story.videos_on {
            log::debug!(
                "PlayVideo {}: videos off, ends when carried out",
                String::from_utf8_lossy(file)
            );
        }
        if let Some(Some(dropped)) = self.locs(|l| l.take_request()) {
            log::debug!("PlayVideo: replaces the location request {dropped:?} of this frame");
        }
        let old = self.st().sys.story.video.replace(VideoRequest {
            owner,
            file: file.to_vec(),
            param,
        });
        if let Some(old) = old {
            log::debug!(
                "PlayVideo: replaces {} of this frame (its owner is not told)",
                String::from_utf8_lossy(&old.file)
            );
        }
    }

    /// A location request was stored in the one request slot: a video requested earlier
    /// in the frame is replaced (not played, its owner never told).
    pub fn location_requested(&self) {
        if let Some(v) = self.st().sys.story.video.take() {
            log::debug!(
                "PlayVideo {}: replaced by a later location request (its owner is not told)",
                String::from_utf8_lossy(&v.file)
            );
        }
    }

    /// The script video taken at the end of the frame was replaced by a request of the UI: it is not played and its
    /// owner is never told (rev 4 §6.4).
    pub fn script_video_dropped(&self) {
        self.st().sys.story.playing = None;
    }

    /// The end of the frame: the script video to play, its file name as given.
    pub fn take_script_video(&self) -> Option<String> {
        let mut st = self.st();
        let v = st.sys.story.video.take()?;
        let name = String::from_utf8_lossy(&v.file).into_owned();
        st.sys.story.playing = Some(v);
        Some(name)
    }

    /// The script video taken at the end of the frame (or at a tick point) is not played (videos off, a file that
    /// cannot be played): `videoended(param)` is delivered to its owner now, in the work that carries the request out
    /// (natives_codex §9.2 rev 13: its handler's natives belong to the requesting frame), if the instance exists.
    pub fn script_video_not_played(&self) {
        let Some(v) = self.st().sys.story.playing.take() else {
            return;
        };
        if self.host().is_some_and(|h| h.instance(v.owner).is_some()) {
            self.deliver_now(&vtm_script::events::Event::videoended(v.owner, v.param));
        }
    }

    /// The script video ended, was skipped or could not be played: `videoended(param)` goes to its owner, if the
    /// instance still exists (natives_codex §9.2: a destroyed owner gets nothing, I).
    pub fn script_video_ended(&self) {
        let Some(v) = self.st().sys.story.playing.take() else {
            return;
        };
        if self.host().is_some_and(|h| h.instance(v.owner).is_some()) {
            self.post(vtm_script::events::Event::videoended(v.owner, v.param));
        }
    }
}
