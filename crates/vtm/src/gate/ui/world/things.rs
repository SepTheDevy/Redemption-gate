//! Chests, doors, levers and people who talk: what happens there, and why not.
use super::*;
use crate::gate::world::USE;
use prague::Visit;

impl Gate {
    /// Why this thing cannot be used, before anybody walks to it.
    pub(in crate::gate) fn site_reason(&self, i: usize) -> Option<String> {
        let s = self.sites.get(i)?;
        if self.phase == Phase::Explore && s.used {
            return Some("Nothing left to do here.".into());
        }
        if self.phase != Phase::Explore || !self.action_free() {
            return Some(self.reason(Action::Site(i)));
        }
        if !self.available(s) {
            return Some("Sealed. Open this passage from the far side.".into());
        }
        if matches!(s.kind, SiteKind::Prague(Visit::Hunt(_))) {
            return self.blood_reason(vitae::Power::Feed).map(Into::into);
        }
        let link = self.map.control_links.get(&i)?;
        Some(format!("Sealed. {}", self.sites[*link].name))
    }

    /// Where to stand for it, when the hero is not there yet.
    pub(in crate::gate) fn site_way(&self, h: &Handle, i: usize) -> Option<Pos> {
        let s = &self.sites[i];
        let at = self.hero().at;
        let dest = s.stand.unwrap_or(s.at);
        let d = distance(at, dest);
        let approach = if s.stand.is_some() {
            d > 8.
        } else {
            d > USE
                || self
                    .map
                    .pickups
                    .get(&s.key)
                    .is_some_and(|p| distance(p.from(at), p.target) > USE)
                || s.kind != SiteKind::Prague(Visit::Sword) && !self.map.site_clear(h, at, s)
        };
        approach.then_some(dest)
    }

    pub(in crate::gate) fn no_route(&self) -> &'static str {
        if self.campaign.city() {
            "No route from here."
        } else {
            "No route. Check the waterwheel and side tunnels."
        }
    }

    /// What a press on it does, in words.
    pub(in crate::gate) fn site_verb(&self, i: usize) -> (Deed, String) {
        let s = &self.sites[i];
        let name = s.name;
        let say = |deed, verb: &str| (deed, format!("{verb} {name}"));
        match s.kind {
            SiteKind::Loot if s.container => say(Deed::Use, "Open"),
            SiteKind::Loot | SiteKind::Dropped => say(Deed::Take, "Take"),
            SiteKind::Prague(Visit::Door(_)) => say(Deed::Use, "Travel to"),
            SiteKind::Prague(Visit::Sword) => (Deed::Take, "Take broadsword".into()),
            SiteKind::Prague(Visit::Hunt(_) | Visit::Vessel) => say(Deed::Use, "Feed on"),
            SiteKind::Prague(Visit::Sire) => (Deed::Use, name.into()),
            SiteKind::Prague(Visit::Event(_)) => match name {
                "Reliquary" | "Shem" | "Fragment of Nod" | "Vitae" | "Skull of Lamia"
                | "Bone key" => say(Deed::Take, "Take"),
                "Garinol’s journal" | "Mercurio’s journal" => say(Deed::Use, "Read"),
                "Garinol’s study" | "Mercurio’s chamber" => say(Deed::Use, "Open"),
                "Ilig" | "Prince Brandl" | "Mendel" | "Garinol" | "Josef" => {
                    say(Deed::Talk, "Talk to")
                }
                _ => (Deed::Use, name.into()),
            },
            SiteKind::Prague(Visit::Passage(_) | Visit::Coffin) => (Deed::Use, name.into()),
            SiteKind::Prague(_) => say(Deed::Talk, "Talk to"),
            _ => say(Deed::Use, "Use"),
        }
    }
}
