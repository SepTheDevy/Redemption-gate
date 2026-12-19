//! One voice of the mixer: its source data, the sequential reader that honours loop counts, and the rate converter
//! of mixer §7.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::mp3::{Mp3Decoder, Mp3Info};

/// Decoded PCM shared between voices (16-bit, interleaved).
#[derive(Clone, Debug)]
pub struct Pcm {
    pub samples: Arc<[i16]>,
    pub channels: u16,
}

impl Pcm {
    pub fn frames(&self) -> u64 {
        (self.samples.len() / usize::from(self.channels.max(1))) as u64
    }

    fn frame(&self, i: usize) -> [i32; 2] {
        if self.channels == 2 {
            [
                i32::from(self.samples[2 * i]),
                i32::from(self.samples[2 * i + 1]),
            ]
        } else {
            let s = i32::from(self.samples[i]);
            [s, s]
        }
    }
}

/// The data a voice plays.
#[derive(Clone, Debug)]
pub enum Source {
    /// A memory image decoded to PCM (WAV).
    Pcm { pcm: Pcm, rate: u32 },
    /// An MP3 image, decoded while it plays.
    Mp3 {
        bytes: Arc<[u8]>,
        info: Arc<Mp3Info>,
    },
}

impl Source {
    pub fn rate(&self) -> u32 {
        match self {
            Source::Pcm { rate, .. } => *rate,
            Source::Mp3 { info, .. } => info.first.rate,
        }
    }

    pub fn channels(&self) -> u16 {
        match self {
            Source::Pcm { pcm, .. } => pcm.channels,
            Source::Mp3 { info, .. } => info.first.channels,
        }
    }

    /// Source frames in one pass.
    pub fn frames(&self) -> u64 {
        match self {
            Source::Pcm { pcm, .. } => pcm.frames(),
            Source::Mp3 { info, .. } => info.pcm_frames(),
        }
    }
}

/// What the reader returned.
enum Next {
    Frame([i32; 2]),
    End,
}

/// Sequential frame reader over one pass of a source, repeated `loops` times (0 = forever), or over a queue that is
/// fed while it plays (the video voice).
enum Reader {
    Pcm {
        pcm: Pcm,
        pos: usize,
    },
    Mp3 {
        dec: Box<Mp3Decoder>,
        buf: Vec<i16>,
        buf_pos: usize,
        channels: usize,
    },
    Feed,
}

impl Reader {
    fn new(source: &Source) -> Reader {
        match source {
            Source::Pcm { pcm, .. } => Reader::Pcm {
                pcm: pcm.clone(),
                pos: 0,
            },
            Source::Mp3 { bytes, info } => Reader::Mp3 {
                dec: Box::new(Mp3Decoder::new(bytes.clone(), info.clone())),
                buf: Vec::new(),
                buf_pos: 0,
                channels: usize::from(info.first.channels),
            },
        }
    }

    /// Next frame of the current pass.
    fn next(&mut self, feed: &mut VecDeque<i16>, channels: u16) -> Next {
        match self {
            Reader::Pcm { pcm, pos } => {
                if (*pos as u64) >= pcm.frames() {
                    return Next::End;
                }
                let f = pcm.frame(*pos);
                *pos += 1;
                Next::Frame(f)
            }
            Reader::Mp3 {
                dec,
                buf,
                buf_pos,
                channels,
            } => {
                while *buf_pos * *channels >= buf.len() {
                    buf.clear();
                    *buf_pos = 0;
                    if !dec.decode_next(buf) {
                        return Next::End;
                    }
                }
                let i = *buf_pos * *channels;
                *buf_pos += 1;
                if *channels == 2 {
                    Next::Frame([i32::from(buf[i]), i32::from(buf[i + 1])])
                } else {
                    let s = i32::from(buf[i]);
                    Next::Frame([s, s])
                }
            }
            Reader::Feed => {
                if channels == 2 {
                    match (feed.pop_front(), feed.pop_front()) {
                        (Some(l), Some(r)) => Next::Frame([i32::from(l), i32::from(r)]),
                        _ => Next::End,
                    }
                } else {
                    feed.pop_front()
                        .map_or(Next::End, |s| Next::Frame([i32::from(s); 2]))
                }
            }
        }
    }

    /// Back to the first frame of the pass.
    fn rewind(&mut self) {
        match self {
            Reader::Pcm { pos, .. } => *pos = 0,
            Reader::Mp3 {
                dec, buf, buf_pos, ..
            } => {
                dec.rewind();
                buf.clear();
                *buf_pos = 0;
            }
            Reader::Feed => {}
        }
    }
}

/// Result of producing one output frame.
pub enum Out {
    Frame([i32; 2]),
    /// A fed voice whose queue does not yet hold the frames needed: it contributes nothing and does not advance.
    Starved,
    /// The voice has played all its data.
    Finished,
}

/// Restart period of a fed voice in source frames: every second buffer of 4,608 frames (video spec §9.5), counted
/// from the start of each pass (video spec §9.6, rev 3).
pub const FEED_RESTART_PERIOD: u64 = 9216;

/// A playing voice: reader, loop state and the rate converter of mixer §7.
pub struct Play {
    reader: Reader,
    channels: u16,
    frames_per_pass: u64,
    /// Total source frames (frames per pass × loop count); None = forever / fed.
    total: Option<u64>,
    /// Source frames read so far (all passes).
    consumed: u64,
    /// Source frames read in the current pass.
    pass_pos: u64,
    /// s_(consumed−1) and s_(consumed−2).
    cur: [i32; 2],
    prev: [i32; 2],
    /// t_k · F: position in units of 1/F source frames.
    pos: u64,
    /// Output frames produced so far.
    pub k: u64,
    prev_i: u64,
    pub finished: bool,
    /// Fed voice: queued samples and whether the feeder has closed it.
    pub feed: VecDeque<i16>,
    is_feed: bool,
    /// Fed voice: source frame indexes (counted over all frames fed) where a new pass begins.
    pass_marks: VecDeque<u64>,
    /// Fed voice: source frame index of the first frame of the current pass.
    pass_base: u64,
}

impl Play {
    /// Start playing `source` with loop count `loops` (0 = forever).
    pub fn new(source: &Source, loops: u32) -> Play {
        let frames_per_pass = source.frames();
        Play {
            reader: Reader::new(source),
            channels: source.channels(),
            frames_per_pass,
            total: (loops > 0).then(|| frames_per_pass * u64::from(loops)),
            consumed: 0,
            pass_pos: 0,
            cur: [0; 2],
            prev: [0; 2],
            pos: 0,
            k: 0,
            prev_i: 0,
            finished: frames_per_pass == 0,
            feed: VecDeque::new(),
            is_feed: false,
            pass_marks: VecDeque::new(),
            pass_base: 0,
        }
    }

    /// A voice fed through a queue (the video voice).
    pub fn new_feed(channels: u16) -> Play {
        Play {
            reader: Reader::Feed,
            channels,
            frames_per_pass: u64::MAX,
            total: None,
            consumed: 0,
            pass_pos: 0,
            cur: [0; 2],
            prev: [0; 2],
            pos: 0,
            k: 0,
            prev_i: 0,
            finished: false,
            feed: VecDeque::new(),
            is_feed: true,
            pass_marks: VecDeque::new(),
            pass_base: 0,
        }
    }

    /// Fed voice: the frames queued from now on are a new pass (a looping video wrapped, video spec §9.6). The pass
    /// is played like the first: its first output frame is a restart frame (mixer §7, k = 0) reading its first
    /// frame, and its buffer restarts are counted from its own first frame.
    pub fn mark_pass(&mut self) {
        let at = self.consumed + (self.feed.len() / usize::from(self.channels.max(1))) as u64;
        if self.pass_marks.back() != Some(&at) {
            self.pass_marks.push_back(at);
        }
    }

    pub fn frames_per_pass(&self) -> u64 {
        self.frames_per_pass
    }

    /// Source frame index of the next output frame within the current pass.
    pub fn source_frame(&self, bus_rate: u32) -> u64 {
        let i = self.pos / u64::from(bus_rate);
        if self.frames_per_pass == u64::MAX {
            i
        } else {
            i % self.frames_per_pass.max(1)
        }
    }

    fn read_one(&mut self) -> Option<[i32; 2]> {
        loop {
            if !self.is_feed && self.pass_pos >= self.frames_per_pass {
                self.reader.rewind();
                self.pass_pos = 0;
            }
            match self.reader.next(&mut self.feed, self.channels) {
                Next::Frame(f) => {
                    self.pass_pos += 1;
                    return Some(f);
                }
                Next::End if !self.is_feed && self.pass_pos > 0 => {
                    // The decoder ended early: start the next pass.
                    self.pass_pos = self.frames_per_pass;
                }
                Next::End => return None,
            }
        }
    }

    /// Skip `n` source frames before the first output frame (a start offset).
    pub fn skip(&mut self, n: u64, bus_rate: u32) {
        for _ in 0..n {
            match self.read_one() {
                Some(f) => {
                    self.prev = self.cur;
                    self.cur = f;
                    self.consumed += 1;
                }
                None => break,
            }
        }
        self.pos = self.consumed * u64::from(bus_rate);
        if self.consumed > 0 {
            self.prev_i = self.consumed - 1;
        }
    }

    /// Produce the output frame mixed at bus frame `bus_frame` for a voice at playback rate `rate` on a bus at
    /// `bus_rate` with mixer fragments of `fragment` frames.
    pub fn next_output(&mut self, rate: u32, bus_rate: u32, bus_frame: u64, fragment: u64) -> Out {
        if self.finished {
            return Out::Finished;
        }
        let (f, big_f) = (u64::from(rate.max(1)), u64::from(bus_rate));
        let mut i = self.pos / big_f;
        if let Some(&mark) = self.pass_marks.front()
            && i >= mark
        {
            // A new pass of a fed voice: start it like a new voice at its first frame.
            self.pass_marks.pop_front();
            self.pos = mark * big_f;
            self.k = 0;
            self.cur = [0; 2];
            self.prev = [0; 2];
            self.prev_i = mark;
            self.pass_base = mark;
            i = mark;
        }
        if self.total.is_some_and(|n| i >= n) {
            self.finished = true;
            return Out::Finished;
        }
        let need = (i + 1).saturating_sub(self.consumed);
        if self.is_feed && (self.feed.len() as u64) < need * u64::from(self.channels) {
            return Out::Starved;
        }
        let mut sum = [0i64; 2];
        let mut count = 0i64;
        for _ in 0..need {
            match self.read_one() {
                Some(x) => {
                    self.prev = self.cur;
                    self.cur = x;
                    self.consumed += 1;
                    sum[0] += i64::from(x[0]);
                    sum[1] += i64::from(x[1]);
                    count += 1;
                }
                None => {
                    self.finished = true;
                    return Out::Finished;
                }
            }
        }
        let value = if f == big_f {
            self.cur
        } else if f < big_f {
            if self.k == 0 || i > self.prev_i {
                let frac = (self.pos % big_f) as i64;
                let blend =
                    |p: i32, c: i32| p + (frac * i64::from(c - p)).div_euclid(big_f as i64) as i32;
                [
                    blend(self.prev[0], self.cur[0]),
                    blend(self.prev[1], self.cur[1]),
                ]
            } else {
                self.cur
            }
        } else {
            let restart = self.k == 0
                || bus_frame.is_multiple_of(fragment)
                || (self.is_feed
                    && (i - self.pass_base) / FEED_RESTART_PERIOD
                        > (self.prev_i - self.pass_base) / FEED_RESTART_PERIOD);
            if restart || count == 0 {
                self.cur
            } else {
                [
                    sum[0].div_euclid(count) as i32,
                    sum[1].div_euclid(count) as i32,
                ]
            }
        };
        self.prev_i = i;
        self.pos += f;
        self.k += 1;
        Out::Frame(value)
    }
}
