//! Motion requests, the standard motion of actors and the head model's requests.
//!
//! The callers (scripts M5, walking, combat, feeding, conversation) are not part of this module; it exposes the
//! request rules they use.

use std::sync::Arc;

use vtm_formats::nms::{MotionEntry, MotionSet};

use super::clip::{Clip, ClipLibrary, ClipSource};
use super::num;
use super::player::{ClipOptions, LayerId, Player};
use super::random::RandomSource;

/// The highest motion identity.
pub const MOTION_MAX: u16 = 257;
/// `walk`, the first identity of the walk group and the last fallback of §9.1.
pub const WALK: u16 = 1;
/// `run`.
pub const RUN: u16 = 17;
/// `stand`.
pub const STAND: u16 = 33;
/// `idle`.
pub const IDLE: u16 = 49;
/// `create`, requested when a thing is brought alive.
pub const CREATE: u16 = 127;
/// `unstake` (feeding, §8.3).
pub const UNSTAKE: u16 = 150;
/// `limp`.
pub const LIMP: u16 = 195;
/// The head keys `head_idle` and `head_hurt`.
pub const HEAD_IDLE: u16 = 1;
pub const HEAD_HURT: u16 = 2;

/// The speed of every game request and of the standard motion.
pub const GAME_SPEED: f32 = 30.0;

/// Chooses the entry of a request: the first entry with the identity (the first `special` one for an
/// alternative, else as a normal request); in a run of n ≥ 2 adjacent non-`special` entries with that identity the
/// entry at offset ⌊r·n·K⌋, r drawn only then. `None` when the set has no entry for the identity.
pub fn choose_entry<'a>(
    set: &'a MotionSet,
    motion: u16,
    alternative: bool,
    rng: &mut dyn RandomSource,
) -> Option<&'a MotionEntry> {
    let run = set.run(motion, alternative);
    match run.len() {
        0 => None,
        1 => run.first(),
        n => {
            let _f = vtm_platform::draws::family(vtm_platform::draws::fam::ANIM_ENTRY_CHOICE);
            run.get(num::run_offset(rng.next_rand(), n))
        }
    }
}

/// A motion request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionRequest {
    pub motion: u16,
    /// A request for an alternative (`special`) entry.
    pub alternative: bool,
    pub layer: LayerId,
    /// The requested speed in frames per second.
    pub speed: f32,
    /// Options the requester adds to the entry's.
    pub extra: ClipOptions,
}

impl MotionRequest {
    /// A game request: normal, speed 30, on the given layer.
    pub fn game(motion: u16, layer: LayerId) -> MotionRequest {
        MotionRequest {
            motion,
            alternative: false,
            layer,
            speed: GAME_SPEED,
            extra: ClipOptions::NONE,
        }
    }
}

/// Why a request changed nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RequestError {
    #[error("the motion set has no entry for the motion")]
    NoEntry,
    #[error("the entry's clip does not load")]
    ClipFailed,
}

/// A successful request.
#[derive(Clone, Debug, PartialEq)]
pub struct Started {
    pub entry: MotionEntry,
    pub clip: Arc<Clip>,
    /// The play time of §2 at the requested speed; `None` for a speed of 0 (the original divides by zero).
    pub play_ms: Option<i32>,
}

/// Performs a request: chooses the entry, loads its clip and starts it on the requested layer with the
/// entry's options plus the requester's. A failed request changes nothing.
pub fn request<S: ClipSource>(
    player: &mut Player,
    set: &MotionSet,
    clips: &mut ClipLibrary<S>,
    req: &MotionRequest,
    rng: &mut dyn RandomSource,
) -> Result<Started, RequestError> {
    let Some(entry) = choose_entry(set, req.motion, req.alternative, rng) else {
        // `neutral dump` rev 31 §6.9 `clip`: a request that could not have its clip (`ok` false).
        if super::trace::on() {
            super::trace::note(player, req.layer, None, false, false);
        }
        return Err(RequestError::NoEntry);
    };
    start_entry(
        player,
        entry,
        clips,
        req.layer,
        |_| req.speed,
        req.extra,
        rng,
    )
}

/// Loads an entry's clip and starts it with the entry's options plus `extra`, at the speed `speed_of` gives for the
/// clip; the play time uses that requested speed.
fn start_entry<S: ClipSource>(
    player: &mut Player,
    entry: &MotionEntry,
    clips: &mut ClipLibrary<S>,
    layer: LayerId,
    speed_of: impl FnOnce(&Clip) -> f32,
    extra: ClipOptions,
    rng: &mut dyn RandomSource,
) -> Result<Started, RequestError> {
    let clip = match clips.get(&entry.clip_name()) {
        Ok(c) => c,
        Err(_) => {
            // `neutral dump` rev 31 §6.9 `clip`: the clip could not be had and nothing changed.
            if super::trace::on() {
                let name = super::trace::file_name(&entry.clip_name());
                super::trace::note(player, layer, Some(name), false, false);
            }
            return Err(RequestError::ClipFailed);
        }
    };
    let speed = speed_of(&clip);
    let options = ClipOptions::from_motion_flags(entry.flags).with(extra);
    player.start(layer, clip.clone(), speed, options, rng);
    Ok(Started {
        entry: entry.clone(),
        play_ms: num::play_time_ms(clip.duration(), speed),
        clip,
    })
}

/// `CodexThing.PlayMotionSetMode(motion, base, speed)` / `CodexActor.PlayActorMotionSetMode`: −1 for a motion
/// outside 1..257, a thing without player or motion set, no entry, a clip that fails, or a speed of 0 (the clip still
/// starts then); otherwise the play time of the chosen clip at the requested speed.
pub fn play_motion_set_mode<S: ClipSource>(
    player: Option<&mut Player>,
    set: Option<&MotionSet>,
    clips: &mut ClipLibrary<S>,
    motion: i32,
    base: bool,
    speed: f32,
    rng: &mut dyn RandomSource,
) -> i32 {
    let (Some(player), Some(set)) = (player, set) else {
        return -1;
    };
    let Ok(motion) = u16::try_from(motion) else {
        return -1;
    };
    if !(1..=MOTION_MAX).contains(&motion) {
        return -1;
    }
    let req = MotionRequest {
        motion,
        alternative: false,
        layer: if base { LayerId::Base } else { LayerId::Action },
        speed,
        extra: ClipOptions::NONE,
    };
    match request(player, set, clips, &req, rng) {
        Ok(s) => s.play_ms.unwrap_or(-1),
        Err(_) => -1,
    }
}

/// The unstake request of feeding: action layer, speed 30, `endtag` and "keep root rotation" added.
pub fn unstake_request() -> MotionRequest {
    MotionRequest {
        extra: ClipOptions::ENDTAG | ClipOptions::KEEP_ROOT_ROTATION,
        ..MotionRequest::game(UNSTAKE, LayerId::Action)
    }
}

/// The creation motion: `create` on the action layer at speed 30.
pub fn create_request() -> MotionRequest {
    MotionRequest::game(CREATE, LayerId::Action)
}

/// What the standard motion choice of §9.1 looks at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StandardInputs {
    /// The animation type of the wielded weapon (weapon-template modifier 40), `None` without a weapon.
    pub weapon_type: Option<i32>,
    /// Whether the weapon type counts for the group (the player, an actor without AI, an actor whose AI is in its
    /// enemy mode).
    pub weapon_counts: bool,
    /// `Some(walk speed)` for a walker that is walking and not in a pause.
    pub walking: Option<f32>,
    /// The hurt state that selects the limp motion.
    pub hurt: bool,
    /// Holding an item with `ITEM_FLAG_CARRYSPECIAL`.
    pub carry_special: bool,
}

/// The candidate identities of the standard motion in the order of §9.1 (the utility variant first when it applies,
/// then G + w, G, w + 1, 1). Identities outside 1..257 are left out.
pub fn standard_candidates(i: &StandardInputs) -> Vec<u16> {
    let wielded = i.weapon_type.unwrap_or(0);
    let w = if i.weapon_counts { wielded } else { 0 };
    let g: i32 = match i.walking {
        Some(speed) if speed > 200.0 => i32::from(RUN),
        Some(_) if i.hurt => i32::from(LIMP),
        Some(_) => i32::from(WALK),
        None => i32::from(STAND),
    };
    let mut c = Vec::new();
    if i.carry_special {
        let u = match wielded {
            0 => 13,
            1 => 14,
            5 => 15,
            _ => w,
        };
        c.push(g + u);
    }
    c.extend([g + w, g, w + 1, 1]);
    c.into_iter()
        .filter_map(|m| u16::try_from(m).ok())
        .filter(|m| (1..=MOTION_MAX).contains(m))
        .collect()
}

/// The standard motion of §9.1: the first candidate the set has an entry for, `None` when it has none.
pub fn standard_motion(set: &MotionSet, i: &StandardInputs) -> Option<u16> {
    standard_candidates(i)
        .into_iter()
        .find(|&m| !set.run(m, false).is_empty())
}

/// The candidate identities of the idle motion of the fidget: with a carried special item
/// 49 + u (u = 13 for no wielded weapon or one of animation type 0, 14 for type 1, 15 for type 5, 13 for any other
/// type: the weapon actually wielded), then 49 + w (w of §9.1 step 1: `weapon_counts`), then 49 (`idle`).
pub fn idle_candidates(
    weapon_type: Option<i32>,
    weapon_counts: bool,
    carry_special: bool,
) -> Vec<u16> {
    let wielded = weapon_type.unwrap_or(0);
    let w = if weapon_counts { wielded } else { 0 };
    let idle = i32::from(IDLE);
    let mut c = Vec::new();
    if carry_special {
        let u = match wielded {
            1 => 14,
            5 => 15,
            _ => 13,
        };
        c.push(idle + u);
    }
    c.extend([idle + w, idle]);
    c.into_iter()
        .filter_map(|m| u16::try_from(m).ok())
        .filter(|m| (1..=MOTION_MAX).contains(m))
        .collect()
}

/// The idle motion of the fidget: the first candidate of [`idle_candidates`] that `has` (the actor's
/// motion set has an entry for it); `None`: nothing is requested (the fidget still counts).
pub fn idle_motion(
    has: impl Fn(u16) -> bool,
    weapon_type: Option<i32>,
    weapon_counts: bool,
    carry_special: bool,
) -> Option<u16> {
    idle_candidates(weapon_type, weapon_counts, carry_special)
        .into_iter()
        .find(|&m| has(m))
}

/// Requests the standard motion on the base layer at speed 30; `None` when nothing is requested or the
/// request fails.
pub fn request_standard<S: ClipSource>(
    player: &mut Player,
    set: &MotionSet,
    clips: &mut ClipLibrary<S>,
    i: &StandardInputs,
    rng: &mut dyn RandomSource,
) -> Option<Started> {
    let m = standard_motion(set, i)?;
    request(
        player,
        set,
        clips,
        &MotionRequest::game(m, LayerId::Base),
        rng,
    )
    .ok()
}

/// The head idle of the player: `head_hurt` in the hurt state, else `head_idle`.
pub fn head_idle_motion(hurt: bool) -> u16 {
    if hurt { HEAD_HURT } else { HEAD_IDLE }
}

/// Requests the head idle on the head model's base layer at speed 30.
pub fn request_head_idle<S: ClipSource>(
    head: &mut Player,
    set: &MotionSet,
    clips: &mut ClipLibrary<S>,
    hurt: bool,
    rng: &mut dyn RandomSource,
) -> Result<Started, RequestError> {
    let req = MotionRequest::game(head_idle_motion(hurt), LayerId::Base);
    request(head, set, clips, &req, rng)
}

/// The speed of a head request with frame count n ≠ 0: 30·T/n with T = ⌊D·1000/30⌋, 0 when that value is not
/// positive (the speed limit then applies on start).
pub fn head_speed(duration: f32, frames: i32) -> f32 {
    let t = num::play_time_exact(duration, GAME_SPEED).unwrap_or(0);
    let v = 30.0 * f64::from(t) / f64::from(frames);
    if v > 0.0 { v as f32 } else { 0.0 }
}

/// A head request: motion 0 does nothing; otherwise the motion on the head's action layer, at speed
/// [`head_speed`] for a frame count n ≠ 0 and at 30 without one. `Ok(None)` for motion 0.
pub fn request_head<S: ClipSource>(
    head: &mut Player,
    set: &MotionSet,
    clips: &mut ClipLibrary<S>,
    motion: u16,
    frames: i32,
    rng: &mut dyn RandomSource,
) -> Result<Option<Started>, RequestError> {
    if motion == 0 {
        return Ok(None);
    }
    let entry = choose_entry(set, motion, false, rng).ok_or(RequestError::NoEntry)?;
    let speed_of = |c: &Clip| {
        if frames == 0 {
            GAME_SPEED
        } else {
            head_speed(c.duration(), frames)
        }
    };
    start_entry(
        head,
        entry,
        clips,
        LayerId::Action,
        speed_of,
        ClipOptions::NONE,
        rng,
    )
    .map(Some)
}
