//! People whom an original script takes off the stage for good.
use super::super::*;

/// The script, the person, and whether the convent keeps them away after a reload.
const GOING: [(&str, usize); 3] = [("HAVN_7_4", 28), ("HAVN_7_4", 29), ("CNVT_7_1", GEZA)];
/// Archbishop Geza in the convent on the night of the attack.
const GEZA: usize = 64;
const NUN: usize = 63;

impl Gate {
    /// Hides a person whom the script removes, if the game never needs them there again.
    pub(super) fn sends_away(&self, h: &Handle, class: &str, id: i32) -> bool {
        let key = h.run(|r, _| r.index_of(id)).flatten();
        let Some(key) = key.filter(|&k| GOING.contains(&(class, k))) else {
            return false;
        };
        h.run(|r, _| r.gone[key] = true);
        true
    }

    /// Geza and the nun have left the convent once Anezka and Christof have met there.
    pub(in crate::gate) fn settle_convent(&self, h: &Handle) {
        let j = &self.campaign.journey;
        if j.room == Room::Assault && j.watch.witness {
            h.run(|r, _| {
                for key in [NUN, GEZA] {
                    r.gone[key] = true;
                }
            });
        }
    }

    /// The nun prays on until the fight in the convent is over.
    pub(in crate::gate) fn nun_prays(&self, h: &Handle) {
        if let Some(nun) = h.run(|r, _| r.guid(NUN)) {
            Animation::play_script_motion(h, nun, 140, false, 30.);
        }
    }
}
