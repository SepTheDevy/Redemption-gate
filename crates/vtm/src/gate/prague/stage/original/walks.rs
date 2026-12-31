//! Everybody and everything a script has sent on its way.
//!
//! A script orders a walk, a turn or a moved lever and goes on when it hears of the arrival. No
//! walk may keep a scene waiting for ever, so each has a time by which it is over.
use super::*;

/// Slower than this nobody walks, whatever the script says.
const SLOWEST: f32 = 20.;

/// Somebody on the way to a mark. The script hears of the arrival.
pub(super) struct Walk {
    pub thing: i32,
    pub frame: i32,
    pub mode: Mode,
    /// Where a person walks to on foot. Things on rails know their own way.
    pub to: Option<[f32; 3]>,
    /// The walk is over by then, wherever the walker is stuck.
    pub left: i32,
}

impl Walk {
    pub fn rail(thing: i32, frame: i32, mode: Mode) -> Self {
        Self {
            thing,
            frame,
            mode,
            to: None,
            left: LONGEST as i32,
        }
    }

    /// A walk on foot. Corners make the way longer than the straight line.
    pub fn foot(thing: i32, from: [f32; 3], to: [f32; 3], speed: f32, mode: Mode) -> Self {
        let away = (0..3)
            .map(|i| (to[i] - from[i]).powi(2))
            .sum::<f32>()
            .sqrt();
        let ms = away / speed.abs().max(SLOWEST) * 1_600. + 1_500.;
        Self {
            thing,
            frame: 0,
            mode,
            to: Some(to),
            left: (ms as i32).min(LONGEST as i32),
        }
    }
}

impl Originals {
    /// Somebody of the running scene is still on the way.
    pub(super) fn walking(&self) -> bool {
        self.walks.iter().any(|w| w.mode == Mode::Scene)
    }

    /// The closing scene still has something to show. Who leaves after the camera has gone back
    /// to the game does so on the side.
    pub(super) fn closes(&self) -> bool {
        self.lingers() || self.asked.is_none() && !self.released && self.walking()
    }

    /// Whether the script is still showing what follows on this conversation.
    pub(in crate::gate) fn follows(&self, cue: Cue) -> bool {
        self.closing.as_ref().is_some_and(|c| c.cue == cue)
    }

    /// The scripts that want to hear of a thing, with the number they gave it, and the thing's
    /// own script. It stands at `index` in the level.
    fn listeners(&self, thing: i32, index: Option<usize>) -> Vec<(i32, i32)> {
        let mut heard: Vec<_> = (self.captures.iter())
            .filter(|((_, t), _)| *t == thing)
            .map(|((script, _), value)| (*script, *value))
            .collect();
        heard.sort_unstable();
        for (i, s) in self.cast.iter().enumerate() {
            let script = SCRIPT + i as i32;
            if Some(s.key) == index && heard.iter().all(|(s, _)| *s != script) {
                heard.push((script, 0));
            }
        }
        heard
    }
}

impl Gate {
    /// Tells the scripts who has arrived.
    pub(super) fn walks_end(&mut self, h: &Handle) {
        if self.story.originals.walks.is_empty() {
            return;
        }
        let things = hand::things(h);
        let hushed = self.story.originals.hushed;
        // Some keep treading on the spot they were sent to.
        let near = |w: &Walk| {
            w.to.is_some_and(|to| {
                let at = things.get_position(w.thing);
                (at[0] - to[0]).hypot(at[1] - to[1]) < 12.
            })
        };
        let (walks, there): (Vec<_>, Vec<_>) = std::mem::take(&mut self.story.originals.walks)
            .into_iter()
            .partition(|w| {
                // Everyday life has all the time in the world.
                let life = w.mode == Mode::Life;
                hushed && life || (life || w.left > 0) && things.is_moving(w.thing) && !near(w)
            });
        self.story.originals.walks = walks;
        for w in there {
            // The arrival of another may have sent this one on already.
            let own = &self.story.originals;
            if own.walks.iter().any(|n| n.thing == w.thing) {
                continue;
            }
            if let Some(to) = w.to.filter(|_| w.left <= 0) {
                things.stop(w.thing);
                things.set_position(w.thing, Some(&to));
            }
            let index = h.run(|r, _| r.index_of(w.thing)).flatten();
            for (script, value) in self.story.originals.listeners(w.thing, index) {
                self.tell_script(
                    h,
                    (script - SCRIPT) as usize,
                    w.mode,
                    ("arrived", "(III)V"),
                    &[Value::Int(w.thing), Value::Int(w.frame), Value::Int(value)],
                );
            }
            log::debug!("original: {} is there, frame {}", w.thing, w.frame);
            self.walker_stands(h, w.thing);
        }
    }

    /// Tells the scripts of a lever that somebody of the scene has moved it.
    pub(super) fn levers_move(&mut self, h: &Handle) {
        for (lever, who) in std::mem::take(&mut self.story.originals.pressed) {
            let index = h.run(|r, _| r.index_of(lever)).flatten();
            for (script, value) in self.story.originals.listeners(lever, index) {
                self.tell_script(
                    h,
                    (script - SCRIPT) as usize,
                    Mode::Scene,
                    ("clicked", "(III)V"),
                    &[Value::Int(lever), Value::Int(who), Value::Int(value)],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_walk_ends() {
        let far = Walk::foot(1, [0.; 3], [90_000., 0., 0.], 30., Mode::Scene);
        assert_eq!(far.left, LONGEST as i32);
        let near = Walk::foot(1, [0.; 3], [0., 300., 0.], 100., Mode::Scene);
        assert_eq!(near.left, 6_300);
        assert!(Walk::foot(1, [0.; 3], [10., 0., 0.], 0., Mode::Scene).left > 0);
    }
}
