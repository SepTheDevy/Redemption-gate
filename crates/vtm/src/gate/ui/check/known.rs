//! Faults that the windows had when these checks were written. Nothing may be
//! added; whoever repairs a window removes its lines. A line that no longer
//! holds fails the run as well, so the table can only shrink.
use super::{stage::SHAPES, survey::Found};

pub(super) struct Known {
    /// Window name; a star at the end stands for all that begin alike.
    window: &'static str,
    /// A name from `SHAPES`, or `ALL`.
    shape: &'static str,
    what: &'static str,
    /// Seen only with the installed fonts.
    fonts: bool,
}
const fn fault(window: &'static str, shape: &'static str, what: &'static str) -> Known {
    Known {
        window,
        shape,
        what,
        fonts: false,
    }
}
const fn lettering(window: &'static str, shape: &'static str, what: &'static str) -> Known {
    Known {
        window,
        shape,
        what,
        fonts: true,
    }
}

const ALL: &str = "all";
pub(super) const KNOWN: &[Known] = &[
    // The blood bar below a portrait is a control of its own.
    fault("world*", ALL, "Tab is small, 60 x 21"),
    fault("planner", ALL, "Tab is small, 60 x 21"),
    fault("powers*", ALL, "Tab is small, 60 x 21"),
    fault("feeding*", ALL, "Tab is small, 60 x 21"),
    fault("targeting*", ALL, "Tab is small, 60 x 21"),
    // The willpower strip.
    fault("world*", ALL, "Open is small, 64 x 18"),
    fault("world*", "1280x960", "Open is small, 63 x 18"),
    // Long names.
    lettering(
        "world reaction",
        ALL,
        r#""Teutonic hammer guard" is shortened"#,
    ),
    lettering("hud size", ALL, r#""Teutonic hammer guard 6" is shortened"#),
    lettering("hud size", ALL, r#""Teutonic hammer guard 7" is shortened"#),
    lettering("log", ALL, r#""Teutonic hammer guard 1" is shortened"#),
    lettering("log", ALL, r#""Teutonic hammer guard 2" is shortened"#),
    lettering("log", ALL, r#""Teutonic hammer guard 3" is shortened"#),
    // Lit although there is no search to clear.
    fault("answers in keys", "1280x720", "ClearKeys gives no answer"),
];

fn same(pattern: &str, window: &str) -> bool {
    pattern
        .strip_suffix('*')
        .map_or(pattern == window, |start| window.starts_with(start))
}

/// New faults, and lines of the table that are out of date. `part` names the
/// windows this run looked at.
pub(super) fn judge(found: &Found, fonts: bool, part: impl Fn(&str) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    for ((window, what), shapes) in found {
        let known = |shape: &str| {
            KNOWN.iter().any(|k| {
                same(k.window, window) && k.what == what && (k.shape == ALL || k.shape == shape)
            })
        };
        let new: Vec<_> = shapes.iter().filter(|s| !known(s)).copied().collect();
        if !new.is_empty() {
            out.push(format!("NEW  {window} | {what} | {}", new.join(", ")));
        }
    }
    for k in KNOWN.iter().filter(|k| part(k.window)) {
        let mut seen = found
            .keys()
            .filter(|(w, f)| same(k.window, w) && k.what == f);
        if seen.next().is_none() && k.fonts == fonts {
            out.push(format!("GONE  {} | {}", k.window, k.what));
        }
    }
    out
}

/// The kind of a check is the first word of its windows.
fn kind(window: &str) -> &'static str {
    match window.split(' ').next() {
        Some("card" | "details" | "bench") => "card",
        Some("colours") => "colours",
        Some("clicks") => "clicks",
        Some("settings") => "settings",
        Some("answers") => "answers",
        _ => "",
    }
}
pub(super) fn check(found: &Found, fonts: bool, wanted: &str) {
    let told = judge(found, fonts, |w| kind(w) == wanted);
    assert!(told.is_empty(), "\n{}", told.join("\n"));
}

#[test]
fn the_table_of_known_faults_is_reported() {
    println!("{} known faults, {} shapes", KNOWN.len(), SHAPES.len());
    for k in KNOWN {
        println!("{} | {} | {}", k.window, k.shape, k.what);
    }
    let mut found = Found::new();
    found.insert(
        ("a new window".into(), "a new fault".into()),
        vec!["1280x720"],
    );
    let told = judge(&found, false, |_| false);
    assert_eq!(told, ["NEW  a new window | a new fault | 1280x720"]);
}
