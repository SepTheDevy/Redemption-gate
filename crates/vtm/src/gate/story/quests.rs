//! The chapters after the Embrace in the order in which `Story::quest_name`
//! goes through them. Which one is open is asked there and nowhere else.
use super::*;
use chronicle::{Commission, Story};

/// A line of the past and when it became true.
pub(super) type Step = (&'static str, fn(&Story) -> bool);
pub(super) struct Quest {
    pub name: &'static str,
    pub place: &'static str,
    /// Some chapters only happen after a choice.
    pub open: fn(&Story) -> bool,
    pub steps: &'static [Step],
    /// Most chapters are over when the next one begins. The night in the
    /// Cathedral goes on after the Wall of Memory inside it.
    pub over: Option<fn(&Story) -> bool>,
    /// How it ended.
    pub end: &'static str,
}
const fn quest(
    name: &'static str,
    place: &'static str,
    steps: &'static [Step],
    end: &'static str,
) -> Quest {
    Quest {
        name,
        place,
        open: |_| true,
        steps,
        over: None,
        end,
    }
}
const PRAGUE: &str = "Prague";
const VIENNA: &str = "Vienna";
const LONDON: &str = "London";
const NEW_YORK: &str = "New York";

pub(super) const QUESTS: &[Quest] = &[
    quest(
        "The Embrace",
        PRAGUE,
        &[
            ("You awoke in the Brujah haven.", |s| s.coffin),
            ("You learned to feed.", |s| s.fed),
        ],
        "Ecaterina’s charge took you and Wilhem across the bridge.",
    ),
    quest(
        "The fragment of Nod",
        PRAGUE,
        &[
            ("You reached the monastery on Petrin Hill.", |s| {
                s.abbey.hill
            }),
            ("Garinol asked for your help.", |s| s.abbey.mission),
            ("You entered the catacombs.", |s| s.abbey.catacombs),
            ("You found Garinol’s bone key.", |s| s.abbey.key),
            ("You found the skull of Lamia.", |s| s.abbey.skull),
            ("You confronted Mercurio.", |s| s.abbey.challenged),
            ("You read the fragment of Nod.", |s| s.abbey.read),
        ],
        "The fragment left the monastery with you.",
    ),
    quest(
        "Anezka",
        PRAGUE,
        &[("You visited Anezka again.", |s| s.city.visited)],
        "Ecaterina warned you of the golem.",
    ),
    quest(
        "The golem",
        PRAGUE,
        &[
            ("You spoke with Mendel.", |s| s.north.met),
            ("You took the shem from the golem.", |s| s.north.has_shem()),
            ("Mendel blessed the shem.", |s| s.north.blessing),
        ],
        "Garinol received the shem and Serena joined you.",
    ),
    quest(
        "Ecaterina’s vitae",
        PRAGUE,
        &[
            ("You met Josef.", |s| s.court.met_josef),
            ("You asked for elder vitae.", |s| {
                s.court.progress >= Commission::Asked
            }),
        ],
        "Josef received the sealed vitae.",
    ),
    quest(
        "Josef’s tunnels",
        PRAGUE,
        &[
            ("You met Vaclav.", |s| s.tunnels.met),
            ("You spared Vaclav.", |s| s.tunnels.mercy),
            ("You took the reliquary of St. George.", |s| s.tunnels.arm),
        ],
        "Prince Brandl has the reliquary.",
    ),
    quest(
        "The Tremere chantry",
        PRAGUE,
        &[
            ("You entered the chantry beneath Golden Lane.", |s| {
                s.chantry.entered
            }),
            ("You freed the prisoners.", |s| s.chantry.prisoners),
            ("You freed Erik from the ward.", |s| s.chantry.erik),
            ("You confronted Ardan.", |s| s.chantry.challenged),
        ],
        "Ardan is defeated.",
    ),
    quest(
        "The road to Vienna",
        PRAGUE,
        &[
            ("Obeyed Ecaterina.", |s| {
                s.departure.ready && s.departure.abandoned
            }),
            ("Stood by Anezka.", |s| {
                s.departure.ready && !s.departure.abandoned
            }),
            ("Chantry prisoners freed.", |s| {
                s.departure.ready && s.chantry.prisoners
            }),
            ("Prisoners in the chantry.", |s| {
                s.departure.ready && !s.chantry.prisoners
            }),
        ],
        "You left Prague through the East Gate.",
    ),
    quest(
        "The Ringstrasse",
        VIENNA,
        &[
            ("You found the church.", |s| s.vienna.church),
            ("You spoke with the smith.", |s| s.vienna.smith),
        ],
        "The sisters gave you an invitation to Count Orsi.",
    ),
    quest(
        "Orsi’s reception",
        VIENNA,
        &[
            ("You entered Orsi’s mansion.", |s| s.vienna.arrived),
            ("You met Count Orsi.", |s| s.vienna.met),
        ],
        "Orsi asked you to deal with Luther Black.",
    ),
    quest(
        "The clock tower",
        VIENNA,
        &[
            ("You met the hunter.", |s| s.tower.hunter),
            ("You climbed the tower.", |s| s.tower.climb > 0),
        ],
        "You reached Luther Black.",
    ),
    quest(
        "Luther Black",
        VIENNA,
        &[
            ("You spoke with Luther Black.", |s| s.tower.met),
            ("The sunlight fell on Luther Black.", |s| s.tower.glass),
        ],
        "Luther Black met the dawn.",
    ),
    quest(
        "The betrayal",
        VIENNA,
        &[],
        "The Teutonic Knights took you prisoner.",
    ),
    quest(
        "Escape the Teutonic base",
        VIENNA,
        &[
            ("You saw Orsi from your cell.", |s| s.prison.orsi),
            ("You left the cells.", |s| s.prison.free),
            ("You took the amulet from the Tremere.", |s| s.prison.amulet),
            ("You found your weapons.", |s| s.prison.sword),
        ],
        "You escaped the base.",
    ),
    quest(
        "The Order of Hermes",
        VIENNA,
        &[("You met Orvus.", |s| s.hex.met)],
        "Orvus accepted the amulet.",
    ),
    quest(
        "The Arcanulum",
        VIENNA,
        &[
            ("You entered the Tremere chantry.", |s| s.hex.arrived),
            ("You saw the seal of the Arcanulum.", |s| s.hex.seal),
            ("You met Virstania.", |s| s.hex.virstania),
            ("You reached Etrius’s chamber.", |s| s.hex.chamber),
        ],
        "The way to Etrius is open.",
    ),
    quest(
        "Etrius’s journal",
        VIENNA,
        &[
            ("You faced Etrius.", |s| s.hex.duel),
            ("Etrius fled.", |s| s.hex.fled),
        ],
        "You took Etrius’s journal.",
    ),
    quest(
        "Bring the journal to Orvus",
        VIENNA,
        &[],
        "Orvus read the journal.",
    ),
    quest("Return to Prague", VIENNA, &[], "You returned to Prague."),
    quest(
        "Find Ecaterina",
        PRAGUE,
        &[],
        "Ecaterina and her allies chose to storm the castle.",
    ),
    quest(
        "Vyšehrad Castle",
        PRAGUE,
        &[
            ("You spoke to the rebels.", |s| s.castle.mob),
            ("You found a tome in the castle.", |s| s.castle.tome),
            ("The castle fell.", |s| s.castle.fallen),
        ],
        "You were buried with the castle and slept for centuries.",
    ),
    quest(
        "Escape the Society",
        LONDON,
        &[
            ("You awoke in the basement of the Society.", |s| {
                s.society.basement
            }),
            ("You found your relics.", |s| s.society.relics),
            ("You found a modern gun.", |s| s.society.gun),
            ("You met Father Leo Allatius.", |s| s.society.father),
            ("You spilled the blood vats.", |s| s.society.spilled),
        ],
        "You escaped into London.",
    ),
    quest(
        "Trace the shipments",
        LONDON,
        &[
            ("You met Pink.", |s| s.london.pink),
            ("Pink told you of the modern nights.", |s| s.london.modern),
            ("You heard more from Pink.", |s| s.london.update),
            ("You spoke with Sumner.", |s| {
                s.london.curio != Default::default()
            }),
            ("Otto told you of the theatre.", |s| s.london.otto),
            ("You met Lily.", |s| s.temple.meeting.is_some()),
            ("You found the hidden temple.", |s| s.temple.passage),
            ("You confronted Lucretia.", |s| s.temple.met),
        ],
        "Lucretia lives as long as her heart is safe.",
    ),
    quest(
        "Find Lucretia’s heart",
        LONDON,
        &[
            ("You entered the Tower of London.", |s| s.heart.intro),
            ("You found the heart.", |s| s.heart.found),
        ],
        "The heart is found.",
    ),
    Quest {
        open: |s| s.heart.found,
        ..quest(
            "Return the heart",
            LONDON,
            &[("The Setites let you pass.", |s| s.heart.guard)],
            "You stood before Lucretia with her heart.",
        )
    },
    Quest {
        open: |s| s.heart.barter,
        ..quest(
            "Lucretia’s last form",
            LONDON,
            &[("Pink waited outside.", |s| s.heart.pink)],
            "Lily is free.",
        )
    },
    quest(
        "Board the St. Magdelena",
        LONDON,
        &[],
        "You left London aboard the St. Magdelena.",
    ),
    quest(
        "The St. Magdelena",
        LONDON,
        &[
            ("You stopped the stowaways.", |s| s.voyage.debrief),
            ("Lily identified the cargo.", |s| s.voyage.identified),
            ("You had a nightmare.", |s| s.voyage.dream),
        ],
        "The ship reached New York.",
    ),
    quest("Find the shipment", NEW_YORK, &[], "You met George Thorne."),
    quest(
        "Warehouse access codes",
        NEW_YORK,
        &[
            ("You saved Samuel from the Sabbat.", |s| s.ny.samuel),
            ("You spoke with Hank.", |s| s.ny.hank),
            ("You met Emelia.", |s| s.ny.emelia),
        ],
        "Dev Null gave you a transponder.",
    ),
    quest(
        "The transponder",
        NEW_YORK,
        &[
            ("You entered the sewers.", |s| s.sewer.entered),
            ("You passed the subway.", |s| s.sewer.subway),
            ("You crossed the lake.", |s| s.sewer.lake),
        ],
        "The transponder is on the line.",
    ),
    quest(
        "Return to Dev Null",
        NEW_YORK,
        &[],
        "Dev Null gave you the access codes.",
    ),
    quest(
        "The Giovanni shipment",
        NEW_YORK,
        &[
            ("You entered the Giovanni warehouse.", |s| {
                s.warehouse.entered
            }),
            ("You found Thorne in the warehouse.", |s| s.warehouse.thorne),
            ("You spoke with Allesandro.", |s| s.warehouse.answer != 0),
        ],
        "Pink betrayed you.",
    ),
    quest(
        "Orsi’s shipment",
        NEW_YORK,
        &[
            ("You read Allesandro’s ledger.", |s| s.warehouse.ledger),
            ("You spoke with Fred.", |s| s.factory.fred),
            ("You entered Orsi’s penthouse.", |s| s.factory.penthouse),
        ],
        "You found the blood palette.",
    ),
    quest("Alexandra", NEW_YORK, &[], "You found Alexandra."),
    quest(
        "Orsi’s factory",
        NEW_YORK,
        &[
            ("Alexandra is safe.", |s| s.factory.safe),
            ("You took her painting.", |s| s.factory.easel),
            ("The guards accepted the painting.", |s| s.factory.permit),
        ],
        "You entered the factory.",
    ),
    quest(
        "Find Orsi",
        NEW_YORK,
        &[
            ("You reached Orsi’s office.", |s| s.factory.office),
            ("Orsi fell.", |s| s.factory.tossed),
        ],
        "The sisters told you of the Cathedral.",
    ),
    Quest {
        over: Some(|s| s.cathedral.ending.is_some()),
        ..quest(
            "The Cathedral",
            NEW_YORK,
            &[
                ("You found Libussa.", |s| s.cathedral.libussa),
                ("You answered Vukodlak.", |s| s.cathedral.duel),
                ("Vukodlak threw you into the depths.", |s| s.cathedral.fell),
            ],
            "The last night in the Cathedral is over.",
        )
    },
    Quest {
        open: |s| s.cathedral.fell,
        over: Some(|s| s.cathedral.help),
        ..quest(
            "Wall of Memory",
            NEW_YORK,
            &[
                ("You heard the wall whisper.", |s| s.cathedral.wall),
                ("You listened to the eight voices.", |s| {
                    s.cathedral.memories == u8::MAX
                }),
            ],
            "You remembered who you were.",
        )
    },
    quest(
        "Chronicle complete",
        NEW_YORK,
        &[
            ("You chose redemption.", |s| {
                s.cathedral.ending == Some(chronicle::Ending::Redemption)
            }),
            ("You chose to serve Vukodlak.", |s| {
                s.cathedral.ending == Some(chronicle::Ending::Servitude)
            }),
            ("You drank the blood of Vukodlak.", |s| {
                s.cathedral.ending == Some(chronicle::Ending::Diablerie)
            }),
        ],
        "The chronicle has ended.",
    ),
];
