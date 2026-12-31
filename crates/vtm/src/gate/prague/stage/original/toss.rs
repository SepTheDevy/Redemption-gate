//! Orsi and Christof at the window of the office. The original runs this scene by the clock as
//! soon as Orsi falls, not as a talk. Here the talk that was written for it sets the lines, and
//! waits where the clip needs its time.
use super::*;
use vtm_game::services::thing::Animation;
use vtm_script::natives::actor::ActorPort;

const ORSI: usize = 106;
const WINDOW: usize = 101;
const EDGE: usize = 98;
/// Where he sinks.
const POOL: usize = 102;
const LIFT: usize = 103;
/// Both clips of the struggle run at half speed.
const SLOW: f32 = 15.;
const SCREAM: u32 = 4_000;
const BREAK: u32 = 4_800;
const SPRAY: u32 = 500;
/// The camera stays with the molten steel for so long.
const LAST_LOOK: u32 = 4_500;

#[derive(Default, PartialEq)]
enum Step {
    #[default]
    Struggle,
    Screams,
    Falls,
    Sinks,
    Gone,
}

#[derive(Default)]
pub(super) struct Toss {
    ms: u32,
    step: Step,
}

impl Gate {
    /// The scene behind each line and pause of this talk. The camera always runs on a track.
    pub(in crate::gate::prague::stage) fn toss_line(
        &mut self,
        h: &Handle,
        talk: &mut Talk,
    ) -> bool {
        match (talk.delay, talk.line, talk.pauses) {
            (false, 1, _) => self.struggle(h),
            (false, 3, _) => self.through_the_window(h),
            (true, _, 1) => {
                let left = BREAK.saturating_sub(self.story.originals.toss.ms);
                talk.timer = talk.timer.max(left);
            }
            (true, _, 2) => {
                self.sinks(h);
                talk.timer = talk.timer.max(LAST_LOOK);
            }
            _ => (),
        }
        true
    }

    fn toss_track(&mut self, h: &Handle, name: &'static str) {
        if reel::camera(h, name, 30.) {
            self.story.track = Some(name.into());
        }
    }

    fn struggle(&mut self, h: &Handle) {
        self.story.originals.toss = Toss::default();
        self.toss_track(h, "OrsiToss.ncp");
        let christof = self.christof_unit().map(|u| (u.key, u.id));
        let Some(orsi) = h.run(|r, _| {
            r.gone[ORSI] = false;
            // Through the whole pane nobody in the office can be seen.
            r.gone[WINDOW] = true;
            r.guid(ORSI)
        }) else {
            return;
        };
        let things = hand::things(h);
        let place = things.get_frame_position(orsi, 1);
        let turn = things.get_frame_orientation(orsi, 1);
        // The two clips belong together and share one place.
        let mut cast = vec![(ORSI, orsi, 140)];
        cast.extend(christof.map(|(key, id)| (key, id, 143)));
        for (key, id, motion) in cast {
            h.run(|r, _| world::place(r, key, place));
            things.set_orientation(id, Some(&turn));
            Animation::stop_action(h, id);
            Animation::play_script_motion(h, id, motion, false, SLOW);
        }
        if let Some((key, id)) = christof {
            let actors = vtm_game::services::actor::ServicesPort(Rc::new(h.clone()));
            actors.override_weapon(id, "Punch", false, false);
            self.story.players.hold(key);
        }
    }

    fn through_the_window(&mut self, h: &Handle) {
        self.story.originals.toss.step = Step::Falls;
        self.toss_track(h, "OrsiFall.ncp");
        self.opening_sound("window_break", [0., 388., 1656.], 0.36);
        let glass = h.run(|r, _| {
            r.gone[WINDOW] = true;
            Self::window_pieces(r)
        });
        self.burst(h, &glass.unwrap_or_default(), [0., -120., 30.], 25.);
        h.run(|r, _| r.gone[EDGE] = false);
        if let Some(id) = h.run(|r, _| r.guid(ORSI)) {
            Animation::play_script_motion(h, id, 141, false, SLOW);
        }
        if let Some(id) = self.christof_unit().map(|u| u.id) {
            Animation::stop_motion(h, id);
        }
    }

    fn sinks(&mut self, h: &Handle) {
        let toss = &mut self.story.originals.toss;
        (toss.ms, toss.step) = (0, Step::Sinks);
        self.toss_track(h, "OrsiDies.ncp");
        let pool = [-8., -72., 344.];
        self.opening_sound("Orsi_AScream_9", pool, 0.3);
        self.opening_sound("orsi_lavaSplash", pool, 0.3);
    }

    pub(super) fn toss_tick(&mut self, h: &Handle, dt: u32) {
        if !matches!(&self.story.talk, Some(t) if t.cue == Cue::OrsiToss) {
            return;
        }
        let toss = &mut self.story.originals.toss;
        toss.ms = toss.ms.saturating_add(dt);
        if toss.step == Step::Struggle && toss.ms >= SCREAM {
            toss.step = Step::Screams;
            self.opening_sound("Christof_Scream_4", [0., 608., 1536.], 0.4);
        } else if toss.step == Step::Sinks && toss.ms >= SPRAY {
            toss.step = Step::Gone;
            h.run(|r, _| r.gone[ORSI] = true);
            let Some(pool) = h.run(|r, _| r.guid(POOL)) else {
                return;
            };
            let things = hand::things(h);
            for name in ["moltenSpray", "moltenSplash", "moltenSplash"] {
                let drops = things.spawn_thing(pool, Some(name));
                if drops != 0 {
                    self.story.originals.spawned.insert(drops);
                }
            }
        }
    }

    /// Watched or skipped: he is gone, the window is broken and Christof has his weapon again.
    pub(in crate::gate) fn toss_ends(&mut self, h: &Handle) {
        self.story.originals.toss = Toss::default();
        h.run(|r, _| {
            r.gone[ORSI] = true;
            Self::broken_window(r);
        });
        if let Some((key, id)) = self.christof_unit().map(|u| (u.key, u.id)) {
            let actors = vtm_game::services::actor::ServicesPort(Rc::new(h.clone()));
            actors.cancel_weapon_override(id);
            Animation::stop_motion(h, id);
            self.story.players.put_down(key);
        }
    }

    /// On the lift everybody looks back at the place where he sank.
    pub(in crate::gate) fn look_at_pool(&self, h: &Handle) {
        for u in &self.units[..self.team()] {
            CombatWorld::face(h, u.id, [-8., -72., 344.]);
        }
    }

    fn christof_unit(&self) -> Option<&Unit> {
        let mut party = self.units[..self.team()].iter();
        party.find(|u| u.person == Some(Person::Christof))
    }

    fn window_pieces(r: &Running) -> Vec<usize> {
        let things = r.world.things.iter().enumerate();
        things
            .filter(|(k, t)| {
                *k != EDGE && *k != WINDOW && *k < LIFT && t.tmpl.eq_ignore_ascii_case("glassgib")
            })
            .map(|(k, _)| k)
            .collect()
    }

    /// Before the fall the pane is whole and its pieces are out of sight.
    pub(in crate::gate) fn whole_window(r: &mut Running) {
        r.gone[EDGE] = true;
        for k in Self::window_pieces(r) {
            r.gone[k] = true;
        }
    }

    pub(in crate::gate) fn broken_window(r: &mut Running) {
        Self::whole_window(r);
        r.gone[WINDOW] = true;
        r.gone[EDGE] = false;
    }
}
