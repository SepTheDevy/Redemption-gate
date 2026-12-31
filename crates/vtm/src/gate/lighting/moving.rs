//! Every light that moves or comes and goes: torches, lanterns, spells and lit scenes.
use super::*;
use crate::scene3d::DynamicLight;
use crate::scene3d::atmosphere::magic::ease;
use render::lights::{Light, MOVING};
use render::style::{Gain, Style};

/// Lanterns are followed as far as they light something the player sees.
const LANTERNS: f32 = 28. * METRE;
/// How far the player can always make out the ground around the party, and how brightly.
const PRESENCE: f32 = 7.5 * METRE;
const FAINT: f32 = 0.055;
/// How far the light of a torch is spread. Nobody sees the flame, so wet ground must not show it
/// as a burning patch either.
const SPREAD: f32 = METRE;
/// Lights of spells within this distance of each other shine as one.
const TOGETHER: f32 = METRE;
/// The soft light on a face: how far it reaches and its full strength.
const FACE: (f32, f32) = (4.4 * METRE, 3.3);
/// Next to the strongest light of a spell, one with a smaller share of its light than this throws
/// no shadow, and one with more than the second number throws it in full.
const OUTSHONE: [f32; 2] = [0.3, 0.65];

pub(super) struct Moving<'a> {
    style: &'a Style,
    /// What the party sees by. It stays however crowded a fight gets.
    always: Vec<Light>,
    lights: Vec<Light>,
}

impl<'a> Moving<'a> {
    pub fn new(style: &'a Style) -> Self {
        Self {
            style,
            always: Vec::new(),
            lights: Vec::new(),
        }
    }
    fn dressed(&self, lamp: Lamp, name: &str, halo: f32) -> Light {
        let mut light = atmosphere::dress(lamp, name, self.style);
        light.halo *= halo;
        // Its place changes from frame to frame, so the flicker must not depend on it.
        light.seed = (self.always.len() + self.lights.len()) as f32 * 7.3 + 1.;
        light
    }
    fn add(&mut self, lamp: Lamp, name: &str, halo: f32) {
        let light = self.dressed(lamp, name, halo);
        self.lights.push(light);
    }
    /// A torch is held out of sight above the shoulder. Only a soft glow gives it away.
    pub fn torches<'l>(&mut self, lamps: impl Iterator<Item = &'l Lamp>) {
        for lamp in lamps {
            let mut light = self.dressed(*lamp, "torch", 0.35);
            light.size = light.size.max(SPREAD);
            self.always.push(light);
        }
    }
    /// Disciplines, spells and shots, which come with a colour and a rhythm of their own. A
    /// look can make them all stronger or weaker.
    pub fn spells(&mut self, lights: &[Light]) {
        let gain = self.style.gain(Gain::default(), "magic");
        let lights = lights.iter().map(|l| Light {
            power: l.power * gain.power,
            reach: l.reach * gain.reach,
            halo: l.halo * self.style.halos,
            ..*l
        });
        self.lights.extend(gathered(lights.collect()));
    }
    pub fn magic<'l>(&mut self, lamps: impl Iterator<Item = &'l Lamp>) {
        lamps.for_each(|l| self.add(*l, "magic", 1.));
    }
    /// Light that belongs to a scene and has no source to look at.
    pub fn scene<'l>(&mut self, lamps: impl Iterator<Item = &'l Lamp>) {
        lamps.for_each(|l| self.add(*l, "light", 0.));
    }
    /// Lights the engine's own scripts gave to spells, shots and explosions.
    pub fn scripted(&mut self, lights: &[DynamicLight]) {
        for l in lights.iter().filter(|l| !l.carried) {
            let peak = l.colour.iter().copied().fold(0., f32::max);
            if peak < 1. || l.intensity < 1. {
                continue;
            }
            let lamp = Lamp {
                at: l.pos.map(|v| v as f32),
                radius: l.intensity * 1.2,
                colour: l.colour.map(|c| (c.max(0.) / peak).powi(2)),
                power: 1.1 * (peak / 255.).min(1.5).powi(2),
                ..Lamp::default()
            };
            self.add(lamp, "light", 0.);
            if let Some(light) = self.lights.last_mut() {
                light.halo = self.style.halos.max(0.6);
            }
        }
    }
    /// Whoever plays has to see where they walk. A faint light without a source goes along, in
    /// the colour the shadows of the place have anyway.
    pub fn presence(&mut self, [x, y, z]: [f32; 3]) {
        if !self.style.dressed() {
            return;
        }
        let colour = self.style.fill.colour.unwrap_or([0.8, 0.86, 1.]);
        let peak = colour.iter().copied().fold(1e-3, f32::max);
        self.always.push(Light {
            at: [x, y, z + 3.2 * METRE],
            reach: PRESENCE,
            colour: colour.map(|c| c / peak),
            power: FAINT * self.style.fill.power.max(0.6),
            size: METRE,
            fall: 3.,
            shadow: false,
            ..Light::default()
        });
    }
    /// In a dark room a scene keeps a light in front of the face it shows. It falls on people and
    /// nothing else: a floor or a wall that close would burn, and mist would glow around it. It
    /// spreads evenly, so whoever stands between it and the face gets no more than the face does.
    /// `share` is how much of its full strength the place bears.
    pub fn face(&mut self, at: [f32; 3], share: f32, colour: [f32; 3]) {
        let (reach, power) = FACE;
        self.always.push(Light {
            at,
            reach,
            colour,
            power: power * share,
            size: METRE,
            fall: 0.,
            shadow: false,
            faces: true,
            ..Light::default()
        });
    }
    pub fn patrols(&mut self, units: &[Unit]) {
        let Some(hero) = units.first() else { return };
        let mut near: Vec<_> = units
            .iter()
            .filter(|u| patrols(u))
            .map(|u| (distance(u.at, hero.at), u))
            .filter(|(away, _)| *away < LANTERNS)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, u) in near {
            self.add(lantern(u), "lantern", 1.);
        }
    }
    /// The list for this frame. When there are too many lights, the weak ones and those far
    /// from `hero` are left out.
    pub fn done(mut self, hero: [f32; 3]) -> Vec<Light> {
        let room = MOVING.saturating_sub(self.always.len());
        if self.lights.len() > room {
            let weight = |l: &Light| l.power * l.reach / (l.reach + distance(l.at, hero));
            self.lights.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
        }
        self.always.append(&mut self.lights);
        self.always.truncate(MOVING);
        self.always
    }
}

/// Six spells between two people have eight or nine lights, most of them in the same two places,
/// where nobody could tell one from the other. Those that are close together become one with the
/// light of all. A light on its way from one place to the other changes over bit by bit, so
/// nothing jumps. Only the strongest throw a shadow, and a rough one, since all of them are gone
/// in a moment.
fn gathered(mut lights: Vec<Light>) -> Vec<Light> {
    let worth = |l: &Light| l.weight() * l.reach * l.reach;
    lights.retain(|l| worth(l) > 0.);
    lights.sort_by(|a, b| worth(b).total_cmp(&worth(a)));
    let mut places: Vec<Vec<(Light, f32)>> = Vec::new();
    for light in lights {
        let mut left = 1.;
        for place in &mut places {
            let away = distance(place[0].0.at, light.at) / TOGETHER;
            let share = left * (1. - ease(2. * away - 1.));
            if share > 0. {
                place.push((light, share));
                left -= share;
            }
        }
        if left > 0.01 {
            places.push(vec![(light, left)]);
        }
    }
    let mut lights: Vec<_> = places.iter().map(|place| blend(place)).collect();
    let best = lights.iter().map(worth).fold(0., f32::max);
    for light in &mut lights {
        let [none, all] = OUTSHONE;
        light.brief *= ease((worth(light) / best - none) / (all - none));
        light.shadow = light.brief > 0.;
    }
    lights
}

/// One light with these shares of several. It is as bright as they are, and stands, reaches and
/// glows in the mean of them.
fn blend(parts: &[(Light, f32)]) -> Light {
    let first = parts[0].0;
    let weight = |(l, share): &(Light, f32)| l.weight() * share;
    let all: f32 = parts.iter().map(weight).sum();
    let mean = |of: &dyn Fn(&Light) -> f32| {
        let off = |part| weight(part) * (of(&part.0) - of(&first));
        of(&first) + parts.iter().map(off).sum::<f32>() / all
    };
    let light: [f32; 3] = std::array::from_fn(|c| {
        let own = |(l, share): &(Light, f32)| l.colour[c] * l.power * share;
        parts.iter().map(own).sum()
    });
    let power = light.into_iter().fold(0., f32::max);
    Light {
        at: std::array::from_fn(|k| mean(&|l| l.at[k])),
        reach: mean(&|l| l.reach),
        colour: light.map(|c| c / power),
        power,
        halo: mean(&|l| l.halo),
        size: mean(&|l| l.size),
        fall: mean(&|l| l.fall),
        brief: mean(&|l| f32::from(l.shadow)),
        ..first
    }
}

/// The Teutonic guards walk their rounds with a lantern.
pub(super) fn patrols(u: &Unit) -> bool {
    u.alive()
        && matches!(
            u.kind,
            Kind::Resident(Resident::TeutonHammer | Resident::TeutonSword | Resident::TeutonMace)
        )
}
pub(super) fn lantern(u: &Unit) -> Lamp {
    let [x, y, z] = u.at;
    let [a, b] = u.condition.facing;
    Lamp {
        at: [x + a * 38., y + b * 38., z + 116.],
        radius: 400.,
        colour: [1., 0.39, 0.09],
        power: 1.32,
        cone: Some(Cone {
            direction: [a * 0.845, b * 0.845, -0.535],
            outer_cos: 0.54,
            inner_cos: 0.91,
            spill: 0.14,
            gain: 1.86,
        }),
        wick: true,
        enclosed: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::style::Flicker;

    #[test]
    fn every_torch_and_spell_shines_at_once() {
        let torch = |x: f32| Lamp {
            at: [x, 0., 120.],
            radius: 518.,
            colour: [1., 0.459, 0.12],
            power: 1.64,
            ..Lamp::default()
        };
        let style = Style {
            halos: 1.,
            ..Style::default()
        };
        let mut moving = Moving::new(&style);
        moving.torches([torch(0.), torch(90.)].iter());
        moving.magic([torch(300.)].iter());
        moving.scene([torch(600.)].iter());
        let lights = moving.done([0.; 3]);
        assert_eq!(lights.len(), 4);
        assert_eq!(lights[0].flicker, Flicker::Flame);
        assert_eq!(lights[2].flicker, Flicker::Magic);
        assert_ne!(lights[0].seed, lights[1].seed);
        assert!(lights[0].halo > 0. && lights[3].halo == 0.);
        assert!(lights[0].size >= SPREAD && lights[2].size < SPREAD);
    }

    #[test]
    fn the_light_on_a_face_leaves_the_room_alone() {
        let style = Style {
            halos: 1.,
            ..Style::default()
        };
        let mut moving = Moving::new(&style);
        moving.magic([Lamp::default(); 40].iter());
        moving.face([10., 20., 130.], 1., [1., 0.8, 0.6]);
        let lights = moving.done([5000., 0., 0.]);
        let of_faces: Vec<_> = lights.iter().filter(|l| l.faces).collect();
        let [face] = of_faces[..] else {
            panic!("{} lights for one face", of_faces.len());
        };
        // It has no glow in the air, and the torches keep the one large shadow map.
        assert!(!face.shadow && face.halo == 0.);
        // Someone right beside it is not much brighter than the one it is there for.
        assert!(face.fade(30.) < 1.4 * face.fade(85.));
        assert!(face.fade(face.reach) < 0.001);
    }

    #[test]
    fn a_spell_lights_the_air_more_than_the_walls() {
        let spell = |colour, carried| DynamicLight {
            pos: [1., 2., 3.],
            colour,
            intensity: 300.,
            reach: 300.,
            falloff: 0.,
            style: 0,
            material: Vec::new(),
            sector: None,
            thing: 7,
            carried,
            hits: None,
        };
        let style = Style::default();
        let mut moving = Moving::new(&style);
        moving.scripted(&[
            spell([255., 0., 127.5], false),
            spell([255.; 3], true),
            spell([0.; 3], false),
        ]);
        let lights = moving.done([0.; 3]);
        // The fill light that travels with a character and a light that is off are left out.
        assert_eq!(lights.len(), 1);
        assert_eq!(lights[0].colour, [1., 0., 0.25]);
        assert!(lights[0].halo > 0.);
    }

    #[test]
    fn a_crowd_of_lights_stays_within_the_limit() {
        let style = Style::default();
        let mut moving = Moving::new(&style);
        moving.magic([Lamp::default(); 40].iter());
        assert_eq!(moving.done([0.; 3]).len(), MOVING);
    }

    #[test]
    fn a_crowded_fight_keeps_the_torch_and_the_nearest_spells() {
        let style = Style::default();
        let mut moving = Moving::new(&style);
        let spells: Vec<_> = (0..30)
            .map(|k| Light {
                at: [2000. - 60. * k as f32, 0., 60.],
                power: if k == 0 { 40. } else { 1. },
                ..Light::default()
            })
            .collect();
        moving.spells(&spells);
        moving.torches([Lamp::default()].iter());
        let lights = moving.done([0.; 3]);
        assert_eq!(lights.len(), MOVING);
        assert_eq!(lights[0].flicker, Flicker::Flame);
        // One far away stays because it is so much stronger, the others because they are near.
        assert_eq!(lights[1].at[0], 2000.);
        assert!(lights[2..].iter().all(|l| l.at[0] < 1100.));
    }

    fn glow(x: f32, colour: [f32; 3], shadow: bool) -> Light {
        Light {
            at: [x, 0., 60.],
            colour,
            shadow,
            ..Light::default()
        }
    }
    /// All the light that a list gives off, by colour.
    fn sum(lights: &[Light]) -> [f32; 3] {
        std::array::from_fn(|c| lights.iter().map(|l| l.power * l.colour[c]).sum())
    }

    #[test]
    fn spells_in_one_place_shine_as_one_light_that_is_as_bright_as_all_of_them() {
        let style = Style::default();
        let red = [1., 0.2, 0.1];
        let blue = [0.1, 0.4, 1.];
        let fight = [
            glow(0., red, true),
            glow(10., blue, false),
            glow(15., red, false),
            glow(400., blue, false),
            glow(405., blue, true),
        ];
        let mut moving = Moving::new(&style);
        moving.spells(&fight);
        let lights = moving.done([0.; 3]);
        assert_eq!(lights.len(), 2);
        for (before, now) in sum(&fight).into_iter().zip(sum(&lights)) {
            assert!((before - now).abs() < 1e-3, "{before} {now}");
        }
        assert!(
            lights
                .iter()
                .all(|l| l.power > 0. && l.colour.iter().all(|c| *c <= 1.))
        );
        assert!(lights.iter().any(|l| l.at[0] > 400. && l.at[0] < 405.));
    }

    #[test]
    fn a_light_in_flight_leaves_and_arrives_without_a_jump() {
        // It flies from one glow to another, and a step is as wide as a thumb. Neither the light
        // around the three nor what they throw shadows with changes much from step to step.
        let mut last: Option<([f32; 3], f32)> = None;
        for step in 0..=300 {
            let warm = [1., 0.4, 0.1];
            let all = gathered(vec![
                glow(0., warm, true),
                glow(step as f32, warm, true),
                glow(300., warm, true),
            ]);
            assert!((1..=3).contains(&all.len()));
            let at = |x: f32| -> f32 {
                let lit = |l: &Light| l.power * l.fade(distance(l.at, [x, 200., 0.]));
                all.iter().map(lit).sum()
            };
            let now = [at(0.), at(150.), at(300.)];
            let shade = all.iter().map(|l| l.brief * l.power).sum::<f32>();
            if let Some((before, dark)) = last {
                for (a, b) in before.into_iter().zip(now) {
                    assert!((a - b).abs() < 0.04 * a, "step {step}: {a} to {b}");
                }
                assert!(
                    (shade - dark).abs() < 0.25,
                    "step {step}: {dark} to {shade}"
                );
            }
            last = Some((now, shade));
        }
    }

    #[test]
    fn only_the_strongest_spells_throw_shadows() {
        let mut lights: Vec<_> = (0..5)
            .map(|k| glow(200. * k as f32, [1.; 3], true))
            .collect();
        for (k, light) in lights.iter_mut().enumerate() {
            light.power = [2., 0.1, 0.4, 0.9, 1.9][k];
        }
        let shares: Vec<_> = gathered(lights.clone())
            .iter()
            .map(|l| (l.power, l.shadow, l.brief))
            .collect();
        assert!(shares[0].2 == 1. && shares[1].2 == 1.);
        assert!(shares[2].1 && shares[2].2 < 0.5);
        assert_eq!(shares[3..], [(0.4, false, 0.), (0.1, false, 0.)]);
        // One that never had a shadow gets none for being alone.
        lights.truncate(1);
        lights[0].shadow = false;
        assert!(!gathered(lights)[0].shadow);
    }
}
