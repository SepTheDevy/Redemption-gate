//! Whoever gets up as a fight begins goes on doing so while the first blows already fall.
use super::*;

pub(in crate::gate) struct Release {
    id: i32,
    expected: u64,
    after: u32,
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
            });
        }
    }

    /// What is left of the clip that brings this figure to its feet.
    pub(in crate::gate) fn rising(&self, id: i32) -> u32 {
        (self.releases.iter().find(|p| p.id == id)).map_or(0, |p| p.after)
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
                stand_up(h, p.id);
            }
            false
        });
    }
}
