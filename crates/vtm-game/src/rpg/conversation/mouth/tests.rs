use super::spell::Phone;
use super::*;
use vtm_formats::lipsync::Row;

/// Fine enough to see every bend of a curve (seconds).
const FINE: f32 = 0.001;
const LINE: &[u8] = b"My poor brother, bury him before the moon comes up. Please, promise me!";

/// A motion set with a mouth like most men of the game have.
fn set() -> MotionSet {
    let x = [0.0, -1.5, -4.5, -8.0, -5.5, -3.0, -7.0, 2.0, -4.5];
    MotionSet {
        mouths: x.map(|x| {
            Some(Mouth {
                value: 20,
                vector: [x, 0.0, 0.0],
                vector_stored: true,
            })
        }),
        ..MotionSet::default()
    }
}

/// A buzzing voice that is heard only between the given times.
fn voice(seconds: f32, heard: &[(f32, f32)]) -> Voice {
    let rate = 22_050;
    let pcm: Vec<i16> = (0..(seconds * rate as f32) as usize)
        .map(|i| {
            let t = i as f32 / rate as f32;
            if !heard.iter().any(|&(a, b)| (a..b).contains(&t)) {
                return 0;
            }
            let wave = |k: usize| (std::f32::consts::TAU * 120.0 * k as f32 * t).sin() / k as f32;
            let syllables = 0.6 + 0.4 * (std::f32::consts::TAU * 4.0 * t).sin();
            (6000.0 * syllables * (1..20).map(wave).sum::<f32>()) as i16
        })
        .collect();
    hear(&pcm, 1, rate)
}

fn track(letters: &str) -> Track {
    let row = |(i, c): (usize, u8)| Row {
        frame: i as i64,
        shape: vtm_formats::lipsync::shape_of(c),
        none: c == b'-',
    };
    Track {
        rows: letters.bytes().enumerate().map(row).collect(),
    }
}

fn sampled(c: &Curve) -> Vec<Shape> {
    (0..(c.seconds() / FINE) as usize + 400)
        .map(|i| c.at(i as f32 * FINE - 0.1))
        .collect()
}

/// Every way to make a curve, by name.
fn every_way() -> Vec<(&'static str, Curve)> {
    let v = voice(5.0, &[(0.3, 2.6), (3.2, 4.7)]);
    let t = track(&"--abdcebfaghidca-----bdacifeab".repeat(5));
    let line = |text, voice, track| {
        Spoken {
            text,
            voice,
            track,
            seconds: 5.0,
        }
        .curve()
        .unwrap()
    };
    vec![
        ("text, voice and track", line(LINE, Some(&v), Some(&t))),
        ("text and voice", line(LINE, Some(&v), None)),
        ("voice and track", line(b"", Some(&v), Some(&t))),
        ("voice", line(b"", Some(&v), None)),
        ("track", line(b"", None, Some(&t))),
        ("text", line(LINE, None, None)),
    ]
}

fn codes(word: &str) -> String {
    spell::sounds(word)
        .iter()
        .map(|p| p.code())
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn letters_become_sounds() {
    for (word, sounds) in [
        ("the", "dh ax"),
        ("blood", "b l ah d"),
        ("night", "n ay t"),
        ("mother", "m ah dh er"),
        ("people", "p iy p ax l"),
        ("knight", "n ay t"),
        ("you", "y uw"),
        ("church", "ch er ch"),
        ("vampire", "v ae m p ay er"),
    ] {
        assert_eq!(codes(word), sounds, "{word}");
    }
}

#[test]
fn stage_directions_are_not_spoken() {
    let all = |t: &[u8]| {
        spell::words(t)
            .iter()
            .map(|w| w.phones.len())
            .sum::<usize>()
    };
    assert_eq!(all(b"[laughs] Come here."), all(b"Come here."));
    assert_eq!(all(b""), 0);
    assert_eq!(all(b"... -- !?"), 0);
    // Curly quotes and accents of the game's code page.
    assert!(all(b"Don\x92t weep, Anezka\x85 Vysehrad\xe9") > 12);
}

#[test]
fn lips_close_for_m_b_and_p() {
    let v = voice(5.0, &[(0.2, 4.8)]);
    let words = spell::words(LINE);
    let model = align::Model::speech();
    let path = align::path(model, &words, &v, &|_| None).unwrap();
    let heard = (align::spans(&words, &path), Some(&v));
    let guessed = (align::spread(model, &words, 5.0), None);
    for (spans, voice) in [heard, guessed] {
        let curve = curve::Pulls::of_sounds(&spans, voice, 500, 1.1, 3).curve();
        let mut lips = 0;
        for s in spans.iter().filter(|s| s.phone.lips_shut()) {
            let inside = (0..=20).map(|k| curve.at(s.from + (s.to - s.from) * k as f32 / 20.0));
            let tightest = inside.min_by(|a, b| a.open.total_cmp(&b.open)).unwrap();
            assert!(
                tightest.open < 0.01,
                "{s:?} leaves the lips at {}",
                tightest.open
            );
            assert!(tightest.press > 0.4, "{s:?} hardly presses them");
            lips += 1;
        }
        assert_eq!(lips, 13);
        // And in between it does open.
        assert!(sampled(&curve).iter().any(|s| s.open > 0.6));
    }
}

#[test]
fn a_round_vowel_starts_during_the_consonant_before_it() {
    let span = |phone, from, to| align::Span {
        phone,
        from,
        to,
        light: false,
    };
    let round = |vowel| {
        let s = [
            span(Phone::S, 0.3, 0.42),
            span(vowel, 0.42, 0.62),
            span(Phone::N, 0.62, 0.7),
        ];
        curve::Pulls::of_sounds(&s, None, 100, 1.0, 1)
            .curve()
            .at(0.38)
            .round
    };
    assert!(round(Phone::Uw) > 0.3);
    assert!(round(Phone::Iy) < 0.05);
}

/// The original moves such a jaw by up to 480 degrees a second and more.
#[test]
fn the_jaw_is_never_jerked() {
    let set = set();
    for (way, curve) in every_way() {
        let turn = |s: &Shape| additions(&set, *s, |_| None).unwrap().add.rotation[0];
        let line: Vec<f32> = sampled(&curve).iter().map(turn).collect();
        let speed = |w: &[f32]| (w[1] - w[0]) / FINE;
        let fastest = line.windows(2).map(|w| speed(w).abs()).fold(0.0, f32::max);
        assert!(fastest < 215.0, "{way}: {fastest} degrees a second");
        assert!(
            fastest > 30.0,
            "{way}: {fastest} degrees a second is asleep"
        );
        // No kinks either: within 20 ms the speed changes by less than a full swing.
        let kink = line
            .windows(22)
            .map(|w| (speed(&w[20..]) - speed(w)).abs())
            .fold(0.0, f32::max);
        assert!(kink < 200.0, "{way}: the speed jumps by {kink}");
    }
}

#[test]
fn silence_means_a_closed_mouth() {
    let v = voice(5.0, &[(0.3, 2.6), (3.2, 4.7)]);
    for text in [LINE, b""] {
        let c = Spoken {
            text,
            voice: Some(&v),
            track: None,
            seconds: 5.0,
        }
        .curve()
        .unwrap();
        for i in 0..5000 {
            let t = i as f32 * FINE;
            if t < 0.2 || (2.75..3.1).contains(&t) || t > 4.85 {
                assert!(c.at(t).open < 0.005, "open by {} at {t}", c.at(t).open);
            }
        }
        // Inside the line it is held shut, around the line it is the animation's.
        assert_eq!(c.at(2.9).speaks, 1.0);
        for t in [-1.0, 0.0, 5.3, 1e9] {
            assert_eq!((c.at(t).open, c.at(t).speaks), (0.0, 0.0), "at {t}");
        }
    }
}

#[test]
fn every_value_is_a_number_in_its_range() {
    for (way, curve) in every_way() {
        for s in sampled(&curve) {
            assert!((0.0..=1.0).contains(&s.open), "{way}: {s:?}");
            assert!((0.0..=1.0).contains(&s.press), "{way}: {s:?}");
            assert!((-1.0..=1.0).contains(&s.round), "{way}: {s:?}");
            assert!((0.0..=1.0).contains(&s.speaks), "{way}: {s:?}");
        }
        for t in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(curve.at(t), Shape::default());
        }
    }
}

#[test]
fn odd_input_is_no_reason_to_fall_over() {
    let all: Vec<u8> = (0..=255).collect();
    let short = voice(0.03, &[(0.0, 0.03)]);
    let long = "supercalifragilistic ".repeat(200);
    assert_eq!(hear(&[], 2, 22_050), Voice::default());
    assert_eq!(hear(&[0; 9000], 1, 22_050), Voice::default());
    assert_eq!(hear(&[5; 100], 0, 0), Voice::default());
    for rate in [4000, 8000, 11_025, 16_000, 22_050, 44_100, 48_000] {
        let pcm: Vec<i16> = (0..rate).map(|i| ((i * 37) % 9000) as i16).collect();
        let heard = hear(&pcm, 1, rate as u32).seconds();
        assert!((heard - 1.0).abs() < 0.03, "{heard} s at {rate} Hz");
    }
    let (none, one) = (track("---"), track("d"));
    for text in [
        &all[..],
        b"M",
        b"?",
        b"[",
        b"12 000 000 B.C.",
        long.as_bytes(),
    ] {
        for voice in [None, Some(&short), Some(&Voice::default())] {
            for track in [None, Some(&none), Some(&one), Some(&Track::default())] {
                for seconds in [0.0, 0.02, 3.0, -1.0, f32::NAN, f32::INFINITY] {
                    let c = Spoken {
                        text,
                        voice,
                        track,
                        seconds,
                    }
                    .curve();
                    let shapes = c
                        .iter()
                        .flat_map(|c| (0..400).map(|i| c.at(i as f32 * 0.01)));
                    for s in shapes {
                        assert!((s.open + s.press + s.round + s.speaks).is_finite());
                    }
                }
            }
        }
    }
}

#[test]
fn a_line_without_anything_to_go_by_has_no_curve() {
    let line = Spoken {
        seconds: 3.0,
        ..Spoken::default()
    };
    assert_eq!(line.curve(), None);
    let (silent, empty) = (Voice::default(), track("----"));
    assert_eq!(
        Spoken {
            voice: Some(&silent),
            track: Some(&empty),
            ..line
        }
        .curve(),
        None
    );
    // A text needs a length.
    assert_eq!(
        Spoken {
            text: LINE,
            ..Spoken::default()
        }
        .curve(),
        None
    );
}

#[test]
fn the_same_line_always_looks_the_same_and_no_two_lines_do() {
    let line = |text| {
        Spoken {
            text,
            seconds: 4.0,
            ..Spoken::default()
        }
        .curve()
        .unwrap()
    };
    let c = line(LINE);
    assert_eq!(c, line(LINE));
    // A frame asks for any time in any order: a skip or a loaded game changes nothing.
    let there: Vec<Shape> = (0..400).map(|i| c.at(i as f32 * 0.01)).collect();
    let back: Vec<Shape> = (0..400).rev().map(|i| c.at(i as f32 * 0.01)).collect();
    assert!(there.iter().eq(back.iter().rev()));
    let other = line(b"My poor brother, bury him before the moon comes up. Please, promise me?");
    assert_ne!(c, other);
}

#[test]
fn a_mouth_stays_within_the_shapes_of_its_motion_set() {
    let set = set();
    let rest = |_: usize| Some([0.0, 3.0, -1.6]);
    for (way, curve) in every_way() {
        let mut widest = 0.0f32;
        for s in sampled(&curve) {
            let Some(Addition {
                bone: 20, add: b, ..
            }) = additions(&set, s, rest)
            else {
                panic!("one jaw")
            };
            assert!((-16.0..=4.0).contains(&b.rotation[0]), "{way}: {b:?}");
            assert_eq!(b.rotation[1..], [0.0, 0.0]);
            assert!(
                b.offset[1].abs() < 0.45 && b.offset[0] == 0.0,
                "{way}: {b:?}"
            );
            widest = widest.min(b.rotation[0]);
        }
        assert!(widest < -6.0, "{way} opens only {widest}");
    }
    assert_eq!(
        additions(&set, Shape::default(), rest)
            .unwrap()
            .add
            .rotation,
        [0.0; 3]
    );
    assert!(
        additions(
            &MotionSet::default(),
            Shape {
                open: 1.0,
                ..Shape::default()
            },
            rest
        )
        .is_none()
    );
}

/// Some models hang the jaw at rest and lift it for closed lips.
#[test]
fn a_hanging_jaw_is_lifted_to_close_the_lips() {
    let mut set = set();
    set.mouths[0].as_mut().unwrap().vector[0] = 7.0;
    let turn = |s: Shape| additions(&set, s, |_| None).unwrap().add.rotation[0];
    let shut = Shape {
        speaks: 1.0,
        ..Shape::default()
    };
    assert_eq!(turn(shut), 14.0);
    assert_eq!(turn(Shape { open: 1.0, ..shut }), -16.0);
    assert_eq!(turn(Shape::default()), 0.0);
}

#[test]
fn a_mouth_that_is_cut_off_closes_softly() {
    let last = Shape {
        open: 0.8,
        press: 0.0,
        round: 0.4,
        speaks: 1.0,
        words: 1.0,
    };
    assert_eq!(let_go(last, 0), Some(last));
    let steps: Vec<f32> = (0..200)
        .map(|ms| let_go(last, ms).map_or(0.0, |s| s.open))
        .collect();
    assert!(steps.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 0.01));
    assert_eq!(let_go(last, 200), None);
    // A new line may start meanwhile.
    let next = Shape {
        open: 0.3,
        press: 0.0,
        round: -0.6,
        speaks: 0.5,
        words: 0.0,
    };
    assert_eq!(
        last.with(next),
        Shape {
            open: 0.8,
            press: 0.0,
            round: -0.6,
            speaks: 1.0,
            words: 1.0,
        }
    );
}

/// The recorded lines of an installed game, compared with `check` on some threads. An unoptimised build takes every
/// fourth line.
fn recorded<T: Send>(
    dir: &std::path::Path,
    check: impl Fn(&str, &[u8], &Voice, Option<&Track>) -> T + Sync,
) -> Vec<T> {
    use vtm_formats::archive::request::Resource;
    let install = crate::world::Install::open(dir).unwrap();
    let mut rows = Vec::new();
    for table in install.res.list(&install.fs, b"Strings", b"nvo") {
        let table = Resource::VoiceTable(&table);
        if let Some(mut o) = install.res.open_resource(&install.fs, &table) {
            let lines = vtm_formats::text::read_lines_max(&mut o.stream, 1023);
            rows.extend(vtm_formats::voice::parse_table(&lines));
        }
    }
    rows.sort_by_key(|r| r.sound.to_ascii_lowercase());
    rows.dedup_by_key(|r| r.sound.to_ascii_lowercase());
    rows.retain(|r| !r.sound.is_empty() && !r.text.is_empty());
    assert!(rows.len() > 1000);
    let read = |r: &Resource<'_>| crate::anim::clip::read_resource(&install.fs, &install.res, r);
    let files: Vec<_> = rows
        .iter()
        .step_by(if cfg!(debug_assertions) { 4 } else { 1 })
        .filter_map(|r| {
            let sound = Resource::StreamedSound(&r.sound);
            let bytes = read(&sound)?;
            let path = install.res.media_path(&install.fs, &sound)?;
            let track = read(&Resource::LipSync(&path));
            Some((
                r,
                bytes,
                track.map(|t| vtm_formats::lipsync::parse_member(&t)),
            ))
        })
        .collect();
    let one = |i: usize| {
        let (row, bytes, track) = &files[i];
        let (info, pcm) = vtm_audio::mp3::decode_all(bytes).ok()?;
        let voice = hear(&pcm, usize::from(info.first.channels), info.first.rate);
        Some(check(
            &String::from_utf8_lossy(&row.sound),
            &row.text,
            &voice,
            track.as_ref(),
        ))
    };
    let (next, done) = (
        std::sync::atomic::AtomicUsize::new(0),
        std::sync::Mutex::new(Vec::new()),
    );
    std::thread::scope(|s| {
        for _ in 0..5 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= files.len() {
                        break;
                    }
                    let found = one(i);
                    done.lock().unwrap().extend(found.map(|f| (i, f)));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// How a jaw moves over a line, in degrees every 5 ms: how well it goes with the loudness (1 perfectly, 0 not at all),
/// how far it is off a jaw that would only follow the loudness, its fastest turn per second and how far it is open in
/// the middle of the pauses.
struct Measured {
    fits: f32,
    off: f32,
    fastest: f32,
    in_pauses: f32,
}

fn measure(jaw: &[f32], voice: &Voice) -> Measured {
    let loud: Vec<f32> = (0..jaw.len())
        .map(|i| (1.0 + voice.moments[i / 2].level / 34.0).clamp(0.0, 1.0))
        .collect();
    let n = jaw.len() as f32;
    let mean = |v: &[f32]| v.iter().sum::<f32>() / n;
    let (a, b) = (mean(jaw), mean(&loud));
    let of = |f: &dyn Fn(f32, f32) -> f32| {
        jaw.iter()
            .zip(&loud)
            .map(|(x, y)| f(x - a, y - b))
            .sum::<f32>()
            / n
    };
    let (both, own, its) = (of(&|x, y| x * y), of(&|x, _| x * x), of(&|_, y| y * y));
    // The loudness as a jaw that opens as far on average.
    let scale = a / b.max(1e-6);
    let quiet = |i: &usize| {
        let m = i / 2;
        (m.saturating_sub(12)..m + 12).all(|m| voice.rests(m))
    };
    let pauses: Vec<f32> = (0..jaw.len()).filter(quiet).map(|i| jaw[i]).collect();
    Measured {
        fits: both / (own * its).sqrt().max(1e-6),
        off: jaw
            .iter()
            .zip(&loud)
            .map(|(x, y)| (x - y * scale).abs())
            .sum::<f32>()
            / n,
        fastest: jaw
            .windows(2)
            .map(|w| (w[1] - w[0]).abs() / 0.005)
            .fold(0.0, f32::max),
        in_pauses: pauses.iter().sum::<f32>() / pauses.len().max(1) as f32,
    }
}

/// A line of the comparison: the original and the new jaw, and the lips at m, b and p.
struct Compared {
    name: String,
    seconds: f32,
    jaws: [Measured; 2],
    lips: usize,
    open_lips: usize,
    took: std::time::Duration,
}

fn compare(name: &str, text: &[u8], voice: &Voice, track: Option<&Track>) -> Compared {
    let set = set();
    let clock = std::time::Instant::now();
    let seconds = voice.seconds();
    let curve = Spoken {
        text,
        voice: Some(voice),
        track,
        seconds,
    }
    .curve()
    .unwrap();
    let took = clock.elapsed();
    let turn = |s: u8| set.mouths[usize::from(s)].map_or(0.0, |m| m.vector[0]);
    let old = |i: usize| {
        track.and_then(|t| t.blend(i as u64 * 5)).map_or(0.0, |b| {
            -SHAPE_FACTOR * (turn(b.first.0) * b.first.1 + turn(b.second.0) * b.second.1)
        })
    };
    let new = |i: usize| {
        let shape = curve.at(i as f32 * 0.005);
        -additions(&set, shape, |_| None).unwrap().add.rotation[0]
    };
    let n = voice.moments.len() * 2;
    let (old, new): (Vec<f32>, Vec<f32>) = ((0..n).map(old).collect(), (0..n).map(new).collect());
    assert!(new.iter().all(|x| (-4.0..=16.0).contains(x)), "{name}");

    let words = spell::words(text);
    let letter = |m: usize| letter(track?, m);
    let path = align::path(align::Model::speech(), &words, voice, &letter);
    let spans = path.map(|p| align::spans(&words, &p)).unwrap_or_default();
    let shut = |s: &&align::Span| s.phone.lips_shut();
    let open = |s: &&align::Span| {
        (0..=10).all(|k| curve.at(s.from + (s.to - s.from) * k as f32 / 10.0).open > 0.02)
    };
    Compared {
        name: name.into(),
        seconds,
        jaws: [measure(&old, voice), measure(&new, voice)],
        lips: spans.iter().filter(shut).count(),
        open_lips: spans.iter().filter(shut).filter(open).count(),
        took,
    }
}

/// Compare with the original mouths: `-- --ignored --nocapture recorded_lines`.
#[test]
#[ignore = "requires local game data in VTM_DATA"]
fn recorded_lines_move_smoothly_and_close_their_lips() {
    let dir = std::path::PathBuf::from(std::env::var_os("VTM_DATA").unwrap());
    let all = recorded(&dir, compare);
    println!(
        "line                      s    | fits loudness | off, deg    | fastest, deg/s | in pauses"
    );
    println!(
        "                               |  old    new   |  old   new  |    old    new  |  old   new"
    );
    for l in all.iter().step_by(all.len() / 14) {
        let [o, n] = &l.jaws;
        println!(
            "{:24.24} {:5.1}  | {:5.2}  {:5.2}  | {:4.1}  {:4.1}  | {:6.0} {:6.0}  | {:4.1}  {:4.1}",
            l.name,
            l.seconds,
            o.fits,
            n.fits,
            o.off,
            n.off,
            o.fastest,
            n.fastest,
            o.in_pauses,
            n.in_pauses,
        );
    }
    let mean = |k: usize, f: fn(&Measured) -> f32| {
        all.iter().map(|l| f(&l.jaws[k])).sum::<f32>() / all.len() as f32
    };
    let most = |k: usize| all.iter().map(|l| l.jaws[k].fastest).fold(0.0, f32::max);
    let (lips, open_lips) = all
        .iter()
        .fold((0, 0), |n, l| (n.0 + l.lips, n.1 + l.open_lips));
    println!("mean of {} lines", all.len());
    for (k, name) in [(0, "old"), (1, "new")] {
        println!(
            "  {name}: fits {:.3}, off {:.2} deg, fastest {:.0} deg/s (of all {:.0}), in pauses {:.2} deg",
            mean(k, |m| m.fits),
            mean(k, |m| m.off),
            mean(k, |m| m.fastest),
            most(k),
            mean(k, |m| m.in_pauses),
        );
    }
    let took = all.iter().map(|l| l.took).sum::<std::time::Duration>() / all.len() as u32;
    println!("  lips open at m, b and p: {open_lips} of {lips}; {took:.1?} for a curve");
    assert!(mean(1, |m| m.fits) > mean(0, |m| m.fits));
    assert!(mean(1, |m| m.in_pauses) < 0.1);
    assert!(most(1) < 215.0);
    assert!(open_lips * 500 < lips);
}
