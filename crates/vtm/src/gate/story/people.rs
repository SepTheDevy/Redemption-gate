//! The people Christof has met and the things that lead him on. Every line
//! waits for its moment, so nothing is told before the story tells it.
use super::*;
use campaign::Campaign;
use chronicle::{Commission, Ending};

type Known = fn(&Campaign) -> bool;
/// Name, town, and lines that appear one after the other. The first line
/// brings the entry into the journal.
pub(super) type Page = (&'static str, &'static str, &'static [(&'static str, Known)]);

macro_rules! when {
    ($s:ident => $e:expr) => {
        |c| {
            let $s = &c.journey.story;
            $e
        }
    };
}
fn later(c: &Campaign) -> bool {
    c.vitae().is_some()
}

pub(super) const PEOPLE: &[Page] = &[
    (
        "Anezka",
        "Prague",
        &[
            ("A sister of the convent who nursed your wounds.", |c| {
                c.journey.oath.is_some() || later(c)
            }),
            ("She was glad to see you back from the mines.", |c| {
                c.journey.watch.reunion
            }),
            ("She gave you her locket.", |c| c.journey.watch.locket),
            (
                "You searched for her after the Embrace.",
                when!(s => s.city.visited),
            ),
            ("Vukodlak holds her.", when!(s => s.cathedral.fell)),
        ],
    ),
    (
        "Jiri",
        "Prague",
        &[(
            "The smith of Old Town. He mentioned Unorna the apothecary.",
            |c| c.journey.golden,
        )],
    ),
    (
        "Unorna",
        "Prague",
        &[("The apothecary of Golden Lane. She sells remedies.", |c| {
            c.journey.unorna
        })],
    ),
    (
        "Archbishop Geza",
        "Prague",
        &[("He heard your report about the Silver Mines.", |c| {
            c.journey.reported
        })],
    ),
    (
        "Ahzra",
        "Silver Mines",
        &[
            ("The Tzimisce who ruled the Silver Mines.", |c| {
                c.journey.faced_ahzra || c.done()
            }),
            ("You defeated her.", |c| c.done()),
        ],
    ),
    (
        "Ecaterina",
        "Prague",
        &[
            ("The Brujah who gave you the Embrace.", later),
            ("You took one draught from your sire.", |c| {
                c.vitae().is_some_and(|v| v.accepted)
            }),
            (
                "You obeyed her and left for Vienna.",
                when!(s => s.departure.ready && s.departure.abandoned),
            ),
            (
                "You told her that you stand by Anezka.",
                when!(s => s.departure.ready && !s.departure.abandoned),
            ),
        ],
    ),
    (
        "Wilhem",
        "Prague",
        &[
            ("A Brujah of Ecaterina’s brood.", later),
            ("He joined you.", when!(s => s.joined)),
        ],
    ),
    (
        "Garinol",
        "Prague",
        &[
            (
                "The Cappadocian of the monastery on Petrin Hill.",
                when!(s => s.abbey.mission),
            ),
            ("He keeps the shem now.", when!(s => s.serena())),
        ],
    ),
    (
        "Mercurio",
        "Prague",
        &[(
            "He took the fragment of Nod in the monastery.",
            when!(s => s.abbey.challenged),
        )],
    ),
    (
        "Mendel",
        "Prague",
        &[(
            "A scholar of the Northern Quarter who knows of the golem.",
            when!(s => s.north.met),
        )],
    ),
    (
        "Serena",
        "Prague",
        &[(
            "A Cappadocian of Garinol’s house. She joined you.",
            when!(s => s.serena()),
        )],
    ),
    (
        "Josef",
        "Prague",
        &[
            (
                "The Nosferatu of the Northern Quarter.",
                when!(s => s.court.met_josef),
            ),
            (
                "He received Ecaterina’s vitae.",
                when!(s => s.court.progress == Commission::Delivered),
            ),
        ],
    ),
    (
        "Prince Brandl",
        "Prague",
        &[
            (
                "The Prince of Prague.",
                when!(s => s.court.progress >= Commission::Quest),
            ),
            (
                "You brought him the reliquary.",
                when!(s => s.tunnels.reported),
            ),
        ],
    ),
    (
        "Vaclav",
        "Prague",
        &[
            ("You met him in Josef’s tunnels.", when!(s => s.tunnels.met)),
            ("You spared him.", when!(s => s.tunnels.mercy)),
        ],
    ),
    (
        "Erik",
        "Prague",
        &[
            (
                "A Gangrel. You freed him from the ward and he joined you.",
                when!(s => s.chantry.erik),
            ),
            (
                "The Tremere have made him a gargoyle.",
                when!(s => s.hex.duel),
            ),
        ],
    ),
    (
        "Ardan",
        "Prague",
        &[
            (
                "The Tremere of the chantry beneath Golden Lane.",
                when!(s => s.chantry.challenged),
            ),
            ("He is dead.", when!(s => s.chantry.done)),
        ],
    ),
    (
        "Count Orsi",
        "Vienna",
        &[
            (
                "A Ventrue with a mansion on the western Ringstrasse.",
                when!(s => s.vienna.met),
            ),
            (
                "He betrayed you to the Teutonic Knights.",
                when!(s => s.tower.captured),
            ),
            (
                "He fell from his office in New York.",
                when!(s => s.factory.tossed),
            ),
        ],
    ),
    (
        "Zil, Teta and Kazi",
        "Vienna",
        &[
            (
                "Three sisters who gave you an invitation to Orsi.",
                when!(s => s.vienna.invited),
            ),
            (
                "You met them again in New York.",
                when!(s => s.factory.answer != 0),
            ),
        ],
    ),
    (
        "Luther Black",
        "Vienna",
        &[
            ("He lives in the clock tower.", when!(s => s.tower.met)),
            ("He met the dawn.", when!(s => s.tower.dead)),
        ],
    ),
    (
        "Orvus",
        "Vienna",
        &[
            ("A mage of the Order of Hermes.", when!(s => s.hex.met)),
            ("He read Etrius’s journal.", when!(s => s.hex.reported)),
        ],
    ),
    (
        "Virstania",
        "Vienna",
        &[("The mother of the gargoyles.", when!(s => s.hex.virstania))],
    ),
    (
        "Etrius",
        "Vienna",
        &[
            (
                "The master of the Tremere in Vienna.",
                when!(s => s.hex.duel),
            ),
            ("He fled from you.", when!(s => s.hex.fled)),
        ],
    ),
    (
        "Father Leo Allatius",
        "London",
        &[(
            "He leads the Society of Leopold in London.",
            when!(s => s.society.father),
        )],
    ),
    (
        "Pink",
        "London",
        &[
            (
                "A Brujah of the modern nights. You met him in London.",
                when!(s => s.london.pink),
            ),
            ("He betrayed you.", when!(s => s.warehouse.exposed)),
        ],
    ),
    (
        "Sumner",
        "London",
        &[(
            "He runs the curio shop and knows of the shipment.",
            when!(s => s.london.curio != Default::default()),
        )],
    ),
    (
        "Otto",
        "London",
        &[(
            "He told you where to find the Setites.",
            when!(s => s.london.otto),
        )],
    ),
    (
        "Lily",
        "London",
        &[
            (
                "A Toreador held by the Setites.",
                when!(s => s.temple.meeting.is_some()),
            ),
            ("She is free and joined you.", when!(s => s.heart.free)),
        ],
    ),
    (
        "Lucretia",
        "London",
        &[
            ("She leads the Setites of London.", when!(s => s.temple.met)),
            (
                "She cannot die while her heart is safe.",
                when!(s => s.temple.heart),
            ),
        ],
    ),
    (
        "George Thorne",
        "New York",
        &[
            (
                "You met him on the docks of New York.",
                when!(s => s.ny.george),
            ),
            (
                "You found him in the Giovanni warehouse.",
                when!(s => s.warehouse.thorne),
            ),
        ],
    ),
    (
        "Samuel",
        "New York",
        &[(
            "A Nosferatu. You saved him from the Sabbat and he joined you.",
            when!(s => s.ny.samuel),
        )],
    ),
    (
        "Hank",
        "New York",
        &[("You met him in New York.", when!(s => s.ny.hank))],
    ),
    (
        "Emelia",
        "New York",
        &[("You met her in New York.", when!(s => s.ny.emelia))],
    ),
    (
        "Dev Null",
        "New York",
        &[
            (
                "He finds what computers hide. He gave you a transponder.",
                when!(s => s.sewer.device),
            ),
            (
                "He gave you the warehouse access codes.",
                when!(s => s.sewer.codes),
            ),
        ],
    ),
    (
        "Allesandro Giovanni",
        "New York",
        &[(
            "The Giovanni of the warehouse on the docks.",
            when!(s => s.warehouse.answer != 0),
        )],
    ),
    (
        "Fred",
        "New York",
        &[(
            "You met him in uptown New York.",
            when!(s => s.factory.fred),
        )],
    ),
    (
        "Alexandra",
        "New York",
        &[(
            "The painter you found in Barclay storage.",
            when!(s => s.factory.met),
        )],
    ),
    (
        "Libussa",
        "New York",
        &[
            (
                "A servant of Vukodlak in the Cathedral.",
                when!(s => s.cathedral.libussa),
            ),
            ("She helped you.", when!(s => s.cathedral.help)),
        ],
    ),
    (
        "Vukodlak",
        "New York",
        &[
            (
                "The Tzimisce who has slept beneath Prague.",
                when!(s => s.castle.fallen || s.legacy.is_some()),
            ),
            ("He is awake.", when!(s => s.cathedral.duel)),
            (
                "He is defeated.",
                when!(s => matches!(
                    s.cathedral.ending,
                    Some(Ending::Redemption | Ending::Diablerie)
                )),
            ),
        ],
    ),
];

/// Things that point the way. What the journal carries today comes from
/// `Story::quest_object`; these stay on record after they were handed over.
pub(super) const CLUES: &[Page] = &[
    (
        "The Amulet of Saint Jude",
        "Silver Mines",
        &[("You recovered it in the Silver Mines.", |c| {
            c.journey.saint_jude
        })],
    ),
    (
        "Anezka’s locket",
        "Prague",
        &[("She gave it to you on the night of the attack.", |c| {
            c.journey.watch.locket
        })],
    ),
    (
        "The bone key",
        "Prague",
        &[(
            "It opens the way below the monastery.",
            when!(s => s.abbey.key),
        )],
    ),
    (
        "The skull of Lamia",
        "Prague",
        &[(
            "Garinol asked you to bring it from the catacombs.",
            when!(s => s.abbey.skull),
        )],
    ),
    (
        "The fragment of Nod",
        "Prague",
        &[
            (
                "A piece of the Book of Nod from the monastery.",
                when!(s => s.abbey.read),
            ),
            ("Ecaterina has it now.", when!(s => s.warned())),
        ],
    ),
    (
        "The shem",
        "Prague",
        &[
            (
                "The word that gave the golem life.",
                when!(s => s.north.has_shem()),
            ),
            ("Garinol has it now.", when!(s => s.serena())),
        ],
    ),
    (
        "Ecaterina’s vitae",
        "Prague",
        &[
            (
                "Sealed for Josef. No blood cost.",
                when!(s => s.court.progress >= Commission::Carrying),
            ),
            (
                "Josef has it now.",
                when!(s => s.court.progress == Commission::Delivered),
            ),
        ],
    ),
    (
        "Reliquary",
        "Prague",
        &[
            (
                "St. George’s arm. Bring it to Prince Brandl.",
                when!(s => s.tunnels.arm),
            ),
            ("The Prince has it now.", when!(s => s.tunnels.reported)),
        ],
    ),
    (
        "Invitation",
        "Vienna",
        &[(
            "Orsi’s mansion on the western Ringstrasse.",
            when!(s => s.vienna.invited),
        )],
    ),
    (
        "The amulet of the Tremere",
        "Vienna",
        &[
            (
                "You took it in the Teutonic base. Orvus can read it.",
                when!(s => s.prison.amulet),
            ),
            ("Orvus has it now.", when!(s => s.hex.accepted)),
        ],
    ),
    (
        "Shards of the Arcanulum",
        "Vienna",
        &[
            (
                "They fit the seal in the chantry.",
                when!(s => s.hex.found > 0),
            ),
            ("The seal is open.", when!(s => s.hex.chamber)),
        ],
    ),
    (
        "Etrius’s journal",
        "Vienna",
        &[
            (
                "Etrius left it behind. Orvus wants to read it.",
                when!(s => s.hex.journal),
            ),
            ("Orvus has read it.", when!(s => s.hex.reported)),
        ],
    ),
    (
        "Lucretia’s heart",
        "London",
        &[
            (
                "Protected. Bring it to the hidden temple.",
                when!(s => s.heart.found),
            ),
            ("Its fate is decided.", when!(s => s.heart.decided())),
        ],
    ),
    (
        "Transponder",
        "New York",
        &[
            (
                "Connect to FBI CC line 204 in the sewers.",
                when!(s => s.sewer.device),
            ),
            ("It is connected.", when!(s => s.sewer.attached)),
        ],
    ),
    (
        "Access codes",
        "New York",
        &[
            (
                "For the Giovanni warehouse on the docks.",
                when!(s => s.sewer.codes),
            ),
            ("You used them.", when!(s => s.warehouse.entered)),
        ],
    ),
    (
        "Allesandro’s ledger",
        "New York",
        &[(
            "It leads to Orsi at Barclay South.",
            when!(s => s.warehouse.ledger),
        )],
    ),
    (
        "Blood palette",
        "New York",
        &[(
            "Take it to Alexandra in Barclay storage.",
            when!(s => s.factory.palette),
        )],
    ),
    (
        "Alexandra’s painting",
        "New York",
        &[
            (
                "It opens the factory. Show it to the guards in Uptown.",
                when!(s => s.factory.easel),
            ),
            ("The guards have seen it.", when!(s => s.factory.permit)),
        ],
    ),
];
