//! Short, interruptible two-person actions. The render layers are independent
//! of the grip/feeding rules, navigation, and turn clock.
use super::*;

pub(in crate::gate) struct Release {
    id: i32,
    expected: u64,
    after: u32,
    /// The clip that follows. Without one the figure just stands again.
    key: Option<&'static str>,
}

fn stamp(h: &Handle, id: i32) -> Option<u64> {
    h.on(id, |r, i, _| r.anims[i].as_ref().map(|a| a.player.starts()))?
}

/// The end of a clip that brings a figure to its feet.
pub(super) fn stand_up(h: &Handle, id: i32) {
    h.on(id, |r, k, _| stop_pose(r, k));
    world::stand(h, id);
}

impl Gate {
    /// The clip of this figure goes on after the fight has begun.
    pub(super) fn rise_on(&mut self, h: &Handle, id: i32, ms: u32) {
        if ms > pace::RISE
            && let Some(expected) = stamp(h, id)
        {
            self.releases.push(Release {
                id,
                expected,
                after: ms,
                key: None,
            });
        }
    }
    /// What is left of the clip that brings this figure to its feet.
    pub(in crate::gate) fn rising(&self, id: i32) -> u32 {
        self.releases
            .iter()
            .find(|p| p.id == id && p.key.is_none())
            .map_or(0, |p| p.after)
    }
    pub(in crate::gate) fn release_poses(&mut self, h: &Handle, dt: u32) {
        if self.releases.is_empty() {
            return;
        }
        if self.cinematic() || self.reload.is_some() {
            self.releases.clear();
            return;
        }
        let units = &self.units;
        let foreign = self.foe_time(dt);
        self.releases.retain_mut(|p| {
            let own = units.iter().take(self.campaign.party.size());
            let own = own.map(|u| u.id).any(|id| id == p.id);
            p.after = p.after.saturating_sub(if own { dt } else { foreign });
            if p.after > 0 {
                return true;
            }
            if stamp(h, p.id) == Some(p.expected) && units.iter().any(|u| u.id == p.id && u.alive())
            {
                match p.key {
                    Some(key) => {
                        cue(h, p.id, &[key]);
                    }
                    None => stand_up(h, p.id),
                }
            }
            false
        });
    }

    pub(in crate::gate) fn feeding_pose(
        &mut self,
        h: &Handle,
        who: usize,
        to: usize,
        kind: Attack,
        connected: bool,
    ) {
        if !matches!(kind, Attack::Bite | Attack::Feed(_))
            || !self.units[who].alive()
            || !self.units[to].alive()
        {
            return;
        }
        let a = self.units[who].id;
        let b = self.units[to].id;
        if !connected {
            if matches!(kind, Attack::Feed(_)) {
                cue(h, a, &["feedrelease"]);
            }
            return;
        }
        let sucking = matches!(kind, Attack::Feed(_));
        let victim = if sucking { "draining" } else { "embraced" };
        // Only pair compatible sets. A rat or a wolf keeps its own reaction.
        let Some((actor_frame, actor_duration)) = h
            .on(a, |r, i, _| {
                let an = r.anims[i].as_ref()?;
                let layer = an.player.layer(LayerId::Action)?;
                let key = body_key(if sucking { "feeding" } else { "feed" })?;
                an.set
                    .as_ref()?
                    .run(key, false)
                    .iter()
                    .any(|e| e.clip_name().eq_ignore_ascii_case(&layer.clip.name))
                    .then(|| (layer.frame, layer.clip.duration()))
            })
            .flatten()
        else {
            return;
        };
        if cue(h, b, &[victim]).is_none() {
            return;
        }
        h.on(b, |r, i, _| {
            if let Some(l) = r.anims[i]
                .as_mut()
                .and_then(|an| an.player.layer_mut(LayerId::Action))
            {
                l.frame = (actor_frame / actor_duration).clamp(0., 1.) * l.clip.duration();
                let name = l.clip.name.clone();
                r.scene.action_gear.insert(i, (name, None));
            }
        });
        if sucking {
            for (id, key) in [(a, "feedrelease"), (b, "feedreleased")] {
                if let Some(expected) = stamp(h, id) {
                    self.releases.retain(|p| p.id != id);
                    self.releases.push(Release {
                        id,
                        key: Some(key),
                        expected,
                        after: pace::LET_GO,
                    });
                }
            }
        }
    }
}
