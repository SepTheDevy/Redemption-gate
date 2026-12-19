//! The start-up video sequence as the engine's [`StartupVideos`] hook: the video
//! clock of the frame, the skip keys and the `video` stream events
//! around [`vtm_game::sequences::boot::BootSequence`].

use std::time::Instant;

use vtm_game::sequences::boot::{BootSequence, VideoNote, VideoSource};
use vtm_platform::input::{Dik, Input};
use vtm_trace::dump::{Event, Src, VideoEvent, VideoOp};

use crate::hooks::{Ctx, StartupVideos, VideoFrame};

/// The start-up videos of a run.
pub struct StartupSequence<S> {
    seq: BootSequence<S>,
    /// Origin of the monotonic video clock of normal play.
    origin: Instant,
}

impl<S: VideoSource> StartupSequence<S> {
    pub fn new(source: S) -> StartupSequence<S> {
        StartupSequence {
            seq: BootSequence::new(source),
            origin: Instant::now(),
        }
    }

    /// The sequence (its video picture, its source).
    pub fn sequence(&self) -> &BootSequence<S> {
        &self.seq
    }

    /// The video clock during the current frame: under test mode the pinned frame clock, frame ×
    /// step ms, read without advancing the per-frame read counter (so the game's own readings do not change); in
    /// normal play the engine's monotonic millisecond clock.
    fn now(&self, ctx: &mut Ctx) -> i64 {
        let clock = ctx.clock.clock_mut();
        match clock.pins() {
            Some(p) => {
                let frame = i64::try_from(clock.frame()).unwrap_or(i64::MAX / 64);
                i64::from(p.ms_base) + i64::from(p.step_ms) * frame
            }
            None => i64::try_from(self.origin.elapsed().as_millis()).unwrap_or(i64::MAX),
        }
    }
}

/// Whether ESCAPE or SPACE was newly pressed since the last video frame (§6.2: a press that is new in the frame;
/// mouse buttons and other keys do not skip). Takes the buffered key events.
fn skip_pressed(input: &mut Input) -> bool {
    input
        .take_key_events()
        .events
        .iter()
        .any(|e| e.down && (e.dik == Dik::ESCAPE || e.dik == Dik::SPACE))
}

fn record(ctx: &mut Ctx, notes: Vec<VideoNote>) {
    for n in notes {
        let (op, file, w, h, frames) = match n {
            VideoNote::Start { file, w, h } => (VideoOp::Start, file, w, h, None),
            VideoNote::End { file, w, h, frames } => (VideoOp::End, file, w, h, Some(frames)),
        };
        ctx.events.push(Event::Video(VideoEvent {
            t: ctx.t,
            src: Src::Engine,
            op,
            file,
            w,
            h,
            frames,
        }));
    }
}

impl<S: VideoSource> StartupVideos for StartupSequence<S> {
    fn begin(&mut self, ctx: &mut Ctx) -> bool {
        let now = self.now(ctx);
        let notes = self.seq.begin(now);
        record(ctx, notes);
        self.seq.playing()
    }

    fn frame(&mut self, ctx: &mut Ctx) -> VideoFrame {
        let skip = skip_pressed(ctx.input);
        if skip {
            // The press is consumed: the input state is cleared, so it acts on nothing that comes next and a key
            // held down does not skip the next video.
            ctx.input.release_all();
            let _ = ctx.input.take_focus_lost();
        }
        let now = self.now(ctx);
        let f = self.seq.frame(now, skip);
        record(ctx, f.notes);
        VideoFrame {
            presented: f.shown,
            finished: f.finished,
        }
    }

    fn picture(&self) -> Option<&[u8]> {
        Some(self.seq.picture())
    }

    fn begin_script(&mut self, ctx: &mut Ctx, name: &str) -> bool {
        // startup_loop §6.4: a script video plays as a start-up video does (pacing, skip keys, `video` stream
        // events), alone, with picture row offset 25.
        let now = self.now(ctx);
        let notes = self
            .seq
            .begin_one(name, vtm_game::sequences::boot::SCRIPT_VIDEO_COPY_Y, now);
        record(ctx, notes);
        self.seq.playing()
    }
}
