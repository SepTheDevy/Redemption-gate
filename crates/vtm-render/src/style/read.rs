//! Reads look files. A mistake names its line, so a typing error never passes for a dark room.
use super::{
    Beam, Flicker, Gain, Kind, Layer, Light, METRE, Painted, Shaft, Sky, Style, Tone, Weather,
    Windows, Zone,
    mood::{Lean, Pull},
};
use std::collections::BTreeMap;
use std::iter::Peekable;
use std::str::SplitWhitespace;

type Outcome<T> = Result<T, String>;

struct Line<'a> {
    words: Peekable<SplitWhitespace<'a>>,
    number: usize,
}

impl<'a> Line<'a> {
    fn fail<T>(&self, message: &str) -> Outcome<T> {
        Err(format!("line {}: {message}", self.number))
    }
    fn word(&mut self, what: &str) -> Outcome<&'a str> {
        match self.words.next() {
            Some(word) => Ok(word),
            None => self.fail(&format!("{what} is missing")),
        }
    }
    /// A plain number, or a length in metres such as `2.5m`.
    fn number(&mut self, what: &str) -> Outcome<f32> {
        let word = self.word(what)?;
        match value(word) {
            Some(v) => Ok(v),
            None => self.fail(&format!("{what} should be a number, not {word}")),
        }
    }
    fn maybe(&mut self) -> Option<f32> {
        let v = self.words.peek().and_then(|w| value(w))?;
        self.words.next();
        Some(v)
    }
    fn numbers<const N: usize>(&mut self, what: &str) -> Outcome<[f32; N]> {
        let mut out = [0.; N];
        for v in &mut out {
            *v = self.number(what)?;
        }
        Ok(out)
    }
    /// A colour as written, still as it appears on screen.
    fn screen(&mut self, what: &str) -> Outcome<[f32; 3]> {
        let word = self.word(what)?;
        match hex(word) {
            Some(c) => Ok(c),
            None => self.fail(&format!(
                "{what} should be a colour like #ffb45e, not {word}"
            )),
        }
    }
    fn colour(&mut self, what: &str) -> Outcome<[f32; 3]> {
        Ok(self.screen(what)?.map(|v| v * v))
    }
    fn maybe_colour(&mut self) -> Option<[f32; 3]> {
        let c = self.words.peek().and_then(|w| hex(w))?;
        self.words.next();
        Some(c.map(|v| v * v))
    }
    fn direction(&mut self, what: &str) -> Outcome<[f32; 3]> {
        let d = self.numbers::<3>(what)?;
        let size = d.iter().map(|v| v * v).sum::<f32>().sqrt();
        if size < 1e-4 {
            return self.fail(&format!("{what} has no length"));
        }
        Ok(d.map(|v| v / size))
    }
    /// Power, reach, and optionally a colour and a way to flicker, in any order.
    fn gain(&mut self) -> Outcome<Gain> {
        let mut gain = Gain::default();
        let mut seen = 0;
        while let Some(&word) = self.words.peek() {
            if let Some(v) = value(word) {
                match seen {
                    0 => gain.power = v,
                    1 => gain.reach = v,
                    _ => return self.fail("only a power and a reach fit here"),
                }
                seen += 1;
            } else if let Some(c) = hex(word) {
                gain.colour = Some(c.map(|v| v * v));
            } else if let Some(f) = Flicker::named(word) {
                gain.flicker = Some(f);
            } else {
                return self.fail(&format!("{word} means nothing here"));
            }
            self.words.next();
        }
        Ok(gain)
    }
    fn end(&mut self) -> Outcome<()> {
        match self.words.next() {
            Some(word) => self.fail(&format!("{word} is one word too many")),
            None => Ok(()),
        }
    }
}

fn value(word: &str) -> Option<f32> {
    let (digits, scale) = match word.strip_suffix('m') {
        Some(rest) => (rest, METRE),
        None => (word, 1.),
    };
    let plain = digits
        .bytes()
        .all(|b| b.is_ascii_digit() || b"+-.".contains(&b));
    digits
        .parse::<f32>()
        .ok()
        .filter(|v| plain && v.is_finite())
        .map(|v| v * scale)
}

/// The night behind a window is blue, as it was before the looks. A pale cool light in a look
/// file, meant for the moon, is deepened to that blue. Green and warm lights are left alone.
fn moonlit([r, g, b]: [f32; 3]) -> [f32; 3] {
    if b >= g && b > r * 1.2 {
        [r * 0.34, g * 0.62, b]
    } else {
        [r, g, b]
    }
}

fn hex(word: &str) -> Option<[f32; 3]> {
    let digits = word.strip_prefix('#').filter(|d| d.len() == 6)?;
    let v = u32::from_str_radix(digits, 16).ok()?;
    Some([(v >> 16) & 255, (v >> 8) & 255, v & 255].map(|c| c as f32 / 255.))
}

/// Adds the looks of one file to `looks`. A look may build on any look read before it.
pub fn read(text: &str, looks: &mut BTreeMap<String, Style>) -> Outcome<()> {
    let mut current: Option<(String, Style)> = None;
    for (i, raw) in text.lines().enumerate() {
        let body = raw.split("//").next().unwrap_or_default();
        let mut line = Line {
            words: body.split_whitespace().peekable(),
            number: i + 1,
        };
        let Some(key) = line.words.next() else {
            continue;
        };
        if key == "look" {
            if let Some((name, style)) = current.take() {
                looks.insert(name, style);
            }
            let name = line.word("the name of the look")?.to_owned();
            let mut style = Style::default();
            if line.words.next_if_eq(&"from").is_some() {
                let base = line.word("the look to build on")?;
                match looks.get(base) {
                    Some(s) => style = s.clone(),
                    None => return line.fail(&format!("there is no look called {base} yet")),
                }
            }
            line.end()?;
            if looks.contains_key(&name) {
                return line.fail(&format!("{name} has a look already"));
            }
            current = Some((name, style));
            continue;
        }
        let Some((_, style)) = &mut current else {
            return line.fail("a file starts with a look");
        };
        if !picture(key, &mut line, style)? && !scene(key, &mut line, style)? {
            return line.fail(&format!("{key} is not something a look knows"));
        }
        line.end()?;
    }
    if let Some((name, style)) = current {
        looks.insert(name, style);
    }
    Ok(())
}

/// Lines that change the finished picture. Returns whether the line was one of them.
fn picture(key: &str, line: &mut Line, style: &mut Style) -> Outcome<bool> {
    let mood = &mut style.mood;
    match key {
        "exposure" => mood.exposure = line.number("exposure")?,
        "contrast" => mood.contrast = line.numbers("contrast and pivot")?,
        "black" => mood.black = line.screen("the darkest colour")?,
        "toe" => mood.toe = line.number("toe")?,
        "saturation" => mood.saturation = line.numbers("saturation")?,
        "shadow" | "middle" | "light" => {
            let i = ["shadow", "middle", "light"]
                .iter()
                .position(|k| *k == key)
                .unwrap_or(0);
            mood.lean[i] = Lean {
                colour: line.screen("the colour to lean towards")?,
                amount: line.number("how far to lean")?,
            };
        }
        "pull" => {
            let [from, width, to, strength, chroma] = line.numbers("a hue pull")?;
            mood.pulls.push(Pull {
                from,
                width,
                to,
                strength,
                chroma,
            });
        }
        "nopull" => mood.pulls.clear(),
        "night" => mood.night = line.number("night")?,
        "glow" => {
            mood.glow = line.numbers("glow and where it starts")?;
            mood.glow_tint = line.maybe_colour().unwrap_or([1.; 3]);
        }
        "vignette" => mood.vignette = line.number("vignette")?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Lines that change light, air, ground and weather.
fn scene(key: &str, line: &mut Line, style: &mut Style) -> Outcome<bool> {
    match key {
        "painted" => {
            let keep = line.number("how much painted light to keep")?;
            let colour = line.maybe_colour();
            style.painted = Painted {
                keep,
                colour: colour.unwrap_or([1.; 3]),
                lean: if colour.is_some() {
                    line.number("how far to lean")?
                } else {
                    0.
                },
                contrast: line.maybe().unwrap_or(1.),
            };
        }
        "key" => {
            style.key.tone = Some(Tone {
                colour: line.colour("the colour of the sun or moon")?,
                power: line.number("its strength")?,
            });
            // A moon that strong turns the glass of a window white, and the night behind it is lost.
            if let Some(tone) = style.key.tone.as_mut() {
                if moonlit(tone.colour) != tone.colour {
                    tone.power *= 0.6;
                }
                tone.colour = moonlit(tone.colour);
            }
            if let Some(bearing) = line.maybe() {
                style.key.from = Some([bearing, line.number("its elevation")?]);
            }
        }
        "fill" => {
            style.fill = line.gain()?;
            style.fill.colour = style.fill.colour.map(moonlit);
        }
        "lamps" => style.lamps = line.gain()?,
        "signs" => style.signs = line.gain()?,
        "kind" => {
            let name = line.word("part of a name")?.to_ascii_lowercase();
            let gain = line.gain()?;
            // Like every other line, a later one takes the place of what the look came with.
            style.kinds.retain(|k| k.name != name);
            style.kinds.push(Kind { name, gain });
        }
        "without" => {
            let at = line.numbers("a position")?;
            style.without.push((at, line.number("a distance")?));
        }
        "halos" => style.halos = line.number("halos")?,
        "haze" => style.haze = line.gain()?,
        "mist" | "smoke" => {
            let mut layer = Layer {
                ceiling: key == "smoke",
                colour: line.colour("the colour of the air")?,
                density: line.number("density")?,
                depth: line.number("depth")?.max(1.),
                level: None,
                patches: 0.,
                drift: 0.,
            };
            while let Some(word) = line.words.next() {
                match word {
                    "patches" => layer.patches = line.number(word)?,
                    "drift" => layer.drift = line.number(word)?,
                    "level" => layer.level = Some(line.number(word)?),
                    _ => return line.fail(&format!("{word} means nothing here")),
                }
            }
            style.layers.push(layer);
        }
        "nolayers" => style.layers.clear(),
        "zone" => {
            let a: [f32; 3] = line.numbers("a corner")?;
            let b: [f32; 3] = line.numbers("the opposite corner")?;
            style.zones.push(Zone {
                lo: std::array::from_fn(|i| a[i].min(b[i])),
                hi: std::array::from_fn(|i| a[i].max(b[i])),
                colour: line.colour("the colour of the air")?,
                density: line.number("density")?,
                edge: line.maybe().unwrap_or(METRE),
            });
        }
        "lamp" => style.lights.push(lamp(line)?),
        "shaft" => {
            let mut shaft = shaft(line)?;
            shaft.colour = moonlit(shaft.colour);
            style.shafts.push(shaft);
        }
        "beam" => {
            let mut beam = beam(line)?;
            beam.colour = moonlit(beam.colour);
            style.beams.push(beam);
        }
        "weather" => {
            let word = line.word("a kind of weather")?;
            let kind = match word {
                "rain" => Sky::Rain,
                "snow" => Sky::Snow,
                "ash" => Sky::Ash,
                "sparks" => Sky::Sparks,
                "dust" => Sky::Dust,
                "leaves" => Sky::Leaves,
                "drops" => Sky::Drops,
                "none" => {
                    style.weather.clear();
                    return Ok(true);
                }
                _ => return line.fail(&format!("there is no weather called {word}")),
            };
            let amount = line.number("how much")?;
            let colour = line.maybe_colour();
            let wind = match line.maybe() {
                Some(x) => [x, line.number("the wind's second number")?],
                None => [0.; 2],
            };
            style.weather.retain(|w| w.kind != kind);
            style.weather.push(Weather {
                kind,
                amount,
                wind,
                colour,
            });
        }
        "wet" => style.ground.wet = line.number(key)?,
        "puddles" => style.ground.puddles = line.number(key)?,
        "streaks" => style.ground.streaks = line.number(key)?,
        "snow" => style.ground.snow = line.number(key)?,
        "windows" => {
            style.windows = Some(Windows {
                share: line.number("the share of lit windows")?,
                colour: line.colour("the colour of the rooms")?,
                power: line.maybe().unwrap_or(1.),
            });
        }
        "rim" => {
            style.rim = Tone {
                colour: line.colour("the colour of the rim")?,
                power: line.number("its strength")?,
            };
        }
        "clearing" => style.clearing = line.number(key)?,
        "bounce" => style.bounce = line.number(key)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// `lamp x y z #colour reach power [flicker] [cone dx dy dz angle] [halo n] [shadow]`
fn lamp(line: &mut Line) -> Outcome<Light> {
    let mut light = Light {
        at: line.numbers("a position")?,
        colour: line.colour("the colour of the lamp")?,
        reach: line.number("reach")?.max(1.),
        power: line.number("power")?,
        flicker: Flicker::Steady,
        cone: None,
        halo: 1.,
        shadow: false,
    };
    while let Some(word) = line.words.next() {
        match word {
            "cone" => light.cone = Some((line.direction("a direction")?, line.number("angle")?)),
            "halo" => light.halo = line.number(word)?,
            "shadow" => light.shadow = true,
            _ => match Flicker::named(word) {
                Some(f) => light.flicker = f,
                None => return line.fail(&format!("{word} means nothing here")),
            },
        }
    }
    Ok(light)
}

/// `shaft x y z dx dy dz length width height #colour power [facing n] [bars n n] [soft n] [flicker]`
fn shaft(line: &mut Line) -> Outcome<Shaft> {
    let mut shaft = Shaft {
        at: line.numbers("the middle of the opening")?,
        toward: line.direction("the direction of the light")?,
        length: line.number("length")?.max(1.),
        size: line.numbers("width and height")?,
        facing: None,
        colour: line.colour("the colour of the light")?,
        power: line.number("power")?,
        bars: [0.; 2],
        soft: 0.15,
        flicker: Flicker::Steady,
    };
    while let Some(word) = line.words.next() {
        match word {
            "facing" => shaft.facing = Some(line.number(word)?),
            "bars" => shaft.bars = line.numbers(word)?,
            "soft" => shaft.soft = line.number(word)?,
            _ => match Flicker::named(word) {
                Some(f) => shaft.flicker = f,
                None => return line.fail(&format!("{word} means nothing here")),
            },
        }
    }
    Ok(shaft)
}

/// `beam x y z dx dy dz angle length #colour power [sweep degrees seconds start] [flicker]`
fn beam(line: &mut Line) -> Outcome<Beam> {
    let mut beam = Beam {
        at: line.numbers("where the beam starts")?,
        toward: line.direction("the direction of the beam")?,
        angle: line.number("angle")?.clamp(1., 80.),
        length: line.number("length")?.max(1.),
        colour: line.colour("the colour of the beam")?,
        power: line.number("power")?,
        sweep: [0., 8., 0.],
        flicker: Flicker::Steady,
    };
    while let Some(word) = line.words.next() {
        match word {
            "sweep" => beam.sweep = line.numbers(word)?,
            _ => match Flicker::named(word) {
                Some(f) => beam.flicker = f,
                None => return line.fail(&format!("{word} means nothing here")),
            },
        }
    }
    beam.sweep[1] = beam.sweep[1].max(0.5);
    Ok(beam)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks(text: &str) -> Outcome<BTreeMap<String, Style>> {
        let mut looks = BTreeMap::new();
        read(text, &mut looks).map(|()| looks)
    }

    #[test]
    fn a_look_builds_on_another() {
        let all = looks(
            "look night // the base\n contrast 1.18 0.4\n shadow #1c211d 0.6\n mist #8a9a94 0.5 1.1m patches 0.4\n\
             \n// a street\nlook p1_oldt from night\n mist #ffffff 0.1 2m level -40\n exposure 1.2\n\
             lamp -1200 340 96 #ff8000 9m 1.2 candle halo 0.8 cone 0 0 -2 35 shadow\n",
        )
        .unwrap();
        let (base, street) = (&all["night"], &all["p1_oldt"]);
        assert_eq!(base.mood.exposure, 1.);
        assert_eq!(street.mood.contrast, [1.18, 0.4]);
        assert_eq!(base.layers.len(), 1);
        assert_eq!(street.layers.len(), 2);
        assert!((base.layers[0].depth - 60.5).abs() < 0.01);
        assert_eq!(street.layers[1].level, Some(-40.));
        let lamp = street.lights[0];
        assert_eq!(
            (lamp.reach, lamp.flicker, lamp.halo),
            (495., Flicker::Candle, 0.8)
        );
        assert_eq!(lamp.cone, Some(([0., 0., -1.], 35.)));
        assert!(lamp.shadow && (lamp.colour[1] - 0.252).abs() < 0.001);
    }

    #[test]
    fn every_line_a_look_knows() {
        let all = looks(
            "look a\n exposure 1.1\n black #050605\n toe 0.3\n saturation 1 1 1.2\n middle #75776a 0.2\n\
             light #ffd59a 0.3\n pull 268 80 185 0.85 0.42\n night 0.2\n glow 0.5 0.6 #ffeedd\n vignette 0.3\n\
             painted 0.7 #9aa39a 0.6 1.2\n key #b9c6c0 1.1 235 30\n fill 0.8 #223344\n lamps 1.2 1.1\n\
             signs 1.5 1.2\n kind Torch 1.4 #ff9040 flame\n without 1 2 3 50\n halos 0.8\n haze 0.6 #7f8f90\n\
             smoke #998877 0.4 1m drift 0.2\n zone 0 0 0 -10 20 30 #334455 0.5 2m\n\
             shaft 0 0 300 0 0 -1 5m 1m 1m #ffffff 1 bars 2 3 soft 0.2\n\
             beam 0 0 200 0.1 0 -1 12 6m #ff00aa 1 sweep 30 6 0.25 neon\n weather snow 0.4 #ccccdd 1 0.5\n\
             wet 0.6\n puddles 0.4\n streaks 1\n snow 0.2\n windows 0.4 #ffb45e 1.2\n rim #99aabb 0.4\n clearing 0.8\n\
             bounce 0.7\n\
             look b from a\n kind torch 0.5\n",
        )
        .unwrap();
        let [came, later] = ["a", "b"].map(|name| all[name].gain(Gain::default(), "torch").power);
        assert!((came - 1.4).abs() < 1e-4 && (later - 0.5).abs() < 1e-4);
        let a = &all["a"];
        assert_eq!(a.bounce, 0.7);
        assert_eq!(a.zones[0].lo, [-10., 0., 0.]);
        assert_eq!(a.beams[0].flicker, Flicker::Neon);
        assert_eq!(a.weather[0].wind, [1., 0.5]);
        assert!(a.removed([1., 2., 40.]) && !a.removed([1., 2., 60.]));
        let torch = a.gain(a.lamps, "wall torch");
        assert!((torch.power - 1.68).abs() < 1e-4 && torch.flicker == Some(Flicker::Flame));
        assert_eq!(a.gain(a.lamps, "lantern"), a.lamps);
    }

    #[test]
    fn mistakes_name_their_line() {
        for (text, want) in [
            ("exposure 1", "line 1: a file starts with a look"),
            ("look a\nexposure", "line 2: exposure is missing"),
            (
                "look a\nexposure bright",
                "line 2: exposure should be a number, not bright",
            ),
            (
                "look a\nexposure nan",
                "line 2: exposure should be a number, not nan",
            ),
            (
                "look a\nshadow red 1",
                "should be a colour like #ffb45e, not red",
            ),
            ("look a\nfog 1", "line 2: fog is not something a look knows"),
            ("look a\ntoe 1 2", "line 2: 2 is one word too many"),
            ("look a from b", "line 1: there is no look called b yet"),
            ("look a\nlook a", "line 2: a has a look already"),
            (
                "look a\nlamp 0 0 0 #ffffff 8m 1 disco",
                "line 2: disco means nothing here",
            ),
            (
                "look a\nbeam 0 0 0 0 0 0 9 9 #ffffff 1",
                "line 2: the direction of the beam has no length",
            ),
        ] {
            let message = looks(text).unwrap_err();
            assert!(message.contains(want), "{message}");
        }
    }
}
