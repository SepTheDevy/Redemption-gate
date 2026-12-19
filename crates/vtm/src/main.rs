//! The engine executable:
//! - `vtm [--res WxH] [--shot FILE] [--perf-hud] [game options]`: the game of the install folder the
//!   executable is in (no command at all, or play options only, plays; `vtm play ...` still works and is the same);
//! - `vtm run --scenario <file> --out <dir> [--res WxH] [--game DIR] [--headless]`: one neutral scenario;
//! - `vtm bench [options]`: the benchmark of `bench` (a developer tool);
//! - `vtm version` / `vtm --version`, `vtm help` / `vtm --help` / `vtm -h`.

use std::io::Write;

/// Log records to standard error.
struct StderrLog;

impl log::Log for StderrLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::max_level()
    }

    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            let _ = writeln!(
                std::io::stderr(),
                "{} {}: {}",
                r.level(),
                r.target(),
                r.args()
            );
        }
    }

    fn flush(&self) {}
}

static LOGGER: StderrLog = StderrLog;

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
enum Command<'a> {
    /// `vtm run ...`: the arguments after `run`.
    Run(&'a [String]),
    /// `vtm bench ...`: the arguments after `bench`.
    Bench(&'a [String]),
    /// `vtm play ...` (the arguments after `play`), or any command line that does not start with a command (all of
    /// its arguments, none included): playing is the default.
    Play(&'a [String]),
    /// `vtm rt-selftest`: the ray-tracing self-test.
    RtSelftest,
    /// `vtm version` / `vtm --version`.
    Version,
    /// `vtm help` / `vtm --help` / `vtm -h`.
    Help,
}

/// The command of the arguments after the program name.
fn command(args: &[String]) -> Command<'_> {
    match args.split_first() {
        Some((cmd, rest)) if cmd == "run" => Command::Run(rest),
        Some((cmd, rest)) if cmd == "bench" => Command::Bench(rest),
        Some((cmd, rest)) if cmd == "play" => Command::Play(rest),
        Some((cmd, _)) if cmd == "rt-selftest" => Command::RtSelftest,
        Some((cmd, _)) if cmd == "version" || cmd == "--version" => Command::Version,
        Some((cmd, _)) if cmd == "help" || cmd == "--help" || cmd == "-h" => Command::Help,
        _ => Command::Play(args),
    }
}

fn main() {
    if log::set_logger(&LOGGER).is_ok() {
        // `VTM_LOG_DEBUG` set: debug messages too (developer diagnostics).
        let level = if std::env::var_os("VTM_LOG_DEBUG").is_some() {
            log::LevelFilter::Debug
        } else {
            log::LevelFilter::Info
        };
        log::set_max_level(level);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let status = match command(&args) {
        Command::Run(rest) => match vtm::run::parse_args(rest) {
            Ok(a) => vtm::run::run_command(&a),
            Err(e) => {
                eprintln!("vtm: {e}\n{}", vtm::run::USAGE);
                2
            }
        },
        Command::Bench(rest) => match vtm::bench::parse_args(rest) {
            Ok(a) => vtm::bench::bench_command(&a),
            Err(e) => {
                eprintln!("vtm: {e}\n{}", vtm::bench::USAGE);
                2
            }
        },
        Command::Play(rest) => match vtm::play::parse_args(rest) {
            Ok(a) => vtm::play::play_command(&a),
            Err(e) => {
                eprintln!("vtm: {e}\n{}", vtm::play::USAGE);
                2
            }
        },
        Command::RtSelftest => vtm::run::rt_selftest_command(),
        Command::Version => {
            println!("vtm {}", vtm_platform::release::VERSION);
            0
        }
        Command::Help => {
            println!(
                "{}\n{}\n{}",
                vtm::play::USAGE,
                vtm::run::USAGE,
                vtm::bench::USAGE
            );
            0
        }
    };
    // The process ends without the C library's exit handlers: some of the loaded graphics and audio libraries put
    // back, while they unload, signal handlers the script VM installed, and the VM's checked mode (`-Xcheck:jni`)
    // reports that as warnings from its still running watcher thread. Every output of the run is written and closed
    // at this point; only the standard streams are flushed.
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    // SAFETY: `_exit` ends the process at once; nothing runs after it.
    unsafe { _exit(status) }
}

unsafe extern "C" {
    /// The C library's immediate process end (POSIX `_exit`, also in the Windows C runtime).
    fn _exit(status: i32) -> !;
}

#[cfg(test)]
mod tests {
    use super::{Command, command};

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn no_arguments_play() {
        let none = args(&[]);
        assert_eq!(command(&none), Command::Play(&[]));
        let p = vtm::play::parse_args(&none).unwrap();
        assert_eq!(p, vtm::play::PlayArgs::default());
    }

    #[test]
    fn play_options_alone_are_play_with_every_argument() {
        for line in [
            &["--res", "1024x768", "-nocutscenes"][..],
            &["--perf-hud"],
            &["--perf-hud", "-window"],
            &["-window"],
            &["--shot", "menu.png"],
        ] {
            let short = args(line);
            let mut long = args(&["play"]);
            long.extend(short.iter().cloned());
            assert_eq!(command(&short), Command::Play(&short[..]), "{line:?}");
            assert_eq!(command(&long), Command::Play(&short[..]), "{line:?}");
            // The same options as with `play` written out.
            assert_eq!(
                vtm::play::parse_args(&short).unwrap(),
                vtm::play::parse_args(&long[1..]).unwrap()
            );
        }
        let p = vtm::play::parse_args(&args(&["--res", "1024x768", "-nocutscenes"])).unwrap();
        assert_eq!(p.res, Some((1024, 768)));
        assert_eq!(p.game_args, ["-nocutscenes"]);
    }

    #[test]
    fn each_command() {
        let run = args(&["run", "--scenario", "s.json", "--out", "o"]);
        assert_eq!(command(&run), Command::Run(&run[1..]));
        assert_eq!(command(&args(&["run"])), Command::Run(&[]));
        let bench = args(&["bench", "--scene", "mon2"]);
        assert_eq!(command(&bench), Command::Bench(&bench[1..]));
        let play = args(&["play", "-window"]);
        assert_eq!(command(&play), Command::Play(&play[1..]));
        assert_eq!(command(&args(&["play"])), Command::Play(&[]));
        for v in ["version", "--version"] {
            assert_eq!(command(&args(&[v])), Command::Version, "{v}");
        }
        for h in ["help", "--help", "-h"] {
            assert_eq!(command(&args(&[h])), Command::Help, "{h}");
        }
        // `vtm play --help` is play's own help.
        let play_help = args(&["play", "--help"]);
        assert_eq!(command(&play_help), Command::Play(&play_help[1..]));
        assert!(vtm::play::parse_args(&play_help[1..]).unwrap().help);
    }

    #[test]
    fn unknown_word_goes_to_play_and_fails_there() {
        for line in [
            &["--bogus"][..],
            &["--install", "/x"],
            &["--res"],
            &["--res", "big"],
        ] {
            let a = args(line);
            assert_eq!(command(&a), Command::Play(&a[..]), "{line:?}");
            assert!(vtm::play::parse_args(&a).is_err(), "{line:?}");
        }
        let e = vtm::play::parse_args(&args(&["--bogus"])).unwrap_err();
        assert!(e.contains("--bogus"), "{e}");
        // A word that is no command is play's (a game option, as after `play`).
        let word = args(&["walk"]);
        assert_eq!(command(&word), Command::Play(&word[..]));
        assert_eq!(vtm::play::parse_args(&word).unwrap().game_args, ["walk"]);
    }
}
