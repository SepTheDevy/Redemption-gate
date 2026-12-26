//! The dots of a line, told apart by shape as well as by colour.
use super::{book::Pips, *};
use crate::gate::ui::look::{
    hue::{AMBER, NIGHT, RED},
    stud::Stud,
};

const SIDE: f32 = 11.5;
const STEP: f32 = 14.5;

pub(super) fn width(pips: Pips) -> f32 {
    f32::from(pips.shown().max(5)) * STEP - (STEP - SIDE)
}

/// Round dots of his own, diamonds from blood and gear, an amber ring half
/// filled for the marked one, a struck red ring for a lost one.
pub(super) fn draw(p: &mut Paint<'_, '_>, [x, middle]: [f32; 2], pips: Pips) {
    let most = pips.shown().max(5);
    for n in 0..most {
        let r = [x + f32::from(n) * STEP, middle - SIDE / 2., SIDE, SIDE];
        let at = [r[0] + SIDE / 2., middle];
        let more = pips.own + pips.more;
        let marked = more + pips.chosen;
        if n < pips.own {
            p.c.stud(Stud::Dot, r);
        } else if n < more {
            // A diamond, as the legend says, so that colour is not the only sign.
            let wide = SIDE + 2.5;
            p.c.stud(
                Stud::Action,
                [at[0] - wide / 2., middle - wide / 2., wide, wide],
            );
        } else if n < marked {
            chosen(p, at);
        } else if n < marked + pips.lost {
            lost(p, at);
        } else {
            p.c.stud(Stud::DotGone, r);
        }
    }
}

fn chosen(p: &mut Paint<'_, '_>, at: [f32; 2]) {
    let u = p.c.unit();
    let at = p.c.at(at[0], at[1]);
    let hair = p.c.hair();
    let f = p.c.frame();
    f.ring(at, SIDE / 2. * u + hair, 2. * u + 2. * hair, NIGHT);
    f.arc(at, SIDE / 2. * u, 2. * u, 0., std::f32::consts::TAU, AMBER);
    let half = std::f32::consts::PI;
    f.arc(at, 2.5 * u, 5. * u, half / 2., half * 1.5, AMBER);
}

fn lost(p: &mut Paint<'_, '_>, at: [f32; 2]) {
    let u = p.c.unit();
    let [cx, cy] = at;
    let centre = p.c.at(cx, cy);
    let f = p.c.frame();
    f.arc(
        centre,
        SIDE / 2. * u,
        1.6 * u,
        0.,
        std::f32::consts::TAU,
        RED,
    );
    for n in -3..=3 {
        let n = n as f32 * 1.4;
        p.fill([cx + n - 0.9, cy - n - 0.9, 1.8, 1.8], RED);
    }
}
