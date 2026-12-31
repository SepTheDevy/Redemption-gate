//! Scenes that wait for the company at a place of their room instead of beginning by themselves.
//!
//! Films and checks start from the state of the story just before such a scene.
use super::*;

impl Story {
    /// Whether the story of room `n` has come to `cue` once the company walks up to it.
    pub(in crate::gate) fn awaits(&self, n: u8, cue: Cue) -> bool {
        let (l, t, h) = (&self.london, &self.temple, &self.heart);
        let (d, s, w) = (&self.ny, &self.sewer, &self.warehouse);
        let (f, c) = (&self.factory, &self.cathedral);
        match (n, cue) {
            (78, Cue::Mugger) => l.intro && !l.mugger,
            (79, Cue::EastFeed) => l.update && !l.feeding,
            (79, Cue::FirstOtto) => l.update && !l.van,
            (79, Cue::OutsideTheatre) => l.update && !l.front,
            (91, Cue::MeetPink) => !l.pink,
            (85, Cue::Proposition) => !t.proposition,
            (85, Cue::MeetLily) => t.proposition && !t.lily,
            (86, Cue::Worship) => !t.worship,
            (87, Cue::Setites) => !t.warning,
            (89, Cue::Lucretia) => !t.met,
            (83, Cue::FindHeart) => h.intro && !h.found,
            (85, Cue::SetiteGuard) => h.found && !h.guard,
            (89, Cue::BarterHeart) => h.guard && !h.barter,
            (92, Cue::Stowaways) => !self.voyage.ambush,
            (93, Cue::MeetGeorge) => !d.george,
            (93, Cue::Homeless) => d.george && !d.homeless,
            (93, Cue::SabbatAttack) => d.homeless && !d.ambush,
            (112, Cue::MeetDev) => d.ambush && !s.device,
            (112, Cue::GetCodes) => s.attached && !s.codes,
            (99, Cue::EnterSewers) => !s.entered,
            (100, Cue::Artwork) => !s.mural,
            (102, Cue::Chamber) => !s.chamber,
            (103, Cue::Smack) => w.entered && !w.smack,
            (103, Cue::Thorne) => w.entered && !w.thorne,
            (105, Cue::BigAl) => !w.exposed,
            (113, Cue::Fred) => w.exposed && !f.fred,
            (114, Cue::Alexandra) => !f.met,
            (98, Cue::OrsiOffice) => !f.office,
            (98, Cue::SistersNY) => f.tossed && f.answer == 0,
            (106, Cue::FinalVuk) => c.help && !c.zulo,
            (108, Cue::WallWhisper) => !c.wall,
            _ => false,
        }
    }
}
