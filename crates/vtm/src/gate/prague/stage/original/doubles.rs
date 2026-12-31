//! Stand-ins for people whom a scene kills but whom the Gate still has to fight.
//!
//! Thorne shoots three of the Giovanni before he says a word. The same three guard the loading
//! bay in the turn-based fights. The scene gets three of its own, and the fight keeps its foes.
use super::*;

/// A victim: the script's name for it, whom it looks like, where it comes from and where it goes.
struct Double {
    field: &'static str,
    looks: &'static str,
    from: [f32; 3],
    to: [f32; 3],
}

const THORNE: [Double; 3] = [
    Double {
        field: "_Vampire1",
        looks: "giovanni_bat",
        from: [904., 2292., 128.],
        to: [1080., 2260., 128.],
    },
    Double {
        field: "_Vampire2",
        looks: "giovanni_revolver",
        from: [1000., 2102., 128.],
        to: [1439., 2038., 128.],
    },
    Double {
        field: "_Vampire3",
        looks: "giovanni_leadpipe",
        from: [924., 2194., 128.],
        to: [1413., 2118., 128.],
    },
];

impl Gate {
    /// Puts stand-ins on the stage before the scene that leads up to `cue` begins.
    pub(super) fn cast_doubles(&mut self, h: &Handle, cue: Cue, script: usize) {
        if cue != Cue::Thorne {
            return;
        }
        let things = hand::things(h);
        for d in &THORNE {
            let own = &self.story.originals;
            let real = own.thing_of(script, d.field);
            let double = things.spawn_thing(real, Some(d.looks));
            let Some(Value::Object(object)) = own.cast[script].object.field(d.field) else {
                continue;
            };
            if double == 0 {
                log::debug!("original: no stand-in for {}", d.field);
                continue;
            }
            things.set_position(double, Some(&d.from));
            things.allocate_frames(double, 2);
            things.set_frame_position(double, 0, Some(&d.from));
            things.set_frame_position(double, 1, Some(&d.to));
            object.set("guid", Value::Int(double));
            let value = own.value_of(script, real);
            let own = &mut self.story.originals;
            own.captures.insert((SCRIPT + script as i32, double), value);
            own.spawned.insert(double);
        }
    }

    /// Looks at whoever takes the first shot. The script has no camera of its own.
    pub(super) fn film_doubles(&mut self, h: &Handle, cue: Cue, script: usize) {
        if cue != Cue::Thorne {
            return;
        }
        let own = &self.story.originals;
        let ids = [
            own.thing_of(script, "_Thorne"),
            own.thing_of(script, THORNE[0].field),
        ];
        let keys = h.run(|r, _| Some((r.index_of(ids[0])?, r.index_of(ids[1])?)));
        if let Some((thorne, victim)) = keys.flatten() {
            self.frame_speaker(h, thorne, victim);
        }
    }

    /// Shows who is hit, over the shoulder of whoever shoots.
    pub(super) fn film_shot(&mut self, h: &Handle, shooter: usize, target: i32) {
        if !self.story.originals.spawned.contains(&target) {
            return;
        }
        if let Some(victim) = h.run(|r, _| r.index_of(target)).flatten() {
            self.frame_speaker(h, victim, shooter);
        }
    }
}
