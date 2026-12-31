//! The soft light on a face in the dark rooms. It belongs to the one in the
//! picture, goes along with them and changes over on the cut, where nobody
//! sees it move.
use super::*;
use vtm_game::camera::{CameraWorld, director};

/// How far in front of the face it hangs, how far to the side and how far above the eyes.
const AHEAD: f32 = 72.;
const ASIDE: f32 = 34.;
const ABOVE: f32 = 24.;
/// Above someone who lies on the ground.
const OVER: f32 = 118.;

/// What a place adds to a face that its painted light leaves in the dark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gate) struct Glow {
    /// The share of the full light.
    pub share: f32,
    pub colour: [f32; 3],
}

impl Glow {
    /// Candles and braziers in the darkest rooms.
    pub const EMBERS: Self = Self {
        share: 1.,
        colour: [1., 0.78, 0.6],
    };
    /// Everywhere else under a roof. The walls give a little of their light back, and more of it would look
    /// like a lamp that nobody holds.
    const WALLS: Self = Self {
        share: 0.4,
        colour: [1., 0.84, 0.7],
    };
    /// Under the open sky it is less, and grey.
    const SKY: Self = Self {
        share: 0.28,
        colour: [0.88, 0.92, 1.],
    };

    fn of(room: Room, place: lighting::Place) -> Self {
        match room {
            Assault | Place(18 | 21 | 45 | 61 | 71..=74 | 92 | 94..=108 | 110 | 112..=114) => {
                Self::EMBERS
            }
            _ if place.open_air() => Self::SKY,
            _ => Self::WALLS,
        }
    }
}

/// Whose face is lit, and from where.
#[derive(Default)]
pub(super) struct Key {
    on: Option<ThingId>,
    /// How long the view has run.
    age: f32,
    /// To the left or to the right of the one who is lit.
    side: f32,
    /// Where it hangs for the picture on the screen.
    at: Option<(Pos, Glow)>,
}

impl lens::Lens {
    /// Where the light hangs that is there for the face in the picture, and what it is like.
    pub(in crate::gate) fn face_light(&self) -> Option<(Pos, Glow)> {
        self.key.at
    }
    /// The picture on the screen is the last one of a film, and the scene behind it goes on.
    pub(in crate::gate) fn holds(&self) -> bool {
        self.held
    }
    /// The dead guard walks to the lever while the script closes Serena's scene.
    pub(in crate::gate) fn shows_lever(&self) -> bool {
        self.lever
    }
    /// As long as the picture before is still on the screen, the lamps in it stay where they were.
    fn keep(&mut self, held: bool, lever: bool) {
        self.held = held;
        if !held {
            self.lever = lever;
        }
    }
}

/// The view that asks for light.
struct View {
    on: ThingId,
    /// The camera, where a take runs, and how long it has.
    eye: Option<(Pos, f32)>,
    /// The camera travels here from the take before.
    flows: bool,
    head: Pos,
    ahead: Pos,
    lies: bool,
}

impl View {
    /// Someone who lies looks up. The light hangs over them, on the side of the camera and past it.
    fn over(&self) -> Pos {
        let eye = self.eye.map_or(self.head, |e| e.0);
        let v = [eye[0] - self.head[0], eye[1] - self.head[1]];
        let d = v[0].hypot(v[1]).max(0.01);
        let [x, y] = [v[0] / d, v[1] / d];
        [
            self.head[0] + (x * 0.6 - y * 0.8) * ASIDE,
            self.head[1] + (y * 0.6 + x * 0.8) * ASIDE,
            self.head[2] + OVER,
        ]
    }
}

impl Key {
    /// Where the light hangs after `dt` milliseconds, when it hung at `at`.
    fn follow(&mut self, at: Option<Pos>, v: &View, dt: f32) -> Pos {
        let age = v.eye.map_or(0., |e| e.1);
        let cut = self.on != Some(v.on) || age < self.age;
        self.on = Some(v.on);
        self.age = age;
        let d = v.ahead[0].hypot(v.ahead[1]).max(0.01);
        let [x, y] = [v.ahead[0] / d, v.ahead[1] / d];
        if cut || self.side == 0. {
            // From beyond the face as the camera sees it: the near cheek falls into shadow.
            let left = v.eye.map_or(-1., |(eye, _)| {
                (eye[1] - v.head[1]) * x - (eye[0] - v.head[0]) * y
            });
            self.side = if left > 0. { -1. } else { 1. };
        }
        let aside = ASIDE * self.side;
        let goal = if v.lies {
            v.over()
        } else {
            [
                v.head[0] + x * AHEAD - y * aside,
                v.head[1] + y * AHEAD + x * aside,
                v.head[2] + ABOVE,
            ]
        };
        match at {
            Some(at) if !cut || v.flows => {
                let k = 1. - (-0.006 * dt).exp();
                std::array::from_fn(|i| at[i] + (goal[i] - at[i]) * k)
            }
            _ => goal,
        }
    }
}

impl Gate {
    /// While a scene is on the screen. The camera comes first: the light belongs to the picture that is drawn
    /// next. Before the camera has cut it still hangs where the last one stood, and a face starts out grey.
    pub(crate) fn light_face(&mut self, h: &Handle, dt: u32) {
        let held = h.run(|r, _| r.camera.holds()) == Some(true);
        let lever = self.story.originals.follows(Cue::SerenaCorpse);
        self.story.lens.keep(held, lever);
        // The two great changes bring a light of their own, and it comes with their first picture.
        if self.story.castle_ms > 0 || self.story.cathedral_ms > 0 {
            if !held {
                self.story.lens.key.at = None;
            }
            return;
        }
        if !self.cinematic() {
            self.story.lens.key.at = None;
            return;
        }
        let glow = Glow::of(self.campaign.journey.room, self.lab.place);
        let speaker = self.story.lens.speaker();
        let view = h
            .camera(|cam, world| {
                let take = cam.on_screen();
                let on = take.map(|(t, _)| t.subject).or(speaker)?;
                let foot = world.thing_position(on)?;
                let head = world.head_point(on).unwrap_or(foot);
                let up = head[2] - foot[2];
                let down = director::face(world, on).filter(|f| f.1);
                let own = down.map(|f| f.0).or_else(|| world.bare_face(on));
                Some(View {
                    on,
                    eye: take.map(|(t, age)| (t.frame(0., 1.).eye, age)),
                    flows: take.is_some_and(|(t, _)| t.flow.is_some()),
                    head: match own {
                        Some(head) => head,
                        None if (18.0..235.).contains(&up) => head,
                        None => [foot[0], foot[1], foot[2] + 115.],
                    },
                    ahead: director::front(world, on)?,
                    lies: down.is_some(),
                })
            })
            .flatten();
        let at = self.story.bounce;
        self.story.bounce = view.map(|v| self.story.lens.key.follow(at, &v, dt as f32));
        self.story.lens.key.at = self.story.bounce.map(|at| (at, glow));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_street_gives_less_light_than_a_hall_and_a_cellar_more() {
        use lighting::Place as Look;
        let cellar = Glow::of(Room::Place(73), Look::Interior);
        let hall = Glow::of(Room::University, Look::University);
        let street = Glow::of(Room::OldTown, Look::OldTown);
        assert!(street.share > 0. && street.share < hall.share && hall.share < cellar.share);
        assert!(street.colour[2] > street.colour[0] && hall.colour[0] > hall.colour[2]);
    }

    #[test]
    fn a_lamp_waits_until_its_picture_has_left_the_screen() {
        let mut lens = lens::Lens::default();
        lens.keep(false, true);
        assert!(lens.shows_lever());
        // The script is over, and its last picture stays for one more frame.
        lens.keep(true, false);
        assert!(lens.shows_lever());
        lens.keep(false, false);
        assert!(!lens.shows_lever());
    }

    fn view(on: u32, eye: Pos, age: f32) -> View {
        View {
            on: ThingId(on),
            eye: Some((eye, age)),
            flows: false,
            head: [0., 0., 110.],
            ahead: [0., 1., 0.],
            lies: false,
        }
    }
    #[test]
    #[ignore = "A scene in the separate VTM_DATA copy"]
    fn the_last_picture_keeps_its_light_until_the_change_is_seen() {
        let (mut g, h) = crate::gate::performance_check::rehearsal(Default::default());
        g.settings.taste.scenes = 0;
        g.story.castle_ms = 1;
        g.roll_camera(&h, 16);
        h.camera_do(|cam| cam.begin_cutscene());
        let hung = Some(([1., 2., 3.], Glow::EMBERS));
        g.story.lens.key.at = hung;
        // The film before the change is over, and the change has its first picture a frame later.
        g.release_shot(&h);
        g.light_face(&h, 16);
        assert_eq!(g.story.lens.face_light(), hung);
        h.camera_do(|cam| cam.begin_cutscene());
        g.light_face(&h, 16);
        assert_eq!(g.story.lens.face_light(), None);
        // Nothing is left of it when the scene is over.
        g.story.lens.key.at = hung;
        g.story.castle_ms = 0;
        g.light_face(&h, 16);
        assert_eq!(g.story.lens.face_light(), None);
    }
    #[test]
    fn someone_on_the_ground_is_lit_from_above() {
        for eye in [[120., 0., 40.], [0., -90., 60.]] {
            let mut lies = view(3, eye, 0.);
            (lies.lies, lies.head) = (true, [0., 0., 20.]);
            let at = Key::default().follow(None, &lies, 16.);
            assert!(at[2] > 70. && at[0].hypot(at[1]) < 40., "{at:?}");
            assert!(at[0] * eye[0] + at[1] * eye[1] > 0., "{at:?} for {eye:?}");
        }
    }
    #[test]
    fn the_light_hangs_in_front_of_the_face_beyond_the_camera() {
        let mut key = Key::default();
        for eye in [[80., 100., 110.], [-80., 100., 110.]] {
            let at = key.follow(None, &view(3, eye, 0.), 16.);
            assert!(at[1] > 50. && at[2] > 110., "{at:?}");
            assert!(at[0] * eye[0] < 0., "{at:?} for {eye:?}");
            key = Key::default();
        }
    }
    #[test]
    fn it_jumps_on_a_cut_and_nowhere_else() {
        let mut key = Key::default();
        let first = key.follow(None, &view(3, [80., 100., 110.], 400.), 16.);
        // The one in the picture turns around, and the light goes along.
        let mut turned = view(3, [80., 100., 110.], 416.);
        turned.ahead = [0., -1., 0.];
        let next = key.follow(Some(first), &turned, 16.);
        assert!((next[1] - first[1]).abs() < 20., "{first:?} {next:?}");
        // Another one is shown.
        let mut other = view(4, [80., 100., 110.], 0.);
        other.head = [900., 0., 110.];
        let far = key.follow(Some(next), &other, 16.);
        assert!((far[0] - 900.).abs() < 60., "{far:?}");
    }
}
