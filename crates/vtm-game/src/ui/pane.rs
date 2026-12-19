//! A pane built from a layout: its elements with their run-time state, the hover precedence of
//! §3.3, the hit rules of §3.1 and the scroll-bar arithmetic of §5.6.

use std::collections::HashMap;

use vtm_formats::nui::{self, ElementKind};

use super::text::{BoxGeom, Edit, Metrics, TextBox};

/// Element flag: backdrop.
pub const FLAG_BACKDROP: u32 = 0x2;
/// Element flag: transparent.
pub const FLAG_TRANSPARENT: u32 = 0x4;
/// Element flag: restore the background when hidden.
pub const FLAG_RESTORE_HIDDEN: u32 = 0x8;

/// The state of a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonState {
    Normal,
    Rollover,
    Depressed,
    Greyed,
}

/// A rectangle (pane-local, origin bottom left, y up): position and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    /// The inclusive containment of §3.1: x ≤ lx ≤ x + w and y ≤ ly ≤ y + h.
    pub fn contains(&self, lx: i32, ly: i32) -> bool {
        self.x <= lx && lx <= self.x + self.w && self.y <= ly && ly <= self.y + self.h
    }
}

/// A scroll bar's value.
#[derive(Clone, Debug)]
pub struct Bar {
    pub min: i32,
    pub max: i32,
    pub value: i32,
    /// The slider element (a child of the bar).
    pub slider: Option<usize>,
    /// The text box whose `vscrollbar` is this bar.
    pub linked: Option<usize>,
    /// The slider offset while it is dragged (moved by the cursor, clamped to the bar).
    pub drag: Option<f64>,
}

impl Default for Bar {
    fn default() -> Self {
        Bar {
            min: 0,
            max: 100,
            value: 0,
            slider: None,
            linked: None,
            drag: None,
        }
    }
}

/// One element of a pane.
#[derive(Clone)]
pub struct Elem {
    pub def: nui::Element,
    /// Lowercased name.
    pub name: String,
    /// The parent: the `parent` element, or the scroll bar of a slider.
    pub parent: Option<usize>,
    /// Children in file order.
    pub children: Vec<usize>,
    pub hidden: bool,
    pub disabled: bool,
    pub button: ButtonState,
    pub checked: bool,
    pub text: TextBox,
    pub metrics: Metrics,
    pub edit: Edit,
    pub bar: Bar,
    /// Current position (a slider moves with its bar's value).
    pub pos: (i32, i32),
    /// The image of an image array.
    pub image: usize,
    /// Value, min, max of a progress bar, as the game sets them (not rounded).
    pub progress: (f64, f64, f64),
    /// The flash image is on.
    pub flash_on: bool,
    /// Pictures the game draws into the element over its own image (a discipline's icon in a slot, item icons in an
    /// icon grid, a clan or tab icon; `hud` §4.1, `items` §11, `party` §5.2, §6.3).
    pub pictures: Vec<Picture>,
    /// An image array whose images are all loaded while it is shown, not only the one it shows (a shown city-map
    /// marker gets its two images, `hud` §21.3; V74).
    pub preload: bool,
}

/// A picture drawn into an element: an image by request name, its top-left corner (x, y) pixels right of and below
/// the element's top-left corner, copied keyed (`2d` §6 items 3 and 5: the element's image is reset first, then
/// drawn into).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub image: Vec<u8>,
    pub x: i32,
    pub y: i32,
    /// Only the block of this width and height at the image's lower-left corner (as displayed) is drawn, its top-left
    /// at (x, y); `None`: the whole image.
    pub crop: Option<(u32, u32)>,
}

impl Elem {
    pub fn kind(&self) -> ElementKind {
        self.def.kind
    }

    pub fn rect(&self) -> Rect {
        Rect {
            x: self.pos.0,
            y: self.pos.1,
            w: self.def.size.0,
            h: self.def.size.1,
        }
    }

    /// The text geometry of a text box kind.
    pub fn geom(&self) -> BoxGeom {
        BoxGeom {
            width: self.def.size.0,
            height: self.def.size.1,
            flags: self.def.textbox_flags,
            spacing: self.def.item_spacing,
            max_items: self.def.max_items,
        }
    }

    /// Whether a scroll bar is stepped (`quanta` > 0).
    pub fn stepped(&self) -> bool {
        self.def.kind == ElementKind::ScrollBar && self.def.quanta > 0
    }

    /// Whether the key `k` was given on the element's line.
    pub fn has_key(&self, k: &[u8]) -> bool {
        self.def.keys.iter().any(|u| u.key == k)
    }
}

/// Duration of a description pane's fade in ms.
pub const FADE_MS: f64 = 300.0;

/// Fade of a description pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fade {
    None,
    In,
    Out,
}

/// A pane: a layout loaded into the game.
#[derive(Clone)]
pub struct Pane {
    /// The layout file as requested (`mainMenu.nui`).
    pub file: String,
    /// The lowercased file stem (`mainmenu`), as the streams name it.
    pub stem: String,
    pub pos: (i32, i32),
    pub dialog: bool,
    pub ontop: bool,
    pub visgroup: i32,
    pub music: Option<String>,
    pub quads: Vec<nui::Quad>,
    /// Background patches the engine added to the layout (`nui::Layout::engine_patches`).
    pub patches: Vec<nui::BackgroundPatch>,
    pub elems: Vec<Elem>,
    by_name: HashMap<String, usize>,
    /// Elements in hover precedence order, highest first.
    pub order: Vec<usize>,
    /// The focus chain in file order.
    pub chain: Vec<usize>,
    pub focus: Option<usize>,
    pub open: bool,
    /// The frame in which the pane was last opened (it sees key presses from the next frame on, §7.2).
    pub opened_frame: u64,
    /// Built anew on every use and destroyed when it closes.
    pub transient: bool,
    pub opacity: f32,
    pub fade: Fade,
    /// The opacity the running fade started from.
    pub fade_from: f32,
    /// The elapsed time of the running fade in ms, 0 when it is requested.
    pub fade_elapsed: f64,
    /// The fade state before the last pane update that advanced it.
    pub(crate) fade_before: Option<FadeBefore>,
    /// Built with the alternate ("MD") art of `nui` §5 (set by the UI that builds it).
    pub md: bool,
}

/// A pane's fade as it stood before the pane update of frame `frame` advanced it by `dt` (`menus` rev 15 §9.1
/// point 1: a request made before the pane update is first advanced in that update).
#[derive(Clone, Copy, Debug)]
pub(crate) struct FadeBefore {
    pub frame: u64,
    pub dt: f64,
    pub opacity: f32,
    pub fade: Fade,
    pub from: f32,
    pub elapsed: f64,
}

/// The lowercased stem of a layout file name.
pub fn stem_of(file: &str) -> String {
    with_stem(file, str::to_owned)
}

/// Calls `f` with [`stem_of`] `file`, made on the stack when it is short (performance phase 1c: a lookup made every
/// frame allocates nothing).
pub fn with_stem<R>(file: &str, f: impl FnOnce(&str) -> R) -> R {
    let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    with_lower(stem, f)
}

/// Calls `f` with `s` in ASCII lower case, made on the stack when it is short.
pub fn with_lower<R>(s: &str, f: impl FnOnce(&str) -> R) -> R {
    let mut buf = [0u8; 96];
    match buf.get_mut(..s.len()) {
        Some(b) => {
            b.copy_from_slice(s.as_bytes());
            b.make_ascii_lowercase();
            f(std::str::from_utf8(b).expect("ASCII case change keeps UTF-8"))
        }
        None => f(&s.to_ascii_lowercase()),
    }
}

fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// The precedence order of a set of siblings: the second highest, ..., the last, the first lowest; each
/// element's children come before it.
fn order_into(sibs: &[usize], elems: &[Elem], out: &mut Vec<usize>) {
    let seq = sibs.iter().skip(1).chain(sibs.iter().take(1));
    for &e in seq {
        order_into(&elems[e].children, elems, out);
        out.push(e);
    }
}

impl Pane {
    /// Builds a pane from a layout; `font` loads the font of a text box by its request name.
    pub fn build(file: &str, layout: &nui::Layout, font: &mut dyn FnMut(&[u8]) -> Metrics) -> Pane {
        let mut elems: Vec<Elem> = Vec::new();
        let mut by_name = HashMap::new();
        for d in &layout.elements {
            let name = lossy(&d.name).to_ascii_lowercase();
            by_name.insert(name.clone(), elems.len());
            let metrics = match &d.font {
                Some(f) if d.kind.is_text_box() => font(f),
                _ => Metrics::default(),
            };
            let mut bar = Bar::default();
            if d.kind == ElementKind::ScrollBar && d.quanta > 0 {
                bar.max = d.quanta;
            }
            elems.push(Elem {
                def: d.clone(),
                name,
                parent: None,
                children: Vec::new(),
                hidden: false,
                disabled: false,
                button: ButtonState::Normal,
                checked: false,
                text: TextBox::default(),
                metrics,
                edit: Edit::default(),
                bar,
                pos: d.pos,
                image: 0,
                progress: (0.0, 0.0, 100.0),
                flash_on: false,
                pictures: Vec::new(),
                preload: false,
            });
        }
        let find = |n: &Option<Vec<u8>>| {
            n.as_ref()
                .and_then(|n| by_name.get(&lossy(n).to_ascii_lowercase()).copied())
        };
        for i in 0..elems.len() {
            if let Some(p) = find(&elems[i].def.parent) {
                elems[i].parent = Some(p);
            }
            if elems[i].def.kind == ElementKind::ScrollBar
                && let Some(s) = find(&elems[i].def.slider)
            {
                elems[s].parent = Some(i);
                elems[i].bar.slider = Some(s);
            }
            if elems[i].def.kind.is_text_box()
                && let Some(b) = find(&elems[i].def.vscrollbar)
                && elems[b].def.kind == ElementKind::ScrollBar
            {
                elems[b].bar.linked = Some(i);
            }
        }
        for i in 0..elems.len() {
            if let Some(p) = elems[i].parent {
                elems[p].children.push(i);
            }
        }
        // Elements the engine added (`nui::Layout::engine_elements`) rank below the file's own, which keep the
        // precedence of §3.3 among themselves.
        let own = elems.len() - layout.engine_elements.min(elems.len());
        let top: Vec<usize> = (0..own).filter(|&i| elems[i].parent.is_none()).collect();
        let added: Vec<usize> = (own..elems.len())
            .filter(|&i| elems[i].parent.is_none())
            .collect();
        let mut order = Vec::new();
        order_into(&top, &elems, &mut order);
        order_into(&added, &elems, &mut order);
        let chain = (0..elems.len())
            .filter(|&i| elems[i].def.kind == ElementKind::Edit || elems[i].def.key != 0)
            .collect();
        let mut pane = Pane {
            file: file.to_string(),
            stem: stem_of(file),
            pos: layout.pos,
            dialog: layout.dialog,
            ontop: layout.ontop,
            visgroup: layout.visgroup.unwrap_or(0),
            music: layout.music.as_ref().map(|m| lossy(m).to_ascii_lowercase()),
            quads: layout.quads.clone(),
            patches: layout.engine_patches.clone(),
            elems,
            by_name,
            order,
            chain,
            focus: None,
            open: false,
            opened_frame: 0,
            transient: false,
            opacity: 1.0,
            fade: Fade::None,
            fade_from: 1.0,
            fade_elapsed: 0.0,
            fade_before: None,
            md: false,
        };
        for i in 0..pane.elems.len() {
            if pane.elems[i].def.kind == ElementKind::ScrollBar {
                pane.place_slider(i);
            }
        }
        pane
    }

    /// Requests a fade to `f`: a fade in the same direction goes on; otherwise the fade starts (or
    /// turns around) from the current opacity with the elapsed time 0.
    pub fn request_fade(&mut self, f: Fade) {
        if self.fade == f || f == Fade::None {
            return;
        }
        self.fade = f;
        self.fade_from = self.opacity;
        self.fade_elapsed = 0.0;
    }

    /// One pane update of the fade: while the elapsed time is below the duration the opacity is
    /// interpolated from it and the elapsed time then grows by `dt`; the first update that finds it at or above the
    /// duration ends the fade. Returns true when a fade-out ended (the pane closes).
    pub fn step_fade(&mut self, dt: f64) -> bool {
        let to = match self.fade {
            Fade::None => return false,
            Fade::In => 1.0,
            Fade::Out => 0.0,
        };
        if self.fade_elapsed < FADE_MS {
            self.opacity =
                self.fade_from + (to - self.fade_from) * (self.fade_elapsed / FADE_MS) as f32;
            self.fade_elapsed += dt;
            return false;
        }
        self.opacity = to;
        let out = self.fade == Fade::Out;
        self.fade = Fade::None;
        out
    }

    /// The pane update of frame `frame`, remembering the fade as it stood before it.
    pub(crate) fn update_fade(&mut self, frame: u64, dt: f64) -> bool {
        self.fade_before = Some(FadeBefore {
            frame,
            dt,
            opacity: self.opacity,
            fade: self.fade,
            from: self.fade_from,
            elapsed: self.fade_elapsed,
        });
        self.step_fade(dt)
    }

    /// A fade request that the original makes **before** the pane update of frame `frame` (`menus` rev 15 §9.1
    /// point 1, `hud` rev 14 §13.4 point 5: the trade list's line rollover, a rollover run again in the input):
    /// the update of this frame is taken back and made again with the request, so that the request is first advanced
    /// in this frame (its first update has e = 0). A pane that this frame's update did not advance (opened by the
    /// request itself) gets its first update now with the frame's time step `dt`. Returns true when a fade-out ended.
    pub(crate) fn request_fade_before_update(&mut self, f: Fade, frame: u64, dt: f64) -> bool {
        match self.fade_before.filter(|b| b.frame == frame) {
            Some(b) => {
                self.opacity = b.opacity;
                self.fade = b.fade;
                self.fade_from = b.from;
                self.fade_elapsed = b.elapsed;
                self.request_fade(f);
                self.step_fade(b.dt)
            }
            None => {
                self.request_fade(f);
                self.update_fade(frame, dt)
            }
        }
    }

    /// The element of a name (any case).
    pub fn find(&self, name: &str) -> Option<usize> {
        with_lower(name, |n| self.by_name.get(n).copied())
    }

    /// Whether an element or one of its ancestors is hidden.
    pub fn is_hidden(&self, mut e: usize) -> bool {
        loop {
            if self.elems[e].hidden {
                return true;
            }
            match self.elems[e].parent {
                Some(p) => e = p,
                None => return false,
            }
        }
    }

    /// The pane-local point of a cursor position.
    pub fn local(&self, cx: f32, cy: f32) -> (i32, i32) {
        let tx = cx.trunc() as i32;
        let ty = cy.trunc() as i32;
        (tx - self.pos.0, 479 - self.pos.1 - ty)
    }

    /// Whether the pane's area contains a pane-local point: the union of its quads, or of all its elements
    /// when it has no quads.
    pub fn area_contains(&self, lx: i32, ly: i32) -> bool {
        if self.quads.is_empty() {
            self.elems.iter().any(|e| e.rect().contains(lx, ly))
        } else {
            self.quads.iter().any(|q| {
                Rect {
                    x: q.pos.0,
                    y: q.pos.1,
                    w: q.size.0,
                    h: q.size.1,
                }
                .contains(lx, ly)
            })
        }
    }

    /// The hover element at a pane-local point.
    pub fn hover_at(&self, lx: i32, ly: i32) -> Option<usize> {
        self.order
            .iter()
            .copied()
            .find(|&e| !self.is_hidden(e) && self.elems[e].rect().contains(lx, ly))
    }

    /// The hover rank of every element (1 = highest precedence), by element index.
    pub fn hover_ranks(&self) -> Vec<usize> {
        let mut ranks = vec![0; self.elems.len()];
        for (r, &e) in self.order.iter().enumerate() {
            ranks[e] = r + 1;
        }
        ranks
    }

    // ---- scroll bars ----

    /// Travel T = bar length − slider length.
    pub fn travel(&self, bar: usize) -> i32 {
        let b = &self.elems[bar];
        let Some(s) = b.bar.slider else { return 0 };
        let s = &self.elems[s];
        if b.def.vertical {
            b.def.size.1 - s.def.size.1
        } else {
            b.def.size.0 - s.def.size.0
        }
    }

    /// The slider offset from the bar start for the bar's value.
    pub fn slider_offset(&self, bar: usize) -> i32 {
        let b = &self.elems[bar];
        if let Some(d) = b.bar.drag {
            return d as i32;
        }
        let t = self.travel(bar);
        if b.stepped() {
            let n = b.def.quanta as f32;
            return ((t as f32) / n * b.bar.value as f32) as i32;
        }
        let (min, max, v) = (b.bar.min, b.bar.max, b.bar.value);
        if max <= min {
            return 0;
        }
        (f64::from(v - min) / f64::from(max - min) * f64::from(t)) as i32
    }

    /// Moves the slider to the position of the bar's value.
    pub fn place_slider(&mut self, bar: usize) {
        let off = self.slider_offset(bar);
        let b = &self.elems[bar];
        let Some(s) = b.bar.slider else { return };
        let (bx, by) = b.def.pos;
        let vertical = b.def.vertical;
        let sp = self.elems[s].def.pos;
        self.elems[s].pos = if vertical {
            (sp.0, by + off)
        } else {
            (bx + off, sp.1)
        };
    }

    /// Sets a bar's range (free bars).
    pub fn set_bar_range(&mut self, bar: usize, min: i32, max: i32) {
        self.elems[bar].bar.min = min;
        self.elems[bar].bar.max = max;
        let v = self.elems[bar].bar.value;
        self.set_bar_value(bar, v);
    }

    /// Sets a bar's value: outside the range it is set to the nearer end; a range whose minimum exceeds its maximum
    /// gives the minimum. Returns whether the value changed.
    pub fn set_bar_value(&mut self, bar: usize, v: i32) -> bool {
        let b = &mut self.elems[bar].bar;
        let nv = if b.min > b.max {
            b.min
        } else {
            v.clamp(b.min, b.max)
        };
        let changed = nv != b.value;
        b.value = nv;
        self.place_slider(bar);
        changed
    }

    /// Re-links a text box's bar to the box (range Y_newest − q .. 0, value −S), unless its slider is dragged.
    pub fn sync_bar(&mut self, tb: usize) {
        let Some(bar) = self.linked_bar(tb) else {
            return;
        };
        if self.elems[bar].bar.drag.is_some() {
            return;
        }
        let e = &self.elems[tb];
        let (min, max, v) = e.text.bar_link(e.geom(), &e.metrics);
        let b = &mut self.elems[bar].bar;
        b.min = min;
        b.max = max;
        self.set_bar_value(bar, v);
    }

    /// The bar a text box names in `vscrollbar`.
    pub fn linked_bar(&self, tb: usize) -> Option<usize> {
        (0..self.elems.len()).find(|&b| {
            self.elems[b].def.kind == ElementKind::ScrollBar && self.elems[b].bar.linked == Some(tb)
        })
    }

    /// Sets the scroll offset of a text box and follows with its bar.
    pub fn scroll_box(&mut self, tb: usize, s: i32) {
        let e = &mut self.elems[tb];
        let (g, m) = (e.geom(), e.metrics.clone());
        e.text.set_scroll(s, g, &m);
        self.sync_bar(tb);
    }

    // ---- text boxes ----

    /// Replaces the lines of a text box (or list) by `lines` in its own colour; scrolls to the newest line.
    pub fn set_lines(&mut self, e: usize, lines: &[Vec<u8>]) {
        let color = self.text_color(e);
        let el = &mut self.elems[e];
        el.text.clear();
        let (g, m) = (el.geom(), el.metrics.clone());
        for l in lines {
            el.text.add_line(
                super::text::Line {
                    text: l.clone(),
                    color,
                },
                g,
                &m,
            );
        }
        if lines.is_empty() {
            el.text.set_scroll(0, g, &m);
        }
        self.sync_bar(e);
    }

    /// Appends a line in `color` to a text box (or list) and scrolls to the newest line; the subtitle strip and
    /// the answer list of a conversation.
    pub fn add_line(&mut self, e: usize, text: &[u8], color: [u8; 3]) {
        let el = &mut self.elems[e];
        let (g, m) = (el.geom(), el.metrics.clone());
        el.text.add_line(
            super::text::Line {
                text: text.to_vec(),
                color,
            },
            g,
            &m,
        );
        self.sync_bar(e);
    }

    /// Selects a line of a list as a screen does.
    pub fn select_line(&mut self, e: usize, index: Option<usize>) {
        let el = &mut self.elems[e];
        let (g, m) = (el.geom(), el.metrics.clone());
        el.text.select(index, g, &m);
        self.sync_bar(e);
    }

    /// The text colour of a text box: `tbtextcolor` with the first and third numbers exchanged, else
    /// (240, 240, 240).
    pub fn text_color(&self, e: usize) -> [u8; 3] {
        let el = &self.elems[e];
        if el.has_key(b"tbtextcolor") {
            let [a, b, c] = el.def.text_color;
            [c, b, a]
        } else {
            super::text::DEFAULT_TEXT
        }
    }

    /// The selected and hover colours of a list.
    pub fn list_colors(&self, e: usize) -> ([u8; 3], [u8; 3]) {
        let el = &self.elems[e];
        let sel = if el.has_key(b"tlbselcolor") {
            el.def.sel_color
        } else {
            super::text::DEFAULT_SEL
        };
        let cur = if el.has_key(b"tlbcurcolor") {
            el.def.cur_color
        } else {
            super::text::DEFAULT_CUR
        };
        (sel, cur)
    }

    /// The scenario target point of an element in virtual coordinates.
    pub fn centre(&self, e: usize) -> (i32, i32) {
        let r = self.elems[e].rect();
        let left = self.pos.0 + r.x;
        let bottom = 479 - self.pos.1 - r.y;
        (left + r.w / 2, bottom - r.h / 2)
    }

    /// The focus element after `from` in the chain: the next visible element, wrapping.
    pub fn next_focus(&self, from: Option<usize>, backwards: bool) -> Option<usize> {
        if self.chain.is_empty() {
            return None;
        }
        let n = self.chain.len();
        let at = from
            .and_then(|f| self.chain.iter().position(|&c| c == f))
            .unwrap_or(n - 1);
        let next = self.chain[(at + 1) % n];
        if !self.is_hidden(next) {
            return Some(next);
        }
        for k in 1..=n {
            let i = if backwards {
                (at + n + 1 - k) % n
            } else {
                (at + 1 + k) % n
            };
            let c = self.chain[i];
            if !self.is_hidden(c) {
                return Some(c);
            }
        }
        None
    }
}
