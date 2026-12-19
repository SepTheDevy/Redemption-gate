//! The `.bik` header and frame index (video spec §3.1), read by the engine itself: frame count, size, rate, audio
//! tracks and the per-frame audio packet budget of §9.2.

use crate::VideoError;

/// One audio track of the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioTrack {
    /// Largest decoded packet in bytes.
    pub max_packet: u32,
    pub rate: u32,
    /// Audio flags (high 16 bits): 0x2000 = stereo, 0x1000 = DCT variant.
    pub flags: u16,
    pub id: u32,
}

impl AudioTrack {
    pub fn channels(&self) -> u16 {
        if self.flags & 0x2000 != 0 { 2 } else { 1 }
    }
}

/// The parsed header and index of a Bink 1 file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinkHeader {
    pub revision: u8,
    pub frames: u32,
    pub largest_frame: u32,
    pub width: u32,
    pub height: u32,
    pub rate_num: u32,
    pub rate_den: u32,
    pub video_flags: u32,
    pub tracks: Vec<AudioTrack>,
    /// (offset, key frame) of frames 1..N, plus the end offset as a last entry.
    pub offsets: Vec<(u32, bool)>,
    /// Per frame: the decoded byte count of track 0's packet (0 when the packet is shorter than 4 bytes).
    pub audio_bytes: Vec<u32>,
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

impl BinkHeader {
    /// Parse the header, the frame index and the first u32 of each frame's track-0 audio packet.
    pub fn parse(b: &[u8]) -> Result<BinkHeader, VideoError> {
        let bad = |why: &str| VideoError::Format(format!("Bink: {why}"));
        if b.get(..3) != Some(b"BIK") {
            return Err(bad("not a Bink 1 file"));
        }
        let rd = |o: usize| u32_at(b, o).ok_or_else(|| bad("short header"));
        let frames = rd(8)?;
        let t = rd(40)? as usize;
        if t > 256 {
            return Err(bad("too many audio tracks"));
        }
        let mut tracks = Vec::with_capacity(t);
        for i in 0..t {
            let info = rd(44 + 4 * t + 4 * i)?;
            tracks.push(AudioTrack {
                max_packet: rd(44 + 4 * i)?,
                rate: info & 0xFFFF,
                flags: (info >> 16) as u16,
                id: rd(44 + 8 * t + 4 * i)?,
            });
        }
        let index = 44 + 12 * t;
        let mut offsets = Vec::with_capacity(frames as usize + 1);
        for i in 0..=frames as usize {
            let v = rd(index + 4 * i)?;
            offsets.push((v & !1, v & 1 != 0));
        }
        let mut audio_bytes = Vec::with_capacity(frames as usize);
        for &(off, _) in &offsets[..frames as usize] {
            let off = off as usize;
            let n = if t > 0 {
                let size = u32_at(b, off).ok_or_else(|| bad("frame offset outside the file"))?;
                if size >= 4 {
                    u32_at(b, off + 4).ok_or_else(|| bad("short audio packet"))?
                } else {
                    0
                }
            } else {
                0
            };
            audio_bytes.push(n);
        }
        Ok(BinkHeader {
            revision: b[3],
            frames,
            largest_frame: rd(12)?,
            width: rd(20)?,
            height: rd(24)?,
            rate_num: rd(28)?,
            rate_den: rd(32)?,
            video_flags: rd(36)?,
            tracks,
            offsets,
            audio_bytes,
        })
    }

    /// The sample-frame budget of each frame's track-0 audio packet: decoded bytes / (2 × channels).
    pub fn audio_budget(&self, frame_index: usize) -> usize {
        let ch = self.tracks.first().map_or(1, |t| usize::from(t.channels()));
        self.audio_bytes
            .get(frame_index)
            .map_or(0, |&n| n as usize / (2 * ch))
    }

    /// Played sample frames over a full pass (`audio_sample_frames` of `video_files.tsv`).
    pub fn audio_sample_frames(&self) -> u64 {
        (0..self.frames as usize)
            .map(|i| self.audio_budget(i) as u64)
            .sum()
    }
}
