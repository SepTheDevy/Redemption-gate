//! The shot that the makers of the game chose for a line. The planner takes it as a hint: it says who is seen first, how
//! close and from which height. The place of the lens and its way stay with the film camera.
use super::super::ThingId;
use super::shots::{Angle, Kind};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    pub who: ThingId,
    /// None where the scripts use their standard view. It says nothing about the line.
    pub kind: Option<Kind>,
    pub angle: Option<Angle>,
}

impl Wish {
    /// Reads the numbers of an original shot: what it shows, how high the lens stands and how far away. The first of the
    /// two people is always there.
    pub fn of(first: ThingId, second: Option<ThingId>, shot: [i32; 3]) -> Self {
        let [view, rise, step] = shot;
        let of_second = matches!(view, 1 | 5 | 7 | 9);
        let who = second.filter(|_| of_second).unwrap_or(first);
        let angle = match rise {
            0 | 1 => Some(Angle::Low),
            3 | 4 => Some(Angle::High),
            _ => None,
        };
        let standard = matches!(view, 6 | 7) && step == 2;
        let kind = match (view, step) {
            _ if standard && angle.is_none() => None,
            (1 | 3, _) => second.map(|_| Kind::Over),
            (2, 0 | 1) => second.map(|_| Kind::Two),
            (2, 4) => Some(Kind::Vista),
            (2, _) => Some(Kind::Wide),
            (_, 0) => Some(Kind::Face),
            (_, 1) => Some(Kind::Close),
            (_, 2) => Some(Kind::Medium),
            (_, 3) => Some(Kind::Full),
            _ => Some(Kind::Wide),
        };
        Wish { who, kind, angle }
    }

    /// It asks for something of its own and not only for a person.
    pub fn special(&self) -> bool {
        self.kind.is_some() || self.angle.is_some()
    }

    /// Everyone of the talk is in the picture, so it does not matter who of them it is made for.
    pub fn shared(&self) -> bool {
        matches!(self.kind, Some(Kind::Vista | Kind::Wide | Kind::Two))
    }

    /// How much better or worse a view fits because of the wish.
    pub(super) fn favour(&self, kind: Kind, angle: Angle) -> f32 {
        let size = match self.kind {
            None => 1.,
            Some(k) if k == kind => 3.,
            Some(k) => {
                let far = (k.half() / kind.half()).max(kind.half() / k.half());
                if far < 1.6 { 1.1 } else { 0.55 }
            }
        };
        let height = match self.angle {
            None => 1.,
            Some(a) if a == angle => 1.8,
            // A tilted lens looks up as well.
            Some(Angle::Low) if angle == Angle::Dutch => 1.2,
            Some(_) => 0.7,
        };
        size * height
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: ThingId = ThingId(4);
    const B: ThingId = ThingId(9);

    #[test]
    fn an_original_shot_says_who_is_seen_and_how() {
        let shot = |view, rise, step| {
            let w = Wish::of(A, Some(B), [view, rise, step]);
            (w.who, w.kind, w.angle)
        };
        assert_eq!(shot(6, 2, 2), (A, None, None));
        assert_eq!(shot(7, 2, 2), (B, None, None));
        assert_eq!(shot(6, 1, 2), (A, Some(Kind::Medium), Some(Angle::Low)));
        assert_eq!(shot(1, 2, 2), (B, Some(Kind::Over), None));
        assert_eq!(shot(3, 2, 3), (A, Some(Kind::Over), None));
        assert_eq!(shot(5, 2, 1), (B, Some(Kind::Close), None));
        assert_eq!(shot(8, 2, 0), (A, Some(Kind::Face), None));
        assert_eq!(shot(6, 3, 4), (A, Some(Kind::Wide), Some(Angle::High)));
        assert_eq!(shot(2, 2, 0), (A, Some(Kind::Two), None));
        assert_eq!(shot(2, 3, 4), (A, Some(Kind::Vista), Some(Angle::High)));
    }

    #[test]
    fn one_person_alone_has_nobody_at_the_shoulder() {
        for view in [1, 3] {
            assert_eq!(
                Wish::of(A, None, [view, 2, 2]),
                Wish {
                    who: A,
                    kind: None,
                    angle: None
                }
            );
        }
        assert_eq!(Wish::of(A, None, [7, 2, 1]).who, A);
        assert_eq!(Wish::of(A, None, [2, 2, 0]).kind, None);
    }

    #[test]
    fn the_wished_view_gains_and_a_very_different_one_loses() {
        let close = Wish {
            who: A,
            kind: Some(Kind::Close),
            angle: Some(Angle::Low),
        };
        let best = close.favour(Kind::Close, Angle::Low);
        for &k in Kind::ALL {
            for &a in Angle::ALL {
                assert!(close.favour(k, a) <= best);
            }
        }
        assert!(close.favour(Kind::Face, Angle::Low) > close.favour(Kind::Vista, Angle::Low));
        let any = Wish {
            who: A,
            kind: None,
            angle: None,
        };
        assert!(!any.special() && any.favour(Kind::Wide, Angle::High) == 1.);
    }
}
