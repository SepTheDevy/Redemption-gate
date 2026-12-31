//! The animation player: two layers, clip starts, the per-frame update with tags, end handling and the fade
//! weight, stopping and freezing, and the pose evaluation.

use std::sync::Arc;

use vtm_formats::nms::MotionFlags;

use super::clip::Clip;
use super::num;
use super::pose::{self, BonePose};
use super::random::RandomSource;

/// The options of a playing clip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClipOptions(pub u16);

impl ClipOptions {
    pub const NOLOOP: ClipOptions = ClipOptions(1);
    pub const ENDPAUSE: ClipOptions = ClipOptions(1 << 1);
    pub const ENDTAG: ClipOptions = ClipOptions(1 << 2);
    pub const FIDGET: ClipOptions = ClipOptions(1 << 3);
    pub const NOFADEIN: ClipOptions = ClipOptions(1 << 4);
    pub const VARIABLE: ClipOptions = ClipOptions(1 << 5);
    /// The clip starts on its last frame (saved games, §12).
    pub const START_ON_LAST: ClipOptions = ClipOptions(1 << 6);
    /// The cross-fade started with this clip on the action layer leaves the root rotation alone.
    pub const KEEP_ROOT_ROTATION: ClipOptions = ClipOptions(1 << 7);
    /// The motion-set options without an effect on the player: kept with the clip so that a saved
    /// game's overlay flag word holds every option of the clip's row.
    pub const MOVESPEED: ClipOptions = ClipOptions(1 << 8);
    pub const HIGHPRIORITY: ClipOptions = ClipOptions(1 << 9);
    pub const LOWPRIORITY: ClipOptions = ClipOptions(1 << 10);
    pub const NOFADEOUT: ClipOptions = ClipOptions(1 << 11);
    pub const SPECIAL: ClipOptions = ClipOptions(1 << 12);

    pub const NONE: ClipOptions = ClipOptions(0);

    pub fn has(self, o: ClipOptions) -> bool {
        self.0 & o.0 == o.0
    }

    pub fn with(self, o: ClipOptions) -> ClipOptions {
        ClipOptions(self.0 | o.0)
    }

    /// The options a motion-set entry gives: `noloop`, `endpause`, `endtag`, `fidget`, `nofadein`,
    /// `variable`, and the flag words without an effect on the player, kept for the saved option word
    /// (`movespeed`, `highpriority`, `lowpriority`, `nofadeout`, `special`).
    pub fn from_motion_flags(f: MotionFlags) -> ClipOptions {
        [
            ("noloop", ClipOptions::NOLOOP),
            ("endpause", ClipOptions::ENDPAUSE),
            ("endtag", ClipOptions::ENDTAG),
            ("fidget", ClipOptions::FIDGET),
            ("nofadein", ClipOptions::NOFADEIN),
            ("variable", ClipOptions::VARIABLE),
            ("movespeed", ClipOptions::MOVESPEED),
            ("highpriority", ClipOptions::HIGHPRIORITY),
            ("lowpriority", ClipOptions::LOWPRIORITY),
            ("nofadeout", ClipOptions::NOFADEOUT),
            ("special", ClipOptions::SPECIAL),
        ]
        .into_iter()
        .filter(|(w, _)| f.has(w))
        .fold(ClipOptions::NONE, |a, (_, o)| a.with(o))
    }
}

impl std::ops::BitOr for ClipOptions {
    type Output = ClipOptions;
    fn bitor(self, o: ClipOptions) -> ClipOptions {
        self.with(o)
    }
}

/// The two layers of a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayerId {
    Base,
    Action,
}

/// A layer holding a clip.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub clip: Arc<Clip>,
    pub frame: f32,
    pub speed: f32,
    pub options: ClipOptions,
    /// Set when a held (`endpause`) clip reaches its end, or by a tag-18 handler.
    pub finished: bool,
}

/// The clip-end event (tag type 19) raised by the end handling of `noloop endtag` clips.
pub const EVENT_CLIP_END: u32 = 19;
/// The loop-end event (tag type 20) raised by the end handling of `noloop fidget` clips.
pub const EVENT_LOOP_END: u32 = 20;

/// An event raised during an update: a tag of the advancing clip, or the end event of its options.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimEvent {
    pub layer: LayerId,
    /// The event type.
    pub kind: u32,
    /// The tag's frame for a tag; `None` for an event raised by the end handling.
    pub tag_frame: Option<f32>,
}

/// Handles the events of an update. The handler may change the player (start or stop clips, move a frame); the update
/// then continues as §5.3 states.
pub trait EventHandler {
    fn event(&mut self, player: &mut Player, ev: AnimEvent);
}

impl<F: FnMut(&mut Player, AnimEvent)> EventHandler for F {
    fn event(&mut self, player: &mut Player, ev: AnimEvent) {
        self(player, ev)
    }
}

/// A handler that ignores every event.
pub struct Ignore;

impl EventHandler for Ignore {
    fn event(&mut self, _: &mut Player, _: AnimEvent) {}
}

/// A handler that records every event.
#[derive(Clone, Debug, Default)]
pub struct Collect(pub Vec<AnimEvent>);

impl EventHandler for Collect {
    fn event(&mut self, _: &mut Player, ev: AnimEvent) {
        self.0.push(ev);
    }
}

/// The animation player of an animated model.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    bones: usize,
    pub base: Option<Layer>,
    pub action: Option<Layer>,
    /// The current pose (the Euler pose last evaluated).
    pub pose: Vec<BonePose>,
    pub fade_source: Vec<BonePose>,
    /// The fade weight w (0 when no cross-fade runs).
    pub weight: f32,
    /// The "keep root rotation" mark.
    pub keep_root: bool,
    /// Set by `FreezeAnimations`.
    pub frozen: bool,
    /// How fast a cross-fade runs. 1 is the fade of the original engine, which takes a fifth of a second. A slower
    /// one also eases in and out and takes the shortest way round.
    pub fade_pace: f32,
    /// The rotations that the clips give to the bones that [`Player::bend`] changed.
    bent: Vec<(usize, [f32; 3])>,
    /// The frame number of the last evaluation by [`Player::ensure_pose`].
    evaluated: Option<u64>,
    /// The clip starts that put a new clip on a layer (a count), and the layer of the last one; read by
    /// [`Player::own_work_update`].
    starts: u64,
    last_start: Option<LayerId>,
    /// The base layer as it was before the last update advanced it (that update's active layer was the base);
    /// `None` when the last update did not advance the base layer. Read by [`Player::own_work_update`].
    base_before: Option<Layer>,
    /// The pending feeding link: the thing (an id of the world) whose pose the world draw gives
    /// this model while it is set (`combat` rev 17 §10.2: the helper of an unstake is drawn in the victim's
    /// pose). Every action-layer start clears it, as does an event of type 19.
    link: Option<i32>,
}

/// Clears the player's link at an event of type 19, then hands the event on.
struct LinkEnd<'a>(&'a mut dyn EventHandler);

impl EventHandler for LinkEnd<'_> {
    fn event(&mut self, player: &mut Player, ev: AnimEvent) {
        if ev.kind == EVENT_CLIP_END {
            player.link = None;
        }
        self.0.event(player, ev);
    }
}

impl Player {
    /// A new player for a model of `bones` bones: both layers empty, w = 0, an all-zero current pose.
    pub fn new(bones: usize) -> Player {
        Player {
            bones,
            base: None,
            action: None,
            pose: vec![BonePose::default(); bones],
            fade_source: vec![BonePose::default(); bones],
            weight: 0.0,
            keep_root: false,
            frozen: false,
            fade_pace: 1.0,
            bent: Vec::new(),
            evaluated: None,
            starts: 0,
            last_start: None,
            base_before: None,
            link: None,
        }
    }

    /// The pending feeding link: the thing whose pose the world draw gives this model, `None` without.
    pub fn link(&self) -> Option<i32> {
        self.link
    }

    /// Sets the pending feeding link after the request that sets it (the unstake request, §8.3).
    pub fn set_link(&mut self, thing: Option<i32>) {
        self.link = thing;
    }

    /// The number of clip starts so far that put a new clip on a layer (a start of the base layer's own clip, which
    /// only replaces the options, is not one). Taken before a thing's own work to find the clips that work starts.
    pub fn starts(&self) -> u64 {
        self.starts
    }

    /// §14 rev 11 ("A clip requested by the thing's own work"): a clip that the thing's own work of the frame started
    /// (its AI: a walk, the idle motion of a fidget check, an action), after this frame's player update already ran,
    /// gets that update now: when a clip was started since `since` (a value of [`Player::starts`]) and the layer of
    /// the last start is the active one, the player is updated with the frame's `dt` (the clip advances one step and
    /// its tags fire; the fade steps) and the pose is evaluated anew. Whether it was updated.
    pub fn own_work_update(&mut self, since: u64, dt: f32, handler: &mut dyn EventHandler) -> bool {
        if self.starts == since || self.last_start.is_none() || self.active() != self.last_start {
            return false;
        }
        if self.frozen || dt == 0.0 {
            return false;
        }
        // An action clip the own work started: in the thing's update the work comes before the player update, which
        // then advances the action layer only, so the base clip stays where it was before this frame's update
        // (O: `m6/pathtie_rand_probe22`, `scene:cnvt_3_1#7`'s stand clip at 111.31 under the strike of frame 115).
        if self.last_start == Some(LayerId::Action)
            && let Some(before) = self.base_before.take()
            && let Some(base) = self.base.as_mut()
            && base.clip.same_file(&before.clip)
        {
            *base = before;
        }
        self.update(dt, handler);
        self.evaluate();
        true
    }

    pub fn bone_count(&self) -> usize {
        self.bones
    }

    pub fn layer(&self, id: LayerId) -> Option<&Layer> {
        match id {
            LayerId::Base => self.base.as_ref(),
            LayerId::Action => self.action.as_ref(),
        }
    }

    pub fn layer_mut(&mut self, id: LayerId) -> Option<&mut Layer> {
        match id {
            LayerId::Base => self.base.as_mut(),
            LayerId::Action => self.action.as_mut(),
        }
    }

    fn slot(&mut self, id: LayerId) -> &mut Option<Layer> {
        match id {
            LayerId::Base => &mut self.base,
            LayerId::Action => &mut self.action,
        }
    }

    /// The layer an update advances and the pose shows: the action layer when it holds a clip,
    /// otherwise the base layer.
    pub fn active(&self) -> Option<LayerId> {
        if self.action.is_some() {
            Some(LayerId::Action)
        } else if self.base.is_some() {
            Some(LayerId::Base)
        } else {
            None
        }
    }

    /// Starts a cross-fade: the current pose becomes the fade source, the root's three source angles are
    /// mapped into (−180, 180], w = 1.
    pub fn start_crossfade(&mut self) {
        self.fade_source.clone_from(&self.pose);
        // A turned head is not a part of the clip. The turn comes back on top of the blend.
        for &(i, rotation) in &self.bent {
            if let Some(b) = self.fade_source.get_mut(i) {
                b.rotation = rotation;
            }
        }
        if let Some(root) = self.fade_source.first_mut() {
            root.rotation = root.rotation.map(pose::normalise_angle);
        }
        self.weight = 1.0;
    }

    /// The speed a start gives: the requested speed, varied with one random value for `variable`, then
    /// limited to [0, 300].
    fn start_speed(speed: f32, options: ClipOptions, rng: &mut dyn RandomSource) -> f32 {
        let s = if options.has(ClipOptions::VARIABLE) {
            let _f = vtm_platform::draws::family(vtm_platform::draws::fam::ANIM_VARIABLE_SPEED);
            num::variable_speed(speed, rng.next_rand())
        } else {
            speed
        };
        num::limit_speed(s)
    }

    /// Starts `clip` on a layer at the requested speed with the given options.
    pub fn start(
        &mut self,
        id: LayerId,
        clip: Arc<Clip>,
        speed: f32,
        options: ClipOptions,
        rng: &mut dyn RandomSource,
    ) {
        if id == LayerId::Base
            && let Some(l) = self.base.as_mut()
            && l.clip.same_file(&clip)
        {
            // Same clip on the base layer: only the options are replaced (no random value is drawn: the speed
            // stays).
            l.options = options;
            l.clip = clip;
            if super::trace::on() {
                let name = l.clip.dump_name();
                super::trace::note(self, id, Some(name), true, true);
            }
            return;
        }
        let had = match id {
            LayerId::Base => self.base.is_some() && self.action.is_none(),
            LayerId::Action => self.base.is_some() || self.action.is_some(),
        };
        // §8.3: every successful action-layer request clears the pending feeding link.
        if id == LayerId::Action {
            self.link = None;
        }
        let speed = Player::start_speed(speed, options, rng);
        let frame = if options.has(ClipOptions::START_ON_LAST) {
            clip.duration()
        } else {
            0.0
        };
        *self.slot(id) = Some(Layer {
            clip,
            frame,
            speed,
            options,
            finished: false,
        });
        self.starts += 1;
        self.last_start = Some(id);
        if had && !options.has(ClipOptions::NOFADEIN) {
            self.start_crossfade();
            if id == LayerId::Action && options.has(ClipOptions::KEEP_ROOT_ROTATION) {
                self.keep_root = true;
            }
        }
        // `neutral dump` rev 31 §6.9 `clip`: the walker trace record's note of the start.
        if super::trace::on() {
            let name = self.layer(id).map(|l| l.clip.dump_name());
            super::trace::note(self, id, name, false, true);
        }
    }

    /// Stops the base layer: emptied, no cross-fade.
    pub fn stop_base(&mut self) {
        self.base = None;
    }

    /// Stops the action layer: emptied, and a cross-fade starts (also when it was already empty).
    pub fn stop_action(&mut self) {
        self.action = None;
        self.start_crossfade();
    }

    /// `FreezeAnimations` / `UnfreezeAnimations`.
    pub fn set_frozen(&mut self, frozen: bool) {
        self.frozen = frozen;
    }

    /// Moves a layer's frame (tag 16 handling, §10).
    pub fn set_frame(&mut self, id: LayerId, frame: f32) {
        if let Some(l) = self.layer_mut(id) {
            l.frame = frame;
        }
    }

    /// Marks a layer finished (tag 18 handling, §10).
    pub fn set_finished(&mut self, id: LayerId) {
        if let Some(l) = self.layer_mut(id) {
            l.finished = true;
        }
    }

    /// One update with the frame's dt. Nothing happens when dt is 0 or the model is frozen.
    pub fn update(&mut self, dt: f32, handler: &mut dyn EventHandler) {
        self.base_before = None;
        if dt == 0.0 || self.frozen {
            return;
        }
        if self.active() == Some(LayerId::Base) {
            self.base_before = self.base.clone();
        }
        if let Some(id) = self.active() {
            self.advance(id, dt, &mut LinkEnd(handler));
        }
        self.fade_step(dt);
    }

    /// The fade step at the end of an update: with w ≠ 0, w = the single nearest to w − 5·dt (a negative result
    /// clears the "keep root rotation" mark). Rev 13: a cross-fade that a handler of the update starts after the
    /// update's own step (the standard motion a `fidget` loop end brings, §5.4) takes its first decrease in that update
    /// too, through this call.
    pub fn fade_step(&mut self, dt: f32) {
        if self.weight != 0.0 {
            let (w, negative) = num::fade_step(self.weight, dt * self.fade_pace);
            self.weight = w;
            if negative {
                self.keep_root = false;
            }
        }
    }

    /// Whether layer `id` still holds `clip`.
    fn holds(&self, id: LayerId, clip: &Arc<Clip>) -> bool {
        self.layer(id).is_some_and(|l| l.clip.same_file(clip))
    }

    fn advance(&mut self, id: LayerId, dt: f32, handler: &mut dyn EventHandler) {
        let Some(layer) = self.layer_mut(id) else {
            return;
        };
        if layer.finished {
            return;
        }
        let sigma = num::step(layer.speed, dt);
        let mut q = num::advance(layer.frame, layer.speed, dt);
        layer.frame = q;
        let clip = layer.clip.clone();

        // Tags: in file order, stop at the first tag beyond the frame; fire those with q − f ≤ σ.
        for tag in clip.tags() {
            if tag.frame > q {
                break;
            }
            if f64::from(q) - f64::from(tag.frame) <= f64::from(sigma) {
                handler.event(
                    self,
                    AnimEvent {
                        layer: id,
                        kind: tag.kind,
                        tag_frame: Some(tag.frame),
                    },
                );
                if !self.holds(id, &clip) {
                    return;
                }
                q = self.layer(id).map_or(q, |l| l.frame);
            }
        }

        // End of the clip.
        let Some(layer) = self.layer_mut(id) else {
            return;
        };
        if layer.finished {
            return;
        }
        let d = clip.duration();
        let q = layer.frame;
        if q.is_nan() || q < d {
            return;
        }
        let opts = layer.options;
        if opts.has(ClipOptions::ENDPAUSE) {
            layer.frame = d;
            layer.finished = true;
            return;
        }
        if opts.has(ClipOptions::NOLOOP) {
            let end = |kind| AnimEvent {
                layer: id,
                kind,
                tag_frame: None,
            };
            if opts.has(ClipOptions::ENDTAG) {
                *self.slot(id) = None;
                handler.event(self, end(EVENT_CLIP_END));
            } else if opts.has(ClipOptions::FIDGET) {
                handler.event(self, end(EVENT_LOOP_END));
            } else {
                *self.slot(id) = None;
            }
            if id == LayerId::Action {
                self.start_crossfade();
            }
            return;
        }
        layer.frame = wrap(q, d);
    }

    /// The pose of the active layer's clip at its frame, blended with the fade source while w ≠ 0. Updates
    /// and returns the current pose.
    pub fn evaluate(&mut self) -> &[BonePose] {
        // The pose is made in the kept list (performance phase 1c), with the same values as a fresh one.
        let mut p = std::mem::take(&mut self.pose);
        match self.active().and_then(|id| self.layer(id)) {
            Some(l) => pose::clip_pose_into(&l.clip.nad, l.frame, self.bones, &mut p),
            None => {
                p.clear();
                p.resize(self.bones, BonePose::default());
            }
        }
        if self.weight != 0.0 {
            if self.fade_pace < 1.0 {
                let w = self.weight * self.weight * (3.0 - 2.0 * self.weight);
                pose::blend_soft(&mut p, &self.fade_source, w, self.keep_root);
            } else {
                pose::blend(&mut p, &self.fade_source, self.weight, self.keep_root);
            }
        }
        self.pose = p;
        self.bent.clear();
        &self.pose
    }

    /// Turns bones on top of the clips until the next evaluation. A second bend of the same pose replaces the first.
    pub fn bend(&mut self, turned: &[(usize, [f32; 3])]) {
        self.unbend();
        for &(i, rotation) in turned {
            if let Some(b) = self.pose.get_mut(i) {
                self.bent.push((i, b.rotation));
                b.rotation = rotation;
            }
        }
    }

    /// Takes the turns of [`Player::bend`] back.
    pub fn unbend(&mut self) {
        for (i, rotation) in self.bent.drain(..).rev() {
            self.pose[i].rotation = rotation;
        }
    }

    /// Evaluates the pose unless it was already evaluated in drawn frame `frame_no`.
    pub fn ensure_pose(&mut self, frame_no: u64) -> &[BonePose] {
        if self.evaluated != Some(frame_no) {
            self.evaluated = Some(frame_no);
            self.evaluate();
        }
        &self.pose
    }

    /// The pose the attachment update reads: the bone transforms of the model's last evaluation. A
    /// frozen model is evaluated only when it is drawn, so a change of its layers reaches the things attached to it
    /// one frame later (O `m4/anim_freeze` t = 57, 58: Anezka's torch flame after `StopMotion`); an unfrozen model
    /// was evaluated in its update. A model never evaluated is evaluated now.
    pub fn attachment_pose(&mut self, frame_no: u64) -> &[BonePose] {
        if self.frozen && self.evaluated.is_some() {
            return &self.pose;
        }
        self.ensure_pose(frame_no)
    }

    /// The player part of a thing update: the update, then the pose evaluation of this frame (§6.4 rev
    /// 19: none for a frozen model, which is evaluated when it is drawn).
    pub fn thing_update(&mut self, frame_no: u64, dt: f32, handler: &mut dyn EventHandler) {
        self.update(dt, handler);
        if !self.frozen {
            self.ensure_pose(frame_no);
        }
    }
}

/// `CodexThing.FreezeAnimations` / `UnfreezeAnimations`: `thing` is `None` for an unknown thing or a thing
/// without model, `Some(None)` for a model without player (the mark has no effect). Returns false only for `None`.
pub fn codex_set_frozen(thing: Option<Option<&mut Player>>, frozen: bool) -> bool {
    match thing {
        None => false,
        Some(p) => {
            if let Some(p) = p {
                p.set_frozen(frozen);
            }
            true
        }
    }
}

/// The loop wrap of §5.4: n = ⌊q / D⌋ taken once from q, then n subtractions of D, each stored as a single. A clip of
/// duration 0 or less (not shipped) goes to frame 0.
pub fn wrap(q: f32, d: f32) -> f32 {
    if d.is_nan() || d <= 0.0 || !q.is_finite() {
        return 0.0;
    }
    let n = (f64::from(q) / f64::from(d)).floor();
    if n > 1e6 {
        return (f64::from(q) % f64::from(d)) as f32;
    }
    let mut f = q;
    for _ in 0..n as u32 {
        f -= d;
    }
    f
}
