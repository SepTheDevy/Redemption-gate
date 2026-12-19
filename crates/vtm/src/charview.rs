//! The character view of the multiplayer character screens (`mp screens` rev 4 §4.3 "The character
//! view"): while the character select or the character create screen is drawn with a character loaded, the
//! character's body model (its template's model, id 4) stands at the origin of the view's own space under the view's
//! orientation O, advanced by the frame's game-time step, and the menus publish it each frame as a
//! [`crate::scene3d::MenuView`] for the presenter (camera, lens and lights: [`crate::scene3d::character_view`]).
//!
//! - **Animation** (view item 5): a character made from a model row is a thing made during play: its default weapon
//!   is wielded and its standard motion requested, then the view requests `idle`
//!   on the base layer at speed 30 (the once-animation); an `idle` with `noloop fidget` raises its loop end at its
//!   end, and the standard motion starts again at frame 0 in that update. A character read from
//!   its file shows its standard motion only. Only a drawing advances the player.
//! - **Turn** (view item 6): one orientation O for both screens, kept as a single-precision matrix and multiplied in
//!   every drawing by the yaw of the held turn keys,
//!   never re-orthonormalised: the game's sine and cosine are not an exact pair, so a LEFT does not undo a RIGHT
//!   exactly and the horizontal axes shorten a little with every turn.

use std::rc::Rc;

use vtm_formats::nms::MotionSet;
use vtm_game::anim::clip::ClipLibrary;
use vtm_game::anim::motion::{self, IDLE, MotionRequest, StandardInputs};
use vtm_game::anim::num::dt_from_ms;
use vtm_game::anim::player::{AnimEvent, EVENT_LOOP_END, LayerId, Player};
use vtm_game::anim::random::CRand;
use vtm_game::camera::{Angles, Basis};
use vtm_game::ui::mp::ViewFrame;
use vtm_game::world::Install;
use vtm_platform::fs::GameFs;

use crate::game::{Assets, InstallClips};
use crate::scene3d::{SharedMenuView, character_view};

/// The view's orientation O: rows of the matrix whose columns are the model's x, y and z axes in the view's space.
pub type Turn = [[f32; 3]; 3];

/// O at first and after every reset.
pub const TURN_IDENTITY: Turn = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The turn rate of a held key, degrees per second of real time.
const TURN_RATE: f32 = 90.0;

/// Y(a): the orientation built from (0, 0, a) by `camera` §1.2 with the game's sine and cosine, a
/// rotation about +z, as rows.
pub fn yaw_turn(a: f32) -> Turn {
    let b = Basis::from_euler(Angles::new(0.0, 0.0, a));
    std::array::from_fn(|i| [b.right[i], b.forward[i], b.up[i]])
}

/// The product O · Y in single precision (each element the sum of its three products in order, rounded at every
/// step).
pub fn turn_product(o: &Turn, y: &Turn) -> Turn {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let mut s = o[i][0] * y[0][j];
            s += o[i][1] * y[1][j];
            s += o[i][2] * y[2][j];
            s
        })
    })
}

/// One drawing's turn: a = 0; RIGHT held: a = a + 90 · s; LEFT held: a = a − 90 · s, s the frame's
/// real-time step in seconds; when a ≠ 0, O becomes O · Y(a).
pub fn turn_step(o: &mut Turn, real_dt_ms: f64, left: bool, right: bool) {
    let s = dt_from_ms(real_dt_ms.max(0.0).round() as u32);
    let mut a = 0.0f32;
    if right {
        a += TURN_RATE * s;
    }
    if left {
        a -= TURN_RATE * s;
    }
    if a != 0.0 {
        *o = turn_product(o, &yaw_turn(a));
    }
}

/// The angle in degrees by which O turns the model's front (+y) from facing the camera towards −x (the view's right,
/// counter-clockwise seen from above).
pub fn facing_degrees(o: &Turn) -> f64 {
    f64::from(-o[0][1]).atan2(f64::from(o[1][1])).to_degrees()
}

/// The view's model: the template it belongs to, the model, its motion set, the standard motion's inputs and its
/// animation player.
struct Shown {
    template: Vec<u8>,
    model: Rc<vtm_formats::nod::Nod>,
    set: Option<Rc<MotionSet>>,
    standard: StandardInputs,
    player: Option<Player>,
}

/// The view's state across frames.
pub struct CharView {
    slot: SharedMenuView,
    assets: Assets,
    clips: Option<ClipLibrary<InstallClips>>,
    /// The loaded character's model.
    current: Option<Shown>,
    /// The model of the character the create screen set aside (kept for Cancel, §4.4).
    aside: Option<Shown>,
    turn: Turn,
    rng: CRand,
    real_ms: u64,
    frame_no: u64,
}

impl CharView {
    pub fn new(slot: SharedMenuView) -> CharView {
        CharView {
            slot,
            assets: Assets::default(),
            clips: None,
            current: None,
            aside: None,
            turn: TURN_IDENTITY,
            rng: CRand::default(),
            real_ms: 0,
            frame_no: 0,
        }
    }

    /// The view's orientation O.
    pub fn turn(&self) -> Turn {
        self.turn
    }

    /// The clip on the base layer of the shown model's player (its file name, lower case, without `.nad`) and its frame.
    pub fn base_clip(&self) -> Option<(String, f32)> {
        let l = self
            .current
            .as_ref()?
            .player
            .as_ref()?
            .layer(LayerId::Base)?;
        let name = String::from_utf8_lossy(&l.clip.name).to_ascii_lowercase();
        let stem = name.strip_suffix(".nad").unwrap_or(&name).to_string();
        Some((stem, l.frame))
    }

    /// O is set to the identity.
    pub fn reset_turn(&mut self) {
        self.turn = TURN_IDENTITY;
    }

    /// A character made from a model row of the create screen: its standard motion
    /// requested as for a thing made during play, then the once-animation `idle` on the base layer at speed 30; O
    /// set to the identity.
    pub fn made(&mut self, install: &Install, game_dir: &std::path::Path, template: &[u8]) {
        self.current = self.load(install, game_dir, template);
        if let (Some(s), Some(clips)) = (self.current.as_mut(), self.clips.as_mut())
            && let (Some(set), Some(p)) = (s.set.as_deref(), s.player.as_mut())
        {
            // A failed request (a set without `idle`: `player_id_4.nms`) leaves the standard motion going.
            let req = MotionRequest::game(IDLE, LayerId::Base);
            let _ = motion::request(p, set, clips, &req, &mut self.rng);
        }
        self.reset_turn();
    }

    /// A character read from its character file: its standard motion only; O set to the identity.
    pub fn read(&mut self, install: &Install, game_dir: &std::path::Path, template: &[u8]) {
        self.current = self.load(install, game_dir, template);
        self.reset_turn();
    }

    /// The create screen opens: the loaded character's model is set aside with its character.
    pub fn set_aside(&mut self) {
        self.aside = self.current.take();
    }

    /// Cancel or ESCAPE on the create screen: the set-aside character's model shows again, as it was; O set to the
    /// identity.
    pub fn cancel(&mut self) {
        self.current = self.aside.take();
        self.reset_turn();
    }

    /// Create: the set-aside character is freed; the made one stays, turned as it was.
    pub fn commit(&mut self) {
        self.aside = None;
    }

    /// The loaded character is freed.
    pub fn clear(&mut self) {
        self.current = None;
    }

    /// One frame: with `frame` (the view drawn) the model of `template` (the loaded character's; loaded as a read
    /// character when the view has none of it yet) is turned and advanced and published; without, nothing advances
    /// and the slot is emptied.
    pub fn update(
        &mut self,
        install: Option<&Install>,
        game_dir: &std::path::Path,
        template: Option<&[u8]>,
        frame: Option<ViewFrame>,
    ) {
        if let Some(f) = &frame {
            self.real_ms += f.real_dt_ms.max(0.0) as u64;
        }
        let (Some(install), Some(template), Some(f)) = (install, template, frame) else {
            *self.slot.borrow_mut() = None;
            return;
        };
        if self
            .current
            .as_ref()
            .is_none_or(|s| !s.template.eq_ignore_ascii_case(template))
        {
            self.current = self.load(install, game_dir, template);
        }
        turn_step(&mut self.turn, f.real_dt_ms, f.left, f.right);
        self.frame_no += 1;
        let frame_no = self.frame_no;
        let Some(s) = self.current.as_mut() else {
            *self.slot.borrow_mut() = None;
            return;
        };
        let dt = dt_from_ms(f.game_dt_ms.max(0.0).round() as u32);
        let pose = s.player.as_mut().map(|p| {
            // §4.3 view item 5: the advance of a thing's update, its loop end included: a
            // `fidget` clip's end brings the standard motion at frame 0 in the same update, its cross-fade counting
            // this update as its first.
            let mut loop_end = false;
            p.update(dt, &mut |_: &mut Player, ev: AnimEvent| {
                if ev.kind == EVENT_LOOP_END && ev.layer == LayerId::Base {
                    loop_end = true;
                }
            });
            if loop_end && let (Some(set), Some(clips)) = (s.set.as_deref(), self.clips.as_mut()) {
                let starts = p.starts();
                let _ = motion::request_standard(p, set, clips, &s.standard, &mut self.rng);
                if p.starts() != starts && p.weight == 1.0 {
                    p.fade_step(dt);
                }
            }
            p.ensure_pose(frame_no).to_vec()
        });
        *self.slot.borrow_mut() = Some(character_view(
            &s.model,
            pose.as_deref(),
            &self.turn,
            self.real_ms,
        ));
    }

    /// The template's body model and, with its motion set, a player on its standard motion (`animation`
    /// §9.1 with the default weapon's type, §9.3: a thing made with a character file).
    fn load(
        &mut self,
        install: &Install,
        game_dir: &std::path::Path,
        template: &[u8],
    ) -> Option<Shown> {
        let v = vtm_game::mp::view_models(install, template)?;
        let model = self.assets.model(install, &v.model)?;
        let set = v
            .motion_set
            .as_deref()
            .and_then(|s| self.assets.motion_set(install, s));
        if self.clips.is_none()
            && let Ok(fs) = GameFs::new(game_dir)
        {
            let res = vtm_formats::model_census::mount(&fs);
            self.clips = Some(ClipLibrary::new(InstallClips::new(fs, res)));
        }
        // The player: the weapon type counts, nothing is walking.
        let standard = StandardInputs {
            weapon_type: v.weapon_type,
            weapon_counts: true,
            ..StandardInputs::default()
        };
        let player = match (set.as_deref(), self.clips.as_mut()) {
            (Some(set), Some(clips)) => {
                let mut p = Player::new(model.bones.len());
                motion::request_standard(&mut p, set, clips, &standard, &mut self.rng).map(|_| p)
            }
            _ => None,
        };
        Some(Shown {
            template: template.to_vec(),
            model,
            set,
            standard,
            player,
        })
    }
}
