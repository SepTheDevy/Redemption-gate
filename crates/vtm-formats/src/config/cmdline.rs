//! Command-line options.
//!
//! The game parses the text after the program name: tokens at runs of blanks (space, tab), options `-name`
//! or `/name` compared ignoring ASCII case, arguments that consume the next tokens whatever they look like, the first
//! token that is not an option (including `-?`) ends the parse. Options are applied in order ([`CmdOption::apply`]).
//!
//! Engine switches: tokens beginning with `--` belong to the engine and are removed before the
//! game's parse ([`split_engine_switches`]); a switch that takes a value is written `--name=value`, so removing a
//! switch never removes a game token.
//!
//! Choice for a point the spec leaves open: for options whose argument "also ends at CR or LF", the
//! argument is the token up to its first CR or LF and the rest of that token is dropped.

use super::{GameConfig, Value};

/// `-user` arguments keep at most this many bytes.
pub const USER_MAX: usize = 127;
/// Name arguments keep at most this many bytes.
pub const NAME_MAX: usize = 31;

/// One applied option (after its arguments were read; a missing argument is `None`).
#[derive(Clone, Debug, PartialEq)]
pub enum CmdOption {
    Window,
    Full,
    /// `-size W [H]`: low 16 bits of each.
    Size {
        width: u32,
        height: Option<u32>,
    },
    /// `-depth D`: low 8 bits.
    Depth(Option<u32>),
    /// `-gamma G`: limited to 0.5 ... 2.0 (not a number: 0.5).
    Gamma(Option<f32>),
    /// `-render NAME` (31 bytes).
    Render(Option<Vec<u8>>),
    /// `-board N`: low 8 bits.
    Board(Option<u32>),
    /// `-tl`: option flag 1.
    Tl,
    /// `-32`: run-only option flag 2.
    Bits32,
    /// `-novsync`: option flag 8.
    NoVsync,
    /// `-zbuffer`: clears option flag 4.
    ZBuffer,
    /// `-nofog`: detail flag 0x4000.
    NoFog,
    /// `-vertexLight`: detail flag 1.
    VertexLight,
    /// `-shadowDetail M [D [H [MAX [FULL]]]]`: each missing argument leaves its value.
    ShadowDetail {
        mode: Option<u32>,
        detail: Option<f32>,
        height: Option<f32>,
        max_dist: Option<f32>,
        full_dist: Option<f32>,
    },
    /// `-modellod V`: V if V > 0, else 0.
    ModelLod(Option<f32>),
    /// `-maxmip N`: N as unsigned, at least 32.
    MaxMip(Option<u32>),
    /// `-skipmip N`: N as unsigned, at most 3.
    SkipMip(Option<u32>),
    DevMode,
    /// Accept `-console` for compatibility. The console is always enabled.
    Console,
    NoSound,
    NoCutscenes,
    Md,
    /// `-user DIR` (127 bytes).
    User(Option<Vec<u8>>),
    /// `-level NAME` (31 bytes).
    Level(Option<Vec<u8>>),
    /// `-scene NAME` (31 bytes).
    Scene(Option<Vec<u8>>),
    /// `-chron NAME` (31 bytes).
    Chron(Option<Vec<u8>>),
    /// `-auto`: no effect.
    Auto,
}

/// The parse of a command line: the options in order and the token that ended the parse, if any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommandLine {
    pub options: Vec<CmdOption>,
    pub stop: Option<Vec<u8>>,
}

fn is_blank(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// `atoi`: optional white space, optional sign, decimal digits; anything else stops; no digits = 0.
/// Overflow wraps modulo 2^32.
pub fn atoi(s: &[u8]) -> i32 {
    let mut i = 0;
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r') {
        i += 1;
    }
    let neg = match s.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let mut n: i32 = 0;
    while let Some(d) = s.get(i).filter(|b| b.is_ascii_digit()) {
        n = n.wrapping_mul(10).wrapping_add(i32::from(d - b'0'));
        i += 1;
    }
    if neg { n.wrapping_neg() } else { n }
}

/// `atof`: optional white space, optional sign, a decimal fraction with optional exponent; the longest
/// such prefix is the number; no number = 0.
pub fn atof(s: &[u8]) -> f64 {
    let mut i = 0;
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r') {
        i += 1;
    }
    let start = i;
    if matches!(s.get(i), Some(b'-' | b'+')) {
        i += 1;
    }
    let digits = |i: &mut usize| {
        let from = *i;
        while s.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i - from
    };
    let mut mantissa = digits(&mut i);
    if s.get(i) == Some(&b'.') {
        let mut j = i + 1;
        let frac = digits(&mut j);
        if mantissa + frac > 0 {
            i = j;
            mantissa += frac;
        }
    }
    if mantissa == 0 {
        return 0.0;
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(s.get(j), Some(b'-' | b'+')) {
            j += 1;
        }
        if digits(&mut j) > 0 {
            i = j;
        }
    }
    std::str::from_utf8(&s[start..i])
        .ok()
        .and_then(|t| t.parse::<f64>().ok())
        .unwrap_or(0.0)
}

/// Removes the engine switches (tokens beginning with `--`) from the program arguments: returns the switches and the
/// game's command-line text (the remaining arguments joined by one space).
pub fn split_engine_switches<S: AsRef<str>>(args: &[S]) -> (Vec<String>, String) {
    let mut engine = Vec::new();
    let mut game = Vec::new();
    for a in args {
        let a = a.as_ref();
        if a.starts_with("--") {
            engine.push(a.to_string());
        } else {
            game.push(a);
        }
    }
    (engine, game.join(" "))
}

/// The option names, lower case; `?` ends the parse although it is an accepted name.
const NAMES: [&str; 28] = [
    "window",
    "full",
    "size",
    "depth",
    "gamma",
    "render",
    "board",
    "tl",
    "32",
    "novsync",
    "zbuffer",
    "nofog",
    "vertexlight",
    "shadowdetail",
    "modellod",
    "maxmip",
    "skipmip",
    "devmode",
    "console",
    "nosound",
    "nocutscenes",
    "md",
    "user",
    "level",
    "scene",
    "chron",
    "auto",
    "?",
];

impl CommandLine {
    /// Parses the command-line text.
    pub fn parse(text: &[u8]) -> CommandLine {
        let tokens: Vec<&[u8]> = text
            .split(|&b| is_blank(b))
            .filter(|t| !t.is_empty())
            .collect();
        let mut out = CommandLine::default();
        let mut i = 0;
        while i < tokens.len() {
            let tok = tokens[i];
            let name = match tok.first() {
                Some(b'-' | b'/') => tok[1..].to_ascii_lowercase(),
                _ => {
                    out.stop = Some(tok.to_vec());
                    break;
                }
            };
            let Some(name) = NAMES
                .iter()
                .find(|n| n.as_bytes() == name.as_slice())
                .copied()
            else {
                out.stop = Some(tok.to_vec());
                break;
            };
            if name == "?" {
                out.stop = Some(tok.to_vec());
                break;
            }
            i += 1;
            // Arguments: the next tokens whatever they look like.
            let mut next = |blank_only: bool| -> Option<Vec<u8>> {
                let t = *tokens.get(i)?;
                i += 1;
                let t = if blank_only {
                    t
                } else {
                    let end = t
                        .iter()
                        .position(|&b| b == b'\r' || b == b'\n')
                        .unwrap_or(t.len());
                    &t[..end]
                };
                Some(t.to_vec())
            };
            let cut = |v: Vec<u8>, n: usize| v[..v.len().min(n)].to_vec();
            let int = |v: Option<Vec<u8>>| v.map(|v| atoi(&v) as u32);
            let real = |v: Option<Vec<u8>>| v.map(|v| atof(&v) as f32);
            let opt = match name {
                "window" => CmdOption::Window,
                "full" => CmdOption::Full,
                "size" => {
                    let Some(w) = next(false) else {
                        break;
                    };
                    CmdOption::Size {
                        width: atoi(&w) as u32,
                        height: int(next(false)),
                    }
                }
                "depth" => CmdOption::Depth(int(next(false))),
                "gamma" => CmdOption::Gamma(real(next(true))),
                "render" => CmdOption::Render(next(false).map(|v| cut(v, NAME_MAX))),
                "board" => CmdOption::Board(int(next(false))),
                "tl" => CmdOption::Tl,
                "32" => CmdOption::Bits32,
                "novsync" => CmdOption::NoVsync,
                "zbuffer" => CmdOption::ZBuffer,
                "nofog" => CmdOption::NoFog,
                "vertexlight" => CmdOption::VertexLight,
                "shadowdetail" => {
                    let mode = int(next(false));
                    let detail = real(next(false));
                    let height = real(next(false));
                    let max_dist = real(next(false));
                    let full_dist = real(next(false));
                    CmdOption::ShadowDetail {
                        mode,
                        detail,
                        height,
                        max_dist,
                        full_dist,
                    }
                }
                "modellod" => CmdOption::ModelLod(real(next(false))),
                "maxmip" => CmdOption::MaxMip(int(next(false))),
                "skipmip" => CmdOption::SkipMip(int(next(false))),
                "devmode" => CmdOption::DevMode,
                "console" => CmdOption::Console,
                "nosound" => CmdOption::NoSound,
                "nocutscenes" => CmdOption::NoCutscenes,
                "md" => CmdOption::Md,
                "user" => CmdOption::User(next(true).map(|v| cut(v, USER_MAX))),
                "level" => CmdOption::Level(next(true).map(|v| cut(v, NAME_MAX))),
                "scene" => CmdOption::Scene(next(false).map(|v| cut(v, NAME_MAX))),
                "chron" => CmdOption::Chron(next(false).map(|v| cut(v, NAME_MAX))),
                _ => CmdOption::Auto,
            };
            out.options.push(opt);
        }
        out
    }
}

impl CmdOption {
    /// Applies the option's effect. A missing argument has no effect.
    pub fn apply(&self, cfg: &mut GameConfig) {
        let r = &mut cfg.render;
        let s = &mut cfg.session;
        match self {
            CmdOption::Window => s.windowed = true,
            CmdOption::Full => s.windowed = false,
            CmdOption::Size { width, height } => {
                r.set("screenWidth", &Value::Int(*width));
                if let Some(h) = height {
                    r.set("screenHeight", &Value::Int(*h));
                }
            }
            CmdOption::Depth(Some(d)) => r.set("screenDepth", &Value::Int(*d)),
            CmdOption::Gamma(Some(g)) => {
                r.gamma = if g.is_nan() || *g < 0.5 {
                    0.5
                } else {
                    g.min(2.0)
                }
            }
            CmdOption::Render(Some(n)) => r.driver = n.clone(),
            CmdOption::Board(Some(n)) => r.set("useDevice", &Value::Int(*n)),
            CmdOption::Tl => r.values.option_flags |= 1,
            CmdOption::Bits32 => s.option_flags |= 2,
            CmdOption::NoVsync => r.values.option_flags |= 8,
            CmdOption::ZBuffer => r.values.option_flags &= !4,
            CmdOption::NoFog => r.values.detail_flags |= 0x4000,
            CmdOption::VertexLight => r.values.detail_flags |= 1,
            CmdOption::ShadowDetail {
                mode,
                detail,
                height,
                max_dist,
                full_dist,
            } => {
                let v = &mut r.values;
                if let Some(m) = mode {
                    v.shadow_mode = *m;
                }
                if let Some(x) = detail {
                    v.shadow_detail = *x;
                }
                if let Some(x) = height {
                    v.shadow_height = *x;
                }
                if let Some(x) = max_dist {
                    v.shadow_max_dist = *x;
                }
                if let Some(x) = full_dist {
                    v.shadow_full_dist = *x;
                }
            }
            CmdOption::ModelLod(Some(x)) => {
                r.values.model_lod_scale = if *x > 0.0 { *x } else { 0.0 }
            }
            CmdOption::MaxMip(Some(n)) => r.values.max_mip_size = (*n).max(32),
            CmdOption::SkipMip(Some(n)) => r.values.skip_mips = (*n).min(3),
            CmdOption::DevMode => s.debug_keys = true,
            CmdOption::NoSound => s.audio_off = true,
            CmdOption::NoCutscenes => s.videos_off = true,
            CmdOption::Md => s.default_player_template = b"christofmod".to_vec(),
            CmdOption::User(Some(d)) => s.user_dir = Some(d.clone()),
            CmdOption::Level(Some(n)) => s.level = Some(n.clone()),
            CmdOption::Scene(Some(n)) => s.scene = Some(n.clone()),
            CmdOption::Chron(Some(n)) => s.chron = Some(n.clone()),
            _ => {}
        }
    }
}
