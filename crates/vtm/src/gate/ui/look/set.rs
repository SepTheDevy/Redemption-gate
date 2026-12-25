//! What the settings are made of: switch, slider, choice.
use super::super::spot::{Id, Traits};
use super::{Feel, Paint, Rect, blend, hue::*, plain, sign::Sign, strong, stud::Stud};

impl Paint<'_, '_> {
    /// On or off. The knob stands left or right, and only "on" is a garnet.
    pub fn switch(&mut self, [x, y]: [f32; 2], id: Id, on: bool, off: Option<&str>) -> Feel {
        let r = [x, y, 48., 26.];
        let feel = self.spot(r, id, Traits::TIP, off);
        let hot = if off.is_some() { 0. } else { feel.hot };
        let ground = if on {
            [0xff64182f, 0xff440d1f]
        } else {
            [0xff0c0a12, 0xff1d1b25]
        };
        let line = blend(if on { SILVER } else { 0xff77758a }, IVORY, hot);
        self.faded(if off.is_some() { 0.5 } else { 1. }, |p| {
            let (area, one) = (p.c.area(r), p.c.hair());
            let [a, b] = ground;
            let round = area[3] / 2.;
            p.c.frame()
                .rounded_gradient(area, round, [a, a, b, b], one, line);
            let at = if on { x + 24. } else { x + 2. };
            let knob = [at, y + 2., 22., 22.];
            p.c.stud(Stud::Knob, knob);
            let sign = [at + 4., y + 6., 14., 14.];
            if on {
                p.garnet(at + 11., y + 13., 10.);
                p.c.sign(Sign::Check, [x + 6., y + 6., 14., 14.], IVORY);
            } else {
                p.c.sign(Sign::Minus, sign, 0xff15131b);
            }
        });
        feel
    }
    /// A slider. Its place comes from the caller, 0 to 1.
    pub fn slider(&mut self, r: Rect, id: Id, part: f32, off: Option<&str>) -> Feel {
        let feel = self.spot(r, id, Traits::TIP | Traits::SLIDE, off);
        let hot = if off.is_some() { 0. } else { feel.hot };
        let part = part.clamp(0., 1.);
        self.faded(if off.is_some() { 0.5 } else { 1. }, |p| {
            let [x, y, w, h] = r;
            let line = [x, y + h / 2. - 4., w, 8.];
            let knob = (h * 0.9).min(26.);
            let at = x + knob / 2. + (w - knob) * part;
            p.fill(line, 0xff0c0a12);
            p.fall(
                [x, line[1], at - x, 8.],
                &[(0., 0xffa32540), (1., 0xff6b1127)],
            );
            p.border(line, blend(RIM, IVORY, hot));
            p.garnet(at, y + h / 2., knob / 2.);
            if hot > 0. {
                let u = p.c.unit();
                let c = p.c.at(at, y + h / 2.);
                let ring = super::faint(IVORY, hot);
                p.c.frame().ring(c, (knob / 2. + 2.) * u, 1.5 * u, ring);
            }
        });
        feel
    }
    /// One of several: two arrows and the name between them.
    pub fn choose(&mut self, r: Rect, ids: [Id; 2], text: &str, off: Option<&str>) {
        let [x, y, w, h] = r;
        let side = h;
        self.square([x, y, side, h], ids[0], Sign::Left, false, off);
        self.square([x + w - side, y, side, h], ids[1], Sign::Right, false, off);
        let middle = [x + side + 4., y, w - 2. * side - 8., h];
        self.fill(middle, 0xe8060509);
        self.border(middle, 0xff5b5968);
        let ink = strong(16., if off.is_some() { OFF } else { IVORY }).center();
        self.say([middle[0] + 6., y, middle[2] - 12., h], text, ink);
    }
    /// The name of a setting with a quieter line, left of its switch.
    pub fn setting(&mut self, [x, y, w, h]: Rect, name: &str, about: &str) {
        if about.is_empty() {
            self.say([x, y, w, h], name, strong(16., IVORY));
        } else {
            self.say([x, y + h / 2. - 22., w, 22.], name, strong(16., IVORY));
            self.say([x, y + h / 2., w, 20.], about, plain(15., LABEL));
        }
    }
}
