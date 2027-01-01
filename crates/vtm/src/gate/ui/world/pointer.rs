//! The short sign beside the pointer: the chance, what a usual hit does, the
//! walk, a warning, or in a few words why nothing happens. The plate at the
//! upper edge has the whole story. All of it comes from the one answer of the
//! world, never from a sum of its own.
use super::{
    super::{
        Ui,
        look::{Paint, hue::*, inner, plain, sign::Sign, strong},
        screen::{
            chain,
            place::{Part, Screen},
        },
        spot::{Point, Rect, Surface},
    },
    *,
};

/// From the pointer to the sign, below the hand of the arrow.
const AWAY: Point = [30., 14.];
const LINE: f32 = 23.;
const BIG: f32 = 40.;
const EDGE: f32 = 13.;
const WIDEST: f32 = 300.;
/// How much it matters to cover a part of the screen and the signs over a head.
const PART: f32 = 12.;
const TAG: f32 = 2.;
/// More warnings than this nobody reads beside a pointer.
const WARNINGS: usize = 3;

/// The words of the sign, ready to be drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::gate) struct Said {
    pub chance: Option<u8>,
    pub rows: Vec<(String, Ink)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Ink {
    Plain,
    Quiet,
    Warning,
    No,
}
impl Ink {
    fn color(self) -> u32 {
        match self {
            Self::Plain => IVORY,
            Self::Quiet => SILVER,
            Self::Warning => AMBER,
            Self::No => RED,
        }
    }
    /// Colour is never the only sign.
    fn sign(self) -> Option<Sign> {
        match self {
            Self::Warning => Some(Sign::Warn),
            Self::No => Some(Sign::No),
            _ => None,
        }
    }
}

impl Gate {
    fn aiming(&self) -> bool {
        self.armed.is_some() || self.hud.world.power.is_some()
    }
    /// What the sign says. None where the picture of the pointer is enough.
    pub(in crate::gate) fn pointer_words(&self, ui: &Ui) -> Option<Said> {
        if let Some(why) = self.refused(ui) {
            return Some(Said {
                rows: vec![(self.brief(why), Ink::No)],
                ..Said::default()
            });
        }
        let aim = self.hud.world.aim.as_deref()?;
        let calm = matches!(self.phase, Phase::Explore | Phase::Player);
        let walking = self.walk.as_ref().is_some_and(|w| w.who == HERO);
        if !calm || walking || self.queue.waiting() {
            return None;
        }
        // The mouse rests, a key has chosen somebody else.
        if self.by_key().is_some_and(|i| aim.on != Target::Foe(i)) {
            return None;
        }
        let mut said = Said::default();
        let fight = self.phase == Phase::Player;
        if let Some(why) = aim.reason() {
            // The crossed hand says enough until somebody presses there. In a
            // fight a foe, a thing or a friend tells at once what is wrong.
            if !fight || matches!(aim.on, Target::Nothing | Target::Ground(_)) && !self.aiming() {
                return None;
            }
            said.rows.push((self.brief(why), Ink::No));
            return Some(said);
        }
        let struck = matches!(aim.deed, Deed::Strike(_) | Deed::Power(_));
        said.chance = (aim.chance.filter(|_| struck)).map(crate::gate::figures::hundredths);
        let mut add = |text: String, ink| {
            if !text.is_empty() {
                said.rows.push((text, ink));
            }
        };
        match aim.deed {
            // The plate already names the friend, and the outline says the rest.
            Deed::Strike(_) | Deed::Power(_) | Deed::Climb => {
                add(self.deed_name(aim), Ink::Plain);
            }
            // An open walk without a fight is said by the pointer alone.
            Deed::Walk if fight || self.hud.cones || aim.toward.is_some() => {
                add(self.deed_name(aim), Ink::Plain);
                if fight
                    && let Target::Ground(to) = aim.on
                    && let Some(walk) = &aim.walk
                    && let Some(effect) = self.ward_step(to, walk.stand)
                {
                    add(effect.into(), Ink::Plain);
                }
            }
            _ => {}
        }
        if let Some((n, dice)) = aim.link {
            add(format!("Move {n} of this turn, {dice} dice"), Ink::Quiet);
        }
        if let Some(harm) = aim.harm.filter(|_| struck) {
            add(format!("About {} damage", harm.usual), Ink::Quiet);
        }
        if let Some(way) = aim.walk.as_ref().filter(|w| w.metres > 0.05) {
            if struck {
                add(format!("Walks {:.1} m first", way.within), Ink::Quiet);
            } else if aim.deed == Deed::Climb {
                add(way.text(), Ink::Quiet);
            }
        }
        if aim.deed == Deed::Climb && fight && aim.cost.action {
            add("Takes your action".into(), Ink::Quiet);
        }
        for text in aim.warn.iter().take(WARNINGS) {
            add(text.clone(), Ink::Warning);
        }
        (said.chance.is_some() || !said.rows.is_empty()).then_some(said)
    }
}

/// Whether the pointer is in the world and free to speak.
fn free(g: &Gate, p: &Paint<'_, '_>) -> bool {
    let busy = p.ui.menu.is_some() || p.ui.ask.is_some() || p.ui.carry.is_some();
    !busy && p.ui.hit(p.ui.gesture.at).on == Surface::World && g.panel == Panel::World
}
/// Whether the sign speaks of this figure now. The panel at the upper edge
/// then says only the rest.
pub(in crate::gate) fn tells(g: &Gate, p: &Paint<'_, '_>, i: usize) -> bool {
    let on = g.hud.world.aim.as_deref().map(|a| a.on);
    on == Some(Target::Foe(i)) && free(g, p) && g.pointer_words(p.ui).is_some()
}

/// Draws it where it covers neither the figure nor a part of the screen.
pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>, screen: &Screen) {
    let at = p.ui.gesture.at;
    if !free(g, p) {
        return;
    }
    let Some(said) = g.pointer_words(p.ui) else {
        return;
    };
    let unit = p.ui.unit;
    let pixels = g.layout().pixels;
    let [w, h] = unit.design([pixels.0 as f32, pixels.1 as f32]);
    let room = [6., 6., w - 12., h - 12.];
    let mut taken = parts(g, |r| unit.design_rect(r), screen);
    taken.extend(p.ui.screen.tags.iter().map(|&r| (r, TAG)));
    let figure = g.hud.world.aim.as_deref().and_then(|a| match a.on {
        Target::Foe(i) | Target::Friend(i) => outline(g, p, i),
        _ => None,
    });
    let rows = wrapped(p, &said);
    let size = measure(p, &said, &rows);
    let r = beside(unit.design(at), size, figure, &taken, room);
    draw(p, r, &said, &rows);
}

/// What stands on the screen now and should stay free.
fn parts(g: &Gate, unit: impl Fn(Rect) -> Rect, screen: &Screen) -> Vec<(Rect, f32)> {
    let there = |part: &Part| match part {
        Part::Word => false,
        // While the world listens the box holds at most the strip of the moves.
        Part::Choice => g.hud.world.chain.is_some(),
        _ => g.fills(*part),
    };
    let rect = |part| {
        let at = screen.at(part);
        let [x, y, w, h] = at.rect;
        let high = match part {
            Part::Choice => chain::HIGH * at.unit,
            _ => h,
        };
        (unit([x, y + h - high, w, high]), PART)
    };
    Part::ALL.into_iter().filter(there).map(rect).collect()
}

/// The box around a figure on the screen.
fn outline(g: &Gate, p: &Paint<'_, '_>, i: usize) -> Option<Rect> {
    let u = g.units.get(i)?;
    let mut top = u.at;
    top[2] += u.kind.height();
    let ([ax, ay], [bx, by]) = (g.on_screen(p, u.at)?, g.on_screen(p, top)?);
    let half = (ay - by).abs() * 0.24 + 10.;
    let (x, y) = (ax.min(bx) - half, ay.min(by));
    Some([x, y, (ax - bx).abs() + 2. * half, (ay - by).abs()])
}

/// The rows with long ones on two lines.
fn wrapped(p: &Paint<'_, '_>, said: &Said) -> Vec<(String, Ink, bool)> {
    let mut out = Vec::new();
    for (text, ink) in &said.rows {
        let more = if ink.sign().is_some() { 20. } else { 0. };
        let mut line = String::new();
        let mut first = true;
        for word in text.split(' ') {
            let longer = format!("{line}{}{word}", if line.is_empty() { "" } else { " " });
            if !line.is_empty() && p.wide(&longer, row(*ink)) + more > WIDEST - 2. * EDGE {
                out.push((std::mem::replace(&mut line, word.into()), *ink, first));
                first = false;
            } else {
                line = longer;
            }
        }
        out.push((line, *ink, first));
    }
    out
}
fn row(ink: Ink) -> super::super::look::Ink {
    match ink {
        Ink::Quiet => plain(17., ink.color()),
        _ => strong(17., ink.color()),
    }
}
fn number(said: &Said) -> Option<String> {
    said.chance.map(|c| format!("{c}%"))
}
fn measure(p: &Paint<'_, '_>, said: &Said, rows: &[(String, Ink, bool)]) -> [f32; 2] {
    let line = LINE * p.c.text_size().max(1.);
    let big = number(said).map_or(0., |n| {
        p.wide(&n, strong(31., IVORY)) + 10. + p.wide("to hit", plain(17., SILVER))
    });
    let long = rows.iter().fold(big, |w, (text, ink, _)| {
        let sign = if ink.sign().is_some() { 20. } else { 0. };
        w.max(p.wide(text, row(*ink)) + sign)
    });
    let high = if big > 0. { BIG } else { 0. } + rows.len() as f32 * line;
    [long + 2. * EDGE + 1., high + 14.]
}

/// Right below the pointer, else on the side where nothing is covered.
fn beside(
    at: Point,
    size: [f32; 2],
    figure: Option<Rect>,
    taken: &[(Rect, f32)],
    room: Rect,
) -> Rect {
    let ([x, y], [w, h]) = (at, size);
    let (right, left) = (x + AWAY[0], x - AWAY[0] + 8. - w);
    let (low, high) = (y + AWAY[1], y - AWAY[1] - h);
    let mut places = vec![[right, low], [left, low], [right, high], [left, high]];
    if let Some([fx, fy, fw, fh]) = figure {
        let mid = y - h / 2.;
        places.extend([[fx + fw + 8., mid], [fx - 8. - w, mid]]);
        places.extend([[x - w / 2., fy + fh + 8.], [x - w / 2., fy - 8. - h]]);
    }
    // Beside or above what is in the way, no further than it must.
    for &([tx, ty, tw, th], _) in taken {
        if tx < right + w && left < tx + tw && ty < low + h && high < ty + th {
            places.extend([right, left].map(|x| [x, ty - 6. - h]));
            places.extend([right, left].map(|x| [x, ty + th + 6.]));
            places.extend([[tx + tw + 6., low], [tx - 6. - w, low]]);
        }
    }
    let shared = |a: Rect, b: Rect| {
        let across = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
        let along = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
        across.max(0.) * along.max(0.)
    };
    let mut best = (f32::MAX, [right, low, w, h]);
    for [x, y] in places {
        let r = tags::kept([x, y, w, h], room);
        // The figure and the pointer itself matter most.
        let hand = [at[0] - 2., at[1] - 2., 22., 26.];
        let over = figure.map_or(0., |f| shared(r, f)) * 4.
            + shared(r, hand) * 20.
            + (taken.iter())
                .map(|&(t, by)| shared(r, t) * by)
                .sum::<f32>();
        if over + 0.5 < best.0 {
            best = (over, r);
        }
    }
    best.1
}

fn draw(p: &mut Paint<'_, '_>, r: Rect, said: &Said, rows: &[(String, Ink, bool)]) {
    p.panel(r);
    let [x, mut y, w, _] = inner(r, 0.);
    y += 6.;
    if let Some(n) = number(said) {
        let to = p.say([x + EDGE, y, w - 2. * EDGE, BIG], &n, strong(31., IVORY));
        let quiet = plain(17., SILVER);
        p.say(
            [to + 8., y + 5., x + w - to - 8., BIG - 5.],
            "to hit",
            quiet,
        );
        y += BIG;
    }
    let line = LINE * p.c.text_size().max(1.);
    for (text, ink, first) in rows {
        let mut from = x + EDGE;
        if let Some(sign) = ink.sign() {
            if *first {
                p.c.sign(sign, [from, y + (line - 15.) / 2., 15., 15.], ink.color());
            }
            from += 20.;
        }
        p.say([from, y, x + w - from, line], text, row(*ink));
        y += line;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Rect = [6., 6., 1908., 1068.];
    const SIZE: [f32; 2] = [200., 120.];

    fn apart(a: Rect, b: Rect) -> bool {
        a[0] >= b[0] + b[2] || b[0] >= a[0] + a[2] || a[1] >= b[1] + b[3] || b[1] >= a[1] + a[3]
    }

    #[test]
    fn it_never_leaves_the_picture_and_never_covers_the_figure() {
        for x in (10..1910).step_by(95) {
            for y in (20..1070).step_by(75) {
                let at = [x as f32, y as f32];
                // The pointer is somewhere on the figure.
                let figure = [at[0] - 40., at[1] - 90., 90., 180.];
                let r = beside(at, SIZE, Some(figure), &[], ROOM);
                assert!(apart(r, figure), "{at:?}: {r:?}");
                assert!(r[0] >= 6. && r[1] >= 6., "{at:?}");
                assert!(r[0] + r[2] <= 1914. && r[1] + r[3] <= 1074., "{at:?}");
            }
        }
    }

    #[test]
    fn it_stands_right_below_the_pointer_and_flips() {
        assert_eq!(
            beside([500., 500.], SIZE, None, &[], ROOM)[..2],
            [530., 514.]
        );
        let r = beside([1880., 1040.], SIZE, None, &[], ROOM);
        assert!(r[0] + r[2] < 1880. && r[1] + r[3] <= 1074.);
        // A part of the screen is left free.
        let bar = [400., 560., 900., 300.];
        let r = beside([500., 500.], SIZE, None, &[(bar, PART)], ROOM);
        assert!(apart(r, bar));
    }

    /// A question nobody asks leaves its place to the signs.
    #[test]
    fn an_empty_place_is_free() {
        use crate::gate::ui::check::stage;
        let window = stage::WINDOWS.iter().find(|w| w.0 == "world fight");
        let mut g = stage::open(window.unwrap().1, (1920, 1080), stage::Fill::Plain).0;
        let screen = g.arranged((1920, 1080));
        let choice = screen.at(Part::Choice).rect;
        let above = [choice[0], choice[1], choice[2], 100.];
        let low = [choice[0], choice[1] + choice[3] - 60., choice[2], 50.];
        let meets = |g: &Gate, r| parts(g, |r| r, &screen).iter().any(|p| !apart(p.0, r));
        assert!(!meets(&g, above) && !meets(&g, low));
        g.hud.world.chain = Some(Default::default());
        assert!(!meets(&g, above) && meets(&g, low));
    }

    #[test]
    fn it_leaves_the_bar_and_the_signs_of_others_free() {
        // A foe stands low: its feet are behind the bar.
        let bar = [310., 846., 1300., 234.];
        let figure = [900., 700., 90., 190.];
        // Another one stands right beside it with its signs.
        let tag = [1010., 690., 90., 28.];
        for x in (905..985).step_by(10) {
            for y in (705..840).step_by(15) {
                let at = [x as f32, y as f32];
                let taken = [(bar, PART), (tag, TAG)];
                let r = beside(at, SIZE, Some(figure), &taken, ROOM);
                assert!(apart(r, bar), "{at:?}: {r:?}");
                assert!(apart(r, figure), "{at:?}: {r:?}");
                assert!(apart(r, tag), "{at:?}: {r:?}");
            }
        }
    }
}
