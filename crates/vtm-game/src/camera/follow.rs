//! Follow camera state and rules.

use super::ThingId;
use super::pose::{Vec3, dot, lerp, normalise};
use super::trig::{cos, normalise360};

/// Pitch limits: −80° … −20°.
pub const PITCH_MIN: f32 = 280.0;
pub const PITCH_MAX: f32 = 340.0;
/// Distance law constants.
pub const DIST_NEAR: f32 = 300.0;
pub const DIST_FAR: f32 = 512.0;
/// Height of the target point above the followed thing.
pub const TARGET_HEIGHT: f32 = 128.0;
/// Distance easing speed, units per second.
pub const EASE_SPEED: f32 = 1000.0;
/// Distance bounds.
pub const DIST_MAX: f32 = 50000.0;
/// Radius of the collision sphere.
pub const SPHERE_RADIUS: f32 = 10.0;
/// Rotation key rate, degrees per second.
pub const ROTATE_RATE: f32 = 180.0;
/// Zoom key rate per second of game time and the scale limits.
pub const ZOOM_RATE: f32 = 0.5;
pub const SCALE_MIN: f32 = 0.1;
pub const SCALE_MAX: f32 = 1.0;
/// Default pitch after a reset or release.
pub const DEFAULT_PITCH: f32 = 330.0;
/// Distance after a release.
pub const RELEASE_DIST: f32 = 300.0;
/// Party switch blend: duration in ms and the largest distance at which it starts.
pub const SWITCH_BLEND_MS: f32 = 100.0;
pub const SWITCH_BLEND_MAX_DIST: f32 = 1000.0;

/// The distance goal g of a pitch and distance scale.
///
/// Evaluated in double precision with the angle rounded to a single for the game cosine and the result rounded
/// once (the precision that reproduces `control_response.tsv`).
pub fn goal(pitch: f32, scale: f32) -> f32 {
    let q = (f64::from(pitch) - f64::from(PITCH_MIN)) / f64::from(PITCH_MAX - PITCH_MIN);
    let c = f64::from(cos((90.0 * q).abs() as f32));
    ((f64::from(DIST_NEAR) + f64::from(DIST_FAR - DIST_NEAR) * c) * f64::from(scale)) as f32
}

/// The follow keys held in one frame, as the gameplay key rule lets them through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FollowKeys {
    /// NUMPAD4: yaw +180°/s.
    pub yaw_left: bool,
    /// NUMPAD6: yaw −180°/s.
    pub yaw_right: bool,
    /// NUMPAD2: pitch +180°/s (towards looking level).
    pub pitch_up: bool,
    /// NUMPAD8: pitch −180°/s (towards looking down).
    pub pitch_down: bool,
    /// Number of zoom-out keys held (MINUS, numeric-keypad minus).
    pub zoom_out: u8,
    /// Number of zoom-in keys held (EQUALS, numeric-keypad plus).
    pub zoom_in: u8,
}

/// A rotation rate limited to ±180°/s.
pub fn limit_rate(rate: f32) -> f32 {
    rate.clamp(-ROTATE_RATE, ROTATE_RATE)
}

/// The screen-edge strips of the virtual 640 × 480 screen: left x ≤ 2, right x ≥ 638, top y ≤ 2, bottom
/// y ≥ 478, for the cursor's integer part limited to the screen. A corner lies in two strips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EdgeStrips {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl EdgeStrips {
    /// The strips the cursor at virtual `(x, y)` lies in.
    pub fn of(x: f32, y: f32) -> EdgeStrips {
        let x = (x as i32).clamp(0, 639);
        let y = (y as i32).clamp(0, 479);
        EdgeStrips {
            left: x <= 2,
            right: x >= 638,
            top: y <= 2,
            bottom: y >= 478,
        }
    }

    /// Whether the cursor lies in any strip.
    pub fn any(&self) -> bool {
        self.left || self.right || self.top || self.bottom
    }
}

/// The party-switch blend of the target point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwitchBlend {
    /// The previous thing's target point at the switch.
    pub from: Vec3,
    /// Remaining blend time b in ms.
    pub remaining_ms: f32,
}

/// Auto-slew.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AutoSlew {
    pub enabled: bool,
    remembered: Option<Vec3>,
    scheduled_ms: Option<u64>,
    running: Option<Turn>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    start_ms: u64,
    from: Vec3,
    to: Vec3,
}

/// Seconds of game time from the facing change to the auto-turn, and the turn's duration.
const SLEW_DELAY_MS: u64 = 1000;
const SLEW_TURN_S: f32 = 2.0;
/// Facing change threshold (dot product of the forward axes).
const SLEW_DOT: f32 = 0.9848;

/// The approximate arctangent α(r) in degrees.
pub fn atan_approx(r: f32) -> f32 {
    let r2 = r * r;
    let r3 = r2 * r;
    let r5 = r3 * r2;
    let r7 = r5 * r2;
    let r9 = r7 * r2;
    (r - r3 / 3.0 + r5 / 5.0 - r7 / 7.0 + 0.063235 * r9) * (180.0 / std::f32::consts::PI)
}

/// The yaw whose forward axis points along `v` horizontally, in [0, 360).
pub fn heading(v: Vec3) -> f32 {
    let (ax, ay) = (v[0].abs(), v[1].abs());
    if ax == 0.0 && ay == 0.0 {
        return 0.0;
    }
    let from_y = if ay >= ax {
        atan_approx(ax / ay)
    } else {
        90.0 - atan_approx(ay / ax)
    };
    // Yaw 0 looks along +y, yaw 90 along −x.
    let yaw = match (v[0] <= 0.0, v[1] >= 0.0) {
        (true, true) => from_y,
        (true, false) => 180.0 - from_y,
        (false, false) => 180.0 + from_y,
        (false, true) => -from_y,
    };
    normalise360(yaw)
}

impl AutoSlew {
    /// One follow update: `facing` = the followed thing's forward axis, `camera_forward` = the camera's forward,
    /// `rotating` = keys rotate the camera this frame. Returns the yaw to set while an auto-turn runs.
    pub fn update(
        &mut self,
        now_ms: u64,
        facing: Vec3,
        camera_forward: Vec3,
        rotating: bool,
    ) -> Option<f32> {
        if !self.enabled {
            return None;
        }
        match self.remembered {
            None => self.remembered = Some(facing),
            Some(r) if dot(r, facing) < SLEW_DOT => {
                self.remembered = Some(facing);
                self.scheduled_ms = Some(now_ms + SLEW_DELAY_MS);
            }
            Some(_) => {}
        }
        if rotating {
            self.scheduled_ms = None;
            self.running = None;
            return None;
        }
        if self.scheduled_ms.is_some_and(|t| now_ms >= t) {
            self.scheduled_ms = None;
            let flat = |v: Vec3| normalise([v[0], v[1], 0.0]);
            self.running = Some(Turn {
                start_ms: now_ms,
                from: flat(camera_forward),
                to: facing,
            });
        }
        let turn = self.running?;
        let tau = ((now_ms - turn.start_ms) as f32 / 1000.0).min(SLEW_TURN_S);
        if tau >= SLEW_TURN_S {
            self.running = None;
        }
        let k = (1.0 + cos(180.0 * (1.0 - tau / 2.0))) / 2.0;
        Some(heading(normalise(lerp(turn.from, turn.to, k))))
    }
}

/// The follow camera's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Follow {
    pub pitch: f32,
    pub yaw: f32,
    pub dist: f32,
    pub goal: f32,
    pub scale: f32,
    pub target: Option<ThingId>,
    /// Rotation rates, degrees per second (ρ_x, ρ_z): those of the current frame, kept from frame to frame while the
    /// cursor lies in a screen-edge strip.
    pub rate_pitch: f32,
    pub rate_yaw: f32,
    /// The result of the last screen-edge strip test: the cursor lay in a strip.
    pub in_strip: bool,
    pub blend: Option<SwitchBlend>,
    pub autoslew: AutoSlew,
}

impl Default for Follow {
    fn default() -> Follow {
        let g = goal(DEFAULT_PITCH, 1.0);
        Follow {
            pitch: DEFAULT_PITCH,
            yaw: 0.0,
            dist: g,
            goal: g,
            scale: 1.0,
            target: None,
            rate_pitch: 0.0,
            rate_yaw: 0.0,
            in_strip: false,
            blend: None,
            autoslew: AutoSlew::default(),
        }
    }
}

impl Follow {
    /// The keys of one frame: rotation rates, and the zoom with the game time delta in seconds.
    pub fn keys(&mut self, k: &FollowKeys, game_dt_s: f32) {
        let axis = |plus: bool, minus: bool| match (plus, minus) {
            (true, false) => ROTATE_RATE,
            (false, true) => -ROTATE_RATE,
            _ => 0.0,
        };
        // §6.3 rev 8: the keys add to the rates (0 unless kept in a screen-edge strip, §6.10), each limited.
        self.rate_yaw = limit_rate(self.rate_yaw + axis(k.yaw_left, k.yaw_right));
        self.rate_pitch = limit_rate(self.rate_pitch + axis(k.pitch_up, k.pitch_down));
        for _ in 0..k.zoom_out {
            self.scale = (self.scale + ZOOM_RATE * game_dt_s).min(SCALE_MAX);
        }
        for _ in 0..k.zoom_in {
            self.scale = (self.scale - ZOOM_RATE * game_dt_s).max(SCALE_MIN);
        }
    }

    /// The screen-edge strip test of a follow frame: its result is kept for the clearing at the UI update; in
    /// the left or right strip the frame's horizontal mouse movement `dx` (mickeys, positive right) adds −dx °/s to
    /// the yaw rate; in the top or bottom strip with `MousePitch` on the vertical movement `dy` (positive down) adds
    /// −dy °/s to the pitch rate; each rate limited to ±180°/s.
    pub fn strip_test(&mut self, strips: EdgeStrips, dx: i32, dy: i32, mouse_pitch: bool) {
        self.in_strip = strips.any();
        if (strips.left || strips.right) && dx != 0 {
            self.rate_yaw = limit_rate(self.rate_yaw - dx as f32);
        }
        if (strips.top || strips.bottom) && mouse_pitch && dy != 0 {
            self.rate_pitch = limit_rate(self.rate_pitch - dy as f32);
        }
    }

    /// The distance easing with Δr in seconds.
    pub fn ease(&mut self, dt_s: f32) {
        let step = EASE_SPEED * dt_s;
        if self.dist < self.goal {
            self.dist = (self.dist + step).min(self.goal);
        } else if self.dist > self.goal {
            self.dist = (self.dist - step).max(self.goal);
        }
        self.dist = self.dist.clamp(0.0, DIST_MAX);
    }

    /// The rotation of §6.3 with Δr in seconds; true when the rates turned the camera.
    pub fn rotate(&mut self, dt_s: f32) -> bool {
        if self.rate_pitch == 0.0 && self.rate_yaw == 0.0 {
            return false;
        }
        // Δr·ρ and the sum are evaluated in double precision and rounded once (reproduces `control_response.tsv`).
        let dt = f64::from(dt_s);
        let pitch = (f64::from(self.pitch) + dt * f64::from(self.rate_pitch))
            .clamp(f64::from(PITCH_MIN), f64::from(PITCH_MAX));
        self.pitch = normalise360(pitch as f32);
        self.yaw = normalise360((f64::from(self.yaw) + dt * f64::from(self.rate_yaw)) as f32);
        true
    }

    /// The goal recomputed after the pose rule.
    pub fn update_goal(&mut self) {
        self.goal = goal(self.pitch, self.scale);
    }

    /// The blended target point for the followed thing's target point `t`; advances the blend by Δr (ms).
    pub fn blended_target(&mut self, t: Vec3, dt_ms: f32) -> Vec3 {
        let Some(b) = &mut self.blend else { return t };
        let out = lerp(
            b.from,
            t,
            (SWITCH_BLEND_MS - b.remaining_ms) / SWITCH_BLEND_MS,
        );
        b.remaining_ms = (b.remaining_ms - dt_ms).max(0.0);
        if b.remaining_ms <= 0.0 {
            self.blend = None;
        }
        out
    }
}
