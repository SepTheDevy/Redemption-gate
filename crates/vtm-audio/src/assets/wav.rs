//! WAV assets: the full RIFF chunk walk, the game's view of the file and the `wav`
//! loaded-data summary.

use serde_json::Value;
use vtm_trace::loaded::payload_hash;

use super::{Summary, status};
use crate::AudioError;
use crate::wav::{WavInfo, parse};

/// One chunk of the RIFF walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub id: [u8; 4],
    /// Offset of the chunk header.
    pub offset: usize,
    /// Content size from the header.
    pub size: u32,
}

impl Chunk {
    /// The id as text (CP1252 bytes are ASCII in every shipped file).
    pub fn id_text(&self) -> String {
        self.id.iter().map(|&b| char::from(b)).collect()
    }
}

/// The chunks walked from offset 12 with 8-byte headers, one after the other without pad bytes, until fewer
/// than 8 bytes remain. `exact` tells whether the last chunk ends exactly at the end of the file.
pub fn chunks(b: &[u8]) -> (Vec<Chunk>, bool) {
    let mut out = Vec::new();
    let mut pos = 12usize;
    while pos + 8 <= b.len() {
        let id: [u8; 4] = b[pos..pos + 4].try_into().expect("4 bytes");
        let size = u32::from_le_bytes(b[pos + 4..pos + 8].try_into().expect("4 bytes"));
        out.push(Chunk {
            id,
            offset: pos,
            size,
        });
        pos = pos.saturating_add(8).saturating_add(size as usize);
    }
    (out, pos == b.len())
}

/// Everything the census and the summary need from a WAV.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WavFacts {
    /// The game's view: format fields and the data chunk.
    pub info: WavInfo,
    /// Size of the format chunk.
    pub fmt_bytes: u32,
    /// The full chunk walk.
    pub chunks: Vec<Chunk>,
    /// The walk ends exactly at the end of the file.
    pub exact: bool,
    /// The RIFF header: `RIFF` and size = file size − 8.
    pub riff_ok: bool,
}

impl WavFacts {
    /// The chunks after the `data` chunk (never seen by the sound library, §3 item 4).
    pub fn trailing(&self) -> &[Chunk] {
        let i = self
            .chunks
            .iter()
            .position(|c| &c.id == b"data")
            .map_or(self.chunks.len(), |i| i + 1);
        &self.chunks[i..]
    }

    /// Whether the file is in the shipped subset of §1.
    pub fn in_subset(&self) -> bool {
        let i = &self.info;
        self.riff_ok
            && self.exact
            && self.chunks.first().is_some_and(|c| &c.id == b"fmt ")
            && self.fmt_bytes == 16
            && self.chunks.iter().filter(|c| &c.id == b"data").count() == 1
            && self.chunks.iter().all(|c| c.size.is_multiple_of(2))
            && i.format_tag == 1
            && i.bits == 16
            && i.block_align == 2 * i.channels
            && i.avg_bytes_per_sec == i.rate * u32::from(i.block_align)
            && i.data_size.is_multiple_of(usize::from(i.block_align))
    }
}

/// Reads a WAV with its chunk walk.
pub fn facts(b: &[u8]) -> Result<WavFacts, AudioError> {
    let info = parse(b)?;
    let (chunks, exact) = chunks(b);
    let fmt_bytes = b
        .get(16..20)
        .map_or(0, |s| u32::from_le_bytes(s.try_into().expect("4 bytes")));
    let riff_ok = b.get(..4) == Some(b"RIFF")
        && b.get(4..8)
            .map(|s| u32::from_le_bytes(s.try_into().expect("4 bytes")) as usize)
            == Some(b.len().wrapping_sub(8));
    Ok(WavFacts {
        info,
        fmt_bytes,
        chunks,
        exact,
        riff_ok,
    })
}

/// The memory image the game gives to the sound library: the file up to the end of the `data` chunk.
pub fn game_image(b: &[u8]) -> Result<&[u8], AudioError> {
    let w = parse(b)?;
    Ok(&b[..w.data_offset + w.data_size])
}

/// The `wav` summary: `rejected` when the game does not take the file as a WAV.
pub fn summary(b: &[u8]) -> Summary {
    let Ok(f) = facts(b) else {
        return status("rejected");
    };
    let i = &f.info;
    let mut s = status("ok");
    s.insert("format_tag".into(), i.format_tag.into());
    s.insert("channels".into(), i.channels.into());
    s.insert("rate".into(), i.rate.into());
    s.insert("bits".into(), i.bits.into());
    s.insert("block_align".into(), i.block_align.into());
    s.insert("frames".into(), i.frames().into());
    s.insert(
        "pcm_sha256".into(),
        payload_hash(&b[i.data_offset..i.data_offset + i.data_size]).into(),
    );
    s.insert(
        "chunks".into(),
        Value::Array(f.chunks.iter().map(|c| c.id_text().into()).collect()),
    );
    s
}
