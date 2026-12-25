//! Lights without faces: flames, arcs and halos. The game draws them as small soft pictures that always look at the
//! camera. A fire is a cloud of such sprites added to each other, so its shape and its colour show only when the whole
//! cloud is put together: this module does that for a fire that has burnt for a while.

use std::f64::consts::{PI, TAU};

use render::world3d::particles::Definition;
use vtm_formats::ent::particles::PType;

use super::cluster::{Blob, Point};
use super::{brightest, f64v};

/// A round light has four times the surface that one sees of it from one side.
const ALL_SIDES: f64 = 4.0;

/// The soft round pictures of the sprites: their mean brightness, the mean of its square, how bright their middle
/// looks, linear, and how far their light spreads from there, as a share of half a side.
const SPRITE_MEAN: f64 = 0.28;
const SPRITE_SQUARE: f64 = 0.155;
const SPRITE_MIDDLE: f64 = 0.5;
const SPRITE_SPREAD: f64 = 0.39;

/// A sprite of a fire is up to a quarter larger than its effect says, lives up to a second longer, and the next one
/// follows up to 19 milliseconds later. These are the means.
const LARGER: f64 = 1.125;
const LONGER: f64 = 0.5;
const LATER: f64 = 9.5;

/// The steps in which the life of the sprites is followed, and the cells across and up in which their light is added.
const AGES: usize = 24;
const ACROSS: usize = 12;
const UP: usize = 36;

/// The sprites of one age.
struct Puff {
    /// Their middle above the thing, and the variance of their light around it, to the side and upwards.
    height: f64,
    wide: f64,
    tall: f64,
    /// The area of all of them together.
    area: f64,
    colour: [f64; 3],
}

/// The light of a particle effect, in the space of the thing that carries it.
pub(super) fn light(d: &Definition) -> Blob {
    match d.ptype {
        PType::Beam => beam(d),
        PType::Fire => cloud(&fire(d)),
        _ => cloud(&ring(d)),
    }
}

/// Light that fills a ball or a longer round body around `at` and shines to all sides.
pub(super) fn ball(at: Point, half: [f64; 3], colour: [f64; 3]) -> Blob {
    let flow = ALL_SIDES * PI * half[0].max(half[1]) * half[2];
    let rgb = colour.map(|c| c * flow);
    Blob {
        flow,
        square: flow,
        rgb,
        shown: rgb,
        ..Blob::default()
    }
    .placed(at, diagonal(half.map(|h| h * h / 3.0)))
}

/// A ray or an arc between the two ends that its effect names.
fn beam(d: &Definition) -> Blob {
    let [from, to] = [d.startpos, d.endpos].map(f64v);
    let size = f64::from(d.startsize.max(d.endsize));
    let half = std::array::from_fn(|i| 0.5 * (to[i] - from[i]).abs().max(size));
    let mut colour = [0.0; 3];
    for left in ages() {
        for (sum, c) in colour.iter_mut().zip(fade(d, left)) {
            *sum += c * c / AGES as f64;
        }
    }
    let top = brightest(colour).max(f64::MIN_POSITIVE);
    ball(
        std::array::from_fn(|i| 0.5 * (from[i] + to[i])),
        half,
        colour.map(|c| c / top),
    )
}

/// The sprites of a fire. They start at the thing and fly apart, rise against the drag of the air, and shrink and
/// fade on their way.
fn fire(d: &Definition) -> Vec<Puff> {
    let mean = f64::from(d.lifespan) / 1000.0 + LONGER;
    let burning = 1000.0 * mean / (f64::from(d.birthrate) + LATER);
    // At any moment there are more sprites with a long life in the air than sprites with a short one.
    let life = mean + LONGER * LONGER / (3.0 * mean);
    let drag = (f64::from(d.drag) / 100.0).max(0.01);
    ages()
        .map(|left| {
            let age = (1.0 - left) * life;
            let slowed = (1.0 - (-drag * age).exp()) / drag;
            let half = LARGER * f64::from(d.startsize) * left;
            let flown =
                square(d.mindist, d.maxdist) + square(d.minspeed, d.maxspeed) * slowed.powi(2);
            let spread = (SPRITE_SPREAD * half).powi(2) + flown / 3.0;
            Puff {
                height: f64::from(-d.gravity) / drag * (age - slowed),
                wide: spread,
                tall: spread,
                area: burning / AGES as f64 * 4.0 * half * half,
                colour: fade(d, left),
            }
        })
        .collect()
}

/// The sprites of an effect that circle around the thing while they rise.
fn ring(d: &Definition) -> Vec<Puff> {
    let life = f64::from(d.lifespan) / 1000.0;
    let every = 0.5 * f64::from(d.minbirthrate + d.maxbirthrate);
    let alive = 1000.0 * life / every.max(1.0);
    ages()
        .map(|left| {
            let half = f64::from(d.endsize) + f64::from(d.startsize - d.endsize) * left;
            let own = (SPRITE_SPREAD * half).powi(2);
            Puff {
                height: f64::from(d.velocity[2]) * (1.0 - left) * life,
                wide: own + 0.5 * square(d.minradius, d.maxradius),
                tall: own,
                area: alive / AGES as f64 * 4.0 * half * half,
                colour: fade(d, left),
            }
        })
        .collect()
}

/// What one sees of a cloud of sprites. It looks the same from all sides.
fn cloud(puffs: &[Puff]) -> Blob {
    let far = |variance: f64| 3.0 * variance.sqrt();
    let edge = |of: &dyn Fn(&Puff) -> f64| puffs.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
    let side = edge(&|p| far(p.wide));
    let top = edge(&|p| p.height + far(p.tall));
    let foot = -edge(&|p| far(p.tall) - p.height);
    let (width, height) = (side / ACROSS as f64, (top - foot) / UP as f64);
    let mut out = Blob::default();
    for (x, z) in (0..ACROSS).flat_map(|x| (0..UP).map(move |z| (x, z))) {
        let x = (x as f64 + 0.5) * width;
        let z = foot + (z as f64 + 0.5) * height;
        let (mut covered, mut haze, mut single) = (0.0, [0.0; 3], [0.0; 3]);
        for p in puffs {
            let away = x * x / p.wide + (z - p.height).powi(2) / p.tall;
            let cover = p.area * (-0.5 * away).exp() / (TAU * (p.wide * p.tall).sqrt());
            covered += cover;
            for i in 0..3 {
                haze[i] += cover * SPRITE_MEAN * p.colour[i];
                single[i] += cover * SPRITE_SQUARE * p.colour[i].powi(2);
            }
        }
        // Many sprites over each other make an even haze. Few of them are seen one by one, and the light of their
        // bright middles counts on its own. The screen shows nothing brighter than white.
        let light: [f64; 3] = std::array::from_fn(|i| (haze[i] * haze[i] + single[i]).min(1.0));
        let bright = brightest(light);
        if bright <= 0.0 {
            continue;
        }
        let middles = SPRITE_MIDDLE * brightest(single) / (SPRITE_SQUARE * covered);
        // The cells cover the right half of the cloud. The left half is the same.
        let flow = ALL_SIDES * 2.0 * width * height * bright;
        let rgb = light.map(|c| c * flow);
        let cell = Blob {
            flow,
            square: flow * bright.max(middles),
            rgb,
            shown: rgb,
            ..Blob::default()
        };
        out.add(&cell.placed([0.0, 0.0, z], diagonal([x * x, x * x, 0.0])));
    }
    out
}

/// The share of their life that sprites of different age have left, from old to young.
fn ages() -> impl Iterator<Item = f64> {
    (0..AGES).map(|i| (i as f64 + 0.5) / AGES as f64)
}

/// The colour of a sprite with this share of its life left. The alpha plays no part when it is added to the scene.
fn fade(d: &Definition, left: f64) -> [f64; 3] {
    [16, 8, 0].map(|shift| {
        let [start, end] = [d.startcolor, d.endcolor].map(|c| f64::from(c >> shift & 255) / 255.0);
        end + (start - end) * left
    })
}

/// The mean square of values spread evenly from `low` to `high`.
fn square(low: f32, high: f32) -> f64 {
    let (low, high) = (f64::from(low), f64::from(high));
    (low * low + low * high + high * high) / 3.0
}

fn diagonal(d: [f64; 3]) -> [Point; 3] {
    std::array::from_fn(|i| std::array::from_fn(|k| if i == k { d[i] } else { 0.0 }))
}

#[cfg(test)]
mod tests {
    use vtm_formats::ent::particles::Particles;
    use vtm_formats::ent::templates::TemplateTable;

    use super::*;

    fn effect(text: &str) -> Blob {
        let effects = Particles::parse(text.as_bytes(), &TemplateTable::new());
        light(&Definition::of(&effects.definitions[0]))
    }

    fn fire(colour: &str) -> Blob {
        effect(&format!(
            "fire bonfire\nstartsize 15\nstartcolor {colour}\nendcolor 00000000\nlifespan 2000\nbirthrate 20\n\
             maxdist 10\nminspeed 20\nmaxspeed 25\nend\n"
        ))
    }

    #[test]
    fn a_fire_glows_near_its_foot() {
        let red = fire("c0ff8000");
        // Its sprites rise by 64 units before they die, but by then they are small and dark.
        let [x, y, z] = red.middle();
        assert_eq!([x, y], [0.0; 2]);
        assert!((10.0..20.0).contains(&z), "{z}");
        // Where many sprites lie over each other, green adds up and red is cut off at white.
        let [r, g, b] = red.colour();
        assert!(r == 1.0 && g > 0.6 && b == 0.0, "{r} {g} {b}");
        assert!(red.square > 0.8 * red.flow);
    }

    #[test]
    fn a_dark_fire_gives_less_light() {
        assert!(fire("c0400000").flow < 0.7 * fire("c0ff0000").flow);
    }

    #[test]
    fn single_sprites_glow_on_their_own() {
        let magic = effect(
            "magic ring\nstartsize 8\nendsize 1\nstartcolor 00ffffff\nendcolor 00000010\nlifespan 3500\n\
             birthrate 50\nminradius 80\nvelocity (0,0,70)\nend\n",
        );
        // About seventy sprites of at most sixteen units on a ring 160 units wide and 245 units high.
        assert!(
            magic.flow < 0.05 * ALL_SIDES * 160.0 * 245.0,
            "{}",
            magic.flow
        );
        assert!(
            magic.square > 0.3 * magic.flow,
            "{}",
            magic.square / magic.flow
        );
        assert!((30.0..70.0).contains(&magic.middle()[2]));
    }
}
