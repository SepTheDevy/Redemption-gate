//! Presentation of a frame: the UI's draw list
//! composed into layout images on the CPU (§6 to §9: backgrounds, widget images, text,
//! screen-message strips) and drawn as UI quads on the render device by the 2D pass, or, in video
//! mode, the full-screen video picture. Shots are the back buffer after the frame's draws, before the gamma ramp.
//!
//! A pane is composed from the decoded backgrounds when its inputs changed since its last composition, and only then
//! (performance phase 2d: the last composition of each drawn pane is kept with an exact key, [`Composed`]); an image
//! whose pixels did not change keeps its generation, so it is not uploaded again. The back buffer is never cleared except once before the first
//! menu frame after a video and when a video starts: a frame draws over what the previous one left (§2
//! "Persistence").

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use render::device::{Argb, ClearFlags, Rect, RenderDevice, TexelFormat};
use render::r2d::cursor::{CursorPos, HotSpot, cursor_quad, hot_spot_of};
use render::r2d::frame::{DrawList as QuadList, LayoutDraw, MessageDraw, UiRenderer, UiTexture};
use render::r2d::image::{
    Canvas, CopyMode, Start, UiImage, UiMode, copy_into, fill_word16, pixel_format, place, region,
    reset, under, word_bgra,
};
use render::r2d::message::{ScreenMessage, Timing, message_image, message_size, strip_images};
use render::r2d::quad::{ImageId, TintQuad, UiQuad, component};
use render::r2d::text::{ColourTables, draw_text};
use vtm_formats::archive::{Request, Resource};
use vtm_formats::nfd::{self, Font};
use vtm_formats::nui::BackgroundPatch;
use vtm_formats::tga::{self, MipSettings, PixelFormat, TextureMode, TextureOptions};
use vtm_game::ui::{
    CursorImage, DrawList, ElementDraw, IconDraw, ImageRef, PaneDraw, ScreenMessage as UiMessage,
};
use vtm_platform::fs::CMode;
use vtm_platform::fs::roots::AssetKind;

use crate::data::{GameData, read_all};
use crate::hooks::{Capture, Ctx, Mode, Presenter};
use crate::menus::SharedDraw;
use crate::scene3d::{SharedScene, World3d};

/// The stem of the subtitle pane (`subtitle.nui`), the one layout drawn with a shadow pass.
const SUBTITLE_STEM: &str = "subtitle";

/// The font of a text element without a `font` attribute.
pub const DEFAULT_FONT: &[u8] = b"defaultFont";
/// The cursor image.
pub const CURSOR: &[u8] = b"cursorDefault.tga";
/// The stem of the HUD pane; while it is open the world view lies above the status bar.
pub const HUD_PANE: &str = "statusbarsp";
/// The multiplayer status bar.
pub const HUD_PANE_MP: &str = "statusbarmp";

/// Whether a pane is the status bar of the running game (single-player or multiplayer).
pub fn is_hud_pane(stem: &str) -> bool {
    stem == HUD_PANE || stem == HUD_PANE_MP
}
/// The size of the full-screen video picture (startup_loop §4).
const PICTURE: (u32, u32) = (640, 480);
/// First device texture identifier of the UI (kept apart from any scene textures).
const FIRST_TEXTURE: u32 = 0x4000_0000;

/// Images, fonts and the cursor from the game data, decoded once.
pub struct UiImages {
    data: Option<GameData>,
    textures: HashMap<Vec<u8>, Option<UiImage>>,
    /// By lower-case name followed by the format's key byte ([`format_key`]).
    widgets: HashMap<Vec<u8>, Option<UiImage>>,
    fonts: HashMap<Vec<u8>, Option<Rc<Font>>>,
    /// The HD folder when it holds interface art.
    hd: Option<crate::hd::HdFolder>,
    /// Pixels per layout unit of the images: 1 (the originals) unless HD art is shown ([`crate::uihd`]).
    scale: u32,
}

/// Calls `f` with `name` in lower case followed by `extra` (when given), made on the stack when it is short
/// (performance phase 1c: the lookups of a frame allocate nothing).
fn with_key<R>(name: &[u8], extra: Option<u8>, f: impl FnOnce(&[u8]) -> R) -> R {
    let mut buf = [0u8; 128];
    let n = name.len() + usize::from(extra.is_some());
    match buf.get_mut(..n) {
        Some(b) => {
            for (d, s) in b.iter_mut().zip(name) {
                *d = s.to_ascii_lowercase();
            }
            if let Some(x) = extra {
                b[n - 1] = x;
            }
            f(b)
        }
        None => {
            let mut k = name.to_ascii_lowercase();
            k.extend(extra);
            f(&k)
        }
    }
}

fn format_key(f: PixelFormat) -> u8 {
    match f {
        PixelFormat::Rgb565 => 0,
        PixelFormat::Argb4444 => 1,
        PixelFormat::Argb1555 => 2,
        PixelFormat::Argb8888 => 3,
        PixelFormat::Xrgb8888 => 4,
    }
}

impl UiImages {
    pub fn new(data: Option<GameData>) -> UiImages {
        UiImages {
            data,
            textures: HashMap::new(),
            widgets: HashMap::new(),
            fonts: HashMap::new(),
            hd: None,
            scale: 1,
        }
    }

    /// Changes the pixels per layout unit; the images are made again when they are next used.
    fn set_scale(&mut self, scale: u32) {
        self.scale = scale;
        self.textures.clear();
        self.widgets.clear();
    }

    /// The format of images made at run time.
    fn generated_format(&self) -> TexelFormat {
        if self.scale == 1 {
            UiMode::Bits16.generated_format()
        } else {
            TexelFormat::A8R8G8B8
        }
    }

    /// An image at the HD scale, `format` being the 16-bit format of the original path.
    fn scaled(&self, bytes: &[u8], key: Option<&str>, format: PixelFormat) -> Option<UiImage> {
        let hd = self.hd.as_ref().zip(key);
        crate::uihd::image(bytes, format, hd, self.scale)
    }

    /// The bytes of an image and its HD key.
    fn bytes(&self, kind: AssetKind, name: &[u8]) -> Option<(Vec<u8>, Option<String>)> {
        let d = self.data.as_ref()?;
        let request = Request {
            kind: Some(kind),
            name: name.to_vec(),
            mode: CMode {
                write: false,
                text: false,
            },
        };
        let mut o = d.res.open(&d.fs, &request)?;
        let key = crate::hd::found_key(&d.res, &o.found);
        Some((read_all(&mut o.stream), key))
    }

    /// A layout background or cursor on the texture path (1-bit alpha, no mip levels, 16-bit mode; 2d §4.3,
    /// `nui` §5).
    pub fn texture(&mut self, name: &[u8]) -> Option<&UiImage> {
        if with_key(name, None, |k| self.textures.contains_key(k)) {
            return with_key(name, None, |k| self.textures[k].as_ref());
        }
        let key = name.to_ascii_lowercase();
        {
            let img = self.bytes(AssetKind::Materials, name).and_then(|(b, key)| {
                if self.scale != 1 {
                    let format =
                        tga::texture_format(&tga::Header::parse(&b)?, false, TextureMode::Bits16);
                    return self.scaled(&b, key.as_deref(), format);
                }
                let t = tga::decode_texture(
                    &b,
                    TextureOptions {
                        alpha4: false,
                        nomip: true,
                    },
                    TextureMode::Bits16,
                    &MipSettings::default(),
                )?;
                t.levels.first().map(UiImage::from_tga)
            });
            if img.is_none() {
                log::warn!("UI texture {} not found", String::from_utf8_lossy(name));
            }
            self.textures.insert(key.clone(), img);
        }
        self.textures[&key].as_ref()
    }

    /// A widget image on the UI image path in `format`.
    pub fn widget(&mut self, name: &[u8], format: PixelFormat) -> Option<&UiImage> {
        let fk = Some(format_key(format));
        if with_key(name, fk, |k| self.widgets.contains_key(k)) {
            return with_key(name, fk, |k| self.widgets[k].as_ref());
        }
        let mut key = name.to_ascii_lowercase();
        key.push(format_key(format));
        {
            let img = self.bytes(AssetKind::Interface, name).and_then(|(b, key)| {
                if self.scale == 1 {
                    return tga::decode_ui(&b, format).map(|i| UiImage::from_tga(&i));
                }
                let format = match format {
                    PixelFormat::Xrgb8888 => PixelFormat::Rgb565,
                    _ => PixelFormat::Argb1555,
                };
                self.scaled(&b, key.as_deref(), format)
            });
            if img.is_none() {
                log::warn!("UI bitmap {} not found", String::from_utf8_lossy(name));
            }
            self.widgets.insert(key.clone(), img);
        }
        self.widgets[&key].as_ref()
    }

    /// A font by its request name.
    pub fn font(&mut self, name: &[u8]) -> Option<Rc<Font>> {
        let key = name.to_ascii_lowercase();
        if let Some(f) = self.fonts.get(&key) {
            return f.clone();
        }
        let f = self
            .data
            .as_ref()
            .and_then(|d| d.read(&Resource::Font(name)))
            .and_then(|(b, _)| nfd::parse(&b).ok())
            .map(Rc::new);
        self.fonts.insert(key, f.clone());
        f
    }
}

/// A screen message being shown, with its strip images.
struct MessageState {
    key: (Vec<u8>, Vec<u8>, i32, i32, i64),
    msg: ScreenMessage,
}

/// The images of a frame by identifier, with change tracking per image slot.
#[derive(Default)]
struct ImageStore {
    images: HashMap<ImageId, UiTexture>,
    /// Slot name to (identifier, content hash).
    slots: HashMap<String, (ImageId, u64)>,
    next: ImageId,
    used: HashSet<ImageId>,
}

fn content_hash(img: &UiImage) -> u64 {
    let mut h = DefaultHasher::new();
    img.width.hash(&mut h);
    img.height.hash(&mut h);
    // A word at a time: HD images hold megabytes. Every step is a bijection, so one changed word always shows.
    let (words, rest) = img.data.as_chunks::<8>();
    let sum = words.iter().fold(0u64, |s, w| {
        (s ^ u64::from_le_bytes(*w))
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .rotate_left(29)
    });
    sum.hash(&mut h);
    rest.hash(&mut h);
    h.finish()
}

impl ImageStore {
    /// Puts the image of slot `name` for this frame and returns its identifier; a changed image gets a new
    /// generation (uploaded again), an unchanged one keeps it.
    fn put(&mut self, name: &str, img: UiImage) -> ImageId {
        let hash = content_hash(&img);
        let id = match self.slots.get_mut(name) {
            Some(slot) => {
                let (id, old) = *slot;
                if old != hash
                    && let Some(t) = self.images.get_mut(&id)
                {
                    t.generation += 1;
                    // The level list is kept (performance phase 1c): its one image replaced.
                    t.levels.clear();
                    t.levels.push(img);
                }
                *slot = (id, hash);
                id
            }
            None => {
                self.next += 1;
                let id = self.next;
                self.images.insert(id, UiTexture::single(img));
                self.slots.insert(name.to_string(), (id, hash));
                id
            }
        };
        self.used.insert(id);
        id
    }

    /// [`ImageStore::put`] of an image the caller keeps: it is copied only when its slot is new or its pixels changed
    /// (performance phase 2d: the cursor and the icons are put every frame).
    fn put_ref(&mut self, name: &str, img: &UiImage) -> ImageId {
        let hash = content_hash(img);
        let id = match self.slots.get_mut(name) {
            Some(slot) => {
                let (id, old) = *slot;
                if old != hash
                    && let Some(t) = self.images.get_mut(&id)
                {
                    t.generation += 1;
                    t.levels.clear();
                    t.levels.push(img.clone());
                }
                *slot = (id, hash);
                id
            }
            None => {
                self.next += 1;
                let id = self.next;
                self.images.insert(id, UiTexture::single(img.clone()));
                self.slots.insert(name.to_string(), (id, hash));
                id
            }
        };
        self.used.insert(id);
        id
    }

    /// The tint quad's white texture,
    /// made once and kept while it is used.
    fn tint(&mut self) -> ImageId {
        const SLOT: &str = "tint";
        let id = match self.slots.get(SLOT) {
            Some(&(id, _)) => id,
            None => {
                self.next += 1;
                let id = self.next;
                let levels = (0..4)
                    .map(|l| {
                        let n = 8u32 >> l;
                        let mut img = UiImage::new(render::device::TexelFormat::R5G6B5, n, n);
                        img.data.fill(0xFF);
                        img
                    })
                    .collect();
                self.images.insert(
                    id,
                    UiTexture {
                        levels,
                        generation: 0,
                    },
                );
                self.slots.insert(SLOT.to_string(), (id, 0));
                id
            }
        };
        self.used.insert(id);
        id
    }

    fn size(&self, id: ImageId) -> (u32, u32) {
        self.images
            .get(&id)
            .and_then(|t| t.levels.first())
            .map_or((0, 0), |l| (l.width, l.height))
    }
}

/// The sizes of the window a device presents into: its drawable size in pixels and its size in window coordinates
/// (the units of pointer positions; they differ on high-density displays).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowSizes {
    pub pixels: (u32, u32),
    pub window: (u32, u32),
}

/// The 2D presenter.
pub struct Presenter2d {
    /// The device first: it is dropped before the window it may present into.
    dev: Box<dyn RenderDevice>,
    _window: Option<Rc<dyn std::any::Any>>,
    /// The window's current sizes when the device presents into one ([`WindowSizes`]).
    output: Option<Box<dyn Fn() -> WindowSizes>>,
    renderer: UiRenderer,
    draw: SharedDraw,
    assets: UiImages,
    tables: ColourTables,
    store: ImageStore,
    /// The last image of each element (pane stem, element index), kept while its pane is closed: a hidden element
    /// that stays as drawn shows it.
    /// By pane stem, then element index.
    last: HashMap<String, HashMap<usize, UiImage>>,
    /// The name of the last image slot put (a working string, performance phase 1c).
    slot_name: String,
    /// The last composition of each pane drawn in the last frame, by stem (performance phase 2d): a pane whose
    /// inputs equal it is not composed again ([`Composed`]).
    composed: HashMap<String, Composed>,
    /// The number of the current UI frame (marks the compositions it used).
    ui_frame: u64,
    /// The number of pane compositions made so far (a diagnostic the tests read).
    compositions: u64,
    /// The 2D draw list of the frame, kept from frame to frame (performance phase 2d).
    quads: QuadList,
    messages: Vec<MessageState>,
    /// The messages of the last frame while a frame's are matched (a working list).
    messages_old: Vec<MessageState>,
    serial: u64,
    /// The mode of the last presented frame.
    last_mode: Option<Mode>,
    /// The scene pass of frames that show the world, with the slot the game publishes each frame's scene in.
    world: Option<(World3d, SharedScene)>,
    /// The character view of the multiplayer character screens, drawn in the menus.
    menu_view: Option<crate::scene3d::SharedMenuView>,
    /// This frame is a menu frame, in which the character view may be drawn.
    view_in_menus: bool,
    /// The run's display state: the back buffer follows its game resolution.
    display: Option<crate::display::SharedDisplay>,
    /// HD interface art is switched off (the HD setting, or F10's comparison).
    ui_hd_disabled: bool,
    /// The anti-aliasing step the device draws with (engine addition; 0 off).
    anti_alias: u32,
    /// The DLSS step the device draws with (engine extension, `dlss`; 0 off).
    dlss: u32,
    /// The ray-tracing step asked of the device (engine extension, `raytracing`; 0 off).
    rt: u32,
    /// Whether the device presents on the vertical blank, while the presenter follows the display state's vsync
    /// (`vtm play`, `vsync` §3); `None`: the device keeps the present mode it was made with (test mode).
    vsync: Option<bool>,
    /// The window's drawable size and the rectangle of it that shows the game picture, as last set on the device.
    out_rect: Option<((u32, u32), [u32; 4])>,
    /// The performance overlay of F12.
    perf_hud: Option<crate::perfhud::PerfHud>,
    /// The device times its GPU work for the overlay: exactly while the overlay is on.
    gpu_timing: bool,
}

/// A composed canvas's image in the image store, with the canvas's layout position and size.
type CanvasImage = (ImageId, (i32, i32), (i32, i32));

/// A pane as last composed (performance phase 2d): the inputs it was composed from and the images of its canvases
/// in the image store, each with the canvas's layout position and size. The composition is a function of the inputs
/// alone (the pane background, the patches and every element: images, texts, positions, state flags, and the
/// time-dependent parts the UI has already put into them, such as the edit caret's blink phase in a row's text), plus
/// the last images of the pane's hidden elements, which only a composition of the same pane changes and which an
/// unchanged pane reads as its last composition left them; the colour tables of the text are made by the first
/// composition that uses a colour, which a skipped composition never is. The pane's position and opacity (fades)
/// only place the quads; they are applied every frame.
struct Composed {
    inputs: PaneDraw,
    images: Vec<CanvasImage>,
    /// The UI frame that last drew it; a composition not drawn in a frame is forgotten with its images.
    frame: u64,
}

/// Whether a pane with inputs `b` composes into the same images as one with inputs `a` (the exact key: every input
/// of the composition compared, the position and opacity left out).
fn composes_alike(a: &PaneDraw, b: &PaneDraw) -> bool {
    let PaneDraw {
        file,
        stem,
        pos: _,
        opacity: _,
        quads,
        patches,
        elements,
    } = a;
    *file == b.file
        && *stem == b.stem
        && *quads == b.quads
        && *patches == b.patches
        && *elements == b.elements
}

/// Entry `i` of a kept list, made with `blank` when the list is that short (`i` is at most its length).
fn slot<T>(list: &mut Vec<T>, i: usize, blank: impl FnOnce() -> T) -> &mut T {
    if i == list.len() {
        list.push(blank());
    }
    &mut list[i]
}

/// What lies under an element of size `size` at layout position `pos` (its under-copy, `menus` §6.1): the pane
/// background as built, with the starting pixels of the element's parent laid on it when the element is a child (a
/// child is drawn into its parent's image, `2d` §6 item 3); `parent` = the parent's image, its position and its
/// copy mode.
fn child_under_copy(
    built: &[Canvas],
    format: TexelFormat,
    pos: (i32, i32),
    size: (u32, u32),
    parent: Option<(&UiImage, (i32, i32), CopyMode)>,
) -> UiImage {
    let mut img = under(built, format, pos, size);
    if let Some((pimg, ppos, pmode)) = parent {
        let _ = copy_into(&mut img, pimg, ppos.0 - pos.0, ppos.1 - pos.1, pmode);
    }
    img
}

/// The engine's background patches (pieces of the pane's own art copied elsewhere on it, before any element;
/// `anti alias` §2), each read from the background as the quads built it.
/// `scale`: the pixels per layout unit of the canvases.
fn apply_patches(
    canvases: &mut [Canvas],
    format: TexelFormat,
    patches: &[BackgroundPatch],
    scale: i32,
) {
    if patches.is_empty() {
        return;
    }
    let art = canvases.to_vec();
    for patch in patches {
        let (x, y, w, h) = patch.src;
        let (x, y, w, h) = (x * scale, y * scale, w * scale, h * scale);
        let dst = (patch.dst.0 * scale, patch.dst.1 * scale);
        if w <= 0 || h <= 0 {
            continue;
        }
        let piece = under(&art, format, (x, y), (w as u32, h as u32));
        let Some(outline) = patch.key else {
            let _ = place(canvases, dst, &piece, CopyMode::Replace);
            continue;
        };
        // A glyph: only its ink and outline pixels go over what is there.
        let rgb = |px: i32, py: i32| piece.get(px, py).map(|wd| word_bgra(format, wd));
        let ink = |px: i32, py: i32| {
            rgb(px, py).is_some_and(|[b, _, r, _]| r >= 0x30 && r >= b.saturating_add(0x1c))
        };
        let mut out = under(canvases, format, dst, (w as u32, h as u32));
        for py in 0..h {
            for px in 0..w {
                let keep = ink(px, py)
                    || (rgb(px, py).is_some_and(|[b, g, r, _]| r.max(g).max(b) <= outline)
                        && (-1..=1)
                            .any(|dy| (-1..=1).any(|dx| ink(px + dx * scale, py + dy * scale))));
                if keep && let Some(wd) = piece.get(px, py) {
                    out.put(px, py, wd);
                }
            }
        }
        let _ = place(canvases, dst, &out, CopyMode::Replace);
    }
}

/// The order elements are copied in: file order, each child right after its parent.
fn element_order(elements: &[ElementDraw]) -> Vec<usize> {
    fn visit(i: usize, elements: &[ElementDraw], out: &mut Vec<usize>, seen: &mut [bool]) {
        if seen[i] {
            return;
        }
        seen[i] = true;
        out.push(i);
        for (j, e) in elements.iter().enumerate() {
            if e.parent == Some(i) {
                visit(j, elements, out, seen);
            }
        }
    }
    let mut out = Vec::with_capacity(elements.len());
    let mut seen = vec![false; elements.len()];
    for (i, e) in elements.iter().enumerate() {
        if e.parent.is_none_or(|p| p >= elements.len()) {
            visit(i, elements, &mut out, &mut seen);
        }
    }
    for i in 0..elements.len() {
        visit(i, elements, &mut out, &mut seen);
    }
    out
}

impl Presenter2d {
    /// A presenter drawing on `dev`; `window` keeps the window the device presents into alive as long as it.
    pub fn new(
        dev: Box<dyn RenderDevice>,
        window: Option<Rc<dyn std::any::Any>>,
        draw: SharedDraw,
        data: Option<GameData>,
    ) -> Presenter2d {
        Presenter2d {
            dev,
            _window: window,
            output: None,
            renderer: UiRenderer::new(FIRST_TEXTURE),
            draw,
            assets: UiImages::new(data),
            tables: ColourTables::new(UiMode::Bits16),
            store: ImageStore::default(),
            last: HashMap::new(),
            slot_name: String::new(),
            composed: HashMap::new(),
            ui_frame: 0,
            compositions: 0,
            quads: QuadList::default(),
            messages: Vec::new(),
            messages_old: Vec::new(),
            serial: 0,
            last_mode: None,
            world: None,
            menu_view: None,
            view_in_menus: false,
            display: None,
            ui_hd_disabled: false,
            anti_alias: 0,
            dlss: 0,
            rt: 0,
            vsync: None,
            out_rect: None,
            perf_hud: None,
            gpu_timing: false,
        }
    }

    /// Adds the performance overlay: F12 toggles it while the device presents into a window.
    pub fn with_perf_hud(mut self, hud: crate::perfhud::PerfHud) -> Presenter2d {
        self.perf_hud = Some(hud);
        self
    }

    /// The overlay after a presented frame: F12 presses toggle it; while on, its picture
    /// is handed to the device's output pass when it changed. Nothing reaches the device while it stays off.
    fn follow_perf_hud(&mut self, ctx: &mut Ctx) {
        let Some(hud) = self.perf_hud.as_mut() else {
            return;
        };
        hud.presses(ctx.input.take_overlay_presses());
        // The device's timestamp queries exist only while the overlay is on (rev 4 §1, §4).
        let on = hud.is_on();
        if on != self.gpu_timing {
            self.gpu_timing = on;
            self.dev.set_gpu_timing(on);
        }
        let Some((surface, rect)) = self.out_rect else {
            return;
        };
        if hud.is_on() && hud.font.is_none() && !hud.font_tried {
            hud.font_tried = true;
            hud.font = self
                .assets
                .font(crate::perfhud::HUD_FONT)
                .or_else(|| self.assets.font(crate::perfhud::HUD_FONT_FALLBACK));
            if hud.font.is_none() {
                log::warn!("performance overlay: no font; not shown");
            }
        }
        // The frame interval that ends here holds the previous present: its display wait.
        let mut frame = crate::perfhud::HudFrame {
            now_ms: hud.now_ms(),
            wait_ms: self.dev.display_wait().as_secs_f64() * 1000.0,
            ..Default::default()
        };
        // The interval's step times and the GPU times that came back (rev 4 §3), only while the overlay is on.
        if on {
            frame.steps = render::perf::take_frame();
            frame.gpu = self.dev.gpu_times();
            #[cfg(feature = "raytracing")]
            {
                frame.rt_on = self.dev.rt_mode().is_on();
            }
        }
        match hud.update(&frame, surface, rect) {
            crate::perfhud::OverlayChange::Keep => {}
            crate::perfhud::OverlayChange::Remove => self.dev.set_output_overlay(None),
            crate::perfhud::OverlayChange::Show(o) => self.dev.set_output_overlay(Some(&o)),
        }
    }

    /// Follows the run's display state: before a frame is drawn, a game resolution other than the back buffer's
    /// makes the device's back buffer anew at that size, so the frame is drawn whole at the new size (`menus`
    /// §10.4.3).
    pub fn with_display(mut self, display: crate::display::SharedDisplay) -> Presenter2d {
        // DLSS is available when the device says so; the advanced page adds its control then.
        display.set_dlss_available(self.dev.dlss_available());
        display
            .hd_available
            .set(self.world.as_ref().is_some_and(|(world, _)| world.has_hd()));
        if let Some(sizes) = self.output.as_ref() {
            display.surface.set(Some(sizes().pixels));
        }
        // Ray tracing likewise.
        display.set_rt_available(self.dev.rt_available());
        self.display = Some(display);
        self
    }

    /// Follows the display state's vsync (`vtm play`, `vsync` §3): the device was made presenting on the
    /// vertical blank exactly when `vsync`; a change of the advanced page's vsync row reconfigures its window's present
    /// mode before the next frame. Without it (test mode) the device keeps its present mode.
    pub fn with_vsync(mut self, vsync: bool) -> Presenter2d {
        self.vsync = Some(vsync);
        self
    }

    /// The present mode of the display state's vsync, when the presenter follows it ([`Presenter2d::with_vsync`]).
    fn follow_vsync(&mut self) {
        let (Some(now), Some(want)) = (self.vsync, self.display.as_ref().map(|d| d.vsync())) else {
            return;
        };
        if want != now {
            self.dev.set_vsync(want);
            log::info!(
                "{}",
                if want {
                    "presenting on the vertical blank (vsync on)"
                } else {
                    "presenting without vsync (render/optionFlags value 8)"
                }
            );
            self.vsync = Some(want);
        }
    }

    /// The back buffer at the game resolution of the display state. A device that cannot change its size keeps its
    /// own (logged once per change).
    fn follow_display(&mut self) {
        let Some(display) = self.display.as_ref() else {
            return;
        };
        if let Some(sizes) = self.output.as_ref() {
            let (w, h) = sizes().pixels;
            if w > 0 && h > 0 {
                display.surface.set(Some((w, h)));
            }
        }
        let want = display.output_size();
        let quality = display.frame_quality();
        self.dev.set_image_quality(quality);
        self.ui_hd_disabled = quality.disable_hd;
        if let Some((world, _)) = &mut self.world {
            world.set_hd_disabled(self.dev.as_mut(), quality.disable_hd, display.hd_paused());
            world.set_lightmap_quality(quality.lightmaps);
        }
        self.follow_anti_alias();
        self.follow_vsync();
        if want != self.dev.size() {
            match self.dev.resize(want.0, want.1) {
                Ok(()) => {
                    log::info!("game resolution {}x{}", want.0, want.1);
                    // The new back buffer starts black: clear it the way a mode change clears the screen.
                    self.clear();
                }
                Err(e) => {
                    log::error!("game resolution {}x{}: {e}", want.0, want.1);
                    if let Some(d) = &self.display {
                        let _ = d.set_size(self.dev.size());
                    }
                }
            }
        }
        // After the size: which DLSS steps count depends on it.
        self.follow_dlss();
        // After DLSS: ray tracing's targets are made at the scene's render size.
        self.follow_rt();
    }

    /// The ray-tracing step of the display state: a change (the advanced page, F9,
    /// `--rt`) is applied to the device before the frame is drawn; Off releases every ray-tracing resource. The
    /// device's state then goes back to the display state.
    fn follow_rt(&mut self) {
        let Some(step) = self.display.as_ref().map(|d| d.rt()) else {
            return;
        };
        if step != self.rt {
            let got = self.dev.set_rt(render::device::RayTracing::new(step));
            if got.step() != step {
                log::warn!(
                    "ray tracing {}: not available; {}",
                    render::device::RayTracing::new(step).label(),
                    got.label()
                );
            } else {
                log::info!("ray tracing {}", got.label());
            }
            self.rt = step;
            crate::bench::note("ray tracing", || self.dev.rt_mode().label().to_string());
            if self.dev.rt_mode().is_on() {
                crate::bench::note("samples", || "1".into());
            }
        }
        if let Some(d) = &self.display {
            d.set_rt_drawn(self.dev.rt_mode().step());
        }
    }

    /// The anti-aliasing step of the display state (engine addition): a change makes the device's scene targets and
    /// pipelines anew before the frame is drawn, as a resolution change does.
    fn follow_anti_alias(&mut self) {
        let Some(step) = self.display.as_ref().map(|d| d.anti_alias()) else {
            return;
        };
        if step == self.anti_alias {
            return;
        }
        let aa = render::device::AntiAlias::new(step);
        let samples = self.dev.set_anti_alias(aa);
        log::info!("anti-aliasing {} ({samples} samples)", aa.label());
        crate::bench::note("samples", || samples.to_string());
        self.anti_alias = step;
    }

    /// The DLSS step of the display state (engine extension, `dlss` §5): a change (the advanced page, F11,
    /// an output size that counts the step otherwise) makes the device's DLSS feature and targets anew before the frame
    /// is drawn. The device's state then goes back to the display state (rev 2 §7: the F11 line names it): the mode it
    /// draws with, Off when it could not make the one asked for (asked again only after another change).
    fn follow_dlss(&mut self) {
        let Some(step) = self.display.as_ref().map(|d| d.dlss()) else {
            return;
        };
        if step != self.dlss {
            let d = render::device::Dlss::new(step);
            match self.dev.set_dlss(d) {
                Some((w, h)) => log::info!("NVIDIA DLSS {} (render size {w}x{h})", d.label()),
                None if d.is_on() => log::warn!("NVIDIA DLSS {}: not available; off", d.label()),
                None => log::info!("NVIDIA DLSS off"),
            }
            self.dlss = step;
            crate::bench::note("dlss", || self.dev.dlss_mode().label().to_string());
            if self.dev.dlss_mode().is_on() {
                crate::bench::note("samples", || "1".into());
            }
        }
        if let Some(d) = &self.display {
            d.set_dlss_drawn(self.dev.dlss_mode().step);
        }
    }

    /// Follows the window's size: every presented frame resizes the device's output to `sizes()`, shows the game
    /// image centred in it at its own aspect ratio (black bars on the other sides) and maps the pointer over that
    /// image.
    pub fn with_output(mut self, sizes: Box<dyn Fn() -> WindowSizes>) -> Presenter2d {
        self.output = Some(sizes);
        self
    }

    /// The device output and the pointer mapping for the window's current size.
    fn follow_window(&mut self, ctx: &mut Ctx) {
        let Some(sizes) = self.output.as_ref().map(|f| f()) else {
            return;
        };
        let rect = vtm_platform::input::fit_rect(sizes.pixels, self.dev.size());
        self.dev.set_output(sizes.pixels, rect);
        self.out_rect = Some((sizes.pixels, rect));
        // The same rectangle in window coordinates.
        let sx = sizes.window.0 as f32 / sizes.pixels.0.max(1) as f32;
        let sy = sizes.window.1 as f32 / sizes.pixels.1.max(1) as f32;
        ctx.input.set_viewport(vtm_platform::input::Viewport {
            x: rect[0] as f32 * sx,
            y: rect[1] as f32 * sy,
            width: rect[2] as f32 * sx,
            height: rect[3] as f32 * sy,
        });
    }

    /// Adds the scene pass: the game publishes each frame's scene in `scene`; `data` gives the materials.
    pub fn with_world(mut self, scene: SharedScene, data: Option<GameData>) -> Presenter2d {
        self.world = Some((World3d::new(data), scene));
        self
    }

    /// Adds the character view of the menus: the menus publish it in `view` while a
    /// character screen shows one; drawn with the scene pass's materials (needs [`Self::with_world`]).
    pub fn with_menu_view(mut self, view: crate::scene3d::SharedMenuView) -> Presenter2d {
        self.menu_view = Some(view);
        self
    }

    /// Draws the world with the fast path: `vtm play` always, `vtm bench` / `vtm run` with
    /// `--path fast`; without it every request is the exact path's.
    pub fn with_fast_path(mut self, on: bool) -> Presenter2d {
        self.world = self.world.map(|(w, scene)| (w.with_fast_path(on), scene));
        self
    }

    /// Turns HD texture replacement on for the scene pass and, when the folder holds interface art, the 2D pass:
    /// `vtm play` only, when the game folder's `HD` holds PNG files.
    pub fn with_hd_textures(mut self, hd: Option<crate::hd::HdFolder>) -> Presenter2d {
        self.assets.hd = hd.clone().filter(crate::hd::HdFolder::has_ui);
        self.world = self.world.map(|(w, scene)| (w.with_hd(hd), scene));
        self
    }

    /// Composes the panes at the scale the output needs while HD interface art is shown, else at the original's one
    /// pixel per unit.
    fn follow_ui_scale(&mut self) {
        let scale = if self.assets.hd.is_some() && !self.ui_hd_disabled {
            crate::uihd::scale_for(self.dev.size())
        } else {
            1
        };
        let old = self.assets.scale;
        if scale == old {
            return;
        }
        self.assets.set_scale(scale);
        self.composed.clear();
        // Hidden elements that stay as drawn have only their last image.
        for img in self.last.values_mut().flat_map(HashMap::values_mut) {
            let format = match (scale, img.format) {
                (1, TexelFormat::X8R8G8B8) => TexelFormat::R5G6B5,
                (1, TexelFormat::A8R8G8B8) => TexelFormat::A1R5G5B5,
                (1, f) => f,
                (_, TexelFormat::R5G6B5) => TexelFormat::X8R8G8B8,
                (_, TexelFormat::A1R5G5B5) => TexelFormat::A8R8G8B8,
                (_, f) => f,
            };
            let mut conv = UiImage::new(format, img.width, img.height);
            let _ = copy_into(&mut conv, img, 0, 0, CopyMode::Replace);
            *img = crate::uihd::rescale(&conv, old, scale);
        }
    }

    fn clear(&mut self) {
        self.dev.clear(
            None,
            ClearFlags {
                target: true,
                zbuffer: true,
                stencil: false,
            },
            Argb::new(255, 0, 0, 0),
            1.0,
            0,
        );
    }

    /// The starting pixels of an element's image in this frame: its bitmap, its
    /// under-copy (flag `0x2`), or an image made at run time; `None` when it shows nothing of its own.
    fn element_base(
        &mut self,
        e: &ElementDraw,
        canvas_format: PixelFormat,
        under_copy: &dyn Fn() -> UiImage,
    ) -> Option<UiImage> {
        let scale = self.assets.scale;
        let (w, h) = (
            e.rect[2].max(0) as u32 * scale,
            e.rect[3].max(0) as u32 * scale,
        );
        if w == 0 || h == 0 {
            return None;
        }
        let text_kind = e.kind.is_text_box();
        Some(match &e.image {
            ImageRef::Bitmap(name) => self.assets.widget(name, canvas_format)?.clone(),
            ImageRef::Background => under_copy(),
            ImageRef::None if text_kind => {
                // Made at run time: ARGB1555 (ARGB8888 at an HD scale), reset to the fill word of `color` (0 without one: transparent).
                let mut img = UiImage::new(self.assets.generated_format(), w, h);
                let word = e.fill.map_or(0, |c| match scale {
                    1 => u32::from(fill_word16(c)),
                    _ => crate::uihd::fill_word(c),
                });
                reset(&mut img, Start::Fill(word)).ok()?;
                img
            }
            // A run-time picture needs an image to be drawn into (made at run time, transparent).
            ImageRef::None if !e.pictures.is_empty() => {
                let mut img = UiImage::new(self.assets.generated_format(), w, h);
                reset(&mut img, Start::Fill(0)).ok()?;
                img
            }
            ImageRef::None => return None,
        })
    }

    /// The image of one element in this frame, or `None` when it shows nothing of its own.
    fn element_image(
        &mut self,
        e: &ElementDraw,
        canvas_format: PixelFormat,
        under_copy: &dyn Fn() -> UiImage,
    ) -> Option<UiImage> {
        let scale = self.assets.scale;
        let (w, h) = (
            e.rect[2].max(0) as u32 * scale,
            e.rect[3].max(0) as u32 * scale,
        );
        if w == 0 || h == 0 {
            return None;
        }
        let mut img = self.element_base(e, canvas_format, under_copy)?;
        let text_kind = e.kind.is_text_box();
        // menus §5.8: the leftmost columns of a progress bar show the rightmost columns of its fill image.
        if let (Some(cols), Some(fill)) = (e.progress_columns, e.fill_image.as_ref()) {
            let cols = (cols * scale as i32).clamp(0, w as i32);
            if cols > 0
                && let Some(f) = self.assets.widget(fill, canvas_format)
            {
                let part = region(f, f.width as i32 - cols, 0, cols as u32, f.height);
                let _ = copy_into(&mut img, &part, 0, 0, CopyMode::Replace);
            }
        }
        // Pictures the game draws into the element (discipline and item icons; 2d §6 items 3 and 5), keyed.
        for pic in &e.pictures {
            if let Some(src) = self.assets.widget(&pic.image, canvas_format) {
                let (x, top) = (pic.x * scale as i32, pic.y * scale as i32);
                // `items` rev 13 §10: a cropped picture is the block at the image's lower-left corner (its
                // bottom rows and leftmost columns as displayed; image rows count from the bottom).
                match pic.crop {
                    Some((cw, ch)) => {
                        let block = region(
                            src,
                            0,
                            0,
                            (cw * scale).min(src.width),
                            (ch * scale).min(src.height),
                        );
                        let y = h as i32 - top - block.height as i32;
                        let _ = copy_into(&mut img, &block, x, y, CopyMode::Keyed);
                    }
                    None => {
                        let y = h as i32 - top - src.height as i32;
                        let _ = copy_into(&mut img, src, x, y, CopyMode::Keyed);
                    }
                }
            }
        }
        if text_kind && !e.rows.is_empty() {
            let font_name = e.font.clone().unwrap_or_else(|| DEFAULT_FONT.to_vec());
            if let Some(font) = self.assets.font(&font_name) {
                for row in &e.rows {
                    if scale != 1 {
                        let pen = (row.x, row.y);
                        crate::uihd::text(&mut img, &font, &row.text, pen, row.color, scale);
                        continue;
                    }
                    draw_text(
                        &mut img,
                        &font,
                        &row.text,
                        (row.x, row.y),
                        row.color,
                        &mut self.tables,
                    );
                }
            }
        }
        Some(img)
    }

    /// The canvases of a pane background built from its quads, positions and sizes in pixels.
    fn canvases_of(&mut self, quads: &[vtm_formats::nui::Quad]) -> Vec<Canvas> {
        let scale = self.assets.scale as i32;
        let at = |p: (i32, i32)| (p.0 * scale, p.1 * scale);
        let mut canvases: Vec<Canvas> = Vec::new();
        for q in quads {
            let img = match self.assets.texture(&q.texture) {
                Some(i) => i.clone(),
                None => continue,
            };
            canvases.push(Canvas::new(at(q.pos), at(q.size), img));
        }
        canvases
    }

    /// One pane as a layout draw into the kept `out`: its quads with the element images composed in. A
    /// pane whose inputs equal its last composition's ([`composes_alike`]) is not composed again: its images stand
    /// unchanged in the image store (performance phase 2d).
    fn pane_into(&mut self, p: &PaneDraw, out: &mut LayoutDraw) {
        let frame = self.ui_frame;
        let hit = match self.composed.get_mut(p.stem.as_str()) {
            Some(c) if composes_alike(&c.inputs, p) => {
                c.frame = frame;
                for &(id, _, _) in &c.images {
                    self.store.used.insert(id);
                }
                true
            }
            _ => false,
        };
        if !hit {
            let mut images = self
                .composed
                .get_mut(p.stem.as_str())
                .map(|c| std::mem::take(&mut c.images))
                .unwrap_or_default();
            images.clear();
            self.compose(p, &mut images);
            match self.composed.get_mut(p.stem.as_str()) {
                Some(c) => {
                    c.inputs.clone_from(p);
                    c.images = images;
                    c.frame = frame;
                }
                None => {
                    self.composed.insert(
                        p.stem.clone(),
                        Composed {
                            inputs: p.clone(),
                            images,
                            frame,
                        },
                    );
                }
            }
        }
        let alpha = component(f64::from(p.opacity) * 255.0);
        out.quads.clear();
        if let Some(c) = self.composed.get(p.stem.as_str()) {
            for &(id, pos, size) in &c.images {
                let scale = self.assets.scale;
                let tex = self.store.size(id);
                let tex = (tex.0 / scale, tex.1 / scale);
                if let Some(q) = UiQuad::layout(
                    id,
                    (p.pos.0 + pos.0) as f32,
                    (p.pos.1 + pos.1) as f32,
                    size.0,
                    size.1,
                    tex,
                    alpha,
                ) {
                    out.quads.push(q);
                }
            }
        }
        out.on_top = false;
        // `menus` rev 5 §3.2, `2d` §10.1: the subtitle pane is drawn with the shadow pass (O
        // `conv_scene` `scn_conv_440`); no other shipped layout has one.
        out.shadow = p.stem.eq_ignore_ascii_case(SUBTITLE_STEM);
    }

    /// Composes a pane: its canvases with the element images in, put into the image store; `images` gets
    /// each canvas's image, layout position and size, in quad order.
    fn compose(&mut self, p: &PaneDraw, images: &mut Vec<CanvasImage>) {
        self.compositions += 1;
        let scale = self.assets.scale as i32;
        let mut canvases = self.canvases_of(&p.quads);
        let format = canvases
            .first()
            .map_or(self.assets.generated_format(), |c| c.image.format);
        let pfmt = pixel_format(format);
        apply_patches(&mut canvases, format, &p.patches, scale);
        // The pane background as built: the source of the under-copies.
        let built = canvases.clone();
        for i in element_order(&p.elements) {
            let e = &p.elements[i];
            let rect = e.rect.map(|v| v * scale);
            let pos = (rect[0], rect[1]);
            let size = (rect[2].max(0) as u32, rect[3].max(0) as u32);
            // `party` rev 6 §6.3 "Soak pies": the five soak-slice elements are drawn later ones over earlier
            // ones with their transparent pixels showing what lies below (the pane's pie and the slices drawn
            // before), whatever their flags.
            let mode = if e.flags & 0x4 != 0 || e.kind == vtm_formats::nui::ElementKind::SoakSlice {
                CopyMode::Keyed
            } else {
                CopyMode::Replace
            };
            // A child is drawn into its parent's image, so what lies under it is the parent's image:
            // its under-copy (flag 0x2) is the pane background with the parent's starting pixels on it (O: the
            // portrait bars of `statusBarSP.nui`, children of `statusIndicators<k>` with flag 0x2, show the
            // indicator image's dark empty bar where they are not filled, `hud` §2.1; `m6/hud_probe`
            // `scn_p_h1_5`, `scn_p_f0`, `scn_p_m0`).
            let parent_base = match e.parent.filter(|&q| q < p.elements.len() && q != i) {
                Some(q) if !p.elements[q].hidden && e.image == ImageRef::Background => {
                    let pe = &p.elements[q];
                    let rect = pe.rect.map(|v| v * scale);
                    let ppos = (rect[0], rect[1]);
                    let psize = (rect[2].max(0) as u32, rect[3].max(0) as u32);
                    let pmode = if pe.flags & 0x4 != 0 {
                        CopyMode::Keyed
                    } else {
                        CopyMode::Replace
                    };
                    self.element_base(pe, pfmt, &|| under(&built, format, ppos, psize))
                        .map(|img| (img, ppos, pmode))
                }
                _ => None,
            };
            // `hud` §21.3 (V74): a shown map marker's other image is loaded when the marker is shown.
            for name in &e.preload {
                let _ = self.assets.widget(name, pfmt);
            }
            // `party` rev 11 §5.1: an element moved in from another pane keeps the under-copy of that
            // pane's background.
            let other = e.under.as_deref().map(|q| self.canvases_of(q));
            let source: &[Canvas] = other.as_deref().unwrap_or(&built);
            let under_copy = || {
                child_under_copy(
                    source,
                    format,
                    pos,
                    size,
                    parent_base.as_ref().map(|(i, p, m)| (i, *p, *m)),
                )
            };
            if e.hidden {
                // menus rev 12 §6.1: where a hidden element was, the pane shows its last image when it stays as
                // drawn (an element without a parent and without flag 0x8, and the children drawn into such an
                // image); nothing else: with flag 0x8 the background was put back at the hide (the canvases are
                // rebuilt from the pane background every frame, and putting it back again would wipe an element shown
                // at the same place, as the bars of the status bar, `hud` §2.1), and a hidden child is drawn
                // away by its parent's redraw, with or without the flag.
                if vtm_game::ui::draw::stays_drawn(&p.elements, i)
                    && let Some(img) = self.last.get(&p.stem).and_then(|l| l.get(&i))
                {
                    let _ = place(&mut canvases, pos, img, mode);
                }
                continue;
            }
            let Some(img) = self.element_image(e, pfmt, &under_copy) else {
                continue;
            };
            if let Err(err) = place(&mut canvases, pos, &img, mode) {
                log::warn!("{}: element {}: {err}", p.stem, e.name);
            }
            match self.last.get_mut(&p.stem) {
                Some(l) => {
                    l.insert(i, img);
                }
                None => {
                    self.last.insert(p.stem.clone(), HashMap::from([(i, img)]));
                }
            }
        }
        for (k, c) in canvases.into_iter().enumerate() {
            // Back to layout units for the quads.
            let (pos, size) = (
                (c.pos.0 / scale, c.pos.1 / scale),
                (c.size.0 / scale, c.size.1 / scale),
            );
            let mut slot = std::mem::take(&mut self.slot_name);
            slot.clear();
            let _ = write!(slot, "{}#{k}", p.stem);
            let id = self.store.put(&slot, c.image);
            self.slot_name = slot;
            images.push((id, pos, size));
        }
    }

    /// The screen messages of this frame into the kept `out`: strips built when a message first shows, the
    /// alpha evaluated once per frame at real time `now`.
    fn messages_into(&mut self, list: &[UiMessage], now: f64, out: &mut Vec<MessageDraw>) {
        // The last frame's messages; this frame's are built into the (empty) working list (performance phase 2d).
        std::mem::swap(&mut self.messages, &mut self.messages_old);
        self.messages.clear();
        for m in list {
            let start = now - m.age_ms;
            let start_key = start.round() as i64;
            if let Some(i) = self.messages_old.iter().position(|s| {
                s.key.0 == m.text
                    && s.key.1 == m.font
                    && s.key.2 == m.x
                    && s.key.3 == m.y
                    && s.key.4 == start_key
            }) {
                self.messages.push(self.messages_old.swap_remove(i));
                continue;
            }
            let key = (m.text.clone(), m.font.clone(), m.x, m.y, start_key);
            let Some(font) = self.assets.font(&m.font) else {
                continue;
            };
            // The creator's maximum number of lines sets the height; a message of height 0 or less draws nothing
            // but still lives until it expires.
            let size = message_size(&font, &m.text, m.max_lines);
            let mut lines: Vec<&[u8]> = vec![&m.text];
            lines.extend(m.more_lines.iter().map(Vec::as_slice));
            let img = message_image(
                &font,
                &lines,
                size,
                m.max_lines,
                UiMode::Bits16,
                &mut self.tables,
            );
            self.serial += 1;
            let serial = self.serial;
            let strips = img
                .map(|img| strip_images(&img))
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(k, (s, t))| (s, self.store.put(&format!("message{serial}#{k}"), t)))
                .collect();
            let timing = Timing {
                start_ms: start,
                end_ms: start + m.duration_ms,
                fade_in_ms: m.fade_in_ms,
                fade_out_ms: m.fade_out_ms,
                speed: m.speed,
            };
            let msg = ScreenMessage::new(
                serial,
                (f64::from(m.x), f64::from(m.y)),
                size,
                timing,
                strips,
            );
            self.messages.push(MessageState { key, msg });
        }
        // Messages no longer shown release their strips.
        for s in self.messages_old.drain(..) {
            for (_, id) in &s.msg.strips {
                self.store.images.remove(id);
                self.renderer.release(self.dev.as_mut(), *id);
            }
            self.store
                .slots
                .retain(|_, (id, _)| !s.msg.strips.iter().any(|(_, x)| x == id));
        }
        let mut n = 0;
        for s in &mut self.messages {
            s.msg.update_alpha(now);
            for (_, id) in &s.msg.strips {
                self.store.used.insert(*id);
            }
            let d = slot(out, n, MessageDraw::default);
            n += 1;
            d.serial = s.msg.serial;
            s.msg.quads_into(now, &mut d.quads);
        }
        out.truncate(n);
    }

    /// The cursor quad at the virtual position: the default pointer, or the image the game chose (the
    /// carried item's icon, the negative cursor; `items` §11) with its hot spot.
    fn cursor(&mut self, at: (f32, f32), image: Option<&CursorImage>) -> Option<UiQuad> {
        let scale = self.assets.scale;
        if let Some(c) = image
            && let Some(img) = self.assets.texture(&c.image)
        {
            let size = (img.width / scale, img.height / scale);
            // A carried icon's hot spot is measured from its cell-size block at the picture's lower-left corner.
            let below = c
                .block_height
                .map_or(0, |bh| size.1.saturating_sub(bh) as i32);
            let id = self.store.put_ref("cursor", img);
            return Some(cursor_quad(
                id,
                size,
                (c.hot.0, c.hot.1 + below),
                CursorPos::clamped(at.0 as i32, at.1 as i32),
            ));
        }
        let img = self.assets.texture(CURSOR)?;
        let size = (img.width / scale, img.height / scale);
        let id = self.store.put_ref("cursor", img);
        let hot = hot_spot_of("cursorDefault")
            .unwrap_or(HotSpot::TopLeft)
            .offset(size.0, size.1);
        Some(cursor_quad(
            id,
            size,
            hot,
            CursorPos::clamped(at.0 as i32, at.1 as i32),
        ))
    }

    /// The icon quads of the frame: each image on the texture
    /// path, its left `w` and bottom `h` texels shown at one texel per pixel, placed without the half-pixel shift,
    /// white diffuse with the icon's alpha.
    fn icons_into(&mut self, list: &[IconDraw], out: &mut Vec<UiQuad>) {
        out.clear();
        let scale = self.assets.scale;
        for (k, ic) in list.iter().enumerate() {
            let Some(img) = self.assets.texture(&ic.image) else {
                continue;
            };
            let tex = (img.width / scale, img.height / scale);
            let mut slot = std::mem::take(&mut self.slot_name);
            slot.clear();
            let _ = write!(slot, "icon#{k}");
            let id = self.store.put_ref(&slot, img);
            self.slot_name = slot;
            if let Some(q) = UiQuad::layout(
                id,
                ic.x as f32,
                (480 - ic.y - ic.h) as f32,
                ic.w,
                ic.h,
                tex,
                ic.alpha,
            ) {
                out.push(q.unshifted());
            }
        }
    }

    /// [`Self::draw_ui`] with the camera flash quad drawn after the UI
    /// and before the tint.
    fn draw_ui_overlays(
        &mut self,
        list: &DrawList,
        now: f64,
        flash: Option<[u8; 4]>,
        tint: Option<u8>,
    ) {
        self.follow_ui_scale();
        self.store.used.clear();
        self.ui_frame += 1;
        // The kept 2D draw list (performance phase 2d), filled in the order the fresh one was built in.
        let mut ql = std::mem::take(&mut self.quads);
        self.icons_into(&list.icons, &mut ql.icons);
        // `menus` rev 12 §6.1: a pane keeps its images while it is closed; opening it again forgets nothing.
        // `party` §5.1: while the advancement screen is open `statusBarSP` stays open, but the screen shows
        // `statusBarADV` in its place (O `advance` `scn_adv_open`: the head view shows through the portrait hole).
        let adv = list.panes.iter().any(|p| p.stem == "statusbaradv");
        let mut n = 0;
        for p in list.panes.iter().filter(|p| !(adv && is_hud_pane(&p.stem))) {
            let l = slot(&mut ql.layouts, n, LayoutDraw::default);
            n += 1;
            self.pane_into(p, l);
        }
        ql.layouts.truncate(n);
        self.messages_into(&list.messages, now, &mut ql.messages);
        // A hidden cursor is not drawn.
        ql.cursor = if list.cursor_shown {
            self.cursor(list.cursor, list.cursor_image.as_ref())
        } else {
            None
        };
        ql.flash = flash.map(|[a, r, g, b]| render::r2d::quad::FlashQuad {
            image: self.store.tint(),
            argb: render::device::Argb::new(a, r, g, b),
        });
        ql.tint = tint.map(|grey| TintQuad {
            image: self.store.tint(),
            grey,
        });
        ql.gamma = None;
        // `mp screens` §4.3: the character view goes between the character screen's layout and what is drawn
        // after it (a message box, the cursor): the UI pass is drawn in two parts around it.
        let split = if self.view_in_menus
            && self
                .menu_view
                .as_ref()
                .is_some_and(|v| v.borrow().is_some())
        {
            list.panes
                .iter()
                .filter(|p| !(adv && is_hud_pane(&p.stem)))
                .enumerate()
                .filter(|(_, p)| p.stem == "mpplayerselect" || p.stem == "mpplayercreate")
                .map(|(i, _)| i + 1)
                .last()
        } else {
            None
        };
        if let Some(k) = split {
            let rest = ql.layouts.split_off(k);
            let first = render::r2d::frame::DrawList {
                layouts: std::mem::take(&mut ql.layouts),
                ..Default::default()
            };
            if let Err(e) = self
                .renderer
                .render(self.dev.as_mut(), &first, &self.store.images)
            {
                log::error!("2D pass: {e}");
            }
            if let (Some(slot), Some((w3d, _))) = (&self.menu_view, self.world.as_mut())
                && let Some(v) = slot.borrow_mut().as_mut()
            {
                w3d.render_menu_view(self.dev.as_mut(), v);
            }
            ql.layouts = rest;
            if let Err(e) = self
                .renderer
                .render(self.dev.as_mut(), &ql, &self.store.images)
            {
                log::error!("2D pass: {e}");
            }
            let mut all = first.layouts;
            all.append(&mut ql.layouts);
            ql.layouts = all;
        } else if let Err(e) = self
            .renderer
            .render(self.dev.as_mut(), &ql, &self.store.images)
        {
            log::error!("2D pass: {e}");
        }
        self.quads = ql;
        // Images of panes no longer shown are released, with their compositions.
        let frame = self.ui_frame;
        self.composed.retain(|_, c| c.frame == frame);
        if self
            .store
            .images
            .keys()
            .any(|id| !self.store.used.contains(id))
        {
            let unused: Vec<ImageId> = self
                .store
                .images
                .keys()
                .copied()
                .filter(|id| !self.store.used.contains(id))
                .collect();
            for id in unused {
                self.store.images.remove(&id);
                self.store.slots.retain(|_, (x, _)| *x != id);
                self.renderer.release(self.dev.as_mut(), id);
            }
        }
    }

    /// Shows the full-screen video picture (640 × 480, bytes B, G, R, 0, rows top first), centred unscaled in a
    /// larger output (implementation-defined placement, startup_loop §4).
    fn draw_picture(&mut self, picture: &[u8]) {
        let (w, h) = self.dev.size();
        if w < PICTURE.0 || h < PICTURE.1 || picture.len() < (PICTURE.0 * PICTURE.1 * 4) as usize {
            return;
        }
        let rect = Rect {
            x: (w - PICTURE.0) / 2,
            y: (h - PICTURE.1) / 2,
            w: PICTURE.0,
            h: PICTURE.1,
        };
        if let Err(e) = self.dev.write_back_buffer(rect, picture) {
            log::error!("video picture: {e}");
        }
    }
}

impl Presenter for Presenter2d {
    fn captures(&self) -> bool {
        true
    }

    fn present(
        &mut self,
        ctx: &mut Ctx,
        picture: Option<&[u8]>,
        want_capture: bool,
    ) -> Option<Capture> {
        self.follow_display();
        self.follow_window(ctx);
        let entering = self.last_mode != Some(ctx.mode);
        match picture {
            Some(p) => {
                if entering {
                    self.clear();
                }
                self.draw_picture(p);
            }
            None => {
                if self.last_mode == Some(Mode::Video) || self.last_mode.is_none() {
                    self.clear();
                }
                // The draw list is read in its slot, not copied (performance phase 2d).
                let draw = Rc::clone(&self.draw);
                let list = draw.borrow();
                // The scene pass of a frame that shows the world, then the UI (step 9)
                // and the camera's flash and fade (camera §9.3; filters are not drawn: their material is not
                // established).
                let mut tint = None;
                let mut flash = None;
                if matches!(ctx.mode, Mode::Game | Mode::Covered)
                    && let Some((w3d, scene)) = self.world.as_mut()
                    && let Some(frame) = scene.borrow_mut().as_mut()
                {
                    let hud = list
                        .as_ref()
                        .is_some_and(|l| l.panes.iter().any(|p| is_hud_pane(&p.stem)));
                    {
                        let _render = render::perf::scope(render::perf::Step::SceneRender);
                        w3d.render(self.dev.as_mut(), frame, hud);
                    }
                    tint = frame.overlays.iter().find_map(|q| match q {
                        vtm_game::camera::OverlayQuad::Fade { grey } => Some(*grey),
                        _ => None,
                    });
                    flash = frame.overlays.iter().find_map(|q| match q {
                        vtm_game::camera::OverlayQuad::Flash { argb } => Some(*argb),
                        _ => None,
                    });
                }
                // `mp screens` §4.3: the character view over the character screen's art, under the panes and
                // dialogs opened after it (O `mp_screens_640x480`: a message box covers the model).
                self.view_in_menus = ctx.mode == Mode::Menu;
                if let Some(list) = list.as_ref() {
                    let _ui = render::perf::scope(render::perf::Step::Ui);
                    self.draw_ui_overlays(list, ctx.clock.real_ms() as f64, flash, tint);
                }
            }
        }
        self.last_mode = Some(ctx.mode);
        let capture = if want_capture {
            match self.dev.read_back_buffer() {
                Ok(img) => Some(Capture {
                    width: img.width,
                    height: img.height,
                    rgb: img.rgb,
                }),
                Err(e) => {
                    log::error!("shot: {e}");
                    None
                }
            }
        } else {
            None
        };
        // The overlay is drawn by the window's output pass only, after the shot was read.
        self.follow_perf_hud(ctx);
        if let Err(e) = self.dev.present() {
            log::error!("present: {e}");
        }
        capture
    }
}

/// The shared draw list slot.
pub fn shared_draw() -> SharedDraw {
    Rc::new(RefCell::new(None))
}
