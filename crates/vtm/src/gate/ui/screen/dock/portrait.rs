//! The portrait of the acting person with health, blood and states.
use super::{
    super::party::{number, time},
    Dock,
    lay::Spot,
};
use crate::gate::{
    Gate,
    ui::{
        look::{Item, Paint, hue::*, sign::Sign, strong},
        spot::Traits,
        tip::Tone,
        view::portrait::{ID, MARKS, mark, view},
    },
};

pub fn show(g: &Gate, p: &mut Paint<'_, '_>, dock: &Dock) {
    let v = view(g, &p.ui.screen);
    let Some(face) = v.face else { return };
    let [x, y, w, h] = dock.at(Spot::Portrait);
    let (mx, my) = (x + w / 2., y + h / 2.);
    // Outside the blood, inside the silver mount with the face.
    if let Some(b) = v.blood {
        let part = f32::from(b.now) / f32::from(b.most.max(1));
        p.ring([mx, my], w / 2., 5., part, 0xffd12a49);
    }
    let wide = w - 14.;
    p.face([mx, my], wide, ID, face, false, None);
    let inside = [mx - wide / 2., my - wide / 2., wide, wide];
    p.c.round_clip(mx, my, wide / 2. - 3.);
    p.veil(inside, 1. - v.veil());
    p.c.end_clip();
    let ink = strong(18., IVORY).center().dark();
    p.say([mx - 45., y + h - 38., 90., 22.], &v.count(), ink);
    if v.blood.is_some_and(|b| b.low) {
        // Little blood is also said by a drop, not by the ring alone.
        let at = [x + 2., y + h - 26., 22., 22.];
        p.c.sign(Sign::Blood, at, NIGHT);
        p.c.sign(Sign::Blood, [at[0] + 2., at[1] + 2., 18., 18.], RED);
        p.c.sign(Sign::BloodRim, [at[0] + 2., at[1] + 2., 18., 18.], IVORY);
    }

    // What works on the person, in one row above the head.
    let (side, step) = (22., 25.);
    let all = v.marks.len().min(MARKS);
    let from = mx - (step * all as f32 - (step - side)) / 2.;
    for (n, m) in v.marks.iter().take(all).enumerate() {
        let r = [from + step * n as f32, y - side - 5., side, side];
        let id = mark(n);
        if n + 1 == MARKS && v.marks.len() > MARKS {
            let feel = p.feel(id);
            p.put(r, id, Traits::TIP);
            p.thing(r, &Item::empty(None), feel);
            let more = format!("+{}", v.marks.len() - n);
            p.say(r, &more, strong(14., IVORY).center());
            continue;
        }
        let feel = p.feel(id);
        let spot = p.put(r, id, Traits::TIP);
        if !m.live {
            spot.off = Some("It waits.".into());
        }
        let look = Item::new(m.icon, Tone::Plain);
        p.faded(if m.live { 1. } else { 0.5 }, |p| p.thing(r, &look, feel));
        if m.rank > 0 {
            number(p, r, &m.rank.to_string(), m.lasts);
        }
        time(p, r, m.lasts);
    }
}
