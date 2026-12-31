use super::*;
use crate::{
    info::FileKind,
    mixer::{Clock, Mixer},
};
const RATE: u32 = 22_050;

fn tone(frames: usize, pulse: bool) -> std::sync::Arc<[u8]> {
    let n = frames as u32 * 2;
    let mut b = b"RIFF".to_vec();
    b.extend((n + 36).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    b.extend(RATE.to_le_bytes());
    b.extend((2 * RATE).to_le_bytes());
    b.extend(b"\x02\0\x10\0data");
    b.extend(n.to_le_bytes());
    for i in 0..frames {
        let v = if pulse {
            if i == 0 { 28000 } else { 0 }
        } else {
            (12000. * (i as f32 * std::f32::consts::TAU / 50.).sin()) as i16
        };
        b.extend(v.to_le_bytes());
    }
    b.into()
}
fn source(metres: f32, side: f32) -> Source {
    Source {
        metres,
        side,
        blocked: 0.,
        gain: 0.87,
        range: 30.,
    }
}
fn energy(p: &[i16]) -> i64 {
    p.iter().map(|&x| i64::from(x).pow(2)).sum()
}

#[test]
fn live_volume_affects_only_its_bus_and_preserves_playback() {
    use crate::mixer::{Bus, FRAGMENT, Levels};
    const N: usize = FRAGMENT as usize * 5;
    let pcm = tone(N * 6, false);
    for stream in [false, true] {
        for bus in [
            Bus::Effects,
            Bus::Music,
            Bus::Dialogue,
            Bus::Ambience,
            Bus::Interface,
        ] {
            let mut m = Mixer::new(RATE, Clock::Device);
            if stream {
                let h = m.open_stream(pcm.clone(), FileKind::Wav, 0).unwrap();
                m.set_stream_bus(h, bus);
                m.start_stream(h);
            } else {
                let h = m.alloc_sample().unwrap();
                m.set_sample_file(h, pcm.clone(), FileKind::Wav);
                m.set_sample_bus(h, bus);
                m.start_sample(h);
            }
            let reference = m.render(N);
            let e = energy(&reference);
            assert!(e > 0);
            let mut levels = Levels {
                master: 100,
                effects: 0,
                music: 0,
                dialogue: 0,
                ambience: 0,
                interface: 0,
            };
            m.set_levels(levels);
            assert_eq!(energy(&m.render(N)), 0);
            let set = |l: &mut Levels, value| match bus {
                Bus::Effects => l.effects = value,
                Bus::Music => l.music = value,
                Bus::Ambience => l.ambience = value,
                Bus::Dialogue => l.dialogue = value,
                Bus::Interface => l.interface = value,
            };
            set(&mut levels, 50);
            m.set_levels(levels);
            let ratio = energy(&m.render(N)) as f64 / e as f64;
            assert!((0.23..0.27).contains(&ratio), "{bus:?} {ratio}");
            set(&mut levels, 100);
            m.set_levels(levels);
            for (p, q) in m.render(N).iter().zip(&reference) {
                assert!(p.abs_diff(*q) <= 10);
            }
            levels.master = 0;
            m.set_levels(levels);
            assert_eq!(energy(&m.render(N)), 0);
            levels.master = 100;
            m.set_levels(levels);
            assert!(energy(&m.render(N)) > 0);
            assert_eq!(energy(&m.render(N)), 0);
        }
    }
}

#[test]
fn mute_includes_the_echo_after_an_impact() {
    use crate::mixer::Levels;
    let mut m = Mixer::new(RATE, Clock::Device);
    m.begin_cave();
    let h = m.alloc_sample().unwrap();
    m.set_sample_file(h, tone(60, true), FileKind::Wav);
    m.place_sample(h, source(0., 0.));
    m.start_sample(h);
    assert!(energy(&m.render(180)) > 0);
    m.set_levels(Levels {
        master: 0,
        ..Default::default()
    });
    assert_eq!(energy(&m.render(3600)), 0);
    m.set_levels(Levels::default());
    assert!(energy(&m.render(1800)) > 0);
}

#[test]
fn reflections_decay_and_cannot_cross_a_reload() {
    let mut m = Mixer::new(RATE, Clock::Device);
    m.begin_cave();
    let h = m.alloc_sample().unwrap();
    assert_eq!(m.set_sample_file(h, tone(60, true), FileKind::Wav), 1);
    m.place_sample(h, source(0., 0.));
    m.start_sample(h);
    let x = m.render(RATE as usize * 2);
    assert!(x[0] > 10000);
    assert!(energy(&x[200..750]) < 10);
    let early = energy(&x[800..5000]);
    let late = energy(&x[18000..22200]);
    assert!(early > late && late > 100);
    assert!(energy(&x[79000..]) < 10000);
    m.start_sample(h);
    m.render(3400);
    m.begin_cave();
    assert_eq!(energy(&m.render(13000)), 0);
}

#[test]
fn world_update_is_smooth_and_ranged_out_sources_stay_silent() {
    let mut m = Mixer::new(RATE, Clock::Device);
    m.begin_cave();
    let h = m.alloc_sample().unwrap();
    m.set_sample_file(h, tone(16000, false), FileKind::Wav);
    m.place_sample(h, source(1., -1.));
    m.start_sample(h);
    let mut x = m.render(3240);
    m.place_sample(h, source(1., 1.));
    x.extend(m.render(3600));
    m.place_sample(h, source(36., 0.));
    x.extend(m.render(8100));
    for side in 0..2 {
        let ch = x.chunks_exact(2).map(|p| p[side]).collect::<Vec<_>>();
        assert!(ch.windows(2).all(|p| p[1].abs_diff(p[0]) < 4000));
    }
    assert!(energy(&x[27000..29000]) < energy(&x[..2000]) / 50);
    m.begin_cave();
    m.place_sample(h, source(30., 0.));
    m.start_sample(h);
    assert_eq!(energy(&m.render(7000)), 0);
}

#[test]
fn unplaced_pcm_and_reused_ui_slots_stay_dry() {
    let mut m = Mixer::new(RATE, Clock::Device);
    let h = m.alloc_sample().unwrap();
    let pcm = tone(180, false);
    m.set_sample_file(h, pcm.clone(), FileKind::Wav);
    m.start_sample(h);
    let reference = m.render(7200);
    m.begin_cave();
    m.place_sample(h, source(36., 1.));
    m.init_sample(h);
    m.set_sample_file(h, pcm, FileKind::Wav);
    m.start_sample(h);
    assert_eq!(reference, m.render(7200));
}

#[test]
fn sixteen_simultaneous_impacts_have_headroom() {
    let mut m = Mixer::new(RATE, Clock::Device);
    m.begin_cave();
    for _ in 0..16 {
        let h = m.alloc_sample().unwrap();
        m.set_sample_file(h, tone(5000, false), FileKind::Wav);
        m.place_sample(h, source(0., 0.));
        m.start_sample(h);
    }
    let audio = m.render(7000);
    let peak = audio.iter().map(|v| v.unsigned_abs()).max().unwrap();
    assert!((29000..31802).contains(&peak));
}

#[test]
fn smaller_chambers_shorten_only_the_late_field() {
    fn impulse(ms: f32) -> Vec<i16> {
        let mut m = Mixer::new(RATE, Clock::Device);
        m.begin_cave();
        m.chamber_decay(ms);
        let h = m.alloc_sample().unwrap();
        assert_eq!(m.set_sample_file(h, tone(60, true), FileKind::Wav), 1);
        m.place_sample(h, source(0., 0.));
        m.start_sample(h);
        m.render(RATE as usize)
    }
    let hall = impulse(1280.);
    let cell = impulse(480.);
    assert_eq!(hall[..1400], cell[..1400]);
    assert!(energy(&hall[18000..]) > energy(&cell[18000..]) * 2);
}

fn spoken(place: Option<Speech>, cave: bool) -> Vec<i16> {
    let mut m = Mixer::new(RATE, Clock::Device);
    if cave {
        m.begin_cave();
    }
    let h = m
        .open_stream(tone(RATE as usize, false), FileKind::Wav, 0)
        .unwrap();
    if let Some(p) = place {
        m.place_stream(h, p);
    }
    m.start_stream(h);
    m.render(RATE as usize / 2)
}
fn sides(p: &[i16]) -> [i64; 2] {
    let side = |k: usize| {
        p.iter()
            .skip(k)
            .step_by(2)
            .map(|&x| i64::from(x).pow(2))
            .sum()
    };
    [side(0), side(1)]
}

#[test]
fn a_voice_is_clear_from_every_place_of_the_camera() {
    let plain = energy(&spoken(None, false)) as f64;
    for cave in [false, true] {
        let at = |metres, side, room| {
            let p = Speech { metres, side, room };
            energy(&spoken(Some(p), cave)) as f64 / plain
        };
        // A close view sounds as loud as the original did.
        assert!((0.93..1.1).contains(&at(1., 0., 0.)));
        // Far away it loses less than three decibels.
        for side in [-1., 0., 1.] {
            assert!(at(60., side, 0.) > 0.5, "{}", at(60., side, 0.));
            assert!(at(60., side, 1.) > at(60., side, 0.));
        }
        assert!(at(12., 0., 0.) < at(1., 0., 0.));
    }
}

#[test]
fn a_voice_leans_to_its_side_of_the_picture_and_stays_in_both_ears() {
    let at = |side| {
        sides(&spoken(
            Some(Speech {
                metres: 2.,
                side,
                room: 0.,
            }),
            false,
        ))
    };
    let [l, r] = at(0.);
    assert_eq!(l, r);
    let [l, r] = at(1.);
    assert!(r > l * 3 / 2 && l * 4 > r);
    let [l, r] = at(-1.);
    assert!(l > r * 3 / 2 && r * 4 > l);
}

#[test]
fn a_voice_without_a_place_plays_as_before() {
    let mut m = Mixer::new(RATE, Clock::Device);
    let h = m
        .open_stream(tone(RATE as usize, false), FileKind::Wav, 0)
        .unwrap();
    m.start_stream(h);
    let plain = m.render(4000);
    let mut m = Mixer::new(RATE, Clock::Device);
    let other = m.open_stream(tone(100, false), FileKind::Wav, 0).unwrap();
    // Another voice had a place once. That changes nothing for this one.
    m.place_stream(
        other,
        Speech {
            metres: 4.,
            side: 1.,
            room: 1.,
        },
    );
    m.close_stream(other);
    let h = m
        .open_stream(tone(RATE as usize, false), FileKind::Wav, 0)
        .unwrap();
    m.start_stream(h);
    assert_eq!(m.render(4000), plain);
}
