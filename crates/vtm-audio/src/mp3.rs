//! MPEG audio layer III: the frame walk of mixer §11.1 and decoding with a standard decoder (`nanomp3-core`, a safe
//! Rust port of minimp3).
//!
//! Every MPEG frame is decoded, with no encoder-delay or padding trimming: the PCM frame count is the number of
//! frames times the samples per frame. A truncated last frame (valid header, the file ends inside it) is decoded as if
//! zero-padded and counts fully. A frame the decoder cannot use (for example one whose bit reservoir points before the
//! first frame) gives silence of its full length, so the count never changes.

use std::sync::Arc;

use nanomp3_core::{Decoder, MAX_SAMPLES_PER_FRAME};

use crate::AudioError;

/// One frame header (ISO/IEC 11172-3 and 13818-3 layer III fields).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameHeader {
    /// 1 = MPEG-1, 2 = MPEG-2, 25 = MPEG-2.5.
    pub mpeg: u8,
    pub rate: u32,
    pub channels: u16,
    pub kbps: u32,
    /// Frame length in bytes, padding included.
    pub length: usize,
    pub samples_per_frame: u32,
}

const KBPS_V1: [u32; 15] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];
const KBPS_V2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

/// Parse a layer III frame header at the start of `b`. Free-format and reserved values are refused.
pub fn header(b: &[u8]) -> Option<FrameHeader> {
    let h = u32::from_be_bytes(b.get(..4)?.try_into().ok()?);
    if h >> 21 != 0x7FF {
        return None;
    }
    let version = (h >> 19) & 3;
    let layer = (h >> 17) & 3;
    let br_index = ((h >> 12) & 15) as usize;
    let sr_index = ((h >> 10) & 3) as usize;
    let padding = ((h >> 9) & 1) as usize;
    let mode = (h >> 6) & 3;
    if layer != 1 || version == 1 || br_index == 0 || br_index == 15 || sr_index == 3 {
        return None;
    }
    let (mpeg, base_rate, kbps, spf) = match version {
        3 => (1, [44100, 48000, 32000][sr_index], KBPS_V1[br_index], 1152),
        2 => (2, [22050, 24000, 16000][sr_index], KBPS_V2[br_index], 576),
        _ => (25, [11025, 12000, 8000][sr_index], KBPS_V2[br_index], 576),
    };
    let slot_factor = if mpeg == 1 { 144 } else { 72 };
    let length = (slot_factor * kbps as usize * 1000) / base_rate as usize + padding;
    Some(FrameHeader {
        mpeg,
        rate: base_rate,
        channels: if mode == 3 { 1 } else { 2 },
        kbps,
        length,
        samples_per_frame: spf,
    })
}

/// The frame walk of an MP3 image (mixer §11.1, `mixer_mp3.tsv`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mp3Info {
    /// The first frame's header (rate, channels, bit rate and MPEG version of the stream).
    pub first: FrameHeader,
    /// (offset, length) of every frame, in file order.
    pub frames: Vec<(usize, usize)>,
    /// The file ends inside the last frame.
    pub truncated_last: bool,
}

impl Mp3Info {
    /// The PCM frame count: frames × samples per frame.
    pub fn pcm_frames(&self) -> u64 {
        self.frames.len() as u64 * u64::from(self.first.samples_per_frame)
    }
}

/// Walk the frames of an MP3 image from offset 0 (the shipped files carry no tags).
pub fn walk(b: &[u8]) -> Result<Mp3Info, AudioError> {
    let first =
        header(b).ok_or_else(|| AudioError::Format("MP3: no frame header at offset 0".into()))?;
    let mut frames = Vec::new();
    let mut pos = 0;
    let mut truncated_last = false;
    while let Some(h) = header(&b[pos..]) {
        frames.push((pos, h.length));
        if pos + h.length > b.len() {
            truncated_last = true;
            break;
        }
        pos += h.length;
    }
    Ok(Mp3Info {
        first,
        frames,
        truncated_last,
    })
}

/// Sequential decoder over an MP3 image, one MPEG frame at a time.
pub struct Mp3Decoder {
    bytes: Arc<[u8]>,
    info: Arc<Mp3Info>,
    dec: Decoder,
    next: usize,
    pcm: Vec<i16>,
    tail: Vec<u8>,
}

impl Mp3Decoder {
    pub fn new(bytes: Arc<[u8]>, info: Arc<Mp3Info>) -> Mp3Decoder {
        Mp3Decoder {
            bytes,
            info,
            dec: Decoder::new(),
            next: 0,
            pcm: vec![0; MAX_SAMPLES_PER_FRAME],
            tail: Vec::new(),
        }
    }

    pub fn info(&self) -> &Mp3Info {
        &self.info
    }

    /// Start again from the first frame with a fresh decoder state.
    pub fn rewind(&mut self) {
        self.dec = Decoder::new();
        self.next = 0;
    }

    /// Index of the next frame to decode.
    pub fn position(&self) -> usize {
        self.next
    }

    /// Decode the next MPEG frame and append its interleaved samples (in the stream's channel count) to `out`.
    /// Returns false at the end of the stream.
    pub fn decode_next(&mut self, out: &mut Vec<i16>) -> bool {
        let n = self.info.frames.len();
        if self.next >= n {
            return false;
        }
        let (off, len) = self.info.frames[self.next];
        let last = self.next + 1 == n;
        let input: &[u8] = if last {
            let avail = &self.bytes[off..self.bytes.len().min(off + len)];
            if avail.len() < len {
                self.tail.clear();
                self.tail.extend_from_slice(avail);
                self.tail.resize(len, 0);
                &self.tail
            } else {
                avail
            }
        } else {
            &self.bytes[off..]
        };
        let ch = usize::from(self.info.first.channels);
        let spf = self.info.first.samples_per_frame as usize;
        let (_, result) = self.dec.decode(input, &mut self.pcm);
        match result {
            Ok(fi) if fi.samples_produced == spf => {
                let got = usize::from(fi.channels.num());
                if got == ch {
                    out.extend_from_slice(&self.pcm[..spf * ch]);
                } else if got == 1 {
                    for &s in &self.pcm[..spf] {
                        out.extend_from_slice(&[s, s]);
                    }
                } else {
                    for p in self.pcm[..spf * 2].chunks_exact(2) {
                        out.push(((i32::from(p[0]) + i32::from(p[1])) >> 1) as i16);
                    }
                }
            }
            _ => out.resize(out.len() + spf * ch, 0),
        }
        self.next += 1;
        true
    }
}

/// Decode a whole MP3 image: (frame walk, interleaved samples).
pub fn decode_all(bytes: &[u8]) -> Result<(Mp3Info, Vec<i16>), AudioError> {
    let info = Arc::new(walk(bytes)?);
    let mut d = Mp3Decoder::new(Arc::from(bytes), info.clone());
    let mut out = Vec::with_capacity(info.pcm_frames() as usize * usize::from(info.first.channels));
    while d.decode_next(&mut out) {}
    Ok(((*info).clone(), out))
}
