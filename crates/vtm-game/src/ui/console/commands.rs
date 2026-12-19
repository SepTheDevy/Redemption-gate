//! The 94 commands and their listing order.
//!
//! Implementation-defined choices (spec I, the recommended ones): a command that needs the controlled character does
//! nothing without one, unless the spec gives a message; `whereis <n>` with n ≠ 0 describes thing n like the
//! controlled character and prints nothing when it does not exist; `netstat` prints the fixed single-player
//! line; `cash` with blanks only does nothing; the unread values of `fog`, `shadow` and `stcmd` are 0;
//! `sethide`, `setsoak` and `vertexlight` without an argument do nothing.

use vtm_script::bridge::Guid;

use super::game::{ConsoleGame, Effect, EmitError, Setting, StreamKind, Switch};
use super::line::{
    blank, first_word_rest, integer, integer_then_numbers, integers, leading_integer,
    location_words, numbers, switch, words,
};
use crate::services::codex::{fill_placeholders, log_format, thing_type};

/// The command names in the listing order of `commands` and of TAB completion.
pub const NAMES: [&str; 94] = [
    "stcmd",
    "autoswitchtest",
    "fog",
    "vertexlight",
    "changescene",
    "pack",
    "setchronflag",
    "modellod",
    "setsoak",
    "stakeme",
    "jump",
    "camtest",
    "scenelist",
    "particles",
    "prelights",
    "killme",
    "totals",
    "netstat",
    "stopmusic",
    "addthing",
    "loadpath",
    "vault",
    "advancement",
    "timescale",
    "musicvolume",
    "maxopenedlocs",
    "team",
    "shell",
    "idkfa",
    "playambient",
    "framerate",
    "hands",
    "poisonme",
    "whereis",
    "cash",
    "xp",
    "echo",
    "frenzyme",
    "statustest",
    "maxfps",
    "soundcache",
    "dropcash",
    "aura",
    "endgame",
    "freeammo",
    "ping",
    "numshadows",
    "enemycount",
    "say",
    "freeze",
    "lightblobs",
    "pause",
    "changechronicle",
    "gamma",
    "zclip",
    "speed",
    "advance",
    "castdiscipline",
    "stopambient",
    "clearchronflag",
    "throwgib",
    "rename",
    "thinglights",
    "roomtype",
    "aitrace",
    "embraceme",
    "shapeshift",
    "commands",
    "scaleme",
    "addalldisciplines",
    "read",
    "noitemstatchecks",
    "sky",
    "diseaseme",
    "savepath",
    "adddiscipline",
    "ambientvolume",
    "humanity",
    "stcmd2",
    "combatmessages",
    "damageme",
    "getcls",
    "playmusic",
    "resume",
    "sethide",
    "setdetect",
    "ai",
    "emit",
    "heads",
    "shadow",
    "god",
    "freecasting",
    "getchronflag",
    "revive",
];

/// The command of a word (ASCII case ignored), `None` for an unknown word.
pub fn lookup(word: &[u8]) -> Option<&'static str> {
    NAMES
        .iter()
        .copied()
        .find(|n| n.as_bytes().eq_ignore_ascii_case(word))
}

/// TAB completion: the first name in listing order that starts with the whole text, lower-cased; `None` for
/// an empty text or no match.
pub fn complete(text: &[u8]) -> Option<&'static str> {
    if text.is_empty() {
        return None;
    }
    let prefix = text.to_ascii_lowercase();
    NAMES
        .iter()
        .copied()
        .find(|n| n.as_bytes().starts_with(&prefix))
}

/// Bytes kept of a location or scene word of `changescene` / `jump`.
pub const LOCATION_BYTES: usize = 31;
/// Bytes kept of an `aura` word.
pub const AURA_BYTES: usize = 128;
/// Bytes of the clipboard read by `echo *PASTE` and the piece length of its lines.
pub const PASTE_BYTES: usize = 511;
pub const PASTE_PIECE: usize = 128;
/// The highest chronicle flag the flag commands reach.
pub const CHRON_FLAG_MAX: i32 = 1024;

/// State the commands keep between lines.
#[derive(Clone, Debug, Default)]
pub struct CommandState {
    /// `camtest side`: the camera side choice, 0 or 1.
    pub camera_side: i32,
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

fn cut(s: &[u8], n: usize) -> &[u8] {
    &s[..s.len().min(n)]
}

fn num(v: impl std::fmt::Display) -> Vec<u8> {
    v.to_string().into_bytes()
}

fn first_word(arg: Option<&[u8]>) -> Option<&[u8]> {
    words(arg).first().copied()
}

/// The location index a `changescene` / `jump` word names: `#<i>` (leading integer of the rest) or a name
/// (ASCII case ignored, first match); `None` when not a valid index.
fn location_index<G: ConsoleGame + ?Sized>(game: &G, word: &[u8]) -> Option<i32> {
    let count = game.num_locations();
    if let Some(rest) = word.strip_prefix(b"#") {
        let i = integer(Some(rest));
        return (0..count).contains(&i).then_some(i);
    }
    location_named(game, word)
}

/// The first location whose name equals `word` (ASCII case ignored), as natives_seq §1.2 looks names up.
fn location_named<G: ConsoleGame + ?Sized>(game: &G, word: &[u8]) -> Option<i32> {
    (0..game.num_locations()).find(|&l| game.location_name(l).eq_ignore_ascii_case(word))
}

/// A chronicle flag number of the flag commands: the integer, above 1,024 → 1,024.
fn chron_flag<G: ConsoleGame + ?Sized>(game: &mut G, arg: Option<&[u8]>) -> Option<i32> {
    if arg.is_none() {
        game.print(b"You must pass a chronicle flag number to use this command.");
        return None;
    }
    Some(integer(arg).min(CHRON_FLAG_MAX))
}

/// `xp <slot> <amount>` on the host of a network game: the argument read as two integers; the
/// usage line when that fails, `Player <slot> is not valid.` for a free slot, else only that player's experience to
/// spend grows (nothing sent) and `Added <amount> XP to player <name>.` goes to the message log (the status bar's text
/// box).
fn net_xp<G: ConsoleGame + ?Sized>(arg: Option<&[u8]>, game: &mut G) {
    let text = String::from_utf8_lossy(arg.unwrap_or_default()).into_owned();
    let mut words = text.split_ascii_whitespace();
    let parsed = match (words.next(), words.next()) {
        (Some(a), Some(b)) => a.parse::<i64>().ok().zip(b.parse::<i32>().ok()),
        _ => None,
    };
    let Some((slot, amount)) = parsed else {
        game.print(b"Network usage: xp <player> <amount>");
        return;
    };
    match game.net_slot_player(slot).flatten() {
        None => game.print(format!("Player {slot} is not valid.").as_bytes()),
        Some((p, name)) => {
            game.add_experience_to_spend(p, amount);
            let mut line = format!("Added {amount} XP to player ").into_bytes();
            line.extend_from_slice(&name);
            line.push(b'.');
            game.print(&line);
        }
    }
}

/// Run a known command with its argument.
pub fn run<G: ConsoleGame + ?Sized>(
    name: &'static str,
    arg: Option<&[u8]>,
    state: &mut CommandState,
    game: &mut G,
) {
    let ctl = game.controlled();
    match name {
        // ---------------------------------------------------------------- §5
        "commands" => {
            for n in NAMES {
                game.print(n.as_bytes());
            }
        }
        "god" => god(arg, game),
        "xp" if arg.is_some() && game.net_slot_player(0).is_some() => net_xp(arg, game),
        "xp" => {
            if let Some(p) = ctl
                && game.thing_type(p) == thing_type::PLAYER
            {
                let xp = if arg.is_none() { 1000 } else { integer(arg) };
                game.award_experience(p, xp);
            }
        }
        "addthing" => addthing(ctl, arg, game),
        "echo" => echo(arg, game),
        "whereis" => {
            let n = integer(arg);
            let who = if n == 0 {
                ctl
            } else {
                game.thing_exists(n).then_some(n)
            };
            if let Some(t) = who {
                whereis(t, game);
            }
        }
        "scenelist" => {
            for l in 0..game.num_locations() {
                let line = cat(&[b"Loc ", &num(l), b": ", &game.location_name(l)]);
                game.print(&line);
            }
        }
        "advance" => {
            let v = integers(arg, true);
            if v.len() >= 2 {
                game.apply(Effect::Advance(v[0], v[1]));
            }
        }
        "changescene" => {
            let w = location_words(arg);
            // No word at all: nothing happens, nothing is printed (rev 3, O).
            if w.is_empty() {
                return;
            }
            let word = cut(w.first().copied().unwrap_or_default(), LOCATION_BYTES);
            if location_index(game, word).is_none() {
                game.print(&cat(&[b"Location ", word, b" not found."]));
                return;
            }
            // Original quirk: the scene change looks the location up by the word as typed, so `#<i>` finds
            // no location and nothing changes.
            let scene = cut(w.get(1).copied().unwrap_or_default(), LOCATION_BYTES);
            if let Some(loc) = location_named(game, word) {
                game.change_scene(loc, scene);
            }
        }
        "cash" => {
            let Some(p) = ctl else { return };
            if arg.is_none() {
                let line = cat(&[b"Current Cash: ", &num(game.money(p))]);
                game.print(&line);
            } else if let Some(&n) = integers(arg, false).first() {
                game.set_money(p, n);
            }
        }
        // ---------------------------------------------------------------- §7
        "addalldisciplines" => {
            let Some(p) = ctl else { return };
            // rev 5: the stored level n; the leading integer read as an unsigned number and limited to 4 (a
            // negative n gives 4, a word that is not a number 0); no argument: 2.
            let n = if arg.is_none() {
                2
            } else {
                (integer(arg) as u32).min(4) as i32
            };
            game.apply(Effect::AddAllDisciplines(p, n));
            game.print(b"Added all disciplines to the current control");
        }
        "adddiscipline" => {
            let Some(p) = ctl else { return };
            let text = arg.unwrap_or_default();
            let line = match game.add_discipline(p, text) {
                Some(name) => cat(&[
                    b"Discipline '",
                    &name,
                    b"' added and set to level 2 for current player",
                ]),
                None => cat(&[
                    b"Couldn't add discipline Discipline '",
                    text,
                    b"' to current player",
                ]),
            };
            game.print(&line);
        }
        "advancement" => {
            let slot = leading_integer(arg);
            let Some(p) = ctl else {
                if let Some(k) = slot {
                    game.apply(Effect::NetAdvancement(k, 0));
                }
                return;
            };
            if game.thing_type(p) == thing_type::PLAYER {
                game.apply(match slot {
                    Some(k) => Effect::NetAdvancement(k, p),
                    None => Effect::OpenAdvancement(p),
                });
            } else {
                game.print(b"The current control must be a player.");
            }
        }
        "ai" => {
            let on = switch(arg);
            game.apply(Effect::Switch(Switch::Ai, on));
            game.print(if on { b"AI enabled." } else { b"AI disabled." });
        }
        "aitrace" => {
            let on = first_word(arg).is_some_and(|w| w != b"0");
            game.print(if on {
                b"AI trace enabled."
            } else {
                b"AI trace disabled."
            });
        }
        "ambientvolume" => {
            // rev 5: an argument that is not a number does nothing (no argument likewise, Q400 default).
            let Some(n) = leading_integer(arg) else {
                return;
            };
            game.apply(Effect::AmbientVolume(n));
            game.print(&cat(&[b"Ambient volume set to ", &num(n), b"."]));
        }
        "aura" => {
            // No word, or a first word longer than 128 characters: nothing, no line (rev 3).
            let Some(word) = first_word(arg).filter(|w| w.len() <= AURA_BYTES) else {
                return;
            };
            game.apply(Effect::AuraText(word.to_vec()));
            // `MP_SETAURA` (`Aura set to %S`) filled by the `FormatNLS` rule with the token string `%S<word>`.
            let text = game.string_text(b"MP_SETAURA");
            let tokens = cat(&[b"%S", word]);
            let line = fill_placeholders(&text, &tokens, |k| game.string_text(k));
            game.print(&log_format(&line));
        }
        "autoswitchtest" => {
            let Some(p) = ctl else { return };
            match game.switch_weapon(p) {
                Some(true) => game.print(b"Weapon switch successful."),
                Some(false) => game.print(b"Weapon switch unsuccessful."),
                None => {}
            }
        }
        "camtest" => {
            let Some(p) = ctl else { return };
            if first_word(arg).is_some_and(|w| w.eq_ignore_ascii_case(b"side")) {
                state.camera_side = 1 - state.camera_side;
                let line = cat(&[b"Camera side is now: ", &num(state.camera_side)]);
                game.print(&line);
            } else {
                let v = integers(arg, false);
                if v.len() >= 3 {
                    game.apply(Effect::CameraTest(p, [v[0], v[1], v[2]]));
                }
            }
        }
        "castdiscipline" => {
            let Some(p) = ctl else { return };
            let text = arg.unwrap_or_default();
            let line = match game.cast_discipline(p, text) {
                Some(name) => cat(&[b"Cast '", &name, b"'."]),
                None => cat(&[b"Current player doesn't have discipline '", text, b"'."]),
            };
            game.print(&line);
        }
        "changechronicle" => {
            let w = location_words(arg);
            let file = w.first().copied().unwrap_or_default();
            if !game.change_chronicle(file) {
                game.print(&cat(&[b"Chronicle file ", file, b" not found."]));
            }
        }
        "clearchronflag" | "setchronflag" | "getchronflag" => {
            let Some(n) = chron_flag(game, arg) else {
                return;
            };
            let bit = usize::try_from(n).ok();
            let line = match name {
                "getchronflag" => {
                    let on = bit.is_some_and(|b| game.chronicle_flag(b));
                    cat(&[
                        b"Chron flag #",
                        &num(n),
                        if on { b" is SET" } else { b" is CLEAR" },
                    ])
                }
                _ => {
                    let on = name == "setchronflag";
                    if let Some(b) = bit {
                        game.set_chronicle_flag(b, on);
                    }
                    cat(&[
                        b"Chron flag #",
                        &num(n),
                        if on {
                            b" is now SET."
                        } else {
                            b" is now CLEAR."
                        },
                    ])
                }
            };
            game.print(&line);
        }
        "combatmessages" => print_switch(
            game,
            Switch::CombatMessages,
            switch(arg),
            b"Combat messages on.",
            b"Combat messages off.",
        ),
        "damageme" => {
            let Some(p) = ctl else { return };
            let v = numbers(arg);
            if arg.is_some() && v.is_empty() {
                game.print(b"Usage: damageme <amount> [<damageType>]");
                return;
            }
            let amount = v.first().copied().unwrap_or(20.0);
            let kind = v.get(1).map_or(0, |&t| t as i32);
            game.apply(Effect::DamageSelf(p, amount, kind));
        }
        "diseaseme" | "poisonme" => {
            let Some(p) = ctl else { return };
            let v = numbers(arg);
            if arg.is_some() && v.is_empty() {
                game.print(if name == "diseaseme" {
                    b"Usage: diseaseme <duration> [<level>]"
                } else {
                    b"Usage: poisonme <duration> [<level>]"
                });
                return;
            }
            let effect = if name == "diseaseme" {
                "ef_disease"
            } else {
                "ef_poison"
            };
            let seconds = v.first().copied().unwrap_or(30.0);
            let level = v.get(1).map_or(0, |&l| l as i32);
            game.apply(Effect::StartEffect(p, effect, seconds, level));
        }
        "dropcash" => {
            // rev 5: next to the game's player character (rev 6, Q401: the party's current member), the
            // leading integer of the first word as it is (a word that is not a number: 0); no argument: 1000. No line.
            let Some(p) = game.party_current_member() else {
                return;
            };
            let amount = first_word(arg).map_or(1000, |w| integer(Some(w)));
            game.apply(Effect::DropCash(p, amount));
        }
        "emit" => {
            let Some(p) = ctl else { return };
            match game.emit(p, arg) {
                Ok(()) => {}
                Err(EmitError::NoTemplate) => {
                    game.print(b"Could not find base test emitter template.")
                }
                Err(EmitError::NoParticle) => {
                    game.print(b"Could not find particle in test emitter template.")
                }
            }
        }
        "embraceme" => {
            if let Some(p) = ctl {
                game.apply(Effect::SetActorType(p, 0));
            }
        }
        "enemycount" => {
            if let Some(file) = arg {
                game.apply(Effect::DumpEnemyCounts(file.to_vec()));
                game.print(&cat(&[b"Enemy counts dumped to ", file]));
            }
        }
        "endgame" => game.apply(Effect::EndGame),
        "fog" => {
            let v = numbers(arg);
            if !v.is_empty() {
                let mut f = [0.0; 6];
                for (d, s) in f.iter_mut().zip(&v) {
                    *d = *s;
                }
                game.apply(Effect::Fog(f));
            }
        }
        "framerate" => {
            // rev 5: no argument or not a number: nothing.
            if let Some(n) = leading_integer(arg) {
                game.apply(Effect::Switch(Switch::FrameRate, n != 0));
            }
        }
        "freeammo" | "idkfa" => print_switch(
            game,
            Switch::FreeAmmo,
            switch(arg),
            b"Free ammo on.",
            b"Free ammo off.",
        ),
        "freecasting" => print_switch(
            game,
            Switch::FreeCasting,
            switch(arg),
            b"Free Casting enabled.",
            b"Free Casting disabled.",
        ),
        "freeze" => {
            if let Some(p) = ctl {
                let off = first_word(arg).is_some_and(|w| w.eq_ignore_ascii_case(b"off"));
                game.apply(Effect::Freeze(p, !off));
            }
        }
        "frenzyme" => {
            if let Some(p) = ctl {
                game.apply(Effect::Frenzy(p));
            }
        }
        "gamma" => {
            let g = numbers(arg).first().copied().unwrap_or(1.0);
            game.apply(Effect::Gamma(g));
        }
        "getcls" => {
            let c = game.cls_info();
            let dash = |t: &Option<Vec<u8>>| t.clone().unwrap_or_else(|| b"-".to_vec());
            let lines = [
                cat(&[
                    b"Chronicle   ",
                    &c.chronicle,
                    b" (",
                    &dash(&c.chronicle_title),
                    b")",
                ]),
                cat(&[b"Location    ", &c.world_file, b" (", &c.location, b")"]),
                cat(&[
                    b"Scene       ",
                    &c.scene_file,
                    b" (",
                    &dash(&c.scene_title),
                    b")",
                ]),
            ];
            for l in lines {
                game.print(&l);
            }
        }
        "hands" => {
            if let Some(p) = ctl {
                let off = first_word(arg).is_some_and(|w| w.eq_ignore_ascii_case(b"off"));
                game.apply(Effect::Hands(p, !off));
            }
        }
        "heads" => match first_word(arg) {
            None => {
                let on = game.setting(Setting::Heads) != 0.0;
                game.print(if on {
                    b"Heads are enabled."
                } else {
                    b"Heads are disabled."
                });
            }
            Some(w) => {
                let on = !(w.eq_ignore_ascii_case(b"off") || w == b"0");
                print_switch(
                    game,
                    Switch::Heads,
                    on,
                    b"Headss enabled.",
                    b"Heads disabled.",
                );
            }
        },
        "humanity" | "ping" | "rename" => {}
        "jump" => {
            let w = location_words(arg);
            // No word at all: nothing, no line, no location change (rev 3, O).
            if w.is_empty() {
                return;
            }
            let word = cut(w.first().copied().unwrap_or_default(), LOCATION_BYTES);
            match location_index(game, word) {
                None => game.print(&cat(&[b"Location ", word, b" not found."])),
                Some(loc) => {
                    // The leading integer of the second word, 0 without one (rev 3).
                    let entry = integer(w.get(1).copied());
                    game.apply(Effect::Jump(loc, entry));
                }
            }
        }
        "killme" => {
            if let Some(p) = ctl {
                game.apply(Effect::Kill(p));
            }
        }
        "lightblobs" => print_switch(
            game,
            Switch::LightBlobs,
            switch(arg),
            b"Lightblobs enabled",
            b"Lightblobs disabled.",
        ),
        "loadpath" | "savepath" => {
            if let Some(file) = arg {
                game.apply(Effect::CameraPath(name == "loadpath", file.to_vec()));
            }
        }
        "maxfps" => {
            // rev 3: no argument = off; an argument that is not a number (or blanks only, I) does nothing at all.
            let f = if arg.is_none() {
                0.0
            } else {
                match numbers(arg).first() {
                    Some(&f) => f,
                    None => return,
                }
            };
            match frame_cap_ms(f) {
                Some(ms) => {
                    game.apply(Effect::FrameCap(Some(ms)));
                    let line = cat(&[b"Framerate Cap: ON (", &cap_fps_text(ms), b" FPS)"]);
                    game.print(&line);
                }
                None => {
                    game.apply(Effect::FrameCap(None));
                    game.print(b"Framerate Cap: OFF");
                }
            }
        }
        "maxopenedlocs" => {
            if arg.is_none() {
                let n = game.setting(Setting::MaxOpenedLocations) as i64;
                game.print(&cat(&[b"Max opened locations: ", &num(n)]));
            } else {
                // rev 3: the leading integer as an unsigned 32-bit number, limited to 2 … 99; nothing printed.
                let n = (integer(arg) as u32).clamp(MIN_OPENED_LOCATIONS, MAX_OPENED_LOCATIONS);
                game.apply(Effect::Set(Setting::MaxOpenedLocations, f64::from(n)));
            }
        }
        "modellod" => {
            if arg.is_some() {
                let f = numbers(arg).first().copied().unwrap_or(0.0).max(0.0);
                game.apply(Effect::Set(Setting::LodFactor, f64::from(f)));
            }
            let f = game.setting(Setting::LodFactor) as f32;
            let line = format!("LODFactor = {:.6}.", f64::from(f));
            game.print(line.as_bytes());
        }
        "musicvolume" => {
            // rev 5: exactly `SetMusicVolume(n)`; not a number (or no argument, Q400 default): nothing.
            let Some(n) = leading_integer(arg) else {
                return;
            };
            game.apply(Effect::MusicVolume(n));
            game.print(&cat(&[b"Music volume set to ", &num(n), b"."]));
        }
        "netstat" => game.print(b"Network tx=0.000000, rx=0.000000, queue=0."),
        "noitemstatchecks" => print_switch(
            game,
            Switch::NoItemStatChecks,
            switch(arg),
            b"No Item Stat Checks enabled.",
            b"No Item Stat Checks disabled.",
        ),
        "numshadows" => {
            if arg.is_none() {
                let n = game.setting(Setting::NumShadows) as i64;
                game.print(&cat(&[b"Current # shadows per object: ", &num(n)]));
            } else {
                let n = integer(arg).min(10);
                game.apply(Effect::Set(Setting::NumShadows, f64::from(n)));
                game.print(&cat(&[b"Max object shadows set to: ", &num(n), b"."]));
            }
        }
        "pack" => {
            if let Some(p) = ctl {
                game.apply(Effect::Pack(p));
            }
        }
        "particles" => match first_word(arg) {
            None => {
                let on = game.setting(Setting::Particles) != 0.0;
                game.print(if on {
                    b"Particles are enabled."
                } else {
                    b"Particles are disabled."
                });
            }
            Some(w) if w.eq_ignore_ascii_case(b"off") || w == b"0" => print_switch(
                game,
                Switch::Particles,
                false,
                b"Particles enabled.",
                b"Particles disabled.",
            ),
            Some(w) if w.eq_ignore_ascii_case(b"on") || w == b"1" => print_switch(
                game,
                Switch::Particles,
                true,
                b"Particles enabled.",
                b"Particles disabled.",
            ),
            Some(_) => {}
        },
        "pause" => game.apply(Effect::Paused(true)),
        "resume" => game.apply(Effect::Paused(false)),
        "playambient" | "playmusic" => {
            let kind = if name == "playambient" {
                StreamKind::Ambient
            } else {
                StreamKind::Music
            };
            let text = arg.unwrap_or_default();
            let line = if game.play_stream(kind, text) {
                cat(&[b"Playing stream '", text, b"'."])
            } else {
                cat(&[b"Couldn't load stream '", text, b"'."])
            };
            game.print(&line);
        }
        "prelights" => {
            if let Some(w) = first_word(arg) {
                let on = !w.eq_ignore_ascii_case(b"off");
                game.apply(Effect::Switch(Switch::Prelights, on));
            }
            let on = game.setting(Setting::Prelights) != 0.0;
            game.print(if on {
                b"Prelit models enabled"
            } else {
                b"Prelit models disabled"
            });
        }
        "read" => {
            let Some(p) = ctl else { return };
            match arg {
                None => game.print(b"You must pass a text fragment to read to this command."),
                Some(t) => game.apply(Effect::Read(p, t.to_vec())),
            }
        }
        "revive" => {
            if let Some(p) = ctl {
                game.apply(Effect::Revive(p));
            }
        }
        "roomtype" => {
            // rev 5: set when below 26, else nothing; no argument: nothing; no line. Rev 6: an argument that is
            // not a number does nothing, and a negative one is compared unsigned (not below 26: nothing).
            if let Some(n) = leading_integer(arg)
                && (0..26).contains(&n)
            {
                game.apply(Effect::RoomType(n));
            }
        }
        "say" => {
            if let (Some(p), Some(t)) = (ctl, arg) {
                game.apply(Effect::Say(p, t.to_vec()));
            }
        }
        "scaleme" => {
            let Some(p) = ctl else { return };
            let v = numbers(arg);
            if arg.is_some() && v.is_empty() {
                game.print(b"Usage: scaleme duration x y z");
                return;
            }
            let at = |i: usize, d: f32| v.get(i).copied().unwrap_or(d);
            game.apply(Effect::Scale(
                p,
                at(0, 5000.0),
                [at(1, 1.0), at(2, 1.0), at(3, 1.0)],
            ));
        }
        "setdetect" => {
            if let Some(p) = ctl {
                // rev 5: the low 8 bits of the leading integer (`300` gives 44).
                game.apply(Effect::SetDetect(p, integer(arg) & 0xff));
            }
        }
        "sethide" => {
            if let (Some(p), Some(_)) = (ctl, arg) {
                game.apply(Effect::SetHide(p, integer(arg) & 0xff));
            }
        }
        "setsoak" => {
            let Some(p) = ctl else { return };
            let v = numbers(arg);
            // rev 5: both numbers are needed; an index outside 0 … 9 does nothing (I).
            if v.len() >= 2 && (0.0..10.0).contains(&v[0]) {
                game.apply(Effect::SetSoak(p, v[0] as i32, v[1]));
            }
        }
        "shadow" => shadow(arg, game),
        "shapeshift" => {
            if let Some(p) = ctl {
                game.apply(Effect::ShapeShift(p, arg.map(<[u8]>::to_vec)));
            }
        }
        "shell" => {
            if let Some(p) = ctl {
                game.apply(Effect::Shell(p, arg.map(<[u8]>::to_vec)));
                game.print(if arg.is_some() {
                    b"shell on."
                } else {
                    b"shell off."
                });
            }
        }
        "sky" => print_switch(
            game,
            Switch::Sky,
            switch(arg),
            b"Sky rendering enabled",
            b"Sky rendering disabled.",
        ),
        "soundcache" => {
            // rev 5: with a number (read as unsigned) every playing sound stops and the size changes; then,
            // also without an argument, the size in force.
            if let Some(n) = leading_integer(arg) {
                game.apply(Effect::Set(Setting::SoundCache, f64::from(n as u32)));
            }
            // Rev 6: the size prints as a signed 32-bit number (`soundcache -1` prints -1).
            let n = i64::from(game.setting(Setting::SoundCache) as u32 as i32);
            game.print(&cat(&[b"Sound Cache Size: ", &num(n), b" bytes."]));
        }
        "speed" => {
            let n = integer(arg).clamp(0, 6);
            game.apply(Effect::SpeedCheat(n));
            if n > 0 {
                game.print(&cat(&[b"Speed cheat set to level ", &num(n), b"."]));
            } else {
                game.print(b"Speed cheat disabled.");
            }
        }
        "stakeme" => {
            if let Some(p) = ctl {
                game.apply(Effect::Stake(p));
            }
        }
        "statustest" => game.apply(Effect::StatusTest),
        "stcmd" => {
            // rev 3: a word (the command name, cut to 27 bytes, I), then an integer and four reals; it acts once the
            // word was read, values not read are 0 (I).
            let Some((word, rest)) = first_word_rest(arg) else {
                return;
            };
            let Some(p) = ctl else { return };
            let (int, v) = integer_then_numbers(Some(rest)).unwrap_or((0, Vec::new()));
            let mut reals = [0.0; 4];
            for (d, s) in reals.iter_mut().zip(&v) {
                *d = *s;
            }
            game.apply(Effect::Storyteller {
                thing: p,
                name: cut(word, STCMD_NAME_BYTES).to_vec(),
                int,
                reals,
            });
        }
        "stcmd2" => {
            if let (Some(p), Some(t)) = (ctl, arg) {
                game.apply(Effect::StorytellerText(p, t.to_vec()));
            }
        }
        "stopambient" => game.apply(Effect::StopStream(StreamKind::Ambient)),
        "stopmusic" => game.apply(Effect::StopStream(StreamKind::Music)),
        "team" => {
            let Some(p) = ctl else { return };
            if arg.is_none() {
                let (t, o) = game.team(p);
                let line = cat(&[
                    b"Current team: ",
                    &num(t),
                    b" (original team ",
                    &num(o),
                    b")",
                ]);
                game.print(&line);
            } else {
                game.apply(Effect::SetTeam(p, integer(arg).min(19)));
            }
        }
        "thinglights" => {
            if arg.is_some() {
                let n = integer(arg);
                if (0..=8).contains(&n) {
                    game.apply(Effect::Set(Setting::ThingLights, f64::from(n)));
                }
            }
            let n = game.setting(Setting::ThingLights) as i64;
            game.print(&cat(&[b"Max thing lights = ", &num(n), b"."]));
        }
        "throwgib" => {
            if let (Some(p), Some(t)) = (ctl, arg) {
                game.apply(Effect::ThrowGib(p, t.to_vec()));
            }
        }
        "timescale" => {
            let s = numbers(arg).first().copied().unwrap_or(0.0);
            game.apply(Effect::TimeScale(s));
        }
        "totals" => {
            // rev 5: without a controlled character the original faults at the first actor (I: nothing).
            if ctl.is_none() {
                return;
            }
            let t = game.totals();
            game.print(&cat(&[b"Total XP value in scene : ", &num(t.xp)]));
            game.print(&cat(&[b"Total $$ value in scene : ", &num(t.money)]));
            game.print(&cat(&[b"Total item val in scene : ", &num(t.items)]));
            if let Some(file) = arg {
                game.apply(Effect::TotalsReport(file.to_vec()));
            }
        }
        "vault" => {
            if let Some(p) = ctl {
                game.apply(Effect::Vault(p));
            }
        }
        "vertexlight" => {
            if arg.is_some() {
                print_switch(
                    game,
                    Switch::VertexLight,
                    integer(arg) != 0,
                    b"Vertex lighting enabled.",
                    b"Vertex lighting disabled.",
                );
            }
        }
        "zclip" => {
            let z = numbers(arg).first().copied().unwrap_or(0.0);
            game.apply(Effect::ZClip(z));
        }
        _ => unreachable!("command {name} is in NAMES but has no handler"),
    }
}

/// The shadow type names of `shadow`.
/// Bytes kept of a `stcmd` command name (I: the original's buffer holds 27).
pub const STCMD_NAME_BYTES: usize = 27;
/// The limits of `maxopenedlocs` (rev 3).
pub const MIN_OPENED_LOCATIONS: u32 = 2;
pub const MAX_OPENED_LOCATIONS: u32 = 99;

/// The frame-rate cap of `maxfps f` (rev 3): f > 0 (a single-precision real) gives ⌊1000 / f + 0.5⌋ whole ms per
/// frame (0 above 2000 frames per second, the same as no cap); otherwise no cap.
pub fn frame_cap_ms(f: f32) -> Option<i32> {
    (f > 0.0).then(|| (1000.0f32 / f + 0.5).floor().min(i32::MAX as f32) as i32)
}

/// The rate a cap of `ms` prints (rev 3): 1000 / ms in double precision with six decimals; for 0 ms the C library's
/// infinity, which the original prints `1.#INF00`.
pub fn cap_fps_text(ms: i32) -> Vec<u8> {
    if ms == 0 {
        return b"1.#INF00".to_vec();
    }
    format!("{:.6}", 1000.0 / f64::from(ms)).into_bytes()
}

/// `shadow` (rev 3): no argument reports the values in force; a type 0 … 5 sets them and prints two lines.
fn shadow<G: ConsoleGame + ?Sized>(arg: Option<&[u8]>, game: &mut G) {
    let detail = |game: &G| {
        let t = game.setting(Setting::ShadowType) as i32;
        let p: Vec<String> = (0..4)
            .map(|i| format!("{:.2}", game.setting(Setting::ShadowParam(i)) as f32))
            .collect();
        format!("{t} {}", p.join(" ")).into_bytes()
    };
    let Some(a) = arg else {
        let line = cat(&[b"Current shadow detail ", &detail(game)]);
        game.print(&line);
        return;
    };
    // Blanks only: type 0 with the four parameters 0, as the original reads it (I).
    let (t, v) = if blank(Some(a)) {
        (0, Vec::new())
    } else {
        match integer_then_numbers(Some(a)) {
            Some(x) => x,
            None => {
                game.print(b"Invalid shadow args.");
                return;
            }
        }
    };
    let Some(kind) = usize::try_from(t).ok().and_then(|i| SHADOW_TYPES.get(i)) else {
        game.print(&cat(&[b"Invalid shadow detail ", &num(t), b"."]));
        return;
    };
    let mut params = [0.0; 4];
    for (d, s) in params.iter_mut().zip(&v) {
        *d = *s;
    }
    game.apply(Effect::Shadow(t, params));
    game.print(&cat(&[b"Shadow type ", &num(t), b": ", kind.as_bytes()]));
    let line = cat(&[b"Shadow detail: ", &detail(game)]);
    game.print(&line);
}

const SHADOW_TYPES: [&str; 6] = [
    "Off",
    "Drop",
    "Rough texture",
    "Full texture",
    "Full texture (HW)",
    "Full poly",
];

fn print_switch<G: ConsoleGame + ?Sized>(
    game: &mut G,
    which: Switch,
    on: bool,
    on_text: &[u8],
    off_text: &[u8],
) {
    game.apply(Effect::Switch(which, on));
    game.print(if on { on_text } else { off_text });
}

/// `god <n>`.
fn god<G: ConsoleGame + ?Sized>(arg: Option<&[u8]>, game: &mut G) {
    if arg.is_none() {
        return;
    }
    let Some(first) = game.first_party_member() else {
        return;
    };
    match integer(arg) {
        0 => game.set_invulnerable(first, false),
        1 => game.set_invulnerable(first, true),
        n @ (2 | 3) => {
            let Some(c) = game.controlled() else { return };
            let ty = game.thing_type(c);
            if ty != thing_type::ACTOR && ty != thing_type::PLAYER {
                return;
            }
            let on = n == 2;
            game.set_invulnerable(c, on);
            let name = game.display_name(c);
            let tail: &[u8] = if on {
                b" is now invulnerable."
            } else {
                b" is now vulnerable."
            };
            game.print(&cat(&[&name, tail]));
        }
        _ => {}
    }
}

/// `addthing <template> …`.
fn addthing<G: ConsoleGame + ?Sized>(ctl: Option<Guid>, arg: Option<&[u8]>, game: &mut G) {
    let Some(p) = ctl else {
        game.print(b"No current player to get coordinates from.");
        return;
    };
    for word in words(arg) {
        let line = if !game.template_exists(word) {
            cat(&[b"Couldn't find template ", word, b"."])
        } else if game.spawn_at(p, word) != 0 {
            cat(&[word, b" added at current player's position."])
        } else {
            cat(&[b"Error while adding ", word, b"."])
        };
        game.print(&line);
    }
}

/// `echo <text>`.
fn echo<G: ConsoleGame + ?Sized>(arg: Option<&[u8]>, game: &mut G) {
    let Some(text) = arg else { return };
    if text.eq_ignore_ascii_case(b"*CLS") {
        game.clear_log();
    } else if text.eq_ignore_ascii_case(b"*PASTE") {
        let Some(clip) = game.clipboard_text() else {
            return;
        };
        let clip = cut(&clip, PASTE_BYTES);
        for run in clip.split(|&b| b == b'\n' || b == b'\r') {
            for piece in run.chunks(PASTE_PIECE) {
                game.print(&log_format(piece));
            }
        }
    } else {
        game.print(&log_format(text));
    }
}

/// The floor number of a standing polygon: 4,194,304 · sector + index, as a 32-bit signed integer.
pub fn floor_number(polygon: Option<(i32, i32)>) -> i32 {
    polygon.map_or(-1, |(s, i)| s.wrapping_mul(4_194_304).wrapping_add(i))
}

/// The two `whereis` lines of a thing.
fn whereis<G: ConsoleGame + ?Sized>(t: Guid, game: &mut G) {
    let floor = floor_number(game.standing_polygon(t));
    let line = cat(&[
        b"Floor ",
        &num(floor),
        b": type ",
        &num(game.thing_type(t)),
        b", template ",
        &game.template_name(t),
    ]);
    game.print(&line);
    let line = match game.sector(t) {
        Some(s) => {
            let p = game.position(t).map(f64::from);
            format!("Pos ({:.1},{:.1},{:.1}), sector {s}", p[0], p[1], p[2]).into_bytes()
        }
        None => b"Outside world".to_vec(),
    };
    game.print(&line);
}
