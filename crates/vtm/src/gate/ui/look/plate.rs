//! Small plates with words: what a drop would do, names over heads, headings,
//! effects, rows of values.
use super::{
    super::{
        super::portrait::Face,
        spot::{Id, Traits},
        tip::Tone,
    },
    Feel, Ink, Paint, Rect, blend,
    hue::*,
    inner, lean, plain,
    sign::Sign,
    strong,
    stud::Stud,
};

/// The mood of a plate: it has a colour, a sign and an edge of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::gate) enum Say {
    #[default]
    Plain,
    Good,
    Bad,
}
impl Say {
    fn color(self) -> u32 {
        match self {
            Self::Plain => SILVER,
            Self::Good => MINT,
            Self::Bad => RED,
        }
    }
    fn sign(self) -> Option<Sign> {
        match self {
            Self::Plain => None,
            Self::Good => Some(Sign::Check),
            Self::Bad => Some(Sign::No),
        }
    }
}
const SIDE: f32 = 18.;

/// What stands on the plate over a head.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::gate) struct Named<'t> {
    pub name: &'t str,
    pub tone: Tone,
    /// Health, 0 to 1.
    pub health: Option<f32>,
    pub loss: f32,
    pub under: &'t str,
}

impl Paint<'_, '_> {
    /// The size of a plate with one or two lines.
    pub fn word_size(&self, say: Say, text: &str, under: &str, most: f32) -> [f32; 2] {
        let sign = if say.sign().is_some() { SIDE + 9. } else { 0. };
        let room = most - 24.;
        let first = self.wide(text, strong(16., IVORY)) + sign;
        let below = if under.is_empty() {
            0.
        } else {
            self.wide(under, plain(15., LABEL)).min(room)
        };
        let second = if below > 0. {
            self.tall(under, room, plain(15., LABEL)) + 3.
        } else {
            0.
        };
        [
            (first.max(below) + 24.5).min(most).ceil(),
            34. * self.c.text_size().max(1.) + second,
        ]
    }
    /// A plate with a word, and a quieter line below. Returns its box.
    pub fn word(&mut self, at: [f32; 2], say: Say, text: &str, under: &str) -> Rect {
        self.worded(at, 420., say, text, under)
    }
    /// The same, at most this wide.
    pub(super) fn worded(
        &mut self,
        [x, y]: [f32; 2],
        most: f32,
        say: Say,
        text: &str,
        under: &str,
    ) -> Rect {
        let [w, h] = self.word_size(say, text, under, most);
        let r = [x, y, w, h];
        self.shade(r, 6., 16., 0.7);
        self.fall(r, &[(0., 0xf816131c), (1., 0xf80a080e)]);
        self.around(r, 0., 1., NIGHT);
        self.border(r, say.color());
        let mut at = x + 12.;
        let first = 34. * self.c.text_size().max(1.);
        if let Some(sign) = say.sign() {
            self.c
                .sign(sign, [at, y + (first - SIDE) / 2., SIDE, SIDE], say.color());
            at += SIDE + 9.;
        }
        self.say([at, y, x + w - 11. - at, first], text, strong(16., IVORY));
        if !under.is_empty() {
            self.lines(
                [x + 12., y + first - 4., most - 24.],
                under,
                6,
                plain(15., LABEL),
            );
        }
        r
    }

    /// A sign with a short word: an effect, a condition, a kind of damage.
    pub fn chip(
        &mut self,
        [x, y]: [f32; 2],
        id: Option<Id>,
        sign: Sign,
        text: &str,
        say: Say,
    ) -> f32 {
        let ink = strong(15., IVORY);
        let long = if text.is_empty() {
            0.
        } else {
            self.wide(text, ink) + 6.
        };
        let r = [
            x,
            y,
            (24. + long + if text.is_empty() { 0. } else { 6. }).ceil(),
            24.,
        ];
        let feel = id.map_or(Feel::default(), |id| self.spot(r, id, Traits::TIP, None));
        let [a, b] = match say {
            Say::Plain => [0xff2b2834, 0xff1b1922],
            Say::Good => [0xff1d4541, 0xff0f2524],
            Say::Bad => [0xff5a1a28, 0xff34101a],
        };
        self.fall(r, &[(0., a), (1., b)]);
        self.border(r, blend(blend(a, say.color(), 0.55), IVORY, feel.hot));
        self.c.sign(sign, [x + 4., y + 4., 16., 16.], say.color());
        if !text.is_empty() {
            self.say([x + 24., y, long, 24.], text, ink);
        }
        x + r[2]
    }

    /// The heading of a part of a window: garnet, words, line to the end.
    pub fn heading(&mut self, [x, y, w, h]: Rect, text: &str) {
        self.c.stud(Stud::Garnet, [x, y + h / 2. - 5.5, 11., 11.]);
        let end = self.say([x + 19., y, w - 19., h], text, strong(16., IVORY));
        let from = end + 11.;
        if from < x + w {
            self.rule(from, (y + h / 2.).round(), x + w - from);
        }
    }
    /// A quiet name and its value at the right end.
    pub fn pair(&mut self, [x, y, w, h]: Rect, name: &str, value: &str, tint: u32) {
        let ink = strong(16., tint).right();
        let long = self.wide(value, ink).min(w * 0.6);
        self.say([x, y, (w - long - 10.).max(0.), h], name, plain(16., LABEL));
        self.say([x + w - long - 0.5, y, long + 0.5, h], value, ink);
    }
    /// Quiet words on an empty page.
    pub fn nothing(&mut self, r: Rect, text: &str) {
        let ink = lean(17., 0xffb7b4c3).center();
        let most = ((r[3] / self.lead(ink)) as usize).clamp(1, 4);
        let high = self.tall(text, r[2] - 40., ink);
        let high = high.min(most as f32 * self.lead(ink));
        self.lines(
            [r[0] + 20., r[1] + (r[3] - high) / 2., r[2] - 40.],
            text,
            most,
            ink,
        );
    }

    /// Name and health over a head. `x` is its middle, `y` its lower edge.
    pub fn name_plate(&mut self, [x, y]: [f32; 2], who: &Named, by: f32) -> Rect {
        let ink = strong(16., who.tone.color());
        let small = plain(15., LABEL);
        let long = self.wide(who.name, ink).max(self.wide(who.under, small));
        let wide = (long + 26.).clamp(120., 300.).ceil();
        let line = 24. * self.c.text_size().max(1.);
        let under = if who.under.is_empty() { 0. } else { line - 3. };
        let bar = if who.health.is_some() { 13. } else { 3. };
        let high = 4. + line + under + bar;
        let r = [x - wide / 2., y - high, wide, high];
        self.faded(by, |p| {
            p.fall(r, &[(0., 0xe016131c), (1., 0xe00a080e)]);
            p.around(r, 0., 1., 0xe005040a);
            p.border(r, 0xff77758a);
            let [x, y, w, _] = inner(r, 0.);
            // Foe and friend differ by the sign beside the name as well.
            let sign = match who.tone {
                Tone::Foe => Some(Sign::Blade),
                Tone::Friend => Some(Sign::Shield),
                _ => None,
            };
            let name = [x + 8., y + 3., w - 16., line];
            let own = p.wide(who.name, ink);
            if let Some(sign) = sign.filter(|_| own + 58. <= w) {
                let at = x + (w - own) / 2. - 21.;
                p.c.sign(
                    sign,
                    [at, y + 3. + (line - 15.) / 2., 15., 15.],
                    who.tone.color(),
                );
            }
            p.say(name, who.name, ink.center());
            if !who.under.is_empty() {
                p.say([x + 8., y + line, w - 16., line], who.under, small.center());
            }
            if let Some(part) = who.health {
                let bar = super::Bar {
                    part,
                    loss: who.loss,
                    pour: if who.tone == Tone::Friend {
                        super::Pour::Friend
                    } else {
                        super::Pour::Health
                    },
                    ..Default::default()
                };
                p.meter([x + 8., r[1] + high - 13., w - 16., 8.], &bar);
            }
        });
        r
    }

    /// A number that rises over a head: damage, healing, a miss.
    pub fn float(&mut self, [x, y]: [f32; 2], text: &str, ink: Ink, by: f32) {
        let long = self.wide(text, ink) + 4.;
        let high = ink.size * 1.3;
        self.faded(by, |p| {
            p.say(
                [x - long / 2., y - high / 2., long, high],
                text,
                ink.center().dark(),
            );
        });
    }
    /// A face in a round silver mount, for choosing a person.
    #[allow(clippy::too_many_arguments)]
    pub fn face(
        &mut self,
        [x, y]: [f32; 2],
        wide: f32,
        id: Id,
        who: impl Into<Face>,
        on: bool,
        off: Option<&str>,
    ) -> Feel {
        let half = wide / 2.;
        let r = [x - half, y - half, wide, wide];
        let feel = self.spot(r, id, Traits::TIP | Traits::TAKES | Traits::MENU, off);
        let tint = [0xff2d2a36, 0xff15131b];
        self.disc([x, y], half, tint, feel.hot.max(if on { 1. } else { 0. }));
        let (at, u) = (self.c.at(x, y), self.c.unit());
        self.c.frame().push_round_clip(at, (half - 2.6) * u);
        let face = inner(r, 2.).map(|v| v.round() as i32);
        if !self.c.bust(who, face, off.is_some()) {
            // The picture is still on its way.
            self.c.sign(Sign::Person, inner(r, wide * 0.2), 0xff77758a);
        }
        self.c.frame().pop_clip();
        if on {
            // Over the small stone of the ring, on the middle of it.
            self.garnet(x, y + half - 1., 7.);
        }
        feel
    }
}
