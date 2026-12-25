//! The weapon block: the two places and the four small buttons below them.
use super::{Dock, lay::Spot};
use crate::gate::{
    Gate,
    ui::{
        look::{Digits, Item, Paint, hue::*, inner, sign::Sign, strong},
        spot::{Id, Reason, Traits},
        tip::Tone,
        view::arms::{CHANGE, GUARD, Hand, Knob, MELEE, OFF, RANGED, SHEATHE, Shield, view},
    },
};

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, dock: &Dock) {
    if g.units.is_empty() {
        return;
    }
    let v = view(g, &p.ui.screen);
    p.panel(dock.inside(dock.group.arms()));
    place(p, dock, 0, MELEE, &v.melee, Sign::Blade);
    place(p, dock, 1, RANGED, &v.ranged, Sign::Bow);
    knob(p, dock, 0, CHANGE, Sign::Swap, &v.change);
    knob(p, dock, 1, SHEATHE, Sign::Sheath, &v.sheathe);
    knob(p, dock, 2, OFF, Sign::Hand, &v.off);
    let guard = Knob {
        on: v.guard.state == Shield::Auto,
        key: v.guard.key,
        ..Knob::default()
    };
    let sign = match v.guard.state {
        Shield::Never => Sign::No,
        _ => Sign::Shield,
    };
    knob(p, dock, 3, GUARD, sign, &guard);
}

fn place(p: &mut Paint<'_, '_>, dock: &Dock, n: u8, id: Id, h: &Hand, shape: Sign) {
    let r = dock.at(Spot::Weapon(n));
    let feel = p.feel(id);
    let traits = Traits::TIP | Traits::TAKES | Traits::MENU;
    p.put(r, id, traits).off = h.off.clone().map(Reason::Owned);
    let look = match h.icon {
        Some(icon) => Item::new(icon, Tone::Plain),
        None => Item::empty(Some(shape)),
    };
    // In the hand but not possible now stays readable, the reason is in the tooltip.
    p.faded(if h.off.is_some() { 0.6 } else { 1. }, |p| {
        p.thing(r, &look, feel);
    });
    if h.held {
        let one = p.one();
        p.border(r, IVORY);
        p.border(inner(r, one), if h.armed { IVORY } else { 0xffd12a49 });
        p.border(inner(r, 2. * one), 0xffd12a49);
    }
    if let Some(n) = h.shots {
        let ink = strong(15., if n == 0 { RED } else { IVORY });
        let at = [r[0] + 2., r[1] + r[3] - 20., r[2] - 5., 18.];
        p.say(at, &Digits::new(n.into()), ink.right().dark());
    }
}

fn knob(p: &mut Paint<'_, '_>, dock: &Dock, n: u8, id: Id, sign: Sign, k: &Knob) {
    let [x, y, w, h] = dock.at(Spot::Arm(n));
    p.round(
        [x + w / 2., y + h / 2.],
        w,
        id,
        sign,
        k.on,
        k.off.as_deref(),
    );
    // The buttons stand closer than a hand hits: each gets its share up to the next.
    if let Some(s) = p.spots.list.last_mut().filter(|s| s.id == id) {
        let [left, top, wide, high] = s.rect;
        let share = (wide * 24. / 30.).min(wide);
        // The shield answers the right button with the page of defenses.
        if id == GUARD {
            s.traits = s.traits | Traits::MENU;
        }
        s.rect = [left + (wide - share) / 2., top, share, high];
    }
    let ink = strong(14., if k.off.is_some() { OFF_KEY } else { IVORY });
    if !k.key.is_empty() && p.wide(&k.key, ink) <= w + 2. {
        p.say([x - 1., y + h + 3., w + 2., 16.], &k.key, ink.center());
    }
}
const OFF_KEY: u32 = crate::gate::ui::look::hue::OFF;
