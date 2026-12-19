//! Material scripts `.nam` and material resolution.
//!
//! * [`parse`]: the words of a script's lines examined in order; keywords take their arguments, every other
//!   word is skipped; a word after a `pass` source that is neither `nomip` nor a mode name is skipped (§4.1, the clean
//!   rule for the original's fault). Images are requested through an [`Images`] source with the alpha and no-mip
//!   options of §4.
//! * [`Material`]: the resulting material: validity, base and alternate mode, surface, layers, frames.
//! * [`resolve`]: a material name to a material: script, else texture, else `dflt`.
//! * [`summary`]: the `nam` loaded-data summary.

pub mod summary;

use std::collections::HashMap;

use crate::archive::{Resource, Resources};
use crate::text::{int_word, is_separator, real_at, real_prefix_len, real_word};
use crate::tga::{Header, PixelFormat, TextureMode, TextureOptions, texture_format};
use vtm_platform::fs::GameFs;

/// The 43 mode names, compared without regard to case.
pub const MODE_NAMES: [&str; 43] = [
    "sky",
    "clearbuffer",
    "rgb",
    "rgba",
    "rgb_texalpha",
    "rgba_texalpha",
    "rgb_addvert",
    "fullmodulate",
    "fullbright",
    "rgb_add",
    "screenpoly",
    "rgb_decal",
    "glow",
    "rgb_masked",
    "maskedwall",
    "maskedlightmap",
    "addparticle",
    "subparticle",
    "blendparticle",
    "addbeam",
    "lightmappedwall",
    "lightmap",
    "lightmapadd",
    "maskedwallrgb",
    "rgb2sided",
    "full_texalpha",
    "full_texalpha_add",
    "full_addconstant",
    "lightblob",
    "shadow",
    "zonly",
    "alphalightmapped",
    "addlightmapped",
    "detailmodulate",
    "solidglow",
    "outline",
    "saturate_decal",
    "rgb_modplusdest",
    "full_modplusdest",
    "lightmap_mod",
    "full_add",
    "lightvolume",
    "full_sub",
];

/// The surface words; the default is `stone`.
pub const SURFACES: [&str; 10] = [
    "carpet", "dirt", "metal", "wet", "snow", "stone", "street", "wood", "creaky", "silent",
];

/// The index of the default surface `stone`.
pub const STONE: u8 = 5;

/// Every keyword of §4, in a fixed order (the census lists unused keywords in this order).
pub const KEYWORDS: [&str; 22] = [
    "texture",
    "masked",
    "twosided",
    "fullylit",
    "addblend",
    "subblend",
    "specular",
    "envmap",
    "nofilter",
    "alpha",
    "constalpha",
    "nosmooth",
    "sound",
    "detail",
    "detailscale",
    "numframes",
    "pageflip",
    "flicker",
    "glow",
    "glowramp",
    "slide",
    "pass",
];

/// The flag-only keywords (no arguments).
pub const FLAG_KEYWORDS: [&str; 11] = [
    "masked",
    "twosided",
    "fullylit",
    "addblend",
    "subblend",
    "specular",
    "envmap",
    "nosmooth",
    "nofilter",
    "alpha",
    "constalpha",
];

/// The index of a mode name, compared without regard to case.
pub fn mode_index(word: &[u8]) -> Option<u8> {
    MODE_NAMES
        .iter()
        .position(|m| m.as_bytes().eq_ignore_ascii_case(word))
        .map(|i| i as u8)
}

fn mode(name: &str) -> u8 {
    mode_index(name.as_bytes()).unwrap_or(2)
}

/// Material properties.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Props {
    pub masked: bool,
    pub twosided: bool,
    pub fullylit: bool,
    pub addblend: bool,
    pub subblend: bool,
    pub specular: bool,
    pub envmap: bool,
    pub nosmooth: bool,
    /// Derived from the base image's format (ARGB4444 or ARGB8888).
    pub alpha: bool,
    pub glow: bool,
    pub detail: bool,
    pub slide: bool,
}

/// An image a material uses: the name as written, the format it was built in and its no-mip option.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageRef {
    pub name: Vec<u8>,
    pub format: PixelFormat,
    pub nomip: bool,
}

/// The source of a layer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LayerSource {
    #[default]
    None,
    Image(ImageRef),
    Lightmap,
    LightAdd,
}

/// A layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub source: LayerSource,
    /// Index into [`MODE_NAMES`].
    pub mode: u8,
    /// Texture-coordinate scroll per second (`slide`).
    pub scroll: [f32; 2],
    /// Whether a `slide` line set the scroll.
    pub scroll_set: bool,
}

impl Default for Layer {
    fn default() -> Self {
        Layer {
            source: LayerSource::None,
            mode: mode("rgb"),
            scroll: [0.0; 2],
            scroll_set: false,
        }
    }
}

/// A material.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub props: Props,
    /// Index into [`SURFACES`].
    pub surface: u8,
    /// The base image (layer 0 of a material without effective `pass` lines).
    pub base: Option<ImageRef>,
    /// The frame limit of `numframes` (n mod 256), `None` without `numframes`.
    pub frame_limit: Option<u8>,
    /// The frames of a frame animation, the base image first (empty without `numframes`).
    pub frames: Vec<ImageRef>,
    /// The `pageflip` interval in milliseconds, `None` without `pageflip` (interval 0).
    pub flip_ms: Option<i32>,
    pub flicker: u8,
    pub glow: Option<ImageRef>,
    /// The `glowramp` light style, `None` without `glowramp` (style 0).
    pub glow_style: Option<u8>,
    pub detail: Option<ImageRef>,
    pub detail_scale: f32,
    pub layers: [Layer; 4],
    pub layer_count: usize,
    /// Whether an effective `pass` line made this a multi-layer material.
    pub multi: bool,
}

impl Default for Material {
    /// The defaults of a fresh material.
    fn default() -> Self {
        Material {
            props: Props::default(),
            surface: STONE,
            base: None,
            frame_limit: None,
            frames: Vec::new(),
            flip_ms: None,
            flicker: 0,
            glow: None,
            glow_style: None,
            detail: None,
            detail_scale: 0.0,
            layers: Default::default(),
            layer_count: 1,
            multi: false,
        }
    }
}

impl Material {
    /// A material without an effective `pass` line needs a base image.
    pub fn is_valid(&self) -> bool {
        self.multi || self.base.is_some()
    }

    /// The base mode of a material without effective `pass` lines; `None` for a multi-layer material.
    pub fn base_mode(&self) -> Option<u8> {
        if self.multi {
            return None;
        }
        let p = &self.props;
        Some(mode(if p.addblend {
            "addparticle"
        } else if p.subblend {
            "subparticle"
        } else if p.masked {
            "rgb_masked"
        } else if p.alpha {
            "rgb_texalpha"
        } else if p.fullylit {
            "fullbright"
        } else if p.twosided {
            "rgb2sided"
        } else {
            "rgb"
        }))
    }

    /// The alternate mode: `blendparticle` for the base modes `rgb`, `rgb_texalpha` and `rgb2sided`, else the
    /// base mode.
    pub fn alt_mode(&self) -> Option<u8> {
        self.base_mode().map(|m| {
            if [mode("rgb"), mode("rgb_texalpha"), mode("rgb2sided")].contains(&m) {
                mode("blendparticle")
            } else {
                m
            }
        })
    }

    /// The material of a plain texture: masked for ARGB1555, alpha for ARGB4444 and ARGB8888.
    pub fn of_texture(image: ImageRef) -> Material {
        let mut m = Material::default();
        m.props.masked = image.format == PixelFormat::Argb1555;
        m.props.alpha = image.format.has_alpha_property();
        m.layers[0].source = LayerSource::Image(image.clone());
        m.base = Some(image);
        m
    }
}

/// Where materials get their images: a texture-path request giving the format the image is
/// built in, or `None` when the image does not exist.
pub trait Images {
    fn request(&mut self, name: &[u8], opts: TextureOptions) -> Option<PixelFormat>;
}

/// The result of examining a script.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub material: Material,
    /// The data lines (neither comment nor empty), each as its tokens: the words of the line. (The rest of a
    /// `slide` line is one argument for the material but stays split into words here: the goldens' `lines_sha256`
    /// of the shipped `slide` lines hash its words as separate tokens.)
    pub data_lines: Vec<Vec<Vec<u8>>>,
    /// Occurrences of each keyword (index into [`KEYWORDS`]) examined as a keyword.
    pub keyword_counts: [usize; KEYWORDS.len()],
    /// The file argument of every `texture` and `glow` keyword and the source of every `pass` keyword that took
    /// them, as written, in file order (`$lightmap` and `$lightadd` left out).
    pub textures: Vec<Vec<u8>>,
    /// `pass` keywords.
    pub passes: usize,
    /// The argument of the last `sound` keyword, as written.
    pub sound: Option<Vec<u8>>,
    /// Words after a `pass` source that are neither `nomip` nor a mode name (the original faults on them).
    pub faults: usize,
    /// Words examined in the main loop that are not keywords (skipped).
    pub skipped_words: usize,
    /// Whether the base image's `texture` line had `nomip`.
    pub nomip_texture: bool,
    /// Whether `numframes` and `pageflip` appeared.
    pub numframes_seen: bool,
}

impl Script {
    pub fn keyword_count(&self, kw: &str) -> usize {
        KEYWORDS
            .iter()
            .position(|k| *k == kw)
            .map_or(0, |i| self.keyword_counts[i])
    }
}

/// The byte ranges of the words of a line.
fn word_spans(line: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < line.len() {
        if is_separator(line[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < line.len() && !is_separator(line[i]) {
            i += 1;
        }
        out.push((start, i));
    }
    out
}

/// True for a comment line: first byte `;` or `#`.
pub fn is_comment(line: &[u8]) -> bool {
    matches!(line.first(), Some(b';' | b'#'))
}

/// Parses the rest of a `slide` line, `layer (u,v)` with separators allowed between the parts: the layer and the two
/// speeds when all three numbers convert.
pub fn slide_args(rest: &[u8]) -> Option<(i32, f32, f32)> {
    let mut i = 0;
    let skip = |i: &mut usize| {
        while *i < rest.len() && is_separator(rest[*i]) {
            *i += 1;
        }
    };
    skip(&mut i);
    let digits_from = i + usize::from(matches!(rest.get(i), Some(b'-' | b'+')));
    let n_digits = rest[digits_from.min(rest.len())..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if n_digits == 0 {
        return None;
    }
    let layer = int_word(&rest[i..]);
    i = digits_from + n_digits;
    skip(&mut i);
    if rest.get(i) != Some(&b'(') {
        return None;
    }
    i += 1;
    skip(&mut i);
    let (u, n) = real_at(&rest[i..])?;
    i += n;
    skip(&mut i);
    if rest.get(i) != Some(&b',') {
        return None;
    }
    i += 1;
    skip(&mut i);
    let (v, _) = real_at(&rest[i..])?;
    Some((layer, u, v))
}

fn eq(a: &[u8], b: &str) -> bool {
    a.eq_ignore_ascii_case(b.as_bytes())
}

/// Examines a script's lines and builds its material.
pub fn parse(lines: &[Vec<u8>], images: &mut dyn Images) -> Script {
    let mut s = Script::default();
    let mut masked_seen = false;
    for line in lines {
        if is_comment(line) {
            continue;
        }
        let spans = word_spans(line);
        if spans.is_empty() {
            continue;
        }
        let w: Vec<&[u8]> = spans.iter().map(|&(a, b)| &line[a..b]).collect();
        let tokens: Vec<Vec<u8>> = w.iter().map(|x| x.to_vec()).collect();
        let mut i = 0;
        while i < w.len() {
            let word = w[i];
            i += 1;
            let Some(kw) = KEYWORDS.iter().position(|k| eq(word, k)) else {
                s.skipped_words += 1;
                continue;
            };
            s.keyword_counts[kw] += 1;
            match KEYWORDS[kw] {
                "texture" => {
                    let accepting = s.material.base.is_none()
                        || s.material
                            .frame_limit
                            .is_some_and(|n| s.material.frames.len() < usize::from(n));
                    if !accepting {
                        continue;
                    }
                    let Some(&file) = w.get(i) else { continue };
                    let nomip = w[i + 1..].iter().any(|x| eq(x, "nomip"));
                    i = w.len();
                    s.textures.push(file.to_vec());
                    let opts = TextureOptions {
                        alpha4: !masked_seen,
                        nomip,
                    };
                    let Some(format) = images.request(file, opts) else {
                        continue;
                    };
                    let img = ImageRef {
                        name: file.to_vec(),
                        format,
                        nomip,
                    };
                    if s.material.base.is_none() {
                        if format.has_alpha_property() {
                            s.material.props.alpha = true;
                        }
                        s.nomip_texture = nomip;
                        s.material.layers[0].source = LayerSource::Image(img.clone());
                        if s.material.frame_limit.is_some() {
                            s.material.frames.push(img.clone());
                        }
                        s.material.base = Some(img);
                    } else {
                        s.material.frames.push(img);
                    }
                }
                "masked" => {
                    s.material.props.masked = true;
                    masked_seen = true;
                }
                "twosided" => s.material.props.twosided = true,
                "fullylit" => s.material.props.fullylit = true,
                "addblend" => s.material.props.addblend = true,
                "subblend" => s.material.props.subblend = true,
                "specular" => s.material.props.specular = true,
                "envmap" => s.material.props.envmap = true,
                "nosmooth" => s.material.props.nosmooth = true,
                "nofilter" | "alpha" | "constalpha" => {}
                "sound" => {
                    let Some(&arg) = w.get(i) else { continue };
                    i += 1;
                    s.sound = Some(arg.to_vec());
                    if let Some(k) = SURFACES.iter().position(|x| eq(arg, x)) {
                        s.material.surface = k as u8;
                    }
                }
                "detail" => {
                    let Some(&file) = w.get(i) else { continue };
                    i += 1;
                    let opts = TextureOptions {
                        alpha4: false,
                        nomip: false,
                    };
                    if let Some(format) = images.request(file, opts) {
                        s.material.detail = Some(ImageRef {
                            name: file.to_vec(),
                            format,
                            nomip: false,
                        });
                        s.material.props.detail = true;
                    }
                }
                "detailscale" => {
                    let Some(&arg) = w.get(i) else { continue };
                    i += 1;
                    s.material.detail_scale = if real_prefix_len(arg).is_some() {
                        real_word(arg).clamp(0.1, 20.0)
                    } else {
                        0.1
                    };
                }
                "numframes" => {
                    let Some(&arg) = w.get(i) else { continue };
                    i += 1;
                    s.material.frame_limit = Some(int_word(arg) as u8);
                    s.numframes_seen = true;
                }
                "pageflip" => {
                    let Some(&arg) = w.get(i) else { continue };
                    i += 1;
                    s.material.flip_ms = Some(int_word(arg));
                }
                "flicker" => {
                    let Some(&arg) = w.get(i) else { continue };
                    i += 1;
                    s.material.flicker = int_word(arg) as u8;
                }
                "glow" => {
                    let Some(&file) = w.get(i) else { continue };
                    i += 1;
                    s.textures.push(file.to_vec());
                    let opts = TextureOptions {
                        alpha4: false,
                        nomip: false,
                    };
                    if let Some(format) = images.request(file, opts) {
                        s.material.glow = Some(ImageRef {
                            name: file.to_vec(),
                            format,
                            nomip: false,
                        });
                        s.material.props.glow = true;
                    }
                }
                "glowramp" => {
                    let Some(&arg) = w.get(i) else { continue };
                    i += 1;
                    s.material.glow_style = Some(int_word(arg) as u8);
                }
                "slide" => {
                    if i >= w.len() {
                        continue;
                    }
                    let start = spans[i].0;
                    let end = spans[spans.len() - 1].1;
                    i = w.len();
                    if let Some((layer, u, v)) = slide_args(&line[start..end])
                        && (0..4).contains(&layer)
                    {
                        let l = &mut s.material.layers[layer as usize];
                        l.scroll = [u, v];
                        l.scroll_set = true;
                        s.material.props.slide = true;
                    }
                }
                "pass" => {
                    s.passes += 1;
                    let Some(&layer_word) = w.get(i) else {
                        continue;
                    };
                    i += 1;
                    let layer = usize::from(int_word(layer_word) as u8);
                    if layer >= 4 {
                        continue;
                    }
                    let Some(&source) = w.get(i) else { continue };
                    let rest = &w[i + 1..];
                    i = w.len();
                    let mut nomip = false;
                    let mut mode_name = mode("rgb");
                    for x in rest {
                        if eq(x, "nomip") {
                            nomip = true;
                        } else if let Some(md) = mode_index(x) {
                            mode_name = md;
                        } else {
                            s.faults += 1;
                        }
                    }
                    let src = if eq(source, "$lightmap") {
                        LayerSource::Lightmap
                    } else if eq(source, "$lightadd") {
                        LayerSource::LightAdd
                    } else {
                        s.textures.push(source.to_vec());
                        let opts = TextureOptions {
                            alpha4: false,
                            nomip,
                        };
                        match images.request(source, opts) {
                            Some(format) => LayerSource::Image(ImageRef {
                                name: source.to_vec(),
                                format,
                                nomip,
                            }),
                            None => {
                                if matches!(s.material.layers[layer].source, LayerSource::Image(_))
                                {
                                    s.material.layers[layer].source = LayerSource::None;
                                }
                                continue;
                            }
                        }
                    };
                    s.material.layers[layer].source = src;
                    s.material.layers[layer].mode = mode_name;
                    s.material.layer_count = s.material.layer_count.max(layer + 1);
                    s.material.multi = true;
                }
                _ => {}
            }
        }
        s.data_lines.push(tokens);
    }
    s
}

/// The script name of a material name: its extension replaced by `.nam`, or `.nam` appended.
pub fn script_name(material: &[u8]) -> Vec<u8> {
    crate::archive::ext::replace(material, b"nam")
}

/// Gives the lines of a script by script name when the script exists.
pub type ScriptSource<'a> = dyn FnMut(&[u8]) -> Option<Vec<Vec<u8>>> + 'a;

/// Where a resolved material came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Script,
    Texture,
    /// The `dflt` fallback of step 4 (its own origin inside).
    Default(Box<Origin>),
}

/// A resolved material.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub material: Material,
    pub origin: Origin,
}

/// Resolves a material name: `scripts` gives the lines
/// of a script by script name when it exists.
pub fn resolve(
    name: &[u8],
    scripts: &mut ScriptSource<'_>,
    images: &mut dyn Images,
) -> Option<Resolved> {
    resolve_once(name, scripts, images).or_else(|| {
        resolve_once(b"dflt", scripts, images).map(|r| Resolved {
            material: r.material,
            origin: Origin::Default(Box::new(r.origin)),
        })
    })
}

fn resolve_once(
    name: &[u8],
    scripts: &mut ScriptSource<'_>,
    images: &mut dyn Images,
) -> Option<Resolved> {
    if let Some(lines) = scripts(&script_name(name)) {
        let s = parse(&lines, images);
        return s.material.is_valid().then_some(Resolved {
            material: s.material,
            origin: Origin::Script,
        });
    }
    let opts = TextureOptions {
        alpha4: true,
        nomip: false,
    };
    let format = images.request(name, opts)?;
    Some(Resolved {
        material: Material::of_texture(ImageRef {
            name: name.to_vec(),
            format,
            nomip: false,
        }),
        origin: Origin::Texture,
    })
}

/// Materials cached by requested name, compared without regard to case.
#[derive(Debug, Default)]
pub struct MaterialCache {
    entries: HashMap<Vec<u8>, Option<Resolved>>,
}

impl MaterialCache {
    pub fn get_or_resolve(
        &mut self,
        name: &[u8],
        scripts: &mut ScriptSource<'_>,
        images: &mut dyn Images,
    ) -> Option<&Resolved> {
        let key = name.to_ascii_lowercase();
        if !self.entries.contains_key(&key) {
            let r = resolve(name, scripts, images);
            self.entries.insert(key.clone(), r);
        }
        self.entries.get(&key).and_then(Option::as_ref)
    }
}

/// An [`Images`] source over the resource lookup that reads only image headers: one format per requested name
/// (compared without regard to case), fixed by the first request's options. Every image found is
/// recorded in `found` by its resource locator.
pub struct LookupImages<'a> {
    pub fs: &'a GameFs,
    pub res: &'a Resources,
    pub mode: TextureMode,
    formats: HashMap<Vec<u8>, PixelFormat>,
    pub found: Vec<String>,
}

impl<'a> LookupImages<'a> {
    pub fn new(fs: &'a GameFs, res: &'a Resources, mode: TextureMode) -> Self {
        LookupImages {
            fs,
            res,
            mode,
            formats: HashMap::new(),
            found: Vec::new(),
        }
    }
}

impl Images for LookupImages<'_> {
    fn request(&mut self, name: &[u8], opts: TextureOptions) -> Option<PixelFormat> {
        let key = name.to_ascii_lowercase();
        if let Some(&f) = self.formats.get(&key) {
            return Some(f);
        }
        let mut o = self.res.open_resource(self.fs, &Resource::Texture(name))?;
        let mut head = [0u8; crate::tga::HEADER_LEN];
        if o.stream.read(&mut head, crate::tga::HEADER_LEN, 1) != 1 {
            return None;
        }
        let h = Header::parse(&head)?;
        if let Some(loc) = self.res.locator(&o.found) {
            self.found.push(loc);
        }
        let f = texture_format(&h, opts.alpha4, self.mode);
        self.formats.insert(key, f);
        Some(f)
    }
}
