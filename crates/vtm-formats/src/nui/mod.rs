//! UI layout files `.nui`.
//!
//! [`parse`] turns the delivered lines of a layout (the read view of `archive lookup` §7, at most
//! [`LINE_BYTES`] bytes per read) into a [`Layout`]: layout attributes, quads and joined elements,
//! with the failing-token rules of §2.1 and §6.3. Texture, bitmap and font references are resolved through a
//! [`Resolver`]; [`LookupResolver`] resolves them against the install with the request rules of `tga use` §3.1,
//! §3.3 and `nfd` §1. [`summary`] is the `nui` loaded-data summary.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;
use vtm_platform::fs::GameFs;
use vtm_platform::fs::roots::AssetKind;

use crate::archive::ext::{append, cut, strip};
use crate::archive::{Request, ResStream, Resource, Resources};
use crate::summary::{Summary, keyword_table, name as fold};
use crate::text::read_lines_max;
use crate::{nfd, tga};

/// One line read delivers at most this many bytes.
pub const LINE_BYTES: usize = 510;
/// Stored names keep their first 31 bytes.
pub const NAME_MAX: usize = 31;
/// The font of a text box without `font`.
pub const DEFAULT_FONT: &[u8] = b"defaultFont";
/// The panes that have an alternate-art ("MD") variant.
pub const MD_PANES: [&str; 8] = [
    "statusBarSP",
    "statusBarADV",
    "questPane",
    "inventoryPane",
    "characterPane",
    "buySellPane",
    "disciplinePane",
    "vaultPane",
];

/// Whether a layout file name (`ui/<name>.nui`, any case) is one of the [`MD_PANES`].
pub fn has_md_variant(file: &str) -> bool {
    let stem = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let stem = stem.rsplit_once('.').map_or(stem, |(s, _)| s);
    MD_PANES.iter().any(|p| p.eq_ignore_ascii_case(stem))
}

/// Which art a layout is loaded with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Normal,
    /// Alternate art: every quad token beginning with `mat` gets `md` (§5; the soak slices' art is separate, §6.2 rev 3,
    /// [`parse_with_slices`]).
    Md,
}

/// Resolves the references of a layout. Each method gets the request name as the layout forms it and
/// says whether the resource loads.
pub trait Resolver {
    /// A quad texture on the texture path, e.g. `mainmenu01.tga`.
    fn texture(&mut self, name: &[u8]) -> bool;
    /// A widget bitmap on the UI image path, e.g. `mmsingleplayer.tga`.
    fn bitmap(&mut self, name: &[u8]) -> bool;
    /// A font, e.g. `defaultfont10.nfd`.
    fn font(&mut self, name: &[u8]) -> bool;
}

/// A resolver that accepts everything (for tests and tools that only need the grammar).
pub struct AcceptAll;

impl Resolver for AcceptAll {
    fn texture(&mut self, _: &[u8]) -> bool {
        true
    }
    fn bitmap(&mut self, _: &[u8]) -> bool {
        true
    }
    fn font(&mut self, _: &[u8]) -> bool {
        true
    }
}

/// The texture request of a quad `mat` value: first 31 bytes, `.tga` appended when it has no extension.
pub fn texture_request(value: &[u8]) -> Vec<u8> {
    append(cut(value, NAME_MAX), b"tga")
}

/// The image request of a bitmap value: `.tga` appended when it has no extension.
pub fn bitmap_request(value: &[u8]) -> Vec<u8> {
    append(value, b"tga")
}

/// The font request of a `font` value: first 31 bytes, extension removed, `.nfd` appended.
pub fn font_request(value: &[u8]) -> Vec<u8> {
    append(&strip(cut(value, NAME_MAX)), b"nfd")
}

/// Element types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ElementKind {
    Static,
    Button,
    TextBox,
    CheckBox,
    Icon,
    IconGrid,
    ProgressBar,
    Edit,
    ScrollBar,
    ScrollSlider,
    TextListBox,
    ImageArray,
    DisciplineSlot,
    WearGrid,
    SoakSlice,
}

impl ElementKind {
    /// The type of a (lower-cased) type token.
    pub fn of(token: &[u8]) -> Option<ElementKind> {
        use ElementKind::*;
        Some(match token {
            b"static" => Static,
            b"button" => Button,
            b"textbox" => TextBox,
            b"checkbox" => CheckBox,
            b"icon" => Icon,
            b"icongrid" => IconGrid,
            b"progressbar" => ProgressBar,
            b"edit" => Edit,
            b"scrollbar" => ScrollBar,
            b"scrollslider" => ScrollSlider,
            b"textlistbox" => TextListBox,
            b"imagearray" => ImageArray,
            b"disciplineslot" => DisciplineSlot,
            b"weargrid" => WearGrid,
            b"soakslice" => SoakSlice,
            _ => return None,
        })
    }

    /// The type token.
    pub fn token(self) -> &'static str {
        use ElementKind::*;
        match self {
            Static => "static",
            Button => "button",
            TextBox => "textbox",
            CheckBox => "checkbox",
            Icon => "icon",
            IconGrid => "icongrid",
            ProgressBar => "progressbar",
            Edit => "edit",
            ScrollBar => "scrollbar",
            ScrollSlider => "scrollslider",
            TextListBox => "textlistbox",
            ImageArray => "imagearray",
            DisciplineSlot => "disciplineslot",
            WearGrid => "weargrid",
            SoakSlice => "soakslice",
        }
    }

    /// Text-box attributes and the default font (`textbox`, `textlistbox`, `edit`).
    pub fn is_text_box(self) -> bool {
        matches!(
            self,
            ElementKind::TextBox | ElementKind::TextListBox | ElementKind::Edit
        )
    }
}

/// One background quad.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quad {
    /// The texture request (`texture_request` of the `mat` value, MD rule applied).
    pub texture: Vec<u8>,
    pub pos: (i32, i32),
    pub size: (i32, i32),
}

/// A piece of a layout's own background art that the engine copies to another place of that background (engine
/// additions only, such as the frame, caption and track of the anti-aliasing control, `anti alias` §2; a parse
/// makes none). Rectangles are layout-local, origin bottom left, y up. The source is read from the background as the
/// quads build it, before any patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackgroundPatch {
    /// Source rectangle: x, y, width, height.
    pub src: (i32, i32, i32, i32),
    /// Where the source's lower-left corner goes.
    pub dst: (i32, i32),
    /// `None`: every pixel of the source is copied. `Some(outline)`: only a glyph's pixels are copied (a letter cut
    /// from a caption painted into the art): its ink, a pixel whose 8-bit red is at least 0x30 and at least 0x1C above
    /// its blue (the art's gold, not its brown, black or dark fill), and its outline, a pixel next to ink (of the 8
    /// around it inside the source) whose 8-bit channels are all at most `outline`.
    pub key: Option<u8>,
}

/// One attribute key of an element as it appeared on its line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyUse {
    pub key: Vec<u8>,
    /// An unknown key of an `edit` element, accepted and ignored.
    pub ignored: bool,
}

/// A joined element. Image fields hold the request names (`.tga` appended); colours keep their low 8 bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub kind: ElementKind,
    /// The element name (lower-cased, first 31 bytes).
    pub name: Vec<u8>,
    pub pos: (i32, i32),
    pub size: (i32, i32),
    /// `color` as (n1, n2, n3, n4) in file order: n1 is the **alpha**; the 16-bit fill word
    /// has the alpha bit = bit 7 of n1 and red, green, blue = the top 5 bits of n2, n3, n4 (`2d` §6 item 5;
    /// shipped `255,0,0,0` = opaque black).
    pub color: [u8; 4],
    pub bitmap: Option<Vec<u8>>,
    pub restore: Option<Vec<u8>>,
    pub hide: Option<Vec<u8>>,
    pub flash: Option<Vec<u8>>,
    /// The accepted `parent`: the name of an earlier element.
    pub parent: Option<Vec<u8>>,
    /// OR of the `flags` values.
    pub flags: u32,
    /// Whether any `flags` token was given.
    pub flags_given: bool,
    /// The `hintstring` key (looked up in the string tables by the UI).
    pub hint: Option<Vec<u8>>,
    /// The `key` value; non-zero joins the focus chain.
    pub key: i32,
    pub rollover: Option<Vec<u8>>,
    pub depressed: Option<Vec<u8>>,
    pub greyed: Option<Vec<u8>>,
    pub button_value: i32,
    pub checked_bitmap: Option<Vec<u8>>,
    pub radio_group: i32,
    /// The font request of a text box (`defaultfont.nfd` when not given), `None` for other types.
    pub font: Option<Vec<u8>>,
    pub item_spacing: i32,
    pub max_items: i32,
    pub textbox_flags: u32,
    /// `tbtextcolor` as (n1, n2, n3) in file order: the box's default text colour is
    /// (red, green, blue) = (n3, n2, n1), the first and third numbers exchanged.
    pub text_color: [u8; 3],
    pub vscrollbar: Option<Vec<u8>>,
    pub hscrollbar: Option<Vec<u8>>,
    /// `tlbselcolor` / `tlbcurcolor`: the numbers in file order (named r, g, b by `nui` §6.2); their channel order
    /// for drawing is not established (no golden draws them, `nui` §12).
    pub sel_color: [u8; 3],
    pub cur_color: [u8; 3],
    pub vertical: bool,
    /// The slider element of a scroll bar (it becomes the scroll bar's child).
    pub slider: Option<Vec<u8>>,
    pub quanta: i32,
    pub fill_bitmap: Option<Vec<u8>>,
    pub grid_size: (i32, i32),
    pub grid_id: i32,
    /// `image0` .. `image9`.
    pub images: [Option<Vec<u8>>; 10],
    /// The seven slice bitmaps of a `soakslice` (requests; `p<k>` or `p<k>md` by the slice art, §6.2 rev 3).
    pub slices: Vec<Vec<u8>>,
    /// The attribute keys in token order.
    pub keys: Vec<KeyUse>,
}

impl Element {
    pub fn new(kind: ElementKind) -> Element {
        Element {
            kind,
            name: Vec::new(),
            pos: (0, 0),
            size: (0, 0),
            color: [0; 4],
            bitmap: None,
            restore: None,
            hide: None,
            flash: None,
            parent: None,
            flags: 0,
            flags_given: false,
            hint: None,
            key: 0,
            rollover: None,
            depressed: None,
            greyed: None,
            button_value: 0,
            checked_bitmap: None,
            radio_group: 0,
            font: None,
            item_spacing: 0,
            max_items: 0,
            textbox_flags: 0,
            text_color: [0; 3],
            vscrollbar: None,
            hscrollbar: None,
            sel_color: [0; 3],
            cur_color: [0; 3],
            vertical: false,
            slider: None,
            quanta: 0,
            fill_bitmap: None,
            grid_size: (0, 0),
            grid_id: 0,
            images: Default::default(),
            slices: Vec::new(),
            keys: Vec::new(),
        }
    }

    /// Whether a text box got the empty image of its size (no `bitmap`, §6.3).
    pub fn has_empty_image(&self) -> bool {
        self.kind.is_text_box() && self.bitmap.is_none()
    }
}

/// A line or element the layout does not take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// A quad dropped: its line index and why.
    QuadDropped { line: usize, why: String },
    /// An element line ignored or dropped (unknown type, failing token, empty or repeated name).
    ElementDropped { line: usize, why: String },
    /// A slice bitmap that does not load (fatal by §6.2).
    SliceMissing { line: usize, name: Vec<u8> },
    /// The default font of a text box does not load.
    DefaultFontMissing { line: usize },
}

/// A parsed layout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// The layout name (first 31 bytes; empty when not given).
    pub name: Vec<u8>,
    pub pos: (i32, i32),
    pub dialog: bool,
    pub ontop: bool,
    /// The `visgroup` value when given (default 0).
    pub visgroup: Option<i32>,
    pub music: Option<Vec<u8>>,
    /// Kept quads in file order (they are drawn in reverse order, §5).
    pub quads: Vec<Quad>,
    /// Joined elements in file order.
    pub elements: Vec<Element>,
    pub stats: Stats,
    pub problems: Vec<Problem>,
    /// The tokens of every data line, lower-cased.
    pub data_lines: Vec<Vec<Vec<u8>>>,
    /// Elements the engine added after the file's own (they are the last ones of `elements`; none from a parse).
    pub engine_elements: usize,
    /// Background patches the engine added (none from a parse), applied in order over the built background.
    pub engine_patches: Vec<BackgroundPatch>,
}

/// Line counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub lines: usize,
    pub comment_lines: usize,
    pub blank_lines: usize,
    pub quad_lines: usize,
    pub element_lines: usize,
    /// Tokens after the first on layout lines (ignored, §4).
    pub ignored_layout_tokens: usize,
    pub max_key_len: usize,
    pub max_value_len: usize,
}

impl Layout {
    /// A joined element by name.
    pub fn element(&self, name: &[u8]) -> Option<&Element> {
        self.elements.iter().find(|e| e.name == name)
    }

    /// The type tokens of the element lines (dropped lines included), sorted, with counts.
    pub fn element_type_counts(&self) -> BTreeMap<String, usize> {
        let mut m = BTreeMap::new();
        for t in &self.data_lines {
            if t.first().map(Vec::as_slice) == Some(b"element")
                && let Some(ty) = t.get(1)
            {
                *m.entry(fold(ty)).or_default() += 1;
            }
        }
        m
    }
}

fn is_sep(b: u8) -> bool {
    matches!(b, b' ' | b'\r' | b'\t' | b'\n')
}

/// The tokens of a line after lower-casing.
pub fn tokens(line: &[u8]) -> Vec<Vec<u8>> {
    line.to_ascii_lowercase()
        .split(|&b| is_sep(b))
        .filter(|t| !t.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}

/// Splits an attribute token at its first `=`: the key, and the value up to the next `=`; `None` for a token
/// of bad form (no `=`, empty key or empty value).
pub fn attribute(token: &[u8]) -> Option<(&[u8], &[u8])> {
    let eq = token.iter().position(|&b| b == b'=')?;
    let key = &token[..eq];
    let rest = &token[eq + 1..];
    let value = &rest[..rest.iter().position(|&b| b == b'=').unwrap_or(rest.len())];
    (!key.is_empty() && !value.is_empty()).then_some((key, value))
}

fn is_c_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// An *int*: optional white space, optional sign, decimal digits; the value and the bytes consumed.
pub fn int_prefix(s: &[u8]) -> Option<(i32, usize)> {
    let mut i = s.iter().take_while(|&&b| is_c_space(b)).count();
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
    let n = s[i..].iter().take_while(|b| b.is_ascii_digit()).count();
    if n == 0 {
        return None;
    }
    let mut v: i32 = 0;
    for &d in &s[i..i + n] {
        v = v.wrapping_mul(10).wrapping_add(i32::from(d - b'0'));
    }
    Some((if neg { v.wrapping_neg() } else { v }, i + n))
}

/// An *int*; text after the number is ignored.
pub fn int(s: &[u8]) -> Option<i32> {
    int_prefix(s).map(|(v, _)| v)
}

/// An *int-any*: like *int*, with `0x` hexadecimal and leading-`0` octal.
pub fn int_any(s: &[u8]) -> Option<i32> {
    let mut i = s.iter().take_while(|&&b| is_c_space(b)).count();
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
    let rest = &s[i..];
    let (radix, digits): (u32, &[u8]) = if rest.len() > 2
        && rest[0] == b'0'
        && matches!(rest[1], b'x' | b'X')
        && rest[2].is_ascii_hexdigit()
    {
        (16, &rest[2..])
    } else if rest.first() == Some(&b'0') {
        (8, rest)
    } else {
        (10, rest)
    };
    let n = digits
        .iter()
        .take_while(|&&b| char::from(b).is_digit(radix))
        .count();
    if n == 0 {
        return None;
    }
    let mut v: u32 = 0;
    for &d in &digits[..n] {
        v = v
            .wrapping_mul(radix)
            .wrapping_add(char::from(d).to_digit(radix).unwrap_or(0));
    }
    let v = v as i32;
    Some(if neg { v.wrapping_neg() } else { v })
}

/// `n` *int* values separated by `,` (*pair*, *triple*, *quad4*); text after the last number is ignored.
pub fn ints<const N: usize>(s: &[u8]) -> Option<[i32; N]> {
    let mut out = [0; N];
    let mut p = 0;
    for (k, slot) in out.iter_mut().enumerate() {
        if k > 0 {
            if s.get(p) != Some(&b',') {
                return None;
            }
            p += 1;
        }
        let (v, n) = int_prefix(&s[p..])?;
        *slot = v;
        p += n;
    }
    Some(out)
}

fn pair(s: &[u8]) -> Option<(i32, i32)> {
    ints::<2>(s).map(|[a, b]| (a, b))
}

fn colour3(s: &[u8]) -> Option<[u8; 3]> {
    ints::<3>(s).map(|v| v.map(|c| c as u8))
}

fn colour4(s: &[u8]) -> Option<[u8; 4]> {
    ints::<4>(s).map(|v| v.map(|c| c as u8))
}

fn keep(name: &[u8]) -> Vec<u8> {
    cut(name, NAME_MAX).to_vec()
}

/// The keys an element type defines.
fn defines(kind: ElementKind, key: &[u8]) -> bool {
    use ElementKind::*;
    const BASE: [&[u8]; 12] = [
        b"name",
        b"pos",
        b"size",
        b"color",
        b"bitmap",
        b"restore",
        b"hide",
        b"flash",
        b"parent",
        b"flags",
        b"hintstring",
        b"key",
    ];
    const TEXT: [&[u8]; 7] = [
        b"font",
        b"itemspacing",
        b"maxitems",
        b"textboxflags",
        b"tbtextcolor",
        b"vscrollbar",
        b"hscrollbar",
    ];
    if BASE.contains(&key) {
        return true;
    }
    let image_n = key.len() == 6 && key.starts_with(b"image") && key[5].is_ascii_digit();
    match kind {
        Button => matches!(key, b"rollover" | b"depressed" | b"greyed" | b"buttonvalue"),
        CheckBox => matches!(key, b"checkedbitmap" | b"radiogroup"),
        TextBox | Edit => TEXT.contains(&key),
        TextListBox => TEXT.contains(&key) || matches!(key, b"tlbselcolor" | b"tlbcurcolor"),
        ScrollBar => matches!(key, b"vertical" | b"slider" | b"quanta"),
        ProgressBar => key == b"fillbitmap",
        IconGrid | WearGrid => matches!(key, b"gridsize" | b"gridid"),
        ImageArray => image_n,
        SoakSlice => key == b"sliceprefix",
        Static | Icon | ScrollSlider | DisciplineSlot => false,
    }
}

/// The MD rule of §5 on a quad token: extension removed, `md` appended.
fn md_token(token: &[u8]) -> Vec<u8> {
    let mut t = strip(token);
    t.extend_from_slice(b"md");
    t
}

/// Parses the delivered lines of a layout.
pub fn parse(lines: &[Vec<u8>], variant: Variant, resolver: &mut dyn Resolver) -> Layout {
    parse_with_slices(lines, variant, Variant::Normal, resolver)
}

/// [`parse`] with the art the soak slices read: `slices` is [`Variant::Md`] for the names `p0md`.
/// . `p6md`. It does not follow `variant`: a character pane's slices follow the art of the character pane built
/// before it in the same run (the caller's to track); [`parse`] reads the plain names.
pub fn parse_with_slices(
    lines: &[Vec<u8>],
    variant: Variant,
    slices: Variant,
    resolver: &mut dyn Resolver,
) -> Layout {
    let mut l = Layout::default();
    for (li, line) in lines.iter().enumerate() {
        l.stats.lines += 1;
        if line.first() == Some(&b';') {
            l.stats.comment_lines += 1;
            continue;
        }
        let toks = tokens(line);
        if toks.is_empty() {
            l.stats.blank_lines += 1;
            continue;
        }
        for t in &toks[..] {
            if let Some(eq) = t.iter().position(|&b| b == b'=') {
                l.stats.max_key_len = l.stats.max_key_len.max(eq);
                if let Some((_, v)) = attribute(t) {
                    l.stats.max_value_len = l.stats.max_value_len.max(v.len());
                }
            }
        }
        match toks[0].as_slice() {
            b"quad" => {
                l.stats.quad_lines += 1;
                quad_line(&mut l, li, &toks[1..], variant, resolver);
            }
            b"element" => {
                l.stats.element_lines += 1;
                element_line(&mut l, li, &toks[1..], slices, resolver);
            }
            _ => {
                l.stats.ignored_layout_tokens += toks.len() - 1;
                layout_line(&mut l, &toks[0]);
            }
        }
        l.data_lines.push(toks);
    }
    l
}

fn layout_line(l: &mut Layout, token: &[u8]) {
    let Some((key, value)) = attribute(token) else {
        return;
    };
    match key {
        b"name" => l.name = keep(value),
        b"pos" => {
            if let Some(p) = pair(value) {
                l.pos = p;
            }
        }
        b"dialog" => {
            if int(value).is_some_and(|v| v != 0) {
                l.dialog = true;
            }
        }
        b"ontop" => {
            if int(value).is_some_and(|v| v != 0) {
                l.ontop = true;
            }
        }
        b"visgroup" => {
            if let Some(v) = int(value) {
                l.visgroup = Some(v);
            }
        }
        b"music" => l.music = Some(value.to_vec()),
        _ => {}
    }
}

fn quad_line(
    l: &mut Layout,
    li: usize,
    toks: &[Vec<u8>],
    variant: Variant,
    resolver: &mut dyn Resolver,
) {
    let mut q = Quad {
        texture: Vec::new(),
        pos: (0, 0),
        size: (0, 0),
    };
    let mut has_mat = false;
    for raw in toks {
        let token = if variant == Variant::Md && raw.starts_with(b"mat") {
            md_token(raw)
        } else {
            raw.clone()
        };
        let fail = |l: &mut Layout, why: String| {
            l.problems.push(Problem::QuadDropped { line: li, why });
        };
        let Some((key, value)) = attribute(&token) else {
            return fail(
                l,
                format!("bad token {:?}", String::from_utf8_lossy(&token)),
            );
        };
        match key {
            b"mat" => {
                let req = texture_request(value);
                if !resolver.texture(&req) {
                    return fail(
                        l,
                        format!("texture {} not found", String::from_utf8_lossy(&req)),
                    );
                }
                q.texture = req;
                has_mat = true;
            }
            b"pos" | b"size" => {
                let Some(p) = pair(value) else {
                    return fail(l, format!("bad {}", String::from_utf8_lossy(key)));
                };
                if key == b"pos" {
                    q.pos = p;
                } else {
                    q.size = p;
                }
            }
            _ => return fail(l, format!("unknown key {}", String::from_utf8_lossy(key))),
        }
    }
    if !has_mat {
        l.problems.push(Problem::QuadDropped {
            line: li,
            why: "no mat".into(),
        });
        return;
    }
    l.quads.push(q);
}

/// Why a value of a known key does not give a usable value.
enum Bad {
    /// Failing.
    Fail(String),
    /// A slice bitmap that does not load (fatal by §6.2).
    Slice(Vec<u8>),
}

fn element_line(
    l: &mut Layout,
    li: usize,
    toks: &[Vec<u8>],
    slices: Variant,
    resolver: &mut dyn Resolver,
) {
    let drop = |l: &mut Layout, why: String| {
        l.problems.push(Problem::ElementDropped { line: li, why });
    };
    let Some(kind) = toks.first().and_then(|t| ElementKind::of(t)) else {
        return drop(l, "unknown or missing element type".into());
    };
    let edit = kind == ElementKind::Edit;
    let mut e = Element::new(kind);
    for token in &toks[1..] {
        let Some((key, value)) = attribute(token) else {
            return drop(l, format!("bad token {:?}", String::from_utf8_lossy(token)));
        };
        if !defines(kind, key) {
            if edit {
                e.keys.push(KeyUse {
                    key: key.to_vec(),
                    ignored: true,
                });
                continue;
            }
            return drop(l, format!("unknown key {}", String::from_utf8_lossy(key)));
        }
        e.keys.push(KeyUse {
            key: key.to_vec(),
            ignored: false,
        });
        match set_attribute(l, &mut e, key, value, slices, resolver) {
            Ok(()) => {}
            Err(Bad::Slice(name)) => {
                l.problems.push(Problem::SliceMissing { line: li, name });
                return drop(l, "slice bitmap missing".into());
            }
            Err(Bad::Fail(_)) if edit => {}
            Err(Bad::Fail(why)) => return drop(l, why),
        }
    }
    if kind.is_text_box() && e.font.is_none() {
        let req = font_request(DEFAULT_FONT);
        if !resolver.font(&req) {
            l.problems.push(Problem::DefaultFontMissing { line: li });
        }
        e.font = Some(req);
    }
    if e.name.is_empty() {
        return drop(l, "empty name".into());
    }
    if l.element(&e.name).is_some() {
        return drop(
            l,
            format!("repeated name {}", String::from_utf8_lossy(&e.name)),
        );
    }
    l.elements.push(e);
}

fn set_attribute(
    l: &Layout,
    e: &mut Element,
    key: &[u8],
    value: &[u8],
    slice_art: Variant,
    resolver: &mut dyn Resolver,
) -> Result<(), Bad> {
    let what = || String::from_utf8_lossy(key).into_owned();
    let num = |v: Option<i32>| v.ok_or_else(|| Bad::Fail(format!("bad {}", what())));
    let mut bitmap = |v: &[u8]| {
        let req = bitmap_request(v);
        if resolver.bitmap(&req) {
            Ok(Some(req))
        } else {
            Err(Bad::Fail(format!(
                "bitmap {} not found",
                String::from_utf8_lossy(&req)
            )))
        }
    };
    let element = |v: &[u8]| {
        let n = keep(v);
        if l.element(&n).is_some() {
            Ok(Some(n))
        } else {
            Err(Bad::Fail(format!(
                "unknown element {}",
                String::from_utf8_lossy(&n)
            )))
        }
    };
    match key {
        b"name" => e.name = keep(value),
        b"pos" => e.pos = pair(value).ok_or_else(|| Bad::Fail("bad pos".into()))?,
        b"size" => e.size = pair(value).ok_or_else(|| Bad::Fail("bad size".into()))?,
        b"color" => e.color = colour4(value).ok_or_else(|| Bad::Fail("bad color".into()))?,
        b"bitmap" => e.bitmap = bitmap(value)?,
        b"restore" => e.restore = bitmap(value)?,
        b"hide" => e.hide = bitmap(value)?,
        b"flash" => e.flash = bitmap(value)?,
        b"parent" => {
            let p = element(value)?;
            // The parent link is made when the token is read; without a name yet it is lost.
            if !e.name.is_empty() {
                e.parent = p;
            }
        }
        b"flags" => {
            e.flags |= num(int_any(value))? as u32;
            e.flags_given = true;
        }
        b"hintstring" => e.hint = Some(value.to_vec()),
        b"key" => e.key = num(int_any(value))?,
        b"rollover" => e.rollover = bitmap(value)?,
        b"depressed" => e.depressed = bitmap(value)?,
        b"greyed" => e.greyed = bitmap(value)?,
        b"buttonvalue" => e.button_value = num(int(value))?,
        b"checkedbitmap" => e.checked_bitmap = bitmap(value)?,
        b"radiogroup" => e.radio_group = num(int(value))?,
        b"font" => {
            let req = font_request(value);
            if !resolver.font(&req) {
                return Err(Bad::Fail(format!(
                    "font {} not found",
                    String::from_utf8_lossy(&req)
                )));
            }
            e.font = Some(req);
        }
        b"itemspacing" => e.item_spacing = num(int(value))?,
        b"maxitems" => e.max_items = num(int(value))?,
        b"textboxflags" => e.textbox_flags = num(int_any(value))? as u32,
        b"tbtextcolor" => e.text_color = colour3(value).ok_or_else(|| Bad::Fail(what()))?,
        b"vscrollbar" => e.vscrollbar = element(value)?,
        b"hscrollbar" => e.hscrollbar = element(value)?,
        b"tlbselcolor" => e.sel_color = colour3(value).ok_or_else(|| Bad::Fail(what()))?,
        b"tlbcurcolor" => e.cur_color = colour3(value).ok_or_else(|| Bad::Fail(what()))?,
        b"vertical" => e.vertical = num(int(value))? != 0,
        b"slider" => {
            let s = element(value)?;
            if e.slider.is_none() {
                e.slider = s;
            }
        }
        b"quanta" => e.quanta = num(int(value))?,
        b"fillbitmap" => e.fill_bitmap = bitmap(value)?,
        b"gridsize" => e.grid_size = pair(value).ok_or_else(|| Bad::Fail(what()))?,
        b"gridid" => e.grid_id = num(int(value))?,
        b"sliceprefix" => {
            let mut slices = Vec::with_capacity(7);
            for i in 0..7u8 {
                let mut n = value.to_vec();
                n.push(b'0' + i);
                // §6.2 rev 3: `p<k>md` when the slices read the MD art, which follows the art of the
                // previous character-pane build, not the art this layout is built in.
                if slice_art == Variant::Md {
                    n.extend_from_slice(b"md");
                }
                let req = bitmap_request(&n);
                if !resolver.bitmap(&req) {
                    return Err(Bad::Slice(req));
                }
                slices.push(req);
            }
            e.slices = slices;
        }
        _ if key.starts_with(b"image") => {
            let i = usize::from(key[5] - b'0');
            e.images[i] = bitmap(value)?;
        }
        _ => return Err(Bad::Fail(format!("unhandled key {}", what()))),
    }
    Ok(())
}

/// Reads and parses a layout from its open stream.
pub fn read(stream: &mut ResStream, variant: Variant, resolver: &mut dyn Resolver) -> Layout {
    parse(&read_lines_max(stream, LINE_BYTES), variant, resolver)
}

/// [`read`] with the soak slices' art ([`parse_with_slices`]).
pub fn read_with_slices(
    stream: &mut ResStream,
    variant: Variant,
    slices: Variant,
    resolver: &mut dyn Resolver,
) -> Layout {
    parse_with_slices(
        &read_lines_max(stream, LINE_BYTES),
        variant,
        slices,
        resolver,
    )
}

/// The `nui` summary: keyword table over the data lines, `name`, `quads`, `elements`, `element_types`,
/// `element_type_counts`.
pub fn summary(l: &Layout) -> Summary {
    let mut s = crate::summary::ok();
    keyword_table(&mut s, &l.data_lines);
    s.insert(
        "name".into(),
        if l.name.is_empty() {
            Value::Null
        } else {
            fold(&l.name).into()
        },
    );
    s.insert("quads".into(), l.stats.quad_lines.into());
    s.insert("elements".into(), l.stats.element_lines.into());
    let types = l.element_type_counts();
    s.insert(
        "element_types".into(),
        Value::Array(types.keys().map(|k| k.clone().into()).collect()),
    );
    s.insert(
        "element_type_counts".into(),
        Value::Array(types.values().map(|&c| c.into()).collect()),
    );
    s
}

/// Resolves layout references against the install (texture path and UI image path of `tga use` §3, fonts of
/// `nfd` §1), caching each request name. `found` collects the resource locators of everything that loaded.
pub struct LookupResolver<'a> {
    pub fs: &'a GameFs,
    pub res: &'a Resources,
    cache: HashMap<(u8, Vec<u8>), bool>,
    pub found: Vec<String>,
}

impl<'a> LookupResolver<'a> {
    pub fn new(fs: &'a GameFs, res: &'a Resources) -> Self {
        LookupResolver {
            fs,
            res,
            cache: HashMap::new(),
            found: Vec::new(),
        }
    }

    fn check(
        &mut self,
        tag: u8,
        request: Request,
        accept: impl FnOnce(&mut ResStream) -> bool,
    ) -> bool {
        let key = (tag, request.name.to_ascii_lowercase());
        if let Some(&b) = self.cache.get(&key) {
            return b;
        }
        let ok = match self.res.open(self.fs, &request) {
            Some(mut o) => {
                let ok = accept(&mut o.stream);
                if ok && let Some(loc) = self.res.locator(&o.found) {
                    self.found.push(loc);
                }
                ok
            }
            None => false,
        };
        self.cache.insert(key, ok);
        ok
    }
}

fn read_all(s: &mut ResStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = s.read(&mut buf, 1, 8192);
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
    }
    out
}

fn tga_header(s: &mut ResStream) -> Option<tga::Header> {
    let mut head = [0u8; tga::HEADER_LEN];
    (s.read(&mut head, tga::HEADER_LEN, 1) == 1).then(|| tga::Header::parse(&head))?
}

impl Resolver for LookupResolver<'_> {
    fn texture(&mut self, name: &[u8]) -> bool {
        let request = Request {
            kind: Some(AssetKind::Materials),
            name: name.to_vec(),
            mode: vtm_platform::fs::CMode {
                write: false,
                text: false,
            },
        };
        self.check(0, request, |s| tga_header(s).is_some())
    }

    fn bitmap(&mut self, name: &[u8]) -> bool {
        let request = Request {
            kind: Some(AssetKind::Interface),
            name: name.to_vec(),
            mode: vtm_platform::fs::CMode {
                write: false,
                text: false,
            },
        };
        // The UI image path refuses every image type other than 2.
        self.check(1, request, |s| {
            tga_header(s).is_some_and(|h| h.image_type == 2)
        })
    }

    fn font(&mut self, name: &[u8]) -> bool {
        let request = Resource::Font(name).requests().remove(0);
        self.check(2, request, |s| nfd::parse(&read_all(s)).is_ok())
    }
}
