//! The material animation natives as the renderer applies them (`natives codex` §13.1, `world` §14.2,
//! `nam` §6): the requests a script makes on a material that is already loaded, and the script-driven animation
//! state of such a material.
//!
//! The natives queue their requests in the running location's scene state ([`super::SceneState::material_requests`]);
//! the renderer applies them, in call order, at the start of the next frame it draws of the location, after the
//! location's start materials are resolved. A request for a material the renderer has not loaded (in use or still
//! cached) does nothing; none loads anything.
//!
//! A material first touched by a script takes its animation over from its `.nam` data at that moment (current frame,
//! page flip and its timing, flicker style, glow ramp style and colour, slide speeds); from then on the script state
//! drives it. Every update keeps the one-frame lag of §14.2 (the state is advanced at the end of a world frame).

use super::{AnimState, MatTex, StyleLevels};

/// The shortest page-flip interval in milliseconds. `intervalMs` = 0 hangs the original.
/// A negative interval is the burst of §13.1 rev 8 ([`ScriptAnim::burst`]).
pub const MIN_FLIP_MS: u64 = 1;

/// The most material video playbacks at once.
pub const MAX_PLAYBACKS: usize = 4;

/// What a script asks of a material; the arguments as the native layer passed them (frame mod 256, style
/// mod 256 = 0 already mapped to `None`, the layer already checked to 0–3).
#[derive(Clone, Debug, PartialEq)]
pub enum MaterialOp {
    SetFrame(u8),
    PageFlip(i32),
    Flicker(Option<u8>),
    GlowRamp(Option<u8>),
    Slide {
        u: f32,
        v: f32,
        layer: u8,
    },
    Playback {
        video: Vec<u8>,
        looped: bool,
        show: bool,
    },
}

/// One request on a material, by its base name.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialRequest {
    pub material: Vec<u8>,
    pub op: MaterialOp,
}

/// A video a script plays into a material's first layer image.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialVideo {
    pub video: Vec<u8>,
    pub looped: bool,
    pub show: bool,
}

/// The script-driven animation state of one material.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptAnim {
    /// The frame shown (an index into the material's frames, limited to the last one when drawn).
    pub frame: usize,
    /// The running page flip: its interval and the real time of its previous step (ms).
    pub flip: Option<(u64, u64)>,
    /// The steps a page flip with a negative interval makes at the next update, after which the material does not
    /// step again.
    pub burst: Option<u64>,
    /// The flicker light style, 0 for none.
    pub flicker: u8,
    /// The glow ramp light style (the low byte of the script's number), `None` for none.
    pub glow: Option<u8>,
    /// The current glow colour (ARGB).
    pub glow_colour: u32,
    /// The slide speed of each layer (texture units per second).
    pub speeds: [[f32; 2]; 4],
    /// Stopping one animation (flicker 0, glow 0, slide (0, 0)) freezes all of the material's animations (§13.1, a
    /// quirk); a later start resumes them.
    pub frozen: bool,
    /// The video played into the first layer image, if any.
    pub video: Option<MaterialVideo>,
}

/// The light-style level of a glow ramp's (or flicker's) kept style (`natives codex` rev 10 §13.1, Q282, Q284: the
/// low byte of the script's number, 260 is style 4 and 300 style 44). A kept number of 32 … 255 names no light style;
/// I (the recommended choice): it counts as steady, level 255 (the glow white, the flicker on frame 1), as a light
/// map's reference beyond the style numbers.
fn style_level(levels: &StyleLevels, style: u8) -> u8 {
    levels.level(u16::from(style))
}

/// The opaque grey (v, v, v) of a level.
pub fn grey_argb(v: u8) -> u32 {
    let v = u32::from(v);
    0xff00_0000 | v << 16 | v << 8 | v
}

impl ScriptAnim {
    /// The state a material's own animation is in as the draws of the current frame show it (the
    /// state of the previous world frame's update, §14.2).
    pub(super) fn take_over(mat: &MatTex, anim: &AnimState) -> ScriptAnim {
        let m = &mat.material;
        let flip = match m.flip_ms {
            Some(ms) if ms > 0 => {
                let ms = ms as u64;
                let since = anim.real_ms.saturating_sub(mat.loaded_real_ms);
                Some((ms, mat.loaded_real_ms + since / ms * ms))
            }
            _ => None,
        };
        let count = m.layer_count.clamp(1, 4);
        let mut speeds = [[0.0; 2]; 4];
        for (s, l) in speeds.iter_mut().zip(&m.layers).take(count) {
            if l.scroll_set {
                *s = l.scroll;
            }
        }
        ScriptAnim {
            frame: mat.frame_index(anim),
            flip,
            flicker: m.flicker,
            glow: m.glow_style.filter(|&s| s != 0),
            glow_colour: mat.glow_colour(anim),
            speeds,
            burst: None,
            frozen: false,
            video: None,
        }
    }

    /// Applies one request at real time `now_ms`; `frames` is the number of frames the material has (0
    /// without a frame animation). A playback beyond [`MAX_PLAYBACKS`] is refused by the caller.
    pub fn apply(&mut self, op: &MaterialOp, frames: usize, now_ms: u64) {
        match *op {
            // I: on a material without frames the call does nothing (the recommended choice).
            MaterialOp::SetFrame(f) => {
                if frames > 0 {
                    self.frame = usize::from(f).min(frames - 1);
                }
            }
            // §13.1 rev 8: a negative interval puts the next step |interval| ms before the call, so the next
            // update makes one step per whole |interval| of the reading at the call and none after that.
            MaterialOp::PageFlip(ms) if ms < 0 => {
                self.flip = None;
                self.burst = Some(now_ms / u64::from(ms.unsigned_abs()));
                self.frozen = false;
            }
            MaterialOp::PageFlip(ms) => {
                let interval = u64::try_from(ms).unwrap_or(0).max(MIN_FLIP_MS);
                self.flip = Some((interval, now_ms));
                self.burst = None;
                self.frozen = false;
            }
            MaterialOp::Flicker(style) => {
                self.flicker = style.unwrap_or(0);
                self.frozen = style.is_none();
            }
            MaterialOp::GlowRamp(style) => {
                self.glow = style;
                self.frozen = style.is_none();
            }
            MaterialOp::Slide { u, v, layer } => {
                if u == 0.0 && v == 0.0 {
                    self.speeds = [[0.0; 2]; 4];
                    self.frozen = true;
                } else if let Some(s) = self.speeds.get_mut(usize::from(layer)) {
                    *s = [u, v];
                    self.frozen = false;
                }
            }
            MaterialOp::Playback {
                ref video,
                looped,
                show,
            } => {
                self.video = Some(MaterialVideo {
                    video: video.clone(),
                    looped,
                    show,
                });
            }
        }
    }

    /// The update at the end of a world frame: nothing while frozen; otherwise the page flip's steps (one
    /// per interval of real time that has passed, more than the interval since the previous step, several in one frame
    /// when the frame was long), then the flicker frame from the style level of this frame, which is the frame shown
    /// while a flicker is set, and the glow ramp's grey. §13.1 rev 8 keeps each set animation running until a stop:
    /// the page flip's timing also runs while a flicker is set (audit8-1 note 5), so only the steps missed while the
    /// material is frozen are made up at a resume. The slide offsets are advanced by the caller with
    /// [`ScriptAnim::speeds`].
    pub fn advance(&mut self, frames: usize, levels: &StyleLevels, now_ms: u64) {
        if self.frozen {
            return;
        }
        if let Some(n) = self.burst.take() {
            if frames > 0 {
                self.frame = ((self.frame as u64 + n) % frames as u64) as usize;
            }
        } else if let Some((interval, last)) = self.flip.as_mut() {
            // A location change restarts the scene's real-time clock: the timing restarts with it.
            if now_ms < *last {
                *last = now_ms;
            }
            while now_ms - *last > *interval {
                *last += *interval;
                if frames > 0 {
                    self.frame = (self.frame + 1) % frames;
                }
            }
        }
        if self.flicker != 0 && frames > 0 {
            let on = style_level(levels, self.flicker) != 0;
            self.frame = usize::from(on).min(frames - 1);
        }
        if let Some(style) = self.glow {
            self.glow_colour = grey_argb(style_level(levels, style));
        }
    }
}
