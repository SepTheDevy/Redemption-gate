//! The advanced display page's controls and the settings they show: the
//! built-in detail levels Very low .. High, the mapping of each check box and stepped slider to its `[render]` /
//! `[renderCustom]` setting (`masquerade.ini` keys, `config` §1.3), how a value is shown and how a
//! control is stored by OK. Vector: `ui_display_adv.tsv`. The engine's anti-aliasing control (an engine
//! extension): `anti alias` rev 3, vector `ui_display_adv_ext.tsv`; its DLSS control (an engine
//! extension, where DLSS is available): `dlss` rev 2 §3, the same vector; its vsync control (an engine
//! extension, value 8 of `optionFlags`): `vsync` rev 1 §2, the same vector.

use vtm_formats::config::{ANTI_ALIAS_MAX, DLSS_MAX, RenderValues};
use vtm_formats::nui;

/// The detail levels (`UI_DETAIL_*`): 0 very low, 1 low, 2 normal, 3 high, 4 custom.
pub const VERY_LOW: u32 = 0;
pub const CUSTOM: u32 = 4;

/// The game's built-in values of the levels Very low .. High (§10.4.3 table; `render settings` §3.1, the
/// model-LOD and shadow parameter sets of their indices included, §3.2, §3.3).
pub fn builtin_level(level: u32) -> Option<RenderValues> {
    crate::render_settings::builtin_level(level).map(|l| l.values)
}

/// A check box of the page: its element, the integer setting and bit it shows, and whether "checked" means the
/// bit is set (`true`) or clear (`false`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdvBox {
    pub element: &'static str,
    pub option_flags: bool,
    pub bit: u32,
    pub checked_when_set: bool,
    /// Whether OK reads this box (the bilinear box is not read; the 32-bit box neither: the 16-bit box decides).
    pub stored: bool,
}

const fn bx(
    element: &'static str,
    option_flags: bool,
    bit: u32,
    set: bool,
    stored: bool,
) -> AdvBox {
    AdvBox {
        element,
        option_flags,
        bit,
        checked_when_set: set,
        stored,
    }
}

/// The eleven check boxes.
pub const BOXES: [AdvBox; 11] = [
    bx("opdaHWTrans", false, 8, false, true),
    bx("opdaReflections", false, 16, false, true),
    bx("opda3dHeads", false, 512, false, true),
    bx("opdaStyledLights", false, 256, false, true),
    bx("opdaLightblobs", false, 4, false, true),
    bx("opdaSLLightmap", false, 1, false, true),
    bx("opdaSLVertex", false, 1, true, false),
    bx("opdaBilinear", false, 32, false, false),
    bx("opdaTrilinear", false, 32, true, true),
    bx("opdaBit16", true, 2, false, true),
    bx("opdaBit32", true, 2, true, false),
];

/// The nine stepped sliders: element and setting (`masquerade.ini` key).
pub const SLIDERS: [(&str, &str); 9] = [
    ("opdaModelLODScroll", "modelLODIndex"),
    ("opdaHeadLODScroll", "uiHeadLOD"),
    ("opdaParticleDetailScroll", "particleLOD"),
    ("opdaDecalsScroll", "maxDecals"),
    ("opdaNumMipsScroll", "maxMips"),
    ("opdaMipSelectionScroll", "maxMipSize"),
    ("opdaNumDLScroll", "maxThingLights"),
    ("opdaNumShadowsScroll", "maxThingShadows"),
    ("opdaShadDetScroll", "shadowDetailIndex"),
];

/// The mip sizes of the steps 0..4 of the mip selection slider.
const MIP_SIZES: [u32; 5] = [32, 64, 128, 256, 512];

/// Whether a box shows checked for these values.
pub fn box_checked(b: &AdvBox, v: &RenderValues) -> bool {
    let word = if b.option_flags {
        v.option_flags
    } else {
        v.detail_flags
    };
    (word & b.bit != 0) == b.checked_when_set
}

/// Stores a checked state of a box that OK reads: the bit set or cleared.
pub fn store_box(b: &AdvBox, checked: bool, v: &mut RenderValues) {
    let set = checked == b.checked_when_set;
    let word = if b.option_flags {
        &mut v.option_flags
    } else {
        &mut v.detail_flags
    };
    if set {
        *word |= b.bit;
    } else {
        *word &= !b.bit;
    }
}

/// trunc(10 × value) of a single-precision LOD value. The product is taken in single precision, the precision of
/// the setting, so that every step OK stores (value = step × 0.1 in single precision) shows as the same step again
/// (with an exact product step 7 would show as 6). The spec does not state the precision of this product.
fn tenths(value: f32) -> i64 {
    (10.0f32 * value).trunc() as i64
}

/// The step a slider shows for a setting, before the limit to the bar's range 0..n (a step outside it shows the
/// nearest end, [`shown_step`]).
pub fn raw_step(setting: &str, v: &RenderValues) -> Option<i64> {
    Some(match setting {
        "modelLODIndex" => i64::from(v.model_lod_index),
        "uiHeadLOD" => tenths(v.ui_head_lod),
        "particleLOD" => tenths(v.particle_lod),
        "maxDecals" => i64::from(v.max_decals / 50),
        "maxMips" => i64::from(v.max_mips) - 1,
        "maxMipSize" => MIP_SIZES
            .iter()
            .position(|&s| s == v.max_mip_size)
            .map_or(3, |i| i as i64),
        "maxThingLights" => i64::from(v.max_thing_lights) - 1,
        "maxThingShadows" => i64::from(v.max_thing_shadows),
        "shadowDetailIndex" => i64::from(v.shadow_detail_index),
        _ => return None,
    })
}

/// The step shown on a bar of `quanta` steps (0..quanta).
pub fn shown_step(setting: &str, v: &RenderValues, quanta: i32) -> Option<i32> {
    raw_step(setting, v).map(|s| s.clamp(0, i64::from(quanta.max(0))) as i32)
}

/// Stores a slider's step into its setting (OK).
pub fn store_step(setting: &str, step: i32, v: &mut RenderValues) {
    let u = step.max(0) as u32;
    match setting {
        // `render settings` §4: the model LOD and shadow detail steps set their parameter sets (§3.2,
        // §3.3).
        "modelLODIndex" => crate::render_settings::set_model_lod_index(v, u),
        "uiHeadLOD" => v.ui_head_lod = step as f32 * 0.1f32,
        "particleLOD" => v.particle_lod = step as f32 * 0.1f32,
        "maxDecals" => v.max_decals = 50 * u,
        "maxMips" => v.max_mips = u + 1,
        // Steps 0..4; any other step stores 256 (`ui_display_adv.tsv`).
        "maxMipSize" => v.max_mip_size = MIP_SIZES.get(u as usize).copied().unwrap_or(256),
        "maxThingLights" => v.max_thing_lights = (u + 1) & 0xFF,
        "maxThingShadows" => v.max_thing_shadows = u,
        "shadowDetailIndex" => crate::render_settings::set_shadow_detail_index(v, u),
        _ => {}
    }
}

/// The engine's anti-aliasing control on the advanced page (`anti alias` rev 3 §2; an engine extension:
/// the original has no anti-aliasing control, and its layout and string tables have neither the control nor a caption).
/// A stepped slider of [`AA_STEPS`] steps (Off, 2x, 4x, 8x; `quanta` 3, §5.6) on a framed bar like the page's own
/// rows, added to `optionsDisplayAdv.nui` when it is loaded ([`add_anti_alias_control`]). Its frame, caption, step
/// labels, track line and dots are pieces of the page's own art ([`aa_patches`]).
pub const AA_BAR: &str = "opdaAntiAliasScroll";
pub const AA_SLIDER: &str = "opdaAntiAliasSlider";
/// The steps 0..3 of the slider (Off, 2x, 4x, 8x): its `quanta`.
pub const AA_STEPS: i32 = ANTI_ALIAS_MAX as i32;

// Where the control stands. Layout rectangles are pane-local, origin bottom left, y up; the art's places below are
// given as columns and rows of the page as shown (row 0 at the top, layout y = 479 − row). The page's art
// (`OpsDisplayAdv*.tga`): the "reflections" row's bar is columns 45..225, rows 165..182 (18 rows: a light top row and
// left column, a black inner outline, a dark fill; a black divider at column 211 before its check box cell); "draw
// sky" is 4 rows above it, "3d ui heads" (rows 207..224) leaves a band of rows 183..206. The added bar has the
// neighbours' left and right edges and height and stands in the middle of the band, rows 186..203, with 3 rows above
// and below.
/// The added bar's frame: x, y, width, height.
pub const AA_FRAME: (i32, i32, i32, i32) = (45, 276, 181, 18);
/// The neighbouring "reflections" bar in the page's art (the frame's model).
pub const AA_MODEL_BAR: (i32, i32, i32, i32) = (45, 297, 181, 18);
/// The top row of the added bar and of the model on the page.
const FRAME_TOP: i32 = 186;
const MODEL_TOP: i32 = 165;
/// The stepped bar (the drawn track's extent) and its slider: `slider2.tga` is 13 × 17 with its last row clear, so
/// its 16 shown rows fill the frame below the light top row and the black row under it; travel 73 − 13 = 60, a step
/// every 20 columns. It takes the bar's width between the `off` label (columns 121..132) and the `8x` label
/// (columns 209..221).
pub const AA_BAR_RECT: (i32, i32, i32, i32) = (135, AA_FRAME.1, 73, 17);
/// The caption's first column: the caption (67 columns) centred in columns 47..119, the bar's fill left of the `off`
/// label.
const CAPTION_X: i32 = 50;
/// The page row of the caption's base line (the bottom row of its short letters) in the added bar: 11 rows under the
/// bar's top, as in every captioned bar of the page.
const BASE_ROW: i32 = FRAME_TOP + 11;
/// Copy only the glyph pixels of a piece (`nui::BackgroundPatch::key`): its black outline on a bar's fill, its darker
/// outline on the page's brown.
const KEY_ON_BAR: u8 = 0x04;
const KEY_ON_BROWN: u8 = 0x24;

/// A patch from the art's columns `x0..=x1`, rows `r0..=r1` (page rows, row 0 at the top) to column `dx`, its bottom
/// row on page row `bottom`.
fn art(
    (x0, r0, x1, r1): (i32, i32, i32, i32),
    (dx, bottom): (i32, i32),
    key: Option<u8>,
) -> nui::BackgroundPatch {
    nui::BackgroundPatch {
        src: (x0, 479 - r1, x1 - x0 + 1, r1 - r0 + 1),
        dst: (dx, 479 - bottom),
        key,
    }
}

/// The glyphs of the caption `anti-aliasing`, cut from the "static lighting" caption (its bar's top row 143, base line
/// row 154): name, ink columns and the gap after it (the art's: 2 after `a`, else 1). `ti`, `li` and `ing` are cut
/// whole, with the art's own spacing. The hyphen (`-`, which the page's art does not contain) is made of art pieces:
/// the crossbar row of that caption's first `t` (columns 487..490, row 150) at the middle of the short letters, with
/// a black outline from a bar's inner black row.
const CAPTION: [(&str, i32, i32, i32); 9] = [
    ("a", 480, 484, 2),
    ("n", 530, 536, 1),
    ("ti", 487, 492, 1),
    ("-", 487, 490, 1),
    ("a", 480, 484, 2),
    ("li", 504, 507, 1),
    ("a", 480, 484, 2),
    ("s", 470, 474, 1),
    ("ing", 528, 542, 0),
];
const CAPTION_TOP: i32 = 143;

/// The background patches of the control (`nui::BackgroundPatch`), all copies of the page's own art (`ui/
/// anti alias` rev 3 §2):
/// * the frame: the "reflections" bar without its caption (columns 105..164) and divider (column 211), its clean fill
///   repeated over the gap;
/// * the caption `anti-aliasing`: glyphs cut from the "static lighting" caption ([`CAPTION`]), only their pixels (gold
///   and black outline), on the frame's base line;
/// * the step labels: `off` of the decals track (columns 250..261, rows 244..253, on the brown) and `8` of the
///   "# char dynamic lights" track (columns 566..571, rows 244..251), the low / high labels' size, and `x` of the
///   "texture filtering" caption (columns 289..294, rows 197..201), their short letters' bottom row on the caption's
///   base line;
/// * the track line: the two ends of the "# automatic mip levels" track line (columns 256..385, rows 314..317: a light
///   row, two black rows, a shadow row), joined, its top row 7 rows under the slider's top as on that track;
/// * four step dots: the inner 5 × 5 of a dot of that track (columns 281..285, rows 301..305), centred over the
///   slider's middle column at each step, a row above the line.
pub fn aa_patches() -> Vec<nui::BackgroundPatch> {
    // The frame.
    let mut out = frame_patches(0, FRAME_TOP);
    // The caption.
    let shift = BASE_ROW - (CAPTION_TOP + 11);
    let mut x = CAPTION_X;
    for (name, x0, x1, gap) in CAPTION {
        if name == "-" {
            let row = BASE_ROW - 2;
            let black = |x0: i32, x1: i32, dx: i32, r: i32| {
                art((x0, MODEL_TOP + 1, x1, MODEL_TOP + 1), (dx, r), None)
            };
            out.push(black(47, 52, x - 1, row - 1));
            out.push(black(47, 52, x - 1, row + 1));
            out.push(black(47, 47, x - 1, row));
            out.push(black(47, 47, x + 4, row));
            out.push(art(
                (x0, CAPTION_TOP + 7, x1, CAPTION_TOP + 7),
                (x, row),
                None,
            ));
        } else {
            // The ink columns with the outline column on each side; the rows of the bar's fill.
            out.push(art(
                (x0 - 1, CAPTION_TOP + 2, x1 + 1, CAPTION_TOP + 16),
                (x - 1, CAPTION_TOP + 16 + shift),
                Some(KEY_ON_BAR),
            ));
        }
        x += x1 - x0 + 1 + gap;
    }
    // The step labels (`off` and `8` with their outline ring on the brown; `x` from a caption bar).
    out.push(off_label(120, BASE_ROW));
    out.push(art(
        (565, 243, 572, 252),
        (208, 252 + BASE_ROW - 251),
        Some(KEY_ON_BROWN),
    ));
    out.push(art(
        (288, 196, 295, 202),
        (215, 202 + BASE_ROW - 201),
        Some(KEY_ON_BAR),
    ));
    // The track line and dots.
    out.extend(track_patches(AA_BAR_RECT, AA_STEPS));
    out
}

/// The frame of an added row: the "reflections" bar without its caption (columns
/// 105..164) and divider (column 211), its clean fill repeated over the gap, moved `shift` columns right and with its
/// top row on page row `top`.
fn frame_patches(shift: i32, top: i32) -> Vec<nui::BackgroundPatch> {
    let model = |x0: i32, x1: i32, dx: i32| {
        art(
            (x0, MODEL_TOP, x1, MODEL_TOP + 17),
            (dx + shift, top + 17),
            None,
        )
    };
    vec![
        model(45, 104, 45),
        model(47, 104, 105),
        model(47, 49, 163),
        model(166, 210, 166),
        model(210, 210, 211),
        model(212, 225, 212),
    ]
}

/// The `off` label of the decals track (columns 250..261, rows 244..253, with its outline ring on the brown) at
/// column `x`, the bottom row of its short letters on page row `base`.
fn off_label(x: i32, base: i32) -> nui::BackgroundPatch {
    art(
        (249, 243, 262, 254),
        (x, 254 + base - 250),
        Some(KEY_ON_BROWN),
    )
}

/// The drawn track of an added row's stepped bar `rect` (x, y, width, height of the bar) with `steps` steps: the two
/// ends of the "# automatic mip levels" track line (columns 256..385, rows 314..317), joined, its top row 7 rows
/// under the slider's top as on that track, and one dot per step (the inner 5 × 5 of a dot of that track, columns
/// 281..285, rows 301..305), centred over the slider's middle column at each step, a row above the line.
pub(super) fn track_patches(rect: (i32, i32, i32, i32), steps: i32) -> Vec<nui::BackgroundPatch> {
    let (bx, by, bw, bh) = rect;
    let slider_top = 479 - (by + bh - 1);
    let line_top = slider_top + 7;
    let half = (bw - 2) / 2;
    let mut out = vec![
        art((256, 314, 256 + half, 317), (bx + 1, line_top + 3), None),
        art(
            (385 - (bw - 4 - half), 314, 385, 317),
            (bx + 2 + half, line_top + 3),
            None,
        ),
    ];
    let travel = bw - 13;
    for step in 0..=steps {
        let centre = bx + 6 + travel * step / steps;
        out.push(art((281, 301, 285, 305), (centre - 2, line_top - 2), None));
    }
    out
}

/// Adds an added row's stepped bar `bar` with its slider `slider` to the advanced page's layout (made from a stepped
/// bar of the page, `opdaShadDetScroll`: slider art `slider2.tga`, flag `0x2` on the bar as on the shipped ones, so the
/// control draws over the patched art like them), its extent `rect`, `quanta` steps, and its background `patches`.
/// Nothing is added when the layout lacks those elements or already has the bar. Returns whether it was added.
pub(super) fn add_row(
    layout: &mut nui::Layout,
    (bar_name, slider_name): (&str, &str),
    rect: (i32, i32, i32, i32),
    quanta: i32,
    patches: Vec<nui::BackgroundPatch>,
) -> bool {
    let find = |name: &str| {
        let n = lower(name);
        layout.elements.iter().find(|e| e.name == n).cloned()
    };
    if find(bar_name).is_some() {
        return false;
    }
    let (Some(bar), Some(slider)) = (find("opdaShadDetScroll"), find("opdaShadDetSlider")) else {
        return false;
    };
    let mut slider = slider;
    slider.name = lower(slider_name);
    slider.pos = (rect.0, rect.1);
    let mut bar = bar;
    bar.name = lower(bar_name);
    bar.pos = (rect.0, rect.1);
    bar.size = (rect.2, rect.3);
    bar.quanta = quanta;
    bar.slider = Some(slider.name.clone());
    layout.elements.extend([slider, bar]);
    layout.engine_elements += 2;
    layout.engine_patches.extend(patches);
    true
}

fn lower(name: &str) -> Vec<u8> {
    name.to_ascii_lowercase().into_bytes()
}

/// Adds the anti-aliasing control to the advanced page's layout: the background
/// patches of the framed bar, its caption, labels and track ([`aa_patches`]) and a stepped bar with its slider (made
/// from a stepped bar of the page: slider art `slider2.tga`, flag `0x2` on the bar as on the shipped ones, so the
/// control draws over the patched art like them). Nothing is added when the layout lacks those elements or already
/// has the control. Returns whether it was added.
pub fn add_anti_alias_control(layout: &mut nui::Layout) -> bool {
    add_row(
        layout,
        (AA_BAR, AA_SLIDER),
        AA_BAR_RECT,
        AA_STEPS,
        aa_patches(),
    )
}

/// The engine's DLSS control on the advanced page (`dlss` rev 2 §3; an engine extension, added only where
/// DLSS is available): a stepped slider built and drawn as the anti-aliasing row ([`add_anti_alias_control`]): the
/// same framed bar (the "reflections" row's pieces), a caption `nvidia dlss` and end labels composed from glyphs cut
/// from the page's painted captions and labels, a drawn track with one dot per step and `slider2.tga`
/// ([`dlss_patches`]). Its steps depend on the output size in force: at least 2560 x 1440 ([`DLSS_STEPS`]), five steps
/// Off, DLAA, Quality, Balanced, Performance (`quanta` 4, labels `off` and `perf`); below it ([`DLSS_DLAA_STEPS`]), two
/// steps Off and DLAA (`quanta` 1, labels `off` and `dlaa`).
pub const DLSS_BAR: &str = "opdaDlssScroll";
pub const DLSS_SLIDER: &str = "opdaDlssSlider";
/// The steps 0..4 of the slider at an output of at least 2560 x 1440: its `quanta`.
pub const DLSS_STEPS: i32 = DLSS_MAX as i32;
/// The steps 0..1 (Off, DLAA) of the slider below that size: its `quanta`.
pub const DLSS_DLAA_STEPS: i32 = 1;

/// The slider's `quanta` (its highest step): [`DLSS_STEPS`] with the upscaling steps, else [`DLSS_DLAA_STEPS`].
pub fn dlss_quanta(upscaling: bool) -> i32 {
    if upscaling {
        DLSS_STEPS
    } else {
        DLSS_DLAA_STEPS
    }
}

// Where the control stands (Q908 (m8-dlss)): the free band of the right column between the "detail level" caption
// (its lowest row 106) and the "static lighting" box (its border from row 142), rows 107..141: an 18-row bar in it
// with 8 rows above and 9 below, at the columns of that column's bars (417..597, as wide as the left column's
// 45..225: the anti-aliasing row's frame pieces moved 372 columns right).
/// The added bar's frame: x, y, width, height.
pub const DLSS_FRAME: (i32, i32, i32, i32) = (417, 347, 181, 18);
/// The columns from the left column's bars (the model of the frame) to the right column's.
const DLSS_SHIFT: i32 = 417 - 45;
/// The top row of the added bar on the page.
const DLSS_TOP: i32 = 115;
/// The page row of the caption's base line: 11 rows under the bar's top, as in every captioned bar of the page.
const DLSS_BASE: i32 = DLSS_TOP + 11;
/// The stepped bar (the drawn track's extent), as the anti-aliasing bar's: 69 columns, travel 56, a step every 14 with
/// five steps (every 56 with two). It takes the bar between the `off` label (columns 486..499) and the `perf` or `dlaa`
/// label (columns 571..594).
pub const DLSS_BAR_RECT: (i32, i32, i32, i32) = (501, DLSS_FRAME.1, 69, 17);
/// The caption's first column: the caption (57 columns) in columns 423..479 of the bar's fill left of `off`.
const DLSS_CAPTION_X: i32 = 423;
/// The first column of the right end label (`perf` or `dlaa`).
const DLSS_PERF_X: i32 = 571;

/// A glyph cut from a painted caption: page columns
/// `x0..=x1` (the ink with an outline column where no neighbouring letter's ink is) of the caption whose bar's top row
/// is `top` (its base line `top + 11`), rows `top + 2..=top + 16`; placed with column `x0` at `dx` and its base line on
/// page row `base`. Only the glyph's ink and black outline are copied.
fn glyph(x0: i32, x1: i32, top: i32, dx: i32, base: i32) -> nui::BackgroundPatch {
    art(
        (x0, top + 2, x1, top + 16),
        (dx, top + 16 + base - (top + 11)),
        Some(KEY_ON_BAR),
    )
}

/// The caption bars the DLSS glyphs come from: "static lighting" and "draw sky" (bar top row 143), "vertex" and
/// "lightmap" (their cell's base line row 170: top 159), "reflections" (top 165).
const TOP_STATIC: i32 = 143;
const TOP_VERTEX: i32 = 159;
const TOP_REFLECTIONS: i32 = 165;

/// The glyphs of the caption `nvidia dlss`: letter, cut columns, caption top, the columns from the cut's first column
/// to its ink's first column, its ink width and the gap after it (1, as the page's captions; the word gap 5). `n`, `i`, `a`, `l`, `s` from "static lighting", `d` from "draw sky", `v` from "vertex".
const DLSS_CAPTION: [Glyph; 10] = [
    ("n", 530, 536, TOP_STATIC, 0, 6, 1),
    ("v", 435, 441, TOP_VERTEX, 1, 5, 1),
    ("i", 491, 493, TOP_STATIC, 1, 1, 1),
    ("d", 106, 113, TOP_STATIC, 1, 7, 1),
    ("i", 491, 493, TOP_STATIC, 1, 1, 1),
    ("a", 479, 485, TOP_STATIC, 1, 5, 5),
    ("d", 106, 113, TOP_STATIC, 1, 7, 1),
    ("l", 503, 506, TOP_STATIC, 1, 2, 1),
    ("s", 469, 475, TOP_STATIC, 1, 5, 1),
    ("s", 469, 475, TOP_STATIC, 1, 5, 0),
];

/// The glyphs of the end label `perf` (the page's labels have no `p`, `e` or `r`: cut from captions, as the
/// anti-aliasing row's `x`): `p` from "lightmap", `er` from "vertex", `f` from "reflections"; their base line on the
/// caption's.
const DLSS_PERF: [Glyph; 4] = [
    ("p", 568, 575, TOP_VERTEX, 1, 6, 1),
    ("e", 443, 449, TOP_VERTEX, 1, 5, 1),
    ("r", 450, 454, TOP_VERTEX, 0, 5, 1),
    ("f", 116, 122, TOP_REFLECTIONS, 1, 5, 0),
];

/// The glyphs of the end label `dlaa` (`dlss` rev 2 §3; Q913 (m8-dlss2)), composed like `perf` and the
/// caption: `d` from "draw sky", `l` and `a` from "static lighting", at caption size, their base line on the caption's.
const DLSS_DLAA: [Glyph; 4] = [
    ("d", 106, 113, TOP_STATIC, 1, 7, 1),
    ("l", 503, 506, TOP_STATIC, 1, 2, 1),
    ("a", 479, 485, TOP_STATIC, 1, 5, 1),
    ("a", 479, 485, TOP_STATIC, 1, 5, 0),
];

/// The background patches of the DLSS control (`nui::BackgroundPatch`), all copies of the page's own art:
/// the anti-aliasing row's frame pieces ([`aa_patches`]) moved to the right column's
/// band, the caption `nvidia dlss` ([`DLSS_CAPTION`]), the `off` label of the decals track and the right end label on
/// the caption's base line, the track line of the "# automatic mip levels" track and one dot per step as on the
/// anti-aliasing row: with `upscaling`, the label `perf` ([`DLSS_PERF`]) and five dots (Off, DLAA, Quality, Balanced,
/// Performance); without, the label `dlaa` ([`DLSS_DLAA`]) and two dots (Off, DLAA) at the track's ends.
pub fn dlss_patches(upscaling: bool) -> Vec<nui::BackgroundPatch> {
    // The frame: the reflections bar's pieces of the anti-aliasing row, moved.
    let mut out = frame_patches(DLSS_SHIFT, DLSS_TOP);
    // The caption and the `perf` label.
    place_glyphs(&mut out, &DLSS_CAPTION, DLSS_CAPTION_X, DLSS_BASE);
    let label: &[Glyph] = if upscaling { &DLSS_PERF } else { &DLSS_DLAA };
    place_glyphs(&mut out, label, DLSS_PERF_X, DLSS_BASE);
    // The `off` label of the decals track, as on the anti-aliasing row.
    out.push(off_label(486, DLSS_BASE));
    // The track line and dots.
    out.extend(track_patches(DLSS_BAR_RECT, dlss_quanta(upscaling)));
    out
}

/// A glyph of a composed caption or label: letter, cut columns, caption top, the columns from the cut's first column
/// to its ink's first column, its ink width and the gap after it ([`glyph`]).
type Glyph = (&'static str, i32, i32, i32, i32, i32, i32);

/// Places the glyphs of `list` from column `x` on, their base line on page row `base`.
fn place_glyphs(out: &mut Vec<nui::BackgroundPatch>, list: &[Glyph], mut x: i32, base: i32) {
    for &(_, x0, x1, top, lead, ink, gap) in list {
        out.push(glyph(x0, x1, top, x - lead, base));
        x += ink + gap;
    }
}

/// Adds the DLSS control to the advanced page's layout: the background patches of
/// [`dlss_patches`] and a stepped bar of [`dlss_quanta`] with its slider, made as the anti-aliasing control's; with
/// `upscaling` (an output of at least 2560 x 1440) five steps, else two. Nothing is added when the layout lacks the
/// elements it is made from or already has it. Returns whether it was added.
pub fn add_dlss_control(layout: &mut nui::Layout, upscaling: bool) -> bool {
    add_row(
        layout,
        (DLSS_BAR, DLSS_SLIDER),
        DLSS_BAR_RECT,
        dlss_quanta(upscaling),
        dlss_patches(upscaling),
    )
}

/// The engine's vsync control on the advanced page (`vsync` rev 1 §2; an engine extension: the original's
/// only switch is the start option `-novsync`): a two-step slider built and drawn as the anti-aliasing row
/// ([`add_anti_alias_control`]): the same framed bar, a caption `vsync` and end labels `off` and `on` composed from
/// glyphs cut from the page's painted captions and labels, a drawn track with a dot at each end and `slider2.tga`
/// ([`vsync_patches`]). Step 0 is off, step 1 on. It shows value 8 of `render/optionFlags` ([`vsync_on`]).
pub const VSYNC_BAR: &str = "opdaVsyncScroll";
pub const VSYNC_SLIDER: &str = "opdaVsyncSlider";
/// The steps 0..1 (off, on) of the slider: its `quanta`.
pub const VSYNC_STEPS: i32 = 1;

/// Whether the row reads on for the `optionFlags` in force: on while value 8 is clear.
pub fn vsync_on(option_flags: u32) -> bool {
    option_flags & crate::render_settings::OPTION_NO_VSYNC == 0
}

/// `optionFlags` with the row's state stored: value 8 cleared for on, set for off, every
/// other bit unchanged.
pub fn with_vsync(option_flags: u32, on: bool) -> u32 {
    if on {
        option_flags & !crate::render_settings::OPTION_NO_VSYNC
    } else {
        option_flags | crate::render_settings::OPTION_NO_VSYNC
    }
}

// Where the control stands (Q1630 (m10-vsync)): the free band of the right column between the page's top border (its
// lowest row 48) and the detail level's arrows (their tips from row 73), rows 49..72: an 18-row bar in it with 3 rows
// above and 3 below (as the anti-aliasing row, Q265), at the columns of the DLSS row (417..597), so that no element of
// the file and neither added row moves.
/// The added bar's frame: x, y, width, height.
pub const VSYNC_FRAME: (i32, i32, i32, i32) = (417, 410, 181, 18);
/// The top row of the added bar on the page.
const VSYNC_TOP: i32 = 52;
/// The page row of the caption's base line: 11 rows under the bar's top, as in every captioned bar of the page.
const VSYNC_BASE: i32 = VSYNC_TOP + 11;
/// The stepped bar (the drawn track's extent), as the DLSS bar's: 69 columns, travel 56, the two steps at its ends,
/// between the `off` label (columns 486..499) and the `on` label (columns 571..584).
pub const VSYNC_BAR_RECT: (i32, i32, i32, i32) = (501, VSYNC_FRAME.1, 69, 17);
/// The caption's first column: the caption (33 columns) centred in columns 419..484, the bar's fill left of `off`.
const VSYNC_CAPTION_X: i32 = 435;
/// The first column of the `on` label.
const VSYNC_ON_X: i32 = 571;
/// The "dynamic lightblobs" caption bar (top row 207).
const TOP_DYNAMIC: i32 = 207;

/// The glyphs of the caption `vsync` ([`Glyph`]): `v` from "vertex", `s` from "static lighting", `yn` cut whole from
/// "dynamic lightblobs" with the art's own spacing (its `y` touches the `d` before it: no outline column on the left),
/// `c` from the same caption.
const VSYNC_CAPTION: [Glyph; 4] = [
    ("v", 435, 441, TOP_VERTEX, 1, 5, 1),
    ("s", 469, 475, TOP_STATIC, 1, 5, 1),
    ("yn", 454, 469, TOP_DYNAMIC, 0, 15, 1),
    ("c", 492, 498, TOP_DYNAMIC, 1, 5, 0),
];

/// The glyphs of the end label `on` (the page's labels have no `n`: cut at caption size as the anti-aliasing row's `x`
/// and the DLSS row's `perf`): `on` cut whole from "reflections".
const VSYNC_ON: [Glyph; 1] = [("on", 144, 159, TOP_REFLECTIONS, 1, 14, 0)];

/// The background patches of the vsync control (`nui::BackgroundPatch`), all copies of the page's own art:
/// the anti-aliasing row's frame pieces moved to the right column's top band, the caption
/// `vsync` ([`VSYNC_CAPTION`]), the `off` label of the decals track and the `on` label ([`VSYNC_ON`]) on the caption's
/// base line, the track line of the "# automatic mip levels" track and a dot at each end.
pub fn vsync_patches() -> Vec<nui::BackgroundPatch> {
    let mut out = frame_patches(DLSS_SHIFT, VSYNC_TOP);
    place_glyphs(&mut out, &VSYNC_CAPTION, VSYNC_CAPTION_X, VSYNC_BASE);
    place_glyphs(&mut out, &VSYNC_ON, VSYNC_ON_X, VSYNC_BASE);
    out.push(off_label(486, VSYNC_BASE));
    out.extend(track_patches(VSYNC_BAR_RECT, VSYNC_STEPS));
    out
}

/// Adds the vsync control to the advanced page's layout: the background patches of
/// [`vsync_patches`] and a two-step bar with its slider, made as the anti-aliasing control's. Nothing is added when the
/// layout lacks the elements it is made from or already has it. Returns whether it was added.
pub fn add_vsync_control(layout: &mut nui::Layout) -> bool {
    add_row(
        layout,
        (VSYNC_BAR, VSYNC_SLIDER),
        VSYNC_BAR_RECT,
        VSYNC_STEPS,
        vsync_patches(),
    )
}

/// The engine's ray-tracing control on the advanced page (`raytracing` rev 1 §4; an engine extension,
/// added only where ray tracing is available): a stepped slider of five steps (Off, Shadows, Lights, High, Ultra;
/// `quanta` 4) built and drawn as the anti-aliasing row ([`add_anti_alias_control`]): the same framed bar, a caption
/// and end labels composed from glyphs cut from the page's painted captions, a drawn track with one dot per step and
/// `slider2.tga` ([`rt_patches`]).
pub const RT_BAR: &str = "opdaRayTraceScroll";
pub const RT_SLIDER: &str = "opdaRayTraceSlider";
/// The steps 0..4 of the slider: its `quanta`.
pub const RT_STEPS: i32 = vtm_formats::config::RAY_TRACING_MAX as i32;

// Where the control stands (Q3310 (m11-rt1), named default): the band of the left column under the "particle LOD"
// row (its bar's lowest row 376) and above the OK and Cancel buttons (their top row 426), at the anti-aliasing row's
// columns (45..225): an 18-row bar on rows 388..405, so that no element of the file and none of the added rows moves.
// The page's art of that band was not seen by this batch (no install on the machine it was written on): the user's
// play test checks that it is free.
/// The added bar's frame: x, y, width, height.
pub const RT_FRAME: (i32, i32, i32, i32) = (45, 74, 181, 18);
/// The top row of the added bar on the page.
const RT_TOP: i32 = 388;
/// The page row of the caption's base line: 11 rows under the bar's top, as in every captioned bar of the page.
const RT_BASE: i32 = RT_TOP + 11;
/// The stepped bar (the drawn track's extent), as the anti-aliasing bar's: 73 columns between the `off` label
/// (columns 121..132) and the `all` label (columns 210..222), travel 60, a step every 15.
pub const RT_BAR_RECT: (i32, i32, i32, i32) = (135, RT_FRAME.1, 73, 17);
/// The caption's first column: the caption (55 columns) in columns 54..108 of the bar's fill left of `off`.
const RT_CAPTION_X: i32 = 54;
/// The first column of the `all` label.
const RT_ALL_X: i32 = 210;

/// The glyphs of the caption `rt lighting` ([`Glyph`]; Q3311 (m11-rt1): the page's painted captions have no lone `y`
/// or `u` whose columns are known, so the spec's `ray tracing` / `ultra` are not composed): `r` from "vertex", `t` the
/// first `t` of "static lighting" (the columns of its crossbar, 487..490), the word gap 5, then `lighting` cut whole
/// from "static lighting" (from its `l`, column 504, to the end of `ing`, column 542) with the art's own spacing.
const RT_CAPTION: [Glyph; 3] = [
    ("r", 450, 454, TOP_VERTEX, 0, 5, 1),
    ("t", 486, 491, TOP_STATIC, 1, 4, 5),
    ("lighting", 503, 543, TOP_STATIC, 1, 39, 0),
];

/// The glyphs of the end label `all` (every effect, the Ultra step): `a` and `l` from "static lighting".
const RT_ALL: [Glyph; 3] = [
    ("a", 479, 485, TOP_STATIC, 1, 5, 1),
    ("l", 503, 506, TOP_STATIC, 1, 2, 1),
    ("l", 503, 506, TOP_STATIC, 1, 2, 0),
];

/// The background patches of the ray-tracing control (`nui::BackgroundPatch`), all copies of the page's own art:
/// the anti-aliasing row's frame pieces moved to the band of [`RT_FRAME`], the
/// caption ([`RT_CAPTION`]), the `off` label of the decals track and the `all` label ([`RT_ALL`]) on the caption's
/// base line, the track line of the "# automatic mip levels" track and five dots.
pub fn rt_patches() -> Vec<nui::BackgroundPatch> {
    let mut out = frame_patches(0, RT_TOP);
    place_glyphs(&mut out, &RT_CAPTION, RT_CAPTION_X, RT_BASE);
    place_glyphs(&mut out, &RT_ALL, RT_ALL_X, RT_BASE);
    out.push(off_label(120, RT_BASE));
    out.extend(track_patches(RT_BAR_RECT, RT_STEPS));
    out
}

/// Adds the ray-tracing control to the advanced page's layout: the background patches
/// of [`rt_patches`] and a five-step bar with its slider, made as the anti-aliasing control's. Nothing is added when
/// the layout lacks the elements it is made from or already has it. Returns whether it was added.
pub fn add_ray_tracing_control(layout: &mut nui::Layout) -> bool {
    add_row(
        layout,
        (RT_BAR, RT_SLIDER),
        RT_BAR_RECT,
        RT_STEPS,
        rt_patches(),
    )
}
