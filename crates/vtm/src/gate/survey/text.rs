//! What stands where in a level, in short lines for the hand that tunes its light.
use super::openings::Opening;
use super::plan::{Kind, Plan, along, metres, sub};
use super::{METRE, Pos, distance, things};
use crate::scene3d::atmosphere::{self, Label};
use render::{atmosphere::Plume, lights::Light, style::Flicker};
use std::collections::BTreeMap;

/// Longer lists than these are told by kind and no longer one by one.
const LAMPS: usize = 60;
const WINDOWS: usize = 30;
const FRONTS: usize = 15;
const ROOMS: usize = 45;
/// A light of the original this close to a lamp is the same one.
const SAME: f32 = 2.4 * METRE;

struct Page(String);
impl Page {
    fn line(&mut self, text: &str) {
        self.0 += text;
        self.0.push('\n');
    }
    /// A heading with its lines. Nothing at all when there are none.
    fn part(&mut self, heading: &str, lines: impl IntoIterator<Item = String>) {
        let mut lines = lines.into_iter().peekable();
        if lines.peek().is_some() {
            self.line("");
            self.line(heading);
            lines.for_each(|l| self.line(&l));
        }
    }
}

/// A place in whole units, as the files of looks take it.
fn spot(p: Pos) -> String {
    let [x, y, z] = p.map(|v| v.round() as i32);
    format!("{x} {y} {z}")
}
/// Two digits after the point and none where they say nothing.
fn short(v: f32) -> String {
    // Adding nought takes the sign from a nought.
    format!("{}", (v * 100.).round() / 100. + 0.)
}
fn way(d: Pos) -> String {
    d.map(short).join(" ")
}
/// A colour on the screen.
fn hex(c: [f32; 3]) -> String {
    let [r, g, b] = c.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}
/// The same for a linear one.
fn shown(c: [f32; 3]) -> String {
    hex(c.map(|v| v.max(0.).sqrt()))
}
fn range(values: impl Iterator<Item = f32>, tell: impl Fn(f32) -> String) -> String {
    let (lo, hi) = values.fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let (lo, hi) = (tell(lo), tell(hi));
    if lo == hi { lo } else { format!("{lo}..{hi}") }
}
fn whole(v: f32) -> String {
    format!("{}", v.round() as i32)
}
fn size(lo: Pos, hi: Pos) -> String {
    let [x, y, z] = sub(hi, lo).map(|v| short(metres(v)));
    format!("{x}x{y}x{z} m")
}
fn many(count: usize, one: &str) -> String {
    let more = if count == 1 { "" } else { "s" };
    format!("{count} {one}{more}")
}

/// Things sorted by what they share. `head` tells about all of a kind, `place` about each of them.
fn grouped<T>(
    items: &[T],
    kind: impl Fn(&T) -> String,
    head: impl Fn(&[&T]) -> String,
    place: impl Fn(&T) -> String,
    most: usize,
) -> Vec<String> {
    let mut kinds = BTreeMap::<String, Vec<&T>>::new();
    for item in items {
        kinds.entry(kind(item)).or_default().push(item);
    }
    let mut kinds = kinds.into_iter().collect::<Vec<_>>();
    kinds.sort_by_key(|(_, own)| std::cmp::Reverse(own.len()));
    let mut out = Vec::new();
    for (kind, own) in kinds {
        let mut head = head(&own);
        if !head.is_empty() {
            head.insert(0, ' ');
        }
        let mut line = format!("{} x {kind}{head}:", own.len());
        for (i, item) in own.iter().take(most).enumerate() {
            if i > 0 && i % 6 == 0 {
                out.push(std::mem::replace(&mut line, "   ".into()));
            }
            line += &format!(" {}", place(item));
        }
        if own.len() > most {
            line += &format!(" and {} more", own.len() - most);
        }
        out.push(line);
    }
    out
}

/// The first lines of a list, and how many are left out.
fn first(mut lines: Vec<String>, most: usize) -> Vec<String> {
    if lines.len() > most {
        let rest = lines.len() - most;
        lines.truncate(most);
        lines.push(format!("and {rest} more"));
    }
    lines
}

fn flicker(f: Flicker) -> &'static str {
    Flicker::NAMES
        .iter()
        .find(|(_, own)| *own == f)
        .map_or("", |(name, _)| name)
}

impl Plan {
    /// `R3` for a place, or nothing outside of all rooms.
    fn tell(&self, p: Pos) -> String {
        let room = self.room_of(p);
        room.map_or(String::new(), |r| format!(" R{}", r + 1))
    }
    fn sort(&self) -> &'static str {
        match self.place {
            p if p.cave() => "underground",
            p if p.outdoor() => "outdoor",
            _ => "indoor",
        }
    }
    fn look(&self) -> String {
        let map = &self.job.map;
        match atmosphere::origin(map) {
            Some((_, Some(family))) => format!("look {map} from {family}"),
            Some(_) => format!("look {map}"),
            None => "no look".into(),
        }
    }
}

/// Lamps with a fixture, lamps without one, and the lights of signs and windows.
fn sorts(lamps: &[Label]) -> [usize; 3] {
    let hidden = lamps
        .iter()
        .filter(|l| l.name == atmosphere::UNSEEN)
        .count();
    let signs = lamps
        .iter()
        .filter(|l| matches!(l.line, "signs" | "windows"));
    let signs = signs.count();
    [lamps.len() - hidden - signs, hidden, signs]
}

/// A light as the looks see it. The line that is meant for it stands in front unless that is `lamps`.
fn called(label: &Label) -> String {
    match label.line {
        "signs" | "windows" => format!("{}:{}", label.line, label.name),
        _ => label.name.clone(),
    }
}

/// One line about a level for the list of all of them.
pub(super) fn summary(plan: &Plan) -> String {
    let [seen, hidden, signs] = sorts(&plan.lamps);
    let kind = |k| {
        let own = plan.openings.iter().filter(|o| o.kind == k && !o.sky);
        own.count()
    };
    let fires = plan
        .room
        .plumes
        .iter()
        .filter(|(k, _)| matches!(k, Plume::Hearth | Plume::Campfire | Plume::Brazier));
    format!(
        "{}; {} {}; {:.0} m2, {}, {}; {} seen, {hidden} hidden, {signs} of signs; {}, {}, {}; {}; {}",
        plan.name,
        plan.sort(),
        if plan.place.night() { "night" } else { "day" },
        plan.floor_area(),
        many(plan.rooms.iter().filter(|r| r.reached).count(), "room"),
        many(plan.cuts.len() + 1, "storey"),
        many(seen, "lamp"),
        many(plan.openings.iter().filter(|o| o.sky).count(), "sky window"),
        many(kind(Kind::Glass), "window"),
        many(kind(Kind::Front), "front"),
        many(fires.count(), "fire"),
        plan.look(),
    )
}

fn head(plan: &Plan, page: &mut Page) {
    let job = &plan.job;
    page.line(&format!("{} {} {}", job.number, job.map, plan.name));
    let others = job.numbers.iter().filter(|n| **n != job.number);
    let others = others.map(u8::to_string).collect::<Vec<_>>();
    if job.numbers.is_empty() {
        page.line("no story goes here, and the light tour cannot either");
    } else if !others.is_empty() {
        page.line(&format!("also known as {}", others.join(" ")));
    }
    let night = if plan.place.night() { "night" } else { "day" };
    page.line(&format!(
        "{}, {night}, kind {}; {:.0} m2 of floor in {}",
        plan.sort(),
        plan.place.name(),
        plan.floor_area(),
        many(plan.rooms.iter().filter(|r| r.reached).count(), "room"),
    ));
    let [lo, hi] = plan.extent();
    let axis = |k: usize| format!("{}..{}", whole(lo[k]), whole(hi[k]));
    page.line(&format!(
        "box of the floor x {} y {} z {}, {}",
        axis(0),
        axis(1),
        axis(2),
        size(lo, hi)
    ));
    if !plan.cuts.is_empty() {
        let cuts = plan.cuts.iter().map(|c| whole(*c)).collect::<Vec<_>>();
        page.line(&format!(
            "{} storeys, the next one begins above z {}",
            cuts.len() + 1,
            cuts.join(", ")
        ));
    }
    page.line(&match plan.daylight() {
        Some(d) => format!(
            "light of the {} travels {}",
            if plan.place.night() { "moon" } else { "sun" },
            way(d)
        ),
        None => "no light of sun or moon".into(),
    });
    let s = &plan.room.style;
    let file = atmosphere::origin(&job.map).map_or("", |(file, _)| file);
    page.line(&format!(
        "{} ({file}): own lights {}, shafts {}, beams {}, zones {}, without {}",
        plan.look(),
        s.lights.len(),
        s.shafts.len(),
        s.beams.len(),
        s.zones.len(),
        s.without.len()
    ));
    let weather = s.weather.iter();
    let weather = weather.map(|w| format!("{:?} {}", w.kind, short(w.amount)).to_lowercase());
    let weather = weather.collect::<Vec<_>>();
    if !weather.is_empty() {
        page.line(&format!("weather {}", weather.join(", ")));
    }
    page.line("game units, 55 are a metre; heading 0 looks along +y, 90 along -x; R1 is a room");
}

fn rooms(plan: &Plan) -> Vec<String> {
    let mut lamps = vec![0; plan.rooms.len()];
    let mut panes = lamps.clone();
    let mut fires = lamps.clone();
    for l in &plan.room.lights {
        if let Some(r) = plan.room_of(l.at) {
            lamps[r] += 1;
        }
    }
    for o in plan.openings.iter().filter(|o| o.sky) {
        if let Some(r) = plan.room_of(o.at) {
            panes[r] += 1;
        }
    }
    for (_, at) in plan
        .room
        .plumes
        .iter()
        .filter(|(k, _)| *k != Plume::Chimney)
    {
        if let Some(r) = plan.room_of(*at) {
            fires[r] += 1;
        }
    }
    let rows = plan.rooms.iter().enumerate().map(|(i, r)| {
        let [x, y, _] = sub(r.hi, r.lo).map(|v| (v / METRE).round() as i32);
        let floor = range([r.lo[2], r.hi[2]].into_iter(), whole);
        let ceiling = match r.ceiling {
            Some(high) => format!("ceiling {} m", short(metres(high))),
            None => "open sky".into(),
        };
        let mut row = format!(
            "R{} {:.0} m2 {x}x{y} m at {}, x {}..{} y {}..{}, floor {floor}, {ceiling}, painted {}",
            i + 1,
            r.area,
            spot(r.middle),
            whole(r.lo[0]),
            whole(r.hi[0]),
            whole(r.lo[1]),
            whole(r.hi[1]),
            hex(r.painted)
        );
        for (count, word) in [
            (lamps[i], "lamp"),
            (panes[i], "sky window"),
            (fires[i], "fire"),
        ] {
            if count > 0 {
                row += &format!(", {}", many(count, word));
            }
        }
        if !plan.cuts.is_empty() {
            row += &format!(", storey {}", plan.storey(r.middle[2] + 20.) + 1);
        }
        if !r.reached {
            row += ", not reached";
        }
        row
    });
    first(rows.collect(), ROOMS)
}

fn cone(light: &Light) -> String {
    light.cone.map_or(String::new(), |c| {
        let angle = c.outer_cos.clamp(-1., 1.).acos().to_degrees();
        format!(" cone {} {}", way(c.direction), whole(angle))
    })
}

fn lamps(plan: &Plan) -> Vec<String> {
    let all = plan.room.lights.iter().zip(&plan.lamps).enumerate();
    let all = all
        .map(|(i, (l, label))| (i, l, called(label)))
        .collect::<Vec<_>>();
    if all.len() <= LAMPS {
        let row = |(i, l, name): (usize, &Light, String)| {
            format!(
                "{i} {name} {}{} {} reach {} power {} {}{}",
                spot(l.at),
                plan.tell(l.at),
                shown(l.colour),
                whole(l.reach),
                short(l.power),
                flicker(l.flicker),
                cone(l)
            )
        };
        return all.into_iter().map(row).collect();
    }
    grouped(
        &all,
        |(_, l, name)| format!("{name} {} {}", shown(l.colour), flicker(l.flicker)),
        |own| {
            format!(
                "reach {} power {}",
                range(own.iter().map(|(_, l, _)| l.reach), whole),
                range(own.iter().map(|(_, l, _)| l.power), short)
            )
        },
        |(i, l, _)| format!("{i}:({})", spot(l.at)),
        400,
    )
}

/// Where the party stands after a load, and every way in or out.
fn arrivals(plan: &Plan) -> Vec<String> {
    let tell = |at: Pos, heading: f32| {
        let room = plan.tell(along(at, [0., 0., 1.], 20.));
        format!(
            "{}{room}, heading {}",
            spot(at),
            whole(heading.rem_euclid(360.))
        )
    };
    let start = format!("start: {}", tell(plan.start.0, plan.start.1));
    let ways = plan.gates().map(|w| {
        let to = if w.to.is_empty() {
            String::new()
        } else {
            format!(", to {}", w.to.join(", "))
        };
        format!("{}: {}{to}", w.key, tell(w.at, w.heading))
    });
    first(std::iter::once(start).chain(ways).collect(), 40)
}

/// Lamps that shine from a place well away from the thing they belong to, with the place of the thing. Many lanterns
/// have their light a metre or two below them.
fn away(plan: &Plan) -> Vec<String> {
    let lamps = plan.room.lights.iter().zip(&plan.lamps).enumerate();
    let own = lamps.filter_map(|(i, (l, label))| {
        let name = &label.name;
        let props = plan.furniture.props.iter();
        let props = props.filter(|p| p.name.eq_ignore_ascii_case(name));
        let next = props
            .map(things::Prop::middle)
            .min_by(|a, b| distance(*a, l.at).total_cmp(&distance(*b, l.at)))?;
        (distance(next, l.at) > METRE).then_some((i, name, next))
    });
    let own = own.collect::<Vec<_>>();
    let rows = grouped(
        &own,
        |(_, name, _)| (*name).clone(),
        |_| String::new(),
        |(i, _, at)| format!("{i}:({})", spot(*at)),
        48,
    );
    first(rows, 24)
}

/// Flames and lamps that give no light, and those that are switched off.
fn unlit(plan: &Plan) -> Vec<String> {
    let things = &plan.world.things;
    let dark = things
        .iter()
        .filter(|t| atmosphere::glows(&t.tmpl) && t.thing_type == 2);
    let dark = dark.filter(|t| {
        let [x, y, z] = t.position;
        !plan.room.lights.iter().any(|l| {
            (l.at[0] - x).hypot(l.at[1] - y) < 1.8 * METRE && (l.at[2] - z).abs() < 7.2 * METRE
        })
    });
    let dark = dark.collect::<Vec<_>>();
    let place = |t: &&vtm_game::world::Thing| format!("({})", spot(t.position));
    first(
        grouped(&dark, |t| t.tmpl.clone(), |_| String::new(), place, 6),
        12,
    )
}

/// What the level's authors lit without a lamp nearby, by colour.
fn old(plan: &Plan) -> Vec<String> {
    let own = plan.world.level.sectors.iter().flat_map(|s| &s.lights);
    let own = own.filter(|l| {
        let bright = l.colour.iter().fold(0_f32, |a, b| a.max(*b)) >= 24.;
        let near = |other: &Light| distance(other.at, l.position) < SAME;
        l.light_type != 2 && bright && !plan.room.lights.iter().any(near)
    });
    // Neighbouring sectors repeat a light that shines into both.
    let mut all = Vec::<&vtm_formats::world::nil::Light>::new();
    for l in own {
        if !all.iter().any(|a| distance(a.position, l.position) < 2.) {
            all.push(l);
        }
    }
    let rows = grouped(
        &all,
        |l| {
            let [r, g, b] = l.colour.map(|v| (v / 32.).round() * 32. / 255.);
            hex([r, g, b])
        },
        |own| format!("reach {}", range(own.iter().map(|l| l.range), whole)),
        |l| format!("({})", spot(l.position)),
        12,
    );
    first(rows, 18)
}

/// Windows and shop fronts. `letter` begins their marks, which the map shows too.
fn openings(plan: &Plan, letter: char, own: &[(usize, &Opening)], single: usize) -> Vec<String> {
    let material = |o: &Opening| {
        plan.materials
            .get(o.material)
            .map_or("none", String::as_str)
    };
    let extent = |o: &Opening| {
        let [w, h] = [o.width(), o.height()].map(|v| short(metres(v)));
        format!("{w}x{h} m")
    };
    let (alone, rest) = own.split_at(own.len().min(single));
    let mut rows = alone
        .iter()
        .map(|(i, o)| {
            format!(
                "{letter}{} {} {}{} {} into {}{}",
                i + 1,
                material(o),
                spot(o.at),
                plan.tell(along(o.at, o.normal, 30.)),
                extent(o),
                way(o.normal),
                if o.sky { " sky" } else { "" }
            )
        })
        .collect::<Vec<_>>();
    let rest = grouped(
        rest,
        |(_, o)| {
            format!(
                "{} {}{}",
                material(o),
                extent(o),
                if o.sky { " sky" } else { "" }
            )
        },
        |_| String::new(),
        |(i, o)| format!("{letter}{}:({})", i + 1, spot(o.at)),
        6,
    );
    rows.extend(first(rest, 14));
    rows
}

fn fires(plan: &Plan) -> Vec<String> {
    let kind = |(k, _): &(Plume, Pos)| format!("{k:?}").to_lowercase();
    let place = |(_, at): &(Plume, Pos)| format!("({}{})", spot(*at), plan.tell(*at));
    first(
        grouped(&plan.room.plumes, kind, |_| String::new(), place, 12),
        8,
    )
}

/// Sheets of water by material and height.
fn water(plan: &Plan) -> Vec<String> {
    let mut sheets = BTreeMap::<(usize, i32), (f32, Pos, Pos)>::new();
    for p in plan.pieces.iter().filter(|p| p.kind == Kind::Water) {
        let area = super::rooms::area(&p.corners);
        for c in &p.corners {
            let sheet = (p.material, (c[2] / 8.).round() as i32 * 8);
            let (_, lo, hi) = sheets.entry(sheet).or_insert((0., *c, *c));
            for k in 0..3 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
        let height = p.corners.iter().map(|c| c[2]).sum::<f32>() / p.corners.len() as f32;
        if let Some(sheet) = sheets.get_mut(&(p.material, (height / 8.).round() as i32 * 8)) {
            sheet.0 += area;
        }
    }
    let mut rows = sheets
        .into_iter()
        .filter(|(_, (area, ..))| *area > 0.5)
        .collect::<Vec<_>>();
    rows.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    let rows = rows.iter().map(|((material, _), (area, lo, hi))| {
        let [x, y] = [0, 1].map(|k| format!("{}..{}", whole(lo[k]), whole(hi[k])));
        format!(
            "{} {area:.0} m2, x {x} y {y}, z {}",
            plan.materials[*material],
            range([lo[2], hi[2]].into_iter(), whole)
        )
    });
    first(rows.collect(), 8)
}

fn furniture(plan: &Plan) -> Vec<String> {
    let props = plan.furniture.props.iter();
    let (telling, others): (Vec<_>, Vec<_>) =
        props.partition(|p| things::telling(&p.name).is_some_and(|(_, worth)| worth >= 0.4));
    let mut rows = grouped(
        &telling,
        |p| format!("{} {}", p.name, size([0.; 3], p.size)),
        |_| String::new(),
        |p| format!("({}{})", spot(p.foot()), plan.tell(p.middle())),
        6,
    );
    rows = first(rows, 30);
    let mut counts = BTreeMap::<&str, usize>::new();
    for p in others.iter().filter(|p| !atmosphere::glows(&p.name)) {
        *counts.entry(&p.name).or_default() += 1;
    }
    let names = counts.iter().map(|(name, n)| {
        if *n > 1 {
            format!("{name} x{n}")
        } else {
            (*name).to_owned()
        }
    });
    let names = names.collect::<Vec<_>>();
    for (i, some) in names.chunks(10).take(8).enumerate() {
        let start = if i == 0 { "others: " } else { "    " };
        rows.push(format!("{start}{}", some.join(", ")));
    }
    rows
}

fn people(plan: &Plan) -> Vec<String> {
    let own = plan.people().collect::<Vec<_>>();
    first(
        grouped(
            &own,
            |t| t.tmpl.clone(),
            |_| String::new(),
            |t| format!("({}{})", spot(t.position), plan.tell(t.position)),
            4,
        ),
        12,
    )
}

/// What floors, walls and ceilings are made of, the largest first.
fn materials(plan: &Plan) -> Vec<String> {
    let mut sums = [(); 3].map(|()| BTreeMap::<usize, f32>::new());
    for p in plan.pieces.iter().filter(|p| p.kind != Kind::Void) {
        let which = match p.normal[2] {
            0.5.. => 0,
            ..-0.5 => 2,
            _ => 1,
        };
        *sums[which].entry(p.material).or_default() += super::openings::size(&p.corners).0;
    }
    let kinds = ["floors", "walls", "ceilings"].iter().zip(sums);
    let rows = kinds.filter(|(_, sum)| !sum.is_empty()).map(|(kind, sum)| {
        let mut sum = sum.into_iter().collect::<Vec<_>>();
        sum.sort_by(|a, b| b.1.total_cmp(&a.1));
        let own = sum.iter().take(9).filter_map(|(m, area)| {
            let area = area / (METRE * METRE);
            Some(format!("{} {area:.0}", plan.materials.get(*m)?))
        });
        format!("{kind} {}", own.collect::<Vec<_>>().join(", "))
    });
    rows.collect()
}

pub(super) fn page(plan: &Plan) -> String {
    let mut page = Page(String::new());
    head(plan, &mut page);

    page.part(
        "ARRIVALS AND EXITS (key: place, heading, where it leads)",
        arrivals(plan),
    );
    let doors = plan.world.things.iter().filter(|t| {
        let class = t.class.as_deref().unwrap_or_default();
        let door = t.tmpl.contains("door") || class.windows(4).any(|w| w == b"Door");
        door && !things::unseen(&t.tmpl)
    });
    let doors = doors.collect::<Vec<_>>();
    let place = |t: &&vtm_game::world::Thing| format!("({})", spot(t.position));
    let doors = grouped(&doors, |t| t.tmpl.clone(), |_| String::new(), place, 12);
    page.part("DOORS", first(doors, 12));

    page.part("ROOMS (floor and middle in units)", rooms(plan));
    page.part(
        "LAMPS (index, fixture, place, colour, reach, power, flicker; light: no fixture to be seen; signs: and \
         windows: thrown by something that shines, for the line of that name in a look; look: added by the look)",
        lamps(plan),
    );
    page.part(
        "FIXTURES A METRE OR MORE FROM THEIR LAMP (index of the lamp: middle of the fixture)",
        away(plan),
    );
    page.part("FIXTURES THAT GIVE NO LIGHT", unlit(plan));
    page.part("LIGHTS OF THE ORIGINAL WITHOUT A LAMP HERE", old(plan));

    for (heading, letter, kind, single) in [
        (
            "WINDOWS (material, middle, width x height, into: the way they face; sky: sun or moon comes in)",
            'W',
            Kind::Glass,
            WINDOWS,
        ),
        ("SHOP FRONTS, SIGNS AND POSTERS", 'F', Kind::Front, FRONTS),
        ("GLOWING PANELS", 'P', Kind::Panel, 10),
    ] {
        let own = plan.openings.iter().filter(|o| o.kind == kind);
        let own = own.enumerate().collect::<Vec<_>>();
        let others = plan.unseen.iter().filter(|k| **k == kind).count();
        let others = (others > 0).then(|| {
            let far = metres(super::openings::SIGHT);
            format!("{others} more behind something or further than {far} m from the party")
        });
        let rows = openings(plan, letter, &own, single);
        page.part(heading, rows.into_iter().chain(others));
    }
    page.part("FIRES, SMOKE AND STEAM", fires(plan));
    page.part("WATER", water(plan));
    page.part(
        "THINGS (width x depth x height as they are made, middle of the underside)",
        furniture(plan),
    );
    page.part("PEOPLE, ANIMALS AND THINGS TO PICK UP", people(plan));
    page.part("MATERIALS (square metres)", materials(plan));
    page.part("VIEWS (as in the file of views)", {
        let rows = plan.views.iter();
        rows.map(|v| format!("{}  // {}", v.line(&plan.job.map), v.place(plan)))
    });
    page.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        assert_eq!(spot([-0.3, 12.6, -7.5]), "0 13 -8");
        assert_eq!(way([-0.001, -1., 0.707]), "0 -1 0.71");
        assert_eq!(hex([1., 0.5, -1.]), "#ff8000");
        assert_eq!(shown([1., 0.25, 0.]), "#ff8000");
        assert_eq!(range([3.2, 1.1].into_iter(), whole), "1..3");
        assert_eq!(range([3.2, 3.1].into_iter(), whole), "3");
    }

    #[test]
    fn many_of_a_kind_share_their_lines() {
        let items = (0..9).map(|i| (i, i % 4 == 0)).collect::<Vec<_>>();
        let rows = grouped(
            &items,
            |(_, big)| if *big { "tree" } else { "bush" }.into(),
            |own| format!("{} m", own.len()),
            |(i, _)| format!("({i})"),
            4,
        );
        assert_eq!(
            rows,
            [
                "6 x bush 6 m: (1) (2) (3) (5) and 2 more",
                "3 x tree 3 m: (0) (4) (8)"
            ]
        );
        assert_eq!(first(rows, 1).last().unwrap(), "and 1 more");
        let long = grouped(
            &items,
            |_| "x".into(),
            |_| String::new(),
            |i| i.0.to_string(),
            99,
        );
        assert_eq!(long, ["9 x x: 0 1 2 3 4 5", "    6 7 8"]);
    }
}
