//! The `vtm-hd` command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use vtm_hd::image::{Img, nearest};
use vtm_hd::pngio::{Compression, read_png, write_png};
use vtm_hd::{
    BUILTIN, DEFAULT_MODEL, DEFAULT_SCALE, DEFAULT_UPSCALER, GenerateOptions, Upscaler, clean,
    default_threads, generate, review, verify,
};

const USAGE: &str = "\
usage:
  vtm-hd generate --install <game folder> [--out DIR] [--upscaler PATH|builtin] [--model NAME]
                  [--models-dir DIR] [--scale 2|4] [--only <key prefix>]...
  vtm-hd review [--out DIR] [--install <game folder>]
  vtm-hd clean [--out DIR]

generate  writes upscaled copies of the game's material textures into the HD folder
          (default <game folder>/HD), with manifest.tsv; keys listed in <DIR>/exclude.txt are skipped.
          The upscaler (default realesrgan-ncnn-vulkan, model realesrgan-x4plus, scale 4) is an
          external program that is not part of vtm; --upscaler builtin uses a plain Lanczos resize.
review    writes <DIR>/review/index.html: each original next to its HD image.
clean     deletes the HD folder (only one that vtm-hd wrote).

For review and clean, DIR defaults to the HD folder next to this program; review reads the
originals from the game folder that holds DIR unless --install is given.
";

/// The HD folder used by `review` and `clean` without `--out`. Named default (the spec gives these commands no
/// game folder): `HD` in the folder of the vtm-hd executable, which the package puts into the game folder, i.e.
/// the default HD folder of `generate`.
fn default_out() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate vtm-hd: {e}"))?;
    let exe = exe.canonicalize().unwrap_or(exe);
    Ok(exe.parent().unwrap_or(Path::new(".")).join("HD"))
}

/// The game folder `review` reads the originals from without `--install`. Named default: the folder that holds
/// the HD folder (the HD folder's default place is `<game folder>/HD`).
fn default_install(out: &Path) -> PathBuf {
    let o = out.canonicalize().unwrap_or_else(|_| out.to_path_buf());
    o.parent().unwrap_or(Path::new(".")).to_path_buf()
}

struct Args {
    list: Vec<String>,
    at: usize,
}

impl Args {
    fn next(&mut self) -> Option<String> {
        let a = self.list.get(self.at).cloned();
        self.at += 1;
        a
    }

    fn value(&mut self, flag: &str) -> Result<String, String> {
        self.next().ok_or_else(|| format!("{flag} needs a value"))
    }
}

fn main() -> ExitCode {
    let list: Vec<String> = std::env::args().skip(1).collect();
    let mut args = Args { list, at: 0 };
    let cmd = args.next();
    let r = match cmd.as_deref() {
        Some("generate") => cmd_generate(&mut args),
        Some("review") => cmd_review(&mut args),
        Some("clean") => cmd_clean(&mut args),
        Some("verify") => cmd_verify(&mut args),
        Some("nearest-upscaler") => cmd_nearest(&mut args),
        Some("-h" | "--help" | "help") => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some(other) => Err(format!("unknown command {other}")),
        None => Err("no command".into()),
    };
    match r {
        Ok(code) => code,
        Err(e) => {
            eprintln!("vtm-hd: {e}");
            if e.starts_with("unknown")
                || e.starts_with("no command")
                || e.contains("needs a value")
            {
                eprint!("{USAGE}");
                return ExitCode::from(2);
            }
            ExitCode::FAILURE
        }
    }
}

fn cmd_generate(args: &mut Args) -> Result<ExitCode, String> {
    let mut install = None;
    let mut out = None;
    let mut upscaler = DEFAULT_UPSCALER.to_string();
    let mut model = DEFAULT_MODEL.to_string();
    let mut models_dir = None;
    let mut scale = DEFAULT_SCALE;
    let mut only = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--install" => install = Some(PathBuf::from(args.value(&a)?)),
            "--out" => out = Some(PathBuf::from(args.value(&a)?)),
            "--upscaler" => upscaler = args.value(&a)?,
            "--model" => model = args.value(&a)?,
            "--models-dir" => models_dir = Some(PathBuf::from(args.value(&a)?)),
            "--scale" => {
                scale = args
                    .value(&a)?
                    .parse()
                    .map_err(|_| "--scale takes 2 or 4".to_string())?
            }
            "--only" => only.push(args.value(&a)?),
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    let install = install.ok_or("generate needs --install <game folder>")?;
    let out = out.unwrap_or_else(|| install.join("HD"));
    let up = if upscaler == BUILTIN {
        Upscaler::Builtin
    } else {
        Upscaler::External {
            program: upscaler,
            model,
            models_dir,
        }
    };
    let mut o = GenerateOptions::new(&install, &out, up);
    o.scale = scale;
    o.only = only;
    o.verbose = true;
    let t = Instant::now();
    let s = generate(&o)?;
    println!();
    println!(
        "{:<28} {:>8} {:>8} {:>8} {:>8}",
        "directory", "written", "ok", "excluded", "failed"
    );
    for (d, c) in &s.per_dir {
        println!(
            "{:<28} {:>8} {:>8} {:>8} {:>8}",
            d, c.written, c.ok, c.excluded, c.failed
        );
    }
    let ok: usize = s.per_dir.values().map(|c| c.ok).sum();
    println!(
        "generate: {} keys: {} written, {} up to date, {} ok in all, {} excluded, {} failed, {} old files deleted \
         ({:.1} s) -> {}",
        s.keys,
        s.written,
        s.skipped,
        ok,
        s.excluded,
        s.failures.len(),
        s.deleted,
        t.elapsed().as_secs_f64(),
        out.display()
    );
    for (k, e) in &s.failures {
        println!("failed {k}: {e}");
    }
    Ok(if s.failures.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn cmd_review(args: &mut Args) -> Result<ExitCode, String> {
    let mut out = None;
    let mut install = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => out = Some(PathBuf::from(args.value(&a)?)),
            "--install" => install = Some(PathBuf::from(args.value(&a)?)),
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    let out = match out {
        Some(o) => o,
        None => default_out()?,
    };
    let install = install.unwrap_or_else(|| default_install(&out));
    let t = Instant::now();
    let r = review::review(&out, &install, default_threads())?;
    println!(
        "review: {} images on {} pages ({:.1} s) -> {}",
        r.images,
        r.pages,
        t.elapsed().as_secs_f64(),
        out.join(review::REVIEW_DIR).join("index.html").display()
    );
    Ok(ExitCode::SUCCESS)
}

fn cmd_clean(args: &mut Args) -> Result<ExitCode, String> {
    let mut out = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => out = Some(PathBuf::from(args.value(&a)?)),
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    let out = match out {
        Some(o) => o,
        None => default_out()?,
    };
    clean(&out)?;
    println!("clean: deleted {}", out.display());
    Ok(ExitCode::SUCCESS)
}

/// Hidden: `verify --install DIR --out DIR [--only P]...` checks a finished HD folder (see `verify.rs`).
fn cmd_verify(args: &mut Args) -> Result<ExitCode, String> {
    let (mut install, mut out, mut only) = (None, None, Vec::new());
    while let Some(a) = args.next() {
        match a.as_str() {
            "--install" => install = Some(PathBuf::from(args.value(&a)?)),
            "--out" => out = Some(PathBuf::from(args.value(&a)?)),
            "--only" => only.push(args.value(&a)?),
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    let install = install.ok_or("verify needs --install")?;
    let out = out.ok_or("verify needs --out")?;
    let t = Instant::now();
    let r = verify::verify(&install, &out, &only, default_threads())?;
    for (d, n) in &r.per_dir {
        println!("{d:<28} {n:>8}");
    }
    for p in &r.problems {
        println!("problem: {p}");
    }
    println!(
        "verify: {} rows ok, {} excluded, {} failed; {} files checked, {} problems, worst mean difference to the \
         original {:.2} ({:.1} s)",
        r.ok,
        r.excluded,
        r.failed,
        r.checked,
        r.problems.len(),
        r.worst_mean_diff,
        t.elapsed().as_secs_f64()
    );
    Ok(if r.problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Hidden: a stand-in external upscaler with the command line of `realesrgan-ncnn-vulkan` (`-i IN -o OUT -s S`,
/// `-n`, `-m`, `-f` accepted and ignored) that enlarges every PNG of IN with nearest-neighbour sampling, for tests.
fn cmd_nearest(args: &mut Args) -> Result<ExitCode, String> {
    let (mut input, mut output, mut scale) = (None, None, 4usize);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-i" => input = Some(PathBuf::from(args.value(&a)?)),
            "-o" => output = Some(PathBuf::from(args.value(&a)?)),
            "-s" => scale = args.value(&a)?.parse().map_err(|_| "-s takes a number")?,
            "-n" | "-m" | "-f" => {
                args.value(&a)?;
            }
            _ => return Err(format!("unknown argument {a}")),
        }
    }
    let input = input.ok_or("-i needed")?;
    let output = output.ok_or("-o needed")?;
    for e in std::fs::read_dir(&input).map_err(|e| e.to_string())? {
        let p = e.map_err(|e| e.to_string())?.path();
        if p.extension().is_none_or(|x| x != "png") {
            continue;
        }
        let (_, img) = read_png(&p)?;
        let img: Img = img.ok_or("not 8-bit RGB/RGBA")?;
        let name = p.file_name().expect("a file");
        write_png(&output.join(name), &nearest(&img, scale), Compression::Fast)?;
    }
    Ok(ExitCode::SUCCESS)
}
