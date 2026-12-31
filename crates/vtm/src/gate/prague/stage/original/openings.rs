//! How a room opens before the first word: out of the dark, on a view, with somebody at prayer.
//!
//! The scripts do this once, on the first visit, and then call for their conversation. The Gate
//! keeps its own story, so it asks the script for the opening when it has queued the conversation.
use super::*;

/// The opening of a room that leads to a conversation.
struct Opening {
    cue: Cue,
    class: &'static str,
    /// The mark by which the script knows that it has been here. The Gate knows better.
    once: Option<i32>,
    /// The script tells the whole scene. No conversation follows.
    whole: bool,
}

const fn opening(cue: Cue, class: &'static str, once: Option<i32>) -> Opening {
    Opening {
        cue,
        class,
        once,
        whole: false,
    }
}

const OPENINGS: [Opening; 9] = [
    opening(Cue::Recovery, "CNVT_3_3", Some(12)),
    opening(Cue::Report, "STHM_6_1", Some(71)),
    opening(Cue::Residents, "OTDY_6_1", Some(22)),
    opening(Cue::Reunion, "CTDY_6_1", Some(17)),
    opening(Cue::Siege, "CNVT_7_1", Some(14)),
    opening(Cue::Awaken, "HAVN_7_4", None),
    opening(Cue::Fealty, "UNIV_7_7", None),
    opening(Cue::OldTownWalk, "OLDT_7_7", Some(27)),
    Opening {
        whole: true,
        ..opening(Cue::Street, "OTDY_4_1", Some(43))
    },
];

/// The moment of silence between the last blow of a fight and the first word after it.
fn silence(cue: Cue) -> u32 {
    match cue {
        Cue::Collapse | Cue::Cry => 2_000,
        // The beaten serpent writhes once before she is asked for her heart.
        Cue::HeartChoice => 2_600,
        _ => 0,
    }
}

/// How long nobody speaks before a conversation.
fn pause(cue: Cue) -> u32 {
    match cue {
        Cue::AfterFeed => passer::PARTS,
        _ => silence(cue),
    }
}

impl Gate {
    /// Opens the room the way its script does.
    pub(super) fn script_opens(&mut self, h: &Handle, cue: Cue) {
        self.story.originals.whole = false;
        if cue == Cue::Witness {
            return self.script_calls_later(h, "CNVT_7_1", 2, 3_000);
        }
        let Some(opening) = OPENINGS.iter().find(|o| o.cue == cue) else {
            return;
        };
        self.open_originals(h);
        let own = &mut self.story.originals;
        let Some(script) = own.script_of(opening.class) else {
            return;
        };
        (own.asked, own.path) = (None, None);
        if let Some(mark) = opening.once {
            let mark = self.campaign.flag(mark);
            self.campaign.journey.story.marks.remove(&mark);
        }
        self.stop(h);
        log::debug!("original: {} opens on {cue:?}", opening.class);
        let args = [self.player_id(), 0].map(Value::Int);
        let event = ("beginscene", "(II)V");
        let told = self.tell_script(h, script, Mode::Scene, event, &args);
        self.follow_script_path(h);
        self.story.originals.whole = told && opening.whole;
    }

    /// Sets a timer of a script that leads to the next conversation.
    fn script_calls_later(&mut self, h: &Handle, class: &str, id: i32, left: i32) {
        self.open_originals(h);
        self.stop(h);
        let own = &mut self.story.originals;
        if let Some(script) = own.script_of(class) {
            // What it called for before is over.
            (own.asked, own.path) = (None, None);
            own.timers.push(Timer {
                script: SCRIPT + script as i32,
                id,
                left,
                args: [0.; 4],
                mode: Mode::Scene,
            });
        }
    }

    /// Whether a fight has just ended and its field is still in view. The scene opens after that.
    pub(in crate::gate) fn field_in_view(&self) -> bool {
        self.story.queued.is_some_and(|cue| silence(cue) > 0)
    }

    /// Whether it is still too quiet for the first word.
    pub(super) fn script_pauses(&self, cue: Cue) -> bool {
        self.story.originals.waited < pause(cue)
    }

    /// Ends a scene that its script has told alone. True when `cue` was one.
    pub(in crate::gate) fn script_told(&mut self, h: &Handle, cue: Cue) -> bool {
        if !std::mem::take(&mut self.story.originals.whole) {
            return false;
        }
        self.settle_script(h);
        self.story.originals.asked = None;
        self.story.queued = None;
        self.release_shot(h);
        self.finish_talk(h, cue, b"", 0);
        true
    }
}
