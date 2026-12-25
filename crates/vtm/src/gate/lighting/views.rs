//! The detached viewer never needs to collect a quest item or write an
//! expedition. These are orbit targets inside the original walkable rooms.
use super::*;
use Place::*;

pub(in crate::gate) const STOPS: [Place; 15] = [
    Convent, Night, OldTown, Smithy, Shop, Inn, University, Thomas, Bridge, Lane, Hill, EastGate,
    Upper, Deep, Crypt,
];

pub(in crate::gate) fn visit(p: Place) -> Campaign {
    if p.convent() {
        return scene(p.night());
    }
    let mut c = if p.cave() {
        Campaign::default()
    } else {
        scene(false)
    };
    c.floor = match p {
        Deep => 2,
        Crypt => 3,
        _ => 1,
    };
    c.journey.room = match p {
        OldTown => Room::OldTown,
        Smithy => Room::Smithy,
        Shop => Room::Shop,
        Inn => Room::Inn,
        University => Room::University,
        Thomas => Room::Thomas,
        Bridge => Room::Bridge,
        Lane => Room::Lane,
        Hill => Room::Hill,
        EastGate => Room::EastGate,
        Upper | Deep | Crypt => Room::Mines,
        _ => Room::Convent,
    };
    c
}

pub(super) fn adjacent(p: Place, back: bool) -> usize {
    let n = STOPS.len();
    let x = STOPS.iter().position(|v| *v == p).unwrap_or_default();
    (x + if back { n - 1 } else { 1 }) % n
}

// The original 15 stops keep their shortcuts. Later pages use the same
// chapter identifiers and entry points as a real journey, without a slot.
pub(super) const PAGES: [(&str, u8, u8); 10] = [
    ("Prague & mines", 0, 0),
    ("Prague at night", 6, 24),
    ("Prague depths", 28, 38),
    ("Vienna", 40, 51),
    ("Vienna depths", 52, 62),
    ("Prague returns", 63, 74),
    ("London", 75, 83),
    ("London depths", 84, 92),
    ("New York", 93, 102),
    ("New York depths", 103, 114),
];
pub(super) fn page(room: Room) -> usize {
    let Room::Place(id) = room else {
        return 0;
    };
    PAGES
        .iter()
        .position(|&(_, a, b)| (a..=b).contains(&id))
        .unwrap_or_default()
}
pub(super) fn chapters(page: usize) -> impl Iterator<Item = (u8, Place)> {
    let (_, a, b) = PAGES[page];
    (a..=b).filter_map(|id| {
        let map = chronicle::location(id).1;
        Place::named_level(map).map(|p| (id, p))
    })
}
pub(super) fn neighbour(room: Room, place: Place, back: bool) -> Edit {
    let Room::Place(mut i) = room else {
        return Edit::Travel(adjacent(place, back));
    };
    for _ in 0..=u8::MAX {
        i = if back {
            i.wrapping_sub(1)
        } else {
            i.wrapping_add(1)
        };
        if !chronicle::location(i).1.is_empty() {
            return Edit::Chapter(i);
        }
    }
    Edit::Locations
}

pub(super) fn labels(p: Place) -> [&'static str; 4] {
    match p {
        Convent | Night => ["Windows", "Bedside", "Hall", "Overhead"],
        Smithy => ["Hearth", "Anvil", "Forge", "Entry"],
        Shop => ["Unorna", "Potions", "Window", "Entry"],
        Inn => ["Tavern", "Hearth", "Keeper", "Entry"],
        Thomas => ["Nave", "Candles", "Glass", "Entry"],
        University => ["Library", "Desk", "Brazier", "Entry"],
        OldTown => ["Square", "Market", "Knights", "Entry"],
        Bridge => ["Bridge", "River", "Watch", "Entry"],
        Lane => ["Sign", "Lane", "Stairs", "Entry"],
        Hill => ["Hill", "Gate", "Trail", "Entry"],
        EastGate => ["Guards", "Camp", "Road", "Entry"],
        Upper => ["Tunnel", "Rats", "Feeder", "Entry"],
        Deep => ["Vault", "Guard", "Passage", "Entry"],
        Crypt => ["Ahzra", "Brazier", "Crypt", "Entry"],
        _ if landmark(p).is_some() => ["Centre", "Scene", "Right", "Entry"],
        _ => ["Centre", "Left", "Right", "Entry"],
    }
}

type Angle = (Pos, f32, f32, f32);

// Set pieces beyond the level transition. These poses are only for the
// detached lighting viewer. The player's camera always follows the party.
fn landmark(place: Place) -> Option<Angle> {
    let District(d) = place else { return None };
    Some(match d.map {
        "p1_arc4" => ([-1610., 704., -145.], 91., 336., 0.82),
        "v1_ste3" => ([-52., -387., 640.], -9., 337., 0.91),
        "p2_vysm" => ([512., -1536., 111.], 4., 339., 0.94),
        "l1_set4" => ([3968., 1405., -486.], -85., 338., 0.88),
        "l1_ten1" => ([883., -475., -406.], -76., 338., 1.),
        "n1_dock" => ([-2389., 2462., 362.], 6., 339., 0.95),
        "n1_fac1" => ([-259., 1920., 548.], 19., 337., 0.9),
        "n1_sew1" => ([-2336., 818., -243.], 1., 340., 0.85),
        "n1_sew2" => ([701., 3090., -158.], -4., 338., 1.),
        "n1_sew3" => ([-2096., 2048., -1187.], -15., 338., 1.),
        "n1_sew4" => ([-1132., 2370., -1105.], 102., 337., 1.),
        "n1_war3" => ([1201., 683., -241.], -33., 338., 1.),
        "n1_fls1" => ([-428., -3878., -73.], 10., 339., 1.),
        "n1_fls3" => ([2662., 1256., 97.], -14., 338., 1.),
        "n1_devn" => ([288., -320., 93.], -19., 338., 0.64),
        _ => return None,
    })
}
pub(super) fn angle(p: Place, view: usize, hero: Pos) -> Angle {
    let inset = [hero[0], hero[1], hero[2] + 48.];
    if view == 4 {
        return match p {
            OldTown => ([1470., 860., 608.], -4., 353., 1.),
            Bridge => ([230., 260., 275.], 112., 348., 1.),
            Lane => ([-848., -1260., 95.], -71., 358., 1.),
            Hill => ([182., -728., 370.], -13., 357., 1.),
            EastGate => ([-1327., 1502., 101.], 128., 357., 1.),
            _ => (inset, 33., 303., 1.),
        };
    }
    if view >= 3 {
        return (inset, 33., 303., 1.);
    }
    if view == 1
        && let Some(scenic) = landmark(p)
    {
        return scenic;
    }
    let shots = match p {
        Convent => [
            ([73., -6., 84.], -32., 338., 1.),
            ([42., 68., 71.], 37., 339., 0.57),
            ([776., -8., 116.], 24., 337., 1.),
        ],
        Night => [
            ([176., 110., 123.], -39., 340., 0.96),
            ([122., 180., 78.], 37., 339., 0.57),
            ([776., -8., 116.], 24., 337., 1.),
        ],
        Smithy => [
            ([-88., -138., 92.], -130., 339., 0.94),
            ([-191., -139., 90.], -132., 332., 0.82),
            ([-138., -40., 119.], -76., 329., 1.),
        ],
        Shop => [
            ([-35., -66., 124.], 166., 347., 0.72),
            ([30., -70., 136.], -120., 329., 0.63),
            ([9., 124., 244.], -15., 347., 1.),
        ],
        Inn => [
            ([-155., 30., 135.], 31., 336., 1.),
            ([-35., 367., 105.], 24., 342., 0.77),
            ([216., -176., 124.], -149., 336., 0.80),
        ],
        Thomas => [
            ([-256., -107., 300.], 8., 349., 1.),
            ([-430., 104., 198.], 29., 342., 0.81),
            ([-264., 269., 496.], 4., 354., 0.79),
        ],
        University => [
            ([922., 660., 262.], -69., 339., 1.),
            ([1010., -52., 224.], 168., 340., 0.83),
            ([678., 429., 234.], 39., 338., 0.79),
        ],
        OldTown => [
            ([1490., 861., 113.], -10., 350., 0.96),
            ([1560., 465., 112.], 176., 340., 0.77),
            ([-20., -422., 118.], -119., 345., 0.90),
        ],
        EastGate => [
            ([-1327., 1502., 120.], 128., 341., 1.),
            ([1428., 1978., 98.], 41., 347., 0.98),
            ([-800., 1776., 121.], -89., 344., 1.),
        ],
        Bridge => [
            ([320., -1035., 120.], -7., 347., 1.),
            ([299., 320., 128.], 104., 347., 1.),
            ([461., 2585., 104.], -17., 344., 1.),
        ],
        Lane => [
            ([54., -1195., 121.], -145., 344., 0.92),
            ([-848., -1260., 113.], -71., 346., 1.),
            ([350., 529., 317.], -31., 346., 1.),
        ],
        Hill => [
            ([198., -516., 189.], -11., 353., 1.),
            ([1040., 254., 139.], 11., 344., 0.84),
            (inset, 56., 337., 1.),
        ],
        Upper => [
            ([-2688., -2100., 78.], -84., 338., 1.),
            ([-2611., -2081., 45.], -109., 337., 0.55),
            ([1345., -1550., -560.], -36., 332., 0.71),
        ],
        Deep => [
            ([1560., 672., 1981.], -68., 342., 0.92),
            ([-805., 2981., 1937.], -122., 340., 0.59),
            ([4070., 668., 1895.], 50., 334., 1.),
        ],
        Crypt => [
            ([-488., -5., -94.], 92., 341., 0.71),
            ([-806., -144., 12.], 68., 343., 0.74),
            ([70., 8., 52.], 107., 336., 1.),
        ],
        _ => [
            (inset, 33., 313., 1.),
            (inset, 151., 331., 0.88),
            (inset, -87., 326., 1.08),
        ],
    };
    shots[view]
}
