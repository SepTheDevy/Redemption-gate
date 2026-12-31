//! A small stage of people without game data, looked at through the same questions the game answers.
use super::film::flat;
use super::set::{Room, offset};
use super::*;
use crate::anim::pose::HeadSpan;
use crate::camera::collision::{Space, Walls};
use crate::camera::path::PathError;
use crate::camera::pose::{Basis, add, dot, lerp, scale};
use crate::camera::{Camera, CameraMode, Cinema, FrameDelta, PathCaller, Source};
use crate::sim::collide::{
    Body as Solid,
    query::{GeoLevel, Obstacles, Prop},
};
use crate::sim::walk::stub::ShapeKind;

struct Stage {
    people: Vec<Vec3>,
    /// The heads that are not above the place of their body.
    heads: Vec<(u32, Vec3)>,
    /// How far the heads reach that are not ordinary.
    spans: Vec<(u32, HeadSpan)>,
    /// Whose face looks over the back.
    backwards: Vec<u32>,
    /// The faces that grow out of a wall, away from their own place.
    bare: Vec<(u32, Vec3)>,
    /// Who does not look along y.
    ways: Vec<(u32, Vec3)>,
    /// Half the size of an empty room around the origin.
    room: Option<f32>,
    level: GeoLevel,
    walls: Walls,
    props: Obstacles,
    /// Furniture that stands around somebody.
    shelves: Option<Walls>,
}

impl Stage {
    fn new(people: &[Vec3]) -> Self {
        Self {
            people: people.to_vec(),
            heads: vec![],
            spans: vec![],
            backwards: vec![],
            bare: vec![],
            ways: vec![],
            room: None,
            level: GeoLevel { sectors: vec![] },
            walls: Walls::default(),
            props: Obstacles::default(),
            shelves: None,
        }
    }
    fn face(&self, id: u32) -> Vec3 {
        add(self.people[id as usize], [0., 0., 150.])
    }
}

impl CameraWorld for Stage {
    fn tactical_space(&self) -> Option<Space<'_>> {
        self.room.is_none().then_some(Space {
            walls: &self.walls,
            level: &self.level,
            obstacles: &self.props,
        })
    }
    fn enclosure(&self) -> Option<&Walls> {
        self.shelves.as_ref()
    }
    fn thing_position(&self, id: ThingId) -> Option<Vec3> {
        self.people.get(id.0 as usize).copied()
    }
    fn thing_basis(&self, id: ThingId) -> Option<Basis> {
        let p = self.thing_position(id)?;
        let way = self.ways.iter().find(|w| w.0 == id.0);
        Basis::look_at(p, add(p, way.map_or([0., 1., 0.], |w| w.1)))
    }
    fn head_point(&self, id: ThingId) -> Option<Vec3> {
        self.thing_position(id)?;
        self.helmet_point(id).or_else(|| Some(self.face(id.0)))
    }
    fn helmet_point(&self, id: ThingId) -> Option<Vec3> {
        self.heads.iter().find(|h| h.0 == id.0).map(|h| h.1)
    }
    fn head_span(&self, id: ThingId) -> Option<HeadSpan> {
        self.spans.iter().find(|s| s.0 == id.0).map(|s| s.1)
    }
    fn built_backwards(&self, id: ThingId) -> bool {
        self.backwards.contains(&id.0)
    }
    fn bare_face(&self, id: ThingId) -> Option<Vec3> {
        self.bare.iter().find(|b| b.0 == id.0).map(|b| b.1)
    }
    fn viewer(&self) -> Option<ThingId> {
        Some(ThingId(0))
    }
    fn controlled(&self) -> Option<ThingId> {
        Some(ThingId(0))
    }
    fn follow_sweep(&self, _: Option<ThingId>, _: Vec3, _: Vec3, _: f32, _: f32) -> Option<f32> {
        None
    }
    fn shot_line_test(
        &self,
        _: Option<ThingId>,
        from: Vec3,
        dir: Vec3,
        length: f32,
    ) -> Option<f32> {
        let size = self.room?;
        (0..2)
            .filter(|&k| dir[k].abs() > 1e-5)
            .map(|k| (size * dir[k].signum() - from[k]) / dir[k])
            .chain((dir[2] > 1e-5).then(|| (300. - from[2]) / dir[2]))
            .chain((dir[2] < -1e-5).then(|| -from[2] / dir[2]))
            .filter(|&d| d >= 0. && d < length)
            .min_by(f32::total_cmp)
    }
}

const WIDE: Layout = Layout {
    aspect: 16. / 9.,
    foot: 0.24,
};
const QUIET: &str = "Good evening. The night is still young. I hoped to find you here, my friend.";
const SPEECH: &str = "Long ago the clan built this chantry beneath the castle. Their prince was never told of it. \
    He knew only that the stones were moved at night! Forgive me, for I have lost all hope of a better end. \
    Silence, fool! You dare to speak of it here? Kill him. Then tell the others what became of their prince.";

fn line<'a>(
    actor: u32,
    listener: u32,
    crowd: &'a [ThingId],
    ms: u32,
    reading: &'a Reading,
) -> Line<'a> {
    Line {
        actor: ThingId(actor),
        listener: (actor != listener).then_some(ThingId(listener)),
        crowd,
        pose: SpeakerPose::Standing,
        ms,
        begun: 0,
        cut: false,
        beat: Beat::Line,
        layout: WIDE,
        reading,
        next: (actor != listener).then_some(ThingId(listener)),
        last: false,
        progress: 0.5,
        mentions: &[],
        wish: None,
        orders: &[],
    }
}
fn everyone(s: &Stage) -> Vec<ThingId> {
    (0..s.people.len() as u32).map(ThingId).collect()
}
fn shown(t: &Take, ms: f32, p: Vec3) -> [f32; 2] {
    t.frame(ms, 1.).project(p, WIDE.aspect).unwrap()
}

/// Shoots a talk as the camera does, with the running take and its age.
struct Shoot<'a> {
    stage: &'a Stage,
    d: Director,
    now: Option<(Take, f32)>,
    /// Every take with the time for which it is seen.
    film: Vec<(Take, f32)>,
}

impl<'a> Shoot<'a> {
    fn new(stage: &'a Stage) -> Self {
        Self {
            stage,
            d: Director::default(),
            now: None,
            film: Vec::new(),
        }
    }
    fn take(&mut self, line: &Line) -> Vec<Take> {
        let takes = self.d.direct(self.stage, line, self.now);
        for (n, t) in takes.iter().enumerate() {
            if n == 0
                && let Some(last) = self.film.last_mut()
            {
                last.1 += t.start as f32;
            }
            let end = takes.get(n + 1).map_or(line.ms, |t| t.start);
            self.film.push((*t, end.saturating_sub(t.start) as f32));
        }
        self.now = match (takes.last(), self.now) {
            (Some(t), _) => Some((*t, line.ms.saturating_sub(t.start) as f32)),
            (None, Some((t, age))) => {
                self.film.last_mut().unwrap().1 += line.ms as f32;
                Some((t, age + line.ms as f32))
            }
            _ => None,
        };
        takes
    }
}

#[test]
fn a_point_lands_where_it_was_composed() {
    let (eye, p) = ([30., -260., 170.], [12., 40., 150.]);
    for at in [[0., 0.], [0.2, 0.3], [-0.6, -0.35]] {
        let look = compose(eye, p, 24., 1.6, at);
        let got = Frame {
            eye,
            look,
            lens: 24.,
            roll: 0.,
        }
        .project(p, 1.6)
        .unwrap();
        assert!((got[0] - at[0]).abs() < 0.01 && (got[1] - at[1]).abs() < 0.01);
    }
    // And back into the room.
    let tilted = Frame {
        eye,
        look: p,
        lens: 40.,
        roll: 8.,
    };
    let at = tilted.project([60., 10., 220.], 1.6).unwrap();
    let back = tilted.point(at, [60., 10., 220.], 1.6).unwrap();
    assert!(length(sub(back, [60., 10., 220.])) < 0.1, "{back:?}");
}

#[test]
fn the_shoulder_and_the_face_stand_the_wanted_angle_apart() {
    for (behind, gap, angle) in [(74., 120., 0.35), (92., 240., 0.5), (60., 70., 0.2)] {
        let x = offset(behind, gap, angle);
        let seen = (x / behind).atan() - (x / (behind + gap)).atan();
        let most = (behind * (behind + gap)).sqrt();
        assert!((seen - angle).abs() < 1e-3 || (x - most).abs() < 1e-2);
    }
}

#[test]
fn a_conversation_opens_on_the_room_and_never_crosses_the_line() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let mut film = Shoot::new(&s);
    for n in 0..30u32 {
        let who = n % 2;
        let takes = film.take(&line(who, 1 - who, &crowd, 5200, &quiet));
        assert!(n > 0 || takes[0].start == 0);
    }
    let mut side = 0.;
    for (t, ms) in &film.film {
        for k in 0..=6 {
            let y = t.frame(ms * k as f32 / 6., 1.).eye[1];
            if side == 0. {
                side = y.signum();
            }
            assert!(y * side > -1., "crosses: {:?} {:?} {y}", t.kind, t.act);
        }
    }
    let kinds: Vec<_> = film.film.iter().map(|t| t.0.kind).collect();
    assert!(
        matches!(kinds[0], Kind::Vista | Kind::Wide | Kind::Two),
        "{kinds:?}"
    );
    for k in [Kind::Over, Kind::Close, Kind::Medium] {
        assert!(kinds.contains(&k), "{k:?} is never used: {kinds:?}");
    }
    // The room comes back later on.
    assert!(kinds[4..].iter().any(|k| k.open()), "{kinds:?}");
    // The last view of a line often stays for the next one, but nothing stays for ever and nothing flickers.
    for (t, ms) in &film.film[..film.film.len() - 1] {
        assert!((900. ..14_000.).contains(ms), "{:?} for {ms} ms", t.kind);
    }
}

#[test]
fn the_camera_really_moves_and_faces_stay_in_the_picture() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.]]);
    let crowd = everyone(&s);
    let speech = Reading::of(SPEECH);
    let mut film = Shoot::new(&s);
    for n in 0..24u32 {
        let who = n % 2;
        let mut l = line(who, 1 - who, &crowd, 11_000, &speech);
        l.progress = n as f32 / 24.;
        film.take(&l);
    }
    let mut acts = Vec::new();
    let mut angles = Vec::new();
    let mut kinds = Vec::new();
    let mut large = 0;
    for (t, ms) in &film.film {
        let head = s.face(t.subject.0);
        let mut old = t.frame(0., 1.);
        let first = old;
        for k in 0..=20 {
            let f = t.frame(ms * k as f32 / 20., 1.);
            // No jump inside a take.
            let step = length(sub(f.eye, old.eye));
            assert!(step < 60., "{:?} {:?} {step}", t.kind, t.act);
            old = f;
            let [x, y] = f.project(head, WIDE.aspect).unwrap();
            assert!(
                x.abs() < 0.88 && y < 0.99,
                "{:?} {:?} loses the face: {x} {y}",
                t.kind,
                t.act
            );
        }
        let way = length(sub(old.eye, first.eye));
        let seen = length(sub(first.eye, head));
        let turned = dot(
            normalise(sub(first.eye, head)),
            normalise(sub(old.eye, head)),
        )
        .clamp(-1., 1.)
        .acos()
        .to_degrees();
        let sized = (first.lens / old.lens).max(old.lens / first.lens);
        if way / seen > 0.07 || turned > 4. || sized > 1.08 {
            large += 1;
        }
        for (list, x) in [
            (&mut acts, format!("{:?}", t.act)),
            (&mut angles, format!("{:?}", t.angle)),
            (&mut kinds, format!("{:?}", t.kind)),
        ] {
            if !list.contains(&x) {
                list.push(x);
            }
        }
    }
    assert!(
        large * 5 >= film.film.len() * 4,
        "only {large} of {} takes move",
        film.film.len()
    );
    assert!(acts.len() >= 5, "{acts:?}");
    assert!(kinds.len() >= 6, "{kinds:?}");
    assert!(angles.len() >= 2, "{angles:?}");
    // Without camera movement the same views stand still.
    let (t, _) = film.film[3];
    assert_eq!(t.frame(0., 0.), t.frame(4000., 0.));
}

#[test]
fn faces_stay_clear_of_the_text() {
    let s = Stage::new(&[[-80., 0., 0.], [80., 0., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    for foot in [0., 0.24, 0.38] {
        let mut film = Shoot::new(&s);
        for n in 0..12u32 {
            let who = n % 2;
            let mut l = line(who, 1 - who, &crowd, 6000, &quiet);
            l.layout.foot = foot;
            for t in film.take(&l) {
                let head = s.face(t.subject.0);
                for ms in [0., 1500., 3000.] {
                    let [x, y] = shown(&t, ms, head);
                    assert!(x.abs() < 0.85, "{:?} {x}", t.kind);
                    assert!(
                        y < 1. && y > -1. + 2. * foot,
                        "{:?} {:?} at {y} with the text {foot} high",
                        t.kind,
                        t.act
                    );
                    if t.kind.near() && foot < 0.3 {
                        let mouth = [head[0], head[1], head[2] - 9.];
                        let [_, y] = shown(&t, ms, mouth);
                        assert!(y > -1. + 2. * foot, "{:?} hides the mouth, {y}", t.kind);
                    }
                }
            }
        }
    }
}

#[test]
fn the_shoulder_frames_the_face() {
    let s = Stage::new(&[[-65., 0., 0.], [65., 0., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let mut film = Shoot::new(&s);
    let mut seen = 0;
    for n in 0..20u32 {
        let who = n % 2;
        for t in film.take(&line(who, 1 - who, &crowd, 4000, &quiet)) {
            if t.kind != Kind::Over || t.act == Move::Reveal {
                continue;
            }
            seen += 1;
            // A moving camera finds the shoulder on its way.
            let ms = match t.act {
                Move::Pull => t.span(),
                Move::Slide => t.span() / 2.,
                _ => 0.,
            };
            let far = shown(&t, ms, s.face(t.subject.0));
            let near = shown(&t, ms, s.face(1 - t.subject.0));
            assert!(
                near[0].abs() > 0.4 && near[0].abs() < 1.15,
                "{near:?} {:?}",
                t.act
            );
            assert!(near[0] * far[0] < 0., "{near:?} {far:?}");
        }
    }
    assert!(seen > 2);
}

#[test]
fn nobody_looks_over_the_shoulder_of_someone_who_has_turned_away() {
    let mut s = Stage::new(&[[-65., 0., 0.], [65., 0., 0.]]);
    let quiet = Reading::of(QUIET);
    let mut count = |ways: Vec<(u32, Vec3)>| {
        s.ways = ways;
        let crowd = everyone(&s);
        let mut film = Shoot::new(&s);
        (0..20)
            .flat_map(|_| film.take(&line(0, 1, &crowd, 4000, &quiet)))
            .filter(|t| t.kind == Kind::Over && t.subject.0 == 0)
            .count()
    };
    assert!(count(vec![(1, [-1., 0., 0.])]) > 0);
    assert_eq!(count(vec![(1, [1., 0., 0.])]), 0);
}

#[test]
fn a_back_is_a_frame_and_never_the_picture() {
    for gap in [76., 100., 130., 180., 260.] {
        let s = Stage::new(&[[-gap / 2., 0., 0.], [gap / 2., 0., 0.]]);
        let crowd = everyone(&s);
        let quiet = Reading::of(QUIET);
        let mut film = Shoot::new(&s);
        for n in 0..24u32 {
            let who = n % 2;
            for t in film.take(&line(who, 1 - who, &crowd, 4000, &quiet)) {
                if t.kind != Kind::Over || t.act == Move::Reveal {
                    continue;
                }
                for k in 0..=4 {
                    let frame = t.frame(t.span() * k as f32 / 4., 1.);
                    let (front, face) = (s.face(1 - t.subject.0), s.face(t.subject.0));
                    let v = super::set::veil(&frame, t.aspect, front, face).unwrap();
                    assert!(
                        v.free > 0.02 && v.taken < 0.36,
                        "{gap}: {v:?} {:?} {k}",
                        t.act
                    );
                }
            }
        }
    }
}

#[test]
fn long_speeches_show_who_listens_and_cut_between_sentences() {
    let s = Stage::new(&[[-65., 0., 0.], [65., 0., 0.], [40., 90., 0.]]);
    let crowd = everyone(&s);
    let speech = Reading::of(SPEECH);
    let ms = 22_000;
    let seams: Vec<_> = speech.seams(ms).collect();
    let (mut away, mut on_time, mut cuts) = (0, 0, 0);
    for seed in 0..12 {
        let mut film = Shoot::new(&s);
        film.d.lines = seed;
        let takes = film.take(&line(1, 0, &crowd, ms, &speech));
        assert!(takes.len() >= 4, "{}", takes.len());
        assert!(takes.windows(2).all(|w| w[1].start >= w[0].start + 1400));
        away += usize::from(takes.iter().any(|t| t.subject != ThingId(1)));
        for w in takes.windows(2) {
            cuts += 1;
            on_time += usize::from(
                w[1].subject != ThingId(1) || seams.iter().any(|s| s.abs_diff(w[1].start) < 2),
            );
        }
    }
    assert!(away >= 9, "{away}");
    assert!(on_time * 4 >= cuts * 3, "{on_time} of {cuts}");
}

#[test]
fn an_answer_keeps_the_running_view_of_the_hero() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let mut film = Shoot::new(&s);
    for n in 0..6u32 {
        film.take(&line(n % 2, 1 - n % 2, &crowd, 4000, &quiet));
    }
    let mut l = line(0, 1, &crowd, 60_000, &quiet);
    l.beat = Beat::Choice;
    let first = film.take(&l);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].subject, ThingId(0));
    assert!(matches!(
        first[0].kind,
        Kind::Medium | Kind::Close | Kind::Over
    ));
    // Another answer under the pointer does not cut.
    assert!(film.take(&l).is_empty());
}

#[test]
fn small_rooms_get_a_shorter_way_and_a_wider_lens() {
    for size in [150., 210., 400.] {
        let mut s = Stage::new(&[[-60., 0., 0.], [60., 0., 0.]]);
        s.room = Some(size);
        let crowd = everyone(&s);
        let speech = Reading::of(SPEECH);
        let mut film = Shoot::new(&s);
        for n in 0..16u32 {
            film.take(&line(n % 2, 1 - n % 2, &crowd, 9000, &speech));
        }
        for (t, ms) in &film.film {
            for k in 0..=8 {
                let f = t.frame(ms * k as f32 / 8., 1.);
                assert!(
                    f.eye[0].abs() < size - 1. && f.eye[1].abs() < size - 1. && f.eye[2] < 299.,
                    "{:?} {:?} stands in a wall of {size}: {:?}",
                    t.kind,
                    t.act,
                    f.eye
                );
                assert!(f.eye[2] > 3., "{:?} {:?} in the floor", t.kind, t.act);
                assert!((7.0..=66.).contains(&f.lens), "{:?} {}", t.kind, f.lens);
            }
        }
    }
}

#[test]
fn nobody_stands_in_front_of_the_speaker() {
    // A third person exactly where the usual close view would be, and a column on the other side.
    let mut s = Stage::new(&[[-60., 0., 0.], [60., 0., 0.], [-10., -70., 0.]]);
    let mut column = Solid::cylinder([20., 75., 0.], 16., 260.);
    column.shape = ShapeKind::Cylinder;
    s.props.props.push(Prop {
        sector: None,
        camera_block: false,
        body: column,
    });
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let mut film = Shoot::new(&s);
    for n in 0..20u32 {
        let who = n % 2;
        film.take(&line(who, 1 - who, &crowd, 5000, &quiet));
    }
    for (t, ms) in &film.film {
        if t.kind == Kind::Vista || t.act == Move::Reveal || t.subject == ThingId(2) {
            continue;
        }
        for k in [0., 0.5, 1.] {
            let (eye, head) = (t.frame(ms * k, 1.).eye, s.face(t.subject.0));
            let space = s.tactical_space().unwrap();
            // It may touch the line, but not cross it.
            let hides = space.furniture(eye, head);
            assert!(hides < 0.5, "{:?} {:?}: {hides}", t.kind, t.act);
            let v = sub(head, eye);
            let p = sub(s.people[2], eye);
            let len = v[0].hypot(v[1]);
            let along = (p[0] * v[0] + p[1] * v[1]) / len;
            let across = (p[0] * v[1] - p[1] * v[0]).abs() / len;
            assert!(
                !(0. ..len - 20.).contains(&along) || across > 18.,
                "{:?} {:?}: someone stands {across} from the view",
                t.kind,
                t.act
            );
        }
    }
}

#[test]
fn a_pillar_beside_the_lens_sends_the_shot_elsewhere() {
    for (kind, middle) in [
        (Kind::Wide, [0., 0., 150.]),
        (Kind::Full, [70., 0., 150.]),
        (Kind::Medium, [70., 0., 150.]),
    ] {
        pillar_beside(kind, middle, 0.3);
        pillar_beside(kind, middle, 0.55);
    }
}

fn pillar_beside(kind: Kind, middle: Vec3, along: f32) {
    let people = [[-70., 0., 0.], [70., 0., 0.]];
    let quiet = Reading::of(QUIET);
    let orders = [Order {
        at: 0,
        who: None,
        kind: Some(kind),
        angle: None,
        act: Some(Move::Hold),
        power: 1.,
        flow: None,
    }];
    let shoot = |s: &Stage, seed: u32| {
        let crowd = everyone(s);
        let mut film = Shoot::new(s);
        film.d.lines = seed;
        let mut l = line(1, 0, &crowd, 6000, &quiet);
        l.orders = &orders;
        let take = film.take(&l)[0];
        assert_eq!(take.kind, kind);
        take.frame(0., 1.)
    };
    for seed in 0..12 {
        let mut s = Stage::new(&people);
        let free = shoot(&s, seed);
        assert_eq!(walled(&s, &free, middle), 0.);
        s.props.props.push(pillar(&free, middle, along));
        let part = walled(&s, &free, middle);
        assert!(part > 0.4, "{kind:?} at {along}: {part}");
        let part = walled(&s, &shoot(&s, seed), middle);
        assert!(part < 0.2, "{kind:?} at {along}: {part}");
    }
}

/// How much of the picture a wall takes.
fn walled(s: &Stage, f: &Frame, middle: Vec3) -> f32 {
    let room = Room {
        world: s,
        layout: WIDE,
        people: vec![],
        actor: ThingId(0),
        pose: SpeakerPose::Standing,
        seed: 0,
        ways: Default::default(),
    };
    room.walled(f, middle)
}

/// A round pillar in the way from the lens at `from` to the people at `middle`. It stands at the side of the picture
/// where nobody is.
fn pillar(from: &Frame, middle: Vec3, along: f32) -> Prop {
    let near = lerp(from.eye, middle, along);
    let [x, _] = from.project(middle, WIDE.aspect).unwrap();
    let side = if x < 0. { 0.66 } else { -0.66 };
    let point = |x: f32| from.point([x, 0.], near, WIDE.aspect).unwrap();
    let at = point(side);
    let round = 0.36 * length(sub(at, point(side + 1.)));
    let mut body = Solid::cylinder([at[0].into(), at[1].into(), 0.], round.into(), 600.);
    body.shape = ShapeKind::Cylinder;
    Prop {
        sector: None,
        camera_block: true,
        body,
    }
}

#[test]
fn a_move_does_not_begin_behind_a_pillar() {
    let middle = [0., 0., 150.];
    let quiet = Reading::of(QUIET);
    let orders = [Order {
        at: 0,
        who: None,
        kind: Some(Kind::Wide),
        angle: None,
        act: Some(Move::Crane),
        power: 1.,
        flow: None,
    }];
    let mut craned = 0;
    for seed in 0..12 {
        let mut s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.]]);
        let shoot = |s: &Stage| {
            let crowd = everyone(s);
            let mut film = Shoot::new(s);
            film.d.lines = seed;
            let mut l = line(1, 0, &crowd, 6000, &quiet);
            l.orders = &orders;
            film.take(&l)[0]
        };
        let free = shoot(&s);
        s.props
            .props
            .push(pillar(&free.frame(0., 1.), middle, 0.26));
        // The lens comes down from above and from the side. The picture at the end is free.
        let [first, last] = [0., 6000.].map(|age| walled(&s, &free.frame(age, 1.), middle));
        assert!(first > 0.4, "{first}");
        if last > 0. {
            continue;
        }
        craned += 1;
        let other = shoot(&s);
        assert_eq!(other.kind, Kind::Wide);
        for age in [0., 6000.] {
            let part = walled(&s, &other.frame(age, 1.), middle);
            assert!(part < 0.2, "{:?} at {age} ms: {part}", other.act);
        }
    }
    assert!(craned > 5, "{craned}");
}

#[test]
fn someone_who_stops_before_the_lens_ends_the_view() {
    let s = Stage::new(&[[-60., 0., 0.], [60., 0., 0.], [900., 900., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let mut film = Shoot::new(&s);
    let mut walked = 0;
    for n in 0..24u32 {
        let who = n % 2;
        film.take(&line(who, 1 - who, &crowd, 5000, &quiet));
        let (t, _) = film.now.unwrap();
        let age = 1000.;
        let frame = t.frame(age, 1.);
        let sees = |s: &Stage| shows(s, &frame, WIDE.aspect, t.subject, &crowd);
        assert!(sees(&s), "{:?} {:?}", t.kind, t.act);
        // The third one comes and stands between.
        let to = sub(s.people[t.subject.0 as usize], frame.eye);
        let k = 110. / to[0].hypot(to[1]);
        // From high above everyone is still seen.
        if k > 0.7 || frame.eye[2] > 180. {
            continue;
        }
        walked += 1;
        let spot = [frame.eye[0] + to[0] * k, frame.eye[1] + to[1] * k, 0.];
        let crossed = Stage::new(&[s.people[0], s.people[1], spot]);
        assert!(!sees(&crossed), "{:?} {:?}", t.kind, t.act);
        let mut d = film.d.clone();
        let mut rest = line(who, 1 - who, &crowd, 4000, &quiet);
        (rest.begun, rest.cut) = (1000, true);
        let next = d.direct(&crossed, &rest, Some((t, age)));
        assert_eq!(next[0].start, 0);
        assert_eq!(next[0].flow, None);
        let frame = next[0].frame(300., 1.);
        assert!(
            shows(&crossed, &frame, WIDE.aspect, next[0].subject, &crowd),
            "{:?} {:?}",
            next[0].kind,
            next[0].act
        );
    }
    assert!(walked > 8);
}

#[test]
fn a_cut_to_a_view_that_somebody_has_stepped_into_is_noticed_before() {
    use crate::camera::film::Film;
    let s = Stage::new(&[[-60., 0., 0.], [60., 0., 0.], [900., 900., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let clear = |s: &Stage, film: &Film| {
        let (ms, take, frame) = film.coming(s, 1., WIDE.aspect).unwrap();
        assert!((0. ..=40.).contains(&ms), "{ms}");
        shows(s, &frame, WIDE.aspect, take.subject, &crowd)
    };
    let (mut cuts, mut walked) = (0, 0);
    for seed in 0..40 {
        let mut shoot = Shoot::new(&s);
        shoot.d.lines = seed;
        shoot.take(&line(1, 0, &crowd, 3000, &quiet));
        let takes = shoot.take(&line(0, 1, &crowd, 9000, &quiet));
        let mut film = Film::default();
        film.next_line(&takes);
        for t in takes.iter().filter(|t| t.start > 0) {
            // The frame before the cut.
            while film.coming(&s, 1., WIDE.aspect).unwrap().0 > 40. {
                film.roll(&s, 40., 1., WIDE.aspect);
            }
            let (ms, next, frame) = film.coming(&s, 1., WIDE.aspect).unwrap();
            assert_eq!(next, *t);
            assert!(clear(&s, &film), "{:?} {:?}", t.kind, t.act);
            cuts += 1;
            // The third one has walked between the lens and the face that it will show.
            let to = sub(s.people[t.subject.0 as usize], frame.eye);
            let k = 110. / to[0].hypot(to[1]);
            if k < 0.7 && frame.eye[2] < 180. {
                walked += 1;
                let spot = [frame.eye[0] + to[0] * k, frame.eye[1] + to[1] * k, 0.];
                let crossed = Stage::new(&[s.people[0], s.people[1], spot]);
                assert!(!clear(&crossed, &film), "{:?} {:?}", t.kind, t.act);
            }
            film.roll(&s, ms + 1., 1., WIDE.aspect);
        }
    }
    assert!(cuts > 40 && walked > 25, "{cuts} {walked}");
}

/// Films the second of two people in every close view, while their head goes along `way`. Yields the take, its age,
/// what it shows and the head.
fn heads_that_move(way: impl Fn(f32, Vec3) -> Vec3, see: impl FnMut(&Take, f32, Frame, Vec3)) {
    crowns_that_move(None, way, see);
}
/// The same for someone whose head reaches this far.
fn crowns_that_move(
    span: Option<HeadSpan>,
    way: impl Fn(f32, Vec3) -> Vec3,
    mut see: impl FnMut(&Take, f32, Frame, Vec3),
) {
    use crate::camera::film::Film;
    let mut s = Stage::new(&[[-60., 0., 0.], [60., 0., 0.]]);
    s.spans = span.map(|s| (1, s)).into_iter().collect();
    let (crowd, quiet, face) = (everyone(&s), Reading::of(SPEECH), s.face(1));
    for seed in 0..40 {
        s.heads.clear();
        let mut shoot = Shoot::new(&s);
        shoot.d.lines = seed;
        let takes = shoot.take(&line(1, 0, &crowd, 14_000, &quiet));
        for t in takes {
            let close = matches!(t.kind, Kind::Medium | Kind::Close | Kind::Face | Kind::Eyes);
            if !close || t.subject != ThingId(1) {
                continue;
            }
            let alone = Take {
                start: 0,
                flow: None,
                ..t
            };
            let mut film = Film::default();
            film.next_line(&[alone]);
            let to = flat(sub(t.frame(0., 1.).eye, face));
            for age in (0..5000).step_by(40).map(|ms| ms as f32) {
                let head = add(face, way(age, to));
                s.heads = vec![(1, head)];
                let step = if age > 0. { 40. } else { 0. };
                let seen = film.roll(&s, step, 1., WIDE.aspect).unwrap();
                see(&alone, age, seen.frame, head);
            }
        }
    }
}
/// How high in a picture is what stands this far above the point of a head.
fn above(f: &Frame, head: Vec3, up: f32) -> f32 {
    f.project(add(head, [0., 0., up]), WIDE.aspect).unwrap()[1]
}
/// The same for the crown of an ordinary head.
fn crown(f: &Frame, head: Vec3) -> f32 {
    above(f, head, 18.)
}

#[test]
fn whoever_sits_up_and_leans_to_the_lens_keeps_the_head_in_the_picture() {
    let (mut kinds, mut worst) = (vec![], 0f32);
    let sits_up = |age: f32, to: Vec3| {
        let k = (age / 400.).min(1.);
        add(scale(to, 17. * k), [0., 0., 9. * k])
    };
    heads_that_move(sits_up, |t, age, frame, head| {
        if age < 1000. {
            return;
        }
        let planned = crown(&t.frame(age, 1.), t.anchor).max(0.97);
        let over = crown(&frame, head) - planned;
        assert!(over < 0.07, "{:?} at {age}: {over} too high", t.kind);
        assert!(
            above(&frame, head, 0.) > -0.36,
            "{:?} at {age}: in the text",
            t.kind
        );
        worst = worst.max(over);
        if !kinds.contains(&t.kind) {
            kinds.push(t.kind);
        }
    });
    assert!(kinds.len() > 2 && worst > 0., "{kinds:?} {worst}");
}

#[test]
fn a_tall_crown_is_whole_where_a_head_is() {
    const TALL: f32 = 27.;
    let king = HeadSpan {
        crown: TALL,
        chin: 8.,
    };
    let sways = |age: f32, _: Vec3| [0., 0., 7. * (age * 0.0016).sin()];
    let top = |f: &Frame, head: Vec3| above(f, head, TALL);
    let mut bare = vec![];
    crowns_that_move(None, sways, |_, _, frame, head| {
        bare.push((frame, top(&frame, head)))
    });
    let (mut n, mut saved, mut tight) = (0, 0, 0);
    crowns_that_move(Some(king), sways, |t, age, frame, head| {
        let (before, cut) = bare[n];
        n += 1;
        let planned = crown(&t.frame(age, 1.), t.anchor);
        if planned < 0.97 {
            let high = top(&frame, head);
            assert!(high < 1.05, "{:?} at {age}: {high}", t.kind);
            saved += usize::from(cut > 1.05);
        } else if planned > 1.171 {
            // The closest views stay on the eyes.
            assert_eq!(frame, before, "{:?} at {age}", t.kind);
            tight += 1;
        }
    });
    assert!(
        n == bare.len() && saved > 200 && tight > 10,
        "{saved} {tight}"
    );
}

#[test]
fn a_tall_hat_does_not_push_the_mouth_behind_the_words() {
    // An archbishop who bows. His mitre is twice as high as his face.
    let (hat, chin) = (48., 15.);
    let bishop = HeadSpan { crown: hat, chin };
    let bows = |age: f32, _: Vec3| [0., 0., -6. * (age / 900.).min(1.)];
    let mut bare = vec![];
    crowns_that_move(None, bows, |_, _, frame, _| bare.push(frame));
    let (mut n, mut whole, mut cut, mut fits) = (0, 0, 0, false);
    crowns_that_move(Some(bishop), bows, |t, age, frame, head| {
        let before = &bare[n];
        n += 1;
        let (mouth, usual) = (above(&frame, head, -chin), above(before, head, -chin));
        // Closer views were planned so, whatever is worn.
        assert!(
            mouth > (-0.47f32).min(usual - 0.01),
            "{:?} at {age}: {mouth}, without the hat {usual}",
            t.kind
        );
        // The face stays where it is when the hat has no room at all.
        let high = (hat + chin) * frame.unit(head).unwrap();
        fits = if age == 0. { high < 1.42 } else { fits };
        if !fits && high > 1.7 {
            assert!((mouth - usual).abs() < 0.02, "{:?} at {age}", t.kind);
            cut += 1;
        } else if high < 1.35 && age > 1500. {
            let top = above(&frame, head, hat);
            assert!(top < 1.05, "{:?} at {age}: {top}", t.kind);
            whole += usize::from(above(before, head, hat) > 1.05);
        }
    });
    assert!(
        n == bare.len() && whole > 100 && cut > 100,
        "{whole} {cut} of {n}"
    );
}

#[test]
fn whoever_nods_does_not_rock_the_picture() {
    let nods = |age: f32, _: Vec3| [0., 0., 2. * (age * 0.0063).sin()];
    let (mut seen, mut takes) = (Vec::<f32>::new(), 0);
    heads_that_move(nods, |t, age, frame, _| {
        if age == 0. {
            seen.clear();
        }
        // What the plan does not move, seen in both.
        let up = |f: &Frame| f.project(t.anchor, WIDE.aspect).unwrap()[1];
        seen.push(up(&frame) - up(&t.frame(age, 1.)));
        let jump = seen.windows(2).last().map_or(0., |w| (w[1] - w[0]).abs());
        assert!(jump < 0.02, "{:?} at {age}: {jump}", t.kind);
        // After the first nods it does not go up and down any more.
        if age == 4960. {
            let late = &seen[50..];
            let way: f32 = late.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
            let gone = (late[late.len() - 1] - late[0]).abs();
            assert!(way - gone < 0.03, "{:?}: {}", t.kind, way - gone);
            takes += 1;
        }
    });
    assert!(takes > 20, "{takes}");
}

#[test]
fn a_reveal_may_begin_behind_a_back() {
    use crate::camera::film::Film;
    let s = Stage::new(&[[-60., 0., 0.], [60., 0., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let order = |at, kind, act| Order {
        at,
        who: None,
        kind: Some(kind),
        angle: None,
        act: Some(act),
        power: 1.,
        flow: None,
    };
    let orders = [
        order(0, Kind::Close, Move::Hold),
        order(3000, Kind::Over, Move::Reveal),
    ];
    let (mut reveals, mut hidden) = (0, 0);
    for seed in 0..30 {
        let mut shoot = Shoot::new(&s);
        shoot.d.lines = seed;
        let mut l = line(0, 1, &crowd, 8000, &quiet);
        l.orders = &orders;
        let takes = shoot.take(&l);
        let Some(t) = takes.iter().find(|t| t.act == Move::Reveal) else {
            continue;
        };
        reveals += 1;
        let sees = |frame: &Frame| shows(&s, frame, WIDE.aspect, t.subject, &crowd);
        hidden += usize::from(!sees(&t.frame(0., 1.)));
        let mut film = Film::default();
        film.next_line(&takes);
        film.roll(&s, t.start as f32 - 20., 1., WIDE.aspect);
        let (_, next, frame) = film.coming(&s, 1., WIDE.aspect).unwrap();
        assert_eq!(next.act, Move::Reveal);
        assert!(sees(&frame), "{t:?}");
    }
    assert!(reveals > 10 && hidden > 5, "{reveals} {hidden}");
}

#[test]
fn similar_views_of_one_person_do_not_follow_each_other() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.]]);
    let crowd = everyone(&s);
    let speech = Reading::of(SPEECH);
    let mut film = Shoot::new(&s);
    for _ in 0..8 {
        film.take(&line(1, 0, &crowd, 12_000, &speech));
    }
    for w in film.film.windows(2) {
        let ((l, ms), (t, _)) = (w[0], w[1]);
        if l.subject != t.subject || t.flow.is_some() {
            continue;
        }
        let head = s.face(t.subject.0);
        let (a, b) = (l.frame(ms, 1.), t.frame(0., 1.));
        let angle = dot(normalise(sub(a.eye, head)), normalise(sub(b.eye, head)))
            .clamp(-1., 1.)
            .acos()
            .to_degrees();
        let size = |f: &Frame| length(sub(f.eye, head)) * half_tan(f.lens);
        let grown = (size(&a) / size(&b)).max(size(&b) / size(&a));
        assert!(
            angle > 12. || grown > 1.22,
            "{:?} {:?} to {:?} {:?}: {angle} degrees, {grown}",
            l.kind,
            l.act,
            t.kind,
            t.act
        );
    }
}

#[test]
fn people_alone_seated_lying_and_walking_are_filmed_too() {
    let s = Stage::new(&[[0., 0., 0.], [0., 160., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    for pose in [
        SpeakerPose::Standing,
        SpeakerPose::Seated,
        SpeakerPose::Reclining,
        SpeakerPose::Moving,
    ] {
        for listener in [0, 1] {
            let mut l = line(0, listener, &crowd, 12_000, &quiet);
            l.pose = pose;
            let takes = Shoot::new(&s).take(&l);
            assert!(!takes.is_empty(), "{pose:?}");
            for t in &takes {
                for ms in [0., 1500., 20_000.] {
                    let f = t.frame(ms, 1.);
                    assert!(
                        f.eye.iter().chain(&f.look).all(|x| x.is_finite()) && f.lens.is_finite()
                    );
                }
            }
            if pose == SpeakerPose::Reclining {
                assert!(
                    takes
                        .iter()
                        .filter(|t| t.subject == ThingId(0))
                        .all(|t| t.kind == Kind::Above || t.angle == Angle::High),
                    "{:?}",
                    takes[0]
                );
            }
            if pose == SpeakerPose::Moving {
                assert_eq!(takes[0].kind, Kind::Along);
                let mut hair = s.face(0);
                hair[2] += 14.;
                let y = shown(&takes[0], 0., hair)[1];
                assert!((0.2..0.95).contains(&y), "the head is cut off at {y}");
            }
        }
    }
    // Someone who is gone leaves the running view alone.
    let mut d = Director::default();
    assert!(
        d.direct(&s, &line(7, 0, &crowd, 3000, &quiet), None)
            .is_empty()
    );
}

#[test]
fn someone_on_the_ground_is_seen_from_above_with_the_head_on_top() {
    let mut s = Stage::new(&[[0., 0., 0.], [130., -90., 0.], [-120., -160., 0.]]);
    let head = [0., -120., 22.];
    s.heads.push((0, head));
    let crowd = everyone(&s);
    let speech = Reading::of(SPEECH);
    let mut film = Shoot::new(&s);
    let mut kinds = Vec::new();
    for n in 0..14u32 {
        let who = n % 2;
        let mut l = line(who, 1 - who, &crowd, 9000, &speech);
        if who == 0 {
            l.pose = SpeakerPose::Reclining;
        }
        film.take(&l);
    }
    for (t, ms) in &film.film {
        for at in [0., 0.5, 1.] {
            let ms = ms * at;
            if t.subject != ThingId(0) {
                continue;
            }
            assert_eq!(t.anchor, head);
            let [x, y] = shown(t, ms, head);
            assert!(
                x.abs() < 0.86 && (-0.36..0.97).contains(&y),
                "{:?} {:?} {:?}: {x} {y}",
                t.kind,
                t.angle,
                t.act
            );
            // The body is in the picture and not the wall behind the hair.
            if t.kind == Kind::Above || t.kind == Kind::Medium {
                let [_, chest] = shown(t, ms, [0., -80., 12.]);
                assert!(chest < y + 0.02, "{:?} {chest} {y}", t.kind);
            }
        }
        if t.subject == ThingId(0) && !kinds.contains(&(t.kind, t.angle)) {
            kinds.push((t.kind, t.angle));
        }
    }
    assert!(kinds.len() >= 4, "{kinds:?}");
}

#[test]
fn whoever_is_named_is_looked_at_when_the_name_is_heard() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.], [-60., 260., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let mut seen = 0;
    for seed in 0..30 {
        let mut film = Shoot::new(&s);
        film.d.lines = seed;
        let mut l = line(0, 1, &crowd, 9000, &quiet);
        l.next = None;
        let named = [(4200, ThingId(2))];
        l.mentions = &named;
        let takes = film.take(&l);
        let Some(n) = takes.iter().position(|t| t.start == 4360) else {
            continue;
        };
        assert_eq!(takes[n].subject, ThingId(2));
        seen += 1;
        if let Some(back) = takes.get(n + 1) {
            assert!(back.start >= 4360 + 1400, "{back:?}");
        }
    }
    assert!(seen > 8, "{seen}");
}

#[test]
fn a_long_speech_is_never_one_face_before_one_wall() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.], [0., 170., 0.]]);
    let crowd = everyone(&s);
    let speech = Reading::of(SPEECH);
    let mut breaths = 0;
    for seed in 0..20 {
        let mut film = Shoot::new(&s);
        film.d.lines = seed * 3 + 1;
        film.take(&line(1, 0, &crowd, 2500, &speech));
        let mut l = line(0, 1, &crowd, 21_000, &speech);
        l.next = None;
        let takes = film.take(&l);
        assert!(takes.len() >= 4, "{}", takes.len());
        let mut kinds: Vec<_> = takes.iter().map(|t| t.kind).collect();
        kinds.sort_by_key(|k| *k as u8);
        kinds.dedup();
        assert!(kinds.len() >= 3, "{seed}: {kinds:?}");
        breaths += usize::from(
            takes
                .iter()
                .any(|t| t.kind.open() || t.subject != ThingId(0)),
        );
        // Two journeys without a cut would become one endless view.
        assert!(
            takes
                .windows(2)
                .all(|w| w[0].flow.is_none() || w[1].flow.is_none())
        );
    }
    assert!(breaths >= 18, "{breaths}");
}

#[test]
fn heads_at_the_upper_edge_are_avoided() {
    // Two listeners stand close behind the speaker's back.
    let s = Stage::new(&[
        [-80., 0., 0.],
        [80., 0., 0.],
        [-10., 120., 0.],
        [30., -130., 0.],
        [-160., -60., 0.],
    ]);
    let crowd = everyone(&s);
    let speech = Reading::of(SPEECH);
    let (mut cut, mut all) = (0, 0);
    let mut film = Shoot::new(&s);
    for n in 0..40u32 {
        let who = n % 2;
        film.take(&line(who, 1 - who, &crowd, 8000, &speech));
    }
    for (t, ms) in &film.film {
        all += 1;
        let frame = t.frame(ms * 0.5, 1.);
        cut += usize::from(s.people.iter().enumerate().any(|(n, p)| {
            let at = |z: f32| frame.project([p[0], p[1], z], WIDE.aspect);
            let near = [t.subject.0, 1 - t.subject.0.min(1)].contains(&(n as u32));
            let (Some(top), Some(chest)) = (at(166.), at(110.)) else {
                return false;
            };
            !near && top[0].abs() < 0.9 && top[1] > 1. && (-0.8..1.).contains(&chest[1])
        }));
    }
    assert!(cut * 6 < all, "{cut} of {all}");
}

#[test]
fn no_blurred_arm_reaches_into_the_picture() {
    let speech = Reading::of(SPEECH);
    let (mut cut, mut all) = (0, 0);
    // Two more people stand beside the speakers, where the camera likes to be.
    for (x, y) in [
        (20., 110.),
        (50., 110.),
        (0., 130.),
        (60., 140.),
        (110., 90.),
    ] {
        let s = Stage::new(&[[-80., 0., 0.], [80., 0., 0.], [x, y, 0.], [-x, -y, 0.]]);
        let crowd = everyone(&s);
        let mut film = Shoot::new(&s);
        for n in 0..24u32 {
            let who = n % 2;
            film.take(&line(who, 1 - who, &crowd, 8000, &speech));
        }
        for (t, _) in &film.film {
            if !matches!(t.kind, Kind::Medium | Kind::Close | Kind::Face) || t.subject.0 > 1 {
                continue;
            }
            all += 1;
            let frame = t.frame(0., 1.);
            let face = length(sub(s.face(t.subject.0), frame.eye));
            cut += usize::from(s.people.iter().skip(2).any(|p| {
                let chest = [p[0], p[1], 132.];
                let (Some(at), Some(unit)) = (frame.project(chest, WIDE.aspect), frame.unit(chest))
                else {
                    return false;
                };
                let arm = 1. + 34. * unit / WIDE.aspect - at[0].abs();
                let near = length(sub(chest, frame.eye)) < face * 0.7;
                near && at[0].abs() > 1.05 && at[1] > -0.85 && arm > 0.05
            }));
        }
    }
    assert!(all > 60 && cut * 12 < all, "{cut} of {all}");
}

/// Which side of a face that looks along `way` the lens is on: 1 in front of it, -1 behind the head.
fn before(s: &Stage, t: &Take, way: Vec3) -> f32 {
    let head = set::head(s, t.subject).unwrap();
    let eye = t.frame(0., 1.).eye;
    dot(flat([0, 1, 2].map(|k| eye[k] - head[k])), way)
}

#[test]
fn a_face_that_looks_over_the_back_is_filmed_from_its_own_side() {
    // The man at the desk has his back to the visitors, as his model stands.
    let mut s = Stage::new(&[[0., 0., 0.], [40., 210., 0.], [-90., 240., 0.]]);
    s.ways = vec![(1, [0., -1., 0.]), (2, [0., -1., 0.])];
    let crowd = everyone(&s);
    let (quiet, long) = (Reading::of(QUIET), Reading::of(SPEECH));
    let own = |kind, who: Option<u32>| Order {
        at: 0,
        who: who.map(ThingId),
        kind: Some(kind),
        angle: None,
        act: None,
        power: 1.,
        flow: None,
    };
    let shots = |s: &Stage| {
        let mut takes = Vec::new();
        for (text, ms) in [(&quiet, 5000), (&long, 22_000)] {
            takes.extend(Shoot::new(s).take(&line(0, 1, &crowd, ms, text)));
            takes.extend(Shoot::new(s).take(&line(1, 0, &crowd, ms, text)));
        }
        for kind in [Kind::Medium, Kind::Close, Kind::Face] {
            for (actor, listener, who) in [(0, 1, None), (1, 0, Some(0))] {
                let orders = [own(kind, who)];
                let mut l = line(actor, listener, &crowd, 4000, &quiet);
                l.orders = &orders;
                takes.extend(Shoot::new(s).take(&l));
            }
        }
        let alone = [
            Kind::Medium,
            Kind::Close,
            Kind::Face,
            Kind::Eyes,
            Kind::Full,
        ];
        takes.retain(|t| t.subject == ThingId(0) && alone.contains(&t.kind));
        takes
    };
    // Somebody built like everybody else looks at the visitors, and so does the lens at the face.
    let usual = shots(&s);
    assert!(usual.len() >= 8, "{}", usual.len());
    assert!(usual.iter().all(|t| before(&s, t, [0., 1., 0.]) > 0.));
    s.backwards = vec![0];
    let takes = shots(&s);
    assert!(takes.len() >= 8, "{}", takes.len());
    for t in &takes {
        let side = before(&s, t, [0., -1., 0.]);
        assert!(
            side > 0.1,
            "{:?} {:?} sees the hair: {side}",
            t.kind,
            t.angle
        );
    }
    // The visitors are filmed as ever.
    let guest = Shoot::new(&s).take(&line(1, 0, &crowd, 5000, &quiet));
    let own = guest.iter().filter(|t| t.subject == ThingId(1));
    assert!(own.clone().count() > 0);
    assert!(own.clone().all(|t| before(&s, t, [0., -1., 0.]) > 0.));
}

#[test]
fn a_face_in_a_wall_is_filmed_from_its_front() {
    // The wall is at y = 0. The face hangs out of it, a good way from its place, and can't turn to the visitor.
    let face = [0., 90., 120.];
    let quiet = Reading::of(QUIET);
    let single = [Kind::Medium, Kind::Close, Kind::Face, Kind::Eyes];
    let mut all = 0;
    for beside in [-140f32, -100., -70., -40., 0., 40., 70., 100., 140.] {
        let (x, y) = beside.to_radians().sin_cos();
        let mut s = Stage::new(&[[0., 0., 100.], [x * 150., 90. + y * 150., 0.]]);
        s.bare = vec![(0, face)];
        s.ways = vec![(1, [-x, -y, 0.])];
        let crowd = everyone(&s);
        for kind in single {
            for (actor, listener, who) in [(0, 1, None), (1, 0, Some(ThingId(0)))] {
                let orders = [Order {
                    at: 0,
                    who,
                    kind: Some(kind),
                    angle: None,
                    act: None,
                    power: 1.,
                    flow: None,
                }];
                let mut l = line(actor, listener, &crowd, 4000, &quiet);
                l.orders = &orders;
                for t in Shoot::new(&s).take(&l) {
                    if t.subject != ThingId(0) {
                        continue;
                    }
                    assert_eq!(t.anchor, face, "the place in the wall is no face");
                    if single.contains(&t.kind) {
                        let front = before(&s, &t, [0., 1., 0.]);
                        assert!(front > 0.25, "{beside} {:?}: {front:.2}", t.kind);
                        all += 1;
                    }
                }
            }
        }
    }
    assert!(all >= 50, "{all}");
}

#[test]
fn a_man_between_his_screens_is_seen_past_them() {
    // He looks into the corner of two rows of screens and has his back to the visitors.
    let mut s = Stage::new(&[[0., 0., 0.], [157., -220., 0.], [285., -92., 0.]]);
    s.ways = vec![
        (0, [0.7, -0.7, 0.]),
        (1, [-0.6, 0.8, 0.]),
        (2, [-0.95, 0.3, 0.]),
    ];
    s.backwards = vec![0];
    let screens = || {
        let left = [-90., -35., 20.].map(|y| [[-62., y], [-62., y + 45.]]);
        let ahead = [-15., 40.].map(|x| [[x, 64.], [x + 45., 64.]]);
        Walls::of(left.into_iter().chain(ahead).flat_map(|[a, b]| {
            let [low, high] = [105., 200.].map(|z| [a, b].map(|p| [p[0], p[1], z]));
            [[low[0], low[1], high[1]], [low[0], high[1], high[0]]]
        }))
    };
    let glass = screens();
    let crowd = everyone(&s);
    let (quiet, long) = (Reading::of(QUIET), Reading::of(SPEECH));
    // How many pictures of him there are, and in how many a screen is in front of the face.
    let count = |s: &Stage| {
        let (mut all, mut lost) = (0, 0);
        for seed in 0..24 {
            let mut film = Shoot::new(s);
            film.d.lines = seed;
            for (who, ms, text) in [(0, 6000, &quiet), (1, 5000, &quiet), (0, 18_000, &long)] {
                film.take(&line(who, 1 - who, &crowd, ms, text));
            }
            for (t, ms) in film.film.iter().filter(|t| t.0.subject == ThingId(0)) {
                let head = set::head(s, ThingId(0)).unwrap();
                let hidden = [0., 0.5, 1.].iter().any(|part| {
                    let eye = t.frame(ms * part, 1.).eye;
                    length(sub(glass.limit(head, eye, 1.), eye)) > 1.
                });
                all += 1;
                lost += usize::from(hidden);
            }
        }
        (all, lost)
    };
    // Who knows nothing of the screens films him right through them.
    let (all, lost) = count(&s);
    assert!(lost * 5 > all, "{lost} of {all}");
    s.shelves = Some(screens());
    let (seen, lost) = count(&s);
    assert!(seen * 4 > all * 3 && lost == 0, "{lost} of {seen}");
}

#[test]
fn a_scene_can_show_someone_who_listens_from_afar() {
    let s = Stage::new(&[[0., 0., 0.], [0., 770., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let orders = [Order {
        at: 2500,
        who: Some(ThingId(1)),
        kind: Some(Kind::Close),
        angle: None,
        act: Some(Move::Push),
        power: 1.,
        flow: None,
    }];
    let mut l = line(0, 1, &crowd, 6000, &quiet);
    // Too far away to be in one picture with the speaker.
    l.listener = None;
    l.orders = &orders;
    let takes = Shoot::new(&s).take(&l);
    let got = takes.iter().find(|t| t.start == 2500).unwrap();
    assert_eq!((got.subject, got.kind), (ThingId(1), Kind::Close));
    let at = shown(got, 0., s.face(1));
    assert!(at[0].abs() < 0.7 && (-0.3..0.9).contains(&at[1]), "{at:?}");
}

#[test]
fn someone_whose_clip_begins_far_from_the_place_is_filmed_there() {
    let mut s = Stage::new(&[[0., 0., 0.], [0., 400., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    // She comes out of the mist, 330 units behind her place.
    let far = [0., -330., 125.];
    s.heads = vec![(0, far)];
    assert_eq!(set::lying(&s, ThingId(0)), None);
    assert_eq!(set::head(&s, ThingId(0)), Some(far));
    let takes = Shoot::new(&s).take(&line(0, 1, &crowd, 5000, &quiet));
    let own: Vec<_> = takes.iter().filter(|t| t.subject == ThingId(0)).collect();
    assert!(!own.is_empty());
    for t in own {
        let at = shown(t, 0., far);
        assert!(at[0].abs() < 0.8 && (-0.4..0.95).contains(&at[1]), "{at:?}");
    }
    // An attachment point somewhere outside the room is none.
    s.heads = vec![(0, [0., -460., 125.])];
    assert_eq!(set::head(&s, ThingId(0)), Some([0., 0., 125.]));
}

#[test]
fn a_scene_can_ask_for_its_own_takes() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.], [0., 140., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let order = |at, who: Option<u32>, kind, act| Order {
        at,
        who: who.map(ThingId),
        kind: Some(kind),
        angle: None,
        act: Some(act),
        power: 1.,
        flow: None,
    };
    let orders = [
        order(0, None, Kind::Face, Move::Push),
        order(2600, Some(2), Kind::Medium, Move::Arc),
        order(5200, Some(0), Kind::Close, Move::Hold),
    ];
    let mut l = line(1, 0, &crowd, 8000, &quiet);
    l.orders = &orders;
    let takes = Shoot::new(&s).take(&l);
    let got: Vec<_> = takes
        .iter()
        .map(|t| (t.start, t.subject.0, t.kind))
        .collect();
    assert_eq!(
        got,
        [
            (0, 1, Kind::Face),
            (2600, 2, Kind::Medium),
            (5200, 0, Kind::Close)
        ]
    );
    assert_eq!(takes[2].act, Move::Hold);

    // The time before and between them is not left to a single picture.
    let long = Reading::of(SPEECH);
    let orders = [
        order(6000, Some(0), Kind::Medium, Move::Push),
        order(9000, None, Kind::Close, Move::Push),
    ];
    for first in [true, false] {
        let mut film = Shoot::new(&s);
        if !first {
            film.take(&line(0, 1, &crowd, 5000, &quiet));
        }
        let mut l = line(1, 0, &crowd, 30_000, &long);
        l.orders = &orders;
        let takes = film.take(&l);
        // A good view that is already running may go on until the first of them.
        match takes.iter().rfind(|t| t.start < 6000) {
            Some(before) => assert_ne!(before.subject, ThingId(0), "{first}"),
            None => assert!(!first),
        }
        for (at, who, kind) in [(6000, 0, Kind::Medium), (9000, 1, Kind::Close)] {
            let t = takes.iter().find(|t| t.start == at).unwrap();
            assert_eq!((t.subject.0, t.kind), (who, kind));
        }
        let mut starts: Vec<u32> = takes.iter().map(|t| t.start).chain([30_000]).collect();
        starts.sort_unstable();
        let most = starts.windows(2).map(|w| w[1] - w[0]).max().unwrap();
        assert!(most < 11_500, "{starts:?}");
    }
}

#[test]
fn the_last_line_lets_go_and_the_next_speaker_may_be_seen_early() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let (mut early, mut open) = (0, 0);
    for seed in 0..40 {
        let mut film = Shoot::new(&s);
        film.d.lines = seed;
        film.take(&line(0, 1, &crowd, 5000, &quiet));
        let takes = film.take(&line(1, 0, &crowd, 6500, &quiet));
        if let Some(t) = takes.last().filter(|t| t.start > 5500) {
            assert_eq!(t.subject, ThingId(0));
            early += 1;
        }
        let mut l = line(1, 0, &crowd, 9000, &quiet);
        l.last = true;
        l.next = None;
        let takes = film.take(&l);
        open += usize::from(takes.last().unwrap().act == Move::Pull);
    }
    assert!((5..32).contains(&early), "{early}");
    assert!(open > 25, "{open}");
}

#[test]
fn a_tilted_picture_still_holds_the_face() {
    let key = Key {
        pivot: [0., 0., 150.],
        arm: Arm {
            yaw: 40.,
            rise: 5.,
            reach: 160.,
        },
        at: [0.2, 0.25],
        lens: 28.,
        roll: 8.,
    };
    let [x, y] = key
        .frame(WIDE.aspect)
        .project([0., 0., 150.], WIDE.aspect)
        .unwrap();
    assert!(x.abs() < 0.3 && (0.1..0.45).contains(&y), "{x} {y}");
    assert!(length(flat([3., 4., 9.])) - 1. < 1e-5);
}

#[test]
fn movement_starts_at_the_first_frame_and_never_overshoots() {
    for t in [Ease::Steady(4000.), Ease::Glide(3000.), Ease::Settle(900.)] {
        assert_eq!(t.at(0.), 0.);
        let mut old = 0.;
        for ms in 0..200 {
            let k = t.at(ms as f32 * 100.);
            assert!(k >= old && k <= 1.);
            old = k;
        }
        assert!(old > 0.9);
    }
    let still = sway(12_345., 24., 0.);
    assert_eq!(still, ([0.; 2], [0.; 2]));
    for n in 0..500 {
        let ([yaw, pitch], [side, up]) = sway(n as f64 * 137., 64., 1.);
        assert!(yaw.abs() < 0.5 && pitch.abs() < 0.4 && side.abs() < 1.2 && up.abs() < 1.);
    }
}

#[test]
fn a_line_begins_with_the_view_of_the_original() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.], [0., 140., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let wish = |who, kind, angle| {
        Some(Wish {
            who: ThingId(who),
            kind,
            angle,
        })
    };
    let (mut close, mut plain, mut low, mut wide) = (0, 0, 0, 0);
    for seed in 0..40 {
        let shoot = |wish, ms| {
            let mut film = Shoot::new(&s);
            film.d.lines = seed;
            film.take(&line(0, 1, &crowd, 4000, &quiet));
            let mut l = line(1, 0, &crowd, ms, &quiet);
            l.wish = wish;
            film.take(&l)
        };
        // Someone who only listens is seen first, and then the speaker.
        let takes = shoot(wish(2, None, None), 8000);
        assert_eq!((takes[0].start, takes[0].subject), (0, ThingId(2)));
        assert_eq!(takes[1].subject, ThingId(1));
        assert!((1700..=3600).contains(&takes[1].start));
        // A short line has no time for both, and it belongs to its speaker.
        let takes = shoot(wish(2, Some(Kind::Close), None), 2600);
        assert!(takes.iter().all(|t| t.subject == ThingId(1)), "{takes:?}");
        // From then on both are seen for as long as a view needs.
        for ms in (3400..5200).step_by(100) {
            let takes = shoot(wish(2, None, None), ms);
            assert_eq!(takes[0].subject, ThingId(2));
            let t = takes[1];
            assert_eq!(t.subject, ThingId(1), "{ms}");
            assert!((1700..=ms - 1700).contains(&t.start), "{ms}: {}", t.start);
        }

        let first = |wish| {
            let t = shoot(wish, 6000)[0];
            (t.kind, t.angle)
        };
        close += usize::from(first(wish(1, Some(Kind::Close), None)).0 == Kind::Close);
        plain += usize::from(first(None).0 == Kind::Close);
        let f = first(wish(1, Some(Kind::Medium), Some(Angle::Low)));
        low += usize::from(f.1 == Angle::Low);
        wide += usize::from(first(wish(1, Some(Kind::Wide), None)).0.open());
    }
    assert!(close > 24 && plain < 16, "{close}, usually {plain}");
    assert!(low > 24, "{low}");
    assert!(wide > 24, "{wide}");
}

#[test]
fn a_short_line_shows_who_says_it_unless_they_were_just_seen() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.], [0., 140., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let (mut heard, mut said) = (0, 0);
    for seed in 0..40 {
        // The original looks at the listener while the short words of 1 are heard.
        let shoot = |before: u32| {
            let mut film = Shoot::new(&s);
            film.d.lines = seed;
            film.take(&line(2, 0, &crowd, 2500, &quiet));
            film.take(&line(before, 0, &crowd, 2500, &quiet));
            let seen: Vec<_> = film
                .film
                .iter()
                .rev()
                .take(2)
                .map(|t| t.0.subject)
                .collect();
            let mut l = line(1, 0, &crowd, 2600, &quiet);
            l.wish = Some(Wish {
                who: ThingId(0),
                kind: Some(Kind::Close),
                angle: None,
            });
            (seen.contains(&ThingId(1)), film.take(&l))
        };
        // Someone who has gone on speaking may be heard only.
        if let (true, takes) = shoot(1) {
            assert!(takes.iter().all(|t| t.subject == ThingId(0)), "{takes:?}");
            heard += 1;
        }
        // Someone who begins to speak is seen.
        if let (false, takes) = shoot(2) {
            assert_eq!(takes[0].start, 0);
            assert_eq!(takes[0].subject, ThingId(1), "{takes:?}");
            said += 1;
        }
    }
    assert!(heard > 25 && said > 25, "{heard} {said}");
}

#[test]
fn a_wished_view_that_runs_already_goes_on() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.]]);
    let crowd = everyone(&s);
    let quiet = Reading::of(QUIET);
    let mut kept = 0;
    for seed in 1..20 {
        let mut film = Shoot::new(&s);
        film.d.lines = seed;
        let first = film.take(&line(1, 0, &crowd, 2500, &quiet));
        let kind = first.last().unwrap().kind;
        let mut l = line(1, 0, &crowd, 2500, &quiet);
        l.wish = Some(Wish {
            who: ThingId(1),
            kind: Some(kind),
            angle: None,
        });
        // It has only just begun.
        let now = film.now.unwrap().0;
        film.now = Some((now, 200.));
        let next = film.take(&l);
        if now.subject == ThingId(1) && now.span() > 1300. {
            assert!(next.iter().all(|t| t.start > 0), "{next:?}");
            kept += 1;
        }
    }
    assert!(kept > 8, "{kept}");
}

#[test]
fn a_scene_without_words_goes_on_in_calm_views_of_everyone() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.]]);
    let crowd = everyone(&s);
    let (quiet, none) = (Reading::of(QUIET), Reading::of(""));
    let mut film = Shoot::new(&s);
    film.take(&line(0, 1, &crowd, 4000, &quiet));
    let mut seen = [0, 0];
    let mut open = 0;
    for _ in 0..12 {
        let mut l = line(0, 1, &crowd, 13_000, &none);
        l.beat = Beat::Silence;
        l.layout.foot = 0.;
        let takes = film.take(&l);
        assert!((2..=4).contains(&takes.len()), "{}", takes.len());
        assert_eq!(takes[0].start, 0);
        for t in &takes {
            seen[t.subject.0 as usize] += 1;
            open += usize::from(t.kind.open());
            assert!(!matches!(t.kind, Kind::Eyes | Kind::Face));
        }
    }
    assert!(seen[0] > 10 && seen[1] > 5, "{seen:?}");
    assert!(open > 8, "{open}");
    // Whoever walks away is followed.
    let mut l = line(0, 1, &crowd, 9000, &none);
    (l.beat, l.pose) = (Beat::Silence, SpeakerPose::Moving);
    let takes = film.take(&l);
    assert_eq!(takes.len(), 1);
    assert_eq!(takes[0].kind, Kind::Along);
}

#[test]
fn whoever_does_something_without_a_word_is_seen_with_their_hands() {
    let s = Stage::new(&[[-70., 0., 0.], [70., 0., 0.]]);
    let crowd = everyone(&s);
    let (quiet, none) = (Reading::of(QUIET), Reading::of(""));
    let mut film = Shoot::new(&s);
    film.take(&line(0, 1, &crowd, 4000, &quiet));
    let mut kinds = Vec::new();
    for n in 0..24 {
        // The other one was in the picture before.
        let doer = n % 2;
        let mut l = line(doer, 1 - doer, &crowd, 3000 + 1000 * (n % 4), &none);
        l.beat = Beat::Deed;
        l.layout.foot = 0.;
        let takes = film.take(&l);
        let first = takes[0];
        assert_eq!((first.start, first.subject), (0, ThingId(doer)));
        assert!(
            !matches!(
                first.kind,
                Kind::Close | Kind::Eyes | Kind::Face | Kind::Vista
            ),
            "{:?}",
            first.kind
        );
        if !kinds.contains(&first.kind) {
            kinds.push(first.kind);
        }
    }
    assert!(kinds.len() > 2, "{kinds:?}");
}

fn wait(c: &mut Camera, s: &Stage, frames: u32) {
    let (real_ms, game_ms) = (40, 40);
    (0..frames).for_each(|_| c.update(s, FrameDelta { real_ms, game_ms }));
}
/// The whole camera of the game in the middle of a conversation.
fn filmed(s: &Stage) -> Camera {
    let (crowd, quiet) = (everyone(s), Reading::of(QUIET));
    let mut c = Camera::new();
    c.begin_location(s);
    c.set_cinema(Some(Cinema { motion: 1. }));
    c.film_line(s, &line(1, 0, &crowd, 9000, &quiet));
    wait(&mut c, s, 20);
    assert_eq!(c.source(), Source::Take);
    c
}
/// The same after its last word. The game puts the camera of play behind the party in the same step.
fn parted(s: &Stage) -> Camera {
    let mut c = filmed(s);
    c.part(s);
    c.frame_melee();
    c
}

#[test]
fn the_last_picture_of_a_film_stays_while_the_scene_goes_on() {
    let s = Stage::new(&[[0., 0., 0.], [160., 0., 0.]]);
    let picture = |c: &Camera| (c.eye(), c.basis(), c.fov(), c.focus(), c.sector());
    let mut c = filmed(&s);
    let (last, (take, age)) = (picture(&c), c.take().unwrap());
    c.part(&s);
    c.frame_melee();
    for frames in [0, 1, 50] {
        wait(&mut c, &s, frames);
        assert_eq!(picture(&c), last, "after {frames} more");
        assert_eq!((c.mode(), c.source()), (CameraMode::Shot, Source::Held));
        // Nobody films on, and whoever asks what is on the screen still learns it.
        assert!(c.take().is_none());
        assert_eq!(c.on_screen().unwrap().0.subject, take.subject);
        // A scene may end a film that is over.
        c.part(&s);
    }
    let since = c.on_screen().unwrap().1 - age;
    assert!((since - 51. * 40.).abs() < 1., "{since}");
}

#[test]
fn a_picture_that_stays_gives_way_to_the_next_film_and_to_play() {
    let s = Stage::new(&[[0., 0., 0.], [160., 0., 0.]]);
    let last = filmed(&s).eye();
    let (crowd, quiet) = (everyone(&s), Reading::of(QUIET));
    // The next film.
    let mut c = parted(&s);
    c.film_line(&s, &line(0, 1, &crowd, 9000, &quiet));
    assert_eq!(c.source(), Source::Take);
    let mut c = parted(&s);
    c.begin_cutscene();
    assert_eq!((c.source(), c.eye()), (Source::Still, last));
    wait(&mut c, &s, 1);
    assert!(c.on_screen().is_none() && c.eye() == last);
    let mut c = parted(&s);
    let lost = Err(PathError::NotFound("lost.ncp".into()));
    let (instance, viewer) = (1, 1);
    c.play_path(lost, 1., PathCaller { instance, viewer });
    assert!(!c.holds());
    // The end of the scene, another place, the view for a fight and a plain end of the film.
    let ends: [fn(&mut Camera, &Stage); 6] = [
        |c, s| c.let_go(s),
        |c, s| c.begin_location(s),
        |c, _| c.frame_spot(90., None, None),
        |c, _| c.frame_free([500., 0., 300.], 90., 30.),
        |c, _| c.enter_free(),
        |c, s| {
            c.begin_cutscene();
            c.release(s);
        },
    ];
    for (k, end) in ends.into_iter().enumerate() {
        let mut c = parted(&s);
        wait(&mut c, &s, 3);
        end(&mut c, &s);
        assert_eq!(c.source(), Source::World, "{k}");
        assert!(c.on_screen().is_none() && c.focus().is_none(), "{k}");
        assert_ne!(c.mode(), CameraMode::Shot, "{k}");
        wait(&mut c, &s, 1);
        // A free view begins where the lens was.
        assert_eq!(c.eye() == last, k == 4, "{k}");
    }
    // Nothing stays where nothing was filmed.
    let mut c = Camera::new();
    c.begin_location(&s);
    c.part(&s);
    assert_eq!(c.source(), Source::World);
}
