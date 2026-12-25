//! Which pictures of the game are lights. Most lamps, panes and signs are ordinary walls to the game: the light is
//! painted into the picture and nothing in the material marks it. They are therefore listed by name here, by city,
//! with the part of the picture that shines.
//!
//! A new light needs one line in [`LIT`]. A picture that is taken for a light and is none needs one in [`DARK`].

use super::PanelKind::{self, *};

/// The part of a picture that gives off light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Part {
    /// All of it. Dark paint sends out little light by itself.
    Whole,
    /// The lit panes in a wall or a frame: texels brighter than this (linear) that are strongly coloured.
    Panes(f32),
    /// Only this rectangle: left, top, right and bottom as shares of the picture.
    Area([f32; 4]),
}

use Part::{Area, Panes, Whole};

/// The lit panes of the night streets, painted in yellow and orange on dark walls.
const LIT_PANES: Part = Panes(0.12);

/// The lights by the last part of the material's name, in lower case. A `*` at the start or the end of a pattern stands
/// for any text. The first match counts.
pub(super) const LIT: &[(&str, PanelKind, Part)] = &[
    // London.
    ("ctneon*", Neon, Whole),
    ("tenabrae_sign1_l", Neon, Whole),
    ("tenebrae_sign2_l", Lamp, Whole),
    ("tenebraegargoyleneon*", Neon, Whole),
    ("neonhalo_full", Neon, Whole),
    ("exit_sign_l", Neon, Whole),
    ("sllight1_l", Lamp, Whole),
    ("sllight2_l", Lamp, Whole),
    // The glass plates in the floor of Club Tenebrae.
    ("cttrim2_1_l", Lamp, Whole),
    ("window1_2_l", Window, LIT_PANES),
    ("window2_2_l", Window, Whole),
    ("window3_2_l", Window, LIT_PANES),
    (
        "ctstainedglass1_l",
        StainedGlass,
        Area([0.08, 0.30, 0.94, 0.96]),
    ),
    // New York.
    ("ghsign1_2_ny", Neon, Whole),
    ("ghsign2_2_ny", Neon, Whole),
    ("ghneoncredit2_ny", Neon, Whole),
    ("utneon*", Neon, Whole),
    ("utsign1_3_ny", Neon, Whole),
    ("utsign1_4_ny", Neon, Whole),
    ("utsign2_1_ny", Neon, Whole),
    ("utsign2_2_ny", Neon, Whole),
    ("utsignnewmoon1_2_ny", Neon, Whole),
    ("oflight1_1_ny", Lamp, Whole),
    ("oflight1_2_ny", Lamp, Whole),
    ("swlight1_1_ny", Lamp, Whole),
    ("swlight1_4_ny", Lamp, Whole),
    ("xmaslights", Lamp, Whole),
    ("utsign1_5_ny", Lamp, Whole),
    ("utsign4_ny", Other, Whole),
    ("utsign5_ny", Other, Whole),
    ("utsign6_ny", Other, Whole),
    ("utshopwindow3_ny", Window, Area([0.07, 0.14, 0.93, 0.75])),
    ("utshopwindow4_ny", Window, Whole),
    ("utwindownewmoon_ny", Window, Whole),
    ("utwindow3_1_ny", Window, Whole),
    ("window1_1_ny", Window, Whole),
    ("window1_4_ny", Window, Whole),
    ("window1_5_ny", Window, Whole),
    ("window1_7_ny", Window, Whole),
    ("window1_8_ny", Window, Whole),
    ("cfrosette2_ny", Sigil, Whole),
    ("cftrim7_ny", Sigil, Whole),
    ("oflava", Lava, Whole),
    // Prague.
    ("brick2_win5_p", Window, LIT_PANES),
    ("brick3_win4_p", Window, LIT_PANES),
    ("brick3_win5_p", Window, LIT_PANES),
    ("brick4_win4_p", Window, LIT_PANES),
    ("brick4_win5_p", Window, Panes(0.16)),
    ("4swindow1_p", Window, LIT_PANES),
    ("4swindow1_2_p", Window, LIT_PANES),
    ("pl2_window", Window, LIT_PANES),
    ("glwindow6_p", Window, LIT_PANES),
    ("glwindow7_p", Window, LIT_PANES),
    ("pmwindow_p", Window, LIT_PANES),
    ("pmwindow2_p", Window, LIT_PANES),
    ("win2_lrg_p", Window, LIT_PANES),
    ("win2_sml_p", Window, LIT_PANES),
    ("win2_set_p", Window, LIT_PANES),
    ("win_lrg_day_p", Window, Whole),
    ("win_lrg_nightinside_p", Window, Whole),
    ("ctwall2_window", Window, Area([0.30, 0.17, 0.72, 0.78])),
    ("udoor2_1_p", Window, Area([0.29, 0.09, 0.46, 0.26])),
    ("ststained_glass_p", StainedGlass, Whole),
    ("ststained_glass2_p", StainedGlass, Whole),
    ("tcwindow1_1_p", StainedGlass, Whole),
    ("smahzra2_p", Sigil, Whole),
    ("jldoor1_3_p", Sigil, Whole),
    ("jldoor1_4_p", Sigil, Whole),
    ("jldoor1_5_p", Sigil, Whole),
    ("jldoor1_6_p", Sigil, Whole),
    ("jldoor1_7_p", Sigil, Whole),
    ("unornarunestone2", Sigil, Whole),
    // Vienna.
    ("erwindow1_2_v", Window, LIT_PANES),
    ("orwindow1_2_v", Window, LIT_PANES),
    ("orwindow2_2_v", Window, LIT_PANES),
    ("window1_2_v", Window, LIT_PANES),
    ("window2_2_v", Window, LIT_PANES),
    ("window3_2_v", Window, LIT_PANES),
    ("window6_1_v", Window, LIT_PANES),
    ("window6_2_v", Window, LIT_PANES),
    ("window6_3_v", Window, LIT_PANES),
    ("door2_2_v", Window, LIT_PANES),
    ("dkstainedglass_v", StainedGlass, Whole),
    ("sdglass1_*", StainedGlass, Whole),
    ("hhlight*", Lamp, Whole),
    ("hhsymbol1_v", Sigil, Whole),
    // Every city: the painted wedges that stand for light in the air.
    ("lightvolume", Beam, Whole),
    // Things that stand in the levels.
    ("stainedglasslamp*", Lamp, Whole),
    ("lamp1_l_full", Lamp, Whole),
    ("lamparched_l_full", Lamp, Whole),
    ("lantern1", Lamp, Whole),
    ("lantern2", Lamp, Whole),
    ("lantern3", Lamp, Whole),
    ("lightcaged_full", Lamp, Whole),
    ("lightfluorescent_full", Lamp, Whole),
    ("lighthallide_full", Lamp, Whole),
    ("floodlight_full", Lamp, Whole),
    ("streetlight1_full", Lamp, Whole),
    ("tremerelamp1_full", Lamp, Whole),
    ("lightbouy_full", Lamp, Whole),
    ("examinationtable3_full", Lamp, Whole),
    ("trafficsignal1", Lamp, Panes(0.12)),
    ("x_raybox*", Screen, Whole),
    ("bloodanalysis1", Screen, Area([0.22, 0.02, 0.82, 0.29])),
    ("greenfrogsign1", Neon, Whole),
    ("glow", Other, Whole),
    ("firewood_full", Flame, Whole),
    ("cauldron1", Flame, Panes(0.12)),
    ("bloodvat1", Blood, Area([0.19, 0.12, 0.80, 0.94])),
    ("halo1_*", Lamp, Whole),
];

/// Pictures that shine in the material's description and are no light to see by: water, skies, marks on walls,
/// leaves, and the painted reflections of streetlamps on the road.
pub(super) const DARK: &[&str] = &[
    "*water*",
    "*sky*",
    "*dcl*",
    "*decal*",
    "*cobweb*",
    "*tree*",
    "*leaf*",
    "*leaves*",
    "*ivy*",
    "*bush*",
    "*branch*",
    "*grass*",
    "utlights*",
    "black",
];

/// The words by which an unlisted glowing picture gets its kind. The first one found in the name counts.
const WORDS: &[(&str, PanelKind)] = &[
    ("volume", Beam),
    ("beam", Beam),
    ("laser", Beam),
    ("neon", Neon),
    ("stain", StainedGlass),
    ("monitor", Screen),
    ("screen", Screen),
    ("window", Window),
    ("pane", Window),
    ("lantern", Lamp),
    ("lamp", Lamp),
    ("light", Lamp),
    ("bulb", Lamp),
    ("halo", Lamp),
    ("candle", Flame),
    ("flame", Flame),
    ("torch", Flame),
    ("fire", Flame),
    ("sign", Neon),
    ("lava", Lava),
    ("blood", Blood),
    ("vitae", Blood),
    ("potion", Alchemy),
    ("acid", Alchemy),
    ("rune", Sigil),
    ("glyph", Sigil),
];

/// The particle effects that give off light, by name. Smoke, steam, drips and the rest do not.
pub(super) const EMITTERS: &[(&str, PanelKind)] = &[
    ("candleflame", Flame),
    ("flame*", Flame),
    ("*flame", Flame),
    ("*laser", Beam),
    ("bluelightning", Other),
    ("blueelecarc", Other),
    ("hausteleporter", Sigil),
];

/// What the lists say about a material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Entry {
    Lit(PanelKind, Part),
    Dark,
    /// Not listed: only a light if the material says so and the picture looks like one.
    Unlisted,
}

/// Looks a material up by its full name, with or without folders.
pub(super) fn entry(material: &str) -> Entry {
    let name = last_part(material);
    if let Some(&(_, kind, part)) = LIT.iter().find(|e| matches(e.0, name)) {
        Entry::Lit(kind, part)
    } else if DARK.iter().any(|p| matches(p, name)) {
        Entry::Dark
    } else {
        Entry::Unlisted
    }
}

/// The kind of light a name speaks of, if any.
pub(super) fn guess(material: &str) -> Option<PanelKind> {
    let name = last_part(material);
    WORDS.iter().find(|w| name.contains(w.0)).map(|w| w.1)
}

/// The kind of light a particle effect gives, if any.
pub(super) fn emitter(effect: &str) -> Option<PanelKind> {
    EMITTERS.iter().find(|e| matches(e.0, effect)).map(|e| e.1)
}

fn last_part(material: &str) -> &str {
    material.rsplit(['\\', '/']).next().unwrap_or(material)
}

/// Whether `name` fits a pattern with an optional `*` at each end.
fn matches(pattern: &str, name: &str) -> bool {
    let core = pattern.trim_matches('*');
    match (pattern.starts_with('*'), pattern.ends_with('*')) {
        (false, false) => name == core,
        (false, true) => name.starts_with(core),
        (true, false) => name.ends_with(core),
        (true, true) => name.contains(core),
    }
}
