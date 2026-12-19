//! The actor AI in the live engine (m6-int-scn): `impl AiWorld for Handle`, the brains of a location
//! start, the per-frame update in the reverse order of entry, and the `ActorAi` natives over
//! [`vtm_game::ai::Ai`].

use std::rc::Rc;

use vtm_game::ai::consts::{MainBits, MindBits, Stance};
use vtm_game::ai::sight::{SightLevel, sphere_meets};
use vtm_game::ai::world::{Action, ActionKind, AiFlag, DiscInfo, Floor, Id, Pace, Pools};
use vtm_game::ai::{Ai, AiConfig, AiWorld};
use vtm_game::anim::random::RandomSource;
use vtm_game::rpg::combat::types::ActorKind;
use vtm_game::rpg::combat::world::Shape;
use vtm_game::rpg::disciplines::world::{DisciplineWorld, Flag};
use vtm_game::services::actor::ActorStats;
use vtm_game::sim::path::PolyRef;
use vtm_game::sim::walk::PushedPoint;
use vtm_script::bridge::Guid;
use vtm_script::natives::actor::{CastTarget, Layer};

use super::Handle;

/// The point of an AI walk order: a copy, a thing's own position, or a stored value
/// of the walker's own (the home).
#[derive(Clone, Copy)]
enum OwnPoint {
    Copy,
    Thing(Guid),
    Stored,
}

/// The awaken motion (`MOTION_AWAKEN`, `nms_keys.tsv`).
const AWAKEN: i32 = 149;

/// The AI of one game: the brains and the level geometry of its queries.
pub struct AiPart {
    pub ai: Ai,
    pub sight: std::cell::RefCell<Option<SightLevel>>,
}

impl AiPart {
    pub fn new(install: &vtm_game::world::Install) -> AiPart {
        let c = vtm_game::ai::consts::codex_constants(&install.res).unwrap_or_default();
        let main = MainBits::from_constants(c.iter().map(|(n, v)| (n.as_str(), *v)));
        let mind = MindBits::from_constants(c.iter().map(|(n, v)| (n.as_str(), *v)));
        AiPart {
            ai: Ai::new(main, mind),
            sight: std::cell::RefCell::new(None),
        }
    }
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl Handle {
    pub(crate) fn ai_part(&self) -> Option<Rc<super::rpg::Rpg>> {
        self.rpg()
    }

    /// The level geometry of the AI's queries is the live world's:
    /// set at every location start and whenever another resident location becomes the live one (Q1102: a location
    /// loaded earlier and brought back walked the sectors of the last location loaded).
    pub fn refresh_sight(&self) {
        let Some(rpg) = self.ai_part() else { return };
        let sight = self.run(|r, _| SightLevel::new(&r.world.level));
        *rpg.ai.sight.borrow_mut() = sight;
    }

    /// The brains of a location start: every actor and player of the world whose template names a
    /// readable AI class, in world order, and the level geometry of the AI's queries.
    pub fn create_brains(&self) {
        if self.ai_part().is_none() {
            return;
        }
        self.refresh_sight();
        let all: Vec<Guid> = self
            .run(|r, _| {
                (0..r.world.things.len())
                    .filter(|&ti| !r.gone[ti])
                    .map(|ti| r.guid(ti))
                    .collect()
            })
            .unwrap_or_default();
        for g in all {
            self.create_brain(g);
        }
    }

    /// The brains of a location's things go with the location's world when it is freed (`ai` §3.4 rev 29: a
    /// location rebuilt from its world file has new brains, whose first idle-fidget check is due in their first
    /// update).
    pub fn drop_brains(&self, things: &[Guid]) {
        let Some(rpg) = self.ai_part() else { return };
        for &g in things {
            rpg.ai.ai.remove(g);
        }
    }

    /// The brain of one actor or player whose template names a readable AI class; nothing for another
    /// thing or one that has a brain.
    pub fn create_brain(&self, g: Guid) {
        let Some(rpg) = self.ai_part() else { return };
        if rpg.ai.ai.has_brain(g) {
            return;
        }
        type Plan = (AiConfig, Vec<[f32; 3]>, Option<[f32; 3]>);
        let plan: Option<Plan> = self
            .on(g, |r, ti, i| {
                let t = &r.world.things[ti];
                let (ta, tp) = (i.codex.type_value("ACTOR"), i.codex.type_value("PLAYER"));
                if Some(t.thing_type) != ta && Some(t.thing_type) != tp {
                    return None;
                }
                let name = t.ai.as_ref()?;
                let assets = vtm_formats::ent::InstallAssets::new(&i.fs, &i.res);
                let mut ld = vtm_formats::ent::Loader::new(&i.fs, &i.res, &assets, &i.tables);
                let class = ld.ai(name)?;
                let file = String::from_utf8_lossy(name).to_ascii_lowercase();
                let cfg = AiConfig::from_class(&file, class);
                let table = r.world.interest_points();
                let run: Vec<[f32; 3]> = vtm_game::ai::ped::interest_run(table, cfg.interest_num)
                    .iter()
                    .map(|p| p.position)
                    .collect();
                Some((cfg, run, table.first().map(|p| p.position)))
            })
            .flatten();
        if let Some((cfg, run, fly)) = plan {
            // `ai` §3.8 rev 11: the pose of the bring-alive is kept with the thing (a restored thing has it from
            // its saved record).
            self.on(g, |r, ti, _| {
                let t = &mut r.world.things[ti];
                if t.birth_pose.is_none() {
                    t.birth_pose = Some((t.rotation, t.position));
                }
            });
            rpg.ai.ai.create(self, g, Rc::new(cfg), run, fly);
        }
    }

    /// The AI after a saved game is loaded: the brains are fresh
    /// ([`Handle::create_brains`]); after the effects are restored, an actor with an `ef_frenzy` effect enters the
    /// frenzied mode, one with an effect of type 25 the afraid mode, one with an effect of type 32 the majesty mode, in
    /// that order (toward the effect's creator). The other effect modes are not re-entered, a pet is not linked again
    /// and a domination is not resumed (D). The master flag word is cleared by the load itself.
    pub fn ai_after_load(&self) {
        use vtm_game::ai::consts::{Mode, effect};
        let Some(rpg) = self.ai_part() else { return };
        for a in rpg.ai.ai.ids() {
            let fx = rpg.disc.effects(a);
            let table = &rpg.disc.effect_table;
            let of_kind = |k: i32| {
                fx.iter()
                    .find(|e| table.get(e.def).kind as i32 == k)
                    .map(|e| e.creator)
            };
            if fx
                .iter()
                .any(|e| table.get(e.def).name.eq_ignore_ascii_case("ef_frenzy"))
            {
                rpg.ai.ai.frenzy_started(self, a);
            }
            if let Some(c) = of_kind(effect::AFRAID) {
                rpg.ai.ai.enter_mode(self, a, Mode::Afraid, c);
            }
            if let Some(c) = of_kind(effect::MAJESTY) {
                rpg.ai.ai.enter_mode(self, a, Mode::Majesty, c);
            }
        }
    }

    /// Applies the game options to the AI flag word: each party cast-group bit set when its
    /// option (`CastHealing`, `CastBuff`, `CastDamage`, `CastSpecial`) is off and cleared when it is on; 0x100 and
    /// 0x200 follow `UseQuickDisc` and `UseQuickItems`. With the default options every one of these bits is clear.
    pub fn apply_ai_options(&self, o: &vtm_formats::config::GameOptions) {
        let Some(rpg) = self.ai_part() else { return };
        let on = |k: &str, d: bool| o.get(k).unwrap_or(d);
        let opts = vtm_game::ai::consts::AiOptions {
            use_quick_disc: on("UseQuickDisc", false),
            use_quick_items: on("UseQuickItems", false),
            cast_healing: on("CastHealing", true),
            cast_buff: on("CastBuff", true),
            cast_damage: on("CastDamage", true),
            cast_special: on("CastSpecial", true),
        };
        let mut st = self.st();
        let word = st.sys.codex.ai_main_flags as u32;
        st.sys.codex.ai_main_flags = rpg.ai.ai.main.with_options(word, &opts) as i32;
    }

    /// An actor's AI part of its update in the frame's thing updates (`animation` §14: its own work, the AI, then
    /// its actions; `ai` §4.3 rev 18, 19: after its own walk step, before the next thing's update): its brain
    /// ([`vtm_game::ai::Ai::update`]), then its attack ([`Handle::update_actor_attack`]); the orders of the player's
    /// clicks under way ([`Handle::update_items`]) come in the controlled character's update, after its brain
    /// (`items_done` notes it). The clips the brain starts are advanced by the thing's player update that follows.
    /// So a strike made in an actor's update comes before the decisions of the actors updated after it (O:
    /// `m6/pathtie_rand_probe22` frame 146, the hit of `scene:cnvt_3_1#7` before the chase of `#6`,
    /// `rand_walk22.tsv` group `ptev`). A thing that is not an actor or player does nothing here.
    pub fn update_actor(&self, g: Guid, controlled: Option<Guid>, items_done: &mut bool) {
        let actor = self
            .run(|r, i| {
                let (a, p) = (i.codex.type_value("ACTOR"), i.codex.type_value("PLAYER"));
                r.index_of(g).is_some_and(|ti| {
                    let ty = Some(r.world.things[ti].thing_type);
                    ty == a || ty == p
                })
            })
            .unwrap_or(false);
        if !actor {
            return;
        }
        if let Some(rpg) = self.ai_part()
            && rpg.ai.ai.has_brain(g)
            && DisciplineWorld::exists(self, g)
        {
            rpg.ai.ai.update(self, g);
        }
        if Some(g) == controlled {
            self.update_items();
            *items_done = true;
        }
        // `disciplines` §5.2 rev 17: the effect step, after the brain's think and before the action
        // (attack) and animation steps.
        if let Some(rpg) = self.rpg()
            && DisciplineWorld::exists(self, g)
        {
            rpg.disc.effect_step(self, g);
        }
        if DisciplineWorld::exists(self, g) {
            self.update_actor_attack(g);
        }
    }

    /// The walk order of an AI step at `speed`; a started walk chooses the standard
    /// motion, as `SendActorToPos` does. `goal`: the goal polygon the order brings and whether
    /// it takes the occupied-destination test (rev 9); `None`: the §6.1 search and the test.
    fn ai_walk_order(
        &self,
        a: Guid,
        p: [f32; 3],
        speed: f64,
        goal: Option<(PolyRef, bool)>,
        own: OwnPoint,
    ) -> (bool, Option<[f32; 3]>) {
        let mut st_guard = self.st();
        let st = &mut *st_guard;
        let (Some(run), Some(install), Some(clips)) =
            (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
        else {
            return (false, None);
        };
        let Some(ti) = run.index_of(a) else {
            return (false, None);
        };
        let dest = p.map(f64::from);
        // `movement` rev 28 §3.1 (V81): the border push works on the order's own point; for a thing's own
        // position it moves that thing (no sector or standing polygon update), for the walk home the stored home.
        let point = match own {
            OwnPoint::Copy => PushedPoint::Copy,
            OwnPoint::Thing(t) => run
                .index_of(t)
                .map_or(PushedPoint::Copy, PushedPoint::Thing),
            OwnPoint::Stored => PushedPoint::Stored,
        };
        let (res, moved) = match goal {
            Some((g, test)) => run
                .sim
                .order_ai_walk_on_point(ti, dest, g, speed, test, point),
            None => (run.sim.order_ai_walk(ti, dest, speed), None),
        };
        if moved.is_some()
            && let PushedPoint::Thing(o) = point
        {
            run.sync_thing_from_sim(o);
        }
        let moved = moved.map(|m| m.map(|v| v as f32));
        if res.is_ok() {
            let mut rng = st.rand.clone().expect("random generator");
            crate::game::request_standard(install, run, ti, clips, &mut rng);
            run.sync_from_sim();
            // `movement` rev 17 §6.1: an AI order that reaches the path search has ended the walker's current
            // action when that was not a walk (an attack's approach does not take the walker back from the new walk;
            // O `m6/ai_party` t 219: Wilhem's follow after the leash drop of his target); the end does not stop the
            // walker.
            drop(st_guard);
            self.end_other_actions(a);
            return (true, moved);
        }
        // `movement` rev 17 §6.1: an order the path search refuses has
        // already ended the walker's current action when that was not a walk; the end does not stop the walker.
        if matches!(res, Err(vtm_game::sim::walk::Refusal::Path(_))) {
            drop(st_guard);
            self.end_other_actions(a);
        }
        (false, moved)
    }

    /// An AI walk order at `pace`: the speed by the pace times the movement-speed factor, the
    /// order ([`Handle::ai_walk_order`]; `goal` as there) and, for the controlled character, the walk-target marker.
    fn ai_walk(
        &self,
        a: Guid,
        p: [f32; 3],
        pace: Pace,
        goal: Option<(PolyRef, bool)>,
        own: OwnPoint,
    ) -> (bool, Option<[f32; 3]>) {
        // `ai` §3.3: every action of a restrained actor is refused, its walk orders included.
        if p.iter().any(|v| !v.is_finite()) || self.rpg_flag(a, Flag::Restrained) {
            return (false, None);
        }
        let from = DisciplineWorld::position(self, a);
        let speed = self
            .on(a, |r, ti, _| {
                let m = &r.sim.things[ti];
                let far = dist(from, p) > 300.0;
                match pace {
                    Pace::Walk => m.walk_speed,
                    Pace::Run => m.run_speed,
                    Pace::ByDistance if far => m.run_speed,
                    Pace::ByDistance => m.walk_speed,
                }
            })
            .unwrap_or(150.0);
        // `movement` §3.1: an AI order's speed is multiplied by the actor's movement-speed factor (the active effect
        // of type 17, 1 without one), as the player's orders are.
        let factor = f64::from(vtm_game::rpg::combat::world::CombatWorld::effect_value(
            self,
            a,
            vtm_game::rpg::combat::types::EffectType::MoveSpeed,
        ));
        let speed = if factor.is_finite() && factor > 0.0 {
            speed * factor
        } else {
            speed
        };
        // `movement` §3.1: an AI order is refused when its destination is occupied (rev 9: every AI order but
        // the pursuit's walk) and a destination on a region's border is pushed into the region (`ai` §8.3 rev 14,
        // O for the dazed step).
        let (accepted, moved) = self.ai_walk_order(a, p, f64::from(speed as f32), goal, own);
        // `world` §13.5 item 1 rev 9: an accepted walk order the controlled character's own AI gives it
        // starts the walk-target marker at the walk's target point after the order's path adjustment.
        if accepted {
            self.on(a, |r, ti, _| {
                if r.controlled() == Some(ti)
                    && let Some(dest) = r.sim.walk(ti).map(|w| w.dest())
                {
                    // Rev 10: the marker lies in the plane of the target polygon (its plane normal, not the
                    // vertical; on a level floor the two coincide).
                    let given = goal.and_then(|(g, _)| r.sim.nav.polygon(g).map(|q| q.normal));
                    let n = given
                        .or_else(|| r.sim.target_normal(ti, dest))
                        .unwrap_or([0.0, 0.0, 1.0]);
                    r.scene.queued.start_walk_marker(dest, n);
                }
            });
        }
        (accepted, moved)
    }

    pub(crate) fn ai_shape(&self, t: Guid) -> Shape {
        use vtm_game::sim::walk::stub::ShapeKind;
        self.on(t, |r, ti, _| {
            let m = &r.sim.things[ti];
            match m.shape {
                ShapeKind::None => Shape::None,
                ShapeKind::Sphere => Shape::Sphere {
                    radius: m.radius as f32,
                },
                ShapeKind::Cylinder => Shape::Cylinder {
                    radius: m.radius as f32,
                    height: m.height as f32,
                },
                // `movement` §2: the box of shape 3 is the stored model bounds in the thing's own axes; the
                // reach test takes its vertical extent [z + box bottom, z + box top] and the
                // radius rules keep the thing's radius. A box thing without a model is shape 0.
                ShapeKind::Box => match m.bbox {
                    Some((lo, hi)) => Shape::Box {
                        min: lo.map(|v| v as f32),
                        max: hi.map(|v| v as f32),
                        axes: m.axes.map(|a| a.map(|v| v as f32)),
                        radius: m.radius as f32,
                    },
                    None => Shape::None,
                },
            }
        })
        .unwrap_or(Shape::None)
    }

    /// The weapon animation type w of `animation` §9.1 for an actor in its current AI mode.
    fn weapon_type_now(&self, a: Guid) -> i32 {
        // `animation` §9.1 step 1: the weapon type counts for the player whatever its AI's mode (O `m5/newgame`:
        // the new game's Christof, wielding the broadsword, idles with `chrisidle_sword`).
        let player = self
            .on(a, |r, ti, _| {
                matches!(r.world.things[ti].key, vtm_game::world::Key::Player(_))
            })
            .unwrap_or(false);
        let enemy = self
            .ai_part()
            .and_then(|r| r.ai.ai.mode(a))
            .is_some_and(|m| m == vtm_game::ai::Mode::Enemy);
        if !enemy && !player {
            return 0;
        }
        self.wielded_anim_type(a).unwrap_or(0)
    }

    /// The animation type (template modifier 40) of the weapon the actor wields.
    pub fn wielded_anim_type(&self, a: Guid) -> Option<i32> {
        self.on(a, |r, ti, i| {
            let w = r.world.things[ti].wielded.clone()?;
            let mods =
                vtm_game::world::modifiers::collect_template(w.as_bytes(), &i.tables.templates)
                    .ok()?;
            vtm_game::world::modifiers::find(&mods, 40).map(|m| m.int())
        })
        .flatten()
    }
}

impl AiWorld for Handle {
    fn now_ms(&self) -> u64 {
        DisciplineWorld::now_ms(self)
    }

    fn next_rand(&self) -> u32 {
        let rand = self.st().rand.clone();
        rand.map_or(0, |mut r| r.next_rand())
    }

    fn main_flags(&self) -> u32 {
        self.st().sys.codex.ai_main_flags as u32
    }

    fn exists(&self, t: Id) -> bool {
        DisciplineWorld::exists(self, t)
    }

    fn is_actor(&self, t: Id) -> bool {
        DisciplineWorld::is_actor(self, t)
    }

    fn is_player_character(&self, t: Id) -> bool {
        DisciplineWorld::is_player_character(self, t)
    }

    fn has_sector(&self, t: Id) -> bool {
        self.on(t, |r, ti, _| r.world.things[ti].sector.is_some())
            .unwrap_or(false)
    }

    fn position(&self, t: Id) -> [f32; 3] {
        DisciplineWorld::position(self, t)
    }

    fn shape(&self, t: Id) -> Shape {
        self.ai_shape(t)
    }

    fn yaw(&self, t: Id) -> f32 {
        self.on(t, |r, ti, _| {
            r.world.things[ti].reported_orientation()[2] as f32
        })
        .unwrap_or(0.0)
    }

    fn set_yaw(&self, t: Id, yaw: f32) {
        if !yaw.is_finite() {
            return;
        }
        self.on(t, |r, ti, _| {
            // A facing restored unchanged keeps the whole
            // orientation: the actor reports its plain angles, not an upright rebuild.
            let now = r.world.things[ti].reported_orientation()[2];
            let d = (f64::from(yaw) - now).rem_euclid(360.0);
            if d.min(360.0 - d) < 1e-3 {
                return;
            }
            r.world.things[ti].rotation = crate::game::facing_matrix(f64::from(yaw));
            r.world.things[ti].euler = None;
            r.sim.things[ti].yaw = f64::from(yaw);
        });
    }

    fn birth_pose(&self, t: Id) -> ([f32; 3], [f32; 3]) {
        self.on(t, |r, ti, _| {
            let th = &r.world.things[ti];
            match th.birth_pose {
                Some((rows, pos)) => (
                    pos,
                    vtm_game::world::orient::reported(&rows).map(|v| v as f32),
                ),
                None => (th.position, th.reported_orientation().map(|v| v as f32)),
            }
        })
        .unwrap_or_default()
    }

    fn angles(&self, t: Id) -> [f32; 3] {
        self.on(t, |r, ti, _| {
            r.world.things[ti].reported_orientation().map(|v| v as f32)
        })
        .unwrap_or([0.0; 3])
    }

    // `ai` §4.6 rev 10, `load` §8.3 rev 8: the facing restore at home sets the rotation to R_rt, the
    // `camera` §1.2 composition of the reported angles of the bring-alive rotation; the position is kept.
    fn set_rotation_of_angles(&self, t: Id, angles: [f32; 3]) {
        // `natives actor` §7.3, `ai` §3.3: a restrained actor starts no action and its AI does not act (O:
        // `m6/busystep_probe12`, the restrained szlachta keep their scene-file angles).
        if angles.iter().any(|v| !v.is_finite()) || self.rpg_flag(t, Flag::Restrained) {
            return;
        }
        self.on(t, |r, ti, _| {
            let m = vtm_game::world::orient::matrix_of_composition(angles);
            r.keep_rotation(ti, m, None);
        });
    }

    fn face(&self, a: Id, p: [f32; 3]) {
        DisciplineWorld::face(self, a, p);
    }

    fn actors_within(&self, of: Id, centre: [f32; 3], radius: f32) -> Vec<Id> {
        let Some(rpg) = self.ai_part() else {
            return Vec::new();
        };
        let start = self.on(of, |r, ti, _| r.sim.things[ti].sector).flatten();
        let sectors: Option<Vec<u32>> = start.and_then(|s| {
            rpg.ai
                .sight
                .borrow()
                .as_ref()
                .map(|l| l.sphere_sectors(s, centre, radius))
        });
        let Some(sectors) = sectors else {
            return Vec::new();
        };

        // §5.6 rev 8: the collected sectors in collection order, within a sector its things in list order, the thing
        // that entered the sector most recently first; filtered things take no place.
        let cands: Vec<(Guid, [f32; 3])> = self
            .run(|r, i| {
                let (ta, tp) = (i.codex.type_value("ACTOR"), i.codex.type_value("PLAYER"));
                let lists = r.sim.sector_lists();
                let mut out = Vec::new();
                for &s in &sectors {
                    for ti in lists.recent_first(s) {
                        let Some(t) = r.world.things.get(ti) else {
                            continue;
                        };
                        if r.gone[ti]
                            || (Some(t.thing_type) != ta && Some(t.thing_type) != tp)
                            || r.sim.things[ti].disable_collide
                            || r.sim.things[ti].sector != Some(s)
                        {
                            continue;
                        }
                        out.push((r.guid(ti), t.position));
                    }
                }
                out
            })
            .unwrap_or_default();
        // At most 256 kept: when more are found, a later one takes the place (index) of the farthest kept one.
        let mut found: Vec<(f32, Guid)> = Vec::new();
        for (g, p) in cands {
            if !sphere_meets(self.ai_shape(g), p, centre, radius) {
                continue;
            }
            let d = dist(p, centre);
            if found.len() < 256 {
                found.push((d, g));
            } else if let Some((k, _)) = found
                .iter()
                .enumerate()
                .max_by(|x, y| x.1.0.total_cmp(&y.1.0))
                .filter(|(_, f)| d < f.0)
            {
                found[k] = (d, g);
            }
        }
        found.into_iter().map(|(_, g)| g).collect()
    }

    fn line_of_sight(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        self.ai_part()
            .and_then(|r| r.ai.sight.borrow().as_ref().map(|l| l.clear(from, to)))
            .unwrap_or(true)
    }

    fn floor_below(&self, p: [f32; 3], depth: f32) -> Option<f32> {
        self.ai_part()?
            .ai
            .sight
            .borrow()
            .as_ref()?
            .floor_below(p, depth)
    }

    fn flag(&self, a: Id, f: AiFlag) -> bool {
        match f {
            AiFlag::Dead => self.rpg_flag(a, Flag::Dead),
            AiFlag::Restrained => self.rpg_flag(a, Flag::Restrained),
            AiFlag::TalkTo => self.rpg_flag(a, Flag::TalkTo),
            AiFlag::Neutral => self.rpg_flag(a, Flag::Neutral),
            AiFlag::Feeding => self.rpg_flag(a, Flag::Feeding),
            AiFlag::Conversation => self.af2(a, "CONVERSATION"),
            AiFlag::AiPaused => self.af(a, "AIPAUSED"),
            AiFlag::StartHidden => self.af(a, "STARTHIDDEN"),
            AiFlag::Party => self.af(a, "PARTY"),
            AiFlag::AiNoReturnHome => self.af(a, "AINORETURNHOME"),
            AiFlag::Summoned => self.af(a, "SUMMONED"),
        }
    }

    fn set_flag(&self, a: Id, f: AiFlag, on: bool) {
        match f {
            AiFlag::Dead => self.set_rpg_flag(a, Flag::Dead, on),
            AiFlag::Restrained => self.set_rpg_flag(a, Flag::Restrained, on),
            AiFlag::TalkTo => self.set_rpg_flag(a, Flag::TalkTo, on),
            AiFlag::Neutral => self.set_rpg_flag(a, Flag::Neutral, on),
            AiFlag::Feeding => self.set_rpg_flag(a, Flag::Feeding, on),
            AiFlag::Conversation => {}
            AiFlag::AiPaused => self.set_af(a, "AIPAUSED", on),
            AiFlag::StartHidden => self.set_af(a, "STARTHIDDEN", on),
            AiFlag::Party => self.set_af(a, "PARTY", on),
            AiFlag::AiNoReturnHome => self.set_af(a, "AINORETURNHOME", on),
            AiFlag::Summoned => self.set_af(a, "SUMMONED", on),
        }
    }

    fn team(&self, a: Id) -> i32 {
        self.on(a, |r, ti, _| r.world.things[ti].team).unwrap_or(-1)
    }

    fn actor_kind(&self, a: Id) -> ActorKind {
        DisciplineWorld::actor_kind(self, a)
    }

    fn health(&self, a: Id) -> f32 {
        ActorStats::health(self, a)
    }

    fn max_health(&self, a: Id) -> f32 {
        ActorStats::max_health(self, a)
    }

    fn pools(&self, a: Id) -> Pools {
        let s = |k| ActorStats::stat(self, a, Layer::Current, k);
        Pools {
            blood: s(6),
            bloodpool: s(16),
            mana: s(17),
            manapool: s(18),
        }
    }

    /// `ai` §7.1 rev 29 "Inputs of the rating": the current stats and soaks (against damage types 0 and 1), the
    /// current maximum health, the current weapon (the template's default weapon when no weapon item is held) in its
    /// current attack mode, the generation, and every discipline instance (level −1 included).
    fn power_parts(&self, a: Id) -> vtm_game::ai::world::PowerParts {
        let s = |k| ActorStats::stat(self, a, Layer::Current, k);
        let soak = |t| ActorStats::soak(self, a, Layer::Current, t);
        let weapon = self
            .current_attack_mode(a)
            .map(|m| (m.damage as f32, m.accuracy));
        let discipline_levels = self
            .rpg()
            .map(|r| r.disc.instances(a).iter().map(|i| i.level).collect())
            .unwrap_or_default();
        vtm_game::ai::world::PowerParts {
            soak_normal: soak(0),
            soak_lethal: soak(1),
            strength: s(0),
            dexterity: s(1),
            stamina: s(2),
            max_health: ActorStats::max_health(self, a),
            weapon,
            generation: s(9) as i32,
            discipline_levels,
        }
    }

    fn effect_value(&self, a: Id, effect_type: i32) -> f32 {
        // `console` rev 5 §7: a level `setdetect` / `sethide` set stays until the next recompute.
        if let Ok(k) = u32::try_from(effect_type)
            && let Some(v) = self.0.console_settings.borrow().level_override(a, k)
        {
            return v;
        }
        let Some(r) = self.rpg() else { return 0.0 };
        match u32::try_from(effect_type) {
            Ok(k) => r.disc.effects_value(a, k, 0),
            Err(_) => 0.0,
        }
    }

    fn has_effect(&self, a: Id, effect_type: i32) -> bool {
        let Some(r) = self.rpg() else { return false };
        r.disc
            .effects(a)
            .iter()
            .any(|e| r.disc.effect_table.get(e.def).kind as i32 == effect_type)
    }

    fn feeder_of(&self, t: Id) -> Id {
        self.rpg().and_then(|r| r.disc.feeder_of(t)).unwrap_or(0)
    }

    fn start_effect(&self, a: Id, name: &str, duration_ms: u32, value: f32, creator: Id) {
        if let Some(r) = self.rpg() {
            r.disc.start_effect(
                self,
                a,
                name,
                vtm_script::natives::actor::Magnitude::Value(value),
                duration_ms as i32,
                creator,
            );
        }
    }

    fn end_effects(&self, a: Id, effect_type: i32) {
        let Some(r) = self.rpg() else { return };
        let ids: Vec<i32> = r
            .disc
            .effects(a)
            .iter()
            .filter(|e| r.disc.effect_table.get(e.def).kind as i32 == effect_type)
            .map(|e| e.id)
            .collect();
        for id in ids {
            r.disc
                .remove_effect(self, a, &vtm_script::natives::actor::EffectKey::Id(id));
        }
    }

    fn controlled(&self) -> Id {
        self.run(|r, _| r.controlled().map_or(0, |p| r.guid(p)))
            .unwrap_or(0)
    }

    fn party(&self) -> Vec<Id> {
        self.run(|r, _| r.world.party.iter().map(|&p| r.guid(p)).collect())
            .unwrap_or_default()
    }

    fn party_active(&self, a: Id) -> bool {
        // `party` §2.5, `ai` §11.3: a member with the follow flag (4096 of the second actor flag word); the
        // flag counts only for members, so a non-member is never active.
        self.rpg().is_some_and(|r| r.party.follows(a))
    }

    fn stance(&self, a: Id) -> Stance {
        // The stance of the member's party slot; neutral for a non-member.
        self.rpg().map_or(Stance::Neutral, |r| r.party.stance(a))
    }

    fn busy(&self, a: Id) -> bool {
        DisciplineWorld::now_ms(self) < DisciplineWorld::action_time(self, a)
            || self.combat_busy_for_ai(a)
    }

    fn busy_time(&self, a: Id) -> u64 {
        DisciplineWorld::action_time(self, a)
    }

    fn improved_movement(&self) -> bool {
        self.run(|r, _| r.sim.improved_movement()).unwrap_or(false)
    }

    fn overlaps(&self, a: Id, p: [f32; 3]) -> bool {
        self.on(a, |r, ti, _| {
            r.sim.party_spot_taken(ti, p.map(f64::from), &r.world.party)
        })
        .unwrap_or(false)
    }

    fn walking(&self, a: Id) -> bool {
        self.on(a, |r, ti, _| r.sim.walk(ti).is_some())
            .unwrap_or(false)
    }

    fn action(&self, a: Id) -> Action {
        match self.combat_action_target(a) {
            Some(t) => Action {
                kind: ActionKind::Attack,
                target: t,
            },
            // `ai` §5.2 rev 30: a discipline cast's action, to the end of its cast motion.
            None if self.rpg().is_some_and(|r| {
                r.disc.casting(
                    a,
                    DisciplineWorld::now_ms(self),
                    DisciplineWorld::action_time(self, a),
                )
            }) =>
            {
                Action {
                    kind: ActionKind::Cast,
                    target: 0,
                }
            }
            None => Action::default(),
        }
    }

    fn has_weapon(&self, a: Id) -> bool {
        self.on(a, |r, ti, _| r.world.things[ti].wielded.is_some())
            .unwrap_or(false)
    }

    fn in_reach(&self, a: Id, target: Id) -> bool {
        self.combat_in_reach(a, target)
    }

    fn ranged_weapon(&self, a: Id) -> bool {
        self.current_attack_mode(a).is_some_and(|m| m.is_ranged())
    }

    // `hud` §15.3 rev 5: a magazine, no loaded round and a failed reload from the inventory.
    fn out_of_ammo(&self, a: Id) -> bool {
        self.rpg()
            .is_some_and(|r| r.combat.combat.out_of_ammo(self, a))
    }

    // `hud` §15.3 rev 5, `ai` rev 20 §11.2, `items` rev 16 §4.4: a player-kind member tries, in
    // inventory order (newest first, §3.1, any location; the hand is not part of it), each weapon other than the
    // wielded one whose current mode is not ranged, has no magazine or holds loaded rounds, and takes the first one it
    // can switch to (`ItemWorld::try_switch_weapon`); a try that ends the search (taking off refused, undone) ends it.
    fn switch_to_loaded_weapon(&self, a: Id) -> bool {
        use vtm_game::rpg::items::Place;
        use vtm_game::rpg::items::data::thing_type::WEAPON;
        let Some(r) = self.rpg() else {
            return false;
        };
        for item in r.items.inventory(a) {
            let Some(it) = r.items.item(item) else {
                continue;
            };
            if it.template.thing_type != Some(WEAPON)
                || matches!(it.place, Place::Worn { .. } | Place::Hand { .. })
            {
                continue;
            }
            let Some(data) = self
                .on_record(item, |rr, ti, _| rr.world.things[ti].modifiers.clone())
                .map(|m| vtm_game::rpg::combat::data::WeaponData::from_mods(&m))
            else {
                continue;
            };
            if !r.combat.combat.switchable_weapon(item, &data) {
                continue;
            }
            match r.items.try_switch_weapon(a, item) {
                vtm_game::rpg::items::SwitchTry::Switched => return true,
                vtm_game::rpg::items::SwitchTry::Ended => return false,
                vtm_game::rpg::items::SwitchTry::Refused => {}
            }
        }
        false
    }

    // `hud` §15.3 rev 5: `RPG_OUTOFAMMO` ("%A is out of ammo!", `%A` the member's name) in its own colour.
    fn log_line(&self, a: Id, key: &str) {
        let Some(text) = self.string_table(key.as_bytes()) else {
            return;
        };
        let name = self
            .rpg()
            .map(|r| vtm_game::rpg::party::PartyHost::name(&r.party.host, a))
            .unwrap_or_default();
        let line = String::from_utf8_lossy(&text).replacen("%A", &name, 1);
        let [r, g, b] =
            vtm_game::ui::hud::line_colour(key).unwrap_or(vtm_game::ui::hud::LOG_BOX_COLOUR);
        self.log_print(
            line.as_bytes(),
            Some(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)),
        );
    }

    // `ai` §11.2 rev 8 (sideways move): a ranged current mode, the target within the mode's largest distance
    // (the reach test of `combat` §3.2 with that distance) and the line of fire to it not clear.
    fn out_of_line_of_fire(&self, a: Id, target: Id) -> bool {
        self.ranged_weapon(a)
            && self.combat_in_reach(a, target)
            && !self.line_of_fire_clear(a, target)
    }

    fn walk_to(&self, a: Id, p: [f32; 3], pace: Pace) -> bool {
        self.ai_walk(a, p, pace, None, OwnPoint::Copy).0
    }

    fn walk_on(&self, a: Id, p: [f32; 3], goal: Floor, pace: Pace, occupied_test: bool) -> bool {
        let g = PolyRef {
            sector: goal.sector,
            surface: goal.surface,
        };
        self.ai_walk(a, p, pace, Some((g, occupied_test)), OwnPoint::Copy)
            .0
    }

    // `movement` rev 28 §3.1 (V81): an order to a thing's own position, whose border push moves that thing.
    fn walk_on_thing(&self, a: Id, t: Id, goal: Floor, pace: Pace, occupied_test: bool) -> bool {
        let g = PolyRef {
            sector: goal.sector,
            surface: goal.surface,
        };
        let p = AiWorld::position(self, t);
        self.ai_walk(a, p, pace, Some((g, occupied_test)), OwnPoint::Thing(t))
            .0
    }

    // `movement` rev 28 §3.1: the walk home is given the stored home position
    // itself; the pushed point is handed back to be stored.
    fn walk_on_stored(
        &self,
        a: Id,
        p: [f32; 3],
        goal: Floor,
        pace: Pace,
        occupied_test: bool,
    ) -> (bool, Option<[f32; 3]>) {
        let g = PolyRef {
            sector: goal.sector,
            surface: goal.surface,
        };
        self.ai_walk(a, p, pace, Some((g, occupied_test)), OwnPoint::Stored)
    }

    // `ai` §6.3 rev 21, `movement` rev 13 §3.1: the point beside the controlled character.
    fn point_beside(&self, a: Id, c: Id) -> [f32; 3] {
        self.run(|r, _| {
            let (ai, ci) = (r.index_of(a)?, r.index_of(c)?);
            Some(r.sim.point_beside(ai, ci).map(|v| v as f32))
        })
        .flatten()
        .unwrap_or_else(|| AiWorld::position(self, c))
    }

    // `ai` §4.3 rev 15: the chase point's floor, the §9.2 ray with the target's shape and sector.
    fn floor_as(&self, t: Id, p: [f32; 3]) -> Option<Floor> {
        if p.iter().any(|v| !v.is_finite()) {
            return None;
        }
        self.on(t, |r, ti, _| r.sim.floor_as(ti, p.map(f64::from)))
            .flatten()
            .map(|g| Floor {
                sector: g.sector,
                surface: g.surface,
            })
    }

    // `movement` §3.1 rev 11: the destination search of an AI order with the extra reach `extra`.
    fn destination_floor(&self, a: Id, p: [f32; 3], extra: f32) -> Option<Floor> {
        if p.iter().any(|v| !v.is_finite()) {
            return None;
        }
        self.on(a, |r, ti, _| {
            r.sim
                .destination_floor(ti, p.map(f64::from), f64::from(extra))
        })
        .flatten()
        .map(|g| Floor {
            sector: g.sector,
            surface: g.surface,
        })
    }

    // `movement` §3.1 rev 11: an interest point's polygon, the §6.1 rule in the point's own sector.
    fn point_floor(&self, p: [f32; 3]) -> Option<Floor> {
        if p.iter().any(|v| !v.is_finite()) {
            return None;
        }
        self.run(|r, _| r.sim.point_floor(p.map(f64::from)))
            .flatten()
            .map(|g| Floor {
                sector: g.sector,
                surface: g.surface,
            })
    }

    fn floor_height(&self, f: Floor, p: [f32; 3]) -> Option<f32> {
        let g = PolyRef {
            sector: f.sector,
            surface: f.surface,
        };
        self.run(|r, _| {
            r.sim
                .nav
                .polygon(g)
                .and_then(|q| q.plane_z(f64::from(p[0]), f64::from(p[1])))
        })
        .flatten()
        .map(|z| z as f32)
    }

    // `ai` §10.2, `movement` §3.1 rev 11: the flyers' move is no walk order: a straight leg at the run
    // speed to the interest point with the point's polygon, no occupied test, no path search, no border push.
    fn fly_to(&self, a: Id, p: [f32; 3]) -> bool {
        if p.iter().any(|v| !v.is_finite()) || self.rpg_flag(a, Flag::Restrained) {
            return false;
        }
        let goal = self.point_floor(p).map(|f| PolyRef {
            sector: f.sector,
            surface: f.surface,
        });
        let factor = f64::from(vtm_game::rpg::combat::world::CombatWorld::effect_value(
            self,
            a,
            vtm_game::rpg::combat::types::EffectType::MoveSpeed,
        ));
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(install), Some(clips)) =
            (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
        else {
            return false;
        };
        let Some(ti) = run.index_of(a) else {
            return false;
        };
        let speed = run.sim.things[ti].run_speed;
        let speed = if factor.is_finite() && factor > 0.0 {
            speed * factor
        } else {
            speed
        };
        let ok = run
            .sim
            .fly_straight(ti, p.map(f64::from), goal, f64::from(speed as f32))
            .is_ok();
        if ok {
            let mut rng = st.rand.clone().expect("random generator");
            crate::game::request_standard(install, run, ti, clips, &mut rng);
            run.sync_from_sim();
        }
        ok
    }

    // `movement` rev 28 §9.2 "Stored, not looked up" (V81): the stored standing polygon as it is.
    fn stored_floor(&self, t: Id) -> Option<Floor> {
        self.on(t, |r, ti, _| r.sim.things[ti].standing)
            .flatten()
            .map(|g| Floor {
                sector: g.sector,
                surface: g.surface,
            })
    }

    // `ai` §4.3 rev 15: the target's standing polygon brought up to date at the decision.
    fn standing_floor(&self, t: Id) -> Option<Floor> {
        self.on(t, |r, ti, _| r.sim.refresh_standing(ti))
            .flatten()
            .map(|g| Floor {
                sector: g.sector,
                surface: g.surface,
            })
    }

    fn stop(&self, a: Id) {
        vtm_game::services::thing::Movement::stop_move(self, a);
    }
    fn cancel_action(&self, a: Id) {
        self.combat_cancel(a);
    }

    fn attack(&self, a: Id, target: Id, alt: bool) -> bool {
        self.combat_attack(a, target, alt)
    }

    fn cast(&self, a: Id, discipline: &str, target: Id) -> bool {
        let Some(r) = self.rpg() else { return false };
        let t = if target == 0 {
            CastTarget::None
        } else {
            CastTarget::Thing(target)
        };
        r.disc
            .request_cast(
                self,
                a,
                discipline,
                t,
                vtm_game::rpg::disciplines::CastOptions {
                    walk: true,
                    ..Default::default()
                },
            )
            .is_ok()
    }

    fn feed(&self, a: Id, victim: Id) -> bool {
        self.rpg().is_some_and(|r| r.disc.feed(self, a, victim))
    }

    fn play_idle(&self, a: Id) -> Option<u32> {
        // The idle fidget (`ai` §3.4; since rev 13 the only source of the idle motion, the wake-up requesting the
        // standard motion). `animation` rev 7 §9.4: an idle clip follows a hit only through the idle fidget.
        // `ai` §3.3: a restrained actor starts nothing (O: `m6/busystep_probe12`, the restrained szlachta keep
        // `szlachtastand2`).
        if AiWorld::busy(self, a) || self.rpg_flag(a, Flag::Restrained) {
            return None;
        }
        // `animation` §9.3 rev 9: the first identity the set has of 49 + u (a carried special item), 49 + w,
        // 49; none: nothing is requested and the fidget still counts.
        let w = self.weapon_type_now(a);
        let wielded = self.wielded_anim_type(a);
        let carry_special = self.rpg().is_some_and(|r| {
            r.items.hand(a).is_some_and(|i| {
                r.items.flags(i) & vtm_game::rpg::items::data::flag::CARRYSPECIAL != 0
            })
        });
        let has = self
            .on(a, |r, ti, _| {
                r.anims[ti].as_ref().and_then(|x| x.set.clone())
            })
            .flatten();
        let set = has?;
        let m = vtm_game::anim::motion::idle_motion(
            |m| !set.run(m, false).is_empty(),
            Some(wielded.unwrap_or(0)),
            w != 0,
            carry_special,
        )?;
        let ms =
            vtm_game::services::thing::Animation::play_motion(self, a, i32::from(m), true, 30.0);
        (ms >= 0).then_some(ms as u32)
    }

    fn request_standard(&self, a: Id, enemy: bool) {
        // `ai` §3.5 rev 13: the wake-up requests the standard motion on the base layer (a standing clip runs on,
        // an idle fidget is cut; neither the master pause nor `THING_AF_AIPAUSED` matters).
        let mut st = self.st();
        let st = &mut *st;
        let (Some(run), Some(install), Some(clips)) =
            (st.running.as_mut(), st.install.as_ref(), st.clips.as_mut())
        else {
            return;
        };
        let Some(ti) = run.index_of(a) else {
            return;
        };
        let mut rng = st.rand.clone().expect("random generator");
        crate::game::request_standard_as(install, run, ti, clips, &mut rng, enemy);
    }

    fn play_awaken(&self, a: Id) -> Option<u32> {
        let ms = vtm_game::services::thing::Animation::play_motion(self, a, AWAKEN, false, 30.0);
        (ms >= 0).then_some(ms as u32)
    }

    fn bark(&self, a: Id, word: &str) {
        if let Some(ev) = vtm_formats::ent::foley::event_of(word.as_bytes()) {
            self.play_foley_event(a, i32::from(ev.index()));
            self.net_send_foley(a, a, i32::from(ev.index()));
        }
    }

    // `natives misc` rev 6 §3: the control change of a possession or domination flashes the new controlled
    // character's white selection shell. `ai` rev 26 §8.5: the possessed actor becomes the viewer and the camera
    // follows it, whether or not it is a party member; control given back to the controlled character ends that.
    // (The panes and the player's orders are not moved to it: VERIFICATION Q580.)
    fn give_control(&self, to: Id) {
        self.run(|r, i| {
            let back = r.controlled().map(|ti| r.guid(ti)) == Some(to);
            r.possessed_viewer = (!back).then_some(to);
            if let Some(ti) = r.viewer() {
                let mut camera = std::mem::take(&mut r.camera);
                camera.set_followed(
                    &crate::game::View::of(r, i),
                    vtm_game::camera::ThingId(ti as u32),
                );
                r.camera = camera;
            }
        });
        self.selection_shell(to);
    }

    fn awaken(&self, a: Id, cause: Id) {
        self.post(vtm_script::events::Event::awaken(a, cause));
    }

    fn disciplines(&self, a: Id) -> Vec<DiscInfo> {
        let Some(r) = self.rpg() else {
            return Vec::new();
        };
        // `ai` rev 12 §7.2: the actor's discipline order, the most recently learned first (the instances are kept
        // in the order they were gained).
        r.disc
            .instances(a)
            .iter()
            .rev()
            .filter(|i| i.level >= 0)
            .map(|i| {
                let d = r.disc.catalogue.get(i.def);
                DiscInfo {
                    name: d.name.clone(),
                    ai_type: d.ai_type as i32,
                    level: i.level,
                    cost: d.costs[i.level.clamp(0, 4) as usize] as f32,
                    min_dist: d.min_dist,
                    max_dist: d.max_dist,
                    quick_slot: (i.slot >= 0).then_some(i.slot),
                    flags: d.flags,
                }
            })
            .collect()
    }

    fn learn_discipline(&self, a: Id, name: &str, level: i32, slot: Option<i32>) {
        if let Some(r) = self.rpg() {
            r.disc.learn(a, name, level);
            if let Some(s) = slot {
                r.disc.set_discipline_slot(a, name, s);
            }
        }
    }

    fn number_quick_slots(&self, a: Id) {
        if let Some(r) = self.rpg() {
            r.disc.number_quick_slots(a);
        }
    }
}

impl Handle {
    fn af(&self, a: Guid, n: &str) -> bool {
        self.on(a, |r, ti, i| {
            r.world.things[ti].actor_flags & i.codex.actor_flag(n) != 0
        })
        .unwrap_or(false)
    }

    fn set_af(&self, a: Guid, n: &str, on: bool) {
        self.on(a, |r, ti, i| {
            let bit = i.codex.actor_flag(n);
            if on {
                r.world.things[ti].actor_flags |= bit;
            } else {
                r.world.things[ti].actor_flags &= !bit;
            }
        });
    }

    pub(crate) fn af2(&self, a: Guid, n: &str) -> bool {
        let v = self
            .run(|_, i| i.codex.actor_flag2_value(n).unwrap_or(0))
            .unwrap_or(0);
        let w = self
            .st()
            .sys
            .actor
            .ext
            .get(&a)
            .and_then(|e| e.flags2)
            .unwrap_or(0);
        v != 0 && w & v != 0
    }
}

impl Handle {
    /// The current attack mode of the actor's wielded weapon.
    fn current_attack_mode(&self, a: Id) -> Option<vtm_game::rpg::combat::data::AttackMode> {
        let r = self.rpg()?;
        let w = vtm_game::rpg::combat::CombatWorld::weapon(self, a);
        if w == 0 {
            return None;
        }
        let (data, m) = r.combat.combat.current_mode(self, w)?;
        Some(data.modes[m].clone())
    }

    /// The line of fire from the attacker to the target: the segment from the attacker's position
    /// raised by its aim height h to the aim point P (the target's position raised by its h) crosses no level surface
    /// (the line test of `movement` §5.1, §5.3) and no collision shape of another actor, player or prop (§5.4; not
    /// `THING_FLAG_DISABLECOLLIDE` things), as a shot would be stopped.
    pub(crate) fn line_of_fire_clear(&self, a: Id, target: Id) -> bool {
        use vtm_game::rpg::combat::CombatWorld;
        use vtm_game::sim::collide::{Body, query::ray_body};
        use vtm_game::sim::walk::stub::ThingType;
        let lift = |t: Id| {
            let mut p = CombatWorld::position(self, t);
            p[2] += CombatWorld::shape(self, t).aim_height();
            p.map(f64::from)
        };
        let (o, q) = (lift(a), lift(target));
        let d = [q[0] - o[0], q[1] - o[1], q[2] - o[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if len == 0.0 || !len.is_finite() {
            return true;
        }
        let u = d.map(|x| x / len);
        self.run(|r, _| {
            let (Some(ai), Some(ti)) = (r.index_of(a), r.index_of(target)) else {
                return true;
            };
            let hint = r.sim.things[ai].sector;
            if r.geo.line_test(hint, o, u, len).is_some() {
                return false;
            }
            !r.sim.things.iter().enumerate().any(|(k, m)| {
                k != ai
                    && k != ti
                    && !r.gone[k]
                    && m.sector.is_some()
                    && !m.disable_collide
                    && matches!(
                        m.ttype,
                        ThingType::Actor | ThingType::Player | ThingType::Prop
                    )
                    && ray_body(&Body::of(m, m.pos), o, u, len).is_some()
            })
        })
        .unwrap_or(true)
    }
}
