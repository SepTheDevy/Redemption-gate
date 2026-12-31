//! The figure on its ring with the worn places around it and what its weapons
//! do. It turns under the pointer; the places take, give and open their lists.
use super::*;
use crate::gate::ui::{
    look::{Feel, Item as Thing, WORN},
    windows::kinds::{figure as figure_of, place as place_of, sign},
};

/// The least height that holds everything.
pub const LEAST: f32 = 292.;
/// Width and height of the live picture. Its lens is made for this shape.
const SHAPE: f32 = 0.7;
/// Where the camera of the figure sees the ground below it, in heights of the
/// picture from its middle and its upper edge.
const GROUND: Point = [0.028, 0.84];
/// The ring around the feet: half its width in heights of the picture, and how
/// flat a circle on the ground looks from there.
const RING: [f32; 2] = [0.27, 0.373];
/// The marble of the window, for the edges of the picture.
pub const STONE: u32 = 0xff100e16;

/// Where everything stands in the middle of the window.
struct Plan {
    /// Side of a place.
    side: f32,
    places: Vec<(Slot, Point)>,
    figure: Rect,
    /// Upper edge of the row of the weapons.
    row: f32,
    gap: f32,
    outfits: outfits::Stand,
}
fn plan([x, y, w, h]: Rect) -> Plan {
    use Slot::*;
    let words = 50.;
    // Five places above each other, or three on both sides if it is low.
    let side = ((h - words) / 7.72).floor();
    let tall = side >= 46.;
    let side = if tall { side } else { (h - words) / 4.72 };
    let side = side.floor().clamp(44., WORN);
    let step = (side * 1.2).round();
    let gap = step - side;
    let row = (y + h - words - side).round();
    let right = x + w - side;
    let at = |k: usize| y + step * k as f32;
    let places = if tall {
        vec![
            (Head, [x, at(0)]),
            (Neck, [x, at(1)]),
            (Body, [x, at(2)]),
            (Hands, [x, at(3)]),
            (Feet, [x, at(4)]),
            (Ring, [right, at(3)]),
        ]
    } else {
        vec![
            (Head, [x, at(0)]),
            (Neck, [x, at(1)]),
            (Body, [x, at(2)]),
            (Hands, [right, at(0)]),
            (Ring, [right, at(1)]),
            (Feet, [right, at(2)]),
        ]
    };
    let high = row - 10. - y;
    let wide = high * SHAPE;
    Plan {
        side,
        places,
        figure: [x + (w - wide) / 2., y, wide, high],
        row,
        gap,
        outfits: if tall {
            // They fill what is free above the ring.
            let (middle, head) = (right + side / 2., 26.);
            let one = (step * 3. - gap - head) / 3.;
            let wide = (one - 10.).clamp(28., 44.).round();
            let one = one.min(wide + 14.).round();
            let first = y + head + wide / 2.;
            outfits::Stand {
                at: [0., 1., 2.].map(|n| [middle, first + one * n]),
                wide,
                head: Some([middle - side / 2. - 8., y, side + 16., 21.]),
            }
        } else {
            // All places are taken: they stand close beside them.
            let (middle, wide) = (right - 8. - 13., 26.);
            outfits::Stand {
                at: [0., 1., 2.].map(|n| [middle, y + 15. + 32. * n]),
                wide,
                head: None,
            }
        },
    }
}

/// Draws it all and says where the figure stands, in real pixels.
/// Only what stands in the part that is `seen` can be clicked.
pub fn show(
    g: &Gate,
    p: &mut Paint<'_, '_>,
    mine: &State,
    r: Rect,
    seen: Point,
    who: Person,
) -> Option<Rect> {
    let plan = plan(r);
    let [x, _, w, _] = r;
    let (side, gap) = (plan.side, plan.gap);
    let niche = figure(p, &plan, r, seen);
    let right = x + w - side;
    let row = plan.row;
    let hands = [
        (Slot::Main, [x, row]),
        (Slot::Off, [x + side + gap, row]),
        (Slot::Ranged, [right - side - gap, row]),
    ];
    for (slot, [a, b]) in plan.places.iter().copied().chain(hands) {
        if sees(seen, b, side) {
            place(g, p, mine, [a, b, side, side], who, slot);
        }
    }
    outfits::show(p, mine, &plan.outfits, seen);
    if let Some(f) = &mine.facts {
        if sees(seen, row, side) {
            ammo(p, f, [right, row, side, side]);
        }
        if sees(seen, row + side + 6., 44.) {
            weapons(p, mine, f, [x, row + side + 6., w, 44.]);
        }
    }
    // Several things can only go into a bag. One word says it for all places.
    let many = p.carries_items() && p.ui.picked.keys.len() > 1;
    let all = [x - 4., r[1] - 4., w + 8., r[3] + 8.];
    if many && p.over(all) {
        // The word at the pointer says the same.
        p.fill(all, 0xbd060508);
    } else if many {
        p.closed(all, "Drag one item to equip it");
    }
    niche
}

fn place(g: &Gate, p: &mut Paint<'_, '_>, mine: &State, r: Rect, who: Person, slot: Slot) {
    g.items_worn_place(p, r, who, slot);
    let trial = mine.trial.as_ref().filter(|_| p.ui.carry.is_none());
    let new = trial.and_then(|t| t.place(slot));
    if let Some(Some(shown)) = new {
        // What the outfit under the pointer has here.
        let look = match shown {
            Shown::Thing(icon, tone) => Thing::new(icon, tone),
            Shown::Nothing => Thing::empty(Some(place_of(slot))),
        };
        p.thing(r, &look, Feel::default());
    } else if g.items_worn(who, slot).is_some() {
        p.garnet(r[0] + r[2] - 10., r[1] + 10., 4.5);
    }
    let one = p.one();
    if mine.open == Some(slot) {
        p.around(r, 0., 2., IVORY);
    } else if new.is_some() {
        // Where the thing under the pointer would go.
        p.around(r, one, 1., SILVER);
    }
}

/// The live figure, or its empty niche while it is not painted yet.
fn figure(p: &mut Paint<'_, '_>, plan: &Plan, r: Rect, seen: Point) -> Option<Rect> {
    let [x, y, w, h] = plan.figure;
    let middle = x + w / 2.;
    let feet = [middle + h * GROUND[0], y + h * GROUND[1]];
    if p.c.has_figure() {
        let whole = [x, y, w, h].map(|n| n.round() as i32);
        p.c.figure(whole);
        p.c.vignette(whole, (w * 0.2) as i32, STONE);
    } else {
        p.halo([middle, y + h * 0.5], h * 0.5, SILVER, 0.07);
    }
    let [wide, flat] = [h * RING[0], RING[1]];
    oval(p, feet, [wide, wide * flat], 1.5, SILVER);
    oval(p, feet, [wide * 0.95, wide * 0.95 * flat], 1., RIM);
    // Only the free ground between the places turns the figure.
    let edge = plan.side + 8.;
    let free = [r[0] + edge, y, r[2] - 2. * edge, h];
    if sees(seen, y, h) {
        p.put(free, NICHE, Traits::SLIDE | Traits::TIP);
    }
    let real = p.c.area([x, y, w, h]);
    Some([real[0], real[1], real[2], real[3]])
}
/// The ring it stands on. The far half is dimmer, as if behind the feet.
fn oval(p: &mut Paint<'_, '_>, [x, y]: Point, [a, b]: [f32; 2], thick: f32, c: u32) {
    const PARTS: usize = 40;
    let point = |k: usize| {
        let t = k as f32 / PARTS as f32 * std::f32::consts::TAU;
        [x + a * t.cos(), y + b * t.sin()]
    };
    let one = p.c.hair();
    for k in 0..PARTS {
        let near = k < PARTS / 2;
        let c = if near {
            c
        } else {
            c & 0x00ff_ffff | 0x7000_0000
        };
        let (from, to) = (point(k), point(k + 1));
        let (from, to) = (p.c.at(from[0], from[1]), p.c.at(to[0], to[1]));
        p.c.frame().line(from, to, thick * one, one, c);
    }
}

/// Arrows and rounds have no place of their own: a shot takes them from the
/// bag.
fn ammo(p: &mut Paint<'_, '_>, f: &facts::Facts, r: Rect) {
    let look = match f.ammo {
        (item, 0) => Thing::empty(sign(item)),
        (item, n) => Thing::new(item.icon(), Default::default()).count(n),
    };
    let feel = p.feel(ARROWS);
    p.thing(r, &look, feel);
    p.put(r, ARROWS, Traits::TIP);
}

/// A number that stays, or the old and the new one. Returns where it ends.
/// `brief` leaves the old number out.
fn step(p: &mut Paint<'_, '_>, [x, y, w, h]: Rect, now: f32, then: f32, brief: bool) -> f32 {
    let (a, b) = (figure_of(now), figure_of(then));
    if (now - then).abs() < 0.01 {
        return p.say([x, y, w, h], &a, strong(16., IVORY));
    }
    let (tint, arrow) = match then > now {
        true => (MINT, Sign::Rise),
        false => (RED, Sign::Fall),
    };
    if brief {
        return p.say([x, y, w, h], &b, strong(16., tint));
    }
    let at = p.say([x, y, w, h], &a, plain(16., SILVER)) + 3.;
    p.c.sign(arrow, [at, y + 3., 15., 15.], tint);
    p.say([at + 18., y, x + w - at - 18., h], &b, strong(16., tint))
}

/// What the weapons do, with the change while something is compared.
fn weapons(p: &mut Paint<'_, '_>, mine: &State, f: &facts::Facts, [x, y, w, h]: Rect) {
    let half = (w - 16.) / 2.;
    let trial = mine.trial.as_ref();
    // An outfit without a bow puts it away.
    let away = trial.and_then(|t| t.place(Slot::Ranged)) == Some(Some(Shown::Nothing));
    let sides = [Some(&f.melee), f.bow.as_ref().filter(|_| !away)];
    for (n, weapon) in sides.into_iter().enumerate() {
        let at = x + (half + 16.) * n as f32;
        let arm = trial.and_then(|t| t.arms[n].as_ref());
        let numbers = arm.map(|a| &a.numbers);
        let name = match (weapon, n) {
            (Some(w), _) => w.name,
            (None, 0) => "Bare hands",
            _ => "No bow",
        };
        let tint = if weapon.is_some() { LABEL } else { OFF };
        p.say([at, y, half, 21.], name, plain(16., tint));
        // Another weapon may do another kind of damage.
        let other = arm.and_then(|a| a.kind);
        let kind = other.or(weapon.map(|w| w.kind)).unwrap_or("damage");
        // Two changes and a long word do not fit beside the bow: then the
        // damage shows its new number alone.
        let long: f32 = [(0, "dice,"), (1, kind)]
            .into_iter()
            .map(|(of, word)| {
                let number = |n: f32| p.wide(&figure_of(n), strong(16., IVORY));
                let old = numbers.filter(|t| (t.now[of] - t.then[of]).abs() >= 0.01);
                old.map_or(0., |t| number(t.now[of]) + 21.)
                    + numbers.map_or(0., |t| number(t.then[of]))
                    + p.wide(word, strong(16., IVORY))
                    + 10.
            })
            .sum();
        let mut left = at;
        for (of, word) in [(0, "dice,"), (1, kind)] {
            let line = [left, y + 22., at + half - left, 21.];
            let both = numbers.map(|t| (t.now[of], t.then[of]));
            let Some((now, then)) = both.or(weapon.map(|w| (w.does[of], w.does[of]))) else {
                break;
            };
            left = step(p, line, now, then, of == 1 && long - 5. > half);
            let line = [left + 5., y + 22., at + half - left - 5., 21.];
            left = p.say(line, word, strong(16., IVORY)) + 5.;
        }
        if weapon.is_some() {
            p.put(
                [at, y, half, h],
                facts::number(facts::WEAPONS + n),
                Traits::TIP,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene3d::character_view_camera;
    use render::world3d::projection::{CameraRect, Lens, project};

    /// The outfits have a corner of their own at every height of the window.
    #[test]
    fn the_outfits_stand_beside_the_places() {
        let meet = |a: Rect, b: Rect| {
            a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
        };
        let mut tall = [false; 2];
        for high in LEAST as i32..=900 {
            for wide in [300., 336., 392., 460.] {
                let r = [10., 20., wide, high as f32];
                let plan = plan(r);
                let row = &plan.outfits;
                let half = row.wide.max(30.) / 2.;
                // What can be hit, and the heading above it.
                let medals = row
                    .at
                    .map(|[x, y]| [x - half, y - half, 2. * half, 2. * half]);
                let mine: Vec<_> = medals.into_iter().chain(row.head).collect();
                let hands = [(Slot::Ring, [r[0] + wide - plan.side, plan.row])];
                let places = plan.places.iter().copied().chain(hands);
                let places: Vec<_> = places
                    .map(|(s, [x, y])| (s, [x, y, plan.side, plan.side]))
                    .collect();
                for (n, a) in mine.iter().enumerate() {
                    let at = format!("{wide} x {high}: {n} {a:?}");
                    assert!(a[0] >= r[0] - 0.5 && a[1] >= r[1] - 0.5, "{at}");
                    assert!(a[0] + a[2] <= r[0] + r[2] + 8.5, "{at}");
                    assert!(a[1] + a[3] <= plan.row, "{at}");
                    for b in &mine[n + 1..] {
                        assert!(!meet(*a, *b), "{at} on {b:?}");
                    }
                    for (slot, b) in &places {
                        assert!(!meet(*a, *b), "{at} on {slot:?} {b:?}");
                    }
                }
                tall[usize::from(row.head.is_some())] = true;
            }
        }
        assert_eq!(tall, [true; 2], "both ways to stand");
    }

    /// The ring lies where the camera of `Gate::view` sees the ground.
    #[test]
    fn the_ring_lies_around_the_feet() {
        let mut camera = character_view_camera();
        camera.pos = [5., 226., 91.];
        let lens = Lens {
            fov_deg: 30.,
            near: 5.,
            far: 1000.,
        };
        let high = 1000.;
        let wide = high * SHAPE;
        let rect = CameraRect::from_size(0, 0, wide as u32, high as u32);
        let see = |at: [f64; 3]| {
            let v = project(camera.eye(at), &rect, &lens).expect("in sight");
            [v.x as f32, v.y as f32]
        };
        let [x, y] = see([0.; 3]);
        assert!((x - wide / 2. - high * GROUND[0]).abs() < 4., "{x}");
        assert!((y - high * GROUND[1]).abs() < 4., "{y}");
        // A circle on the ground is as flat as the ring.
        let side = see([-40., 0., 0.])[0] - see([40., 0., 0.])[0];
        let deep = see([0., 40., 0.])[1] - see([0., -40., 0.])[1];
        assert!(
            (deep / side.abs() - RING[1]).abs() < 0.03,
            "{}",
            deep / side
        );
    }
}
