//! Marching order when the party is walking together between fights.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::gate) enum Formation {
    #[default]
    Trail,
    Wedge,
    Pairs,
    Line,
}

impl Formation {
    pub const ALL: [Self; 4] = [Self::Trail, Self::Wedge, Self::Pairs, Self::Line];

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Trail => "Trail",
            Self::Wedge => "Wedge",
            Self::Pairs => "Pairs",
            Self::Line => "Line",
        }
    }

    /// Forward and side distances, relative to the leader's facing. The trail
    /// follows each actual footstep instead of aiming for fixed places.
    fn offsets(self) -> Option<[[f32; 2]; 3]> {
        Some(match self {
            Self::Trail => return None,
            Self::Wedge => [[-1.6, -1.45], [-1.6, 1.45], [-3.1, 0.]],
            Self::Pairs => [[0., 1.65], [-1.9, 0.], [-1.9, 1.65]],
            Self::Line => [[0., -1.6], [0., 1.6], [0., -3.2]],
        })
    }
}

/// Reuse the same places between steps. Recheck them when the leader turns,
/// a door changes or a scout rejoins. None means single file for everyone.
pub(in crate::gate) struct March {
    ways: u64,
    origin: Pos,
    facing: [f32; 2],
    followers: usize,
    shape: Formation,
    places: Option<[Pos; 3]>,
}

impl March {
    fn fit(&self, h: &Handle, map: &nav::Map) -> Option<[Pos; 3]> {
        let offsets = self.shape.offsets()?;
        let [x, y, z] = self.origin;
        let [dx, dy] = self.facing;
        let len = dx.hypot(dy);
        let (dx, dy) = if len < 0.001 {
            (1., 0.)
        } else {
            (dx / len, dy / len)
        };
        let mut places = [[0.; 3]; 3];
        let mut tree = None;
        let (start, _) = map.locate(self.origin);
        for (i, [ahead, side]) in offsets.into_iter().take(self.followers).enumerate() {
            let raw = [
                x + METRE * (dx * ahead - dy * side),
                y + METRE * (dy * ahead + dx * side),
                z,
            ];
            let (cell, at) = map.locate(raw);
            if distance(raw, at) > 0.4 * METRE || map.flood(cell) || !map.sight(h, self.origin, at)
            {
                return None;
            }
            // Two nearby floors can be a long walk apart around a corner,
            // or on opposite sides of a ledge.
            if cell != start {
                let tree = tree.get_or_insert_with(|| map.tree(self.origin));
                let route = map.route(tree, self.origin, at)?;
                if nav::length(self.origin, &route) > distance(self.origin, at) * 1.4 + 12. {
                    return None;
                }
            }
            places[i] = at;
        }
        Some(places)
    }
}

impl Gate {
    pub(super) fn march_slots(&mut self, h: &Handle) -> Option<[Pos; 3]> {
        let shape = self.settings.taste.formation;
        if shape == Formation::Trail
            || self.formation_held
            || self.campaign.party.waiting
            || self.map.faces.is_empty()
        {
            return None;
        }
        let followers = (1..self.team())
            .filter(|&i| !self.campaign.party.others[i - 1].waiting && self.units[i].alive())
            .count();
        if followers == 0 {
            return None;
        }
        let ways = self.map.ways();
        let origin = self.hero().at;
        let facing = self.hero().condition.facing;
        if let Some(last) = &self.march
            && last.shape == shape
            && last.ways == ways
            && last.followers == followers
            && distance(last.origin, origin) < 0.20 * METRE
            && last.facing == facing
        {
            return last.places;
        }
        let mut march = March {
            ways,
            origin,
            facing,
            followers,
            shape,
            places: None,
        };
        let places = march.fit(h, &self.map);
        march.places = places;
        self.march = Some(march);
        places
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn party() -> (Gate, Handle) {
        let mut c = Campaign::with_wilhem();
        c.party.others.extend([Partner::serena(), Partner::erik()]);
        let mut g = Gate::new(1, c, None);
        g.map = nav::Map::practice_floor();
        g.formation_held = false;
        for i in 0..g.team() {
            let mut u = Unit::new(16 + i as i32, 90 + i, Kind::Christof, [0.; 3], 0);
            u.person = Some(g.campaign.sheet(i).party.lead);
            u.condition.facing = [1., 0.];
            g.units.push(u);
        }
        (g, Handle(crate::live::Live::new(Default::default())))
    }

    #[test]
    fn choose_each_shape_and_walk_into_place() {
        for shape in Formation::ALL {
            let (mut g, h) = party();
            g.act(&h, Action::Formation(shape));
            assert_eq!(g.settings.taste.formation, shape);
            let Some(places) = g.march_slots(&h) else {
                assert_eq!(shape, Formation::Trail);
                continue;
            };
            for _ in 0..35 {
                g.company_tick(&h, 33);
            }
            for (i, p) in places.into_iter().enumerate() {
                assert!(distance(g.units[i + 1].at, p) < 6., "{shape:?} {i}");
                assert!(g.turns[i].follow.is_empty());
                for other in &g.units[..=i] {
                    assert!(distance(other.at, p) > METRE);
                }
            }
        }
    }

    #[test]
    fn linked_members_fill_gaps_and_turn_with_the_leader() {
        let (mut g, h) = party();
        g.settings.taste.formation = Formation::Wedge;
        let original = g.march_slots(&h).unwrap();
        g.campaign.party.others[0].waiting = true;
        g.units[0].condition.facing = [0., 2.];
        let rotated = g.march_slots(&h).unwrap();
        assert_eq!(rotated[0], [-original[0][1], original[0][0], 0.]);
        assert_eq!(rotated[2], [0.; 3]);
        for _ in 0..10 {
            g.company_tick(&h, 100);
        }
        assert_eq!(g.units[1].at, [0.; 3]);
        assert!(distance(g.units[2].at, rotated[0]) < 6.);
        assert!(distance(g.units[3].at, rotated[1]) < 6.);
        g.campaign.party.waiting = true;
        assert!(g.march_slots(&h).is_none());
    }

    #[test]
    fn the_whole_group_falls_in_behind_in_narrow_or_disconnected_rooms() {
        let (mut g, h) = party();
        g.settings.taste.formation = Formation::Wedge;
        g.map = nav::Map::rooms(&[(-600., 600., 32.)], &[]);
        assert!(g.march_slots(&h).is_none());
        g.units[1].at = [-225., 0., 0.];
        g.company_tick(&h, 50);
        assert!(g.units[1].at[0] > -225.);
        assert_eq!(g.units[1].at[1], 0.);
        g.map = nav::Map::rooms(&[(-600., -40., 300.), (-40., 600., 300.)], &[]);
        g.map.serial += 1;
        assert!(g.march_slots(&h).is_none());
        assert_eq!(g.settings.taste.formation, Formation::Wedge);
        g.map = nav::Map::practice_floor();
        assert!(g.march_slots(&h).is_some());
    }
}
