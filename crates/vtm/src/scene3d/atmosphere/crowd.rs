//! The old game drew all its lamps, but few of them lit the floor. Now that every one does, the eighty tubes of a
//! factory would leave no shadow in it. Lamps that shine on the same floor share the work, and one that burns alone
//! keeps its strength.
use super::{Point, bounce::luma, painted::Painted};
use render::{lights::Light, style::METRE};

/// What a floor throws back on the average before the lamps above it are turned down.
const ENOUGH: f32 = 0.07;
/// Points of the floor that are asked around every lamp, and how many must see it.
const POINTS: u8 = 24;
const FEW: u8 = 4;
/// The points lie this far out, as a share of the reach of the lamp.
const WIDE: f32 = 0.7;
/// The body of a lamp does not stand in its own light.
const BODY: f32 = 0.35 * METRE;

/// What every lamp keeps of its strength. `paint` has the mean colour of the materials of the level.
pub(super) fn shares(lamps: &[Light], painted: &Painted, paint: &[Option<Point>]) -> Vec<f32> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let part = lamps.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let work = lamps.chunks(part).map(|some| {
            scope.spawn(move || {
                let some = some.iter();
                some.map(|one| share(one, lamps, painted, paint))
                    .collect::<Vec<_>>()
            })
        });
        let work = work.collect::<Vec<_>>();
        work.into_iter().flat_map(|w| w.join().unwrap()).collect()
    })
}

fn share(one: &Light, lamps: &[Light], painted: &Painted, paint: &[Option<Point>]) -> f32 {
    let near = |o: &&Light| {
        let apart = length(sub(o.at, one.at));
        o.power > 0. && !std::ptr::eq(*o, one) && apart < WIDE * one.reach + o.reach
    };
    let others = lamps.iter().filter(near).collect::<Vec<_>>();
    if one.power <= 0. || others.is_empty() {
        return 1.;
    }
    let (mut own, mut all, mut seen) = (0., 0., 0);
    for k in 0..POINTS {
        // The disc of a sunflower.
        let out = WIDE * one.reach * ((f32::from(k) + 0.5) / f32::from(POINTS)).sqrt();
        let (sin, cos) = (f32::from(k) * 2.399_963).sin_cos();
        let over = [one.at[0] + out * cos, one.at[1] + out * sin, one.at[2]];
        let Some(floor) = Floor::under(over, one.reach, painted, paint) else {
            continue;
        };
        let mine = floor.lit(one, painted);
        if mine > 0. {
            seen += 1;
            own += mine;
            all += mine + others.iter().map(|o| floor.lit(o, painted)).sum::<f32>();
        }
    }
    if seen < FEW {
        return 1.;
    }
    let enough = own.max(ENOUGH * f32::from(seen));
    (enough / all).min(1.).powf(0.85)
}

struct Floor {
    at: Point,
    normal: Point,
    /// What it throws back. The light pass lifts dark pictures in the same way.
    back: f32,
}

impl Floor {
    fn under(
        mut from: Point,
        mut deep: f32,
        painted: &Painted,
        paint: &[Option<Point>],
    ) -> Option<Self> {
        // The way down may begin inside a ceiling.
        for _ in 0..3 {
            let hit = painted.walls.hit(from, [0., 0., -1.], deep)?;
            from[2] -= hit.distance;
            if hit.front && hit.normal[2] > 0.5 {
                let group = painted.faces[hit.triangle as usize].group;
                let material = painted.groups[group as usize].material;
                let own = paint.get(material as usize).copied().flatten();
                let own = own.map_or(0.1, luma);
                return Some(Self {
                    at: from,
                    normal: hit.normal,
                    back: own * (own.max(0.004) / 0.12).powf(-0.3),
                });
            }
            from[2] -= 1.;
            deep -= hit.distance + 1.;
        }
        None
    }

    /// The light of a lamp this floor throws back.
    fn lit(&self, lamp: &Light, painted: &Painted) -> f32 {
        let way = sub(lamp.at, self.at);
        let far = length(way);
        if far < 1. || far >= lamp.reach {
            return 0.;
        }
        let to = way.map(|v| v / far);
        let facing = (0..3).map(|k| to[k] * self.normal[k]).sum::<f32>();
        let given = lamp.strength() * lamp.fade(far) * lamp.aim(to.map(|v| -v));
        let back = given * facing.max(0.) * luma(lamp.colour) * self.back;
        if back < 0.02 * ENOUGH {
            return 0.;
        }
        let end = far - BODY.min(far * 0.5);
        let [from, to] = [
            std::array::from_fn(|k| self.at[k] + self.normal[k] * 2.),
            std::array::from_fn(|k| self.at[k] + to[k] * end),
        ];
        if painted.walls.open(from, to) {
            back
        } else {
            0.
        }
    }
}

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

fn length(a: Point) -> f32 {
    a.iter().map(|v| v * v).sum::<f32>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::atmosphere::Lamp;

    /// A floor of sixty metres, and a wall across its middle if asked for.
    fn hall(wall: bool) -> Painted {
        let m = 30. * METRE;
        let mut corners = vec![
            [-m, -m, 0.],
            [m, -m, 0.],
            [m, m, 0.],
            [-m, -m, 0.],
            [m, m, 0.],
            [-m, m, 0.],
        ];
        if wall {
            corners.extend([
                [0., -m, 0.],
                [0., m, 0.],
                [0., m, m],
                [0., -m, 0.],
                [0., m, m],
                [0., -m, m],
            ]);
        }
        Painted::bare(corners)
    }

    fn lamp(x: f32, y: f32) -> Light {
        Light::from(Lamp {
            cone: None,
            at: [x * METRE, y * METRE, 3. * METRE],
            radius: 9. * METRE,
            colour: [1.; 3],
            power: 1.,
            wick: false,
            enclosed: false,
        })
    }

    #[test]
    fn a_lamp_alone_keeps_its_strength() {
        let paint = [Some([0.2; 3])];
        assert_eq!(shares(&[lamp(0., 0.)], &hall(false), &paint), [1.]);
        let far = [lamp(-20., 0.), lamp(20., 0.)];
        assert_eq!(shares(&far, &hall(false), &paint), [1.; 2]);
        // Behind a wall it is alone as well.
        let near = [lamp(-1.5, 0.), lamp(1.5, 0.)];
        assert_eq!(shares(&near, &hall(true), &paint), [1.; 2]);
        assert!(shares(&near, &hall(false), &paint)[0] < 1.);
    }

    #[test]
    fn a_crowd_shares_the_work() {
        let lamps = (0..49)
            .map(|i| lamp((i % 7) as f32 * 3. - 9., (i / 7) as f32 * 3. - 9.))
            .collect::<Vec<_>>();
        let paint = [Some([0.2; 3])];
        let kept = shares(&lamps, &hall(false), &paint);
        // The middle has the most neighbours, a corner the fewest.
        assert!(kept[24] < 0.35 && kept[0] > 1.4 * kept[24], "{kept:?}");
        // A coal cellar needs more light than a hall of marble.
        let dark = shares(&lamps, &hall(false), &[Some([0.01; 3])]);
        assert!(dark[24] > 1.5 * kept[24], "{dark:?}");
        // What gives no light takes none away.
        let mut off = lamps.clone();
        for lamp in &mut off[1..] {
            lamp.power = 0.;
        }
        assert_eq!(shares(&off, &hall(false), &paint)[0], 1.);
    }
}
