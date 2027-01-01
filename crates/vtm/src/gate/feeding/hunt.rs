//! A Prague street is a finite source of blood. Remember the person, since
//! Old Town changes its thing indices between the warning and the departure.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::gate) enum Citizen {
    Woman,
    OldMan,
    Beggar,
    Drinker,
    Patron,
    Merchant,
    Milkmaid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::gate) enum Hunt {
    Quiet,
    Seen,
}

impl Citizen {
    /// Only these ambient adults. The passerby on the bridge, the refugee
    /// in the Northern Quarter and all the people of the quests stay apart.
    fn in_scene(room: Room, name: &str) -> Option<(Self, &'static str)> {
        use Room::Place;
        Some(match (room, name) {
            (Place(12), "civ05younglady") => (Self::Woman, "Townswoman"),
            (Place(12), "civ01oldman") => (Self::OldMan, "Old man"),
            (Place(12), "civ02beggar") => (Self::Beggar, "Beggar"),
            (Place(14), "civ07drunk") => (Self::Drinker, "Drinker"),
            (Place(14), "civ07drunk_sitting") => (Self::Patron, "Seated patron"),
            (Place(24), "civ04merchant2") => (Self::Merchant, "Merchant"),
            (Place(24), "civ06milkmaid") => (Self::Milkmaid, "Milkmaid"),
            _ => return None,
        })
    }

    fn home(self) -> Room {
        Room::Place(match self {
            Self::Woman | Self::OldMan | Self::Beggar => 12,
            Self::Drinker | Self::Patron => 14,
            Self::Merchant | Self::Milkmaid => 24,
        })
    }

    fn available(self, c: &Campaign) -> bool {
        let j = &c.journey;
        j.room == self.home()
            && j.story.lesson
            && !j.story.hunts.iter().any(|(&other, &outcome)| {
                other == self || outcome == Hunt::Seen && other.home() == j.room
            })
    }
}

impl Hunt {
    pub(in crate::gate) fn warning(seen: bool) -> &'static str {
        if seen {
            "Seen! Feeding ends hunting here."
        } else {
            "Unseen. One feeding per person."
        }
    }
}

impl Gate {
    pub(in crate::gate) fn street_vessels(&mut self, r: &Running) {
        let j = &self.campaign.journey;
        if !j.story.lesson || !matches!(j.room, Room::Place(12 | 14 | 24)) {
            return;
        }
        for (key, t) in r.world.things.iter().enumerate() {
            let Some((person, name)) = Citizen::in_scene(j.room, &t.tmpl) else {
                continue;
            };
            if r.gone[key] || t.thing_type != 0 {
                continue;
            }
            let (cell, at) = self.map.locate(t.position);
            self.sites.push(Site {
                key,
                id: r.guid(key),
                name,
                cell,
                at,
                stand: None,
                loot: Vec::new(),
                container: false,
                kind: SiteKind::Prague(Visit::Hunt(person)),
                used: !person.available(&self.campaign),
            });
        }
    }

    pub(in crate::gate) fn nearest_vessel(&self) -> Option<usize> {
        self.sites
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                let source = match s.kind {
                    SiteKind::Prague(Visit::Sire | Visit::Vessel) => Source::Offer(*i),
                    SiteKind::Prague(Visit::Hunt(_)) => Source::Hunt {
                        site: *i,
                        seen: false,
                    },
                    _ => return false,
                };
                self.drink_limit(source) > 0
            })
            .min_by(|(_, a), (_, b)| {
                let at = self.hero().at;
                distance(at, a.at).total_cmp(&distance(at, b.at))
            })
            .map(|(i, _)| i)
    }

    pub(in crate::gate) fn hunt_available(&self, site: usize) -> bool {
        self.sites.get(site).is_some_and(|s| {
            !s.used && matches!(s.kind, SiteKind::Prague(Visit::Hunt(person)) if person.available(&self.campaign))
        })
    }

    pub(super) fn hunt_source(&self, h: &Handle, site: usize) -> Source {
        let at = self.sites[site].at;
        // A spent vessel is still a bystander. The innkeeper can see too.
        let seen = self.sites.iter().enumerate().any(|(i, s)| {
            i != site
                && matches!(s.kind, SiteKind::Prague(Visit::Hunt(_) | Visit::Keeper))
                && (s.at[2] - at[2]).abs() <= 2. * METRE
                && distance(s.at, at) <= 8. * METRE
                && self.map.sight(h, s.at, at)
        });
        Source::Hunt { site, seen }
    }

    pub(in crate::gate) fn overfeeding_test(&self) -> bool {
        self.conscience_test(self.campaign.party.lead, 5).is_some()
    }

    pub(in crate::gate) fn overfeeding_risk(&self) -> &'static str {
        if self.overfeeding_test() {
            "3 hurts them. Risk losing 1 Humanity."
        } else {
            "3 hurts them. No Conscience roll."
        }
    }

    pub(super) fn hunt(&mut self, h: &Handle, site: usize, seen: bool, n: u8) {
        if !self.offer_near(h, site) {
            self.panel = Panel::World;
            self.message("Feeding interrupted / Out of reach.");
            return;
        }
        let src = self.hunt_source(h, site);
        if src != (Source::Hunt { site, seen }) {
            self.panel = Panel::Feeding(src);
            self.note = "The witnesses have changed. Choose again.".into();
            return;
        }
        let SiteKind::Prague(Visit::Hunt(person)) = self.sites[site].kind else {
            return;
        };
        let Some(v) = self.vitae_mut(HERO) else {
            return;
        };
        let mut supply = 3;
        let gain = v.receive(&mut supply, n);
        if gain == 0 {
            return;
        }
        self.panel = Panel::World;
        let outcome = if seen { Hunt::Seen } else { Hunt::Quiet };
        self.campaign.journey.story.hunts.insert(person, outcome);
        for s in &mut self.sites {
            if let SiteKind::Prague(Visit::Hunt(other)) = s.kind {
                s.used = !other.available(&self.campaign);
            }
        }
        if gain > 2 {
            self.weigh(self.campaign.party.lead, humanity::Cause::Overfeeding);
        }
        let name = self.sites[site].name;
        let harm = if gain > 2 { "hurt" } else { "spared" };
        let news = if seen {
            " / Witnesses warned the others here"
        } else {
            ""
        };
        self.message(format!("{name} {harm} / +{gain} blood{news}"));
        self.save(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Citizen::*;
    use Room::Place;

    #[test]
    fn a_street_hunt_follows_the_person_across_visits_but_not_across_districts() {
        let mut c = Campaign::with_wilhem().enter(Place(12), 8);
        c.journey.story.lesson = false;
        assert!(!Woman.available(&c));
        c.journey.story.lesson = true;
        assert!(Woman.available(&c));
        c.journey.story.hunts.insert(Woman, Hunt::Quiet);
        assert!(!Woman.available(&c));
        assert!(OldMan.available(&c));
        c.journey.story.hunts.insert(OldMan, Hunt::Seen);
        assert!(!Beggar.available(&c));
        c = c.enter(Place(14), 0);
        assert!(Drinker.available(&c));
        assert!(!Woman.available(&c));
        c = c.enter(Place(12), 8);
        assert!(!Woman.available(&c));
        assert!(!Beggar.available(&c));
    }

    #[test]
    fn old_slots_start_with_a_clear_record_and_quest_actors_stay_out() {
        let c = Campaign::with_wilhem();
        let mut story = serde_json::to_value(&c.journey.story).unwrap();
        story.as_object_mut().unwrap().remove("hunts");
        let old: chronicle::Story = serde_json::from_value(story).unwrap();
        assert!(old.hunts.is_empty());
        assert!(Citizen::in_scene(Place(12), "civ05younglady").is_some());
        assert!(Citizen::in_scene(Place(24), "civ05younglady").is_none());
        assert!(Citizen::in_scene(Place(12), "wilhem").is_none());
        assert!(Citizen::in_scene(Place(14), "innkeeper").is_none());
    }
}
