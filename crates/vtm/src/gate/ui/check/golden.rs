//! One picture of every window, shape and filling, to compare with later ones.
//! They show pictures of the installed game, so they never lie in the source
//! tree. Portraits stay empty, since these runs have no graphics card.
use super::stage::{self, Fill, SHAPES, Stage, WINDOWS};
use render::ui2d::soft::Picture;
use std::path::{Path, PathBuf};
use vtm_trace::writer::encode_png_rgb;

/// Smaller steps of a colour channel are rounding.
const SAME: u8 = 2;

fn flat(img: &Picture) -> Vec<u8> {
    let whole = img.rgba.chunks_exact(4);
    whole.flat_map(|p| [p[0], p[1], p[2]]).collect()
}
fn differ(a: &[u8], b: &[u8]) -> usize {
    let far = |(x, y): (&u8, &u8)| x.abs_diff(*y) > SAME;
    a.chunks_exact(3)
        .zip(b.chunks_exact(3))
        .filter(|(a, b)| a.iter().zip(*b).any(far))
        .count()
}
/// None when there is no picture yet, otherwise the number of changed pixels.
fn compare(file: &Path, size: (u32, u32), rgb: &[u8]) -> Option<usize> {
    let old = crate::hd::read_png(&std::fs::read(file).ok()?).ok()?;
    if (old.width, old.height) != size {
        return Some((size.0 * size.1) as usize);
    }
    let old: Vec<u8> = old
        .rgba
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    Some(differ(&old, rgb))
}
/// Where the pictures go. A folder of the source tree is refused.
fn folder() -> PathBuf {
    let dir = std::env::var_os("VTM_GOLDEN").expect("VTM_GOLDEN names a folder for the pictures");
    std::fs::create_dir_all(&dir).expect("The folder can be made");
    let dir = PathBuf::from(dir)
        .canonicalize()
        .expect("The folder exists");
    let tree = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tree = tree.canonicalize().expect("The source tree exists");
    assert!(
        !dir.starts_with(&tree),
        "VTM_GOLDEN lies in the source tree"
    );
    dir
}

/// Writes the pictures that are missing and compares the others. With
/// VTM_GOLDEN_NEW set, a changed picture is also written beside the old one.
#[test]
#[ignore = "Paints with VTM_DATA into the folder VTM_GOLDEN"]
fn golden_pictures() {
    let dir = folder();
    let keep = std::env::var_os("VTM_GOLDEN_NEW").is_some();
    let work = |(shape, pixels): (&str, (u32, u32))| {
        let mut stage = Stage::installed();
        let (mut written, mut same, mut changed) = (0, 0, Vec::new());
        for (name, window) in WINDOWS {
            for fill in [Fill::Plain, Fill::Full] {
                let (mut g, _) = stage::open(*window, pixels, fill);
                stage.draw(&mut g, stage::AWAY);
                let img = stage.picture();
                let title = format!("{name} {fill:?} {shape}").replace(' ', "-");
                let file = dir.join(format!("{title}.png"));
                let (size, rgb) = ((img.width, img.height), flat(&img));
                let save = |file: &Path| {
                    let png = encode_png_rgb(size.0, size.1, &rgb).expect("A whole picture");
                    std::fs::write(file, png).expect("The picture can be written");
                };
                match compare(&file, size, &rgb) {
                    None => {
                        save(&file);
                        written += 1;
                    }
                    Some(0) => same += 1,
                    Some(n) => {
                        changed.push(format!("{title}: {n} pixels changed"));
                        if keep {
                            save(&dir.join(format!("{title}.new.png")));
                        }
                    }
                }
            }
        }
        (written, same, changed)
    };
    let (mut written, mut same, mut changed) = (0, 0, Vec::new());
    std::thread::scope(|s| {
        let work: Vec<_> = SHAPES
            .iter()
            .map(|&one| s.spawn(move || work(one)))
            .collect();
        for one in work {
            let (w, e, c) = one.join().expect("Every window paints");
            written += w;
            same += e;
            changed.extend(c);
        }
    });
    println!("{written} written, {same} same, {} changed", changed.len());
    assert!(changed.is_empty(), "\n{}", changed.join("\n"));
}

#[test]
fn changed_pixels_are_counted() {
    let mut img = Picture::filled(3, 2, 0xff46_4646);
    let before = flat(&img);
    assert_eq!(before, [70; 18]);
    img.rgba[..4].copy_from_slice(&[3, 2, 1, 255]);
    let after = flat(&img);
    assert_eq!(after[..3], [3, 2, 1], "The first row is the highest");
    assert_eq!(differ(&before, &after), 1);
    assert_eq!(differ(&before, &[72; 18]), 0);
}
