//! Tells the log how everybody in the picture of a scene stands, so a fighting stance in a talk
//! can be found without watching every film.
use super::*;
use crate::gate::acoustics::Outlook;

/// Whoever is further from the camera than this is not looked at.
const NEAR: f32 = 1_100.;

impl Gate {
    /// Logs each new pose in the picture. Only a debug log asks for it.
    pub(in crate::gate) fn tell_poses(&mut self, h: &Handle) {
        if !log::log_enabled!(log::Level::Debug) {
            return;
        }
        let Some(view) = self.film_view(h) else {
            return self.story.players.told.clear();
        };
        let cue = self.story.talk.as_ref().map(|t| t.cue);
        let mut seen: Vec<(usize, bool)> = self
            .units
            .iter()
            .filter(|u| u.alive())
            .map(|u| (u.key, true))
            .collect();
        seen.extend(self.story.players.cast.iter().map(|p| (p.key, false)));
        // Those whom the original's script moves are often neither.
        let own = &self.story.originals;
        let moved = h.run(|r, _| {
            let all = 0..r.world.things.len();
            all.filter(|&k| own.poses(r.guid(k))).collect::<Vec<_>>()
        });
        for key in moved.unwrap_or_default() {
            if seen.iter().all(|&(k, _)| k != key) {
                seen.push((key, false));
            }
        }
        for (key, unit) in seen {
            let pose = h.run(|r, _| {
                let t = &r.world.things[key];
                let shown =
                    !r.gone[key] && in_picture(&view, r.sim.things[key].pos.map(|v| v as f32));
                let a = r.anims[key].as_ref().filter(|_| shown)?;
                let name = |l: &Option<vtm_game::anim::player::Layer>| {
                    let clip = l.as_ref().map(|l| l.clip.name.clone());
                    String::from_utf8_lossy(&clip.unwrap_or_default()).into_owned()
                };
                let (base, action) = (name(&a.player.base), name(&a.player.action));
                let guard = if play::on_guard(r, key) {
                    "ON GUARD "
                } else {
                    ""
                };
                Some((t.tmpl.clone(), format!("{guard}{base} + {action}")))
            });
            let Some(Some((who, pose))) = pose else {
                continue;
            };
            if self.story.players.told.insert(key, pose.clone()).as_ref() != Some(&pose) {
                let place = self.campaign.journey.room;
                log::debug!("pose: {place:?} {cue:?} {who} {key} unit {unit}: {pose}");
            }
        }
    }
}

fn in_picture(view: &Outlook, at: Pos) -> bool {
    let to = [0, 1, 2].map(|k| at[k] - view.eye[k]);
    let along = |axis: Pos| (0..3).map(|k| to[k] * axis[k]).sum::<f32>();
    let depth = along(view.ahead);
    (0. ..NEAR).contains(&depth) && along(view.right).abs() < depth * view.half[1]
}
