//! Motion in real time. Everything is a function of "since when" and "now".
use super::{gesture::Ms, spot::Id};

pub const OPEN: Ms = 140;
pub const CLOSE: Ms = 100;
pub const HOVER: Ms = 80;
pub const TIP: Ms = 60;
pub const SCROLL: Ms = 90;
pub const BANNER: Ms = 100;
/// The length of one picture. What begins has come so far by the time it is
/// drawn first, or the first picture after a key would show nothing of it.
const FIRST: Ms = 16;
pub fn begun(now: Ms) -> Ms {
    now.saturating_sub(FIRST)
}
/// How far a window rises while it opens, in design pixels.
pub const RISE: f32 = 24.;

/// 0 at the start, 1 when `span` has passed. A span of 0 is over at once.
pub fn part(since: Ms, now: Ms, span: Ms) -> f32 {
    if span == 0 {
        return 1.;
    }
    (now.saturating_sub(since) as f32 / span as f32).min(1.)
}
/// Fast at first, soft at the end.
pub fn soft(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The setting "Less movement" makes every span 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motion {
    pub less: bool,
}
impl Motion {
    pub fn span(self, ms: Ms) -> Ms {
        if self.less { 0 } else { ms }
    }
}

/// How strongly a spot glows under the pointer. The one that was left fades out
/// while the next one fades in.
#[derive(Clone, Debug, Default)]
pub struct Glow {
    list: Vec<Light>,
}
#[derive(Clone, Copy, Debug)]
struct Light {
    id: Id,
    from: f32,
    to: f32,
    since: Ms,
}
impl Light {
    fn at(&self, now: Ms, span: Ms) -> f32 {
        mix(self.from, self.to, part(self.since, now, span))
    }
}
impl Glow {
    pub fn set(&mut self, hot: Option<Id>, now: Ms, motion: Motion) {
        let span = motion.span(HOVER);
        for l in &mut self.list {
            let to = f32::from(hot == Some(l.id));
            if to != l.to {
                *l = Light {
                    from: l.at(now, span),
                    to,
                    since: begun(now),
                    ..*l
                };
            }
        }
        if let Some(id) = hot
            && !self.list.iter().any(|l| l.id == id)
        {
            self.list.push(Light {
                id,
                from: 0.,
                to: 1.,
                since: begun(now),
            });
        }
        self.list.retain(|l| l.to > 0. || l.at(now, span) > 0.);
    }
    pub fn of(&self, id: Id, now: Ms, motion: Motion) -> f32 {
        self.list
            .iter()
            .find(|l| l.id == id)
            .map_or(0., |l| l.at(now, motion.span(HOVER)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_run_in_real_time_and_less_movement_ends_them_at_once() {
        assert_eq!(part(1000, 1000, OPEN), 0.);
        assert_eq!(part(1000, 1070, OPEN), 0.5);
        assert_eq!(part(1000, 9000, OPEN), 1.);
        assert_eq!(part(1000, 900, OPEN), 0., "never before the start");
        assert_eq!(part(1000, 1000, Motion { less: true }.span(OPEN)), 1.);
        assert_eq!((soft(0.), soft(1.)), (0., 1.));
        assert!(soft(0.5) > 0.5);
    }

    #[test]
    fn the_glow_moves_from_one_spot_to_the_next() {
        let (a, b, m) = (Id::Bar(1), Id::Bar(2), Motion::default());
        let mut g = Glow::default();
        g.set(Some(a), 0, m);
        assert_eq!(g.of(a, 40, m), 0.5);
        g.set(Some(b), 40, m);
        assert_eq!((g.of(a, 64, m), g.of(b, 64, m)), (0.25, 0.5));
        g.set(Some(b), 200, m);
        assert_eq!((g.of(a, 200, m), g.of(b, 200, m)), (0., 1.));
        assert_eq!(g.list.len(), 1, "nothing is kept for good");
    }
}
