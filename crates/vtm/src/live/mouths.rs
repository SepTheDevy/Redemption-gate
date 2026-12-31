//! The mouth curves of the voices that things speak with (`vtm_game::rpg::conversation::mouth`).
//!
//! A voice is known by the name of its sound: the voice tables tell its words, the sound system its recording. The
//! curve is worked out once, on a thread of its own, while the voice starts.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use vtm_audio::info::FileKind;
use vtm_formats::archive::request::Resource;
use vtm_formats::lipsync::Track;
use vtm_formats::text::read_lines_max;
use vtm_formats::voice::{Row, heard, parse_table};
use vtm_game::rpg::conversation::lips::Coming;
use vtm_game::rpg::conversation::mouth::{Spoken, Voice, hear};
use vtm_game::world::Install;

/// The file of a sound.
pub type Recording = (Arc<[u8]>, FileKind);

/// The written lines of all voice tables by the name of their sound.
#[derive(Debug, Default)]
pub struct Lines(HashMap<Vec<u8>, Vec<u8>>);

impl Lines {
    pub fn read(i: &Install) -> Lines {
        let mut lines = Lines::default();
        for table in i.res.list(&i.fs, b"Strings", b"nvo") {
            if let Some(mut o) = i.res.open_resource(&i.fs, &Resource::VoiceTable(&table)) {
                lines.add(parse_table(&read_lines_max(&mut o.stream, 1023)));
            }
        }
        lines
    }

    fn add(&mut self, rows: Vec<Row>) {
        for r in rows {
            if !r.sound.is_empty() && !r.text.is_empty() {
                let name = key(&r.sound);
                let text = heard(&name, &r.text).to_vec();
                self.0.entry(name).or_insert(text);
            }
        }
    }

    /// The words of a sound; empty when no table has it.
    pub fn of(&self, sound: &[u8]) -> &[u8] {
        self.0.get(&key(sound)).map_or(&[], Vec::as_slice)
    }
}

/// A sound's name without its folders and its extension.
fn key(sound: &[u8]) -> Vec<u8> {
    let name = sound
        .rsplit(|b| matches!(b, b'/' | b'\\'))
        .next()
        .unwrap_or(sound)
        .to_ascii_lowercase();
    let stem = [&b".mp3"[..], b".wav"]
        .iter()
        .find_map(|e| name.strip_suffix(*e));
    stem.map_or_else(|| name.clone(), <[u8]>::to_vec)
}

/// A voice whose curve has still to be worked out.
pub struct Unheard {
    pub coming: Coming,
    pub track: Option<Rc<Track>>,
    pub duration_ms: u64,
}

impl Unheard {
    /// Works the curve out beside the game. Without a thread for it the voice keeps its original shapes.
    pub fn work_out(self, words: &[u8], recording: Option<Recording>) {
        let words = words.to_vec();
        let track = self.track.as_deref().cloned();
        let seconds = self.duration_ms as f32 / 1000.0;
        let coming = Arc::clone(&self.coming);
        let work = move || {
            // Whatever goes wrong with a line must not leave its speaker waiting.
            let curve = std::panic::catch_unwind(|| {
                let voice = recording.and_then(|r| listen(&r));
                Spoken {
                    text: &words,
                    voice: voice.as_ref(),
                    track: track.as_ref(),
                    seconds,
                }
                .curve()
            });
            let _ = coming.set(curve.unwrap_or_default());
        };
        let thread = std::thread::Builder::new().name("mouth".into());
        if let Err(e) = thread.spawn(work) {
            log::warn!("no thread for a mouth: {e}");
            let _ = self.coming.set(None);
        }
    }
}

/// `None` for a file that cannot be read.
fn listen((bytes, kind): &Recording) -> Option<Voice> {
    match kind {
        FileKind::Mp3 => {
            let (info, pcm) = vtm_audio::mp3::decode_all(bytes).ok()?;
            let first = info.first;
            Some(hear(&pcm, usize::from(first.channels), first.rate))
        }
        FileKind::Wav => {
            let image = &bytes[..vtm_audio::wav::image_size(bytes)];
            let info = vtm_audio::wav::parse(image).ok()?;
            let pcm = vtm_audio::wav::samples(image, &info);
            Some(hear(&pcm, usize::from(info.channels), info.rate))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const RATE: u32 = 11_025;

    fn row(sound: &str, text: &str) -> Row {
        Row {
            sound: sound.into(),
            text: text.into(),
            key: Vec::new(),
        }
    }

    /// One second: silence, a loud tone from 0.3 to 0.7 s, silence.
    fn wav() -> Vec<u8> {
        let pcm = (0..RATE).flat_map(|i| {
            let t = i as f32 / RATE as f32;
            let loud = if (0.3..0.7).contains(&t) {
                12_000.0
            } else {
                0.0
            };
            let x = (t * 180.0 * std::f32::consts::TAU).sin() * loud;
            (x as i16).to_le_bytes()
        });
        let data: Vec<u8> = pcm.collect();
        let mut b = b"RIFF".to_vec();
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        for n in [16, 0x0001_0001, RATE, RATE * 2, 0x0010_0002] {
            b.extend(u32::to_le_bytes(n));
        }
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }

    fn curve(
        words: &[u8],
        recording: Option<Recording>,
    ) -> Option<vtm_game::rpg::conversation::mouth::Curve> {
        let coming = Coming::default();
        let unheard = Unheard {
            coming: Arc::clone(&coming),
            track: None,
            duration_ms: 1000,
        };
        unheard.work_out(words, recording);
        let start = Instant::now();
        while coming.get().is_none() {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "the speaker waits for ever"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        coming.get().unwrap().clone()
    }

    #[test]
    fn a_sound_is_found_whatever_its_folder_and_case() {
        let mut lines = Lines::default();
        lines.add(vec![
            row("Christof_1_1_1.mp3", ""),
            row("", "Nobody says this."),
            row("Christof_1_1_1.mp3", "Good evening."),
            row("dialog/christof_1_1_1", "Another table."),
        ]);
        for name in [
            "christof_1_1_1",
            "sounds\\dialog/CHRISTOF_1_1_1.MP3",
            "Christof_1_1_1.wav",
        ] {
            assert_eq!(lines.of(name.as_bytes()), b"Good evening.", "{name}");
        }
        assert_eq!(lines.of(b"christof_1_1"), b"");
        assert_eq!(lines.of(b""), b"");
    }

    #[test]
    fn a_mouth_does_not_shape_the_note_for_the_scene() {
        let mut lines = Lines::default();
        lines.add(vec![row(
            "dialog\\Orsi_20_5_733.mp3",
            "He will retrieve thy slaves.Orsi fills a glass.",
        )]);
        assert_eq!(lines.of(b"orsi_20_5_733"), b"He will retrieve thy slaves.");
    }

    #[test]
    fn a_recording_moves_the_mouth_where_it_is_loud() {
        for words in [&b"Farewell"[..], b""] {
            let c = curve(words, Some((wav().into(), FileKind::Wav))).expect("a curve");
            let open = |t: f32| c.at(t).open;
            let widest = (30..70).map(|i| open(i as f32 / 100.0)).fold(0.0, f32::max);
            assert!(widest > 0.2, "{widest}");
            for t in [0.0, 0.1, 0.9, 1.0] {
                assert!(open(t) < 0.02, "{} at {t}", open(t));
            }
        }
    }

    #[test]
    fn a_line_that_cannot_be_heard_is_answered_all_the_same() {
        assert!(
            curve(b"Farewell", None).is_some(),
            "the words alone are enough"
        );
        for kind in [FileKind::Wav, FileKind::Mp3] {
            assert!(curve(b"", Some((Arc::from(&b"RIFF"[..]), kind))).is_none());
        }
        let mut cut = wav();
        cut.truncate(5000);
        assert!(curve(b"", Some((cut.into(), FileKind::Wav))).is_none());
    }
}
