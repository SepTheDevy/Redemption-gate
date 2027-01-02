//! Offline checks use the same mounted sounds, sound manager, bus, and
//! OpenAL Soft backend as play. Never open the user's speakers for a test.
use super::*;
use crate::{
    data::GameData,
    hooks::EventLog,
    sound::{BUS_RATE, SoundSystem},
};
use vtm_audio::openal::{BusOutput, OpenAl};

#[derive(Default)]
pub(super) struct Recording {
    samples: Vec<i16>,
    continuing: bool,
}

impl Recording {
    /// Never splice two unrelated samples at full level. Ease the ends of
    /// scene cuts over 8 ms, without adding or removing frames of time.
    pub(super) fn cut(&mut self) {
        if self.continuing {
            for (i, p) in self.samples.rchunks_exact_mut(2).take(176).enumerate() {
                for x in p {
                    *x = (*x as i32 * i as i32 / 176) as i16;
                }
            }
        }
        self.continuing = false;
    }

    pub(super) fn capture(&mut self, mixer: &crate::sound::SharedMixer, ms: u32, keep: bool) {
        let count = (ms * BUS_RATE / 1000) as usize;
        let mut m = mixer.lock().unwrap();
        let ahead = m.bus_frame().saturating_sub(m.virtual_frame()) as usize;
        let n = m.queued_frames().saturating_sub(ahead);
        let chunk = m.render(n);
        drop(m);
        if !keep {
            self.cut();
            return;
        }
        let start = self.samples.len();
        self.samples.resize(start + count.saturating_sub(n) * 2, 0);
        self.samples
            .extend_from_slice(&chunk[n.saturating_sub(count) * 2..]);
        if !self.continuing {
            for (i, p) in self.samples[start..]
                .chunks_exact_mut(2)
                .take(176)
                .enumerate()
            {
                for x in p {
                    *x = (*x as i32 * i as i32 / 176) as i16;
                }
            }
        }
        self.continuing = true;
    }

    pub(super) fn save(&mut self, name: &str) -> Result<(), String> {
        self.cut();
        save(name, &self.samples)
    }

    pub(super) fn mux(&mut self) -> Result<(), String> {
        self.save("mines-mix")?;
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-i",
                "target/mines-video.mp4",
                "-i",
                "target/mines-mix.wav",
                "-c:v",
                "copy",
                "-c:a",
                "aac",
                "-b:a",
                "112k",
                "-movflags",
                "+faststart",
                "target/mines-clip.mp4",
            ])
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("Failed to add stereo sound to the recording.".into());
        }
        Ok(())
    }
}

fn rms(samples: &[i16]) -> f64 {
    (samples.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / samples.len().max(1) as f64)
        .sqrt()
}

pub(super) fn save(name: &str, pcm: &[i16]) -> Result<(), String> {
    let n = u32::try_from(pcm.len() * 2).map_err(|e| e.to_string())?;
    let mut b = b"RIFF".to_vec();
    b.extend((n + 36).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    b.extend(BUS_RATE.to_le_bytes());
    b.extend((4 * BUS_RATE).to_le_bytes());
    b.extend(b"\x04\0\x10\0data");
    b.extend(n.to_le_bytes());
    for x in pcm {
        b.extend(x.to_le_bytes());
    }
    let peak = pcm.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
    let clips = pcm.iter().filter(|v| v.unsigned_abs() >= 32767).count();
    println!(
        "{name} / {:.2} s, peak {peak}, {clips} saturated samples",
        pcm.len() as f64 / (2. * BUS_RATE as f64)
    );
    if peak == 0 || clips > 0 {
        if let Some(index) = pcm.iter().position(|p| p.unsigned_abs() >= 32767) {
            println!(
                "First saturated sample at {:.3} s",
                index as f64 / (2. * BUS_RATE as f64)
            );
        }
        return Err(format!("Check {name} for silence or clipping"));
    }
    std::fs::create_dir_all("target").map_err(|e| e.to_string())?;
    std::fs::write(format!("target/{name}.wav"), b).map_err(|e| e.to_string())
}

pub(super) fn compare(game: &Path) -> Result<(), String> {
    let mut sound = SoundSystem::new(GameData::open(game, None), Default::default(), None, None);
    let mut events = EventLog::default();
    let mut out = OpenAl::load(crate::paths::media_libs().as_deref())
        .and_then(|al| BusOutput::open_loopback(al, BUS_RATE))
        .map_err(|e| e.to_string())?;
    let mut pcm = Vec::new();
    let mut levels = Vec::new();
    let mixer = sound.mixer();
    let cases = [
        ("Original", 2., 0., false),
        ("Near", 2., 0., false),
        ("Far", 12., 0., false),
        ("Left", 0., -2., false),
        ("Right", 0., 2., false),
        ("Rock", 2., 0., true),
        ("Feeding", 21.5, 0., false),
    ];
    for (i, (label, y, x, wall)) in cases.into_iter().enumerate() {
        let placed = i > 0;
        if placed {
            sound.begin_mines(&mut events, 0);
            out.discard_queued();
        }
        let at = [x * METRE, y * METRE, 0.];
        let k = sound
            .request_3d(
                &mut events,
                0,
                "bite_medium",
                0.75,
                1,
                at,
                Some("scene:sim1_5_1#7".into()),
            )
            .ok_or("The feeding clip did not start")?;
        if placed {
            sound.place_mines([0.; 3], [1., 0., 0.], METRE, |_, _| !wall, false);
        }
        let buffer = mixer.lock().unwrap().render(BUS_RATE as usize * 3 / 2);
        let wet = out.render_bus(&buffer).map_err(|e| e.to_string())?;
        let left = rms(&wet.iter().copied().step_by(2).collect::<Vec<_>>());
        let right = rms(&wet.iter().copied().skip(1).step_by(2).collect::<Vec<_>>());
        let level = rms(&wet);
        if left.min(right) < 0.5 {
            return Err(format!("Silent sample in {label}"));
        }
        levels.push(level);
        println!(
            "{label} / RMS {left:.2} L, {right:.2} R, {:+.1} dB relative to original",
            20. * (level / levels[0]).log10()
        );
        if (x < 0. && left < right * 1.6) || (x > 0. && right < left * 1.6) {
            return Err("Reversed or missing stereo cue".into());
        }
        if i == 1 && rms(&wet[BUS_RATE as usize * 3 / 2..]) < 0.5 {
            return Err("Missing late field".into());
        }
        if placed {
            pcm.extend(wet);
        }
        sound.stop_instance(&mut events, 0, k);
    }
    if levels[1] >= 0.55 * levels[0]
        || levels[2] >= 0.35 * levels[1]
        || levels[5] >= 0.45 * levels[1]
        || levels[6] >= levels[2]
    {
        return Err("Unexpected distance or obstruction attenuation".into());
    }
    // Same clip level throughout the listening copy, no per-position normalization.
    let peak = pcm.iter().map(|v| v.unsigned_abs()).max().unwrap_or(1);
    let gain = 24000. / peak.max(1) as f32;
    for v in &mut pcm {
        *v = (gain * f32::from(*v)).round() as i16;
    }
    save("mines-acoustics", &pcm)?;
    sound.begin_mines(&mut events, 0);
    out.discard_queued();
    let silence = mixer.lock().unwrap().render(BUS_RATE as usize / 2);
    if silence.iter().any(|&v| v != 0) {
        return Err("A sound followed the listener into a new floor".into());
    }
    println!(
        "Verified the original feeding clip through the mixer and OpenAL Soft loopback. Reload cleared the room."
    );
    Ok(())
}
