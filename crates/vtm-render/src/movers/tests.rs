use super::*;
use crate::cast::Walls;
use crate::sight::tests::hall;

const SIDE: f32 = 512.;

/// Somebody 100 units tall, made of many small triangles.
fn person([x, y, z]: Vec3) -> Vec<Vec3> {
    let mut corners = Vec::new();
    for i in 0..60 {
        let turn = i as f32 * 0.7;
        let at = [
            x + 12. * turn.cos(),
            y + 12. * turn.sin(),
            z + i as f32 * 1.6,
        ];
        corners.extend([
            at,
            [at[0] + 4., at[1], at[2] + 3.],
            [at[0], at[1] + 4., at[2] + 3.],
        ]);
    }
    corners
}

fn lamp(at: Vec3) -> Light {
    Light {
        at,
        reach: 500.,
        size: 6.,
        ..Light::default()
    }
}

struct Room {
    corners: Vec<Vec3>,
    walls: Vec<Block>,
    table: Table,
    sights: Sights,
}

impl Room {
    fn new(lamps: Vec<Light>) -> Self {
        let corners = hall();
        let table = Table::new([[-900., -600., 0.], [900., 600., 330.]], lamps);
        let sights = Sights::new(&table.lights, &corners, &Walls::new(&corners));
        Self {
            walls: walls(&corners),
            corners,
            table,
            sights,
        }
    }
    fn scene<'a>(&'a self, actors: &'a [Vec3], moving: &'a [Light], time: f32) -> Scene<'a> {
        let hero = actors.first().copied().unwrap_or_default();
        Scene {
            table: &self.table,
            moving,
            sights: Some(&self.sights),
            actors,
            walls: &self.walls,
            eyes: [[hero[0], hero[1] - 300., 200.], hero],
            time,
            side: SIDE,
        }
    }
}

#[test]
fn blocks_hold_every_triangle_once_in_the_order_they_came() {
    let mut corners = Vec::new();
    for i in 0..40 {
        corners.extend(person([i as f32 * 90., (i % 7) as f32 * 300., 0.]));
    }
    for most in [BODIES, 12] {
        let list = blocks(&corners, BODY, most);
        assert!(list.len() <= most);
        let mut next = 0;
        for block in &list {
            assert_eq!(block.range.start, next);
            next = block.range.end;
            for corner in &corners[block.range.start as usize..next as usize] {
                assert!((0..3).all(|k| block.lo[k] <= corner[k] && corner[k] <= block.hi[k]));
            }
        }
        assert_eq!(next as usize, corners.len());
    }
}

#[test]
fn only_the_lamps_that_light_somebody_get_a_place() {
    // One right beside, one behind the free wall, one that does not reach as far.
    let room = Room::new(vec![
        lamp([-200., 0., 200.]),
        lamp([120., 0., 200.]),
        lamp([-800., -500., 200.]),
    ]);
    let actors = person([-120., 40., 0.]);
    let plan = Memory::default().plan(&room.scene(&actors, &[], 0.));
    assert_eq!(plan.slots, [(0, 1.)]);
    assert!(plan.used > 0 && plan.used <= 3, "{} tiles", plan.used);
    assert!(plan.draws.iter().all(|d| !d.walls && d.index < 6));
    // Without the sight maps nobody knows about the wall.
    let mut scene = room.scene(&actors, &[], 0.);
    scene.sights = None;
    assert_eq!(Memory::default().plan(&scene).slots.len(), 2);
    // And nothing is drawn where nobody is.
    let empty = Memory::default().plan(&room.scene(&[], &[], 0.));
    assert!(empty.slots.is_empty() && empty.draws.is_empty());
}

#[test]
fn a_shadow_never_jumps_while_somebody_walks() {
    let lamps = (0..60).map(|i| {
        let turn = i as f32 * 2.4;
        let far = 30. + 6. * i as f32;
        lamp([-450. + far * turn.cos(), far * turn.sin(), 220.])
    });
    let room = Room::new(lamps.collect());
    let mut memory = Memory::default();
    let mut last: Option<Vec<f32>> = None;
    let mut most = 0;
    for frame in 0..240 {
        let actors = person([-700. + 2. * frame as f32, -60., 0.]);
        let time = frame as f32 / 60.;
        let plan = memory.plan(&room.scene(&actors, &[], time));
        assert!(plan.used <= TILES && plan.slots.len() <= STILL);
        most = most.max(plan.slots.len());
        let shares: Vec<f32> = (0..room.table.lights.len())
            .map(|i| plan.slot(i).map_or(0., |s| s.fract() / 0.99))
            .collect();
        if let Some(last) = &last {
            for (a, b) in last.iter().zip(&shares) {
                assert!((a - b).abs() <= 1. / 60. / FADE + 0.001, "{a} {b}");
            }
        }
        last = Some(shares);
    }
    assert!(most > 5, "{most}");
}

#[test]
fn every_lamp_on_the_move_has_tiles_of_its_own() {
    let fixed = (0..30).map(|i| Light {
        power: 9.,
        ..lamp([-500. + 9. * i as f32, 100. - 7. * i as f32, 200.])
    });
    let room = Room::new(fixed.collect());
    let fixed = room.table.lights.len();
    let actors = person([-400., 0., 0.]);
    let mut moving: Vec<Light> = (0..MOVING)
        .map(|i| lamp([-420. + 15. * i as f32, 30., 90.]))
        .collect();
    moving[3].shadow = false;
    let plan = Memory::default().plan(&room.scene(&actors, &moving, 0.));
    assert_eq!(plan.slot(fixed + 3), None);
    for i in (0..MOVING).filter(|i| *i != 3) {
        assert!(plan.slot(fixed + i).is_some_and(|s| s.fract() > 0.98));
    }
    assert!(plan.slots.len() >= MOVING, "the fixed lamps find room too");
    assert_eq!(plan.tiles[0].2.side, SIDE);
    let size = [ACROSS as f32 * SIDE, DOWN as f32 * SIDE];
    for (i, (_, _, a)) in plan.tiles.iter().enumerate() {
        assert!((0..2).all(|k| a.at[k] >= 0. && a.at[k] + a.side <= size[k]));
        for (_, _, b) in &plan.tiles[..i] {
            let apart = (0..2).any(|k| a.at[k] + a.side <= b.at[k] || b.at[k] + b.side <= a.at[k]);
            assert!(apart, "{a:?} {b:?}");
        }
    }
    // All of the hall is in its reach or none of it is drawn, and never outside the list.
    let count = room.corners.len() as u32;
    let walls: Vec<_> = plan.draws.iter().filter(|d| d.walls).collect();
    assert!(!walls.is_empty() && walls.iter().all(|d| d.range.end <= count));
}

#[test]
fn the_large_tiles_stay_with_a_lamp_until_another_is_much_stronger() {
    let room = Room::new(Vec::new());
    let actors = person([-400., 0., 0.]);
    let mut memory = Memory::default();
    let mut first = |a: f32, b: f32, time: f32| {
        let mut moving = [lamp([-420., 30., 90.]), lamp([-380., -30., 90.])];
        moving[0].power = a;
        moving[1].power = b;
        let plan = memory.plan(&room.scene(&actors, &moving, time));
        plan.slots[0].0
    };
    assert_eq!(first(1., 0.8, 0.), 0);
    assert_eq!(first(1., 1.3, 0.1), 0);
    assert_eq!(first(1., 1.7, 0.2), 1);
    assert_eq!(first(1., 0.8, 0.3), 1);
}

#[test]
fn the_rows_hold_a_tile_for_every_side_that_is_drawn() {
    let room = Room::new(vec![lamp([-200., 0., 200.])]);
    let actors = person([-120., 40., 0.]);
    let plan = Memory::default().plan(&room.scene(&actors, &[lamp([-300., 0., 90.])], 0.));
    let rows = plan.rows(&[], [0.; 3]);
    assert_eq!(rows.len() as u64 * 4, BYTES);
    for draw in &plan.draws {
        let row = &rows[draw.index as usize * ROW..][..ROW];
        assert_eq!(row[7], draw.spot.side);
        assert_eq!([row[8], row[9]], draw.spot.at);
    }
    let sides = rows[..TILE_FLOATS]
        .chunks(ROW)
        .filter(|row| row[7] > 0.)
        .count();
    assert_eq!(sides, plan.tiles.len());
}

#[test]
fn contacts_follow_the_feet_of_the_nearest_visible_figures() {
    let pose = [[-7., 4., 2.], [7., 12., 3.], [90., -40., 104.]];
    assert!(Footprint::from_pose(&pose, 0.).is_none());
    assert!(Footprint::from_pose(&[], 1.).is_none());
    let feet = Footprint::from_pose(&pose, 0.6).unwrap();
    assert_eq!(feet.centre, [0., 8., 2.]);
    let mut crowd = vec![feet; CONTACTS + 1];
    crowd[0].centre[0] = 900.;
    let rows = Plan::default().rows(&crowd, [0.; 3]);
    assert_eq!(rows.len(), FLOATS);
    for foot in rows[TILE_FLOATS..].chunks_exact(8) {
        assert_eq!(foot[..4], [0., 8., 2., 0.6]);
        assert!(foot[4] > 0. && foot[5] > foot[4]);
    }
}
