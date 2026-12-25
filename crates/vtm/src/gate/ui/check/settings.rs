//! Settings files as older versions wrote them. The samples are written by
//! hand after the formats those versions used.
use super::{known, survey::Found};
use crate::gate::{
    interface::{Mode, Settings},
    keys::{Bind, Keys, Reaction},
};
use std::path::PathBuf;

/// A folder with one file, gone when the test is over.
struct Folder(PathBuf);
impl Folder {
    fn with(name: &str, file: &str, text: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("gate-ui-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file), text).unwrap();
        Self(dir)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn interface(name: &str, text: &str) -> Settings {
    let dir = Folder::with(name, "interface.json", text);
    Settings::load(Some(&dir.0))
}
fn controls(name: &str, text: &str) -> Keys {
    let dir = Folder::with(name, "controls.json", text);
    Keys::from_dir(Some(&dir.0))
}

/// The first layout: numbered cards, none of the later sizes.
const FIRST: &str = r#"{"mode":"Borderless","window":2,"rows":3,"scale":1,"tab":2,
    "locked":false,"cuts":[4,8],"zoom":2,"objective":false,"log":true,"log_size":[400,200],
    "order":[[0,1,2],[],[],[],[],[28,29]]}"#;
/// Before the sound page, the ray tracing steps and the free sizes.
const SECOND: &str = r#"{"mode":"Fullscreen","rows":4,"scale":2,"tab":3,"locked":true,
    "slots":[[{"Skill":"Aim"}],[],[],[],[{"Skill":"Jump"},{"Skill":"Aim"},"Gap",{"Skill":"Rest"}]]}"#;

#[test]
fn old_interface_files_keep_the_players_choices() {
    let s = interface("first", FIRST);
    assert_eq!(
        (s.mode, s.window, s.rows, s.scale),
        (Mode::Borderless, 2, 3, 1)
    );
    // The pages of that layout had other subjects, so it opens on the first.
    assert_eq!((s.tab, s.locked, s.zoom), (0, false, 2));
    assert_eq!((s.objective, s.log), (false, true));
    let new = Settings::default();
    assert_eq!(
        (s.portrait_px, s.log_size, s.hd_textures),
        (new.portrait_px, new.log_size, new.hd_textures)
    );
    assert!(s.order.is_none() && s.slots != new.slots);

    let s = interface("second", SECOND);
    assert_eq!(
        (s.mode, s.rows, s.scale, s.tab),
        (Mode::Fullscreen, 4, 2, 3)
    );
    assert_eq!(s.audio, new.audio);
    assert!(s.slots.iter().all(|lane| !lane.is_empty()));
}
#[test]
fn a_loaded_interface_file_reads_the_same_again() {
    for (name, text) in [
        ("again-first", FIRST),
        ("again-second", SECOND),
        ("empty", "{}"),
    ] {
        let s = interface(name, text);
        let written = serde_json::to_string(&s).unwrap();
        assert_eq!(interface(name, &written), s, "{name}");
    }
}
#[test]
fn a_broken_interface_file_gives_the_defaults() {
    for text in ["", "{\"rows\":", "[1,2]", "\u{0}\u{0}"] {
        assert_eq!(interface("broken", text), interface("none", "{}"));
    }
    let wild = r#"{"rows":-9,"scale":99,"tab":99,"zoom":99,"window":99,"cuts":[90,-4],
        "log_size":[-5,99999],"portrait_px":-1,"figure_px":99999}"#;
    let s = interface("wild", wild);
    assert!(s.bar_top() > 0 && s.columns() > 0);
}

/// Old own keys. Three of the commands have gone, one has another name.
const KEYS: &str = r#"{"classic":false,"changes":[["Jump",0,57],["Rest",0,19],
    ["GroupHide",1,20],["Shove",0,64],["Map",0,65],["Journal",1,66]]}"#;

#[test]
fn own_keys_survive_and_later_commands_get_their_defaults() {
    let (keys, new) = (controls("keys", KEYS), controls("no-keys", "{}"));
    let own = [(Bind::Tackle, 64), (Bind::Map, 65)];
    for &b in Bind::ALL {
        let now = keys.primary(b);
        if let Some((_, k)) = own.iter().find(|o| o.0 == b) {
            assert_eq!(now, *k);
        } else {
            // A default gives way only to a key that the player chose.
            let default = new.primary(b);
            let taken = [64, 65, 66].contains(&default);
            assert!(now == default || taken, "{b:?} {now} {default}");
        }
    }
    assert_eq!(keys.reaction(), Reaction::Ask);
}
#[test]
fn broken_key_files_give_the_defaults() {
    let new = controls("none-keys", "{}");
    for text in ["", "{\"classic\":tr", "[]"] {
        let keys = controls("broken-keys", text);
        assert!(Bind::ALL.iter().all(|&b| keys.primary(b) == new.primary(b)));
    }
}
/// A file from a later version, opened by this one.
#[test]
fn one_unknown_entry_costs_only_itself() {
    let mut found = Found::new();
    let mut tell = |file: &str, what: &str| {
        found.insert((format!("settings {file}"), what.into()), vec!["all"]);
    };
    let text = KEYS.replace("Jump", "SomethingLater");
    if controls("later-keys", &text).primary(Bind::Map) != 65 {
        tell("controls.json", "an unknown command resets every key");
    }
    let text = SECOND.replace("Jump", "SomethingLater");
    if interface("later", &text).rows != 4 {
        tell("interface.json", "an unknown card resets every setting");
    }
    known::check(&found, false, "settings");
}
