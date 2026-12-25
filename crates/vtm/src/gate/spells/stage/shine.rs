//! The light of the casts that play: a glow at the hand, a light that travels with the bolt and
//! a burst where it strikes, each at the moment its particles are there too. Dark magic gives a
//! veil instead. How each of them looks stands in `scene3d/atmosphere/magic.rs`.
use super::*;
use crate::{
    gate::blade::Sweep,
    scene3d::atmosphere::magic::{Magic, Manner, Nature, Source},
};
use render::world3d::gentle::{Flashes, Glare};
use vtm_game::camera::OverlayQuad;

/// When a bolt leaves the hand, and how long it flies, in milliseconds.
const BOLT: [f32; 2] = [54., 390.];
const BLOOD: [f32; 2] = [67., 430.];

/// Whatever still shines when the particles are gone dies away with them.
const EBB: f32 = 240.;

/// Whoever is struck must be seen, so little of the glow hangs in the air around him.
const AROUND_A_FOE: f32 = 0.22;
const AROUND_THE_CASTER: f32 = 0.7;

/// The light of a fireball runs this many milliseconds ahead of it. It needs a few frames to
/// swell, because the upscaler keeps dark blocks of the frame before when a street turns bright
/// all at once.
const AHEAD: f32 = 80.;

/// Light inside a body would light nobody, so it hangs a little before the chest.
const BEFORE: f32 = 36.;
const ABOVE: f32 = 12.;
const CHEST: f32 = 62.;
/// Dark and cold magic comes out of the ground.
const LOW: f32 = 30.;

pub(in crate::gate::spells) fn before(body: Pos, towards: Pos) -> Pos {
    let [x, y] = [towards[0] - body[0], towards[1] - body[1]];
    let far = x.hypot(y).max(1.);
    let step = BEFORE.min(far * 0.45) / far;
    [body[0] + x * step, body[1] + y * step, body[2] + ABOVE]
}
fn from_below(nature: Nature) -> bool {
    matches!(nature, Nature::Shadow | Nature::Hiding | Nature::Death)
}

/// Where a cast and whoever sees it stand.
#[derive(Clone, Copy)]
struct Places {
    from: Pos,
    goal: Pos,
    eye: Pos,
}

impl Cast {
    /// When the magic arrives, in milliseconds after the gesture began.
    fn strikes(&self) -> f32 {
        match self.sign.style().shape {
            _ if self.sign == Sign::Hordes => 0.,
            Shape::Fire => 441.,
            Shape::Gaze => 298.,
            Shape::Drain => 20.,
            _ => 151.,
        }
    }

    /// Every place where this cast shines or darkens at the moment `now`.
    fn sources(&self, now: u64, at: Places, out: &mut Vec<Source>) {
        let age = (now - self.start) as f32;
        let nature = self.sign.nature();
        let style = self.sign.style();
        let tone = channels(style.tone);
        let peak = tone.iter().copied().fold(1., f32::max);
        let chest = height(at.from, CHEST);
        let own = Source {
            power: ((END as f32 - age) / EBB).clamp(0., 1.),
            haze: AROUND_THE_CASTER,
            tone: tone.map(|c| (c / peak).powi(2)),
            seed: (self.start % 997) as f32 * 0.13 + self.who as f32,
            ..Source::new(nature, before(chest, at.eye), age)
        };
        if !self.worked {
            // It collapses on the caster within a moment.
            out.push(Source {
                nature: Nature::Mind,
                age: age * 2.6,
                power: 0.3 * own.power,
                reach: 0.6,
                ..own
            });
            return;
        }
        if self.recipient {
            out.push(Source {
                age: age - 140.,
                power: 0.55 * own.power,
                reach: 0.7,
                ..own
            });
            return;
        }
        let low = from_below(nature);
        if self.to.is_none() {
            out.push(Source {
                at: if low { height(at.from, LOW) } else { own.at },
                ..own
            });
            return;
        }
        let (body, target) = self.ends(now, at.from, at.goal);
        let fire = style.shape == Shape::Fire;
        // A corpse rises in its own light, and nothing shines at the hand.
        if self.sign != Sign::Hordes {
            out.push(Source {
                nature: if fire { Nature::Bolt } else { nature },
                at: if low {
                    height(at.from, LOW)
                } else {
                    before(body, target)
                },
                power: 0.6 * own.power,
                reach: 0.75,
                ..own
            });
        }
        let flight = match style.shape {
            Shape::Fire => Some((BOLT, Nature::Bolt, 1.)),
            Shape::Drain => Some((BLOOD, nature, 0.45)),
            _ => None,
        };
        if let Some(([leaves, lasts], nature, power)) = flight {
            let way = (age - leaves) / lasts;
            if (0. ..1.).contains(&way) {
                out.push(Source {
                    nature,
                    at: path(style.shape, body, target, way),
                    // It stays at its height for as long as it flies.
                    age: (age - leaves).min(120.),
                    power,
                    reach: 0.8,
                    haze: 1.,
                    ..own
                });
            }
        }
        let rank = f32::from(self.rank);
        out.push(Source {
            at: if low {
                height(at.goal, LOW)
            } else {
                before(target, body)
            },
            age: age - self.strikes() + if fire { AHEAD } else { 0. },
            power: own.power * if fire { 0.7 + 0.13 * rank } else { 1. },
            reach: if fire { 0.8 + 0.07 * rank } else { 1. },
            haze: AROUND_A_FOE,
            seed: own.seed + 3.1,
            ..own
        });
    }
}

/// What the light of the stage remembers from frame to frame.
#[derive(Default)]
pub(super) struct Memory {
    pub manner: Manner,
    flashes: Flashes,
    glare: Glare,
}

impl Memory {
    /// Turns sources into lights and veils. Too many flashes in one second become a glow.
    fn throw(&mut self, now: u64, sources: &[Source]) -> Magic {
        let mut magic = Magic::default();
        for s in sources {
            let began = now as i64 - s.age as i64;
            let full = |begin: f32| {
                self.manner.full_show || self.flashes.allows((began + begin as i64).max(0) as u64)
            };
            magic.lights.extend(s.light(self.manner, full));
            magic.veils.extend(s.veil(self.manner));
        }
        let weight = |v: &render::magic::Veil| (v.dark + 0.7 * v.drain) * v.reach;
        magic.veils.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
        magic
    }
}

impl Stage {
    pub(in crate::gate) fn set_manner(&mut self, manner: Manner) {
        self.light.manner = manner;
    }

    /// A flash which a script throws over the whole picture is weaker here, unless the player
    /// wants the full show.
    pub(crate) fn spare(&mut self, now: u64, mut overlays: Vec<OverlayQuad>) -> Vec<OverlayQuad> {
        let Memory {
            manner,
            flashes,
            glare,
        } = &mut self.light;
        let flash = overlays.iter_mut().find_map(|q| match q {
            OverlayQuad::Flash { argb } => Some(argb),
            _ => None,
        });
        match flash {
            Some(argb) if manner.dressed && !manner.full_show => {
                *argb = glare.shown(now, *argb, flashes);
            }
            _ => glare.over(),
        }
        overlays
    }

    /// Another fight has been loaded, and nothing from this one clings to anybody there.
    pub(in crate::gate) fn forget(&mut self) {
        self.auras = Auras::default();
    }

    /// Lights and veils of everything magical at this moment of game time. Nothing outside the
    /// places with a look of their own, where magic shines as it always did.
    pub(crate) fn shine(
        &mut self,
        now: u64,
        things: &[Thing],
        unseen: &HashSet<usize>,
        eye: Pos,
        blades: &Sweep,
    ) -> Magic {
        if !self.light.manner.dressed {
            return Magic::default();
        }
        let visible = |key: usize| {
            let seen = things.get(key).filter(|_| !unseen.contains(&key));
            seen.map(|t: &Thing| t.position)
        };
        let mut sources = Vec::new();
        for p in self.playing.iter().filter(|p| p.start <= now) {
            let Some(from) = p.fixed.or_else(|| visible(p.who)) else {
                continue;
            };
            let Some(goal) = p.to.map_or(Some(from), visible) else {
                continue;
            };
            p.sources(now, Places { from, goal, eye }, &mut sources);
        }
        self.auras.sources(now, eye, visible, &mut sources);
        blades.sources(now, &mut sources);
        self.light.throw(now, &sources)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIT: Manner = Manner {
        dressed: true,
        modern: false,
        full_show: false,
        teal: 0.,
    };
    const FULL: Manner = Manner {
        full_show: true,
        ..LIT
    };

    #[test]
    fn a_long_burst_flashes_three_times_a_second_unless_the_player_wants_it_all() {
        // Ten shots within one second, seen frame by frame.
        let hard = |manner| {
            let mut memory = Memory {
                manner,
                ..Memory::default()
            };
            let mut heights = [0_f32; 10];
            for now in (5000..7000).step_by(10) {
                for (k, height) in heights.iter_mut().enumerate() {
                    let Some(age) = u64::checked_sub(now, 5000 + 95 * k as u64) else {
                        continue;
                    };
                    let shot = Source::new(Nature::Powder, [0.; 3], age as f32);
                    for light in memory.throw(now, &[shot]).lights {
                        *height = height.max(light.power);
                    }
                }
            }
            assert!(heights.iter().all(|h| *h > 0.3), "{heights:?}");
            heights.iter().filter(|h| **h > 1.).count()
        };
        assert_eq!((hard(LIT), hard(FULL)), (3, 10));
    }

    #[test]
    fn a_white_picture_is_half_white_unless_the_player_wants_it_all() {
        let white = |manner| {
            let mut stage = Stage::default();
            stage.set_manner(manner);
            let flash = OverlayQuad::Flash { argb: [255; 4] };
            match stage.spare(5000, vec![flash])[..] {
                [OverlayQuad::Flash { argb }] => argb[1],
                _ => panic!("the flash is gone"),
            }
        };
        assert!((100..=128).contains(&white(LIT)));
        assert_eq!(white(FULL), 255);
        // The light of the original game is left alone.
        assert_eq!(white(Manner::default()), 255);
    }
}
