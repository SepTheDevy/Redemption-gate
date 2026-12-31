//! Where the known ground ends and a way leads on: what is still to explore.
use super::super::*;
use super::places::{Ground, Sign, Spot};
use super::view::Flat;

/// Less unseen ground than this behind an opening is a corner, not a way.
const WORTH: f32 = 14. * METRE * METRE;
/// Openings nearer to each other than this are one way.
const ONE: f32 = 5. * METRE;
/// No more signs than this, the nearest first.
const MOST: usize = 9;

/// A way that nobody has gone to its end.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Way {
    cell: usize,
    at: Pos,
    /// Which way it leads on.
    to: Flat,
}
/// The ways found, and what they depend on: the floors seen and the doors.
pub(super) type Found = ((usize, Ground), Vec<Way>);

/// "north-east" for a direction. North is up on the map.
fn wind([x, y]: Flat) -> &'static str {
    const ALL: [&str; 8] = [
        "east",
        "north-east",
        "north",
        "north-west",
        "west",
        "south-west",
        "south",
        "south-east",
    ];
    let turn = y.atan2(x) / std::f32::consts::TAU * 8.;
    ALL[(turn.round() as i32).rem_euclid(8) as usize]
}
fn area(corners: &[Pos]) -> f32 {
    let next = corners.iter().cycle().skip(1);
    let twice: f32 = corners
        .iter()
        .zip(next)
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum();
    twice.abs() / 2.
}

/// The openings from ground that was seen, and can be reached, to enough
/// ground that was not.
fn find(map: &nav::Map, ways: &nav::Tree, seen: &super::notes::Seen) -> Vec<Way> {
    let open = |a: usize, b: usize| {
        let of = |i: usize| map.faces[i].centre;
        !map.flood(b) && !map.sealed(of(a), of(b))
    };
    // How much unseen ground hangs together, by floor.
    let mut part = vec![usize::MAX; map.faces.len()];
    let mut size: Vec<f32> = vec![];
    let mut edge: Vec<(usize, usize, Pos, f32)> = vec![];
    for (i, &cost) in ways.cost.iter().enumerate() {
        if cost == u32::MAX || !seen.has(i) {
            continue;
        }
        for (j, at, wide) in map.links(i) {
            if seen.has(j) || !open(i, j) {
                continue;
            }
            if part[j] == usize::MAX {
                let n = size.len();
                part[j] = n;
                size.push(0.);
                let mut next = vec![j];
                while let Some(k) = next.pop() {
                    size[n] += area(&map.faces[k].corners);
                    for (l, ..) in map.links(k) {
                        if part[l] == usize::MAX && !seen.has(l) && open(k, l) {
                            part[l] = n;
                            next.push(l);
                        }
                    }
                }
            }
            if size[part[j]] >= WORTH {
                edge.push((i, j, at, wide));
            }
        }
    }
    let mut found = vec![];
    while let Some(first) = edge.pop() {
        let mut one = vec![first];
        let mut k = 0;
        while k < one.len() {
            let at = one[k].2;
            let (near, far) = edge.into_iter().partition(|e| distance(e.2, at) < ONE);
            one.extend::<Vec<_>>(near);
            edge = far;
            k += 1;
        }
        let mut to = [0.; 2];
        for (i, j, _, wide) in &one {
            let (a, b) = (map.faces[*i].centre, map.faces[*j].centre);
            let long = distance(a, b).max(1.);
            (0..2).for_each(|k| to[k] += (b[k] - a[k]) / long * wide);
        }
        // The sign stands at the widest opening, still on seen ground.
        one.sort_by(|a, b| b.3.total_cmp(&a.3));
        let place = one.iter().find_map(|e| stand(map, ways, seen, e));
        if let Some((cell, at)) = place {
            found.push(Way { cell, at, to });
        }
    }
    found.sort_by_key(|w| ways.cost[w.cell]);
    found.truncate(MOST);
    found
}
/// Where a sign for this opening stands, and on which floor. Right at the
/// opening the floor beyond can be as near as the known one, and the walk
/// there would be refused. Step back until the place counts as known ground.
fn stand(
    map: &nav::Map,
    ways: &nav::Tree,
    seen: &super::notes::Seen,
    (from, _, at, _): &(usize, usize, Pos, f32),
) -> Option<(usize, Pos)> {
    let middle = map.faces[*from].centre;
    [0.15, 0.3, 0.5, 0.75, 1.].into_iter().find_map(|back| {
        // Ask twice: once put on its floor, a point where floors overlap can
        // count for another one, and the walk asks about that point.
        let (_, at) = map.locate(nav::mix(*at, middle, back));
        let cell = map.locate(at).0;
        let known = seen.has(cell) && !map.flood(cell) && ways.cost[cell] != u32::MAX;
        known.then_some((cell, at))
    })
}

impl Gate {
    /// The ways that lead on from what somebody has seen, the nearest first.
    /// They say nothing about what lies there.
    pub(in crate::gate) fn map_unseen(&mut self) -> Vec<Spot> {
        self.ways();
        let seen = self.floors_seen();
        let Some((ground, ways)) = &self.known.ways else {
            return vec![];
        };
        let now = (seen.count(), *ground);
        if self.known.unseen.as_ref().is_none_or(|f| f.0 != now) {
            self.known.unseen = Some((now, find(&self.map, ways, &seen)));
        }
        let all = self.known.unseen.iter().flat_map(|f| &f.1);
        all.map(|w| Spot {
            sign: Sign::Unseen,
            name: format!("Way to the {}", wind(w.to)),
            at: w.at,
            stand: w.at,
            goal: false,
            action: None,
            mark: None,
            walk: self.can_walk(w.cell),
            locked: false,
            note: None,
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn story_the_winds_have_their_names() {
        let all = [
            [1., 0.],
            [1., 1.],
            [0., 3.],
            [-2., 0.],
            [0.1, -1.],
            [1., -0.9],
        ];
        let names = ["east", "north-east", "north", "west", "south", "south-east"];
        assert_eq!(all.map(wind), names);
    }
    #[test]
    fn story_a_way_leads_on_where_the_eyes_ended() {
        // A hall, a passage to the next hall, and a niche beside the first.
        let map = nav::Map::rooms(
            &[
                (-500., 0., 300.),
                (0., 300., 60.),
                (300., 900., 300.),
                (-540., -500., 60.),
            ],
            &[(0, 1, 0., 55.), (1, 2, 300., 55.), (0, 3, -500., 55.)],
        );
        let mut seen = super::super::notes::Seen::default();
        seen.add(0);
        let of = |seen: &_| find(&map, &map.tree([-100., 0., 0.]), seen);
        let all = of(&seen);
        // The niche is too small to be a way.
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].cell, wind(all[0].to)), (0, "east"));
        assert!(all[0].at[0] < 0., "on seen ground");
        seen.add(1);
        assert_eq!(of(&seen)[0].cell, 1);
        seen.add(2);
        assert!(of(&seen).is_empty());
    }
    #[test]
    fn story_a_sign_stands_where_the_walk_is_allowed() {
        // The unseen floor reaches over the seen one, as steps and ledges do.
        let map = nav::Map::rooms(
            &[(-150., 900., 300.), (-500., 0., 300.)],
            &[(0, 1, 0., 200.)],
        );
        let mut seen = super::super::notes::Seen::default();
        seen.add(1);
        let all = find(&map, &map.tree([-400., 0., 0.]), &seen);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].cell, 1);
        assert_eq!(map.locate(all[0].at).0, 1, "the map takes the click");
        assert!(all[0].at[0] < -150.);
    }
}
