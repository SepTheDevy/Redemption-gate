//! A fallen boss leaves one choice. The three alternatives share one saved
//! place, including the marks and fitted stones that the player inspected.
use super::*;

impl Campaign {
    pub(in crate::gate) fn trophy_at(&self, at: Pos) -> Option<&Pile> {
        self.ground
            .iter()
            .find(|p| p.one && p.here(self) && p.at == at)
    }

    pub(in crate::gate) fn free_ground(&self, at: Pos) -> Pos {
        let mut place = at;
        // A heap is addressed by its coordinates, including in an open menu.
        // A slight displacement keeps every heap independently selectable.
        for offset in 0..=self.ground.len() {
            place[0] = at[0] + offset as f32 * 3.;
            if !self.ground.iter().any(|p| p.here(self) && p.at == place) {
                break;
            }
        }
        place
    }

    pub(in crate::gate) fn take_trophies_along(&mut self, arrival: Pos) {
        for i in 0..self.ground.len() {
            if self.ground[i].one && !self.ground[i].here(self) {
                let at = self.free_ground(arrival);
                let p = &mut self.ground[i];
                p.room = self.journey.room;
                p.floor = self.floor;
                p.at = at;
            }
        }
    }

    pub(in crate::gate) fn inherit_trophies(&mut self) {
        self.ground.retain(|p| {
            if p.one
                && let Some(&first) = p.pieces.0.first()
            {
                self.bag.add(first.item, 1);
                self.bag.pieces.0.push(first);
            }
            !p.one
        });
    }
}

impl Gate {
    pub(in crate::gate) fn lay_trophy(&mut self, key: usize, at: Pos, name: &str) -> bool {
        let c = &mut self.campaign;
        let Some(pieces) = c.trophy(key) else {
            return false;
        };
        c.ground.push(Pile {
            room: c.journey.room,
            floor: c.floor,
            at: c.free_ground(at),
            stacks: Vec::new(),
            pieces: inventory::Stock(pieces),
            one: true,
        });
        self.lay_piles();
        self.log(format!(
            "By custom you keep one thing of the fallen. Three pieces lie beside {name}."
        ));
        true
    }

    pub(in crate::gate) fn dropped_site(&self, at: Pos) -> Option<usize> {
        self.sites
            .iter()
            .position(|s| s.at == at && s.kind == SiteKind::Dropped && !s.used)
    }

    /// Only the offer is transient. Closing the window leaves the choice on
    /// the ground. A new room or a reload gives it another chance to be seen.
    pub(in crate::gate) fn offer_trophy(&mut self) {
        if self.phase != Phase::Explore
            || self.startup
            || self.cinematic()
            || self.walk.is_some()
            || self.reload.is_some()
            || self.timer != 0
            || self.panel != Panel::World
            || self.story.shop.is_some()
            || self.story.talk.is_some()
            || self.hud.hidden
            || self.new_screen()
                && (self.ui.windows.any() || self.ui.ask.is_some() || self.ui.menu.is_some())
        {
            return;
        }
        let Some((index, mark)) = self.campaign.ground.iter().find_map(|p| {
            if !p.one || !p.here(&self.campaign) {
                return None;
            }
            let mark = p.pieces.0.first()?.mark;
            (!self.shelf.offered.contains(&mark)).then_some((self.dropped_site(p.at)?, mark))
        }) else {
            return;
        };
        self.shelf.offered.push(mark);
        self.panel = Panel::Loot(index);
        self.pass_on(self.panel, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::transfer::{Holder, Pick, tests::gate};
    use prague::Room;

    const AT: Pos = [24., 40., 1.];
    const BOSS: usize = 62;

    fn laid() -> (Gate, Handle, Pos, Vec<inventory::Piece>) {
        let (mut g, h) = gate();
        assert!(g.lay_trophy(BOSS, AT, "the captain"));
        let pile = g.campaign.ground.last().unwrap();
        let (at, three) = (pile.at, pile.pieces.0.clone());
        g.shelf.trophy = Some(at);
        (g, h, at, three)
    }

    #[test]
    fn trophy_offers_three_different_pieces_that_never_change() {
        for room in [
            Room::Mines,
            Room::Place(17),
            Room::Place(77),
            Room::Place(94),
        ] {
            for seed in 1..=64 {
                let mut c = Campaign::default();
                c.loot_seed = seed;
                c.journey.room = room;
                let three = c.trophy(BOSS).expect("three pieces");
                assert_eq!(three, c.trophy(BOSS).unwrap());
                c.ground.push(Pile {
                    room,
                    floor: c.floor,
                    at: AT,
                    stacks: Vec::new(),
                    pieces: inventory::Stock(three),
                    one: true,
                });
                assert!(c.valid_ground() && c.unique_pieces(), "{room:?} {seed}");
                let saved = serde_json::to_vec(&c).unwrap();
                assert!(serde_json::from_slice::<Campaign>(&saved).unwrap() == c);
            }
        }
    }

    #[test]
    fn trophy_gives_one_piece_as_it_was_shown_and_keeps_the_decision() {
        for k in 0..3 {
            let (mut g, h, at, three) = laid();
            let to = g.campaign.party.lead;
            assert!(g.take_all(&h, to).is_err());
            assert_eq!(g.campaign.trophy_at(at).unwrap().pieces.0, three);
            let pick = Pick::Exact(three[k].mark);
            let moved = g.take(&h, &[(Holder::Ground(at), pick)], to).unwrap();
            assert_eq!(moved.picks(), [pick]);
            assert_eq!(
                g.campaign.exact(Holder::Person(to), three[k].mark),
                Some(three[k])
            );
            assert!(g.campaign.trophy_at(at).is_none());
            for other in three.iter().filter(|p| p.mark != three[k].mark) {
                assert!(!g.campaign.live_pieces().any(|p| p.mark == other.mark));
            }
            assert!(g.campaign.valid());
        }
    }

    #[test]
    fn trophy_too_heavy_to_carry_waits_or_goes_to_storage() {
        let (mut g, h, at, three) = laid();
        let to = g.campaign.party.lead;
        while g.campaign.room_for(Holder::Person(to), Item::Mail) > 0 {
            g.campaign.bag.add(Item::Mail, 1);
        }
        while g.campaign.room_for(Holder::Person(to), three[0].item) > 0 {
            g.campaign.bag.add(Item::Sword, 1);
        }
        let list = [(Holder::Ground(at), Pick::Exact(three[0].mark))];
        let refused = g.take(&h, &list, to);
        assert!(refused.is_err() || refused.unwrap().done.is_empty());
        assert_eq!(g.campaign.trophy_at(at).unwrap().pieces.0, three);
        g.take(&h, &list, Holder::Storage).unwrap();
        assert_eq!(
            g.campaign.exact(Holder::Storage, three[0].mark),
            Some(three[0])
        );
        assert!(g.campaign.trophy_at(at).is_none() && g.campaign.valid());
    }

    #[test]
    fn trophy_follows_the_party_and_an_awakening_keeps_the_first() {
        let (mut g, _, _, three) = laid();
        let c = &mut g.campaign;
        c.journey.room = Room::Place(18);
        let arrival = [300., 12., 4.];
        c.take_trophies_along(arrival);
        assert_eq!(c.trophy_at(arrival).unwrap().pieces.0, three);
        assert!(c.valid_ground());
        c.inherit_trophies();
        assert!(c.ground.iter().all(|p| !p.one));
        assert_eq!(c.bag.by_mark(three[0].mark), Some(three[0]));
        assert!(c.bags_valid());
    }
}
