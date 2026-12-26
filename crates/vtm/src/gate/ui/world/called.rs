//! What a blow at each part of a foe would do, while the place is chosen. The
//! pointer and the menu ask the same question, so all three tell one chance.
use super::*;

/// Everything the forecasts depend on.
#[derive(Clone, Copy, PartialEq)]
struct Of {
    foe: usize,
    mode: Delivery,
    by: bool,
    time: (Phase, u32, usize),
    at: [Pos; 2],
    left: f32,
    wounds: [u8; 2],
}
pub struct Called {
    of: Of,
    parts: Vec<Aim>,
}
impl Called {
    /// In the order of [`Location::ALL`]. A sweep over several foes has one.
    pub fn part(&self, n: usize) -> Option<&Aim> {
        self.parts.get(n)
    }
}

impl Gate {
    /// The world stands still while the place is chosen, so once is enough.
    pub(in crate::gate) fn weigh_called(&mut self, h: &Handle) {
        let aimed = match self.panel {
            Panel::Targeting(i, k, _) if self.new_screen() && i < self.units.len() => {
                k.aimed().map(|(mode, _, by)| (i, k, mode, by))
            }
            _ => None,
        };
        let Some((foe, k, mode, by)) = aimed else {
            self.hud.world.called = None;
            return;
        };
        let (own, victim) = (self.profile(HERO), self.profile(foe));
        let of = Of {
            foe,
            mode,
            by,
            time: (self.phase, self.round, self.turn),
            at: [self.hero().at, self.units[foe].at],
            left: self.remaining,
            wounds: [own.wounds, victim.wounds],
        };
        if (self.hud.world.called.as_ref()).is_some_and(|c| c.of == of) {
            return;
        }
        let parts = if k.spray() {
            vec![self.aim_strike(h, foe, k)]
        } else {
            (Location::ALL.into_iter())
                .map(|part| {
                    let by = by && part.armor_rating(victim) > 0;
                    self.aim_strike(h, foe, Attack::called(mode, part, by))
                })
                .collect()
        };
        self.hud.world.called = Some(Called { of, parts });
    }
}
