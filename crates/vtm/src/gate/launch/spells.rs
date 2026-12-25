//! The light tour with magic: `--spells <name[+name][@ms],…>` casts every named spell at each spot of `--views` and
//! takes the picture a fixed time after its start. Names joined by a plus are cast together. The names are those of
//! the signs in `gate/spells/palette.rs`, with `foe.` in front for the other side, or `shot`, `volley` and `sparks`.
use super::views;
use super::*;
use crate::gate::{
    places,
    spells::{Act, Rehearsal},
};
use lighting::Edit;

/// The game time of one frame.
pub(super) const STEP: u32 = 25;
/// Frames between the arrival on a spot and the first spell. The smoothed light and the upscaling need them.
pub(super) const SETTLE: u32 = 18;
/// Frames until the last spark of a spell is gone.
const RUN: u32 = 1300 / STEP;

#[derive(Clone, Debug, PartialEq)]
struct Scene {
    name: String,
    acts: Vec<Act>,
    /// The frames after the start that become pictures.
    moments: Vec<u32>,
}

impl Scene {
    /// `<name>[+<name>…][@<ms>[/<ms>…]]`
    fn read(text: &str) -> Result<Self, String> {
        let (name, times) = match text.split_once('@') {
            Some((name, times)) => (name, Some(times)),
            None => (text, None),
        };
        let acts = name
            .split('+')
            .map(|s| Act::named(s).ok_or_else(|| format!("There is no spell {s}")))
            .collect::<Result<Vec<_>, _>>()?;
        let moment = |ms: u32| (ms + STEP / 2) / STEP;
        let mut moments = match times {
            Some(list) => list
                .split('/')
                .map(|s| {
                    s.parse()
                        .ok()
                        .map(moment)
                        .filter(|f| *f < RUN)
                        .ok_or_else(|| format!("{s} is not a time below {} ms", RUN * STEP))
                })
                .collect::<Result<Vec<_>, _>>()?,
            None => vec![moment(acts.iter().map(|a| a.peak()).max().unwrap_or(0))],
        };
        moments.sort_unstable();
        Ok(Self {
            name: name.replace('+', "_").replace('.', "-"),
            acts,
            moments,
        })
    }
}

pub(super) struct Show {
    levels: views::Levels,
    scenes: Vec<Scene>,
    index: usize,
}

impl Show {
    pub(super) fn read(args: &[String]) -> Result<Option<Self>, String> {
        let Some(i) = args.iter().position(|a| a == "--spells") else {
            return Ok(None);
        };
        let list = args.get(i + 1).map(String::as_str).unwrap_or_default();
        let scenes = list
            .split(',')
            .map(Scene::read)
            .collect::<Result<Vec<_>, _>>()?;
        let levels = views::listed(args)?.ok_or("Use --spells with --views <file>.")?;
        Ok(Some(Self {
            levels,
            scenes,
            index: 0,
        }))
    }
    pub(super) fn stop(&self, n: usize) -> Option<Campaign> {
        places::arrive(self.levels.get(n)?.0)
    }
    /// The first two frames at a spot: the party arrives, then somebody takes their place opposite.
    fn arrive(&self, g: &mut Gate, view: usize, frame: u32) {
        match frame {
            0 => {
                if !g.lab.hidden {
                    g.light_edit(Edit::Hide);
                }
                if !g.look().enabled {
                    g.light_edit(Edit::Original);
                }
                g.lab.rehearsal = None;
                g.lab.stand(self.levels[self.index].1[view].spot.clone());
            }
            1 => g.lab.rehearsal = Some(Rehearsal::default()),
            _ => {}
        }
    }
    fn cast(g: &mut Gate, acts: impl IntoIterator<Item = Act>) {
        if let Some(show) = &mut g.lab.rehearsal {
            show.acts.extend(acts);
        }
    }
    pub(super) fn travel(&mut self, g: &mut Gate) {
        self.index += 1;
        g.lab.rehearsal = None;
        match self.stop(self.index) {
            Some(next) => g.reload = Some(next),
            None => g.light_edit(Edit::Close),
        }
    }
    pub(super) fn step(&mut self, g: &mut Gate, t: u32) -> Result<Option<String>, String> {
        let (id, views) = &self.levels[self.index];
        if !g.lab.available() {
            return Err(format!("Missing lighting preview for location {id}"));
        }
        let Some(t) = t.checked_sub(1) else {
            return Ok(None);
        };
        let span = SETTLE + 1 + RUN * self.scenes.len() as u32;
        let (index, frame) = ((t / span) as usize, t % span);
        let Some(view) = views.get(index) else {
            self.travel(g);
            return Ok(None);
        };
        let picture = |name: &str| Ok(Some(format!("spell-{id:03}-{}-{name}", view.name)));
        self.arrive(g, index, frame);
        // The same place before anything is cast.
        if frame == SETTLE {
            return picture("quiet");
        }
        let Some(frame) = frame.checked_sub(SETTLE + 1) else {
            return Ok(None);
        };
        let scene = &self.scenes[(frame / RUN) as usize];
        let frame = frame % RUN;
        if frame == 0 {
            Self::cast(g, scene.acts.iter().copied());
        }
        if scene.moments.contains(&frame) {
            return picture(&format!("{}-{:04}", scene.name, frame * STEP));
        }
        Ok(None)
    }
    /// The busiest moment of a fight without end, for the timings: the spells of the first scene follow each other,
    /// so that all of them play at any time, each at another point of its course.
    pub(super) fn keep_casting(&self, g: &mut Gate, t: u32) {
        let Some(t) = t.checked_sub(1) else {
            return;
        };
        self.arrive(g, 0, t);
        // A cast lives for a little longer than this. Starting it again replaces it.
        const ROUND: u32 = 1175 / STEP;
        let acts = &self.scenes[0].acts;
        let turn = (acts.len() as u32).max(1);
        for (i, act) in acts.iter().enumerate() {
            if t > 1 && t % ROUND == i as u32 * ROUND / turn {
                Self::cast(g, [*act]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_name_their_spells_and_moments() {
        let s = Scene::read("flame+foe.shadow@100/500").unwrap();
        assert_eq!((s.name.as_str(), s.acts.len()), ("flame_foe-shadow", 2));
        assert_eq!(s.moments, [4, 20]);
        let own = Scene::read("awe").unwrap();
        assert_eq!(own.moments, [13]);
        for wrong in ["", "nothing", "awe@soon", "awe@5000"] {
            assert!(Scene::read(wrong).is_err(), "{wrong}");
        }
    }
}
