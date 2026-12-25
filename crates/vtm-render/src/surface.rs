//! What a surface is made of. The scene names the material of every draw, the fast path keeps it for every pixel beside
//! the surface's direction, and the passes after the world read there how the pixel answers light.
//!
//! The table below is the only place with numbers: [`wgsl`] writes the same table for the shaders.

use std::fmt::Write;

/// The kind of material a surface shows. Thirty-two of them, because a pixel has five bits for its kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum SurfaceKind {
    /// Nothing is known, or it is no surface at all (soot, backdrops, spirits).
    #[default]
    Plain,
    /// Hewn or natural stone, dry.
    Stone,
    /// Streets and yards laid with stones.
    Cobble,
    Brick,
    /// Painted or whitewashed walls, murals.
    Plaster,
    Concrete,
    Asphalt,
    /// Polished stone.
    Marble,
    /// Glazed tiles, mosaics, china.
    Tile,
    /// Bare or weathered wood.
    Wood,
    /// Waxed or lacquered wood.
    PolishedWood,
    /// Dull, painted or cast metal.
    Metal,
    /// Bare blades, armour, silver.
    Steel,
    /// Gold, brass and bronze.
    Gold,
    Rust,
    Glass,
    Water,
    Blood,
    Snow,
    Ice,
    /// Mud, sand, dirt.
    Earth,
    /// Grass, leaves, moss, straw.
    Foliage,
    /// Clothes, curtains, banners.
    Cloth,
    Carpet,
    Leather,
    Skin,
    /// Hair, fur and feathers.
    Hair,
    /// Raw flesh, open or grown over walls.
    Flesh,
    Wax,
    Bone,
    /// Books, posters, paintings, cardboard.
    Paper,
    /// Flames, neon and lamps: things that are seen by their own light.
    Glow,
}

/// How a kind of surface answers light. All values run from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceTraits {
    /// 0 is a mirror, 1 is wholly dull (the perceptual roughness; its square is the width of a highlight).
    pub roughness: f32,
    /// The share of the reflection that takes the surface's own colour, as metals do.
    pub metal: f32,
    /// How much water soaks in: a porous surface turns darker when it is wet, a dense one only shinier.
    pub porosity: f32,
    /// The share of light that passes into the surface and leaves it elsewhere (skin, wax, leaves, thin cloth).
    pub translucency: f32,
}

use SurfaceKind::*;

/// The kinds in the order of their numbers: name, roughness, metal, porosity, translucency, and the colour that stands
/// for the kind in the test picture ([`SurfaceView::Kind`]).
const TABLE: [(SurfaceKind, &str, [f32; 4], [u8; 3]); SurfaceKind::COUNT] = [
    (Plain, "plain", [0.80, 0.0, 0.30, 0.0], [96, 96, 96]),
    (Stone, "stone", [0.75, 0.0, 0.45, 0.0], [150, 150, 160]),
    (Cobble, "cobble", [0.65, 0.0, 0.40, 0.0], [92, 104, 138]),
    (Brick, "brick", [0.85, 0.0, 0.75, 0.0], [178, 74, 52]),
    (Plaster, "plaster", [0.90, 0.0, 0.70, 0.0], [226, 206, 168]),
    (
        Concrete,
        "concrete",
        [0.85, 0.0, 0.60, 0.0],
        [120, 132, 120],
    ),
    (Asphalt, "asphalt", [0.90, 0.0, 0.55, 0.0], [52, 52, 64]),
    (Marble, "marble", [0.22, 0.0, 0.05, 0.10], [236, 232, 250]),
    (Tile, "tile", [0.25, 0.0, 0.05, 0.0], [92, 200, 196]),
    (Wood, "wood", [0.75, 0.0, 0.55, 0.0], [136, 88, 40]),
    (
        PolishedWood,
        "polished wood",
        [0.32, 0.0, 0.10, 0.0],
        [206, 122, 30],
    ),
    (Metal, "metal", [0.50, 0.85, 0.0, 0.0], [60, 110, 176]),
    (Steel, "steel", [0.30, 1.0, 0.0, 0.0], [130, 190, 255]),
    (Gold, "gold", [0.28, 1.0, 0.0, 0.0], [255, 204, 0]),
    (Rust, "rust", [0.85, 0.35, 0.30, 0.0], [160, 62, 0]),
    (Glass, "glass", [0.08, 0.0, 0.0, 0.60], [0, 236, 255]),
    (Water, "water", [0.04, 0.0, 0.0, 0.50], [0, 64, 255]),
    (Blood, "blood", [0.12, 0.0, 0.0, 0.15], [150, 0, 24]),
    (Snow, "snow", [0.80, 0.0, 0.60, 0.55], [255, 255, 255]),
    (Ice, "ice", [0.18, 0.0, 0.0, 0.40], [180, 236, 255]),
    (Earth, "earth", [0.95, 0.0, 0.90, 0.0], [92, 66, 20]),
    (Foliage, "foliage", [0.70, 0.0, 0.30, 0.45], [58, 170, 46]),
    (Cloth, "cloth", [0.92, 0.0, 0.85, 0.20], [150, 72, 186]),
    (Carpet, "carpet", [0.97, 0.0, 0.95, 0.0], [196, 30, 110]),
    (Leather, "leather", [0.50, 0.0, 0.20, 0.0], [94, 44, 60]),
    (Skin, "skin", [0.48, 0.0, 0.05, 0.55], [255, 176, 140]),
    (Hair, "hair", [0.45, 0.0, 0.40, 0.25], [92, 60, 130]),
    (Flesh, "flesh", [0.28, 0.0, 0.0, 0.65], [255, 70, 90]),
    (Wax, "wax", [0.38, 0.0, 0.0, 0.80], [255, 240, 170]),
    (Bone, "bone", [0.55, 0.0, 0.30, 0.25], [214, 214, 120]),
    (Paper, "paper", [0.90, 0.0, 0.90, 0.35], [170, 200, 90]),
    (Glow, "glow", [0.60, 0.0, 0.0, 0.0], [255, 120, 0]),
];

impl SurfaceKind {
    /// The number of kinds.
    pub const COUNT: usize = 32;

    /// All kinds in the order of their numbers.
    pub fn all() -> impl Iterator<Item = SurfaceKind> {
        TABLE.iter().map(|row| row.0)
    }

    pub fn name(self) -> &'static str {
        TABLE[self as usize].1
    }

    pub fn traits(self) -> SurfaceTraits {
        let [roughness, metal, porosity, translucency] = TABLE[self as usize].2;
        SurfaceTraits {
            roughness,
            metal,
            porosity,
            translucency,
        }
    }

    /// The colour that stands for the kind in the test picture.
    pub fn colour(self) -> [u8; 3] {
        TABLE[self as usize].3
    }
}

/// What the geometry buffer keeps of a surface beside its direction: the kind, and whether it is seen by light of its
/// own (a glow picture, neon, a flame) and so stays bright in the dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Surface {
    pub kind: SurfaceKind,
    pub glows: bool,
    /// Part of a person or a beast, not of a thing that stands around: figures get a thin edge of light.
    pub figure: bool,
}

/// The bit of [`Surface::code`] above the kind's five.
const GLOWS: u8 = 32;
/// The bit of [`Surface::covering_code`] above that one.
const COVERS: u8 = 64;
/// The highest bit of [`Surface::code`].
const FIGURE: u8 = 128;

impl Surface {
    pub const fn new(kind: SurfaceKind) -> Surface {
        Surface {
            kind,
            glows: false,
            figure: false,
        }
    }

    /// The byte a pixel stores: the kind in the low five bits, then the glow bit. The highest bit marks a figure.
    pub const fn code(self) -> u8 {
        let glow = if self.glows { GLOWS } else { 0 };
        let figure = if self.figure { FIGURE } else { 0 };
        self.kind as u8 | glow | figure
    }

    /// The byte of a surface that is blended over what lies behind it, as glass and water are, or that ray tracing does
    /// not light: the normal, the colour and the linear depth of the pixel are still those of the surface behind.
    pub const fn covering_code(self) -> u8 {
        self.code() | COVERS
    }

    pub fn from_code(code: u8) -> Surface {
        Surface {
            kind: TABLE[usize::from(code) % SurfaceKind::COUNT].0,
            glows: code & GLOWS != 0,
            figure: code & FIGURE != 0,
        }
    }
}

/// Test pictures of the geometry buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceView {
    /// The kinds in the colours of [`SurfaceKind::colour`]. What glows has white stripes, and what covers another
    /// surface ([`Surface::covering_code`]) has black ones.
    Kind,
    /// The directions of the surfaces: X, Y, Z of the world as red, green and blue around middle grey.
    Normal,
}

impl SurfaceView {
    pub const ALL: [SurfaceView; 2] = [SurfaceView::Kind, SurfaceView::Normal];

    pub fn name(self) -> &'static str {
        match self {
            SurfaceView::Kind => "kind",
            SurfaceView::Normal => "normal",
        }
    }

    pub fn from_name(name: &str) -> Option<SurfaceView> {
        SurfaceView::ALL.into_iter().find(|v| v.name() == name)
    }
}

/// The kinds for shaders: a constant `SURFACE_…` for each number, and functions that read a pixel of the geometry
/// buffer. `stored` is the alpha channel of its colour texture.
///
/// * `surface_kind(stored) -> u32`: one of the constants.
/// * `surface_glows(stored) -> bool`.
/// * `surface_covers(stored) -> bool`: the rest of the pixel belongs to what lies behind ([`Surface::covering_code`]).
///   The direction of glass, paint and people who fade has to come from the depth buffer. Water with a bed and most
///   light signs leave no depth of their own there either.
/// * `surface_traits(kind) -> vec4<f32>`: roughness, metal, porosity, translucency.
pub fn wgsl() -> String {
    let mut out = String::new();
    for (kind, name, ..) in TABLE {
        let constant = name.to_uppercase().replace(' ', "_");
        let _ = writeln!(out, "const SURFACE_{constant}: u32 = {}u;", kind as u8);
    }
    let rows: Vec<String> = TABLE
        .iter()
        .map(|(_, _, [a, b, c, d], _)| format!("vec4<f32>({a:?}, {b:?}, {c:?}, {d:?})"))
        .collect();
    let count = SurfaceKind::COUNT;
    let _ = write!(
        out,
        "const SURFACE_TRAITS = array<vec4<f32>, {count}>({});
fn surface_kind(stored: f32) -> u32 {{
    return u32(round(stored * 255.0)) & {}u;
}}
fn surface_glows(stored: f32) -> bool {{
    return (u32(round(stored * 255.0)) & {GLOWS}u) != 0u;
}}
fn surface_covers(stored: f32) -> bool {{
    return (u32(round(stored * 255.0)) & {COVERS}u) != 0u;
}}
fn surface_figure(stored: f32) -> bool {{
    return (u32(round(stored * 255.0)) & {FIGURE}u) != 0u;
}}
fn surface_traits(kind: u32) -> vec4<f32> {{
    var table = SURFACE_TRAITS;
    return table[kind & {}u];
}}
",
        rows.join(", "),
        count - 1,
        count - 1,
    );
    out
}

/// The colours of the test picture for its shader: `surface_colour(kind) -> vec3<f32>`.
pub(crate) fn wgsl_colours() -> String {
    let rows: Vec<String> = TABLE
        .iter()
        .map(|(.., rgb)| {
            let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0);
            format!("vec3<f32>({r:?}, {g:?}, {b:?})")
        })
        .collect();
    let count = SurfaceKind::COUNT;
    format!(
        "const SURFACE_COLOURS = array<vec3<f32>, {count}>({});
fn surface_colour(kind: u32) -> vec3<f32> {{
    var table = SURFACE_COLOURS;
    return table[kind & {}u];
}}
",
        rows.join(", "),
        count - 1,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use wgpu::naga;

    #[test]
    fn table_follows_the_numbers() {
        for (n, (kind, ..)) in TABLE.iter().enumerate() {
            assert_eq!(*kind as usize, n);
        }
        let names: HashSet<_> = SurfaceKind::all().map(SurfaceKind::name).collect();
        let colours: HashSet<_> = SurfaceKind::all().map(SurfaceKind::colour).collect();
        assert_eq!(names.len(), SurfaceKind::COUNT);
        assert_eq!(colours.len(), SurfaceKind::COUNT);
        for kind in SurfaceKind::all() {
            let t = kind.traits();
            for v in [t.roughness, t.metal, t.porosity, t.translucency] {
                assert!((0.0..=1.0).contains(&v), "{kind:?} {t:?}");
            }
            assert!(t.roughness > 0.0, "{kind:?}");
        }
    }

    #[test]
    fn a_pixel_keeps_the_surface() {
        for kind in SurfaceKind::all() {
            for (glows, figure) in [(false, false), (true, false), (false, true), (true, true)] {
                let surface = Surface {
                    kind,
                    glows,
                    figure,
                };
                assert_eq!(surface.covering_code(), surface.code() + COVERS);
                for code in [surface.code(), surface.covering_code()] {
                    assert_eq!(code >= 128, figure);
                    assert_eq!(Surface::from_code(code), surface);
                    // What the shader writes into a texture of eight bits and reads back.
                    let stored = (f32::from(code) / 255.0 * 255.0).round() as u8;
                    let read = (f32::from(stored) / 255.0 * 255.0).round() as u8;
                    assert_eq!(read, code);
                }
            }
        }
        assert_eq!(Surface::default().code(), 0);
    }

    #[test]
    fn views_have_names() {
        for view in SurfaceView::ALL {
            assert_eq!(SurfaceView::from_name(view.name()), Some(view));
        }
        assert_eq!(SurfaceView::from_name("colour"), None);
    }

    #[test]
    fn shader_table_is_the_same() {
        let source = format!(
            "{}{}
@fragment
fn check(@location(0) stored: f32) -> @location(0) vec4<f32> {{
    let kind = surface_kind(stored);
    let shine = select(1.0, 2.0, surface_glows(stored) || kind == SURFACE_POLISHED_WOOD)
        * select(1.0, 0.5, surface_covers(stored));
    return surface_traits(kind) + vec4<f32>(surface_colour(kind) * shine, 0.0);
}}",
            wgsl(),
            wgsl_colours()
        );
        let module = naga::front::wgsl::parse_str(&source).expect("the table is valid WGSL");
        naga::valid::Validator::new(Default::default(), Default::default())
            .validate(&module)
            .expect("the functions are valid");
        // Every number of the table arrives with its value.
        for (kind, name, traits, _) in TABLE {
            let constant = name.to_uppercase().replace(' ', "_");
            assert!(source.contains(&format!("SURFACE_{constant}: u32 = {}u;", kind as u8)));
            let [a, b, c, d] = traits;
            assert!(source.contains(&format!("vec4<f32>({a:?}, {b:?}, {c:?}, {d:?})")));
        }
    }
}
