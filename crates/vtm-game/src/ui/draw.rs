//! The neutral description of what the UI shows in a frame, for the 2D pass. It names
//! images and texts; composition, fill words, fonts on screen and the message alpha law are `2d`'s.

use std::cell::RefCell;
use std::ops::Range;

use vtm_formats::nui::{BackgroundPatch, ElementKind, Quad};

use super::host::UiHost;
use super::pane::{ButtonState, Elem, FLAG_BACKDROP, FLAG_RESTORE_HIDDEN, Pane, Picture};
use super::text::{Edit, Span, TB_BOTTOM, TB_CENTRE};
use super::{ScreenMessage, Ui};

/// Which image an element shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageRef {
    /// Nothing of its own (a run-time image filled with the element's `color` fill word, or transparent).
    None,
    /// A bitmap by its request name.
    Bitmap(Vec<u8>),
    /// The under-copy of the pane background (flag `0x2`, §6.1).
    Background,
}

/// One text row of a text box, list or edit field: element-local pen position of the row's bottom left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextRow {
    pub text: Vec<u8>,
    pub color: [u8; 3],
    pub x: i32,
    pub y: i32,
}

/// One element.
#[derive(Clone, Debug, PartialEq)]
pub struct ElementDraw {
    pub name: String,
    pub kind: ElementKind,
    /// The index of the parent element (a child is copied into its parent's image after it, `2d` §6 item 3; the
    /// slider of a scroll bar is the bar's child, §5.6).
    pub parent: Option<usize>,
    /// Pane-local rectangle (origin bottom left, y up): x, y, w, h.
    pub rect: [i32; 4],
    pub flags: u32,
    /// Hidden elements are not drawn; `restore_when_hidden` says whether the background is put back (flag `0x8`)
    /// or the last image stays.
    pub hidden: bool,
    pub restore_when_hidden: bool,
    pub image: ImageRef,
    /// The `color` numbers as written (opacity, red, green, blue; §6.3) of an element whose image is made at run
    /// time: its fill word source. All zero without a `color` attribute (the image stays transparent).
    pub fill: Option<[u8; 4]>,
    /// The font of the text rows (request name).
    pub font: Option<Vec<u8>>,
    pub rows: Vec<TextRow>,
    /// The flash overlay image while its on phase shows.
    pub flash: Option<Vec<u8>>,
    /// Columns of a progress bar's fill.
    pub progress_columns: Option<i32>,
    /// A progress bar's `fillbitmap` (request name): its rightmost columns fill the bar.
    pub fill_image: Option<Vec<u8>>,
    /// Pictures drawn into the element after its own image, keyed, in order ([`Picture`]).
    pub pictures: Vec<Picture>,
    /// The background quads of another pane that the element's under-copy (flag `0x2`) is taken from, `None` for
    /// the pane's own background: the status bar's message box drawn on the advancement screen keeps the copy it
    /// took in the status bar.
    pub under: Option<Vec<Quad>>,
    /// The other images of an image array, loaded with the element (`hud` §21.3: a shown map marker gets its
    /// two images when it is shown, V74), by request name.
    pub preload: Vec<Vec<u8>>,
}

/// An icon drawn as a quad of its own before every other UI quad: the
/// active-effect icons of the status bar.
#[derive(Clone, Debug, PartialEq)]
pub struct IconDraw {
    /// The image by request name (`ui/Icons`).
    pub image: Vec<u8>,
    /// Virtual-screen top-left corner (y down).
    pub x: i32,
    pub y: i32,
    /// Shown size (the image's left `w` texel columns and bottom `h` rows).
    pub w: i32,
    pub h: i32,
    /// Diffuse alpha (white).
    pub alpha: u8,
}

/// The current cursor image when it is not the default pointer (`items` §11: the carried item's icon with
/// its hot spot at the centre, or the negative cursor).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorImage {
    pub image: Vec<u8>,
    /// Hot spot in image pixels from the top-left corner.
    pub hot: (i32, i32),
    /// For a carried item's icon: the height of its cell-size block, which stands at the picture's lower-left corner;
    /// the hot spot is then measured from that block's top-left corner, so the icon is
    /// drawn where the drop rule places it. `None`: from the picture's top-left corner.
    pub block_height: Option<u32>,
}

/// One pane, with its elements in file order.
#[derive(Clone, Debug, PartialEq)]
pub struct PaneDraw {
    pub file: String,
    pub stem: String,
    pub pos: (i32, i32),
    pub opacity: f32,
    /// The background quads (drawn in reverse file order, `nui` §5).
    pub quads: Vec<Quad>,
    /// Pieces of the background art copied over it before any element (engine additions, [`BackgroundPatch`]).
    pub patches: Vec<BackgroundPatch>,
    pub elements: Vec<ElementDraw>,
}

/// A timed text message with its current state.
pub type MessageDraw = ScreenMessage;

/// Everything the UI shows, bottom to top: panes, then the timed messages, then the cursor.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawList {
    pub panes: Vec<PaneDraw>,
    pub messages: Vec<MessageDraw>,
    /// Cursor position in the virtual screen (origin top left, y down).
    pub cursor: (f32, f32),
    /// The cursor image, `None` for the default pointer.
    pub cursor_image: Option<CursorImage>,
    /// The cursor is drawn (`Ui::set_cursor_shown`; a hidden cursor is not drawn, `2d` §10.2).
    pub cursor_shown: bool,
    /// Icons drawn before the panes ([`IconDraw`]).
    pub icons: Vec<IconDraw>,
}

/// The filled columns of a progress bar `width` columns wide: trunc(value / (max − min) × width),
/// from the values as the game set them (`hud` rev 16 §29 "Fill": the feeding bar's trunc(B / P × 107)).
pub fn progress_columns((value, min, max): (f64, f64, f64), width: i32) -> i32 {
    if max == min {
        0
    } else {
        (value / (max - min) * f64::from(width)) as i32
    }
}

/// Whether hidden element `i` still shows its last image (`menus` rev 12 §6.1 "Hidden elements and a pane that
/// opens again"): an element without a parent keeps it unless flag `0x8` put the background back; a child is drawn
/// into its parent's image, so it keeps it only while that parent's image itself stays as drawn (a hidden parent
/// that keeps its last image); a child of a parent that is redrawn is drawn away, with or without the flag.
pub fn stays_drawn(elements: &[ElementDraw], i: usize) -> bool {
    let e = &elements[i];
    if !e.hidden {
        return false;
    }
    match e.parent.filter(|&p| p < elements.len() && p != i) {
        None => !e.restore_when_hidden,
        Some(p) => elements[p].hidden && stays_drawn(elements, p),
    }
}

/// Receiver of the draw list (the 2D pass).
pub trait UiPresenter {
    fn present(&mut self, list: &DrawList);
}

/// Where each state image of an element comes from: `bitmap` (its own image), `background`
/// (the flag `0x2` under-copy), `normal` / `unchecked` (the fallback to the base image) or `none`. Buttons list
/// normal, rollover, depressed, greyed; check boxes unchecked, checked; other kinds one entry with an empty state.
pub fn image_sources(el: &Elem) -> Vec<(&'static str, &'static str)> {
    let d = &el.def;
    let base = if d.bitmap.is_some() {
        "bitmap"
    } else if d.flags & FLAG_BACKDROP != 0 {
        "background"
    } else {
        "none"
    };
    let or =
        |b: &Option<Vec<u8>>, fallback: &'static str| if b.is_some() { "bitmap" } else { fallback };
    match d.kind {
        ElementKind::Button => vec![
            ("normal", base),
            ("rollover", or(&d.rollover, "normal")),
            ("depressed", or(&d.depressed, "normal")),
            ("greyed", or(&d.greyed, "normal")),
        ],
        ElementKind::CheckBox => vec![
            ("unchecked", base),
            ("checked", or(&d.checked_bitmap, "unchecked")),
        ],
        _ => vec![("", base)],
    }
}

/// The image an element shows, borrowed from its definition ([`ImageRef`] without the copy of a name).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageSrc<'a> {
    None,
    Bitmap(&'a [u8]),
    Background,
}

fn image_of<'a>(p: &'a Pane, e: usize) -> ImageSrc<'a> {
    let el = &p.elems[e];
    let d = &el.def;
    let base = || {
        if let Some(b) = &d.bitmap {
            ImageSrc::Bitmap(b)
        } else if d.flags & FLAG_BACKDROP != 0 {
            ImageSrc::Background
        } else {
            ImageSrc::None
        }
    };
    let or_base = |b: &'a Option<Vec<u8>>| b.as_deref().map_or_else(base, ImageSrc::Bitmap);
    match d.kind {
        ElementKind::Button => match el.button {
            ButtonState::Normal => base(),
            ButtonState::Rollover => or_base(&d.rollover),
            ButtonState::Depressed => or_base(&d.depressed),
            ButtonState::Greyed => or_base(&d.greyed),
        },
        ElementKind::CheckBox if el.checked => or_base(&d.checked_bitmap),
        ElementKind::ImageArray => d
            .images
            .get(el.image)
            .and_then(|b| b.as_deref())
            .map_or_else(base, ImageSrc::Bitmap),
        _ => base(),
    }
}

/// Sets `dst` to the image `src` names, keeping its name list when it names a bitmap already.
fn set_image(dst: &mut ImageRef, src: ImageSrc<'_>) {
    match (dst, src) {
        (ImageRef::Bitmap(d), ImageSrc::Bitmap(b)) => set_bytes(d, b),
        (d, ImageSrc::Bitmap(b)) => *d = ImageRef::Bitmap(b.to_vec()),
        (d, ImageSrc::Background) => *d = ImageRef::Background,
        (d, ImageSrc::None) => *d = ImageRef::None,
    }
}

/// Sets a list of bytes to `src`, in its own storage (performance phase 2d: the draw list is kept from frame to frame,
/// an unchanged part is not allocated again).
fn set_bytes(dst: &mut Vec<u8>, src: &[u8]) {
    if dst.as_slice() != src {
        dst.clear();
        dst.extend_from_slice(src);
    }
}

/// [`set_bytes`] for an optional name.
fn set_opt_bytes(dst: &mut Option<Vec<u8>>, src: Option<&[u8]>) {
    match (dst.as_mut(), src) {
        (Some(d), Some(s)) => set_bytes(d, s),
        (None, None) => {}
        (_, s) => *dst = s.map(<[u8]>::to_vec),
    }
}

/// Sets `dst` to `src` when they differ (kept lists, as [`set_bytes`]).
fn set<T: PartialEq + Clone>(dst: &mut T, src: &T) {
    if dst != src {
        dst.clone_from(src);
    }
}

/// Entry `i` of a kept list, made with `blank` when the list is that short (`i` is at most its length).
fn slot<T>(list: &mut Vec<T>, i: usize, blank: impl FnOnce() -> T) -> &mut T {
    if i == list.len() {
        list.push(blank());
    }
    &mut list[i]
}

fn blank_row() -> TextRow {
    TextRow {
        text: Vec::new(),
        color: [0; 3],
        x: 0,
        y: 0,
    }
}

/// Sets row `n` of a kept row list.
fn put_row(out: &mut Vec<TextRow>, n: usize, text: &[u8], color: [u8; 3], x: i32, y: i32) {
    let r = slot(out, n, blank_row);
    set_bytes(&mut r.text, text);
    r.color = color;
    r.x = x;
    r.y = y;
}

thread_local! {
    /// The working lists of the text layout of [`rows_into`] (performance phase 2d).
    static LAYOUT: RefCell<(Vec<Span>, Vec<Range<usize>>)> = const { RefCell::new((Vec::new(), Vec::new())) };
}

/// The text rows of element `e` of pane `p`, into the kept list `out`.
fn rows_into<H: UiHost>(ui: &Ui<H>, p: &Pane, e: usize, out: &mut Vec<TextRow>) {
    let el = &p.elems[e];
    let m = &el.metrics;
    let size = m.size();
    let centre = el.def.textbox_flags & TB_CENTRE != 0;
    let width = el.def.size.0;
    if el.def.kind == ElementKind::Edit {
        let focused = p.focus == Some(e);
        let on = focused && (ui.game_ms / 500).is_multiple_of(2);
        let x = el.edit.row_x(width, centre, m) as i32;
        // §5.7 "Vertical placement": the row centred in the field, whatever the text
        // and the cursor phase.
        let y = Edit::row_y(el.def.size.1, m);
        let r = slot(out, 0, blank_row);
        let shown = el.edit.shown();
        if r.text.as_slice() != &*shown || on {
            r.text.clear();
            r.text.extend_from_slice(&shown);
            if on {
                r.text.push(b'|');
            }
        }
        r.color = p.text_color(e);
        r.x = x;
        r.y = y;
        out.truncate(1);
        return;
    }
    let g = el.geom();
    let (sel, cur) = p.list_colors(e);
    let mut n = 0;
    LAYOUT.with(|l| {
        let (spans, ranges) = &mut *l.borrow_mut();
        el.text.layout_into(g, m, spans, ranges);
        for (i, pl) in spans.iter().enumerate() {
            if !el.text.is_drawn_at(pl.y, pl.height, g) {
                continue;
            }
            let line = &el.text.lines[i];
            let color = if el.def.kind == ElementKind::TextListBox && el.text.selected == Some(i) {
                sel
            } else if el.def.kind == ElementKind::TextListBox && el.text.hover_line == Some(i) {
                cur
            } else {
                line.color
            };
            let rows = &ranges[pl.rows.clone()];
            let count = rows.len() as i32;
            for (k, r) in rows.iter().enumerate() {
                let row = &line.text[r.clone()];
                let x = if centre {
                    ((i64::from(width) - m.width(row)) / 2) as i32
                } else {
                    0
                };
                let y = pl.y + el.text.scroll + (count - 1 - k as i32) * size;
                if g.flags & TB_BOTTOM == 0 && (y >= g.height || y + size <= 0) {
                    continue;
                }
                put_row(out, n, row, color, x, y);
                n += 1;
            }
        }
    });
    out.truncate(n);
}

/// The advancement screen's layout stem.
pub(super) const ADVANCEMENT_BAR: &str = "statusbaradv";
/// The status bar's message box elements the advancement screen takes over while it is open (`party` rev 11
/// §5.1 "Message box"), in the status bar's element order (the slider first: the topmost under the cursor).
pub(super) const MOVED_MESSAGE_BOX: [&str; 3] = ["sbscrollslider", "sbscrollbar", "sbtextbox"];

/// An element draw with nothing in it (filled by [`element_into`]).
fn blank_element() -> ElementDraw {
    ElementDraw {
        name: String::new(),
        kind: ElementKind::Static,
        parent: None,
        rect: [0; 4],
        flags: 0,
        hidden: false,
        restore_when_hidden: false,
        image: ImageRef::None,
        fill: None,
        font: None,
        rows: Vec::new(),
        flash: None,
        progress_columns: None,
        fill_image: None,
        pictures: Vec::new(),
        under: None,
        preload: Vec::new(),
    }
}

/// The draw of element `e` of pane `p` into the kept draw `out` (every field set); `under`: the background quads of
/// another pane its under-copy is taken from.
fn element_into<H: UiHost>(
    ui: &Ui<H>,
    p: &Pane,
    e: usize,
    under: Option<&[Quad]>,
    out: &mut ElementDraw,
) {
    let el = &p.elems[e];
    let d = &el.def;
    let text_kind = d.kind.is_text_box();
    let ElementDraw {
        name,
        kind,
        parent,
        rect,
        flags,
        hidden,
        restore_when_hidden,
        image,
        fill,
        font,
        rows,
        flash,
        progress_columns: columns,
        fill_image,
        pictures,
        under: under_quads,
        preload,
    } = out;
    name.clone_from(&el.name);
    *kind = d.kind;
    *parent = el.parent;
    *rect = [el.pos.0, el.pos.1, d.size.0, d.size.1];
    *flags = d.flags;
    *hidden = p.is_hidden(e);
    *restore_when_hidden = d.flags & FLAG_RESTORE_HIDDEN != 0;
    set_image(image, image_of(p, e));
    *fill = (text_kind && d.bitmap.is_none() && d.flags & FLAG_BACKDROP == 0).then_some(d.color);
    set_opt_bytes(font, if text_kind { d.font.as_deref() } else { None });
    if text_kind {
        rows_into(ui, p, e, rows);
    } else {
        rows.clear();
    }
    set_opt_bytes(
        flash,
        if el.flash_on {
            d.flash.as_deref()
        } else {
            None
        },
    );
    *columns =
        (d.kind == ElementKind::ProgressBar).then(|| progress_columns(el.progress, d.size.0));
    set_opt_bytes(
        fill_image,
        if d.kind == ElementKind::ProgressBar {
            d.fill_bitmap.as_deref()
        } else {
            None
        },
    );
    set(pictures, &el.pictures);
    match (under_quads.as_mut(), under) {
        (Some(u), Some(q)) => {
            if u.as_slice() != q {
                *u = q.to_vec();
            }
        }
        (None, None) => {}
        (_, q) => *under_quads = q.map(<[Quad]>::to_vec),
    }
    let mut n = 0;
    if el.preload && d.kind == ElementKind::ImageArray && !p.is_hidden(e) {
        let others = d
            .images
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != el.image)
            .filter_map(|(_, b)| b.as_deref());
        for b in others {
            set_bytes(slot(preload, n, Vec::new), b);
            n += 1;
        }
    }
    preload.truncate(n);
}

fn blank_pane() -> PaneDraw {
    PaneDraw {
        file: String::new(),
        stem: String::new(),
        pos: (0, 0),
        opacity: 0.0,
        quads: Vec::new(),
        patches: Vec::new(),
        elements: Vec::new(),
    }
}

/// An empty draw list (filled by [`build_into`]).
pub fn blank_list() -> DrawList {
    DrawList {
        panes: Vec::new(),
        messages: Vec::new(),
        cursor: (0.0, 0.0),
        cursor_image: None,
        cursor_shown: false,
        icons: Vec::new(),
    }
}

pub(super) fn build<H: UiHost>(ui: &Ui<H>) -> DrawList {
    let mut out = blank_list();
    build_into(ui, &mut out);
    out
}

/// The draw list of the frame into the kept list `out` (performance phase 2d: the panes, elements, rows, names and
/// messages of the last frame's list are reused; a part that did not change is not copied again). The result equals
/// a fresh [`build`].
pub(super) fn build_into<H: UiHost>(ui: &Ui<H>, out: &mut DrawList) {
    let mut np = 0;
    for id in ui.shown_ids() {
        let p = ui.pane_ref(id);
        let pd = slot(&mut out.panes, np, blank_pane);
        np += 1;
        pd.file.clone_from(&p.file);
        pd.stem.clone_from(&p.stem);
        pd.pos = p.pos;
        pd.opacity = p.opacity;
        set(&mut pd.quads, &p.quads);
        set(&mut pd.patches, &p.patches);
        let mut ne = 0;
        for e in 0..p.elems.len() {
            element_into(ui, p, e, None, slot(&mut pd.elements, ne, blank_element));
            ne += 1;
        }
        // `party` rev 11 §5.1 "Message box": while the advancement screen is open, the status bar's
        // message box and its scroll bar (with its slider) are elements of the screen, at the same layout places (both
        // layouts lie at `pos=0,0`), drawn into its images over its art with all their lines; the status bar stays open
        // on the covered layer without them. The box keeps the under-copy it took in the status bar, and the box and
        // its scroll bar take the hover on the screen ([`super::Ui::moved_box_hover`]; VERIFICATION Q461).
        if p.stem == ADVANCEMENT_BAR
            && let Some(sb) = ui.find_open(ui.status_bar_stem())
        {
            let sbp = ui.pane_ref(sb);
            let mut moved = [0usize; MOVED_MESSAGE_BOX.len()];
            let mut nm = 0;
            for name in MOVED_MESSAGE_BOX {
                if let Some(e) = sbp.find(name) {
                    moved[nm] = e;
                    nm += 1;
                }
            }
            let moved = &moved[..nm];
            let base = ne;
            for &e in moved {
                let d = slot(&mut pd.elements, ne, blank_element);
                ne += 1;
                element_into(ui, sbp, e, Some(&sbp.quads), d);
                // The parent (the slider's scroll bar) by its place among the moved elements; the box keeps the
                // under-copy it took in the status bar (VERIFICATION Q461 answered by `party` rev 11 §5.1).
                d.parent = d
                    .parent
                    .and_then(|q| moved.iter().position(|&m| m == q))
                    .map(|i| base + i);
            }
        }
        pd.elements.truncate(ne);
    }
    out.panes.truncate(np);
    let mut nm = 0;
    for m in &ui.messages {
        message_into(slot(&mut out.messages, nm, blank_message), m);
        nm += 1;
    }
    out.messages.truncate(nm);
    out.cursor = ui.cursor;
    set(&mut out.cursor_image, &ui.cursor_image);
    out.cursor_shown = ui.cursor_shown();
    let mut ni = 0;
    for ic in &ui.icons {
        let d = slot(&mut out.icons, ni, || IconDraw {
            image: Vec::new(),
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            alpha: 0,
        });
        ni += 1;
        let IconDraw {
            image,
            x,
            y,
            w,
            h,
            alpha,
        } = ic;
        set_bytes(&mut d.image, image);
        (d.x, d.y, d.w, d.h, d.alpha) = (*x, *y, *w, *h, *alpha);
    }
    out.icons.truncate(ni);
}

fn blank_message() -> ScreenMessage {
    ScreenMessage {
        text: Vec::new(),
        font: Vec::new(),
        x: 0,
        y: 0,
        duration_ms: 0.0,
        fade_in_ms: 0.0,
        fade_out_ms: 0.0,
        speed: 0.0,
        max_lines: 0,
        age_ms: 0.0,
        more_lines: Vec::new(),
    }
}

/// A screen message into a kept one (its texts in their own storage).
fn message_into(d: &mut ScreenMessage, src: &ScreenMessage) {
    let ScreenMessage {
        text,
        font,
        x,
        y,
        duration_ms,
        fade_in_ms,
        fade_out_ms,
        speed,
        max_lines,
        age_ms,
        more_lines,
    } = src;
    set_bytes(&mut d.text, text);
    set_bytes(&mut d.font, font);
    d.more_lines.clone_from(more_lines);
    (d.x, d.y, d.max_lines) = (*x, *y, *max_lines);
    (
        d.duration_ms,
        d.fade_in_ms,
        d.fade_out_ms,
        d.speed,
        d.age_ms,
    ) = (*duration_ms, *fade_in_ms, *fade_out_ms, *speed, *age_ms);
}
