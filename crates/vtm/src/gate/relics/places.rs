//! Where the relics are found, and what a place gives when the relic is
//! already owned.
//!
//! Loot is never saved. Every visit builds it again from the scene, and a save
//! only remembers which kinds were taken from which thing. So this table is
//! asked on every visit too, and older saves find what they walked past.
use super::*;
use Form::*;
use Item::*;
use chronicle::Commission;
use prague::{Room::Place, Visit, dialogue::Cue};
use salvage::{Pickup, approach, identity};
use vtm_game::ai::sight::SightLevel;

/// What the relic lies in, and so what is left when it is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// A loose find of the game. The relic is given instead of what it gave.
    Thing,
    /// A container of the game. The relic lies on top of what it holds.
    Chest,
    /// A story chest pays out through the chapter's own interaction.
    Cache,
    /// Scenery that opens. Nothing was in it before, and it stays.
    Case(&'static str),
    /// It hangs on scenery that stays.
    Trophy,
    /// A named foe. He leaves it when he falls, runs or gives up. If that was
    /// before there were relics, it still lies there.
    Body,
}

struct Spot {
    room: u8,
    key: usize,
    /// The name `Campaign::searched` knows the thing by.
    id: &'static str,
    form: Form,
    relics: &'static [Item],
    /// It brings back what stayed behind in an earlier age.
    again: bool,
}

const fn first(
    room: u8,
    key: usize,
    id: &'static str,
    form: Form,
    relics: &'static [Item],
) -> Spot {
    Spot {
        room,
        key,
        id,
        form,
        relics,
        again: false,
    }
}
const fn again(
    room: u8,
    key: usize,
    id: &'static str,
    form: Form,
    relics: &'static [Item],
) -> Spot {
    Spot {
        again: true,
        ..first(room, key, id, form, relics)
    }
}

/// What can have stayed behind before London.
const MEDIEVAL: &[Item] = &[
    HeartShield,
    Manipulation,
    Femur,
    Wraps,
    LongCount,
    GiantsBlood,
    EvilAxe,
    Finger,
    Pelt,
    IvoryBow,
    Nail,
    ThiefHand,
    BerserkerHammer,
    BloodPearl,
];
const LONDON: &[Item] = &[
    HeartShield,
    Manipulation,
    Femur,
    Wraps,
    LongCount,
    GiantsBlood,
    EvilAxe,
    Finger,
    Pelt,
    IvoryBow,
    Nail,
    ThiefHand,
    BerserkerHammer,
    BloodPearl,
    SisterBlades,
    SixthBullet,
    Soles,
];
const NEW_YORK: &[Item] = &[
    HeartShield,
    Manipulation,
    Femur,
    Wraps,
    LongCount,
    GiantsBlood,
    EvilAxe,
    Finger,
    Pelt,
    IvoryBow,
    Nail,
    ThiefHand,
    BerserkerHammer,
    BloodPearl,
    SisterBlades,
    SixthBullet,
    Soles,
    Charisma,
    Gauntlets,
];

/// Each relic has two places on the way, and the axe one. Unorna, Josef and
/// Orsi keep theirs in functions of their own below. Othelios (37, key 131)
/// carries the axe in the original game, but nobody gets past him, and he comes
/// long before the Red Knight. With a row here the knight would never have it.
const SPOTS: &[Spot] = &[
    first(32, 397, "arc1_17_1#4", Thing, &[IvoryBow]),
    first(45, 94, "ste3_21_1#10", Chest, &[Nail]),
    first(60, 155, "hhx2_23_1#17", Chest, &[Nail]),
    first(52, 378, "teu4_22_1#15", Chest, &[ThiefHand]),
    first(60, 154, "hhx2_23_1#16", Chest, &[ThiefHand]),
    first(72, 192, "vyc2_25_1#5", Thing, &[BerserkerHammer]),
    first(72, 197, "vyc2_25_1#10", Thing, &[BloodPearl]),
    first(82, 148, "tol3_30_1#2", Cache, &[SixthBullet]),
    first(88, 286, "set3_29_2#74", Chest, &[SixthBullet]),
    first(86, 233, "set1_29_2#5", Chest, &[Soles]),
    first(87, 274, "set2_29_2#1", Chest, &[Soles]),
    first(100, 228, "sew2_35_1#3", Chest, &[Charisma]),
    first(101, 291, "sew3_35_1#0", Chest, &[Charisma]),
    first(103, 234, "war1_36_1#5", Cache, &[Gauntlets]),
    first(105, 76, "war3_36_1#1", Cache, &[Gauntlets]),
    first(14, 45, "p1_inn4#45", Trophy, &[Wraps]),
    first(30, 194, "mon2_8_2#8", Thing, &[Femur]),
    first(31, 230, "mon3_8_3#56", Body, &[Femur]),
    first(33, 201, "arc2_17_1#12", Chest, &[Wraps]),
    first(36, 265, "jos1_15_1#18", Chest, &[LongCount]),
    first(45, 88, "ste3_21_1#4", Thing, &[HeartShield]),
    first(49, 342, "teu1_22_1#40", Body, &[HeartShield]),
    first(50, 272, "teu2_22_1#62", Body, &[EvilAxe]),
    first(
        54,
        34,
        "orsi_20_5#0",
        Case("Orsi’s strongbox"),
        &[Manipulation],
    ),
    first(61, 310, "hhx3_23_1#12", Thing, &[GiantsBlood]),
    first(85, 42, "l1_brot#42", Case("Old chest"), &[SisterBlades]),
    first(89, 176, "set4_29_2#15", Body, &[SisterBlades]),
    // The Society kept what its sleeper left behind, and sends on what stays in
    // London. The last two are for those who are past the landing. Most chests
    // of New York belong to the story and never ask this table.
    again(
        77,
        94,
        "soc1_27_2#15",
        Case("The Society’s Cases"),
        MEDIEVAL,
    ),
    again(76, 228, "soc2_27_2#81", Chest, MEDIEVAL),
    again(93, 6, "n1_dock#6", Case("Cases from London"), LONDON),
    again(106, 89, "fls1_40_1#0", Case("Book stand"), NEW_YORK),
    again(108, 54, "fls3_40_1#33", Chest, NEW_YORK),
];

impl Spot {
    /// Whether it gives anything at this hour of the story.
    fn open(&self, c: &Campaign) -> bool {
        c.journey.room == Place(self.room)
            && match self.room {
                // The way in leads past this box to the Cases. It only helps
                // whoever left without looking there.
                76 => c.journey.story.escaped(),
                _ => self.form != Body || c.level().defeated.contains(&self.key),
            }
    }
    /// What it still holds for this party. Each relic exists once, so nothing
    /// that is owned is offered, and nothing twice from the same thing.
    fn due(&self, c: &Campaign) -> Vec<Item> {
        if !self.open(c) {
            return Vec::new();
        }
        let taken = c.searched.get(self.id);
        let has = |i| {
            if self.again {
                c.at_hand(i)
            } else {
                c.owns_relic(i)
            }
        };
        self.relics
            .iter()
            .copied()
            .filter(|&i| !taken.is_some_and(|t| t.contains(&i)) && !has(i))
            .collect()
    }
    /// What the party finds there. Only scenery that opens has a window.
    fn site(&self, due: Vec<Item>, id: i32, cell: usize, at: Pos) -> Site {
        let (name, container) = match self.form {
            Case(name) => (name, true),
            _ => (due[0].name(), false),
        };
        Site {
            cell,
            at,
            stand: None,
            key: self.key,
            id,
            container,
            kind: SiteKind::Loot,
            name,
            loot: due.into_iter().map(|i| (i, 1)).collect(),
            used: false,
        }
    }
}

/// Scenery and the fallen stay where they are when their relic is taken.
pub(in crate::gate) fn stays(id: &str) -> bool {
    SPOTS
        .iter()
        .any(|s| s.id == id && !matches!(s.form, Thing | Chest | Cache))
}
/// This label is the name of a relic. A line about the find says it once.
pub(in crate::gate) fn labelled(name: &str) -> bool {
    Item::RELICS.iter().any(|i| i.name() == name)
}

impl Campaign {
    pub(in crate::gate) fn cache_relic(&self, key: usize) -> Option<Item> {
        SPOTS
            .iter()
            .find(|s| s.form == Cache && s.key == key && s.open(self))?
            .due(self)
            .first()
            .copied()
    }
    /// Puts what is due into a find of the game and says how to label it. A
    /// find that gave its relic before is empty now, not what it once was.
    pub(in crate::gate) fn relic_at(
        &self,
        id: &str,
        label: &'static str,
        loot: &mut Vec<(Item, u16)>,
    ) -> &'static str {
        let Some(s) = SPOTS.iter().find(|s| s.id == id && s.open(self)) else {
            return label;
        };
        let due = s.due(self);
        let stacks = due.iter().map(|&i| (i, 1));
        match (s.form, due.first()) {
            (Chest, _) => drop(loot.splice(..0, stacks)),
            (Thing, Some(i)) => {
                *loot = stacks.collect();
                return i.name();
            }
            (Thing, None) => {
                let taken = self.searched.get(id);
                if taken.is_some_and(|t| t.iter().any(|&i| i.relic())) {
                    loot.clear();
                }
            }
            _ => (),
        }
        label
    }
    /// Unorna keeps one vial of giant's blood in her own room. Orvus sells from
    /// the same list, but not this.
    pub(in crate::gate) fn relic_for_sale(&self, v: Visit) -> Option<(Item, u16, u16)> {
        (v == Visit::Unorna && self.journey.room == Place(16)).then_some((GiantsBlood, 1, 60))
    }
}

impl Gate {
    /// Relics in things that gave nothing so far: scenery, and the bodies of
    /// named foes.
    pub(in crate::gate) fn relic_sites(&mut self, r: &Running, sight: &mut Option<SightLevel>) {
        for s in SPOTS.iter().filter(|s| stays(s.id)) {
            let due = s.due(&self.campaign);
            // Some rooms have a second scene without this thing.
            let thing = r.world.things.get(s.key);
            let Some(thing) = thing.filter(|t| identity(t).as_deref() == Some(s.id)) else {
                continue;
            };
            // Mercurio keeps the marker of the story when he is dead. For older
            // saves there is only the bone in the room before his.
            if due.is_empty() || self.sites.iter().any(|o| o.key == s.key) {
                continue;
            }
            let geo = sight.get_or_insert_with(|| SightLevel::new(&r.world.level));
            let Some((cell, at, height, target)) = approach(&self.map, geo, thing.position) else {
                continue;
            };
            self.map.pickups.insert(
                s.key,
                Pickup {
                    id: s.id.into(),
                    height,
                    target,
                    document: None,
                },
            );
            self.sites.push(s.site(due, r.guid(s.key), cell, at));
        }
    }
    /// What a named foe leaves besides the usual. Asked once he is out.
    pub(in crate::gate) fn relic_spoils(&mut self, key: usize) -> Option<&'static str> {
        let body = SPOTS.iter().find(|s| s.form == Body && s.key == key)?;
        let &relic = body.due(&self.campaign).first()?;
        self.gain_relic(key, relic);
        Some(relic.name())
    }
    /// What somebody gives away when a talk is over.
    pub(in crate::gate) fn talk_gift(&mut self, h: &Handle, cue: Cue) {
        let s = &self.campaign.journey.story;
        match cue {
            Cue::Exchange if s.court.progress == Commission::Delivered => self.josef_gives(h),
            Cue::OrsiMission | Cue::OrsiReturn if s.vienna.mission => self.hand_over(
                h,
                40,
                Manipulation,
                "Orsi gave you the Ring of Manipulation.",
            ),
            _ => false,
        };
    }
    /// The ring Josef owes for the vitae. Saves from before it ask him again.
    pub(in crate::gate) fn josef_gives(&mut self, h: &Handle) -> bool {
        self.hand_over(h, 105, LongCount, "Josef gave you a ring, The Long Count.")
    }
    fn hand_over(&mut self, h: &Handle, key: usize, relic: Item, line: &str) -> bool {
        if self.campaign.owns_relic(relic) {
            return false;
        }
        self.gain_relic(key, relic);
        self.message(line);
        self.auto_store(h);
        self.save(false);
        true
    }
    fn gain_relic(&mut self, key: usize, relic: Item) {
        let site = self.campaign.loot_site("relic", key);
        self.campaign.receive(&site, relic, 1);
        // Orsi's strongbox still shows the ring he has just given away.
        for s in &mut self.sites {
            if s.kind == SiteKind::Loot && s.loot.iter().any(|l| l.0 == relic) {
                s.loot.retain(|l| l.0 != relic);
                s.used = s.loot.is_empty();
            }
        }
    }
}

#[cfg(test)]
mod tests;
