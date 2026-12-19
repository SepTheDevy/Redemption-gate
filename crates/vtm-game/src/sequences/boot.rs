//! The start-up video sequence.
//!
//! Two full-screen videos play from frame 0: `logo.bik` (picture row offset 0), then `trailer.bik` (row offset 25).
//! Once per game frame the playing video runs the game's loop of video §8: wait; when it is time, decode the
//! current frame, copy it into the 640 × 480 video picture and show it; after frame N the video ends. The next video
//! is opened in the frame in which the previous one ends or is skipped and is first waited on in the next frame.
//! When the last video ends, is skipped, or the next one cannot be opened, the sequence is finished and the
//! main menu opens in that same frame.
//!
//! The sequence is engine-agnostic: the caller passes the video clock reading of the frame and
//! whether a skip key was newly pressed, and turns the [`VideoNote`]s into `video` stream events. Videos come
//! from a [`VideoSource`]: [`DataVideos`] finds them through the data roots and decodes them with FFmpeg;
//! [`HeaderVideos`] steps through header values only (frame pacing without decoding).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use vtm_platform::fs::GameFs;
use vtm_platform::fs::roots::{AssetKind, DataRoots};
use vtm_video::bik::BinkHeader;
use vtm_video::bink::{Playback, SharedMixer, Step, VideoSystem};
use vtm_video::ffi::Ffmpeg;
use vtm_video::yuv::{COPY_ALL, SURFACE_32};

/// The full-screen video picture: a 640 × 480 image (startup_loop §4).
pub const PICTURE_WIDTH: usize = 640;
pub const PICTURE_HEIGHT: usize = 480;
/// Bytes per pixel of the picture (32-bit surface, bytes B, G, R, 0; video §5).
pub const PICTURE_BPP: usize = 4;

/// One video of the start-up sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartupVideo {
    /// File name in the `video` folder.
    pub name: &'static str,
    /// Picture row the decoded frame is copied to.
    pub copy_y: u32,
}

/// The start-up videos in order.
pub const STARTUP_VIDEOS: [StartupVideo; 2] = [
    StartupVideo {
        name: "logo.bik",
        copy_y: 0,
    },
    StartupVideo {
        name: "trailer.bik",
        copy_y: 25,
    },
];

/// An opened full-screen video.
pub struct OpenedVideo {
    /// Resource locator of the file.
    pub locator: String,
    pub playback: Playback,
}

/// Where full-screen videos come from.
pub trait VideoSource {
    /// Opens a video of the `video` folder by file name at video clock reading `now`; `None` when it cannot be
    /// opened (missing, not Bink 1, no decoder).
    fn open(&mut self, name: &str, now: i64) -> Option<OpenedVideo>;
}

/// What a frame of the sequence did that the `video` stream records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoNote {
    /// The video was opened.
    Start { file: String, w: u32, h: u32 },
    /// The video ended or was skipped after `frames` frames were shown.
    End {
        file: String,
        w: u32,
        h: u32,
        frames: u64,
    },
}

/// One frame of the sequence.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BootFrame {
    /// A video frame was copied into the picture and is shown in this frame.
    pub shown: bool,
    /// The sequence is over: the main menu opens in this frame.
    pub finished: bool,
    /// Video starts and ends of this frame, in order.
    pub notes: Vec<VideoNote>,
}

struct Playing {
    copy_y: u32,
    locator: String,
    playback: Playback,
    shown: u64,
}

impl Playing {
    fn end_note(&self) -> VideoNote {
        let (w, h) = self.playback.size();
        VideoNote::End {
            file: self.locator.clone(),
            w,
            h,
            frames: self.shown,
        }
    }
}

/// The picture row offset of a script video (startup_loop §6.4).
pub const SCRIPT_VIDEO_COPY_Y: u32 = 25;

/// The start-up video sequence; it also plays a script video alone ([`BootSequence::begin_one`]).
pub struct BootSequence<S> {
    source: S,
    /// The videos of the running sequence (file name, row offset): [`STARTUP_VIDEOS`] or one script video.
    list: Vec<(String, u32)>,
    /// Index into `list` of the next video to open.
    next: usize,
    playing: Option<Playing>,
    picture: Vec<u8>,
}

impl<S: VideoSource> BootSequence<S> {
    pub fn new(source: S) -> BootSequence<S> {
        BootSequence {
            source,
            list: Vec::new(),
            next: 0,
            playing: None,
            picture: vec![0; PICTURE_WIDTH * PICTURE_HEIGHT * PICTURE_BPP],
        }
    }

    /// Frame 0 with videos on: opens the first video at video clock reading `now`. Afterwards [`Self::playing`]
    /// tells whether it could be opened; if not, the main menu opens in frame 0 and the second video is not tried.
    pub fn begin(&mut self, now: i64) -> Vec<VideoNote> {
        let list = STARTUP_VIDEOS
            .iter()
            .map(|v| (v.name.to_string(), v.copy_y))
            .collect();
        self.begin_list(list, now)
    }

    /// A full-screen video played alone (a script video, startup_loop §6.4): `name` opened at video clock reading
    /// `now` with picture row offset `copy_y`, then paced and skipped by [`Self::frame`] as a start-up video; the
    /// sequence is finished when it ends or is skipped. Afterwards [`Self::playing`] tells whether it could be opened.
    pub fn begin_one(&mut self, name: &str, copy_y: u32, now: i64) -> Vec<VideoNote> {
        self.begin_list(vec![(name.to_string(), copy_y)], now)
    }

    fn begin_list(&mut self, list: Vec<(String, u32)>, now: i64) -> Vec<VideoNote> {
        let mut notes = Vec::new();
        self.list = list;
        self.next = 0;
        self.playing = None;
        self.start_next(now, &mut notes);
        notes
    }

    /// Whether a video is playing.
    pub fn playing(&self) -> bool {
        self.playing.is_some()
    }

    /// The source of the videos.
    pub fn source(&self) -> &S {
        &self.source
    }

    /// The video picture: 640 × 480 pixels, bytes B, G, R, 0, rows top first; cleared (black) when a video starts.
    pub fn picture(&self) -> &[u8] {
        &self.picture
    }

    /// Opens the next video of the sequence; false (nothing playing) when there is none or it cannot be opened.
    fn start_next(&mut self, now: i64, notes: &mut Vec<VideoNote>) -> bool {
        self.playing = None;
        let Some((name, copy_y)) = self.list.get(self.next).cloned() else {
            return false;
        };
        self.next += 1;
        let Some(opened) = self.source.open(&name, now) else {
            log::warn!("full-screen video {name} cannot be opened");
            self.next = self.list.len();
            return false;
        };
        // A full-screen video starts on a cleared display.
        self.picture.fill(0);
        let (w, h) = opened.playback.size();
        notes.push(VideoNote::Start {
            file: opened.locator.clone(),
            w,
            h,
        });
        self.playing = Some(Playing {
            copy_y,
            locator: opened.locator,
            playback: opened.playback,
            shown: 0,
        });
        true
    }

    /// Ends the playing video (closed: its sound stops at once) and opens the next one in the same frame.
    /// Returns whether the sequence is finished.
    fn end_and_advance(&mut self, now: i64, notes: &mut Vec<VideoNote>) -> bool {
        if let Some(p) = self.playing.take() {
            notes.push(p.end_note());
            p.playback.close();
        }
        !self.start_next(now, notes)
    }

    /// One game frame in video mode at video clock reading `now`. `skip`: ESCAPE or SPACE was newly pressed in this
    /// frame: the playing video ends at once without a further picture.
    pub fn frame(&mut self, now: i64, skip: bool) -> BootFrame {
        let mut out = BootFrame::default();
        let Some(p) = self.playing.as_mut() else {
            out.finished = true;
            return out;
        };
        let ended = if skip {
            true
        } else {
            match p.playback.game_step(now, false) {
                Ok(Step::Wait) => false,
                Ok(Step::Show { last, .. }) => {
                    let pitch = PICTURE_WIDTH * PICTURE_BPP;
                    p.playback.copy(
                        &mut self.picture,
                        pitch,
                        PICTURE_HEIGHT,
                        0,
                        i64::from(p.copy_y),
                        SURFACE_32 | COPY_ALL,
                    );
                    p.shown += 1;
                    out.shown = true;
                    last
                }
                Err(e) => {
                    // Not a case of the shipped data; the video stops like a skipped one.
                    log::warn!("start-up video {}: {e}", p.locator);
                    true
                }
            }
        };
        if ended {
            out.finished = self.end_and_advance(now, &mut out.notes);
        }
        out
    }
}

/// The resource locator of a game-relative path.
pub fn locator(game_path: &[u8]) -> String {
    let s: String = game_path
        .iter()
        .map(|&b| match b {
            b'\\' => '/',
            b => char::from(b.to_ascii_lowercase()),
        })
        .collect();
    s.trim_start_matches("./").to_string()
}

/// FFmpeg from `$VTM_MEDIA_LIBS`, else by name from the system library path; `None` (with a warning) when it
/// cannot be loaded: then no video can be opened.
pub fn ffmpeg_from_env() -> Option<Arc<Ffmpeg>> {
    let dir = std::env::var_os("VTM_MEDIA_LIBS").map(PathBuf::from);
    ffmpeg_from_dir(dir.as_deref())
}

/// FFmpeg from `dir` (by full path), or by name from the system library path with `None`; `None` (with a warning)
/// when it cannot be loaded: then no video can be opened.
pub fn ffmpeg_from_dir(dir: Option<&Path>) -> Option<Arc<Ffmpeg>> {
    match Ffmpeg::load(dir) {
        Ok(f) => Some(f),
        Err(e) => {
            log::warn!("video decoder not available: {e}");
            None
        }
    }
}

/// The game's videos: found through the data roots in the `video` folder (case-insensitive, fs §10.3), decoded
/// by FFmpeg. Only loose files are played (the decoder reads the file itself).
pub struct DataVideos {
    fs: GameFs,
    roots: DataRoots,
    system: VideoSystem,
}

impl DataVideos {
    pub fn new(fs: GameFs, roots: DataRoots, ffmpeg: Option<Arc<Ffmpeg>>) -> DataVideos {
        DataVideos {
            fs,
            roots,
            system: VideoSystem::new(ffmpeg),
        }
    }

    /// Routes the sound of videos opened afterwards to the engine mixer. Returns 1.
    pub fn set_sound_output(&mut self, mixer: SharedMixer) -> i32 {
        self.system.set_sound_output(mixer)
    }

    /// The first loose file among the probes of a video name: its resource locator and host path.
    pub fn locate(&self, name: &str) -> Option<(String, PathBuf)> {
        self.roots
            .probes(Some(AssetKind::Video), name.as_bytes())
            .into_iter()
            .find_map(|probe| {
                let host = self.fs.host_path(&probe.loose_path).ok()?;
                host.is_file().then(|| (locator(&probe.loose_path), host))
            })
    }
}

impl VideoSource for DataVideos {
    fn open(&mut self, name: &str, now: i64) -> Option<OpenedVideo> {
        let (locator, path) = self.locate(name)?;
        match self.system.open(&path, 0, now) {
            Ok(playback) => {
                // A file handed to the video library for playback is loaded (`loaded data` §2: the start-up
                // videos are `loaded` records of the `boot` goldens, `startup loop` §2.4).
                vtm_formats::archive::lookup::load_log::note(locator.clone());
                Some(OpenedVideo { locator, playback })
            }
            Err(e) => {
                log::warn!("{locator}: {e}");
                None
            }
        }
    }
}

/// Videos known by their header values only: playbacks step through the frames without decoding (no picture, no
/// sound), so the frame pacing of the sequence can run without the game data or FFmpeg.
pub struct HeaderVideos {
    system: VideoSystem,
    videos: Vec<(String, BinkHeader)>,
}

impl Default for HeaderVideos {
    fn default() -> Self {
        HeaderVideos {
            system: VideoSystem::new(None),
            videos: Vec::new(),
        }
    }
}

impl HeaderVideos {
    /// Adds a video `name` (file name in the `video` folder) of the given size, frame count and rate.
    pub fn add(&mut self, name: &str, width: u32, height: u32, frames: u32, rate: (u32, u32)) {
        let header = BinkHeader {
            revision: b'i',
            frames,
            largest_frame: 0,
            width,
            height,
            rate_num: rate.0,
            rate_den: rate.1,
            video_flags: 0,
            tracks: Vec::new(),
            offsets: Vec::new(),
            audio_bytes: Vec::new(),
        };
        self.videos.push((name.to_ascii_lowercase(), header));
    }
}

impl VideoSource for HeaderVideos {
    fn open(&mut self, name: &str, now: i64) -> Option<OpenedVideo> {
        let name = name.to_ascii_lowercase();
        let (_, header) = self.videos.iter().find(|(n, _)| *n == name)?;
        Some(OpenedVideo {
            locator: format!("video/{name}"),
            playback: self.system.open_header_only(header, now),
        })
    }
}
