//! The `vtm-hd` command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use vtm_hd::image::{Img, nearest};
use vtm_hd::pngio::{Compression, read_png, write_png};
use vtm_hd::{
    BUILTIN, DEFAULT_MODEL, DEFAULT_SCALE, EXTERNAL_BATCH, GenerateOptions, Upscaler, clean,
    default_threads, find, generate, review, verify,
};

const USAGE: &str = "\
usage:
  vtm-hd                     upscale everything (run it from the game folder)
  vtm-hd review              write HD/review/index.html: each original next to its HD image
  vtm-hd clean               delete the HD folder (only one that vtm-hd wrote)

vtm-hd lives in the game folder, next to Resource.nob. It writes upscaled copies of the world textures
and the interface art into HD, which vtm uses by itself, and never changes the game's files.

It uses Real-ESRGAN when realesrgan-ncnn-vulkan is in the game folder (or on PATH), else a quick built-in
resize. Stop it at any time: the next run carries on. Keys listed in HD/exclude.txt keep the original.

options of a run (all optional):
  --upscaler PATH|builtin    another upscaler program, or the built-in resize
  --model NAME               its model (default realesrgan-x4plus)
  --models-dir DIR           its models folder
  --scale 2|4                default 4
  --only <key prefix>        only these images, e.g. ui/ (may be repeated)
  --install DIR              another game folder
  --out DIR                  another HD folder (review and clean take it too)
";

/// Where the upscaler is offered for download.
const UPSCALER_URL: &str = "https://github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.5.0";

/// The folder of this program: the package puts it into the game folder.
fn program_folder() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate vtm-hd: {e}"))?;
    let exe = exe.canonicalize().unwrap_or(exe);
    Ok(exe.parent().unwrap_or(Path::new(".")).to_path_buf())
}

/// The HD folder used by `review` and `clean` without `--out`. Named default (the spec gives these commands no
/// game folder): `HD` in the folder of the vtm-hd executable, which the package puts into the game folder, i.e.
/// the default HD folder of `generate`.
fn default_out() -> Result<PathBuf, String> {
    Ok(program_folder()?.join("HD"))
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
    // Without a command, or with options only, everything is upscaled.
    let cmd = match args.list.first() {
        Some(a) if !a.starts_with('-') || a == "-h" || a == "--help" => args.next(),
        _ => Some("generate".to_string()),
    };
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
        None => unreachable!("a command is always chosen"),
    };
    match r {
        Ok(code) => code,
        Err(e) => {
            eprintln!("vtm-hd: {e}");
            if e.starts_with("unknown") || e.contains("needs a value") {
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
    let mut upscaler = None;
    let mut model = DEFAULT_MODEL.to_string();
    let mut models_dir = None;
    let mut scale = DEFAULT_SCALE;
    let mut only = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--install" => install = Some(PathBuf::from(args.value(&a)?)),
            "--out" => out = Some(PathBuf::from(args.value(&a)?)),
            "--upscaler" => upscaler = Some(args.value(&a)?),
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
    let install = match install {
        Some(i) => i,
        None => program_folder()?,
    };
    let out = out.unwrap_or_else(|| install.join("HD"));
    let mut keep_finished = false;
    let up = match upscaler {
        Some(u) if u == BUILTIN => Upscaler::Builtin,
        Some(program) => Upscaler::External {
            program,
            model,
            models_dir,
        },
        None => match find::upscaler(&install, std::env::var_os("PATH").as_deref()) {
            Some(f) => {
                println!("Upscaling with {}", f.program.display());
                println!(
                    "This can take an hour or more. Stop it at any time; the next run carries on."
                );
                Upscaler::External {
                    program: f.program.display().to_string(),
                    model,
                    models_dir: models_dir.or(f.models_dir),
                }
            }
            None => {
                println!(
                    "Upscaling with the built-in resize. For sharper images, unpack Real-ESRGAN"
                );
                println!("({UPSCALER_URL}) into the game folder and run vtm-hd again.");
                keep_finished = true;
                Upscaler::Builtin
            }
        },
    };
    let mut o = GenerateOptions::new(&install, &out, up);
    if matches!(o.upscaler, Upscaler::External { .. }) {
        o.batch = EXTERNAL_BATCH;
    }
    o.keep_finished = keep_finished;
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
