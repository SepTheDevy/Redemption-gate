//! The enemies' own random numbers, apart from the combat dice.

/// Random choices never draw from [`Gate::die`]. A tactic that changes its
/// mind must not change the next attack roll. Zero stands for a save without
/// this stream and is never a running state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(super) struct Wits(u64);

impl Wits {
    /// A separate stream from the same seed. Older saves only hold the dice.
    pub fn from_dice(dice: u64) -> Self {
        let mut z = dice ^ 0x5749_5453_2041_4920;
        z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Self((z ^ (z >> 31)).max(1))
    }
    /// Keep a saved stream. A missing one starts over from the saved dice.
    pub fn or_dice(self, dice: u64) -> Self {
        if self.0 == 0 {
            Self::from_dice(dice)
        } else {
            self
        }
    }
    /// Xorshift64* by Vigna. The state is never zero and the high bits, the
    /// only ones that [`Self::under`] keeps, are the good ones.
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    /// Scale instead of a remainder. The bias is below n / 2^64.
    fn under(&mut self, n: u64) -> u64 {
        ((u128::from(self.next()) * u128::from(n)) >> 64) as u64
    }
    /// An index below `n`, each equally likely. Always one draw, even when
    /// there is only one answer. `n` must not be zero.
    pub fn index(&mut self, n: usize) -> usize {
        debug_assert_ne!(n, 0);
        self.under(n as u64) as usize
    }
    /// An index with a chance in proportion to its weight. One draw, or none
    /// and no answer when every weight is zero.
    pub fn pick(&mut self, weights: &[u32]) -> Option<usize> {
        let total: u64 = weights.iter().map(|&w| u64::from(w)).sum();
        if total == 0 {
            return None;
        }
        let mut left = self.under(total);
        weights.iter().position(|&w| {
            let here = left < u64::from(w);
            left = left.saturating_sub(w.into());
            here
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::Wits;

    fn draws(mut w: Wits, n: usize) -> Vec<usize> {
        (0..n).map(|_| w.index(1000)).collect()
    }

    #[test]
    fn the_stream_is_never_zero_and_repeats_for_the_same_seed() {
        for seed in (0..4000).chain([u64::MAX, u64::MAX - 1, 1 << 63]) {
            let mut w = Wits::from_dice(seed);
            assert_ne!(w, Wits::default(), "{seed}");
            assert_eq!(draws(w, 20), draws(Wits::from_dice(seed), 20));
            for _ in 0..50 {
                w.next();
                assert_ne!(w, Wits::default(), "{seed}");
            }
        }
        // The one seed whose mix is zero. Undo each step of `from_dice`.
        let mixed_to_zero = 0u64.wrapping_sub(0x9e37_79b9_7f4a_7c15) ^ 0x5749_5453_2041_4920;
        assert_eq!(Wits::from_dice(mixed_to_zero), Wits(1));
    }

    #[test]
    fn choices_and_combat_dice_do_not_touch_each_other() {
        let mut g = Gate::new(442, Campaign::default(), None);
        let mut plain = Gate::new(442, Campaign::default(), None);
        for n in 1..200 {
            let dice = g.rng;
            g.wits.index(n);
            g.wits.pick(&[1, 0, 5]);
            assert_eq!(g.rng, dice);
            let wits = g.wits;
            assert_eq!(g.die(), plain.die());
            assert_eq!(g.wits, wits);
        }
        assert_eq!(g.rng, plain.rng);
        assert_ne!(g.wits, plain.wits);
    }

    /// Every load starts from the last dice plus one, so neighbouring seeds
    /// are the normal case. Compare whole decisions, not only raw numbers.
    #[test]
    fn neighbouring_seeds_open_with_unrelated_choices() {
        const SEEDS: u64 = 6000;
        for draw in 0..4 {
            let at = |seed| draws(Wits::from_dice(seed), 4)[draw] as f64 / 1000. - 0.4995;
            let (mut own, mut next) = (0., 0.);
            let mut same = 0;
            for seed in 1..=SEEDS {
                let (a, b) = (at(seed), at(seed + 1));
                own += a * a;
                next += a * b;
                same += u32::from((a * 4.).floor() == (b * 4.).floor());
            }
            // Chance alone gives about 0.013 here.
            assert!((next / own).abs() < 0.06, "draw {draw} {}", next / own);
            let same = f64::from(same) / SEEDS as f64;
            assert!((0.21..0.29).contains(&same), "draw {draw} {same}");
        }
        // Nor may the opening choices follow the opening dice.
        let (mut own, mut dice) = (0., 0.);
        for seed in 1..=SEEDS {
            let mut g = Gate::new(seed * 719, Campaign::default(), None);
            let a = f64::from(g.die()) - 5.5;
            own += a * a;
            dice += a * (g.wits.index(10) as f64 - 4.5);
        }
        assert!((dice / own).abs() < 0.06, "{}", dice / own);
    }

    #[test]
    fn picks_follow_their_weights() {
        let mut w = Wits::from_dice(7);
        for n in [1, 2, 3, 7, 10] {
            let mut seen = vec![0; n];
            for _ in 0..n * 4000 {
                seen[w.index(n)] += 1;
            }
            assert!(seen.iter().all(|c| (3700..4300).contains(c)), "{seen:?}");
        }
        let weights = [0, 1, 3, 0, 6, 0];
        let mut seen = [0i32; 6];
        for _ in 0..40_000 {
            seen[w.pick(&weights).unwrap()] += 1;
        }
        assert_eq!((seen[0], seen[3], seen[5]), (0, 0, 0));
        for (n, wanted) in [(1, 4000), (2, 12_000), (4, 24_000)] {
            assert!((seen[n] - wanted).abs() < 400, "{seen:?}");
        }
        // Big weights must not wrap, and nothing to choose is not a draw.
        let mut half = 0;
        for _ in 0..4000 {
            half += w.pick(&[u32::MAX, u32::MAX]).unwrap();
        }
        assert!((1800..2200).contains(&half), "{half}");
        let before = w;
        assert_eq!(w.pick(&[0, 0]), None);
        assert_eq!(w.pick(&[]), None);
        assert_eq!(w, before);
        assert_eq!(w.pick(&[0, 9]), Some(1));
        assert_ne!(w, before);
    }
}
