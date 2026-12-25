//! Contributions from placed light fixtures and architectural spill.
//! Shared by the chronicle, the detached viewer and the original runtime.
use super::{Interior, Lamp, World};

// Off variants and scenery props deliberately have no entry here. In the
// sewers orange and red sprites mark the few lit cages among the empty ones.
// Positions refer to bulbs, not to the base of a pole or the ceiling pivot.
pub(super) fn bulb(map: &str, template: &str, mut at: super::Point) -> Option<Lamp> {
    let service = map.starts_with("n1_sew");
    let (rise, radius, power, colour) = match template {
        "lightfluorescent_lit" if service => (-26., 473., 1.18, [0.58, 1., 0.81]),
        "lightfluorescent_lit" => (-24., 418., 1.02, [0.72, 0.94, 1.]),
        "lighthallide_lit" | "lightfloodlight_lit" | "lightcaged_lit"
            if map.starts_with("n1_fac") =>
        {
            return None;
        } // high factory roof
        "lighthallide_lit" if service => (-21., 469., 1.07, [0.65, 0.88, 1.]),
        "lighthallide_lit" => (-23., 441., 1.03, [0.86, 0.92, 1.]),
        "lightfloodlight_lit" => (-32., 537., 1.16, [1., 0.83, 0.54]),
        "lightcaged_lit" if map == "n1_dock" => (-24., 499., 1.23, [1., 0.55, 0.26]),
        "lightcaged_lit" => (-16., 324., 0.94, [1., 0.57, 0.24]),
        "halo_small_orange" => (0., 290., 0.94, [1., 0.43, 0.095]),
        "halo_small_red" => (0., 315., 1.09, [1., 0.069, 0.026]),
        "halo_medium_white" => (-12., 400., 0.92, [0.98, 0.93, 0.78]),
        "halo_small_white" if map == "l1_curi" => (-8., 217., 0.71, [1., 0.69, 0.39]),
        "halo_small_white" if map != "n1_devn" => (-8., 282., 0.81, [0.82, 0.95, 1.]),
        "streetlight1_l" if map == "n1_dock" => (273., 589., 1.58, [1., 0.55, 0.22]),
        "streetlight1_l" | "streetlight2_l" => (243., 520., 1.41, [1., 0.65, 0.34]),
        "streetlightny" => (388., 716., 1.61, [1., 0.74, 0.45]),
        "lamp2_l" => (15., 264., 0.82, [1., 0.69, 0.41]),
        "labwalllight1" | "labwalllight2" => (-11., 374., 0.89, [0.59, 0.83, 1.]),
        "labdesklamp2" | "labdesklamp3" => (28., 171., 0.72, [0.68, 1., 0.90]),
        "walllampsbrothel" => (43., 278., 0.97, [1., 0.38, 0.30]),
        "stainedglasslampsb" => (94., 325., 1.08, [1., 0.53, 0.30]),
        "stainedglasslampbs" => (54., 398., 1.04, [1., 0.77, 0.42]),
        "chandelier3_lite" => (-24., 488., 1.24, [1., 0.73, 0.37]),
        "tremerelamp1" | "tremerelamp2" | "tremerelamp3" => (-12., 266., 0.94, [0.14, 0.89, 0.81]),
        "lanterngoldenlane" => (0., 351., 1.13, [1., 0.55, 0.19]),
        "firewoodlit" | "firewoodlit2" | "firewoodlit3" => (61., 395., 1.32, [1., 0.32, 0.065]),
        _ => return None,
    };
    at[2] += rise;
    Some(Lamp {
        at,
        radius,
        power,
        colour,
        cone: None,
        wick: template.starts_with("firewood"),
        enclosed: false,
    })
}

pub(super) fn special(w: &World, map: &str, room: &mut Interior) {
    // The factory hallides hang up to a full storey above the floor.
    // Use the fixture locations for spill below the hanging housings.
    if map.starts_with("n1_fac") {
        for t in &w.things {
            let (radius, power, drop, colour) = match t.tmpl.as_str() {
                "lighthallide_lit" if map == "n1_fac1" => (692., 1.62, 239., [0.87, 0.96, 1.]),
                "lighthallide_lit" => (616., 1.24, 126., [0.87, 0.96, 1.]),
                "lightfloodlight_lit" => (440., 1.02, 48., [1., 0.88, 0.61]),
                "lightcaged_lit" => (314., 0.88, 34., [1., 0.65, 0.38]),
                _ => continue,
            };
            let [x, y, z] = t.position;
            room.lamps.push(Lamp {
                at: [x, y, z - drop],
                radius,
                power,
                cone: None,
                wick: false,
                enclosed: false,
                colour,
            });
        }
    }
    // The gargoyle sconces have no wick actor. Cast their reflected light
    // past the column face. FLS2's chandelier flames sit six floors above
    // their pool of spill, FLS3's living vault has no ordinary lamps.
    if map.starts_with("n1_fls") {
        let floor = map;
        // Diffuse light in the aisles between the fixtures. Fixed to the
        // vaults so walls, cover and passing actors share the same shadow.
        let vaults: &[[f32; 3]] = match floor {
            "n1_fls1" => &[
                [-1740., 952., 171.],
                [-1208., 865., 173.],
                [-1381., 1092., 165.],
                [-1010., 641., 138.],
                [-1688., 1443., 167.],
                [-1560., -86., 165.],
                [1674., 313., 356.],
                [1686., -327., 345.],
                [-261., -1589., 156.],
                [-309., -2230., 139.],
            ],
            "n1_fls2" => &[
                [801., 2790., 42.],
                [-533., 2292., 31.],
                [-1650., 2500., 16.],
                [-2172., 170., 35.],
                [-1033., 333., 16.],
                [315., 632., 23.],
                [655., -272., 28.],
                [737., -1296., 44.],
            ],
            _ => &[
                [588., -2888., 87.],
                [1398., -2421., 96.],
                [2197., 2390., 106.],
                [2608., 495., 143.],
                [-108., 2437., 92.],
            ],
        };
        for &at in vaults {
            room.lamps.push(Lamp {
                at,
                radius: 838.,
                power: 1.72,
                cone: None,
                wick: false,
                enclosed: false,
                colour: [0.88, 0.86, 1.],
            });
        }
        for t in &w.things {
            let [x, y, z] = t.position;
            let (at, radius, power, colour) = match t.tmpl.as_str() {
                "cfgargoylelight1" => {
                    let dx = if floor == "n1_fls1" {
                        if x > 0. { -87. } else { 87. }
                    } else {
                        0.
                    };
                    ([x + dx, y, z + 44.], 625., 1.16, [0.78, 0.87, 1.])
                }
                "tripodcandlestick1" => ([x, y, z + 122.], 486., 0.93, [1., 0.61, 0.32]),
                "chandelier3" => ([x, y, z - 319.], 657., 1.48, [1., 0.77, 0.59]),
                "cfcorpsecolumn1" | "cfcorpsecolumn2" | "cfcorpsecolumn3" | "cfcorpsecolumn4"
                | "cfcorpsecolumn5" => ([x + 62., y, z + 138.], 526., 0.91, [1., 0.48, 0.44]),
                "cfstalagtite1" | "cfstalagtite2" | "cfstalagtite4" if floor != "n1_fls1" => {
                    ([x, y, z.clamp(61., 219.)], 622., 1.12, [0.72, 0.81, 1.])
                }
                _ => continue,
            };
            room.lamps.push(Lamp {
                at,
                radius,
                power,
                cone: None,
                wick: false,
                enclosed: false,
                colour,
            });
        }
    }
    // Dev Null's fluorescent fixtures and CRT rack mark the haven and the
    // stairs on the opposite side of the apartment.
    if map == "n1_devn" {
        for t in w.things.iter().filter(|t| {
            matches!(
                t.tmpl.as_str(),
                "halo_small_white" | "devnullrack" | "saveankh"
            )
        }) {
            let rack = t.tmpl == "devnullrack";
            let [x, y, z] = t.position;
            room.lamps.push(Lamp {
                at: if rack {
                    [x + 97., y - 28., z + 111.]
                } else {
                    [x, y, z - 15.]
                },
                radius: if rack { 272. } else { 334. },
                power: if rack { 1.18 } else { 0.95 },
                cone: None,
                wick: false,
                enclosed: false,
                colour: if rack {
                    [0.21, 0.87, 1.]
                } else {
                    [0.87, 0.95, 1.]
                },
            });
        }
    }
}
pub(super) fn finish(w: &World, map: &str, room: &mut Interior) {
    if matches!(
        w.scene_stem.as_deref(),
        Some("egnt_25_1" | "oldt_25_1" | "vysm_25_1")
    ) {
        // Ash scatters firelight above the barricades. Retain the player's fog and fire settings.
        room.palette.haze = [0.144, 0.102, 0.119];
        room.palette.density *= 1.53;
        for l in &mut room.lamps {
            if l.radius >= 380. && l.colour[0] > l.colour[2] * 1.7 {
                l.radius *= 1.24;
                l.power *= 1.19;
            }
        }
    }
    if matches!(map, "l1_soc3" | "l1_soc2" | "l1_soc1") {
        for lamp in &mut room.lamps {
            if !lamp.wick && lamp.colour[0] <= 1.28 * lamp.colour[2] {
                lamp.colour = [0.78, 0.96, 1.0];
                lamp.power *= 1.08;
            }
        }
    }
    for lamp in &mut room.lamps {
        if map == "l1_ten1" && !lamp.wick {
            lamp.colour = if lamp.colour[0] >= lamp.colour[2] {
                [1., 0.19, 0.35]
            } else {
                [0.26, 0.54, 1.]
            };
            lamp.power *= 1.24;
        } else if matches!(map, "l1_east" | "l1_west") && lamp.colour[0] > lamp.colour[2] * 1.3 {
            lamp.radius *= 1.12;
            lamp.power *= 1.11;
        }
    }
}
