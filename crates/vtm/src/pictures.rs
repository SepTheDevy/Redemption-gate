//! `vtm compare`: checks two folders of captured pictures against each other. The fixed cameras draw the same
//! picture in every run of one build, so any difference comes from a change to the game.

use std::path::{Path, PathBuf};

use crate::hd::{Png, read_png};

pub const USAGE: &str = "usage: vtm compare <folder> <folder> [--limit N]\n\
    Compares the pictures (.png) with the same names in both folders. N is the largest brightness step (0 to 255)\n\
    that a small square of the picture may change by, 1.5 without the option.";

/// The side of the squares a change is averaged over: grain disappears in them, shapes and colours stay.
const SQUARE: usize = 32;

/// How far two pictures are apart, in steps of the 256 brightness levels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Difference {
    /// The largest change of one colour of one pixel.
    pub peak: u8,
    /// The average change of a colour.
    pub mean: f64,
    /// The share of pixels with a colour more than 8 steps off.
    pub off: f64,
    /// The largest change of the average colour of a square, and the square's centre.
    pub square: f64,
    pub at: [usize; 2],
}

/// Compares two pictures of one size.
pub fn difference(a: &Png, b: &Png) -> Option<Difference> {
    if (a.width, a.height) != (b.width, b.height) || a.rgba.len() != b.rgba.len() {
        return None;
    }
    let (w, h) = (a.width as usize, a.height as usize);
    let columns = w.div_ceil(SQUARE);
    let mut squares = vec![([0_i64; 3], 0_i64); columns * h.div_ceil(SQUARE)];
    let (mut peak, mut sum, mut off) = (0, 0_u64, 0_u64);
    for (i, (p, q)) in a
        .rgba
        .chunks_exact(4)
        .zip(b.rgba.chunks_exact(4))
        .enumerate()
    {
        let square = &mut squares[i / w / SQUARE * columns + i % w / SQUARE];
        let mut far = 0;
        for c in 0..3 {
            let d = p[c].abs_diff(q[c]);
            far = far.max(d);
            sum += u64::from(d);
            square.0[c] += i64::from(q[c]) - i64::from(p[c]);
        }
        square.1 += 1;
        peak = peak.max(far);
        off += u64::from(far > 8);
    }
    let count = (w * h).max(1) as f64;
    let mut out = Difference {
        peak,
        mean: sum as f64 / (3. * count),
        off: off as f64 / count,
        ..Difference::default()
    };
    for (i, (sums, n)) in squares.iter().enumerate() {
        let worst = sums.iter().map(|s| s.abs()).max().unwrap_or(0) as f64 / (*n).max(1) as f64;
        if worst > out.square {
            out.square = worst;
            out.at = [
                (i % columns * SQUARE + SQUARE / 2).min(w),
                (i / columns * SQUARE + SQUARE / 2).min(h),
            ];
        }
    }
    Some(out)
}

/// The pictures of a folder by name, those of a run's `target` folder without the need to name it.
fn pictures(folder: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let list = |dir: &Path| -> Result<Vec<(String, PathBuf)>, String> {
        let mut out: Vec<_> = std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .flatten()
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .filter(|(name, _)| name.to_ascii_lowercase().ends_with(".png"))
            .collect();
        out.sort();
        Ok(out)
    };
    let here = list(folder)?;
    if here.is_empty() && folder.join("target").is_dir() {
        return list(&folder.join("target"));
    }
    Ok(here)
}

fn load(path: &Path) -> Result<Png, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    read_png(&bytes).map_err(|e| format!("{}: {e:?}", path.display()))
}

/// Runs the command: 0 when all pictures agree, 1 when one differs or is missing, 2 for a wrong call.
pub fn compare_command(args: &[String]) -> i32 {
    match compare(args) {
        Ok(same) => i32::from(!same),
        Err(e) => {
            eprintln!("vtm: {e}\n{USAGE}");
            2
        }
    }
}

fn compare(args: &[String]) -> Result<bool, String> {
    let mut folders = Vec::new();
    let mut limit = 1.5;
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        if a == "--limit" {
            limit = rest
                .next()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| *v >= 0.)
                .ok_or("--limit needs a number")?;
        } else {
            folders.push(PathBuf::from(a));
        }
    }
    let [a, b] = folders.as_slice() else {
        return Err("name two folders".into());
    };
    let (old, new) = (pictures(a)?, pictures(b)?);
    if old.is_empty() {
        return Err(format!("no pictures in {}", a.display()));
    }
    let jobs: Vec<_> = old
        .iter()
        .map(|(name, path)| (name, path, new.iter().find(|n| n.0 == *name).map(|n| &n.1)))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(vec![None; jobs.len()]);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((_, path, other)) = jobs.get(i) else {
                        return;
                    };
                    let result = match other {
                        None => Err("missing in the second folder".to_owned()),
                        Some(other) => load(path).and_then(|p| {
                            let q = load(other)?;
                            difference(&p, &q).ok_or_else(|| "another size".to_owned())
                        }),
                    };
                    found.lock().unwrap()[i] = Some(result);
                }
            });
        }
    });
    let mut wrong = 0;
    println!(
        "{:<44}{:>8}{:>8}{:>9}{:>8}  where",
        "picture", "square", "mean", "over 8", "peak"
    );
    for ((name, ..), result) in jobs.iter().zip(found.into_inner().unwrap()) {
        match result.unwrap_or_else(|| Err("not compared".into())) {
            Ok(d) => {
                let bad = d.square > limit;
                wrong += usize::from(bad);
                println!(
                    "{name:<44}{:>8.2}{:>8.3}{:>8.2}%{:>8}  {},{}{}",
                    d.square,
                    d.mean,
                    d.off * 100.,
                    d.peak,
                    d.at[0],
                    d.at[1],
                    if bad { "  DIFFERENT" } else { "" }
                );
            }
            Err(e) => {
                wrong += 1;
                println!("{name:<44}  {e}");
            }
        }
    }
    println!(
        "{} of {} pictures agree (limit {limit})",
        jobs.len() - wrong,
        jobs.len()
    );
    Ok(wrong == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(at: impl Fn(usize, usize) -> [u8; 3]) -> Png {
        let (width, height) = (96, 64);
        let rgba = (0..width * height)
            .flat_map(|i| {
                let [r, g, b] = at(i % width, i / width);
                [r, g, b, 255]
            })
            .collect();
        Png {
            width: width as u32,
            height: height as u32,
            rgba,
        }
    }

    #[test]
    fn the_same_picture_has_no_difference() {
        let p = picture(|x, y| [x as u8, y as u8, 7]);
        assert_eq!(difference(&p, &p), Some(Difference::default()));
    }

    #[test]
    fn grain_averages_out_but_a_tint_does_not() {
        let flat = picture(|_, _| [100; 3]);
        let grain = picture(|x, y| [if (x + y) % 2 == 0 { 96 } else { 104 }; 3]);
        let d = difference(&flat, &grain).unwrap();
        assert_eq!((d.peak, d.mean, d.square), (4, 4., 0.));
        let tint = picture(|x, y| {
            if x >= 64 && y < 32 {
                [100, 100, 103]
            } else {
                [100; 3]
            }
        });
        let d = difference(&flat, &tint).unwrap();
        assert_eq!((d.peak, d.square, d.at, d.off), (3, 3., [80, 16], 0.));
    }

    #[test]
    fn pictures_of_two_sizes_are_not_compared() {
        let p = picture(|_, _| [1; 3]);
        let q = Png {
            width: 64,
            height: 96,
            rgba: p.rgba.clone(),
        };
        assert_eq!(difference(&p, &q), None);
    }

    #[test]
    fn a_missing_picture_and_a_wrong_call_are_reported() {
        let dir = std::env::temp_dir().join(format!("vtm-compare-{}", std::process::id()));
        let (a, b) = (dir.join("a"), dir.join("b").join("target"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let save = |path: PathBuf, p: &Png| {
            let file = std::fs::File::create(path).unwrap();
            let mut e = png::Encoder::new(file, p.width, p.height);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(&p.rgba).unwrap();
        };
        let p = picture(|x, _| [x as u8; 3]);
        save(a.join("one.png"), &p);
        save(b.join("one.png"), &p);
        let call = |more: &[&str]| {
            let mut args = vec![a.display().to_string(), dir.join("b").display().to_string()];
            args.extend(more.iter().map(|s| (*s).to_owned()));
            compare_command(&args)
        };
        assert_eq!(call(&[]), 0);
        assert_eq!(call(&["--limit"]), 2);
        assert_eq!(call(&["third"]), 2);
        save(a.join("two.png"), &p);
        assert_eq!(call(&[]), 1);
        save(b.join("two.png"), &picture(|x, _| [x as u8 + 2; 3]));
        assert_eq!(call(&[]), 1);
        assert_eq!(call(&["--limit", "2"]), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
