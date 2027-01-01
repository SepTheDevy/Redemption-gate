//! The mortal chapter. Use scene keys from Prague.nsc, not engine GUIDs or screen points.
//! The nights and the daytime convent share geometry but have distinct populations.
use super::*;
use serde::{Deserialize, Serialize};
use vtm_game::world::World;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Room {
    Night,
    Patrol,
    NightGate,
    Assault,
    LastWalk,
    Refuge,
    Place(u8),
    Recovery,
    Convent,
    OldTown,
    EastGate,
    Smithy,
    Inn,
    University,
    Thomas,
    Bridge,
    Lane,
    Shop,
    Hill,
    #[default]
    Mines,
}

use Room::*;

// Stand on the approach side of the iron doors or the walkway beside
// the lever. Projecting the handle itself can land on a blocked lip.
pub(super) fn mechanism_stand(room: Room, key: usize) -> Option<Pos> {
    match (room, key) {
        (Place(31), 178) => Some([-1516., 3782., 48.]),
        (Place(51), 201) => Some([2004., 756., 192.]),
        (Place(51), 213) => Some([2112., -884., -128.]),
        (Place(52), 381) => Some([-44., -63., -128.]),
        (Place(87), 278) => Some([2932., -1168., -1104.]),
        (Place(73), 104) => Some([224., -1440., -432.]),
        (Place(87), 315) => Some([-512., -1259., -576.]),
        _ => None,
    }
}

// The same level can load a different object list after a conversation.
// Keep data audits on the return scenes as well as each first visit.
#[cfg(test)]
pub(super) fn campaign_scenes() -> impl Iterator<Item = (Room, String, String)> {
    [
        Night, Patrol, NightGate, Assault, LastWalk, Refuge, Recovery, Convent, OldTown, EastGate,
        Smithy, Inn, University, Thomas, Bridge, Lane, Shop, Hill,
    ]
    .into_iter()
    .chain(
        (0..=114)
            .filter(|n| !chronicle::location(*n).1.is_empty())
            .map(Place),
    )
    .map(|r| {
        let (l, s) = r.scene(1);
        (r, l, s)
    })
    .chain(
        [
            (94, "UTWN_40_1"),
            (94, "UTWN_38_1"),
            (113, "LOBY_38_1"),
            (113, "LOBY_37_4"),
            (112, "DEVN_36_1"),
            (79, "EAST_32_1"),
            (85, "BROT_31_1"),
            (89, "SET4_31_1"),
            (78, "WEST_28_4"),
            (79, "EAST_28_4"),
            (6, "UNIV_18_1"),
            (12, "OLDT_18_1"),
            (23, "PRIN_16_1"),
            (20, "ANZK_14_1"),
            (6, "UNIV_14_3"),
            (6, "UNIV_14_1"),
            (21, "NQTR_14_3"),
            (18, "HILL_13_1"),
            (17, "HAVN_11_1"),
            (6, "UNIV_8_1"),
            (6, "UNIV_9_1"),
            (12, "OLDT_11_1"),
        ]
        .into_iter()
        .map(|(n, s)| (Place(n), Place(n).scene(1).0, format!("{s}.nsd"))),
    )
}

pub(super) mod dialogue;
mod intro;
mod stage;
mod theatre;
mod torch;
mod watch;
pub(super) use stage::{CLICKED, MORNING, Stage, Then};
pub(super) use theatre::speaker as speaker_name;
pub(super) use torch::Anezka;
pub(super) use watch::Watch;

// Each edge connects an entrance group on one side with its counterpart on the other.
// The castle and monastery routes are closed in this part of the installed chronicle.
const LINKS: &[(Room, i32, Room, i32)] = &[
    (Patrol, 3, NightGate, 2),
    (Patrol, 4, Assault, 1),
    (Convent, 0, OldTown, 4),
    (OldTown, 3, EastGate, 0),
    (EastGate, 1, Mines, 0),
    (OldTown, 2, University, 0),
    (OldTown, 5, Thomas, 0),
    (OldTown, 8, Bridge, 0),
    (OldTown, 9, Smithy, 0),
    (OldTown, 10, Inn, 0),
    (Bridge, 1, Lane, 0),
    (Bridge, 3, Hill, 0),
    (Lane, 1, Shop, 0),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Visit {
    Door(Room),
    Event(usize),
    Passage(i32),
    Sword,
    Threshold,
    Sire,
    Coffin,
    Mentor,
    Scholar,
    Vessel,
    Hunt(feeding::Citizen),
    Anezka,
    Knights,
    Stranger,
    Smith,
    Keeper,
    Guards,
    Archbishop,
    Unorna,
}

impl Visit {
    /// Order zero marks the player's side of each conversation in the scene.
    fn stand(self, world: &World) -> Option<Pos> {
        let key = match self {
            Self::Vessel => return Some([476., -297., 8.]),
            Self::Hunt(_)
            | Self::Passage(_)
            | Self::Event(_)
            | Self::Sword
            | Self::Door(_)
            | Self::Threshold
            | Self::Coffin => {
                return None;
            }
            Self::Sire => return Some([-184., 448., -864.]),
            Self::Knights => 1,
            Self::Stranger => 2,
            _ => 0,
        };
        world
            .conversation_places()
            .iter()
            .find(|p| p.key == key && p.order == 0)
            .map(|p| p.position)
    }
}

impl Room {
    pub(super) fn scene(self, floor: u8) -> (String, String) {
        let (stem, chapter) = match self {
            Place(id) => return chronicle::scene(id),
            LastWalk => ("OLDT", "7_4"),
            Refuge => ("HAVN", "7_4"),
            Patrol => ("OLDT", "7_1"),
            NightGate => ("EGNT", "7_1"),
            Assault => ("CNVT", "7_1"),
            Night => ("CNVT", "3_1"),
            Recovery => ("CNVT", "3_3"),
            Convent => ("CTDY", "4_1"),
            OldTown => ("OTDY", "4_1"),
            EastGate => ("EGAT", "5_1"),
            Inn => ("IN4D", "4_1"),
            Smithy => ("SMYD", "4_1"),
            University => ("UNIV", "4_1"),
            Thomas => ("STHM", "4_1"),
            Bridge => ("JUDBD", "4_1"),
            Lane => ("GOLDD", "4_1"),
            Shop => ("UNORD", "4_1"),
            Hill => ("HILLD", "4_1"),
            Mines => return (format!("P1_SIM{floor}.nil"), format!("SIM{floor}_5_1.nsd")),
        };
        (format!("P1_{stem}.nil"), format!("{stem}_{chapter}.nsd"))
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Place(id) => chronicle::name(id),
            LastWalk => "Old Town",
            Refuge => "Brujah haven",
            Patrol => "Old Town by night",
            NightGate => "East Gate by night",
            Assault => "Convent under attack",
            Night => "Convent at night",
            Recovery => "The convent",
            Convent => "Convent",
            OldTown => "Old Town",
            EastGate => "East Gate",
            Inn => "Four Stags Inn",
            Smithy => "Smithy",
            University => "University",
            Thomas => "St. Thomas",
            Bridge => "Judith Bridge",
            Lane => "Golden Lane",
            Shop => "Unorna's shop",
            Hill => "Petrin Hill",
            Mines => "Silver Mines I",
        }
    }

    pub(super) fn exits(self) -> impl Iterator<Item = (i32, Room, i32)> {
        LINKS
            .iter()
            .chain(chronicle::ROADS)
            .filter_map(move |&(a, aa, b, bb)| {
                if a == self {
                    Some((aa, b, bb))
                } else if b == self && a != Refuge {
                    Some((bb, a, aa))
                } else {
                    None
                }
            })
            .chain(
                chronicle::DIRECTED
                    .iter()
                    .filter_map(move |&(a, aa, b, bb)| (self == a).then_some((aa, b, bb))),
            )
    }

    fn people(self) -> &'static [(usize, &'static str, Visit, &'static str)] {
        use Visit::*;
        match self {
            Place(n) => chronicle::visits(n),
            LastWalk => &[(107, "trigger_region", Threshold, "Return to Old Town")],
            Refuge => &[(29, "ecaterina", Sire, "Drink from Ecaterina")],
            Night => &[(60, "broadsword", Sword, "Broadsword")],
            Convent => &[(38, "anezka", Anezka, "Anezka")],
            OldTown => &[
                (108, "convknight2", Knights, "Knights of St. John"),
                (110, "stranger", Stranger, "Stranger"),
            ],
            Smithy => &[(35, "praguesmithy", Smith, "Jiri")],
            Inn => &[(53, "barkeep_prague", Keeper, "Innkeeper")],
            EastGate => &[(53, "convknight4", Guards, "Gate knights")],
            Thomas => &[(24, "archbishop", Archbishop, "Archbishop Geza")],
            Shop => &[(53, "unorna", Unorna, "Unorna")],
            _ => &[],
        }
    }

    pub(super) fn point(self, world: &World, key: i32) -> Option<Pos> {
        // MON1 stair order zero sits on a disconnected sliver. Use the adjacent landing.
        // The return overlay has no entrances 4 or 5. They are closed trackers only.
        // WAR3 has a return lift marked by an exit message, without an
        // entrance group. Its landing is a real walkable point on the lower floor.
        if self == Place(98) && key == 0 {
            return world
                .things
                .get(117)
                .filter(|t| t.tmpl == "christof")
                .map(|t| t.position);
        }
        if self == Place(105) && key == 1 {
            return world
                .things
                .get(1)
                .filter(|t| t.tmpl == "exit_message")
                .map(|t| t.position);
        }
        if self == Place(64) && matches!(key, 4 | 5) {
            return world
                .things
                .get(if key == 4 { 2 } else { 1 })
                .map(|p| p.position);
        }
        if self == Place(59) && key == 11 {
            return Some([521., 64., 704.]);
        }
        if self == Place(41) && key == 4 {
            return world.things.get(2).map(|p| p.position);
        }
        if self == Place(28) && key == 4 {
            // The chronicle specifies a fourth return without an entrance
            // marker. Use the existing cart under entrance three.
            return world.things.get(11).map(|p| p.position);
        }
        if self == Place(29) && key == 1 {
            return Some([-609., 666., -736.]);
        }
        let places = if matches!(self, Night | Recovery) {
            world.conversation_places()
        } else {
            world.entrance_places()
        };
        places
            .iter()
            .find(|p| p.key == key && p.order == 0)
            .map(|p| p.position)
    }
}

/// Persistent story flags live alongside the three mine floors. In a legacy
/// save this is an empty journey at the mines, with no route back into town.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Journey {
    pub(super) room: Room,
    pub(super) entry: i32,
    pub(super) night: campaign::Floor,
    pub(super) sword: bool,
    pub(super) oath: Option<bool>,
    smith: bool,
    pub(super) golden: bool,
    goodbye: bool,
    pub(super) inn: bool,
    pub(super) unorna: bool,
    archbishop: bool,
    pub(super) guards: bool,
    warning: bool,
    outside_smith: bool,
    outside_shop: bool,
    pub(super) faced_ahzra: bool,
    pub(super) saint_jude: bool,
    pub(super) farewell: bool,
    pub(super) reported: bool,
    /// The people of Prague have thanked Christof for the mines.
    pub(super) cheered: bool,
    pub(super) watch: Watch,
    pub(super) vitae: Option<vitae::Vitae>,
    pub(super) story: chronicle::Story,
}

impl Journey {
    fn exit_name(&self, to: Room, i: i32) -> &'static str {
        let j = self;
        let room = j.room;
        match (room, to, i) {
            (Place(94), Place(106), _) if j.story.factory.answer == 0 => "Cathedral, locked",
            (Place(106), Place(107), _) if !j.story.iris_open() => "Sealed iris",
            (Place(94), Place(98), _) if !j.story.factory.permit => "Factory guards",
            (Place(94), Place(114), _) if !j.story.factory.palette => "Storage, locked",
            (Place(113), Place(110), _) if !j.story.factory.fred => "Penthouse, locked",
            (Place(95..=97), Place(98), 0) => "Lower landing",
            (Place(95..=97), Place(98), 1) => "Upper landing",
            (Place(98), Place(95..=97), 2 | 4 | 6) => "Descend",
            (Place(12), Place(11), 3) if j.story.departure.ready => "East Gate, Vienna",
            (Place(103), Place(105), _) | (Place(105), Place(103), _)
                if !j.story.warehouse.exposed =>
            {
                "Lift, locked"
            }
            (Place(94), Place(102), _) if !j.story.sewer.chamber => "Sewers, closed",
            (Place(99), Place(100), _) if j.story.sewer.gate != 3 => "Floodgate, closed",
            (Place(100), Place(101), _) if j.story.sewer.rail != 7 => "Rail, live",
            (Place(93), Place(103), _) if j.story.sealed(93, 103).is_some() => {
                "Warehouse, codes needed"
            }
            (Place(93), Place(99), _) if j.story.sealed(93, 99).is_some() => "Sewers, closed",
            (Place(93), Place(112), _) if j.story.sealed(93, 112).is_some() => "Apartment, closed",
            (Place(79), Place(80), _) if j.story.sealed(79, 80).is_some() => "Tower, closed",
            (Place(79), Place(92), _) if j.story.sealed(79, 92).is_some() => "Docks, closed",
            (Place(79), Place(85), _) if !j.story.london.pink => "Theatre, closed",
            (Place(64), Place(67), _) => "Convent, closed",
            (Place(64), Place(68), _) => "St. Thomas, closed",
            (Place(64), Place(69), _) => "Four Stags, closed",
            (Place(64), Place(70), _) if !j.story.council => "Vyšehrad, closed",
            (Place(59), Place(60), _) => "Diamond, gargoyles",
            (Place(59), Place(62), _) => "Triangle, library",
            (Place(59), Place(61), _) => "Square, laboratory",
            (Place(41), Place(57), 2) => "House, by the street",
            (Place(41), Place(57), 5) => "House, by the roof",
            (Place(41), Place(43), 4) => "Clock entrance",
            (Place(43), Place(41), _) => "Clock, sealed",
            (Place(57), Place(41), 1) => "Climb to the roofs",
            (Place(42), Place(41), 0) => "Inner Stadt, East",
            (Place(42), Place(41), 1) => "Inner Stadt, West",
            (Place(28), Place(28), 1) => "Crypt passage",
            (Place(28), Place(28), 2) => "Lower passage",
            (Place(28), Place(28), 3) => "Descend to the cart",
            (Place(28), Place(28), 4) => "Climb to the gallery",
            (_, Place(20), _) => "Convent, closed",
            _ => to.name(),
        }
    }

    pub(super) fn xp(&self) -> u32 {
        (20 * self.night.defeated.len() as u32
            + 50 * u32::from(self.oath.is_some())
            + 100 * u32::from(self.reported)
            + self.watch.rewards()
            + self.story.reward())
            / training::ORIGINAL_PER_XP
    }

    pub(super) fn objective(&self, cleared: bool) -> &'static str {
        if cleared && self.oath.is_some() {
            return match self.room {
                Place(41) if self.entry == 5 => "Cross the roofs to the clock.",
                Place(i) => self.story.objective(i),
                Convent if self.watch.reunion => "Speak with Geza about the night watch.",
                Convent if self.reported => "Speak with Anezka.",
                Patrol if !self.watch.heard => "Defend the streets of Old Town.",
                Patrol => "Anezka! Get back to the convent.",
                NightGate => "Rejoin the watch in Old Town.",
                LastWalk => "Follow the street into Old Town.",
                Refuge if self.vitae.is_some_and(|v| v.accepted) => {
                    "Meet Ecaterina at the University."
                }
                Refuge => "Drink if you wish. Go to the University.",
                Assault if self.watch.locket => "Leave the convent for Old Town.",
                Assault => "Defend Anezka and the sisters.",
                OldTown if self.reported => "Return to the convent.",
                Thomas if !self.reported => "Report to Archbishop Geza.",
                OldTown => "Find Geza at St. Thomas.",
                Shop => "Return to Golden Lane.",
                Lane | Hill => "Return to Judith Bridge.",
                _ => "Return to Old Town.",
            };
        }
        match self.room {
            Night if self.night.defeated.len() == 2 => "Return to Anezka.",
            Night if !self.sword => "Take the broadsword beside the bed.",
            Night => "Protect Anezka in the hall.",
            Recovery => "Speak with Anezka.",
            Convent => "Leave the convent for Old Town.",
            OldTown => "Reach the East Gate.",
            EastGate if !self.guards => "Speak with the knights at the gate.",
            EastGate => "Enter the Silver Mines.",
            Shop => "Return to Golden Lane.",
            Lane | Hill => "Return to Judith Bridge.",
            _ => "Return to Old Town.",
        }
    }

    /// Christof looks in on Geza during the night of the raid.
    fn late_visit(&self) -> bool {
        self.room == Thomas && self.watch.sworn && !self.watch.locket
    }

    pub(super) fn valid(&self, floor: u8) -> bool {
        let n = &self.night;
        if !self.watch.valid(self.reported)
            || self.watch.sworn
                != (matches!(
                    self.room,
                    Patrol | NightGate | Assault | LastWalk | Refuge | Place(_)
                ) || self.late_visit())
            || self.vitae.is_some() && !matches!(self.room, Refuge | Place(_))
            || !self.story.valid(self.room, self.vitae)
            || matches!(self.room, LastWalk | Refuge) && !self.watch.locket
            || (self.room == Assault && !self.watch.heard)
            || (self.room == NightGate && !self.watch.sunset)
            || n.defeated.len() > 2
            || n.defeated
                .iter()
                .enumerate()
                .any(|(i, k)| !matches!(k, 62 | 63) || n.defeated[..i].contains(k))
            || !n.opened.is_empty()
            || !n.taken.is_empty()
            || n.fights > 2
            || self.room != Mines && floor != 1
        {
            return false;
        }
        match self.room {
            Night => self.entry == 0 && self.oath.is_none(),
            Recovery => self.entry == 0 && self.oath.is_none() && n.defeated.len() == 2,
            // The mines played on their own still hold the amulet scene.
            Mines if self.oath.is_none() => {
                self == &Self {
                    saint_jude: self.saint_jude,
                    story: chronicle::Story {
                        marks: self.story.marks.clone(),
                        ..Default::default()
                    },
                    ..Self::default()
                }
            }
            room => {
                self.oath.is_some()
                    && n.defeated.len() == 2
                    && (room == LastWalk && self.entry == 4
                        || room == Refuge && self.entry == 1
                        || room == Convent && self.entry == 2
                        || matches!(room, Place(63 | 75 | 93)) && self.entry == 0
                        || room == Place(40) && self.entry == 0
                        || room == Place(108) && self.entry == 0 && self.story.cathedral.fell
                        || room == Place(106) && self.entry == 2 && self.story.cathedral.help
                        || room == Place(59)
                            && (self.entry == 10 || self.entry == 11 && self.story.hex.chamber)
                        || room == Place(52) && self.entry == 1
                        || room == Place(38) && matches!(self.entry, 2 | 10..=15)
                        || room == Place(23) && self.story.summoned() && self.entry == 1
                        || room == Place(12) && self.story.city.visited && self.entry == 12
                        || room.exits().any(|(i, _, _)| i == self.entry))
            }
        }
    }

    /// Some enemies speak before they fight. Until the story has reached that
    /// scene they stay out of every fight around them.
    pub(super) fn scene_waiting(&self, key: usize) -> bool {
        let s = &self.story;
        match (self.room, key) {
            (Patrol, 118 | 119 | 130) => !self.watch.raid,
            (Place(29), 347 | 348) => s.abbey.heard & 2 == 0,
            (Place(31), 230) => !s.abbey.challenged,
            (Place(38), 211) => !s.tunnels.met,
            (Place(60), 162) => !s.hex.virstania,
            (Place(62), 314 | 317) => !s.hex.library,
            (Place(71), 201 | 222..=224) => !s.castle.guards,
            (Place(75), 242 | 246 | 247) => !s.society.members,
            (Place(77), 126) => !s.society.father,
            (Place(87), 290 | 365) => !s.temple.warning,
            (Place(89), 176) => !s.temple.met,
            _ => false,
        }
    }

    /// Older builds let them fall in a neighbour's fight first. Nobody can play
    /// a scene with the dead, so it counts as seen and the story goes on.
    pub(super) fn settle_scenes(&mut self) {
        let fell =
            |f: &campaign::Floor, keys: &[usize]| f.defeated.iter().any(|k| keys.contains(k));
        self.watch.raid |= fell(&self.watch.street, &[118, 119, 130]);
        let s = &mut self.story;
        if fell(s.floor(29), &[347, 348]) {
            s.abbey.heard |= 2;
        }
        s.abbey.challenged |= fell(s.floor(31), &[230]);
        s.tunnels.met |= fell(s.floor(38), &[211]);
        s.hex.virstania |= fell(s.floor(60), &[162]);
        s.hex.library |= fell(s.floor(62), &[314, 317]);
        s.castle.guards |= fell(s.floor(71), &[201, 222, 223, 224]);
        s.society.members |= fell(s.floor(75), &[242, 246, 247]);
        s.society.father |= fell(s.floor(77), &[126]);
        s.temple.warning |= fell(s.floor(87), &[290, 365]);
        s.temple.met |= fell(s.floor(89), &[176]);
    }

    pub(super) fn spawn(&self, w: &World) -> Option<Pos> {
        (self.room != Mines)
            .then(|| self.room.point(w, self.entry))
            .flatten()
    }

    fn destination(&self, cleared: bool) -> Visit {
        use Visit::*;
        if cleared {
            return match self.room {
                Convent if self.watch.reunion => Archbishop,
                Convent if self.reported => Anezka,
                Patrol => Door(Assault),
                NightGate | Assault => Door(Patrol),
                LastWalk => Threshold,
                Refuge => Door(Place(6)),
                Place(41) if self.entry == 5 => Door(Place(43)),
                Place(38) => self.story.maze_goal(self.entry),
                Place(98) => self.story.factory_landing(self.entry),
                Place(i) => self.story.destination(i),
                OldTown if self.reported => Door(Convent),
                Thomas if !self.reported => Archbishop,
                OldTown => Door(Thomas),
                Shop => Door(Lane),
                Hill | Lane => Door(Bridge),
                Mines => Door(EastGate),
                _ => Door(OldTown),
            };
        }
        match self.room {
            Night => Sword,
            Convent => Door(OldTown),
            OldTown => Door(EastGate),
            EastGate if !self.guards => Guards,
            EastGate => Door(Mines),
            Shop => Door(Lane),
            Hill | Lane => Door(Bridge),
            _ => Door(OldTown),
        }
    }
}

impl Campaign {
    pub(super) fn opening(mut self) -> Self {
        self.journey.room = Night;
        self.bag = inventory::Bag::empty();
        self.wounds = 1;
        self
    }

    pub(super) fn returning(&self) -> bool {
        self.done() && self.journey.oath.is_some()
    }
    pub(super) fn scene(&self) -> (String, String) {
        let (level, mut scene) = self.journey.room.scene(self.floor);
        if let Place(n) = self.journey.room
            && let Some(s) = self.journey.story.scene_for(n)
        {
            scene = s.into();
        }
        if self.journey.reported {
            match self.journey.room {
                Convent => scene = "CTDY_6_1.nsd".into(),
                OldTown => scene = "OTDY_6_1.nsd".into(),
                _ => (),
            }
        }
        if self.journey.room == Thomas && self.returning() {
            scene = "STHM_6_1.nsd".into();
        }
        (level, scene)
    }
    pub(super) fn region(&self) -> &'static str {
        match self.journey.room {
            Mines => "Silver Mines",
            Place(40..=62) => "Vienna",
            Place(75..=92) => "London",

            Place(93..=114) => "New York",
            _ => "Prague",
        }
    }
    pub(super) fn currency(&self) -> &'static str {
        match self.journey.room {
            Place(75..) => "cash",
            _ => "silver",
        }
    }

    pub(super) fn city(&self) -> bool {
        self.journey.room != Mines
    }
    pub(super) fn population(&self) -> usize {
        match self.journey.room {
            Night => 2,
            Mines => campaign::ROSTER[self.floor as usize - 1],
            Place(59) => {
                chronicle::population(59)
                    - usize::from(self.journey.story.hex.erik.is_none())
                    - usize::from(!self.journey.story.hex.duel)
            }
            Place(77) => {
                chronicle::population(77) - usize::from(self.journey.story.society.spilled)
            }
            Place(73) => chronicle::population(73) - usize::from(!self.journey.story.castle.door),
            Place(101) if !self.journey.story.sewer.lake => chronicle::population(101) - 1,
            Place(106) if !self.journey.story.cathedral.zulo => chronicle::population(106) - 1,
            Place(107) if !self.journey.story.cathedral.duel => chronicle::population(107) - 1,
            Place(98) if !self.journey.story.factory.office => 0,
            Place(114) if !self.journey.story.factory.met => 0,
            Place(102) if !self.journey.story.sewer.chamber => 0,
            Place(93) if !self.journey.story.ny.ambush => 0,
            Place(92) if !self.journey.story.voyage.ambush => 0,
            Place(83) if !self.journey.story.heart.found => 0,
            Place(89) if self.journey.story.heart.found => {
                self.level().defeated.len()
                    + usize::from(
                        self.journey.story.heart.barter && !self.level().defeated.contains(&161),
                    )
            }
            Place(i) => chronicle::population(i),
            room => Watch::population(room).len(),
        }
    }
    pub(super) fn enter(mut self, room: Room, entry: i32) -> Self {
        self.reset_formation();
        if self.journey.room != room && room != Place(75) {
            self.bring_heirlooms();
        }
        if self.journey.room != room
            && let Some(v) = &mut self.journey.vitae
        {
            v.strength = 0;
            v.feral = false;
        }
        self.journey.room = room;
        if room == Place(110) {
            self.journey.story.factory.penthouse = true;
        }
        if room == Place(98) {
            self.journey.story.factory.inside = true;
        }
        if room == Place(101) {
            self.journey.story.sewer.far = entry == 1;
        }
        if room == Place(92) {
            self.journey.story.voyage.boarded = true;
        }
        if room == Place(55) {
            self.journey.story.vienna.church = true;
        }
        self.journey.entry = if room == Place(23)
            && self.journey.story.tunnels.arm
            && !self.journey.story.tunnels.reported
        {
            1
        } else {
            entry
        };
        self
    }
    pub(super) fn daylight(self, brave: bool) -> Self {
        let mut next = self.enter(Convent, 2);
        next.journey.oath = Some(brave);
        // Issue the travelling supplies once. If Christof packed or stored
        // his broadsword, do not equip a second copy overnight. Replace it
        // only if he left it behind.
        let kit = inventory::Bag::default();
        let sheathed = next.bag.sheathed;
        let armed = next.journey.sword
            && (next.bag.count(Item::Sword) > 0 || next.stash[Item::Sword as usize] > 0);
        for &item in &kit.order {
            if item == Item::Sword && armed {
                continue;
            }
            next.bag.add(item, kit.count(item));
            // What he wears stays on. An empty place gets the ordinary copy,
            // because a found one in the pack may be cursed.
            if kit.worn(item) && item.slot().is_some_and(|s| next.bag.get(s).is_none()) {
                next.bag.put_on(item, 0);
            }
        }
        next.bag.ranged = false;
        next.bag.sheathed = sheathed;
        next.bag.add(Item::Silver, 30);
        next.wounds = 0;
        next.bashing = 0;
        next.willpower = 6;
        next.infected = false;
        next
    }
}

impl Gate {
    pub(super) fn prague_sites(&mut self, r: &mut Running) {
        let j = &self.campaign.journey;
        let room = j.room;
        if room == Mines && (self.campaign.floor != 1 || j.oath.is_none()) {
            return;
        }
        for (i, to, arrival) in room.exits() {
            // The last branch has no walkable link back to the maze.
            // Keep the return landing on this side of the final portal.
            let landing = if room == Place(38) && j.entry == 2 {
                2
            } else {
                i
            };
            if let Some(p) = room.point(&r.world, landing) {
                let (cell, at) = self.map.locate(p);
                self.sites.push(Site {
                    stand: None,
                    container: false,
                    key: 512 + i as usize,
                    id: 0,
                    at,
                    cell,
                    kind: SiteKind::Prague(
                        if matches!((room, to), (Place(95..=98), Place(95..=98))) {
                            Visit::Passage(i)
                        } else if room == Place(57) && i == 1 {
                            Visit::Passage(5)
                        } else if to == room {
                            Visit::Passage(arrival)
                        } else {
                            Visit::Door(to)
                        },
                    ),
                    name: j.exit_name(to, i),
                    loot: vec![],
                    used: false,
                });
            }
        }
        if room == Place(31) {
            j.story.abbey.lock(&mut self.map);
        }
        if room == Place(59) {
            self.map.faces[224].locked = !j.story.hex.open();
        }
        if room == Place(52) {
            self.map.faces[545].locked = !j.story.prison.free;
        }
        if room == Place(99) {
            self.map.faces[103].locked = j.story.sewer.gate != 3;
        }
        for &(key, tmpl, v, mut name) in j.markers() {
            let Some(t) = r.world.things.get(key).filter(|t| t.tmpl == tmpl) else {
                continue;
            };
            if v == Visit::Sword && j.sword {
                r.discard_thing(key);
                continue;
            }
            if room == Place(75) && name == "Relic" {
                let Some((item, _)) = j.story.recovered_item(key) else {
                    continue;
                };
                name = item.name();
            }

            let event = matches!(v, Visit::Event(_));
            let used = event
                && (self.campaign.level().opened.contains(&key)
                    || room == Place(21) && key == 132 && j.story.north.has_shem()
                    || room == Place(38) && key == 209 && j.story.tunnels.arm
                    || room == Place(45) && key == 116 && j.story.tower.dead
                    || room == Place(50) && key == 211 && j.story.prison.sword
                    || room == Place(31) && j.story.abbey.used(key));
            let mut spot = t.position;
            if room == Place(108) && j.story.cathedral.wall_key(key) {
                spot[0] += if key >= 50 { 78. } else { -78. };
                spot[2] = -64.;
            }
            if room == Place(107) && key == 95 && j.story.cathedral.threshold {
                name = "Confront Vukodlak";
            }
            if room == Place(114) && key == 9 {
                spot[1] += 68.;
            }
            if room == Place(98) && key == 104 && j.story.factory.answer != 0 {
                name = "Kazi";
            }
            if room == Place(101) && key == 362 {
                spot = if j.story.sewer.far {
                    [-3303., 1864., -1240.]
                } else {
                    [-535., 1696., -1248.]
                };
            }
            if room == Place(102) && key == 52 {
                spot = [-1991., 2336., -1216.];
                if j.story.sewer.attached {
                    name = "Tap online";
                }
            }
            if room == Place(99)
                && ((key == 183 && j.story.sewer.gate & 1 != 0)
                    || (key == 182 && j.story.sewer.gate & 2 != 0))
            {
                name = "Released";
            }
            if room == Place(100)
                && matches!(
                    (key, j.story.sewer.rail),
                    (269, 1 | 5 | 7) | (270, 4 | 5 | 7) | (268, 7)
                )
            {
                name = "Isolated";
            }
            if room == Place(76) && matches!(key, 37 | 121) {
                // Both clips sit over the disconnected face behind the display case.
                spot[0] = -64.;
            }
            if room == Place(21)
                && key == 132
                && let chronicle::Shem::Ground(p) = j.story.north.shem
            {
                spot = p;
                name = "Shem";
            }
            if room == Place(45) && key == 107 {
                // Luther gives the key on the nave side of the door.
                spot = [1512., 0., 400.];
            }
            if room == Place(31) {
                if key == 233 {
                    // Approach the study on the gallery side of its closed leaf.
                    spot = [-3440., 1536., -16.];
                }
                if key == 174 {
                    spot = [-649., 1980., -256.];
                }
                if key == 230
                    && let chronicle::Fragment::Ground(p) = j.story.abbey.fragment
                {
                    spot = p;
                    name = "Fragment of Nod";
                }
            }
            let (cell, at) = self.map.locate(spot);
            // An opened container is still a physical obstacle after reloading.
            if used
                && !(room == Place(31) && matches!(key, 174 | 233))
                && t.thing_type != 8
                && !tmpl.contains("crate")
                && !tmpl.starts_with("chest")
            {
                r.discard_thing(key);
            }
            self.sites.push(Site {
                stand: if let Some(stand) = mechanism_stand(room, key) {
                    Some(stand)
                } else if room == Place(38)
                    && key == 209
                    && !j.story.floor(38).defeated.contains(&211)
                {
                    // The relic is behind the seal. The first destination is its
                    // guardian's side of the threshold, never the locked vault.
                    Some(self.map.locate(r.world.things[211].position).1)
                } else if room == Place(52) && key == 363 {
                    Some([654., 850., 0.])
                } else if room == Place(45) && matches!(key, 113 | 114) {
                    // Pull the cord from the walkway, clear of the low lintel.
                    Some([at[0] + if key == 113 { 86. } else { -86. }, at[1], at[2]])
                } else if room == Place(54) && key == 40 && !j.story.vienna.mission {
                    Some([-1685., 430., 264.])
                } else if matches!(
                    (room, key),
                    (Place(112), 33)
                        | (Place(91), 48)
                        | (Place(90), 53)
                        | (Place(78), 53)
                        | (Place(48), 56)
                        | (Place(21), 105 | 133 | 130)
                        | (Place(18), 53)
                        | (Place(23), 29 | 30)
                        | (Place(33), 217)
                        | (Place(34), 37)
                ) {
                    let marker = i32::from(room == Place(21) && key != 130);
                    r.world
                        .conversation_places()
                        .iter()
                        .find(|p| p.key == marker && p.order == 0)
                        .map(|p| self.map.locate(p.position).1)
                } else if room == Convent && v == Visit::Archbishop {
                    Visit::Knights.stand(&r.world)
                } else {
                    v.stand(&r.world)
                }
                .map(|p| self.map.locate(p).1),
                container: false,
                key,
                id: if used || matches!(name, "Shem" | "Fragment of Nod") {
                    0
                } else {
                    r.guid(key)
                },
                at,
                cell,
                kind: SiteKind::Prague(v),
                name,
                loot: vec![],
                used: used
                    || v == Visit::Vessel && j.story.fed
                    || v == Visit::Sire && j.vitae.is_some_and(|v| v.accepted),
            });
        }
        self.street_vessels(r);
    }

    // The map and the near-object prompt must change on the same visit.
    pub(super) fn refresh_exits(&mut self) {
        let j = &self.campaign.journey;
        if !matches!(j.room, Place(_)) {
            return;
        }
        for site in &mut self.sites {
            if let SiteKind::Prague(Visit::Door(to)) = site.kind {
                site.name = j.exit_name(to, site.key.saturating_sub(512) as i32);
            }
        }
    }
    pub(super) fn barrier(&self, i: usize) -> Option<&'static str> {
        if let Some(&via) = self.map.control_links.get(&i) {
            return Some(self.sites[via].name);
        }
        let j = &self.campaign.journey;
        if let (Place(n), SiteKind::Prague(Visit::Door(Place(to)))) = (j.room, self.sites[i].kind) {
            match (n, to) {
                (12, 20) if !j.story.city.visited => Some("Return after the monastery."),
                (12, 20) => Some("The convent is closed for the night."),
                (_, 21) if !j.story.warned() => Some("The Northern Quarter is sealed."),
                (_, 22) if !j.story.summoned() => Some("Prague Castle is closed."),
                _ => j.story.sealed(n, to),
            }
        } else {
            None
        }
    }
    pub(super) fn street_goal(&self) -> Option<(Action, Pos, &'static str)> {
        let j = &self.campaign.journey;
        if matches!(j.room, Place(106..=108)) {
            return self.cathedral_target();
        }
        if j.room == Place(73) && j.story.castle.door && !j.story.vozhd_down() {
            return self
                .units
                .iter()
                .enumerate()
                .skip(self.team())
                .find(|(_, u)| u.alive() && u.key == 106)
                .map(|(i, u)| (Action::Target(i), u.at, "Vozhd"));
        }
        if j.room == Place(59) && j.story.hex.chamber && !j.story.hex.fled {
            let k = if j.story.hex.duel { 63 } else { 53 };
            return self
                .units
                .iter()
                .enumerate()
                .skip(self.team())
                .find(|(_, u)| u.alive() && u.key == k)
                .map(|(i, u)| {
                    (
                        Action::Target(i),
                        u.at,
                        if k == 63 { "Etrius" } else { "Gargoyle" },
                    )
                });
        }
        if j.room == Night && j.sword
            || (j.room == Patrol && !j.watch.street_clear())
            || (j.room == Assault && !j.watch.rescued())
        {
            return self
                .units
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(_, u)| u.alive())
                .min_by_key(|(_, u)| distance(self.hero().at, u.at) as u32)
                .map(|(i, u)| {
                    (
                        Action::Target(i),
                        u.at,
                        if j.room == Patrol {
                            "Defend Old Town"
                        } else {
                            "Protect Anezka"
                        },
                    )
                });
        }
        self.sites
            .iter()
            .enumerate()
            .find(|(_, s)| {
                s.kind == SiteKind::Prague(j.destination(self.campaign.done())) && !s.used
            })
            .map(|(i, _)| {
                let k = self.map.control_links.get(&i).copied().unwrap_or(i);
                let s = &self.sites[k];
                (Action::Site(k), s.stand.unwrap_or(s.at), s.name)
            })
    }

    fn travel(&mut self, to: Room) {
        let room = self.campaign.journey.room;
        if to == OldTown && self.campaign.journey.late_visit() {
            self.reload = Some(self.snapshot().enter(Patrol, 5));
            return;
        }
        if let Some((_, _, key)) = room.exits().find(|(_, dest, _)| *dest == to) {
            self.reload = Some(self.snapshot().enter(to, key));
        }
    }

    pub(super) fn visit(&mut self, h: &Handle, i: usize, v: Visit) {
        use Visit::*;
        if v == Threshold && self.campaign.journey.room == LastWalk {
            self.stop(h);
            self.story.road = Some((0, Box::new(self.snapshot().enter(Refuge, 1))));
            return;
        }
        let load = self.campaign.bag.weight_tenths();
        if self.chronicle_visit(h, i, v) {
            // What was found there weighs on its finder at once.
            if self.campaign.bag.weight_tenths() != load {
                self.refresh(h);
            }
            return;
        }
        if v == Sire {
            self.offer_drink(h, i);
            return;
        }
        if v == Sword {
            self.campaign.journey.sword = true;
            self.campaign.take_heirloom(self.sites[i].key);
            self.sites[i].used = true;
            CombatWorld::remove(h, self.sites[i].id);
            self.refresh(h);
            self.message("Broadsword equipped. Protect Anezka.");
            self.save(false);
        } else if let Door(to) = v {
            let room = self.campaign.journey.room;
            if matches!(room, Place(40..))
                && let Some((_, _, arrival)) = room
                    .exits()
                    .find(|&(exit, dest, _)| dest == to && self.sites[i].key == 512 + exit as usize)
            {
                self.reload = Some(self.snapshot().enter(to, arrival));
            } else {
                self.door(h, to);
            }
        } else {
            self.speak(h, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn result_and_report_have_independent_rewards_and_destinations() {
        let mut legacy = Campaign::default();
        legacy.floors[2].defeated.push(43);
        assert!(legacy.done() && !legacy.returning());
        assert_eq!(legacy.objective(), "Ahzra defeated. The mines are free.");
        legacy.journey.reported = true;
        assert!(!legacy.valid());
        let mut c = Campaign::default().opening();
        c.journey.night.defeated = vec![62, 63];
        c = c.daylight(false).enter(OldTown, 3);
        c.journey.guards = true;
        c.journey.archbishop = true;
        assert_eq!(c.journey.destination(c.done()), Visit::Door(EastGate));
        let initial = c.xp();
        c.floors[2].defeated.push(43);
        assert_eq!(c.xp(), initial + 140);
        assert_eq!(c.journey.destination(c.done()), Visit::Door(Thomas));
        c = c.enter(Thomas, 0);
        assert_eq!(c.scene().1, "STHM_6_1.nsd");
        assert_eq!(c.journey.destination(c.done()), Visit::Archbishop);
        c.journey.reported = true;
        assert!(c.valid());
        let copy: Campaign = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
        assert_eq!(copy.xp(), initial + 150);
        assert_eq!(copy.journey.destination(true), Visit::Door(OldTown));
        assert_eq!(
            copy.enter(OldTown, 5).journey.destination(true),
            Visit::Door(Convent)
        );
    }
    #[test]
    fn travelling_kit_respects_the_bedside_sword() {
        let mut c = Campaign::default().opening();
        c.journey.sword = true;
        c.bag.add(Item::Sword, 1);
        c.bag.equip(Item::Sword);
        let armed = c.clone().daylight(true);
        assert!(armed.bag.worn(Item::Sword) && !armed.bag.ranged);
        assert_eq!(armed.bag.count(Item::Sword), 1);
        assert_eq!(armed.bag.wealth(), 30);
        c.bag.equip(Item::Sword);
        let packed = c.clone().daylight(false);
        assert!(!packed.bag.worn(Item::Sword));
        assert_eq!(packed.bag.count(Item::Sword), 1);
        assert!(c.bag.take(Item::Sword));
        c.stash[Item::Sword as usize] = 1;
        let stored = c.daylight(true);
        assert_eq!(stored.bag.count(Item::Sword), 0);
        assert_eq!(stored.stash[Item::Sword as usize], 1);
        assert!(stored.bag.valid());
    }
    #[test]
    fn waking_in_the_convent_leaves_worn_gear_on() {
        let mut c = Campaign::default().opening();
        for i in [Item::Mail, Item::Mace] {
            c.bag.add(i, 1);
            assert!(c.bag.equip(i));
        }
        let c = c.daylight(true);
        assert!(c.bag.worn(Item::Mail) && c.bag.worn(Item::Mace));
        assert!(c.bag.worn(Item::Bow) && !c.bag.ranged);
        for i in [Item::Cloth, Item::Sword, Item::Bow] {
            assert_eq!(c.bag.count(i), 1, "{i:?}");
        }
        assert!(c.bag.valid());
    }
    #[test]
    fn waking_in_the_convent_puts_on_ordinary_gear_only() {
        let mut c = Campaign::default().opening();
        let gear = [Item::Cloth, Item::Sword, Item::Bow];
        for i in gear {
            c.bag.add(i, 1);
            let p = inventory::Piece::roll(i, inventory::District::Prague, 7);
            c.bag.pieces.0.push(p);
        }
        let c = c.daylight(true);
        for i in gear {
            assert!(c.bag.worn(i) && c.bag.count(i) == 2, "{i:?}");
        }
        assert!(c.bag.pieces.0.iter().all(|p| !p.worn));
        assert!(c.bag.valid());
    }
    #[test]
    fn a_sword_left_in_the_night_is_replaced_in_the_morning() {
        let mut c = Campaign::default().opening();
        c.journey.sword = true;
        let c = c.daylight(true);
        assert!(c.bag.worn(Item::Sword) && c.bag.count(Item::Sword) == 1);
        assert!(c.bag.valid());
    }
    #[test]
    fn every_open_street_returns_to_the_convent() {
        let mut reached = vec![Convent];
        for _ in 0..LINKS.len() {
            for from in reached.clone() {
                for (i, to, j) in from.exits() {
                    assert!(to.exits().any(|e| e == (j, from, i)));
                    if !reached.contains(&to) {
                        reached.push(to);
                    }
                }
            }
        }
        assert_eq!(reached.len(), 12);
        assert!(reached.contains(&Mines));
        assert_eq!(Bridge.exits().count(), 3);
        assert_eq!(Hill.exits().count(), 1);
    }

    #[test]
    #[ignore = "requires local Prague data in VTM_DATA"]
    fn all_prague_entrances_reach_their_exits_and_speakers() {
        let dir = PathBuf::from(
            std::env::var_os("VTM_DATA")
                .expect("Pass the local game archives directory as VTM_DATA"),
        );
        let mut install = Install::open(&dir).unwrap();
        let mut missing = Vec::new();
        let mut checked = 0;
        for room in [
            Night, Recovery, Convent, OldTown, EastGate, Smithy, Inn, University, Thomas, Bridge,
            Lane, Shop, Hill, Mines,
        ] {
            let (level, scene) = room.scene(1);
            let world = install
                .chronicle_location(level.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
                .unwrap();
            assert!(world.scenes[1].is_some() && !world.party.is_empty());
            let map = nav::Map::new(&world.level, 1, false);
            assert!(!map.faces.is_empty());
            let mut entries: Vec<i32> = room.exits().map(|(i, _, _)| i).collect();
            match room {
                Night | Recovery => entries.push(0),
                Convent => entries.push(2),
                _ => (),
            }
            let mut targets: Vec<_> = room
                .exits()
                .map(|(i, to, _)| (to.name(), room.point(&world, i).unwrap()))
                .collect();
            for &(i, tmpl, v, name) in room.people() {
                assert_eq!(world.things[i].tmpl, tmpl);
                targets.push((name, world.things[i].position));
                if v != Visit::Sword {
                    let marker = v.stand(&world).unwrap();
                    let gap = distance(map.locate(marker).1, world.things[i].position);
                    assert!(gap > 95., "{name} stands only {gap} away");
                    targets.push(("conversation", marker));
                }
            }
            let cast: &[(usize, &str)] = match room {
                Night => &[
                    (61, "anezka_torch"),
                    (62, "szlachtaconvent"),
                    (63, "szlachtaconvent"),
                    (65, "nun"),
                ],
                Recovery => &[(60, "archbishop"), (61, "anezka")],
                OldTown => &[(109, "convknight")],
                EastGate => &[(57, "convknight3")],
                Mines => &[(137, "rat")],
                _ => &[],
            };
            for &(i, name) in cast {
                let t = &world.things[i];
                assert_eq!(t.tmpl, name);
                targets.push((name, t.position));
            }
            for i in entries {
                let entry = room.point(&world, i).unwrap();
                let (_, start) = map.locate(entry);
                let tree = map.tree(start);
                for &(label, p) in &targets {
                    let (_, goal) = map.locate(p);
                    checked += 1;
                    if distance(goal, p) > 145.
                        || distance(start, entry) > 145.
                        || map.route(&tree, start, goal).is_none()
                    {
                        missing.push(format!(
                            "{room:?} {i} {entry:?} -> {label} {p:?} projected {goal:?}"
                        ));
                    }
                }
            }
        }
        println!("{checked} Prague routes. Failures {missing:#?}");
        assert!(missing.is_empty());
    }
}
