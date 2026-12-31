//! Quest scripts pair actions with *conversation nodes*. Counting just the
//! lines of speech shifts every gesture after the first timed pause.
use super::*;
use vtm_game::services::thing::Movement;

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

impl Gate {
    /// Return true when this node owns the lens. Voice playback still targets
    /// the actual speaker, even in a wide shot or a silent reaction.
    pub(super) fn stage_node(&mut self, h: &Handle, talk: &Talk) -> bool {
        if let Some(answers) = talk.offered() {
            let chooser = h.run(|r, _| r.guid(self.chooser())).unwrap_or(0);
            self.script_offers(h, answers, chooser);
        }
        let at = talk.delivered_node();
        let before = self.story.track.take();
        let held = angles::holds(talk.cue, at.map_or(usize::MAX, |(_, node)| node));
        let Some((event, node)) = at else {
            self.story.track = before.filter(|_| held);
            return false;
        };
        let owned = event == 0 && self.gesture(h, talk.cue, node);
        let actor = self.speaker(talk).0;
        let speaker = h.run(|r, _| r.guid(actor)).unwrap_or(0);
        let asked = self.script_line(h, (event, node), speaker);
        let track = angles::track(talk.cue, event, node)
            .map(|(name, speed)| (name.to_owned(), speed))
            .or(asked);
        if let Some((name, speed)) = track
            && reel::camera(h, &name, speed)
        {
            self.story.track = Some(name.into());
            self.back_on_marks(h);
            return true;
        }
        // The original lets a track run on over the next words until it wants another picture.
        let runs = || {
            let runs = h.camera_do(|cam| cam.path().is_some_and(|p| !p.is_past_end()));
            runs == Some(true)
        };
        if before.is_some() && self.story.track.is_none() && (held || self.eye_rests() && runs()) {
            self.story.track = before;
            return true;
        }
        owned
    }

    fn gesture(&mut self, h: &Handle, cue: Cue, node: usize) -> bool {
        match cue {
            Cue::Awaken => node == 0 && std::mem::take(&mut self.story.water_continues),
            Cue::Locket => {
                // Where the scene before leaves her. A saved game may begin right here.
                if node == 0
                    && let Some(anezka) = h.run(|r, _| r.guid(65))
                {
                    mark(h, anezka, 1);
                }
                false
            }
            Cue::Missing | Cue::AnezkaLetter | Cue::Missing2 => {
                if node == 0 {
                    self.gather_at_university(h, cue);
                }
                false
            }
            _ => false,
        }
    }

    /// UNIV_14_1 marks every member as order zero. The exported sequence is
    /// Christof, then the two companions in party order. Keep combat positions
    /// intact, including when a save resumes directly at the letter or reply.
    fn gather_at_university(&mut self, h: &Handle, cue: Cue) {
        let Some(chris) = self
            .units
            .iter()
            .find(|u| u.person == Some(Person::Christof))
        else {
            return;
        };
        let Some((cosmas, ecaterina)) = h.run(|r, _| (r.guid(36), r.guid(38))) else {
            return;
        };
        h.run(|r, _| {
            let places = r.world.conversation_places().to_vec();
            let cast = self.units.iter().take(self.team());
            for (u, p) in std::iter::once(chris)
                .chain(cast.filter(|u| u.key != chris.key))
                .zip(places.iter().filter(|p| p.key == 0))
            {
                world::place_on(r, u.key, p);
                log::info!(
                    "University: party member {} on mark {:?}",
                    u.key,
                    p.position
                );
            }
        });
        face(h, chris.id, cosmas);
        CombatWorld::face(h, ecaterina, Movement::position(h, chris.id));
        // The letter appears on its tracker for the voice-over. It is
        // independent of the persistent quest and journal entries.
        if cue == Cue::AnezkaLetter
            && let Some(spot) = h.run(|r, _| r.guid(34))
        {
            let prop = ThingRegistry::spawn(h, spot, "AnezkaLetter_2");
            self.story.scene_prop = (prop != 0).then_some(prop);
        }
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
        let hero = self.player_id();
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
