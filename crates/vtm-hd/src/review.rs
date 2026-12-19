//! `review`: HTML pages that show, for each generated image, the original
//! next to the HD image, grouped by directory.
//!
//! Everything is written under `<HD folder>/review/`: `index.html`, the directory pages, and `orig/<key>.png`, the
//! originals at their own size. A page shows each original enlarged to the HD size with nearest-neighbour scaling
//! (the browser's `image-rendering: pixelated`), next to the HD file the engine would use.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use vtm_formats::tga::decode_rgba;

use crate::image::Img;
use crate::manifest::{self, Row, Status};
use crate::par_map;
use crate::pngio::{Compression, write_png};
use crate::source::{Source, hd_rel_path, key_dir};

/// The review folder inside the HD folder.
pub const REVIEW_DIR: &str = "review";
/// Images per directory page. Named default: the spec does not say how pages are split; a directory with more
/// images gets several pages.
pub const PAGE_SIZE: usize = 100;

/// What `review` wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReviewSummary {
    /// HTML pages, `index.html` included.
    pub pages: usize,
    /// Images shown (keys with status `ok`).
    pub images: usize,
}

/// HTML text escaping.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A relative URL of a key's file: path components joined with `/`, bytes other than ASCII letters, digits and
/// `-._~/` percent-encoded.
fn url(prefix: &str, key: &str) -> String {
    let rel = hd_rel_path(key).expect("ok rows have safe keys");
    let parts: Vec<String> = rel
        .iter()
        .map(|c| c.to_string_lossy().into_owned())
        .collect();
    let mut s = String::from(prefix);
    for b in parts.join("/").bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            s.push(b as char);
        } else {
            let _ = write!(s, "%{b:02X}");
        }
    }
    s
}

/// The page file of page `n` (from 0) of a directory.
fn page_name(dir: &str, n: usize) -> String {
    let d: String = dir
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("{d}-{}.html", n + 1)
}

const STYLE: &str = "body{font:14px/1.4 system-ui,sans-serif;margin:16px;background:#202124;color:#e8eaed}\
a{color:#8ab4f8}table{border-collapse:collapse}td,th{padding:2px 10px;text-align:left}\
section{margin:24px 0;border-top:1px solid #444;padding-top:8px}h2{font-size:15px;margin:4px 0}\
.pair{display:flex;gap:8px;flex-wrap:wrap}figure{margin:0;max-width:calc(50% - 4px)}\
figure img{max-width:100%;height:auto;display:block;\
background:repeating-conic-gradient(#888 0 25%,#bbb 0 50%) 0 0/16px 16px}\
.px{image-rendering:pixelated}figcaption{font-size:12px;color:#9aa0a6}";

fn head(title: &str) -> String {
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"><meta name=\"viewport\" \
         content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{STYLE}</style></head><body>\n",
        esc(title)
    )
}

/// Writes the review pages of the HD folder `out`, reading the originals from `install`.
pub fn review(out: &Path, install: &Path, threads: usize) -> Result<ReviewSummary, String> {
    let rows = manifest::read(out)?.ok_or_else(|| {
        format!(
            "{} has no {}: run generate first",
            out.display(),
            manifest::MANIFEST
        )
    })?;
    let src = Source::open(install)?;
    let by_key: HashMap<&str, usize> = src
        .members
        .iter()
        .enumerate()
        .map(|(i, m)| (m.key.as_str(), i))
        .collect();
    let rdir = out.join(REVIEW_DIR);
    if rdir.exists() {
        std::fs::remove_dir_all(&rdir).map_err(|e| format!("delete {}: {e}", rdir.display()))?;
    }
    std::fs::create_dir_all(&rdir).map_err(|e| format!("create {}: {e}", rdir.display()))?;

    let ok: Vec<&Row> = rows
        .values()
        .filter(|r| r.status == Status::Ok && hd_rel_path(&r.key).is_some())
        .collect();
    // The originals at their own size, in viewer order (the same orientation as the HD file, §6).
    let written = par_map(&ok, threads, |r| -> Result<(), String> {
        let i = *by_key
            .get(r.key.as_str())
            .ok_or_else(|| format!("{} is not in the install", r.key))?;
        let bytes = src.bytes(&src.members[i])?;
        let (h, rgba) = decode_rgba(&bytes).ok_or("shorter than a TGA header")?;
        let img = Img::new(usize::from(h.width), usize::from(h.height), 4, rgba);
        let img = if h.depth == 24 {
            img.first_channels(3)
        } else {
            img
        };
        let file = rdir
            .join("orig")
            .join(hd_rel_path(&r.key).expect("filtered"));
        if let Some(p) = file.parent() {
            std::fs::create_dir_all(p).map_err(|e| format!("create {}: {e}", p.display()))?;
        }
        write_png(&file, &img, Compression::Fast)
    });
    let mut missing = Vec::new();
    for (r, w) in ok.iter().zip(&written) {
        if let Err(e) = w {
            missing.push(format!("{}: {e}", r.key));
        }
    }

    let mut groups: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for r in &ok {
        groups.entry(key_dir(&r.key)).or_default().push(r);
    }
    let mut pages = 0;
    let mut index = head("vtm-hd review");
    index.push_str("<h1>vtm-hd review</h1>\n");
    let _ = writeln!(
        index,
        "<p>{} images: each original (left, enlarged to the HD size with nearest-neighbour scaling) next to its \
         HD file (right).</p>",
        ok.len()
    );
    index.push_str("<table><tr><th>directory</th><th>images</th><th>pages</th></tr>\n");
    for (dir, list) in &groups {
        let n_pages = list.len().div_ceil(PAGE_SIZE);
        let links: Vec<String> = (0..n_pages)
            .map(|n| format!("<a href=\"{}\">{}</a>", page_name(dir, n), n + 1))
            .collect();
        let _ = writeln!(
            index,
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(dir),
            list.len(),
            links.join(" ")
        );
        for (n, chunk) in list.chunks(PAGE_SIZE).enumerate() {
            let mut p = head(&format!("{dir} ({}/{n_pages})", n + 1));
            let nav =
                |m: usize, label: &str| format!(" · <a href=\"{}\">{label}</a>", page_name(dir, m));
            let _ = write!(p, "<p><a href=\"index.html\">index</a>");
            if n > 0 {
                p.push_str(&nav(n - 1, "previous"));
            }
            if n + 1 < n_pages {
                p.push_str(&nav(n + 1, "next"));
            }
            let _ = writeln!(p, "</p>\n<h1>{} ({}/{n_pages})</h1>", esc(dir), n + 1);
            for r in chunk {
                let (hw, hh) = (r.width * r.scale, r.height * r.scale);
                let _ = writeln!(
                    p,
                    "<section><h2>{}</h2><p>{}x{} → {hw}x{hh} · {} · {}</p><div class=\"pair\">\
                     <figure><img class=\"px\" src=\"{}\" width=\"{hw}\" height=\"{hh}\" loading=\"lazy\" alt=\"\">\
                     <figcaption>original, nearest-neighbour</figcaption></figure>\
                     <figure><img src=\"{}\" width=\"{hw}\" height=\"{hh}\" loading=\"lazy\" alt=\"\">\
                     <figcaption>HD</figcaption></figure></div></section>",
                    esc(&r.key),
                    r.width,
                    r.height,
                    esc(&r.upscaler),
                    esc(&r.model),
                    url("orig/", &r.key),
                    url("../", &r.key),
                );
            }
            p.push_str("</body></html>\n");
            let f = rdir.join(page_name(dir, n));
            std::fs::write(&f, p).map_err(|e| format!("write {}: {e}", f.display()))?;
            pages += 1;
        }
    }
    index.push_str("</table>\n");
    let others: Vec<&Row> = rows.values().filter(|r| r.status != Status::Ok).collect();
    if !others.is_empty() {
        index.push_str("<h2>Not generated</h2><table><tr><th>key</th><th>status</th></tr>\n");
        for r in others {
            let _ = writeln!(
                index,
                "<tr><td>{}</td><td>{}</td></tr>",
                esc(&r.key),
                esc(&r.status.to_string())
            );
        }
        index.push_str("</table>\n");
    }
    if !missing.is_empty() {
        index.push_str("<h2>Originals that could not be shown</h2><ul>\n");
        for m in &missing {
            let _ = writeln!(index, "<li>{}</li>", esc(m));
        }
        index.push_str("</ul>\n");
    }
    index.push_str("</body></html>\n");
    let f = rdir.join("index.html");
    std::fs::write(&f, index).map_err(|e| format!("write {}: {e}", f.display()))?;
    pages += 1;
    Ok(ReviewSummary {
        pages,
        images: ok.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_and_page_names() {
        assert_eq!(
            url("../", "materials/prague/a b.tga"),
            "../materials/prague/a%20b.png"
        );
        assert_eq!(page_name("3d/materials", 0), "3d_materials-1.html");
    }
}
