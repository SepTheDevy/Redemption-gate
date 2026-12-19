//! A check of a finished HD folder against the install it was made from: every key with status `ok` has a file the
//! engine would use, of the colour type of §9.2 step 6, and the
//! same way up as the original; no other PNG lies in the folder.
//!
//! The orientation test shrinks the HD image back to the original's size (box filter) and compares it with the
//! original and with the original turned upside down: the first must be at least as close.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use vtm_formats::archive::zip::crc32;
use vtm_formats::tga::decode_rgba;

use crate::image::Img;
use crate::manifest::{self, Status};
use crate::pngio::read_png;
use crate::review::REVIEW_DIR;
use crate::source::{Source, hd_rel_path, key_dir, normalize_prefix};
use crate::{MAX_HD_SIDE, WORK_DIR, par_map};

/// The result of [`verify`].
#[derive(Clone, Debug, Default)]
pub struct VerifyReport {
    /// HD files checked (keys with status `ok`).
    pub checked: usize,
    /// Rows by status: ok, excluded, failed.
    pub ok: usize,
    pub excluded: usize,
    pub failed: usize,
    /// HD files per directory of keys.
    pub per_dir: BTreeMap<String, usize>,
    /// Every problem found, one line each.
    pub problems: Vec<String>,
    /// The largest mean absolute difference (0..255) between a shrunk HD image and its original.
    pub worst_mean_diff: f64,
}

/// The HD image shrunk `s` times with a box filter, RGB.
fn shrink(hd: &Img, s: usize) -> Vec<f64> {
    let (w, h) = (hd.width / s, hd.height / s);
    let c = hd.channels;
    let mut out = vec![0f64; w * h * 3];
    for y in 0..hd.height {
        for x in 0..hd.width {
            let at = (y * hd.width + x) * c;
            let o = ((y / s) * w + x / s) * 3;
            for ch in 0..3 {
                out[o + ch] += f64::from(hd.data[at + ch]);
            }
        }
    }
    let n = (s * s) as f64;
    out.iter_mut().for_each(|v| *v /= n);
    out
}

/// Mean absolute RGB difference of the shrunk image against the original, rows in order or reversed.
fn mean_diff(small: &[f64], orig: &Img, flipped: bool) -> f64 {
    let (w, h) = (orig.width, orig.height);
    let mut sum = 0.0;
    for y in 0..h {
        let oy = if flipped { h - 1 - y } else { y };
        for x in 0..w {
            for ch in 0..3 {
                let a = small[(y * w + x) * 3 + ch];
                let b = f64::from(orig.data[(oy * w + x) * 4 + ch]);
                sum += (a - b).abs();
            }
        }
    }
    sum / (w * h * 3) as f64
}

/// Checks the HD folder `out` against `install`, for the keys under the `only` prefixes (all when empty).
pub fn verify(
    install: &Path,
    out: &Path,
    only: &[String],
    threads: usize,
) -> Result<VerifyReport, String> {
    let rows = manifest::read(out)?
        .ok_or_else(|| format!("{} has no {}", out.display(), manifest::MANIFEST))?;
    let src = Source::open(install)?;
    let only: Vec<String> = only.iter().map(|p| normalize_prefix(p)).collect();
    let in_scope = |k: &str| only.is_empty() || only.iter().any(|p| k.starts_with(p.as_str()));
    let mut rep = VerifyReport::default();
    let members: Vec<_> = src.members.iter().filter(|m| in_scope(&m.key)).collect();
    let mut expected: HashSet<PathBuf> = HashSet::new();
    let mut to_check = Vec::new();
    for m in &members {
        let Some(row) = rows.get(&m.key) else {
            rep.problems.push(format!("{}: no manifest row", m.key));
            continue;
        };
        match row.status {
            Status::Ok => {
                rep.ok += 1;
                let rel = hd_rel_path(&m.key).expect("ok rows have safe keys");
                expected.insert(rel.clone());
                to_check.push((*m, row, rel));
            }
            Status::Excluded => rep.excluded += 1,
            Status::Failed(_) => rep.failed += 1,
        }
    }
    let results = par_map(&to_check, threads, |(m, row, rel)| -> Result<f64, String> {
        let bytes = src.bytes(m)?;
        if crc32(&bytes) != row.crc32 {
            return Err("source CRC-32 differs from the manifest".into());
        }
        let (h, rgba) = decode_rgba(&bytes).ok_or("shorter than a TGA header")?;
        let orig = Img::new(usize::from(h.width), usize::from(h.height), 4, rgba);
        let (info, img) = read_png(&out.join(rel))?;
        if !info.rule1() {
            return Err(format!(
                "rule 1: {:?} {:?} interlaced={}",
                info.color, info.depth, info.interlaced
            ));
        }
        let (w, ht) = (orig.width as u32, orig.height as u32);
        let k = (1..=3u32).find(|&k| info.width == w << k && info.height == ht << k);
        let Some(k) = k else {
            return Err(format!(
                "rule 2: {}x{} for a {w}x{ht} original",
                info.width, info.height
            ));
        };
        if info.width as usize > MAX_HD_SIDE || info.height as usize > MAX_HD_SIDE {
            return Err(format!(
                "rule 2: {}x{} exceeds {MAX_HD_SIDE}",
                info.width, info.height
            ));
        }
        if 1 << k != row.scale {
            return Err(format!(
                "scale {} but the manifest says {}",
                1 << k,
                row.scale
            ));
        }
        let want_rgba = h.depth != 24;
        if want_rgba != (info.color == png::ColorType::Rgba) {
            return Err(format!("{:?} for a {}-bit original", info.color, h.depth));
        }
        let img = img.ok_or("not decodable as 8-bit RGB or RGBA")?;
        let small = shrink(&img, 1 << k);
        let straight = mean_diff(&small, &orig, false);
        let flipped = mean_diff(&small, &orig, true);
        if flipped + 1e-9 < straight {
            return Err(format!(
                "upside down: mean difference {straight:.2}, upside down {flipped:.2}"
            ));
        }
        Ok(straight)
    });
    for ((m, _, _), r) in to_check.iter().zip(results) {
        rep.checked += 1;
        match r {
            Ok(d) => {
                rep.worst_mean_diff = rep.worst_mean_diff.max(d);
                *rep.per_dir.entry(key_dir(&m.key).to_string()).or_default() += 1;
            }
            Err(e) => rep.problems.push(format!("{}: {e}", m.key)),
        }
    }
    // No PNG beyond the expected ones (outside the review and work folders), within the checked prefixes.
    let mut stack = vec![out.to_path_buf()];
    let skip: Vec<PathBuf> = [REVIEW_DIR, WORK_DIR].iter().map(|d| out.join(d)).collect();
    while let Some(d) = stack.pop() {
        let rd = std::fs::read_dir(&d).map_err(|e| format!("read {}: {e}", d.display()))?;
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            if p.is_dir() {
                if !skip.contains(&p) {
                    stack.push(p);
                }
                continue;
            }
            let Ok(rel) = p.strip_prefix(out) else {
                continue;
            };
            let is_png = rel.extension().is_some_and(|x| x == "png");
            let rel_key = rel
                .iter()
                .map(|c| c.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if is_png && in_scope(&rel_key) && !expected.contains(rel) {
                rep.problems
                    .push(format!("{}: PNG without an ok manifest row", rel.display()));
            }
        }
    }
    Ok(rep)
}
