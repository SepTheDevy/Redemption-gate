//! The light tour with a list of places: `--views <file>` puts the party on every spot of the file and takes the
//! picture the player would see there. The spots of one level are visited without loading it again.
use super::*;
use crate::gate::places;
use lighting::{Edit, Spot};
use vtm_game::camera::CameraWorld;

/// Frames between the arrival on a spot and its picture. Upscaling and the smoothed light of the figures need them.
const SETTLE: u32 = 16;
/// Frames the original light is shown before its picture.
const SWITCH: u32 = 8;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct View {
    pub name: String,
    /// The level file or the number of a place.
    level: String,
    pub spot: Spot,
}

impl View {
    /// `<name> <map> <x> <y> <z> <heading> [distance] [pitch] [eye <x> <y> <z> <yaw> <pitch>]`. A dash keeps the
    /// distance of play.
    fn read(line: &str) -> Result<Option<Self>, String> {
        let words = line.split("//").next().unwrap_or_default();
        let words = words.split_whitespace().collect::<Vec<_>>();
        if words.is_empty() {
            return Ok(None);
        }
        let number = |s: &&str| {
            s.parse::<f32>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("{s} is not a number"))
        };
        let (words, free) = match words.iter().position(|w| *w == "eye") {
            Some(i) => {
                let eye = words[i + 1..]
                    .iter()
                    .map(number)
                    .collect::<Result<Vec<_>, _>>()?;
                let [x, y, z, yaw, down] = eye[..] else {
                    return Err("eye needs x, y, z, yaw and pitch".into());
                };
                (&words[..i], Some(([x, y, z], yaw, down)))
            }
            None => (&words[..], None),
        };
        let &[name, level, ref rest @ ..] = words else {
            return Err("a view needs a name and a map".into());
        };
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return Err(format!("{name}: use letters, digits and dashes in names"));
        }
        if !(4..=6).contains(&rest.len()) {
            return Err(
                "a view needs x, y, z, a heading and at most a distance and a pitch".into(),
            );
        }
        let own = |i: usize| rest.get(i).filter(|s| **s != "-").map(number).transpose();
        let (distance, pitch) = (own(4)?, own(5)?);
        if distance.is_some_and(|d| d < 1.) || pitch.is_some_and(|p| !(2.0..=80.).contains(&p)) {
            return Err("the distance has to be positive and the pitch from 2 to 80".into());
        }
        Ok(Some(Self {
            name: name.into(),
            level: level.to_lowercase(),
            spot: Spot {
                at: [number(&rest[0])?, number(&rest[1])?, number(&rest[2])?],
                heading: number(&rest[3])?,
                distance,
                pitch,
                eye: free,
            },
        }))
    }
}

fn parse(text: &str) -> Result<Vec<View>, String> {
    let mut out = Vec::<View>::new();
    for (i, line) in text.lines().enumerate() {
        let wrong = |e| format!("line {}: {e}", i + 1);
        let Some(view) = View::read(line).map_err(wrong)? else {
            continue;
        };
        if out
            .iter()
            .any(|v| v.level == view.level && v.name.eq_ignore_ascii_case(&view.name))
        {
            return Err(wrong(format!("{} has two views {}", view.level, view.name)));
        }
        out.push(view);
    }
    Ok(out)
}

/// The levels to visit, each with what there is to look at.
pub(super) type Levels = Vec<(u8, Vec<View>)>;

/// The levels to visit and what to look at in each. Without a list of places every level of the file is visited once,
/// in the order of the file.
fn route(views: &[View], only: Option<&[u8]>) -> Result<Levels, String> {
    let numbers = |v: &View| match v.level.parse() {
        Ok(id) => places::map(id).map(|_| vec![id]).unwrap_or_default(),
        Err(_) => places::numbers(&v.level),
    };
    let mut out = Levels::new();
    if let Some(only) = only {
        out.extend(only.iter().map(|&id| (id, vec![])));
    }
    for v in views {
        let ids = numbers(v);
        let usual = *ids
            .first()
            .ok_or_else(|| format!("No level can be visited as {}", v.level))?;
        if only.is_none() && !out.iter().any(|(id, _)| *id == usual) {
            out.push((usual, vec![]));
        }
        for (_, list) in out.iter_mut().filter(|(id, _)| {
            if only.is_some() {
                ids.contains(id)
            } else {
                *id == usual
            }
        }) {
            list.push(v.clone());
        }
    }
    out.retain(|(_, list)| !list.is_empty());
    Ok(out)
}

/// The views of a file as level, name and spot, for the maps of the atlas.
pub(in crate::gate) fn spots(text: &str) -> Result<Vec<(String, String, Spot)>, String> {
    let views = parse(text)?.into_iter();
    Ok(views.map(|v| (v.level, v.name, v.spot)).collect())
}

/// The numbers of the places a file of views goes to, in its order.
pub(in crate::gate) fn visited(text: &str, only: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let route = route(&parse(text)?, only)?;
    Ok(route.into_iter().map(|(id, _)| id).collect())
}

/// The spots of the file after `--views`, level by level and only in the places after `--districts`, if any are named.
pub(super) fn listed(args: &[String]) -> Result<Option<Levels>, String> {
    let has = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| {
        let i = args.iter().position(|a| a == name)?;
        Some(args.get(i + 1).map(String::as_str).unwrap_or_default())
    };
    let Some(file) = value("--views") else {
        return Ok(None);
    };
    if !has("--lighting-tour") || has("--rooms") || has("--camera-test") {
        return Err("Use --views with --lighting-tour, without --rooms.".into());
    }
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let views = parse(&text).map_err(|e| format!("{file}, {e}"))?;
    let only = value("--districts").map(places::list).transpose()?;
    let levels = route(&views, only.as_deref())?;
    if levels.is_empty() {
        return Err(format!("No view in {file} belongs to these places."));
    }
    Ok(Some(levels))
}

pub(super) struct Views {
    levels: Levels,
    index: usize,
    original: bool,
    ray: bool,
    /// The spot whose picture was asked for in this frame.
    taken: Option<usize>,
}

impl Views {
    pub(super) fn read(args: &[String]) -> Result<Option<Self>, String> {
        let has = |name: &str| args.iter().any(|a| a == name);
        let Some(levels) = listed(args)? else {
            if has("--with-original") {
                return Err("Use --with-original with --views <file>.".into());
            }
            return Ok(None);
        };
        Ok(Some(Self {
            levels,
            index: 0,
            original: has("--with-original"),
            ray: has("--ray-test"),
            taken: None,
        }))
    }
    pub(super) fn stop(&self, n: usize) -> Option<Campaign> {
        places::arrive(self.levels.get(n)?.0)
    }
    pub(super) fn step(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        self.taken = None;
        let (id, views) = &self.levels[self.index];
        if !g.lab.available() {
            return Err(format!("Missing lighting preview for location {id}"));
        }
        let Some(t) = t.checked_sub(1) else {
            return Ok(None);
        };
        if t == 0 {
            if !g.lab.hidden {
                g.light_edit(Edit::Hide);
            }
            if !g.look().enabled {
                g.light_edit(Edit::Original);
            }
        }
        if t == 4
            && self.ray
            && (!g.display.rt_available
                || g.display.rt_drawn != g.ray_tracing()
                || g.ray_tracing() == 0)
        {
            return Err(format!("Ray tracing failed at {id}"));
        }
        // The key is let go a frame after the original picture, or that picture would already be lit again.
        const DARK: u32 = SETTLE + 1;
        const LAST: u32 = DARK + SWITCH;
        const BACK: u32 = LAST + 1;
        let span = 1 + if self.original { BACK } else { SETTLE };
        let (index, frame) = ((t / span) as usize, t % span);
        let Some(view) = views.get(index) else {
            self.index += 1;
            if let Some(next) = self.stop(self.index) {
                g.reload = Some(next);
            } else {
                g.light_edit(Edit::Close);
            }
            return Ok(None);
        };
        let compare = |input: &mut Input, down| {
            let dik = Dik::SPACE;
            input.inject(Injection::Key { dik, down }, t + 1);
        };
        let name = format!("view-{id:03}-{}", view.name);
        match frame {
            0 => g.lab.stand(view.spot.clone()),
            SETTLE if g.lit_world() => {
                self.taken = Some(index);
                return Ok(Some(name));
            }
            DARK => compare(input, true),
            LAST if !g.lit_world() => return Ok(Some(format!("{name}-original"))),
            BACK => compare(input, false),
            SETTLE | LAST => return Err(format!("Compare switch failed for {name}")),
            _ => {}
        }
        Ok(None)
    }

    /// What the last lit picture shows: where the hero and the lens are, and whether something is wrong with either.
    /// The lens of play often hangs above a ceiling or behind a wall and sees through both, so that is no fault.
    pub(super) fn report(&self, h: &Handle, g: &Gate) -> Option<String> {
        let (id, views) = &self.levels[self.index];
        let view = &views[self.taken?];
        let hero = g.hero().at;
        let mut notes = Vec::new();
        let moved = (hero[0] - view.spot.at[0]).hypot(hero[1] - view.spot.at[1]);
        if moved > 5. {
            notes.push(format!("hero moved {moved:.0} to the nearest floor"));
        }
        // The height of a spot may be meant for the floor or for the hero's eyes.
        if !(-20. ..130.).contains(&(view.spot.at[2] - hero[2])) {
            notes.push("hero on another floor".into());
        }
        let eye = h.camera(|camera, world| {
            let eye = camera.eye();
            if view.spot.eye.is_some()
                && let Some(space) = world.tactical_space()
            {
                if space.level.start_sector(None, eye.map(f64::from)).is_none() {
                    notes.push("lens outside the rooms".into());
                } else if !space.walls.clear(eye, 4.) {
                    notes.push("lens in a wall".into());
                }
            }
            eye
        })?;
        let whole = |p: Pos| p.map(|v| v.round() as i32);
        Some(format!(
            "View {id:03} {} hero {:?} lens {:?}{}{}",
            view.name,
            whole(hero),
            whole(eye),
            if notes.is_empty() { "" } else { " // " },
            notes.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_holds_a_spot_and_perhaps_a_camera() {
        let read = |s| View::read(s).unwrap();
        assert_eq!(read("  // only a remark"), None);
        let v = read("1-hearth P1_IN4D -35 367 105 24 // by the fire").unwrap();
        assert_eq!((v.name.as_str(), v.level.as_str()), ("1-hearth", "p1_in4d"));
        assert_eq!(v.spot.at, [-35., 367., 105.]);
        assert_eq!(
            (v.spot.heading, v.spot.distance, v.spot.pitch),
            (24., None, None)
        );
        let v = read("far 14 0 0 0 90 600 35").unwrap();
        assert_eq!((v.spot.distance, v.spot.pitch), (Some(600.), Some(35.)));
        let v = read("low 14 0 0 0 90 - 20 eye 1 2 3 -45 12").unwrap();
        assert_eq!((v.spot.distance, v.spot.pitch), (None, Some(20.)));
        assert_eq!(v.spot.eye, Some(([1., 2., 3.], -45., 12.)));
        for wrong in [
            "alone",
            "a/b 14 0 0 0 0",
            "a 14 0 0 0",
            "a 14 0 0 x 0",
            "a 14 0 0 0 0 1 2 3",
            "a 14 0 0 0 0 0",
            "a 14 0 0 0 0 - 85",
            "a 14 0 0 0 0 eye 1 2 3",
        ] {
            assert!(View::read(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn levels_are_visited_once_and_by_any_of_their_numbers() {
        let list = "a p1_in4d 0 0 0 0\nb 14 0 0 0 0\n\nc P1_IN4D 0 0 0 9\nd p1_univ 0 0 0 0";
        let views = parse(list).unwrap();
        let ids = |r: &[(u8, Vec<View>)]| {
            r.iter()
                .map(|(id, v)| (*id, v.iter().map(|v| v.name.clone()).collect::<String>()))
                .collect::<Vec<_>>()
        };
        let all = route(&views, None).unwrap();
        assert_eq!(
            ids(&all),
            [(205, "ac".into()), (14, "b".into()), (6, "d".into())]
        );
        let some = route(&views, Some(&[66, 12, 205])).unwrap();
        assert_eq!(ids(&some), [(66, "d".into()), (205, "ac".into())]);
        assert_eq!(visited(list, None).unwrap(), [205, 14, 6]);
        assert_eq!(spots(list).unwrap()[1].1, "b");
        assert!(parse("a 14 0 0 0 0\nA 14 1 1 1 1").is_err());
        assert!(route(&parse("a nowhere 0 0 0 0").unwrap(), None).is_err());
    }
}
