//! Who is there when a room opens, and which talks begin by walking up to somebody.
//!
//! The original did this in the opening event of a room and in its regions. The Gate decides by
//! its own story, so a scene that has been seen or skipped always leaves the same room behind.
use super::*;
use chronicle::Shem;

/// A talk that begins when the leader walks into a region of the room.
struct Step {
    place: u8,
    region: usize,
    cue: Cue,
}

const STEPS: [Step; 4] = [
    Step {
        place: 21,
        region: 131,
        cue: Cue::Mendel,
    },
    Step {
        place: 21,
        region: 128,
        cue: Cue::JosefFirst,
    },
    Step {
        place: 34,
        region: 36,
        cue: Cue::ErikFreed,
    },
    Step {
        place: 38,
        region: 210,
        cue: Cue::Vaclav,
    },
];

/// Where a foe steps out without a word: the place, its region, the foe and the mark of the story.
const AMBUSHES: [(u8, usize, usize, i32); 1] = [(34, 35, 34, callers::GARGOYLE)];

/// The street of the golem before and after the errand for Josef are two scene files.
const GOLEM: usize = 132;
const JOSEF: usize = 133;
const RUNNER: usize = 127;
/// Who called the coterie to the Prince, in his room before the errand for him.
const CALLERS: [(usize, &str); 2] = [(28, "cosmas"), (29, "ecaterina")];
/// The place on the near side of the wall that the golem breaks through.
const THROUGH: i32 = 1;

impl Campaign {
    /// Whether this talk is still to come, and the story has got that far.
    fn awaits(&self, cue: Cue) -> bool {
        let s = &self.journey.story;
        match cue {
            Cue::Mendel => !s.commissioned() && s.north.shem == Shem::Golem && !s.north.met,
            Cue::JosefFirst => {
                !s.commissioned() && s.north.shem != Shem::Golem && !s.court.met_josef
            }
            Cue::ErikFreed => !s.chantry.erik && s.floor(34).defeated.contains(&34),
            Cue::Vaclav => !s.tunnels.met,
            _ => false,
        }
    }

    /// Things that have left the room for good, with the template that proves the scene file.
    fn departed(&self) -> Vec<(usize, &'static str)> {
        let s = &self.journey.story;
        match self.journey.room {
            // The girl who fled from the golem.
            Place(21) if s.north.met && !s.commissioned() => vec![(RUNNER, "civ05younglady_nq")],

            _ => Vec::new(),
        }
    }
}

/// How long the picture takes to come out of the dark when a room opens on this talk.
fn dawn(cue: Cue) -> Option<f32> {
    match cue {
        Cue::Missing => Some(2.),
        Cue::Brandl => Some(3.),
        _ => None,
    }
}

impl Gate {
    /// The first talk of a room begins in the dark.
    pub(super) fn open_eyes(&self, h: &Handle, cue: Cue) {
        if let Some(seconds) = dawn(cue) {
            h.camera_do(|cam| cam.add_fade(0., 255., seconds, false));
        }
    }

    /// The talk that belongs to the region the leader has just walked into.
    pub(in crate::gate) fn step_talk(&self, h: &Handle) -> Option<Cue> {
        let Place(place) = self.campaign.journey.room else {
            return None;
        };
        STEPS
            .iter()
            .filter(|s| s.place == place && self.campaign.awaits(s.cue))
            .find(|s| self.entered(h, s.region))
            .map(|s| s.cue)
    }

    fn entered(&self, h: &Handle, region: usize) -> bool {
        let key = self.hero().key;
        h.run(|r, _| is(r, region, "trigger_region") && r.stands_in(region, key))
            .unwrap_or(false)
    }

    /// Lets those step out who have waited for the leader to come this far. They come at the
    /// company as soon as they can see it. True when a fight has begun.
    pub(in crate::gate) fn step_out(&mut self, h: &Handle) -> bool {
        for (place, region, key, mark) in AMBUSHES {
            if self.campaign.journey.room != Place(place) {
                continue;
            }
            if !self.campaign.told(mark) && self.entered(h, region) {
                self.call_out(h, mark);
            }
            let ready = |u: &Unit| u.key == key && u.alive() && !u.engaged;
            if self.campaign.told(mark)
                && let Some(foe) = self.units.iter().position(ready)
                && self.alert(h, Some(foe))
            {
                return true;
            }
        }
        false
    }

    /// The gargoyle comes at whoever touches its prisoner, from wherever they came.
    pub(in crate::gate) fn wake_gargoyle(&mut self, h: &Handle) {
        if !self.campaign.told(callers::GARGOYLE) {
            self.call_out(h, callers::GARGOYLE);
        }
    }

    /// Whoever has waited for this talk steps out before the first line.
    pub(super) fn let_in(&mut self, h: &Handle, cue: Cue) {
        if cue == Cue::Vaclav {
            self.call_out(h, callers::VACLAV);
        }
    }

    fn call_out(&mut self, h: &Handle, mark: i32) {
        self.campaign.journey.story.marks.insert(mark);
        self.join_foes(h, false);
    }

    /// A golem that notices the company through its wall comes through it all the same.
    pub(in crate::gate) fn break_wall(&mut self, h: &Handle, group: &[usize]) {
        if self.campaign.journey.room == Place(21)
            && !self.campaign.told(707)
            && group.iter().any(|&i| self.units[i].key == GOLEM)
        {
            self.campaign.journey.story.marks.insert(707);
            self.crumble(h);
        }
    }

    /// What is settled once, when the company comes in.
    pub(super) fn settle_arrival(&mut self, h: &Handle) {
        // The room before may have ended in the dark.
        original::light_up(h);
        let journey = &self.campaign.journey;
        // They stay to the end of the audience and are gone on the next visit.
        if journey.room == Place(23) && journey.story.commissioned() {
            take_away(h, &CALLERS);
        }
        self.settle_presence(h);
    }

    /// Brings the room to where the story is. Safe to repeat.
    pub(in crate::gate) fn settle_presence(&mut self, h: &Handle) {
        take_away(h, &self.campaign.departed());
        if self.campaign.journey.room == Place(21) && !self.campaign.journey.story.commissioned() {
            self.settle_josef(h);
            self.settle_golem(h);
        }
    }

    /// Josef is a voice in the dark until he shows himself.
    fn settle_josef(&self, h: &Handle) {
        let seen = self.campaign.journey.story.court.met_josef;
        if let Some(id) = h
            .run(|r, _| is(r, JOSEF, "josef").then(|| r.guid(JOSEF)))
            .flatten()
        {
            original::fade(h, id, if seen { 1. } else { 0. });
        }
    }

    /// The golem still stands behind its wall.
    pub(super) fn golem_waits(&self) -> bool {
        !self.campaign.told(707)
            && self
                .units
                .iter()
                .any(|u| u.key == GOLEM && u.alive() && !u.engaged)
    }

    /// Once the golem has come through the wall it stays on this side.
    fn settle_golem(&mut self, h: &Handle) {
        if !self.campaign.told(707) || self.phase != Phase::Explore {
            return;
        }
        let Some(i) = self
            .units
            .iter()
            .position(|u| u.key == GOLEM && u.alive() && !u.engaged)
        else {
            return;
        };
        let at = original::set_on_mark(h, self.units[i].id, THROUGH);
        h.run(|r, _| world::place(r, GOLEM, at));
        self.units[i].at = at;
        self.units[i].cell = self.map.locate(at).0;
        // The way to it no longer leads to its old place behind the wall.
        for site in &mut self.sites {
            if site.kind == SiteKind::Prague(Visit::Event(GOLEM)) {
                site.at = at;
            }
        }
    }

    /// What follows on a scene without a conversation.
    pub(super) fn after_beat(&mut self, h: &Handle) {
        self.settle_presence(h);
        if self.campaign.journey.room == Place(21) && !self.golem_waits() {
            self.story.originals.coming.push(GOLEM);
            self.foes_come(h);
        }
    }
}

fn take_away(h: &Handle, things: &[(usize, &str)]) {
    h.run(|r, _| {
        for &(key, name) in things {
            if is(r, key, name) {
                r.gone[key] = true;
            }
        }
    });
}

fn is(r: &Running, key: usize, name: &str) -> bool {
    r.world
        .things
        .get(key)
        .is_some_and(|t| t.tmpl.eq_ignore_ascii_case(name))
}
