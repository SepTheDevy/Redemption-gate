//! Numbers and words that rise over a figure: harm, a miss, a parry, healing,
//! blood and new states. They only look at what has happened. Nothing waits
//! for them.
use super::{
    super::{
        gesture::Ms,
        look::{Paint, hue::*, strong},
        spot::{Point, Unit},
    },
    *,
};

const STAYS: Ms = 900;
const FADES: Ms = 300;
/// How far one climbs, and from which part of the body.
const CLIMB: f32 = 40.;
const FROM: f32 = 0.86;
/// The signs of a figure begin this much above its head.
const SIGNS: f32 = 4.;
/// The size of a number and of a word.
const NUMBER: f32 = 30.;
const WORD: f32 = 21.;
/// More of them at once would only be noise.
const MOST: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gate) enum Tone {
    Harm,
    /// A strike that did nothing.
    Vain,
    Healed,
    Blood,
    State,
}
impl Tone {
    fn ink(self) -> u32 {
        match self {
            Self::Harm => 0xffff6a62,
            Self::Vain => IVORY,
            Self::Healed => MINT,
            Self::Blood => 0xffff8fa3,
            Self::State => AMBER,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct One {
    /// The figure it belongs to.
    who: i32,
    text: String,
    tone: Tone,
    since: Ms,
    /// To the side, so that it stands beside others and never on them.
    aside: f32,
    /// Where the figure stood on the screen at the start.
    start: Point,
}
impl One {
    fn size(&self) -> f32 {
        if self.tone == Tone::Harm || self.tone == Tone::Healed {
            NUMBER
        } else {
            WORD
        }
    }
    fn wide(&self) -> f32 {
        self.text.chars().count() as f32 * self.size() * 0.52 + 10.
    }
    fn risen(&self, now: Ms) -> f32 {
        let t = now.saturating_sub(self.since) as f32 / STAYS as f32;
        CLIMB * t.clamp(0., 1.)
    }
    /// Full strength at once, weaker in the last part.
    fn by(&self, now: Ms) -> f32 {
        let left = (self.since + STAYS).saturating_sub(now);
        (left as f32 / FADES as f32).min(1.)
    }
}

/// What was known about a figure in the last picture.
#[derive(Clone, Debug, PartialEq)]
struct Known {
    who: i32,
    wounds: u8,
    alive: bool,
    blood: Option<u8>,
    states: Vec<&'static str>,
}

#[derive(Default)]
pub struct Rise {
    list: Vec<One>,
    known: Vec<Known>,
    /// The place the figures belong to. Another one tells nothing new.
    place: u64,
    /// Words of strikes that did no harm, until the next picture.
    words: Vec<(i32, &'static str)>,
}
impl Rise {
    /// A strike ended with this word and took nothing away.
    pub(in crate::gate) fn say(&mut self, who: i32, word: &'static str) {
        if self.words.len() < MOST {
            self.words.push((who, word));
        }
    }
    /// The texts that are on their way at this moment.
    #[cfg(test)]
    pub fn texts(&self, now: Ms) -> Vec<&str> {
        (self.list.iter())
            .filter(|o| o.by(now) > 0.)
            .map(|o| o.text.as_str())
            .collect()
    }
    fn push(&mut self, who: i32, text: String, tone: Tone, start: Point, now: Ms) {
        let mut one = One {
            who,
            text,
            tone,
            since: now,
            aside: 0.,
            start,
        };
        let step = one.wide().max(40.) / 2.;
        let free = [0., 1., -1., 2., -2., 3., -3., 4., -4., 5., -5., 6., -6.]
            .into_iter()
            .map(|n| n * step)
            .find(|&aside| !self.list.iter().any(|o| meets(o, &one, aside, now)));
        one.aside = free.unwrap_or(0.);
        if self.list.len() >= MOST {
            self.list.remove(0);
        }
        self.list.push(one);
    }
}
/// Whether the new one would touch another that is still on its way.
fn meets(o: &One, new: &One, aside: f32, now: Ms) -> bool {
    let across = (o.start[0] + o.aside) - (new.start[0] + aside);
    let along = (o.start[1] - o.risen(now)) - new.start[1];
    o.by(now) > 0.
        && across.abs() < (o.wide() + new.wide()) / 2.
        && along.abs() < o.size().max(new.size()) * 1.05
}

impl Gate {
    fn known(&self, i: usize) -> Known {
        let u = &self.units[i];
        let vitality = match i {
            HERO => self.campaign.vitae(),
            _ if i < self.team() => {
                (self.campaign.party.others.get(i - 1)).and_then(|m| m.vitality)
            }
            _ => None,
        };
        let states = if self.phase == Phase::Explore {
            Vec::new()
        } else {
            self.plights(i).iter().map(|p| p.word).collect()
        };
        Known {
            who: u.id,
            wounds: u.f.wounds,
            alive: u.alive(),
            blood: vitality.map(|v| v.pool),
            states,
        }
    }
    /// Where words begin to rise, in units of the interface: high on the
    /// figure, and so low that they end below the signs over its head.
    fn chest(&self, i: usize, unit: Unit) -> Option<Point> {
        let u = &self.units[i];
        let old = self.layout().scale;
        let spot = |part: f32| {
            let mut at = u.at;
            at[2] += u.kind.height() * part;
            let (x, y) = self.hud.views.spot(at)?;
            Some(unit.design([x * old, y * old]))
        };
        Some(under(spot(FROM)?, spot(1.)?))
    }
    /// Looks once per picture for what has changed.
    pub(super) fn watch_harm(&mut self) {
        let now = self.ui.wire.now;
        let mut rise = std::mem::take(&mut self.hud.world.rise);
        rise.list.retain(|o| o.since + STAYS > now);
        let words = std::mem::take(&mut rise.words);
        let new: Vec<_> = (0..self.units.len()).map(|i| self.known(i)).collect();
        // Another place or a loaded game is nothing that has happened.
        let same = rise.place == self.map.serial;
        if !same {
            rise.list.clear();
        }
        if same && self.settings.taste.rising {
            for (i, k) in new.iter().enumerate() {
                let seen = i < self.team() || self.hud.views.visible.get(i) == Some(&true);
                // The dead are not in the list of what is seen any more.
                let old = rise.known.iter().find(|o| o.who == k.who).cloned();
                let fell = old.as_ref().is_some_and(|o| o.alive && !k.alive);
                let Some(at) = self.chest(i, self.ui.unit).filter(|_| seen || fell) else {
                    continue;
                };
                for &(_, w) in words.iter().filter(|w| w.0 == k.who) {
                    rise.push(k.who, w.into(), Tone::Vain, at, now);
                }
                for (text, tone) in old.iter().flat_map(|o| news(o, k)) {
                    rise.push(k.who, text, tone, at, now);
                }
            }
        }
        (rise.known, rise.place) = (new, self.map.serial);
        self.hud.world.rise = rise;
    }
}
fn under([x, y]: Point, [_, head]: Point) -> Point {
    [x, y.max(head - SIGNS + CLIMB + NUMBER / 2.)]
}
/// What is worth a word between two pictures of the same figure.
fn news(o: &Known, k: &Known) -> Vec<(String, Tone)> {
    let mut out = Vec::new();
    if k.wounds > o.wounds {
        out.push((format!("-{}", k.wounds - o.wounds), Tone::Harm));
    } else if k.wounds < o.wounds {
        out.push((format!("+{}", o.wounds - k.wounds), Tone::Healed));
    }
    if let (Some(a), Some(b)) = (o.blood, k.blood)
        && b > a
    {
        out.push((format!("+{} blood", b - a), Tone::Blood));
    }
    if !k.alive {
        if o.alive {
            out.push(("Down".into(), Tone::State));
        }
        return out;
    }
    let fresh = k.states.iter().filter(|s| !o.states.contains(s));
    out.extend(fresh.map(|s| ((*s).to_owned(), Tone::State)));
    out
}

/// Draws what is on its way. They are never clicked.
pub(in crate::gate) fn show(g: &Gate, p: &mut Paint<'_, '_>) {
    if g.hud.hidden || g.cinematic() {
        return;
    }
    let now = p.now;
    for o in &g.hud.world.rise.list {
        let by = o.by(now);
        let Some(i) = g.units.iter().position(|u| u.id == o.who) else {
            continue;
        };
        let Some([x, y]) = g.chest(i, p.ui.unit).filter(|_| by > 0.) else {
            continue;
        };
        // With less movement it stands still and only fades.
        let up = if p.ui.motion.less {
            CLIMB / 2.
        } else {
            o.risen(now)
        };
        p.float(
            [x + o.aside, y - up],
            &o.text,
            strong(o.size(), o.tone.ink()),
            by,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(x: f32, aside: f32, since: Ms) -> One {
        One {
            who: 1,
            text: "-3".into(),
            tone: Tone::Harm,
            since,
            aside,
            start: [x, 100.],
        }
    }

    #[test]
    fn neighbours_stand_beside_each_other() {
        let mut r = Rise::default();
        for n in 0..5 {
            r.push(n, "-3".into(), Tone::Harm, [100. + n as f32, 100.], 10);
        }
        for (n, a) in r.list.iter().enumerate() {
            for b in &r.list[..n] {
                assert!(!meets(b, a, a.aside, 10), "{a:?} {b:?}");
            }
        }
        // The first one stands over its figure.
        assert_eq!(r.list[0].aside, 0.);
        // Much later the place is free again.
        assert!(!meets(&one(100., 0., 0), &one(100., 0., 899), 0., 899));
    }

    #[test]
    fn it_rises_forty_and_is_gone_after_nine_tenths_of_a_second() {
        let o = one(0., 0., 100);
        assert_eq!((o.risen(100), o.by(100)), (0., 1.));
        assert_eq!((o.risen(1000), o.by(1000)), (CLIMB, 0.));
        assert_eq!(o.by(700), 1.);
        assert!((o.by(850) - 0.5).abs() < 0.01);
    }

    /// A rat is lower than a number climbs. Its number once covered the sign
    /// that stood over its head.
    #[test]
    fn a_number_ends_below_the_signs_over_the_head() {
        for chest in [100., 104., 130., 190.] {
            let head = 98.;
            let [_, from] = under([50., chest], [50., head]);
            let top = from - CLIMB - NUMBER / 2.;
            assert!(top >= head - tags::NOTCH, "{chest}: {top}");
            assert!(from >= chest);
        }
    }

    #[test]
    fn only_changes_are_told() {
        let old = Known {
            who: 3,
            wounds: 2,
            alive: true,
            blood: Some(4),
            states: vec!["Held"],
        };
        assert!(news(&old, &old).is_empty());
        let texts = |k: Known| -> Vec<String> { news(&old, &k).into_iter().map(|n| n.0).collect() };
        let k = Known {
            wounds: 5,
            blood: Some(3),
            states: vec!["Held", "Off balance"],
            ..old.clone()
        };
        assert_eq!(texts(k), ["-3", "Off balance"]);
        let k = Known {
            wounds: 0,
            blood: Some(6),
            states: vec![],
            ..old.clone()
        };
        assert_eq!(texts(k), ["+2", "+2 blood"]);
        let k = Known {
            wounds: 7,
            alive: false,
            states: vec!["Dazed"],
            ..old.clone()
        };
        assert_eq!(texts(k), ["-5", "Down"]);
    }
}
