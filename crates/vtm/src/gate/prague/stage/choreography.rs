//! Quest scripts pair actions with *conversation nodes*. Counting just the
//! lines of speech shifts every gesture after the first timed pause.
use super::*;
use vtm_game::services::thing::{Attachments, Movement};

fn act(h: &Handle, id: i32, motion: i32, speed: f32) {
    Animation::stop_action(h, id);
    Animation::play_script_motion(h, id, motion, false, speed);
}

fn mark(h: &Handle, actor: i32, index: i32) {
    let frame = Movement::frame(h, actor, index);
    Movement::set_position(h, actor, frame.position);
    ThingRegistry::set_orientation(h, actor, frame.angles);
}

fn face(h: &Handle, a: i32, b: i32) {
    CombatWorld::face(h, a, Movement::position(h, b));
    CombatWorld::face(h, b, Movement::position(h, a));
}

fn clear_prop(stage: &mut Stage, h: &Handle) {
    if let Some(id) = stage.scene_prop.take() {
        ThingRegistry::remove(h, id);
    }
}

fn convent_gesture(node: usize) -> Option<(bool, i32)> {
    // CNVT_7_1, 7_4_Love. The boolean selects Anezka instead of Christof.
    Some(match node {
        1 => (true, 152),
        4 | 6 | 12 | 26 => (false, 190),
        9 => (true, 153),
        10 | 24 => (false, 156),
        14 | 18 => (false, 152),
        15 | 21 => (true, 156),
        19 => (true, 218),
        23 => (true, 190),
        _ => return None,
    })
}

impl Gate {
    pub(super) fn awaken_pose(&self, h: &Handle) {
        let hero = self.hero().id;
        if let Some(place) = PartyPlaces::place_records(h, PlaceTable::Conversation)
            .and_then(|places| places.iter().position(|p| p.key == 0 && p.order == 0))
        {
            PartyPlaces::place_member(h, hero, PlaceTable::Conversation, place);
        }
        act(h, hero, 185, 30.);
    }

    fn blood_drip(&mut self, h: &Handle, sire: i32) {
        if self.story.scene_prop.is_none()
            && let Some((bone, _)) = Animation::find_tag(h, sire, 24)
        {
            let id = ThingRegistry::spawn(h, sire, "blooddrip");
            if id != 0 {
                Attachments::attach(h, sire, id, bone, [0.; 3], 1);
                self.story.scene_prop = Some(id);
            }
        }
    }

    pub(super) fn stage_timer(&mut self, h: &Handle, dt: u32) {
        let Some(talk) = &self.story.talk else { return };
        let old = self.story.line_ms;
        self.story.line_ms = old.saturating_add(dt);
        let crossed = |ms| old < ms && self.story.line_ms >= ms && talk.timer > dt;
        match (talk.cue, talk.delivered_node()) {
            (Cue::Awaken, Some((0, 5))) if crossed(1000) => {
                if let Some(sire) = h.run(|r, _| r.guid(29)) {
                    self.blood_drip(h, sire);
                }
            }
            // HAVN_7_4 cancels timer 2 on node 11. Never run this cutaway
            // late when the player advances early or the line is shorter.
            (Cue::Awaken, Some((0, 10)))
                if crossed(25_000) && reel::camera(h, "InFabledCarthage.ncp", 30.) =>
            {
                self.story.track = Some("InFabledCarthage.ncp");
            }
            _ => {}
        }
    }

    /// Return true when this node owns the lens. Voice playback still targets
    /// the actual speaker, even in a wide shot or a silent reaction.
    pub(super) fn stage_node(&mut self, h: &Handle, talk: &Talk) -> bool {
        let held = angles::holds(talk.cue) && self.story.track.is_some();
        if !held {
            self.story.track = None;
        }
        let Some((event, node)) = talk.delivered_node() else {
            return false;
        };
        let owned = event == 0 && self.gesture(h, talk.cue, node);
        if let Some((name, speed)) = angles::track(talk.cue, event, node)
            && reel::camera(h, name, speed)
        {
            self.story.track = Some(name);
            return true;
        }
        held || owned
    }

    fn gesture(&mut self, h: &Handle, cue: Cue, node: usize) -> bool {
        let hero = self.hero().id;
        match cue {
            Cue::Awaken => return self.awaken_node(h, node),
            Cue::Missing | Cue::AnezkaLetter | Cue::Missing2 => {
                return self.university_node(h, cue, node);
            }
            Cue::Siege => {
                if node == 0 {
                    self.pose_company(h, Some(0));
                    if let Some(nun) = h.run(|r, _| r.guid(63)) {
                        act(h, nun, 140, 30.);
                    }
                }
                if node == 1
                    && let Some(geza) = h.run(|r, _| r.guid(64))
                {
                    act(h, geza, 153, 30.);
                }
                if node == 4 {
                    act(h, hero, 153, 30.);
                }
            }
            Cue::Witness | Cue::Locket => {
                if let Some(anezka) = h.run(|r, _| r.guid(65)) {
                    if node == 0 {
                        self.pose_company(h, Some(if cue == Cue::Witness { 1 } else { 2 }));
                        mark(h, anezka, 1);
                        face(h, hero, anezka);
                    }
                    if cue == Cue::Locket
                        && let Some((her, gesture)) = convent_gesture(node)
                    {
                        act(h, if her { anezka } else { hero }, gesture, 30.);
                    }
                }
            }
            _ => {}
        }
        false
    }

    /// UNIV_14_1 marks every member as order zero. The exported sequence is
    /// Christof, then the two companions in party order. Keep combat positions
    /// intact, including when a save resumes directly at the letter or reply.
    fn university_node(&mut self, h: &Handle, cue: Cue, node: usize) -> bool {
        let Some(chris) = self
            .units
            .iter()
            .find(|u| u.person == Some(Person::Christof))
        else {
            return false;
        };
        let Some((cosmas, ecaterina)) = h.run(|r, _| (r.guid(36), r.guid(38))) else {
            return false;
        };
        if node == 0 {
            h.run(|r, _| {
                let places = r.world.conversation_places().to_vec();
                let cast = self.units.iter().take(self.team());
                for (u, p) in std::iter::once(chris)
                    .chain(cast.filter(|u| u.key != chris.key))
                    .zip(places.iter().filter(|p| p.key == 0))
                {
                    world::place(r, u.key, p.position);
                    log::info!(
                        "University: party member {} on mark {:?}",
                        u.key,
                        p.position
                    );
                }
            });
            face(h, chris.id, cosmas);
            CombatWorld::face(h, ecaterina, Movement::position(h, chris.id));
        }
        if cue == Cue::AnezkaLetter {
            // The letter appears on its tracker for the voice-over. It is
            // independent of the persistent quest and journal entries.
            if node == 0
                && let Some(spot) = h.run(|r, _| r.guid(34))
            {
                let prop = ThingRegistry::spawn(h, spot, "AnezkaLetter_2");
                self.story.scene_prop = (prop != 0).then_some(prop);
            }
            return false;
        }
        if cue == Cue::Missing2 {
            match node {
                1 => act(h, cosmas, 153, 30.),
                2 => {
                    Animation::stop_action(h, cosmas);
                    act(h, chris.id, 152, 30.);
                }
                4 => act(h, chris.id, 156, 30.),
                5 => Animation::stop_action(h, chris.id),
                _ => {}
            }
        }
        let hero = ThingId(chris.key as u32);
        let solo = match (cue, node) {
            (Cue::Missing, 7) | (Cue::Missing2, 6) => Some(ThingId(38)),
            (Cue::Missing2, 0) | (_, 4) => Some(hero),
            _ => None,
        };
        h.camera(|camera, world| {
            if let Some(person) = solo {
                camera.setup_cutscene(world, person, None);
                camera.set_shot(world, 6, 2, 2, false, 0.);
            } else {
                camera.setup_cutscene(world, hero, Some(ThingId(36)));
                camera.set_shot(world, 3, 2, 2, false, 0.);
            }
        });
        true
    }

    fn awaken_node(&mut self, h: &Handle, node: usize) -> bool {
        let Some((sire, cosmas)) = h.run(|r, _| (r.guid(29), r.guid(28))) else {
            return false;
        };
        let hero = self.hero().id;
        let key = ThingId(self.hero().key as u32);
        match node {
            0 => return std::mem::take(&mut self.story.water_continues),
            1 => {
                mark(h, sire, 1);
                face(h, hero, sire);
                h.camera(|camera, world| {
                    camera.setup_cutscene(world, ThingId(29), Some(ThingId(28)));
                    camera.set_shot(world, 2, 2, 0, false, 0.);
                });
            }
            3 => act(h, hero, 186, 30.),
            4 => {
                act(h, hero, 152, 30.);
                act(h, cosmas, 153, 30.);
            }
            5 => {
                Animation::stop_action(h, cosmas);
                act(h, sire, 140, 30.);
            }
            6..=8 => {
                if node == 6 {
                    self.blood_drip(h, sire);
                    Movement::set_position(h, hero, Movement::frame(h, sire, 2).position);
                    face(h, hero, sire);
                    h.camera(|camera, world| {
                        camera.setup_cutscene(world, key, Some(ThingId(29)));
                        camera.set_shot(world, 2, 2, 4, true, 0.);
                        camera.set_shot(world, 2, 2, 2, true, 15.);
                    });
                } else if node == 8 {
                    clear_prop(&mut self.story, h);
                }
                let motion = 134 + (node as i32 - 6) * 2;
                act(h, hero, motion, 10.);
                act(h, sire, motion + 1, 10.);
            }
            9 => {
                mark(h, sire, 0);
                Animation::stop_action(h, sire);
                self.pose_company(h, None);
                act(h, hero, 152, 30.);
            }
            10 => Animation::stop_action(h, hero),
            12 => act(h, hero, 153, 30.),
            13 => {
                Animation::stop_action(h, hero);
                act(h, cosmas, 153, 30.);
            }
            14 => Animation::stop_action(h, cosmas),
            15 => {
                // Both motions are exported relative to the same origin. The
                // projectile is a scene prop and never enters the player's bag.
                let cross = ThingRegistry::spawn(h, hero, "crossProjectile");
                self.story.scene_prop = (cross != 0).then_some(cross);
                act(h, hero, 152, 30.);
                h.camera(|camera, world| {
                    camera.setup_cutscene(world, key, None);
                    camera.set_shot(world, 6, 2, 1, false, 0.);
                    camera.set_shot(world, 6, 2, 3, false, 5.);
                });
            }
            16 => {
                act(h, hero, 187, 30.);
                if let Some(cross) = self.story.scene_prop {
                    act(h, cross, 187, 30.);
                }
                return true;
            }
            _ => {}
        }
        false
    }

    pub(super) fn restore_dialogue_set(&mut self, h: &Handle, cue: Cue) {
        let cast: &[usize] = match cue {
            Cue::Awaken => &[28, 29],
            Cue::Missing | Cue::AnezkaLetter | Cue::Missing2 => &[36, 38],
            Cue::Siege => &[63, 64],
            Cue::Witness | Cue::Locket => &[65],
            _ => return,
        };
        clear_prop(&mut self.story, h);
        self.pose_company(h, None);
        let hero = self
            .units
            .iter()
            .find(|u| u.person == Some(Person::Christof))
            .map_or(self.hero().id, |u| u.id);
        Animation::stop_action(h, hero);
        world::stand(h, hero);
        for &key in cast {
            if let Some(id) = h.run(|r, _| r.guid(key)) {
                Animation::stop_action(h, id);
                if matches!(cue, Cue::Witness | Cue::Locket | Cue::Awaken) && key != 28 {
                    mark(h, id, 0);
                }
            }
        }
    }
}
