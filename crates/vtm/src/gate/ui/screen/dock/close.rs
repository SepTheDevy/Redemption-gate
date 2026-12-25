//! The medallion that ends the turn and the small round button beside it.
use super::{Dock, lay::Spot};
use crate::gate::{
    Gate,
    canvas::Scope,
    ui::{
        look::{Paint, hue::*, sign::Sign, strong, stud::Stud, title},
        spot::{Reason, Traits},
        view::close::{ID, SIDE, view},
    },
};

/// Radius of the baked seal in its own units.
const SEAL: f32 = 55.5;

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, dock: &Dock) {
    if g.units.is_empty() {
        return;
    }
    let v = view(g, &p.ui.screen);
    let r = dock.at(Spot::End);
    let [x, y, w, h] = r;
    let (mx, my) = (x + w / 2., y + h / 2.);
    p.ring([mx, my], w / 2. + 2., 4.5, v.ring, SILVER);
    let feel = p.feel(ID);
    p.put(r, ID, Traits::TIP).off = v.off.clone().map(Reason::Owned);
    let free = v.off.is_none() && v.who.is_empty();
    let times = (w / 2. - 7.) / SEAL;
    let scope = Scope {
        unit: Some(p.c.unit() * times),
        ..Scope::default()
    };
    let down = if feel.sunk && free { p.one() } else { 0. };
    p.c.scoped(scope, |c| {
        let at = |v: f32| v / times - 0.5;
        c.medallion(at(mx), at(my + down), v.lit, free && feel.hot > 0.5);
    });
    let lower = !v.who.is_empty();
    let ink = title(17., if free { IVORY } else { LABEL }).center().dark();
    let line = my + if lower { 12. } else { 17. } + down;
    p.say([mx - 47., line, 94., 22.], v.word, ink);
    if lower {
        let ink = strong(14., RED).center().dark();
        p.say([mx - 41., line + 20., 82., 17.], v.who, ink);
    }
    if v.gem {
        p.c.stud(Stud::Action, [mx - 8., y - 9., 16., 16.]);
    }

    let [x, y, w, h] = dock.at(Spot::Side);
    if v.side.act.is_none() {
        return;
    }
    let sign = if v.side.fight { Sign::Fast } else { Sign::Step };
    let off = v.side.off.as_deref();
    p.round([x + w / 2., y + h / 2.], w, SIDE, sign, v.side.on, off);
    let ink = strong(15., if off.is_some() { LABEL } else { IVORY });
    let at = [x - 4., y + h + 2., w + 8., 18.];
    p.say(at, v.side.word, ink.center().dark());
}
