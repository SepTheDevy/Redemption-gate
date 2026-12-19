//! The module-start load set: the resources the module start loads before the main
//! menu opens, so that their `loaded` records have `first_cp` = `menu_ready`.
//!
//! The set is the union of rule groups: the six archives (mounted already), 13 layouts with the images they name,
//! every shipped font, the HUD and cursor images, the icons named by the data tables (`game.ndd` with `_L` and `_R`,
//! `game.ndg`, `game.ncd`, `effects.ned`), and the start-up data, strings, sounds, music and world materials. This
//! module loads the groups the rest of the module start does not load by itself; every load goes through the resource
//! lookup, which records it.

use vtm_formats::archive::{Resource, Resources};
use vtm_formats::ent::Tables;
use vtm_formats::nui::{self, LookupResolver, Resolver, Variant};
use vtm_platform::fs::GameFs;

/// The 13 module-start layouts; no other layout is loaded then.
pub const LAYOUTS: [&str; 13] = [
    "TitleScreen.nui",
    "mainMenu.nui",
    "statusBarSP.nui",
    "descSmall.nui",
    "descLargeSP.nui",
    "inventoryPane.nui",
    "characterPane.nui",
    "disciplinePane.nui",
    "questPane.nui",
    "subtitle.nui",
    "feedBar.nui",
    "escapeMenu.nui",
    "console.nui",
];

/// The `ui/Materials` images the HUD and cursor code name.
pub fn hud_images() -> Vec<String> {
    let mut v: Vec<String> = [
        "cursorAttack",
        "cursorDefault",
        "cursorNegative",
        "cursorPickup",
        "cursorScroll",
        "cursorSelect",
        "cursorTalk",
        "cursorTarget",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for kind in ["Electric", "Fire", "Holy", "Ice", "Sun"] {
        v.extend((0..=6).map(|k| format!("Pie{kind}{k}")));
    }
    v.extend((0..=5).map(|k| format!("discLevels{k}")));
    v.extend(
        ["electricIcon", "fireIcon", "holyIcon", "iceIcon", "sunIcon"]
            .iter()
            .map(|s| s.to_string()),
    );
    v
}

/// The world materials (`.nam`) and images, the default texture and the sounds of the start-up group that the rest of
/// the module start does not load.
const WORLD_MATERIALS: [&str; 3] = ["fade", "lensflare_object", "whiteflash"];
const WORLD_IMAGES: [&str; 6] = [
    "lensflare_object",
    "lightblob",
    "shadowblob",
    "silshadow",
    "walktarget",
    "white",
];
const STARTUP_SOUNDS: [&str; 5] = [
    "blood_drain_fast_lp.wav",
    "blood_drain_medium_lp.wav",
    "blood_drain_slow_lp.wav",
    "cash_pickup.wav",
    "coin_pickup.wav",
];

/// `<name>.tga` (the image request of a data-table icon or a code-named image, `tga use` §3).
fn tga(name: &[u8]) -> Vec<u8> {
    let mut n = name.to_vec();
    if !n.contains(&b'.') {
        n.extend_from_slice(b".tga");
    }
    n
}

/// `<icon>_<suffix>` of an icon name without extension.
fn variant(icon: &[u8], suffix: &[u8]) -> Vec<u8> {
    let stem = match icon.iter().rposition(|&b| b == b'.') {
        Some(p) => &icon[..p],
        None => icon,
    };
    let mut n = stem.to_vec();
    n.push(b'_');
    n.extend_from_slice(suffix);
    n
}

/// Loads the module-start groups through the resource lookup; returns the locators of everything that loaded (each
/// once, in loading order).
pub fn load(fs: &GameFs, res: &Resources, tables: &Tables) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let push = |out: &mut Vec<String>, loc: String| {
        if !out.contains(&loc) {
            out.push(loc);
        }
    };
    let open = |out: &mut Vec<String>, r: &Resource<'_>| {
        if let Some(o) = res.open_resource(fs, r)
            && let Some(loc) = res.locator(&o.found)
        {
            push(out, loc);
        }
    };

    // Every shipped font.
    for f in res.list(fs, b"ui", b"nfd") {
        open(&mut out, &Resource::Font(&f));
    }
    // The layouts with the images and fonts they name (the layout reader resolves them).
    let mut resolver = LookupResolver::new(fs, res);
    for l in LAYOUTS {
        let path = format!("ui\\{l}");
        if let Some(mut o) = res.open_resource(fs, &Resource::UiLayout(path.as_bytes())) {
            if let Some(loc) = res.locator(&o.found) {
                push(&mut out, loc);
            }
            nui::read(&mut o.stream, Variant::Normal, &mut resolver);
        }
    }
    // The HUD and cursor images.
    for n in hud_images() {
        resolver.bitmap(&tga(n.as_bytes()));
    }
    // The icons of the data tables, where the shipped file exists.
    for d in &tables.disciplines.lines {
        let icon = &d.discipline.icon;
        if icon.is_empty() {
            continue;
        }
        resolver.bitmap(&tga(icon));
        resolver.bitmap(&tga(&variant(icon, b"L")));
        resolver.bitmap(&tga(&variant(icon, b"R")));
    }
    for g in &tables.groups.lines {
        if !g.group.tab_icon.is_empty() {
            resolver.bitmap(&tga(&g.group.tab_icon));
        }
    }
    for c in &tables.clans.clans {
        if let Some(i) = &c.icon {
            resolver.bitmap(&tga(i));
        }
    }
    for e in &tables.effects.effects {
        if let Some(i) = &e.icon {
            resolver.bitmap(&tga(i));
        }
    }
    for loc in std::mem::take(&mut resolver.found) {
        push(&mut out, loc);
    }
    // The world materials and images, the default texture, the feeding loops and the money sounds.
    for m in WORLD_MATERIALS {
        open(&mut out, &Resource::Material(m.as_bytes()));
    }
    for i in WORLD_IMAGES {
        open(&mut out, &Resource::Texture(i.as_bytes()));
    }
    open(&mut out, &Resource::Texture(b"dflt"));
    for s in STARTUP_SOUNDS {
        open(&mut out, &Resource::Sound(s.as_bytes()));
        // `lipsync` §1: a created sound is given its lip file (none for these archived WAVs: the failed open of
        // `sounds/actors/blood_drain_fast_lp.nlp` … at the module start of every golden).
        if let Some(path) = res.media_path(fs, &Resource::Sound(s.as_bytes())) {
            open(&mut out, &Resource::LipSync(&path));
        }
    }
    out
}
