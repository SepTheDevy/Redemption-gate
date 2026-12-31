//! Where a scene is heard from. The ear stands where the picture seems to be
//! taken from: a close view listens at arm's length, however far away its long
//! lens stands, and a wide one from across the hall. A voice leans to its side
//! of the picture and every word of it stays clear.
use super::*;
use vtm_audio::cave::Speech;

/// Through this lens people look as far away as they are.
const NATURAL: f32 = 46.;
/// How fast the sounds of the place follow a cut.
const FOLLOW: f32 = 420.;
/// An ear farther away than this belongs to another place.
const LEAP: f32 = 40. * METRE;
/// A mouth above the feet.
const MOUTH: f32 = 150.;

/// The camera of a scene as the ear needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct View {
    pub eye: Pos,
    pub ahead: Pos,
    pub right: Pos,
    /// The tangent of half the height and half the width of the picture.
    pub half: [f32; 2],
    /// How far away the sharp person stands.
    sharp: Option<f32>,
}

fn dot(a: Pos, b: Pos) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn away(from: Pos, to: Pos) -> Pos {
    std::array::from_fn(|i| to[i] - from[i])
}

impl View {
    /// The place the picture seems to be taken from.
    pub(super) fn ear(&self) -> Pos {
        let Some(d) = self.sharp.filter(|d| *d > 1.) else {
            return self.eye;
        };
        let near = d * self.half[0] / (NATURAL.to_radians() / 2.).tan();
        let step = (d - near).clamp(0., d * 0.85);
        std::array::from_fn(|i| self.eye[i] + self.ahead[i] * step)
    }

    /// Where in the picture `at` is, -1 at the left edge and 1 at the right one.
    fn side(&self, at: Pos) -> f32 {
        let to = away(self.eye, at);
        let (deep, across) = (dot(to, self.ahead), dot(to, self.right));
        if deep <= 1. {
            // Behind the lens.
            return if across == 0. { 0. } else { across.signum() };
        }
        (across / (deep * self.half[1])).clamp(-1., 1.)
    }

    pub(super) fn voice(&self, mouth: Pos, room: f32) -> Speech {
        Speech {
            metres: distance(self.ear(), mouth) / METRE,
            side: self.side(mouth),
            room,
        }
    }
}

/// The ear of the world. It glides after the camera of a scene and back.
#[derive(Default)]
pub(super) struct Ear {
    at: Option<Pos>,
    ms: u64,
}
impl Ear {
    pub(super) fn follow(&mut self, scene: Option<Pos>, hero: Pos, t: u64) -> Pos {
        let dt = t.saturating_sub(self.ms).min(1000) as f32;
        self.ms = t;
        let aim = scene.unwrap_or(hero);
        let Some(at) = self.at else {
            // Somebody walks. The ear is with them at once.
            if scene.is_some() {
                self.at = Some(hero);
            }
            return hero;
        };
        let k = 1. - (-dt / FOLLOW).exp();
        let mut now: Pos = std::array::from_fn(|i| at[i] + (aim[i] - at[i]) * k);
        if distance(at, aim) > LEAP {
            now = aim;
        }
        let back = scene.is_none() && distance(now, hero) < 0.1 * METRE;
        self.at = (!back).then_some(now);
        if back { hero } else { now }
    }
}

/// How much a place answers and for how long, from the number of open sides
/// of the eight around the speaker.
fn answer(sky: bool, open: usize) -> (f32, f32) {
    let open = open as f32 / 8.;
    if sky {
        (0.16 + 0.10 * (1. - open), 300. + 120. * (1. - open))
    } else {
        (0.62 + 0.34 * open, 420. + 760. * open)
    }
}

impl Gate {
    pub(in crate::gate) fn film_view(&self, h: &Handle) -> Option<View> {
        if !self.cinematic() || !self.subtitled() || self.story.film.is_some() {
            return None;
        }
        h.camera_do(|cam| {
            let basis = cam.basis();
            let tall = 0.75 * (cam.fov().to_radians() / 2.).tan();
            let (w, high) = self.target_size();
            View {
                eye: cam.eye(),
                ahead: basis.forward,
                right: basis.right,
                half: [tall, tall * w as f32 / high.max(1) as f32],
                sharp: cam.focus().map(|f| f.distance),
            }
        })
    }

    /// Eight ways around `at`, and how many of them are open for a few steps.
    pub(super) fn open_sides(&self, h: &Handle, at: Pos) -> usize {
        const R: f32 = std::f32::consts::FRAC_1_SQRT_2;
        [
            [1., 0.],
            [-1., 0.],
            [0., 1.],
            [0., -1.],
            [R, R],
            [-R, R],
            [R, -R],
            [-R, -R],
        ]
        .iter()
        .filter(|&&[x, y]| {
            let far = [at[0] + x * METRE * 6., at[1] + y * METRE * 6., at[2]];
            self.map.sight(h, at, far)
        })
        .count()
    }

    /// Gives the running voice its place in the picture.
    pub(super) fn place_voice(&mut self, h: &Handle, system: &mut SoundSystem, view: View) {
        let Some(voice) = self.story.voice else {
            self.sound.spoken = None;
            return;
        };
        let mouth = self.story.heard.and_then(|key| {
            h.run(|r, _| {
                let p = r.world.things.get(key)?.position;
                (!r.gone[key]).then_some([p[0], p[1], p[2] + MOUTH])
            })
            .flatten()
        });
        // The place answers once for every voice. It does not change in between.
        let (room, ms) = match self.sound.spoken {
            Some((id, room)) if id == voice => (room, None),
            _ => {
                let [x, y, z] = mouth.unwrap_or_else(|| view.ear());
                let open = self.open_sides(h, [x, y, z - MOUTH]);
                let (room, ms) = answer(self.lab.place.open_air(), open);
                self.sound.spoken = Some((voice, room));
                (room, Some(ms))
            }
        };
        let speech = match mouth {
            Some(mouth) => view.voice(mouth, room),
            // A voice without a body is close to everyone.
            None => Speech {
                metres: 1.,
                side: 0.,
                room: room * 0.5,
            },
        };
        if self.sound.trace && ms.is_some() {
            println!(
                "Voice {:.2} m  side {:+.2}  room {:.2}",
                speech.metres, speech.side, speech.room
            );
        }
        system.place_voice(voice, speech, ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(sharp: f32, fov: f32) -> View {
        let tall = (fov.to_radians() / 2.).tan();
        View {
            eye: [0., 0., 150.],
            ahead: [0., 1., 0.],
            right: [1., 0., 0.],
            half: [tall, tall * 16. / 9.],
            sharp: Some(sharp),
        }
    }

    #[test]
    fn a_close_view_listens_from_close_by() {
        let mouth = [0., 300., 150.];
        let near = view(300., 14.).voice(mouth, 0.5).metres;
        let half = view(300., 28.).voice(mouth, 0.5).metres;
        let wide = view(300., NATURAL).voice(mouth, 0.5).metres;
        assert!(near < 1.8 && near < half && half < wide, "{near} {half}");
        assert!((wide - 300. / METRE).abs() < 0.01);
    }

    #[test]
    fn a_voice_has_its_side_of_the_picture() {
        let v = view(300., 30.);
        assert_eq!(v.voice([0., 300., 150.], 0.).side, 0.);
        let left = v.voice([-60., 300., 150.], 0.).side;
        assert!((-0.6..-0.2).contains(&left), "{left}");
        assert_eq!(v.voice([900., 300., 150.], 0.).side, 1.);
        // Somebody behind the lens.
        assert_eq!(v.voice([-40., -50., 150.], 0.).side, -1.);
    }

    #[test]
    fn the_ear_glides_to_the_camera_and_comes_back_to_the_hero() {
        let hero = [100., 0., 0.];
        let far = [900., 0., 0.];
        let mut ear = Ear::default();
        assert_eq!(ear.follow(None, hero, 1000), hero);
        assert_eq!(ear.follow(Some(far), hero, 1016), hero);
        let mut last = hero;
        for i in 1..200 {
            let now = ear.follow(Some(far), hero, 1016 + i * 16);
            assert!(now[0] > last[0] && now[0] - last[0] < 60.);
            last = now;
        }
        assert!(distance(last, far) < 5.);
        for i in 0..400 {
            last = ear.follow(None, hero, 5000 + i * 16);
        }
        assert_eq!(last, hero);
        // Walking is never late again.
        let on = [260., 0., 0.];
        assert_eq!(ear.follow(None, on, 20_000), on);
        // Another place is no way to glide.
        ear.follow(Some(far), hero, 21_000);
        let there = [90_000., 0., 0.];
        assert_eq!(ear.follow(Some(there), hero, 21_016), there);
    }

    #[test]
    fn a_hall_answers_longer_than_a_street() {
        let (street, short) = answer(true, 4);
        let (cell, small) = answer(false, 0);
        let (hall, long) = answer(false, 8);
        assert!(street < cell && cell < hall && hall < 1.);
        assert!(short < small && small < long);
    }
}
