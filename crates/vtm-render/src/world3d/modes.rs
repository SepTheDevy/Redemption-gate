//! Material modes as fixed device state sets.
//!
//! A mode names one set of states. Before a draw the renderer sets every state of the set that differs from the
//! device's current value; a state whose table cell is `unchanged` keeps its value. Stage operations are kept as the
//! Direct3D spelling of the table, which the device layer maps to its own stage configuration.

/// A blend factor of the table (`SRCALPHA/INVSRCALPHA` and so on).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Factor {
    Zero,
    One,
    SrcAlpha,
    InvSrcAlpha,
    SrcColor,
    InvSrcColor,
    DestColor,
}

impl Factor {
    /// The table spelling of the factor.
    pub fn name(self) -> &'static str {
        match self {
            Factor::Zero => "ZERO",
            Factor::One => "ONE",
            Factor::SrcAlpha => "SRCALPHA",
            Factor::InvSrcAlpha => "INVSRCALPHA",
            Factor::SrcColor => "SRCCOLOR",
            Factor::InvSrcColor => "INVSRCCOLOR",
            Factor::DestColor => "DESTCOLOR",
        }
    }
}

/// Colour of the fog in a mode: the scene's fog colour, or black for the additive modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FogColour {
    Scene,
    Black,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZFunc {
    LessEqual,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cull {
    Cw,
    Ccw,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    Wrap,
    Clamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MipFilter {
    Point,
    None,
}

/// One row of the mode table. `None` in an optional field means the table says `unchanged`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub name: &'static str,
    /// `Some((source, destination))` when blending is on.
    pub blend: Option<(Factor, Factor)>,
    pub fog_colour: FogColour,
    /// With an alpha test only pixels above this alpha are drawn.
    pub alpha_test: Option<u32>,
    pub zfunc: Option<ZFunc>,
    pub zwrite: bool,
    pub zbias: u32,
    pub cull: Option<Cull>,
    /// Whether fog applies in this mode.
    pub fog: bool,
    pub stage0: &'static str,
    pub stage1: &'static str,
    pub address0: Option<Address>,
    pub mip0: Option<MipFilter>,
}

use Address::{Clamp, Wrap};
use Cull::{Cw, None as NoCull};
use Factor::*;
use FogColour::{Black, Scene};
use MipFilter::None as NoMip;
use MipFilter::Point;
use ZFunc::{Always, LessEqual};

const TEX_DIFF_MOD: &str = "MODULATE(TEXTURE,DIFFUSE)/SELECTARG1(TEXTURE,DIFFUSE) tci0";
const TEX_DIFF_MOD_MOD: &str = "MODULATE(TEXTURE,DIFFUSE)/MODULATE(TEXTURE,DIFFUSE) tci0";
const SEL1_SEL1: &str = "SELECTARG1(TEXTURE,DIFFUSE)/SELECTARG1(TEXTURE,DIFFUSE) tci0";
const DIS: &str = "DISABLE";
/// The alpha test of the table's cut-out modes.
pub(super) const CUT: u32 = 128;
/// A cut-out model while it fades. The game drew it in `rgba`, which knows no texture alpha, so the branches of a tree
/// came back as panels in the colour behind the cut.
pub const FADING_CUTOUT: &str = "(fading-cutout)";
const LIGHTMAP_T: &str = "MODULATE(TEXTURE,TFACTOR)/SELECTARG1(TEXTURE,DIFFUSE) tci1";

/// The mode table: 44 modes of `mode_states.tsv` and [`FADING_CUTOUT`]. `maskedlightmap` sets no state and has no row.
pub const MODES: &[Mode] = &[
    m(
        "sky",
        None,
        Scene,
        false,
        Some(LessEqual),
        false,
        0,
        Some(Cw),
        false,
        SEL1_SEL1,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "clearbuffer",
        None,
        Scene,
        false,
        None,
        true,
        0,
        None,
        false,
        TEX_DIFF_MOD,
        DIS,
        None,
        Some(Point),
    ),
    m(
        "rgb",
        None,
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(Cw),
        true,
        TEX_DIFF_MOD,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "rgba",
        Some((SrcAlpha, InvSrcAlpha)),
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        true,
        "MODULATE(TEXTURE,DIFFUSE)/SELECTARG2(TEXTURE,DIFFUSE) tci0",
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "rgb_texalpha",
        Some((SrcAlpha, InvSrcAlpha)),
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        true,
        TEX_DIFF_MOD,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "rgba_texalpha",
        Some((SrcAlpha, InvSrcAlpha)),
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        true,
        TEX_DIFF_MOD_MOD,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "rgb_addvert",
        None,
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(Cw),
        true,
        "MODULATECOLOR_ADDALPHA(TEXTURE,DIFFUSE)/SELECTARG2(TEXTURE,DIFFUSE) tci0",
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "fullmodulate",
        Some((DestColor, Zero)),
        Scene,
        false,
        Some(LessEqual),
        false,
        0,
        Some(Cw),
        true,
        SEL1_SEL1,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "fullbright",
        None,
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(Cw),
        true,
        SEL1_SEL1,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "rgb_add",
        Some((One, One)),
        Black,
        false,
        Some(LessEqual),
        true,
        0,
        Some(Cw),
        true,
        "MODULATE(TEXTURE,DIFFUSE)/SELECTARG1(TEXTURE,DIFFUSE) tci0",
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "screenpoly",
        Some((SrcAlpha, InvSrcAlpha)),
        Scene,
        false,
        Some(Always),
        false,
        0,
        Some(NoCull),
        false,
        TEX_DIFF_MOD_MOD,
        DIS,
        Some(Clamp),
        Some(NoMip),
    ),
    m(
        "rgb_decal",
        None,
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(Cw),
        true,
        TEX_DIFF_MOD,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "glow",
        Some((One, One)),
        Black,
        false,
        Some(Always),
        false,
        0,
        Some(Cw),
        true,
        TEX_DIFF_MOD_MOD,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "rgb_masked",
        None,
        Scene,
        true,
        Some(LessEqual),
        true,
        0,
        Some(Cw),
        true,
        TEX_DIFF_MOD,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "maskedwall",
        None,
        Scene,
        true,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        true,
        SEL1_SEL1,
        "MODULATE(TEXTURE,CURRENT)/SELECTARG2(DIFFUSE,CURRENT) tci1",
        Some(Wrap),
        Some(Point),
    ),
    m(
        "addparticle",
        Some((One, One)),
        Black,
        false,
        Some(LessEqual),
        false,
        0,
        Some(NoCull),
        true,
        TEX_DIFF_MOD_MOD,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "subparticle",
        Some((Zero, InvSrcColor)),
        Scene,
        false,
        Some(LessEqual),
        false,
        0,
        Some(NoCull),
        true,
        TEX_DIFF_MOD_MOD,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "blendparticle",
        Some((SrcAlpha, InvSrcAlpha)),
        Scene,
        false,
        Some(LessEqual),
        false,
        0,
        Some(NoCull),
        true,
        TEX_DIFF_MOD_MOD,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "addbeam",
        Some((One, One)),
        Black,
        false,
        Some(LessEqual),
        false,
        0,
        Some(NoCull),
        true,
        "MODULATE(TEXTURE,DIFFUSE)/SELECTARG1(TEXTURE,DIFFUSE) tci0",
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "lightmappedwall",
        None,
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        true,
        "SELECTARG1(TEXTURE,DIFFUSE)/DISABLE tci0",
        "MODULATE(TEXTURE,CURRENT)/SELECTARG1(TEXTURE,DIFFUSE) tci1",
        Some(Wrap),
        Some(Point),
    ),
    m(
        "lightmap",
        None,
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        false,
        LIGHTMAP_T,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "lightmapadd",
        Some((One, One)),
        Black,
        false,
        Some(LessEqual),
        false,
        0,
        Some(Cw),
        false,
        LIGHTMAP_T,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "maskedwallrgb",
        None,
        Scene,
        true,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        true,
        TEX_DIFF_MOD,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "rgb2sided",
        None,
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        true,
        TEX_DIFF_MOD,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "full_texalpha",
        Some((SrcAlpha, InvSrcAlpha)),
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        true,
        SEL1_SEL1,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "full_texalpha_add",
        None,
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        true,
        SEL1_SEL1,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "full_addconstant",
        Some((One, One)),
        Black,
        false,
        Some(LessEqual),
        false,
        0,
        Some(Cw),
        true,
        "SELECTARG2(TEXTURE,TFACTOR)/SELECTARG1(TEXTURE,DIFFUSE) tci0",
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "lightblob",
        Some((One, One)),
        Black,
        false,
        Some(LessEqual),
        false,
        2,
        Some(Cw),
        false,
        TEX_DIFF_MOD,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "shadow",
        Some((Zero, InvSrcColor)),
        Scene,
        false,
        Some(LessEqual),
        false,
        1,
        Some(Cw),
        true,
        TEX_DIFF_MOD,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "zonly",
        Some((Zero, One)),
        Scene,
        false,
        Some(Always),
        true,
        0,
        Some(NoCull),
        false,
        "SELECTARG2(TEXTURE,TFACTOR)/SELECTARG1(TEXTURE,DIFFUSE) tci0",
        DIS,
        None,
        Some(Point),
    ),
    m(
        "alphalightmapped",
        Some((SrcAlpha, InvSrcAlpha)),
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        true,
        SEL1_SEL1,
        "MODULATE(TEXTURE,CURRENT)/MODULATE(DIFFUSE,CURRENT) tci1",
        Some(Wrap),
        Some(Point),
    ),
    m(
        "addlightmapped",
        Some((One, One)),
        Black,
        false,
        Some(LessEqual),
        false,
        0,
        Some(NoCull),
        true,
        SEL1_SEL1,
        "MODULATE(TEXTURE,CURRENT)/SELECTARG2(DIFFUSE,CURRENT) tci1",
        Some(Wrap),
        Some(Point),
    ),
    m(
        "detailmodulate",
        Some((DestColor, SrcColor)),
        Scene,
        false,
        Some(LessEqual),
        false,
        0,
        Some(NoCull),
        true,
        SEL1_SEL1,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "solidglow",
        Some((One, One)),
        Black,
        false,
        Some(LessEqual),
        false,
        0,
        Some(Cw),
        true,
        TFACTOR_MOD_T0,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "outline",
        None,
        Scene,
        false,
        Some(LessEqual),
        false,
        1,
        Some(Cw),
        true,
        "SELECTARG2(TEXTURE,TFACTOR)/SELECTARG1(TEXTURE,DIFFUSE) tci0",
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "saturate_decal",
        Some((DestColor, SrcAlpha)),
        Scene,
        false,
        Some(LessEqual),
        false,
        1,
        Some(Cw),
        true,
        TEX_DIFF_MOD,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "rgb_modplusdest",
        Some((DestColor, One)),
        Scene,
        false,
        Some(LessEqual),
        false,
        0,
        Some(NoCull),
        true,
        TEX_DIFF_MOD,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "full_modplusdest",
        Some((DestColor, One)),
        Scene,
        false,
        Some(LessEqual),
        false,
        0,
        Some(NoCull),
        true,
        SEL1_SEL1,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "lightmap_mod",
        Some((DestColor, Zero)),
        Scene,
        false,
        Some(LessEqual),
        false,
        0,
        Some(Cw),
        false,
        SEL1_SEL1_TCI1,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "full_add",
        Some((SrcAlpha, One)),
        Black,
        false,
        Some(LessEqual),
        false,
        0,
        Some(Cw),
        true,
        "SELECTARG1(TEXTURE,DIFFUSE)/SELECTARG2(TEXTURE,DIFFUSE) tci0",
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "lightvolume",
        Some((SrcAlpha, One)),
        Black,
        false,
        Some(LessEqual),
        false,
        0,
        Some(NoCull),
        false,
        "SELECTARG1(TEXTURE,DIFFUSE)/SELECTARG2(TEXTURE,DIFFUSE) tci0",
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "full_sub",
        Some((Zero, InvSrcColor)),
        Scene,
        false,
        Some(LessEqual),
        false,
        0,
        Some(Cw),
        true,
        SEL1_SEL1,
        DIS,
        Some(Wrap),
        Some(Point),
    ),
    m(
        "(lightmap-only)",
        None,
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        false,
        SEL1_SEL1_TCI1,
        DIS,
        Some(Clamp),
        Some(Point),
    ),
    m(
        "(vertex-colour-only)",
        None,
        Scene,
        false,
        Some(LessEqual),
        true,
        0,
        Some(NoCull),
        false,
        "SELECTARG2(DIFFUSE,DIFFUSE)/SELECTARG1(TEXTURE,DIFFUSE) tci1",
        DIS,
        None,
        None,
    ),
    Mode {
        alpha_test: Some(CUT | crate::device::WHOLE_ALPHA),
        ..m(
            FADING_CUTOUT,
            Some((SrcAlpha, InvSrcAlpha)),
            Scene,
            true,
            Some(LessEqual),
            true,
            0,
            Some(NoCull),
            true,
            TEX_DIFF_MOD_MOD,
            DIS,
            Some(Wrap),
            Some(Point),
        )
    },
];

const TFACTOR_MOD_T0: &str = "MODULATE(TEXTURE,TFACTOR)/SELECTARG1(TEXTURE,DIFFUSE) tci0";
const SEL1_SEL1_TCI1: &str = "SELECTARG1(TEXTURE,DIFFUSE)/SELECTARG1(TEXTURE,DIFFUSE) tci1";

#[allow(clippy::too_many_arguments)]
const fn m(
    name: &'static str,
    blend: Option<(Factor, Factor)>,
    fog_colour: FogColour,
    alpha_test: bool,
    zfunc: Option<ZFunc>,
    zwrite: bool,
    zbias: u32,
    cull: Option<Cull>,
    fog: bool,
    stage0: &'static str,
    stage1: &'static str,
    address0: Option<Address>,
    mip0: Option<MipFilter>,
) -> Mode {
    Mode {
        name,
        blend,
        fog_colour,
        alpha_test: if alpha_test { Some(CUT) } else { None },
        zfunc,
        zwrite,
        zbias,
        cull,
        fog,
        stage0,
        stage1,
        address0,
        mip0,
    }
}

/// The table row of a mode name.
pub fn mode(name: &str) -> Option<&'static Mode> {
    MODES.iter().find(|m| m.name == name)
}

/// The mode of a model's base pass while the model fades.
pub fn fading(base: &str) -> &'static str {
    match mode(base) {
        Some(m) if m.alpha_test.is_some() => FADING_CUTOUT,
        _ => "rgba",
    }
}

/// The device's current values of the mode states. Every field is concrete (the table's `unchanged` cells keep the
/// previous value).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceModes {
    pub current: Option<&'static str>,
    pub blend: Option<(Factor, Factor)>,
    pub fog_colour: FogColour,
    pub alpha_test: Option<u32>,
    pub zfunc: ZFunc,
    pub zwrite: bool,
    pub zbias: u32,
    pub cull: Cull,
    pub fog: bool,
    pub stage0: &'static str,
    pub stage1: &'static str,
    pub address0: Address,
    pub mip0: MipFilter,
}

impl Default for DeviceModes {
    /// The device state before any mode is set: depth test LESSEQUAL, writes on, cull CW, no blend, clamp off.
    fn default() -> Self {
        DeviceModes {
            current: None,
            blend: None,
            fog_colour: Scene,
            alpha_test: None,
            zfunc: LessEqual,
            zwrite: true,
            zbias: 0,
            cull: Cw,
            fog: false,
            stage0: SEL1_SEL1,
            stage1: DIS,
            address0: Wrap,
            mip0: Point,
        }
    }
}

impl DeviceModes {
    /// Sets the states of `mode` that differ from the current values and returns the names of the states that
    /// changed. A mode whose name equals the current mode sets nothing.
    pub fn apply(&mut self, mode: &Mode) -> ChangedStates {
        let mut changed = ChangedStates::default();
        if self.current == Some(mode.name) {
            return changed;
        }
        self.current = Some(mode.name);
        note(&mut self.blend, mode.blend, "blend", &mut changed);
        note(
            &mut self.fog_colour,
            mode.fog_colour,
            "fog_colour",
            &mut changed,
        );
        note(
            &mut self.alpha_test,
            mode.alpha_test,
            "alpha_test",
            &mut changed,
        );
        if let Some(z) = mode.zfunc {
            note(&mut self.zfunc, z, "zfunc", &mut changed);
        }
        note(&mut self.zwrite, mode.zwrite, "zwrite", &mut changed);
        note(&mut self.zbias, mode.zbias, "zbias", &mut changed);
        if let Some(c) = mode.cull {
            note(&mut self.cull, c, "cull", &mut changed);
        }
        note(&mut self.fog, mode.fog, "fog", &mut changed);
        note(&mut self.stage0, mode.stage0, "stage0", &mut changed);
        note(&mut self.stage1, mode.stage1, "stage1", &mut changed);
        if let Some(a) = mode.address0 {
            note(&mut self.address0, a, "address0", &mut changed);
        }
        if let Some(f) = mode.mip0 {
            note(&mut self.mip0, f, "mip0", &mut changed);
        }
        changed
    }
}

/// The names of the states a [`DeviceModes::apply`] changed, in order (a list of its own, no allocation;
/// performance phase 1c). It reads as a slice of the names.
#[derive(Clone, Copy, Debug, Default)]
pub struct ChangedStates {
    names: [&'static str; 13],
    len: usize,
}

impl ChangedStates {
    fn push(&mut self, name: &'static str) {
        self.names[self.len] = name;
        self.len += 1;
    }
}

impl std::ops::Deref for ChangedStates {
    type Target = [&'static str];

    fn deref(&self) -> &[&'static str] {
        &self.names[..self.len]
    }
}

/// Sets `slot` to `value` and records `name` when they differ.
fn note<T: PartialEq + Copy>(
    slot: &mut T,
    value: T,
    name: &'static str,
    changed: &mut ChangedStates,
) {
    if *slot != value {
        *slot = value;
        changed.push(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fading_tree_shows_its_branches_and_not_the_panels_they_are_cut_from() {
        assert_eq!(fading("rgb"), "rgba");
        assert_eq!(fading("rgb_masked"), FADING_CUTOUT);
        let (whole, faded) = (mode("rgb_masked"), mode(FADING_CUTOUT));
        let (whole, faded) = (whole.unwrap(), faded.unwrap());
        assert!(faded.blend.is_some());
        assert_eq!(faded.stage0, TEX_DIFF_MOD_MOD);
        // A tree that is nearly gone is cut where a whole one is, and the change from the whole one sets the test.
        let mut device = DeviceModes::default();
        assert!(device.apply(whole).contains(&"alpha_test"));
        assert_eq!(device.alpha_test, Some(CUT));
        assert!(device.apply(faded).contains(&"alpha_test"));
        assert_eq!(device.alpha_test, Some(CUT | crate::device::WHOLE_ALPHA));
    }
}
