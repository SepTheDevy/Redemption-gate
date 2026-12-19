//! RIFF WAV, the shipped subset: PCM 16-bit, mono or stereo.

use crate::AudioError;

/// A parsed WAV image: the format fields and where the samples are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WavInfo {
    pub format_tag: u16,
    pub channels: u16,
    pub rate: u32,
    pub avg_bytes_per_sec: u32,
    pub block_align: u16,
    pub bits: u16,
    /// Byte offset of the first sample (right after the `data` chunk header).
    pub data_offset: usize,
    /// Size of the `data` chunk in bytes.
    pub data_size: usize,
}

impl WavInfo {
    /// Sample frames in the data chunk.
    pub fn frames(&self) -> usize {
        self.data_size / usize::from(self.block_align.max(1))
    }

    /// Duration of a loaded WAV in ms (wav_subset §5).
    pub fn duration_ms(&self) -> u64 {
        let bits = 8 * u64::from(self.block_align / self.channels.max(1));
        let d = (self.data_size as u64 * 8 * 1000) / (bits * u64::from(self.rate)).max(1);
        if self.channels == 2 { d / 2 } else { d }
    }
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Parse a WAV image (wav_subset §2, §3): `WAVE` at offset 8, the format chunk at offset 12, then chunk headers one
/// after the other (no pad bytes) up to `data`. Unknown chunks are skipped by their size. Only PCM 16-bit with 1 or 2
/// channels is accepted (the shipped subset).
pub fn parse(b: &[u8]) -> Result<WavInfo, AudioError> {
    let bad = |why: &str| AudioError::Format(format!("WAV: {why}"));
    if b.get(8..12) != Some(b"WAVE") {
        return Err(bad("no WAVE form type"));
    }
    let fmt_size = u32_at(b, 16).ok_or_else(|| bad("short header"))? as usize;
    if fmt_size < 16 {
        return Err(bad("format chunk shorter than 16 bytes"));
    }
    let format_tag = u16_at(b, 20).ok_or_else(|| bad("short header"))?;
    let channels = u16_at(b, 22).ok_or_else(|| bad("short header"))?;
    let rate = u32_at(b, 24).ok_or_else(|| bad("short header"))?;
    let avg_bytes_per_sec = u32_at(b, 28).ok_or_else(|| bad("short header"))?;
    let block_align = u16_at(b, 32).ok_or_else(|| bad("short header"))?;
    let bits = u16_at(b, 34).ok_or_else(|| bad("short header"))?;
    let mut pos = 20 + fmt_size;
    loop {
        let id = b.get(pos..pos + 4).ok_or_else(|| bad("no data chunk"))?;
        let size = u32_at(b, pos + 4).ok_or_else(|| bad("no data chunk"))? as usize;
        if id == b"data" {
            let data_offset = pos + 8;
            if size == 0 {
                return Err(bad("empty data chunk"));
            }
            if data_offset + size > b.len() {
                return Err(bad("data chunk runs past the end"));
            }
            let info = WavInfo {
                format_tag,
                channels,
                rate,
                avg_bytes_per_sec,
                block_align,
                bits,
                data_offset,
                data_size: size,
            };
            if format_tag != 1
                || !(1..=2).contains(&channels)
                || block_align != 2 * channels
                || bits != 16
                || rate == 0
            {
                return Err(bad("outside the PCM 16-bit mono/stereo subset"));
            }
            return Ok(info);
        }
        pos = pos + 8 + size;
    }
}

/// The interleaved 16-bit samples of a parsed WAV image.
pub fn samples(b: &[u8], info: &WavInfo) -> Vec<i16> {
    b[info.data_offset..info.data_offset + info.data_size]
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .collect()
}

/// The image size from the RIFF header (8 + RIFF chunk size; mixer §4.2), capped to the bytes given.
pub fn image_size(b: &[u8]) -> usize {
    u32_at(b, 4).map_or(b.len(), |n| (n as usize).saturating_add(8).min(b.len()))
}
