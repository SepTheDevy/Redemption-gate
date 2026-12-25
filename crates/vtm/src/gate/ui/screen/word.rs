//! Short words over the world: whose turn it is, the round, what was saved.
use super::{
    super::{
        look::{Paint, hue::*, plain, strong, title},
        view::word::{refresh, view},
    },
    place::Place,
};
use crate::gate::Gate;

/// Never has a spot: the world below it stays free.
pub fn show(g: &Gate, p: &mut Paint<'_, '_>, at: Place) {
    refresh(g, &mut p.ui.screen.word, p.now);
    let Some(v) = view(&p.ui.screen.word, p.now, p.ui.motion.less) else {
        return;
    };
    let (word, by) = (v.word.clone(), v.by);
    let [wide, high] = at.units();
    p.faded(by, |p| {
        let ink = if word.small {
            strong(19., IVORY)
        } else {
            title(32., IVORY)
        };
        let ink = ink.center().dark();
        let need = p.wide(&word.title, ink).min(wide - 80.) + 160.;
        let x = (wide - need.min(wide)) / 2.;
        let ground = [x, 0., need.min(wide), if word.small { 36. } else { high }];
        let dark = [
            (0., 0x000a_080e),
            (0.3, 0xc00a_080e),
            (0.7, 0xc00a_080e),
            (1., 0x000a_080e),
        ];
        p.run(ground, &dark);
        let [x, y, w, h] = ground;
        let under = if word.under.is_empty() { 0. } else { 24. };
        p.say([x + 40., y + 2., w - 80., h - under - 4.], &word.title, ink);
        if under > 0. {
            let ink = plain(17., LABEL).center().dark();
            p.say(
                [x + 40., y + h - under - 4., w - 80., under],
                &word.under,
                ink,
            );
        }
    });
}
