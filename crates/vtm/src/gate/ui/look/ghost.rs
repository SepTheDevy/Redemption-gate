//! What is at the pointer during a drag, and everything that lies above the
//! rest of the picture.
use super::super::{
    carry::{Carry, Load, Verdict},
    flow::Game,
    spot::{Id, Rect, Traits},
    tip::Tone,
};
use super::{Paint, Say, faint, hue::*, inner, sign::Sign, strong, words::Digits};
use crate::gate::inventory::Slot;

const SIDE: f32 = 54.;

/// How a carried thing looks: up to three pictures and their number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::gate) struct Held {
    pub icons: [Option<(&'static str, Tone)>; 3],
    pub count: u32,
}

impl Paint<'_, '_> {
    /// Tooltip, menu, question and the carried thing: drawn last, above
    /// everything. `free` are the places a tooltip should not cover.
    pub fn overlay(&mut self, game: &dyn Game, free: &[Rect]) {
        let quiet = self.ui.menu.is_none() && self.ui.ask.is_none() && self.ui.carry.is_none();
        if quiet && let Some((mut tip, spot, by)) = self.ui.tip(self.now, game) {
            let _sheet = match self.beside_window(&mut tip, spot, free) {
                Some(window) => self.tip(&tip, window, &[], by),
                None => self.tip(&tip, self.ui.unit.design_rect(spot), free, by),
            };
            #[cfg(test)]
            (self.ui.wire.tip = Some(_sheet));
        }
        self.menu();
        self.ask();
        self.spots.on(Default::default());
        if let Some(carry) = self.ui.carry.take() {
            if !carry.load.own() {
                let held = game.held(carry.load, &self.ui.picked);
                self.carried(&carry, &held);
            }
            self.ui.carry = Some(carry);
        }
    }
    fn carried(&mut self, carry: &Carry, held: &Held) {
        let [x, y] = self.pointer();
        if let Some((id, verdict)) = &carry.over
            && *id != Id::World
            // An empty yes means that everything stays where it is.
            && !matches!(verdict, Verdict::Yes(t) if t.is_empty())
            && let Some(spot) = self.ui.spot(*id)
            // A portrait is also let go over things that have no place for it.
            && spot.traits.has(Traits::TAKES)
            && let rect = spot.rect
        {
            self.goal(
                self.ui.unit.design_rect(rect),
                matches!(verdict, Verdict::Yes(_)),
            );
        }
        let from = [x - SIDE / 2., y - SIDE / 2., SIDE, SIDE];
        if let Load::Face(who) = carry.load {
            self.shade(from, 6., 14., 0.7);
            self.fall(from, &[(0., 0xff211e29), (1., 0xff100e15)]);
            self.c.bust(who, from.map(|v| v.round() as i32), false);
            self.border(from, IVORY);
        }
        let all = held.icons.iter().flatten().count();
        for n in (0..held.icons.len()).rev() {
            let Some(icon) = held.icons[n] else {
                continue;
            };
            // The first one lies on top, the others fan out behind it.
            let by = n as f32 * 9.;
            let r = [from[0] + by, from[1] - by * 0.55, SIDE, SIDE];
            self.shade(r, 6., 14., 0.7);
            let item = super::Item::new(icon.0, icon.1);
            self.thing(r, &item, Default::default());
            if n == 0 {
                self.border(r, IVORY);
            }
        }
        if held.count > 1 {
            let text = Digits::new(held.count);
            let ink = strong(18., IVORY);
            let wide = (self.wide(&text, ink) + 16.).max(28.);
            let fan = all.saturating_sub(1) as f32 * 9.;
            let r = [
                from[0] + SIDE + fan - 14.,
                from[1] - fan * 0.55 - 14.,
                wide,
                28.,
            ];
            let (area, u) = (self.c.area(r), self.c.unit());
            let [a, b] = [0xffc22a47, 0xff6b1127];
            let f = self.c.frame();
            f.rounded_gradient(area, area[3] / 2., [a, a, b, b], 1.5 * u, IVORY);
            self.say([r[0], r[1], r[2], 27.], &text, ink.center());
        }
        let (say, text) = match &carry.over {
            Some((_, Verdict::Yes(t))) => (Say::Good, t.as_ref()),
            Some((_, Verdict::No(t))) => (Say::Bad, t.as_ref()),
            None => return,
        };
        if text.is_empty() {
            return;
        }
        let [w, h] = self.word_size(say, text, "", 420.);
        let [aw, ah] = self.c.room();
        // Below and to the left of the weapons stand the numbers that the
        // carried thing would change.
        let weapon = matches!(
            carry.over,
            Some((Id::Worn(_, Slot::Main | Slot::Off | Slot::Ranged), _))
        );
        let left = if weapon { x - SIDE / 2. } else { x - w / 2. };
        let at = [
            left.clamp(4., (aw - w - 4.).max(4.)),
            if y + SIDE / 2. + 12. + h < ah && !weapon {
                y + SIDE / 2. + 12.
            } else {
                y - SIDE / 2. - 24. - h
            },
        ];
        self.word(at, say, text, "");
    }
    /// The place under a carried thing: a lit frame, or a dark one with a cross.
    pub fn goal(&mut self, r: Rect, yes: bool) {
        if yes {
            self.glow(r, MINT, 0.85);
            self.around(r, 0., 3., MINT);
            self.border(r, MINT);
        } else {
            self.fill(r, 0xa0060508);
            self.dashes(inner(r, 1.), RED);
            let side = (r[2].min(r[3]) * 0.5).min(28.);
            let at = [
                r[0] + (r[2] - side) / 2.,
                r[1] + (r[3] - side) / 2.,
                side,
                side,
            ];
            self.c.sign(Sign::No, at, faint(RED, 0.95));
        }
    }
    /// A place that takes nothing of what is carried, darker, with the reason.
    pub fn closed(&mut self, r: Rect, why: &str) {
        self.fill(r, 0xbd060508);
        let [w, h] = self.word_size(Say::Bad, why, "", r[2] - 16.);
        let at = [r[0] + (r[2] - w) / 2., r[1] + (r[3] - h) / 2.];
        self.worded(at, w, Say::Bad, why, "");
    }
    /// A carried load of this kind is a thing for a cell.
    pub fn carries_items(&self) -> bool {
        matches!(
            self.ui.carry,
            Some(Carry {
                load: Load::Items(_),
                ..
            })
        )
    }
}
