//! The lamps of a level as the light pass gets them: the ones the level has, each with the
//! nature of its fixture, the ones its shining surfaces make, and the ones its look adds.
use super::{Interior, Lamp, Painted, Point, World, crowd};
use crate::scene3d::LIGHT_SCALE;
use crate::scene3d::glow::{Panel, PanelKind, Shining};
use render::atmosphere::{Cone, Plume};
use render::lights::{LAMPS, Light};
use render::style::{Flicker, Gain, METRE, Style};
use vtm_formats::world::nil;

/// What the eye sees of a fixture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Nature {
    halo: f32,
    /// Radius of the flame or the bulb in metres.
    size: f32,
    flicker: Flicker,
}

/// Found by the first name part that fits.
const NATURES: [(&str, Nature); 29] = [
    ("candleflame", nature(0.5, 0.03, Flicker::Candle)),
    ("candlestick", nature(0.7, 0.12, Flicker::Candle)),
    ("chandelier", nature(0.8, 0.45, Flicker::Candle)),
    ("oillamp", nature(0.6, 0.05, Flicker::Flame)),
    ("greenflame", nature(1.2, 0.2, Flicker::Magic)),
    ("blueflame", nature(1.2, 0.2, Flicker::Magic)),
    ("purpleflame", nature(1.2, 0.2, Flicker::Magic)),
    ("forge", nature(1.1, 0.45, Flicker::Forge)),
    ("hearth", nature(0.7, 0.3, Flicker::Hearth)),
    ("bonfire", nature(1.4, 0.5, Flicker::Blaze)),
    ("firewood", nature(1.3, 0.4, Flicker::Hearth)),
    ("flamelarge", nature(1.2, 0.3, Flicker::Blaze)),
    ("flame", nature(1.0, 0.18, Flicker::Flame)),
    ("torch", nature(0.9, 0.12, Flicker::Flame)),
    ("lantern", nature(0.9, 0.1, Flicker::Candle)),
    ("fluorescent", nature(0.5, 0.6, Flicker::Steady)),
    ("streetlight", nature(1.4, 0.2, Flicker::Steady)),
    ("halide", nature(1.0, 0.25, Flicker::Steady)),
    ("floodlight", nature(1.2, 0.25, Flicker::Steady)),
    ("caged", nature(0.9, 0.1, Flicker::Steady)),
    ("halo_", nature(1.0, 0.12, Flicker::Steady)),
    ("stainedglass", nature(0.8, 0.25, Flicker::Steady)),
    ("gargoyle", nature(0.7, 0.15, Flicker::Flame)),
    ("corpsecolumn", nature(0.3, 0.4, Flicker::Heart)),
    ("devnullrack", nature(0.3, 0.5, Flicker::Screen)),
    ("saveankh", nature(0.8, 0.2, Flicker::Magic)),
    ("magic", nature(1.0, 0.25, Flicker::Magic)),
    ("walllight", nature(0.8, 0.1, Flicker::Steady)),
    ("lamp", nature(0.7, 0.12, Flicker::Steady)),
];
/// A light the level's author set without a fixture. It fills, so nothing shows in the air, and a
/// puddle has a wide sheen instead of a lamp nobody can find.
const HIDDEN: Nature = nature(0., 1.2, Flicker::Steady);

const fn nature(halo: f32, size: f32, flicker: Flicker) -> Nature {
    Nature {
        halo,
        size,
        flicker,
    }
}

fn known(name: &str) -> Option<Nature> {
    let found = NATURES.iter().find(|(part, _)| name.contains(part));
    found.map(|(_, n)| *n)
}

/// A lamp of the level this close to something that shines is its light.
const OWN: f64 = 1.5 * METRE as f64;
/// Shining surfaces of one kind this close together share one lamp.
const TOGETHER: f64 = 2.2 * METRE as f64;

/// What the looks call a light with nothing to be seen at its spot.
pub(crate) const UNSEEN: &str = "unseen";

/// What the looks call a light, and which of their lines is meant for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Label {
    /// The fixture, the sign or the surface, as a line `kind` looks for it, or [`UNSEEN`].
    pub name: String,
    /// `lamps`, `signs` or `windows`, and `look` for a light the look itself adds.
    pub line: &'static str,
}
impl Label {
    fn new(name: &str, line: &'static str) -> Self {
        Self {
            name: name.to_ascii_lowercase(),
            line,
        }
    }
}

/// Name of the fixture a lamp belongs to. Its light may hang well below a ceiling or stand
/// high on a pole, but it does not leave the spot. [`UNSEEN`] where there is none.
pub(super) fn fixture<'a>(w: &'a World, room: &Interior, lamp: &Lamp) -> &'a str {
    // What hangs right before a window is the light of its room.
    if super::windows::before(&room.homes, lamp.at) {
        return UNSEEN;
    }
    let [x, y, z] = lamp.at;
    let coals = |(kind, [a, b, _]): &(Plume, [f32; 3])| {
        *kind == Plume::Hearth && (x - a).hypot(y - b) < 3.2 * METRE
    };
    if room.plumes.iter().any(coals) {
        return "forge";
    }
    w.things
        .iter()
        .filter(|t| known(&t.tmpl).is_some())
        .filter_map(|t| {
            let [a, b, c] = t.position;
            let aside = (x - a).hypot(y - b);
            (aside < 1.8 * METRE && (z - c).abs() < 7.2 * METRE)
                .then_some((aside + 0.3 * (z - c).abs(), t.tmpl.as_str()))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(UNSEEN, |(_, name)| name)
}

/// The walls around an unseen light already carry it as paint. It is there for the people who walk
/// through and for the grain of the stone, so it gets this much more than the original gave it.
const LIFT: f32 = 1.6;

/// A light with nothing to be seen at its spot, as far and as bright as its author meant it.
fn as_authored(mut lamp: Lamp, author: &nil::Light) -> Lamp {
    let peak = author.colour.iter().copied().fold(0., f32::max).min(255.);
    // The original added its lights up on the screen, where half as bright is a quarter of the light.
    let there = author.intensity / LIGHT_SCALE as f32 * peak / 255.;
    lamp.power = lamp.power.min(LIFT * there * there / LAMPS);
    let reach = author.intensity / author.falloff.max(1e-3);
    lamp.radius = author.range.min(reach).clamp(60., 600.);
    lamp
}

/// `name` decides how the lamp burns and which lines of the look are meant for it.
pub(crate) fn dress(lamp: Lamp, name: &str, style: &Style) -> Light {
    let own = known(name).unwrap_or(HIDDEN);
    dressed(lamp, name, own, style.lamps, style)
}

fn dressed(lamp: Lamp, name: &str, own: Nature, all: Gain, style: &Style) -> Light {
    let gain = style.gain(all, name);
    // A flicker for all lamps is meant for the ones without a life of their own.
    let asked = style.gain(
        Gain {
            flicker: None,
            ..all
        },
        name,
    );
    let mut light = Light::from(lamp);
    light.power *= gain.power;
    light.reach *= gain.reach;
    light.colour = gain.colour.unwrap_or(light.colour);
    light.halo = own.halo * style.halos;
    light.size = own.size * METRE;
    light.flicker = asked.flicker.unwrap_or(match own.flicker {
        Flicker::Steady => gain.flicker.unwrap_or(light.flicker),
        alive => alive,
    });
    light
}

/// The sign, screen or seal a hidden lamp of the level hangs in front of.
fn sign<'a>(lamp: &Lamp, shining: &'a [Shining]) -> Option<&'a Shining> {
    let at = lamp.at.map(f64::from);
    shining
        .iter()
        .filter(|s| !burns(s.panel.kind) && s.panel.kind != PanelKind::Beam)
        .map(|s| (s.panel.distance(at), s))
        .filter(|(far, _)| *far < OWN)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, s)| s)
}

/// How far a colour is from grey, 0 to 1.
fn vivid(c: [f32; 3]) -> f32 {
    let top = c.iter().copied().fold(0., f32::max);
    let low = c.iter().copied().fold(1., f32::min);
    if top > 0. { 1. - low / top } else { 0. }
}

/// Green fire that throws orange light looks wrong. A lamp takes the colour of the flame or the
/// seal it stands in. Neon keeps the lamp of its level: a lit tube is nearly white in a picture.
fn in_its_colour(mut lamp: Lamp, shining: &[Shining]) -> Lamp {
    let at = lamp.at.map(f64::from);
    let own = shining
        .iter()
        .filter(|s| {
            matches!(
                s.panel.kind,
                PanelKind::Flame | PanelKind::Sigil | PanelKind::Alchemy
            )
        })
        .map(|s| (s.panel.distance(at), &s.panel))
        .filter(|(far, p)| *far < OWN && vivid(p.colour) > 0.6)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, panel)) = own {
        let same = |c: [f32; 3]| {
            let top = c.iter().copied().fold(1e-4, f32::max);
            c.map(|v| v / top)
        };
        let (new, old) = (same(panel.colour), same(lamp.colour));
        let apart = (0..3).map(|k| (new[k] - old[k]).abs()).fold(0., f32::max);
        if apart > 0.6 {
            lamp.colour = new;
        }
    }
    lamp
}

/// Fire and lamps, as opposed to signs, windows and everything else that shines.
fn burns(kind: PanelKind) -> bool {
    matches!(kind, PanelKind::Lamp | PanelKind::Flame)
}

/// How a shining surface that is no fire moves.
fn stir(kind: PanelKind) -> Flicker {
    match kind {
        PanelKind::Flame => Flicker::Flame,
        PanelKind::Lava => Flicker::Hearth,
        PanelKind::Neon => Flicker::Neon,
        PanelKind::Sigil | PanelKind::Alchemy | PanelKind::Blood => Flicker::Magic,
        PanelKind::Screen => Flicker::Screen,
        _ => Flicker::Steady,
    }
}

/// Whether a surface makes a lamp of its own. The level draws many windows dark: nobody is home.
fn throws(panel: &Panel) -> bool {
    let shown = panel.drawn >= 0.3 || panel.kind == PanelKind::Screen;
    shown && panel.strength() > 0.015 && panel.kind != PanelKind::Beam
}

/// The light a shining surface throws around itself. A flat one shines forward only.
fn thrown(name: &str, panel: &Panel, style: &Style) -> Light {
    let lamp = burns(panel.kind);
    let all = match (panel.kind, style.windows) {
        // The rooms of a street are lit in the colour the look gives them.
        (PanelKind::Window, Some(w)) => Gain {
            power: w.power,
            colour: Some(w.colour),
            ..Gain::default()
        },
        _ if lamp => style.lamps,
        _ => style.signs,
    };
    let strength = panel.strength() as f32 * panel.drawn.clamp(0.4, 1.);
    let way = panel.normal.map(|n| n as f32);
    let out = if panel.round { 0. } else { 0.25 * METRE };
    // What is nearly white in the picture of a lit tube is far more colourful around it.
    let tone = panel.colour.map(|c| if lamp { c } else { c.powf(1.7) });
    let bare = Lamp {
        cone: (!panel.round).then_some(Cone {
            direction: way,
            inner_cos: 0.75,
            outer_cos: 0.,
            spill: 0.,
            gain: 1.,
        }),
        at: std::array::from_fn(|k| panel.centre[k] as f32 + way[k] * out),
        radius: (8.5 * strength.sqrt()).clamp(1.6, 14.) * METRE,
        colour: tone,
        power: (0.30 + 0.12 * strength).min(0.9) * if lamp { 1.2 } else { 1. },
        wick: false,
        enclosed: false,
    };
    let gain = style.gain(all, name);
    let mut light = Light::from(bare);
    light.power *= gain.power;
    light.reach *= gain.reach;
    light.colour = gain.colour.unwrap_or(light.colour);
    light.size = ((panel.area / std::f64::consts::PI).sqrt() as f32).clamp(0.05, 1.5) * METRE;
    light.halo = style.halos * if lamp { 0.8 } else { 0.5 };
    light.flicker = gain.flicker.unwrap_or(stir(panel.kind));
    light
}

/// Lamps for everything that shines without one. Neighbours of one kind become one lamp.
fn made(lamps: &[Lamp], shining: &[Shining], style: &Style) -> Vec<(Label, Light)> {
    let mut alone: Vec<Shining> = Vec::new();
    for s in shining.iter().filter(|s| throws(&s.panel)) {
        let p = &s.panel;
        let lit = |l: &Lamp| p.distance(l.at.map(f64::from)) < OWN;
        if lamps.iter().any(lit) || style.removed(p.centre.map(|c| c as f32)) {
            continue;
        }
        let along = |q: &Panel| (0..3).map(|k| p.normal[k] * q.normal[k]).sum::<f64>();
        let joins = |o: &&mut Shining| {
            o.name == s.name
                && o.panel.round == p.round
                && (p.round || along(&o.panel) > 0.9)
                && o.panel.distance(p.centre) < TOGETHER
        };
        if let Some(o) = alone.iter_mut().find(joins) {
            let share = p.strength() / (p.strength() + o.panel.strength());
            for k in 0..3 {
                o.panel.centre[k] += (p.centre[k] - o.panel.centre[k]) * share;
            }
            o.panel.area += p.area;
        } else {
            alone.push(s.clone());
        }
    }
    let line = |kind| match kind {
        PanelKind::Window if style.windows.is_some() => "windows",
        _ if burns(kind) => "lamps",
        _ => "signs",
    };
    alone
        .iter()
        .map(|s| {
            let light = thrown(&s.name, &s.panel, style);
            (Label::new(&s.name, line(s.panel.kind)), light)
        })
        .collect()
}

/// The lights of a level. Where many of them shine on the same floor each gives less than it could.
pub(super) fn lights(
    w: &World,
    room: &Interior,
    shining: &[Shining],
    painted: &Painted,
    paint: &[Option<Point>],
) -> Vec<Light> {
    // What a look adds or turns up counts in full, so that a line in it does what it says.
    let bare = |style| {
        let all = labelled(w, room, shining, style).into_iter();
        all.map(|(_, light)| light).collect::<Vec<_>>()
    };
    let mut all = bare(&room.style);
    let mut before = bare(&unlifted(&room.style));
    before.truncate(all.len() - room.style.lights.len().min(all.len()));
    let shares = crowd::shares(&before, painted, paint);
    for (light, share) in all.iter_mut().zip(shares) {
        light.power *= share;
    }
    all
}

/// The same look with every lamp as strong as it comes.
fn unlifted(style: &Style) -> Style {
    let mut style = style.clone();
    let kinds = style.kinds.iter_mut().map(|k| &mut k.gain);
    for gain in kinds.chain([&mut style.lamps, &mut style.signs]) {
        // What is switched off stays off.
        if gain.power > 0. {
            gain.power = 1.;
        }
    }
    if let Some(windows) = &mut style.windows {
        windows.power = 1.;
    }
    style
}

/// The label of every light in the list of a room, in the order of the list.
pub(crate) fn labels(w: &World, room: &Interior, shining: &[Shining]) -> Vec<Label> {
    let all = labelled(w, room, shining, &room.style).into_iter();
    all.map(|(label, _)| label).collect()
}

fn labelled(w: &World, room: &Interior, shining: &[Shining], style: &Style) -> Vec<(Label, Light)> {
    let shining = &super::windows::shown(shining, &room.homes);
    let authors = w.level.sectors.iter().flat_map(|s| &s.lights);
    // Points and cones fade evenly. The rare third kind falls off with the square of the distance.
    let authors: Vec<_> = authors.filter(|l| l.light_type < 2).collect();
    let own = room.lamps.iter().filter(|l| !style.removed(l.at));
    let own = own.map(|l| {
        let lamp = in_its_colour(*l, shining);
        let name = fixture(w, room, l);
        match sign(l, shining).filter(|_| known(name).is_none()) {
            Some(s) => {
                let nature = Nature {
                    flicker: stir(s.panel.kind),
                    size: 0.4,
                    ..HIDDEN
                };
                let light = dressed(lamp, &s.name, nature, style.signs, style);
                (Label::new(&s.name, "signs"), light)
            }
            None => {
                let author = authors.iter().filter(|_| name == UNSEEN);
                let author = author.copied().find(|a| a.position == l.at);
                let lamp = author.map_or(lamp, |a| as_authored(lamp, a));
                (Label::new(name, "lamps"), dress(lamp, name, style))
            }
        }
    });
    let added = style.lights.iter();
    let added = added.map(|l| (Label::new("look", "look"), Light::from(l)));
    own.chain(made(&room.lamps, shining, style))
        .take(render::lights::FIXED - style.lights.len().min(render::lights::FIXED))
        .chain(added)
        .collect()
}

/// Whether a thing of this name gives light.
pub(crate) fn glows(name: &str) -> bool {
    known(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::super::{Place, geometry};
    use super::*;
    use render::lights::Table;
    use std::{collections::BTreeMap, slice::from_ref};
    use vtm_game::world::Install;

    #[test]
    fn a_look_without_its_lifts_keeps_the_rest() {
        let style = look(
            "look t\n lamps 3 1.2 candle\n signs 2\n kind tube 4\n kind bulb 0\n windows 0.4 #ffffff 2\n",
        );
        let bare = unlifted(&style);
        assert_eq!((bare.lamps.power, bare.lamps.reach), (1., 1.2));
        assert_eq!(bare.lamps.flicker, style.lamps.flicker);
        assert_eq!(bare.signs.power, 1.);
        assert_eq!([0, 1].map(|i| bare.kinds[i].gain.power), [1., 0.]);
        assert_eq!(bare.windows.unwrap().power, 1.);
    }

    fn look(text: &str) -> Style {
        let mut all = BTreeMap::new();
        render::style::read(text, &mut all).unwrap();
        all.remove("t").unwrap()
    }
    const LAMP: Lamp = Lamp {
        cone: None,
        at: [0.; 3],
        radius: 200.,
        colour: [1., 0.5, 0.2],
        power: 1.,
        wick: true,
        enclosed: false,
    };

    #[test]
    fn fixtures_burn_in_their_own_way() {
        let plain = Style::default();
        let candle = dress(LAMP, "candleflame", &plain);
        assert_eq!(candle.flicker, Flicker::Candle);
        assert_eq!((candle.power, candle.reach, candle.halo), (1., 200., 0.));
        assert_eq!(known("flamemedium").unwrap().flicker, Flicker::Flame);
        assert_eq!(known("walllampsbrothel").unwrap().flicker, Flicker::Steady);
        assert_eq!(known("chair"), None);
        // A hidden light keeps the flicker the level gave it and never glows in the air.
        let bright = look("look t\n halos 2\n");
        let hidden = dress(LAMP, UNSEEN, &bright);
        assert_eq!((hidden.flicker, hidden.halo), (Flicker::Flame, 0.));
        assert_eq!(dress(LAMP, "candleflame", &bright).halo, 1.);
    }

    #[test]
    fn a_light_nobody_sees_burns_as_its_author_meant() {
        let author = |intensity, falloff, range, grey| nil::Light {
            colour: [grey; 3],
            intensity,
            falloff,
            range,
            ..Default::default()
        };
        let strong = Lamp { power: 9., ..LAMP };
        let full = as_authored(strong, &author(392., 1., 400., 255.));
        assert!((full.power * LAMPS - LIFT).abs() < 1e-4);
        assert_eq!(full.radius, 392.);
        // Half as bright on the screen is a quarter of the light.
        for half in [author(196., 1., 400., 255.), author(392., 1., 400., 127.5)] {
            assert!((as_authored(strong, &half).power * 4. - full.power).abs() < 1e-4);
        }
        // Its range ends it where the falloff would not, and it never outshines a lamp that is seen.
        assert_eq!(
            as_authored(strong, &author(300., 0.4, 500., 255.)).radius,
            500.
        );
        assert_eq!(
            as_authored(LAMP, &author(2000., 1., 500., 255.)).power,
            LAMP.power
        );
    }

    #[test]
    fn a_look_changes_the_lamps_it_names() {
        let style = look("look t\n lamps 2 1.5 tube\n kind candle 3 0.5 #ff0000 magic\n");
        let tube = dress(LAMP, "lightfluorescent_lit", &style);
        assert_eq!((tube.power, tube.reach), (2., 300.));
        assert_eq!(tube.flicker, Flicker::Tube);
        // A torch among the tubes still burns like a torch.
        assert_eq!(dress(LAMP, "torch1", &style).flicker, Flicker::Flame);
        let candle = dress(LAMP, "candleflame", &style);
        assert_eq!((candle.power, candle.reach), (6., 150.));
        assert_eq!(candle.flicker, Flicker::Magic);
        assert_eq!(candle.colour, [1., 0., 0.]);
    }

    fn shines(kind: PanelKind, name: &str, at: [f64; 3], colour: [f32; 3]) -> Shining {
        let panel = Panel {
            centre: at,
            normal: [0., 1., 0.],
            round: false,
            axis: [1., 0., 0.],
            half: [30., 30.],
            area: 1.2,
            colour,
            power: 1.,
            drawn: 1.,
            reach: 0.,
            floor: -100.,
            style: None,
            kind,
            material: name.into(),
            sector: 0,
        };
        Shining {
            name: name.into(),
            panel,
        }
    }

    #[test]
    fn green_fire_throws_green_light() {
        let flame = shines(PanelKind::Flame, "greenflame", [10., 0., 0.], [0., 1., 0.7]);
        assert_eq!(in_its_colour(LAMP, from_ref(&flame)).colour, [0., 1., 0.7]);
        // The next flame but one is somebody else's.
        let mut far = flame.clone();
        far.panel.centre[0] = 4. * METRE as f64;
        assert_eq!(in_its_colour(LAMP, &[far]).colour, LAMP.colour);
        // Warm fire next to a warm lamp and a sign change nothing.
        let warm = shines(
            PanelKind::Flame,
            "candleflame",
            [10., 0., 0.],
            [1., 0.6, 0.1],
        );
        let neon = shines(PanelKind::Neon, "bar", [10., 0., 0.], [0., 0., 1.]);
        assert_eq!(in_its_colour(LAMP, &[warm, neon]).colour, LAMP.colour);
    }

    #[test]
    fn what_shines_alone_becomes_a_lamp() {
        let style = look("look t\n lamps 3\n signs 2 1 neon\n");
        let neon = shines(PanelKind::Neon, "bar", [0.; 3], [1., 0.5, 0.]);
        let made_of = |lamps: &[Lamp], s: &[Shining]| {
            let all = made(lamps, s, &style).into_iter();
            all.map(|(_, light)| light).collect::<Vec<_>>()
        };
        let [light] = made_of(&[], from_ref(&neon))[..] else {
            panic!("one sign, one lamp");
        };
        // It stands in front of the sign, shines away from it and is more colourful than the tube.
        assert!(light.at[1] > 10. && light.cone.unwrap().direction == [0., 1., 0.]);
        assert_eq!((light.colour[0], light.flicker), (1., Flicker::Neon));
        assert!(light.colour[1] < 0.4 && light.power > 0.8);
        // The lamp of the level is enough, and so is one lamp for two halves of a sign.
        assert!(made_of(&[LAMP], from_ref(&neon)).is_empty());
        let mut half = neon.clone();
        half.panel.centre[0] = 60.;
        let both = made_of(&[], &[neon.clone(), half]);
        assert!(both.len() == 1 && (both[0].at[0] - 30.).abs() < 1.);
        assert!(both[0].reach > light.reach);
        // Two sides of a street stay two, and beams and dark windows make none.
        let mut across = neon.clone();
        across.panel.normal = [0., -1., 0.];
        assert_eq!(made_of(&[], &[neon.clone(), across]).len(), 2);
        let beam = shines(PanelKind::Beam, "ray", [0.; 3], [1.; 3]);
        let mut dark = shines(PanelKind::Window, "pane", [0.; 3], [1.; 3]);
        dark.panel.drawn = 0.1;
        assert!(made_of(&[], &[beam, dark]).is_empty());
    }

    #[test]
    fn lit_windows_take_the_colour_of_the_street() {
        let pane = shines(PanelKind::Window, "pane", [0.; 3], [0.5, 0.6, 1.]);
        let street = look("look t\n signs 3\n windows 0.3 #ff0000 0.5\n");
        let own = thrown("pane", &pane.panel, &look("look t\n signs 3\n"));
        let lit = thrown("pane", &pane.panel, &street);
        assert_eq!((lit.colour, lit.flicker), ([1., 0., 0.], Flicker::Steady));
        assert!(own.colour[2] == 1. && own.power > 5. * lit.power);
    }

    #[test]
    fn a_light_tells_the_line_that_is_meant_for_it() {
        let label = |kind, text| {
            let sign = shines(kind, "Bar", [0.; 3], [1.; 3]);
            made(&[], &[sign], &look(text)).remove(0).0
        };
        let plain = "look t\n signs 2\n";
        assert_eq!(label(PanelKind::Neon, plain), Label::new("bar", "signs"));
        assert_eq!(label(PanelKind::Flame, plain).line, "lamps");
        assert_eq!(label(PanelKind::Window, plain).line, "signs");
        let street = "look t\n windows 0.3 #ff0000 0.5\n";
        assert_eq!(label(PanelKind::Window, street).line, "windows");
    }

    #[test]
    fn a_hidden_lamp_belongs_to_the_sign_before_it() {
        let neon = shines(PanelKind::Neon, "bar", [0., 0., 60.], [1., 0., 1.]);
        let candle = shines(PanelKind::Flame, "candleflame", [0.; 3], [1., 0.6, 0.1]);
        let all = [candle, neon];
        assert_eq!(sign(&LAMP, &all).unwrap().name, "bar");
        assert!(sign(&LAMP, &all[..1]).is_none());
    }

    /// Cells with lamps, cells with no room for another, and how much light the full ones leave
    /// out: together and in the worst one, in percent.
    fn crowding(table: &Table) -> (usize, usize, (f32, f32)) {
        let used = table.cells.iter().filter(|c| c[0] > 0).count();
        let (mut full, mut lost, mut all, mut worst) = (0, 0., 0., 0_f32);
        for (i, _) in table.cells.iter().enumerate().filter(|(_, c)| c[15] > 0) {
            full += 1;
            let [x, y, _] = table.size.map(|s| s as usize);
            let at = [i % x, i / x % y, i / x / y];
            let p = std::array::from_fn(|k| table.corner[k] + (at[k] as f32 + 0.5) * table.cell);
            let light = |l: &Light| {
                let d: [f32; 3] = std::array::from_fn(|k| p[k] - l.at[k]);
                l.power * l.aim(d) * l.fade(d.iter().map(|c| c * c).sum::<f32>().sqrt())
            };
            let whole: f32 = table.lights.iter().map(light).sum();
            let ours: f32 = table.near(p).map(light).sum();
            // A cell with next to no light has nothing to lose.
            if whole > 0.002 {
                worst = worst.max(1. - ours / whole);
            }
            all += whole;
            lost += whole - ours;
        }
        (
            used,
            full,
            (100. * lost / f32::max(all, 1e-6), 100. * worst),
        )
    }

    /// Prints what every installed level hands to the light pass: VTM_DATA=<Data>.
    #[test]
    #[ignore = "needs an installed game"]
    fn lights_of_every_level() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let mut install = Install::open(std::path::Path::new(&data)).unwrap();
        let mut slowest = (0., String::new());
        for level in &install.res.list(&install.fs, b"Levels", b"nil") {
            let name = String::from_utf8_lossy(level).to_ascii_lowercase();
            let Ok(w) = install.developer_start(level, None, 0) else {
                continue;
            };
            let shining = crate::scene3d::glow::shining(&install, &mut Default::default(), &w);
            let paint = crate::scene3d::glow::paint(&install, &w);
            let (room, painted) = geometry(&w, Place::at(&w), &shining, &paint);
            let start = std::time::Instant::now();
            let found = lights(&w, &room, &shining, &painted, &paint);
            let took = start.elapsed().as_secs_f64() * 1000.;
            let whole = labelled(&w, &room, &shining, &room.style);
            let mut kept = found
                .iter()
                .zip(&whole)
                .map(|(a, (_, b))| a.power / b.power);
            let mut kept = kept.by_ref().collect::<Vec<_>>();
            kept.sort_by(f32::total_cmp);
            let part = |q: usize| kept.get(kept.len() * q / 100).copied().unwrap_or(1.);
            assert!(
                found.len() <= render::lights::FIXED,
                "{name} has {}",
                found.len()
            );
            let mut names = std::collections::BTreeMap::<&str, u32>::new();
            for lamp in &room.lamps {
                *names.entry(fixture(&w, &room, lamp)).or_default() += 1;
            }
            let table = Table::new(room.bounds, found);
            let (used, full, lost) = crowding(&table);
            println!(
                "{name} {} lamps keep {:.2} {:.2} {:.2} {took:.0} ms cells {} used {used} \
                 full {full} lost {:.1}% worst {:.0}% {names:?}",
                table.lights.len(),
                part(5),
                part(50),
                part(95),
                table.cells.len(),
                lost.0,
                lost.1,
            );
            if took > slowest.0 {
                slowest = (took, name);
            }
        }
        println!("Slowest {slowest:?}");
    }
}
