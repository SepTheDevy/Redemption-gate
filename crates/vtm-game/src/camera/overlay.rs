//! Screen overlays: fades, flashes and filters.
//!
//! Verified against the goldens: fades. Flashes and filters follow the spec but are **unverified** (no
//! golden, open point 4 of the spec).

/// At most this many overlays exist at a time.
pub const MAX_OVERLAYS: usize = 8;
/// The fade level that means "no darkening".
pub const FADE_NONE: f32 = 255.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Fade,
    /// Colour 0xRRGGBB.
    Flash(u32),
    /// Colour 0xRRGGBB.
    Filter(u32),
}

#[derive(Clone, Copy, Debug)]
struct Overlay {
    id: u32,
    kind: Kind,
    from: f32,
    to: f32,
    level: f32,
    /// The real-time millisecond accumulator when the ramp was created (R_c).
    created_ms: u64,
    /// The ramp's own duration D′ in ms.
    duration_ms: u64,
    /// With `back`: the duration of the reverse ramp that follows.
    back_ms: Option<u64>,
}

/// One full-screen overlay quad to draw, in drawing order filter, flash, fade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OverlayQuad {
    /// A filter quad (unverified): colour ARGB and the vertical texture-coordinate offset. Its material is not
    /// established by the spec.
    Filter { argb: [u8; 4], v_offset: f32 },
    /// A flash quad of `materials/General/whiteFlash.nam` (unverified), colour ARGB.
    Flash { argb: [u8; 4] },
    /// The tint quad of `2d` §11 with diffuse grey (g, g, g, g).
    Fade { grey: u8 },
}

/// The overlay set of one camera.
#[derive(Clone, Debug)]
pub struct Overlays {
    list: Vec<Overlay>,
    next_id: u32,
    fade_level: f32,
    flash_level: f32,
    flash_rgb: u32,
    /// The colour of the running filter, if any.
    filter: Option<u32>,
    filter_v: f32,
}

impl Default for Overlays {
    fn default() -> Overlays {
        Overlays {
            list: Vec::new(),
            next_id: 1,
            fade_level: FADE_NONE,
            flash_level: 0.0,
            flash_rgb: 0,
            filter: None,
            filter_v: 0.0,
        }
    }
}

/// D = ⌊sec·1000⌋ ms; negative durations count as 0.
fn duration_ms(sec: f32) -> u64 {
    (sec * 1000.0).floor().max(0.0) as u64
}

impl Overlays {
    /// The next id of the counter: one counter for fades, flashes and filters in creation order.
    fn take_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// A new overlay; 0 (the counter not advanced) when 8 exist.
    fn add(&mut self, kind: Kind, from: f32, to: f32, sec: f32, back: bool, now_ms: u64) -> u32 {
        if self.list.len() >= MAX_OVERLAYS {
            return 0;
        }
        let d = duration_ms(sec);
        let (duration_ms, back_ms) = if back {
            (d / 2, Some(d / 2))
        } else {
            (d, None)
        };
        let id = self.take_id();
        self.list.push(Overlay {
            id,
            kind,
            from,
            to,
            level: from,
            created_ms: now_ms,
            duration_ms,
            back_ms,
        });
        id
    }

    /// `AddFade(viewer, a, b, sec, back)`: a fade from level a to b (0 = black, 255 = no darkening); its id, or 0
    /// when 8 overlays exist.
    pub fn add_fade(&mut self, a: f32, b: f32, sec: f32, back: bool, now_ms: u64) -> u32 {
        self.add(Kind::Fade, a, b, sec, back, now_ms)
    }

    /// `AddFlash(thing, a, b, sec, rgb, back)` (unverified). The caller ignores the call (id 0) when the thing exists
    /// in another world than the camera's.
    pub fn add_flash(
        &mut self,
        a: f32,
        b: f32,
        sec: f32,
        rgb: u32,
        back: bool,
        now_ms: u64,
    ) -> u32 {
        self.add(Kind::Flash(rgb & 0xFF_FFFF), a, b, sec, back, now_ms)
    }

    /// `AddFilter(viewer, sec, rgb)` (unverified).
    pub fn add_filter(&mut self, sec: f32, rgb: u32, now_ms: u64) -> u32 {
        self.add(Kind::Filter(rgb & 0xFF_FFFF), 0.0, 0.0, sec, false, now_ms)
    }

    /// `ClearAllEffects` (also the escape menu): every overlay removed at once, the fade and flash levels back to
    /// "none". The id counter is kept.
    pub fn clear(&mut self) {
        self.list.clear();
        self.fade_level = FADE_NONE;
        self.flash_level = 0.0;
        self.flash_rgb = 0;
        self.filter = None;
    }

    /// A location start (also the restart of a location with a changed scene): every overlay removed as by
    /// [`Overlays::clear`] and the id counter reset, so the next overlay gets id 1. Rev 10 (O,
    /// `fade_persist.tsv`): the fade level is kept, so a fade the start cuts short leaves its tint at the level of
    /// its last update until a later fade runs or the level is reset ([`Overlays::clear`], [`Overlays::reset_fade`]).
    pub fn reset(&mut self) {
        let fade = self.fade_level;
        self.clear();
        self.fade_level = fade;
        self.next_id = 1;
    }

    /// The fade level back to "none" (255, no quad; §9.1 rev 10: a new game, the developer start).
    pub fn reset_fade(&mut self) {
        self.fade_level = FADE_NONE;
    }

    /// Sets the fade level without an overlay: the level another camera of the game left (§9.1 rev 10: a
    /// location start keeps the level, also when the location's world has a camera of its own).
    pub fn set_fade_level(&mut self, level: f32) {
        self.fade_level = level;
    }

    /// The number of existing overlays.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The overlay levels of one camera update at accumulator reading `now_ms` with Δr = `dt_ms`.
    pub fn update(&mut self, now_ms: u64, dt_ms: f32) {
        let mut fade: Option<f32> = None;
        let mut flash: Option<(f32, u32)> = None;
        let mut filter = None;
        let mut reverse = Vec::new();
        self.list.retain_mut(|o| {
            let ended = now_ms >= o.created_ms + o.duration_ms;
            if ended {
                o.level = o.to;
            } else {
                o.level += dt_ms * (o.to - o.from) / o.duration_ms as f32;
            }
            match o.kind {
                Kind::Fade => fade = Some(fade.map_or(o.level, |l| l.min(o.level))),
                Kind::Flash(rgb) => {
                    if flash.is_none_or(|(l, _)| o.level > l) {
                        flash = Some((o.level, rgb));
                    }
                }
                Kind::Filter(rgb) => {
                    if !ended {
                        filter = Some(rgb);
                    }
                }
            }
            if ended && let Some(back) = o.back_ms {
                // The reverse ramp is a new overlay: its id is taken below, in creation order.
                reverse.push(Overlay {
                    from: o.to,
                    to: o.from,
                    level: o.to,
                    created_ms: now_ms,
                    duration_ms: back,
                    back_ms: None,
                    ..*o
                });
            }
            !ended
        });
        for mut o in reverse {
            o.id = self.take_id();
            self.list.push(o);
        }
        if let Some(l) = fade {
            self.fade_level = l;
        }
        if let Some((l, rgb)) = flash {
            self.flash_level = l;
            self.flash_rgb = rgb;
        }
        self.filter = filter;
    }

    /// The current fade level.
    pub fn fade_level(&self) -> f32 {
        self.fade_level
    }

    /// The current flash level and colour.
    pub fn flash(&self) -> (f32, u32) {
        (self.flash_level, self.flash_rgb)
    }

    /// The quads of one drawn frame in drawing order; `light_style_1` is the current value λ of light style 1
    /// (filter colour). Each call is one drawn frame: the filter's texture coordinates scroll by 0.02.
    pub fn draw(&mut self, light_style_1: f32) -> Vec<OverlayQuad> {
        let mut out = Vec::new();
        if let Some(rgb) = self.filter {
            let k = 1.0 - light_style_1 / 4.0;
            let ch = |shift: u32| {
                (((rgb >> shift) & 0xFF) as f32 * k)
                    .floor()
                    .clamp(0.0, 255.0) as u8
            };
            let alpha = (255.0 * k).floor().clamp(0.0, 255.0) as u8;
            out.push(OverlayQuad::Filter {
                argb: [alpha, ch(16), ch(8), ch(0)],
                v_offset: self.filter_v,
            });
            self.filter_v += 0.02;
        }
        let l = self.flash_level;
        if l > 0.0 {
            let ch = |shift: u32| {
                (((self.flash_rgb >> shift) & 0xFF) as f32 * l / 255.0)
                    .floor()
                    .clamp(0.0, 255.0) as u8
            };
            out.push(OverlayQuad::Flash {
                argb: [l.floor().clamp(0.0, 255.0) as u8, ch(16), ch(8), ch(0)],
            });
        }
        if let Some(grey) = self.fade_grey() {
            out.push(OverlayQuad::Fade { grey });
        }
        out
    }

    /// The grey g = ⌊255 − ℓ⌋ of the fade quad while the fade level ℓ is below 255.
    pub fn fade_grey(&self) -> Option<u8> {
        (self.fade_level < FADE_NONE)
            .then(|| (255.0 - self.fade_level).floor().clamp(0.0, 255.0) as u8)
    }

    /// The ids of the existing overlays.
    pub fn ids(&self) -> Vec<u32> {
        self.list.iter().map(|o| o.id).collect()
    }
}
