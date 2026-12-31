//! The main road through the story, one beat after another.
//!
//! It takes the short way that the scripted Objectives run takes, but stops
//! to fight about half of whoever that run walks past, as its Explore run
//! does. Flags are set in story order, so experience adds up by the game's
//! own ledger and the game accepts the campaign as a save at every beat.
use super::*;
use inventory::Item::*;
use kit::{arm, drop, stock, wear};
use prague::Room::{self, *};

pub(super) enum Step {
    /// Walk through the door with this entrance number.
    Go(u8, i32),
    /// Something happens: a talk, a find, a new companion.
    Tell(fn(&mut Campaign)),
    /// Beat a part of the room.
    Fight(Group),
    /// An evening of lessons.
    Study,
}
use Step::*;

pub(super) struct Group {
    /// How many the shortest way had to beat in the saved standard runs.
    least: usize,
    /// The story cannot go on while these stand.
    must: &'static [usize],
    /// In the room, but they only fight at a later beat.
    later: &'static [usize],
}
const fn some(least: usize) -> Step {
    Fight(Group {
        least,
        must: &[],
        later: &[],
    })
}
const fn except(least: usize, later: &'static [usize]) -> Step {
    Fight(Group {
        least,
        must: &[],
        later,
    })
}
const fn beat(must: &'static [usize]) -> Step {
    Fight(Group {
        least: must.len(),
        must,
        later: &[],
    })
}

/// Everyone in this room who would attack now.
fn hostiles(c: &Campaign) -> Vec<usize> {
    let s = &c.journey.story;
    let all: Vec<usize> = match c.journey.room {
        Night => vec![62, 63],
        Patrol | Room::Assault => prague::Watch::population(c.journey.room).to_vec(),
        Mines => mine(c.floor),
        Place(n) => (0..512)
            .filter(|&k| s.resident(n, k).is_some() && chronicle::reward(n, k) > 0)
            .collect(),
        _ => Vec::new(),
    };
    let level = c.level();
    all.into_iter()
        .filter(|k| !level.defeated.contains(k))
        .collect()
}
/// Enemy keys of each mine floor.
fn mine(floor: u8) -> Vec<usize> {
    match floor {
        1 => [112, 113, 116, 130]
            .into_iter()
            .chain(136..=159)
            .chain(163..=165)
            .collect(),
        2 => std::iter::once(136)
            .chain(150..=172)
            .chain(177..=179)
            .collect(),
        _ => vec![43],
    }
}

impl Group {
    pub fn open(&self, c: &Campaign) -> Vec<usize> {
        let mut foes = hostiles(c);
        foes.retain(|k| !self.later.contains(k));
        foes
    }
    fn win(&self, c: &mut Campaign) {
        let mut rest = self.open(c);
        assert!(
            self.must.iter().all(|k| rest.contains(k)),
            "{:?}",
            self.must
        );
        rest.retain(|k| !self.must.contains(k));
        let least = self.least.saturating_sub(self.must.len()).min(rest.len());
        let n = least + (rest.len() - least) / 2;
        let beaten = (0..n).map(|i| rest[i * rest.len() / n]);
        for k in self.must.iter().copied().chain(beaten) {
            c.level_mut().defeated.push(k);
            c.recover_after_defeat();
        }
        c.level_mut().fights += 1;
    }
}

fn go(c: &mut Campaign, room: Room, entry: i32) {
    *c = std::mem::take(c).enter(room, entry);
}

/// Play until `stop` says so. It sees every beat before it happens, and may
/// have a hand in it.
pub(super) fn play(mut stop: impl FnMut(&mut Campaign, &Step) -> bool) -> Option<Campaign> {
    let mut c = Campaign::starting(true, false, Level::Standard)
        .with_finds(1)
        .opening();
    for step in STORY {
        if stop(&mut c, step) {
            return Some(c);
        }
        match step {
            Go(n, entry) => go(&mut c, Place(*n), *entry),
            Tell(f) => f(&mut c),
            Fight(f) => f.win(&mut c),
            Study => growth::study(&mut c),
        }
    }
    None
}
/// Play until this encounter's room holds a group that `suits`.
#[cfg(test)]
pub(super) fn walk(e: &Encounter, suits: impl Fn(&[usize]) -> bool) -> Option<Campaign> {
    play(|c, step| {
        let Fight(f) = step else { return false };
        c.journey.room == e.room && (e.room != Mines || c.floor == e.floor) && {
            let open = f.open(c);
            !open.is_empty() && suits(&open)
        }
    })
}

/// Set a field whose type is private to its story module.
fn choose<T: serde::Serialize + serde::de::DeserializeOwned>(x: &mut T, field: &str, to: &str) {
    let mut v = serde_json::to_value(&*x).unwrap();
    v[field] = to.into();
    *x = serde_json::from_value(v).unwrap();
}

const STORY: &[Step] = &[
    // The first night. Only the sword from beside the bed.
    Tell(|c| {
        c.journey.sword = true;
        let site = c.loot_site("heirloom", 0);
        c.receive(&site, Sword, 1);
        c.bag.equip(Sword);
    }),
    beat(&[62, 63]),
    // The morning. Thirty silver buy a shield and a helmet at the smithy.
    Tell(|c| {
        *c = std::mem::take(c).daylight(true);
        wear(c, Christof, &[Helm, Shield, Sword]);
        c.bag.take(Silver);
        stock(c, Christof, Silver, 2);
        go(c, Mines, 0);
    }),
    some(18),
    // The fancy chest, and what the barrels on the way hold.
    Tell(|c| {
        wear(c, Christof, &[Mail, Ring]);
        c.bag.add(Elixir, 2);
        c.bag.add(Minor, 2);
        stock(c, Christof, Arrow, 24);
    }),
    Study,
    Tell(|c| c.floor = 2),
    some(13),
    Tell(|c| {
        wear(c, Christof, &[Gloves, Amulet]);
        c.bag.add(Major, 1);
        c.lever = true;
    }),
    Study,
    // The chest that stands before Ahzra.
    Tell(|c| {
        c.floor = 3;
        wear(c, Christof, &[Blessed]);
        c.bag.add(Holy, 1);
        c.bag.add(Stake, 1);
        c.bag.add(Major, 1);
    }),
    beat(&[43]),
    // Back in Prague, and the night watch. Still a mortal man.
    Tell(|c| {
        c.floor = 1;
        c.journey.reported = true;
        c.journey.watch.reunion = true;
        c.journey.watch.sworn = true;
        go(c, Patrol, 4);
        c.journey.watch.sunset = true;
        c.journey.watch.raid = true;
    }),
    beat(&[106, 108, 118, 119, 130]),
    Tell(|c| {
        c.journey.watch.heard = true;
        go(c, Room::Assault, 1);
        c.journey.watch.alarm = true;
    }),
    beat(&[61, 62, 66]),
    // Ecaterina embraces him, and Wilhem takes him along.
    Tell(|c| {
        c.journey.watch.witness = true;
        c.journey.watch.locket = true;
        go(c, LastWalk, 4);
        go(c, Refuge, 1);
        assert!(c.embrace());
        c.journey.vitae.as_mut().unwrap().instructed = true;
        c.recruit_wilhem();
        c.journey.story.fealty = 2;
        go(c, Place(6), 0);
        // The smithy sells mail for 34 silver. Two hands for the blade now.
        drop(c, Christof, Shield);
        wear(c, Wilhem, &[Mail, Halberd]);
        stock(c, Christof, Flask, 4);
        let s = &mut c.journey.story;
        s.escorted = true;
        s.haven = true;
        s.coffin = true;
        s.lesson = true;
        s.fed = true;
        s.crossed = true;
    }),
    Go(17, 0),
    Study,
    Tell(|c| {
        c.journey.story.abbey.hill = true;
        c.journey.story.abbey.mission = true;
    }),
    Go(29, 0),
    some(18),
    Tell(|c| {
        // Two of the guards had their say before the fight.
        c.journey.story.abbey.heard |= 2;
        c.journey.story.abbey.catacombs = true;
    }),
    Go(30, 0),
    some(13),
    Go(31, 0),
    except(21, &[230]),
    Tell(|c| {
        let a = &mut c.journey.story.abbey;
        a.key = true;
        a.open = true;
        a.skull = true;
        a.unlocked = true;
        a.challenged = true;
    }),
    beat(&[230]),
    Tell(|c| {
        c.journey.story.abbey.fragment = chronicle::Fragment::Carried;
        c.journey.story.abbey.read = true;
        c.journey.story.abbey.returned = true;
    }),
    Go(20, 0),
    // Anezka and the warning. It opens the way to the Golem.
    Tell(|c| {
        let s = &mut c.journey.story;
        s.city.asked = true;
        s.city.visited = true;
        s.abbey.fragment = chronicle::Fragment::Delivered;
        choose(&mut s.city, "warning", "AtOnce");
        go(c, Place(12), 12);
    }),
    Go(21, 0),
    beat(&[132]),
    // Garinol lends Serena for the shem.
    Tell(|c| {
        let n = &mut c.journey.story.north;
        n.met = true;
        n.shem = chronicle::Shem::Garinol;
        n.blessing = true;
        c.recruit_serena();
        wear(c, Serena, &[Quilted, Sword]);
    }),
    Go(17, 0),
    Study,
    Tell(|c| {
        let q = &mut c.journey.story.court;
        q.met_josef = true;
        q.accord = true;
        q.progress = chronicle::Commission::Delivered;
        wear(c, Christof, &[Brigandine]);
        for who in [Christof, Wilhem, Serena] {
            stock(c, who, Flask, 5);
        }
    }),
    Go(36, 0),
    some(28),
    Go(37, 0),
    except(11, &[131]),
    beat(&[131]),
    Go(38, 0),
    except(9, &[211]),
    Tell(|c| c.journey.story.tunnels.met = true),
    beat(&[211]),
    Tell(|c| {
        let t = &mut c.journey.story.tunnels;
        t.aftermath = true;
        t.arm = true;
        t.reported = true;
    }),
    Go(17, 0),
    Study,
    Go(32, 0),
    some(7),
    Go(33, 0),
    some(2),
    Go(34, 0),
    except(4, &[34]),
    beat(&[34]),
    // Erik was the Gargoyles' prisoner.
    Tell(|c| {
        c.journey.story.chantry.prisoners = true;
        c.journey.story.chantry.erik = true;
        c.recruit_erik();
        wear(c, Erik, &[Splint, Hammer]);
        stock(c, Erik, Flask, 4);
    }),
    Go(35, 0),
    Tell(|c| c.journey.story.chantry.challenged = true),
    beat(&[30]),
    Tell(|c| {
        c.journey.story.chantry.done = true;
        c.journey.story.departure.ready = true;
    }),
    Go(17, 0),
    Study,
    // Vienna. The first errand there leads to the haven in the church.
    Tell(|c| {
        c.journey.story.departure.farewell = true;
        go(c, Place(40), 0);
        c.journey.story.departure.crossed = true;
        wear(c, Christof, &[Splint]);
        wear(c, Wilhem, &[Splint]);
        wear(c, Serena, &[Acolyte]);
        for who in members(c) {
            stock(c, who, Flask, 8);
        }
        let v = &mut c.journey.story.vienna;
        v.church = true;
        v.smith = true;
        v.invited = true;
        v.arrived = true;
        v.met = true;
        v.agreed = true;
        v.mission = true;
        c.journey.story.tower.climb = 4;
    }),
    Go(55, 0),
    Study,
    Go(43, 0),
    some(2),
    Tell(|c| {
        let t = &mut c.journey.story.tower;
        t.sunrise = true;
        t.brake = true;
        t.levers = 3;
    }),
    Go(44, 0),
    some(11),
    Tell(|c| c.journey.story.tower.stones = 3),
    Go(45, 0),
    some(12),
    Tell(|c| {
        let t = &mut c.journey.story.tower;
        t.portraits = true;
        t.shadows = true;
        t.hunter = true;
        t.met = true;
        t.bound = true;
        t.unlocked = true;
        t.glass = true;
        t.dead = true;
        t.captured = true;
        // The Teutons left Erik his bag. He finds plate in their armoury.
        wear(c, Erik, &[Cuirass]);
    }),
    // The cells, from the lowest one up.
    Go(52, 1),
    some(11),
    Tell(|c| {
        let p = &mut c.journey.story.prison;
        p.orsi = true;
        p.raised = true;
        p.free = true;
        p.patrol = true;
    }),
    Go(51, 1),
    except(20, &[279]),
    beat(&[279]),
    Tell(|c| c.journey.story.prison.amulet = true),
    Go(50, 1),
    some(2),
    Tell(|c| {
        let p = &mut c.journey.story.prison;
        p.armory = true;
        p.sword = true;
        let site = c.loot_site("relic", 211);
        c.receive(&site, Ainkurn, 1);
        wear(c, Christof, &[Ainkurn]);
    }),
    Go(49, 1),
    except(7, &[306, 307]),
    Tell(|c| c.journey.story.prison.war = true),
    beat(&[306, 307]),
    Tell(|c| {
        c.journey.story.prison.escaped = true;
        c.journey.story.hex.met = true;
        c.journey.story.hex.accepted = true;
        for who in members(c) {
            stock(c, who, Flask, 8);
        }
    }),
    Go(55, 0),
    Study,
    Go(59, 0),
    some(2),
    Tell(|c| c.journey.story.hex.arrived = true),
    Go(60, 0),
    except(8, &[162]),
    beat(&[162]),
    Tell(|c| {
        c.journey.story.hex.virstania = true;
        c.journey.story.hex.gargoyles = true;
    }),
    Go(61, 0),
    some(5),
    Tell(|c| c.journey.story.hex.library = true),
    Go(62, 0),
    some(5),
    // Etrius turns Erik to stone. His gear stays with Christof.
    Tell(|c| {
        let h = &mut c.journey.story.hex;
        h.labs = true;
        h.seal = true;
        h.found = 7;
        h.inlaid = 7;
        h.chamber = true;
        go(c, Place(59), 10);
    }),
    Tell(|c| {
        let i = c.party.index(Erik).unwrap();
        let erik = c.party.others.remove(i - 1);
        c.journey.story.hex.erik = Some(Box::new(erik));
    }),
    beat(&[53]),
    Tell(|c| c.journey.story.hex.duel = true),
    beat(&[63]),
    Tell(|c| {
        let h = &mut c.journey.story.hex;
        h.fled = true;
        h.journal = true;
        h.reported = true;
    }),
    Go(40, 0),
    Tell(|c| *c = c.returning_home().expect("home from Vienna")),
    Go(65, 0),
    Study,
    Tell(|c| {
        c.journey.story.council = true;
        c.journey.story.castle.mob = true;
        for who in members(c) {
            stock(c, who, Flask, 6);
        }
    }),
    Go(71, 0),
    except(12, &[201, 222, 223, 224]),
    Tell(|c| c.journey.story.castle.guards = true),
    beat(&[201, 222, 223, 224]),
    Tell(|c| wear(c, Christof, &[BoneMail])),
    Go(72, 0),
    some(11),
    Go(73, 0),
    some(3),
    Tell(|c| c.journey.story.castle.door = true),
    beat(&[106]),
    Go(74, 0),
    // Eight hundred years. Christof wakes alone among his labelled relics.
    Tell(|c| {
        c.journey.story.castle.fallen = true;
        *c = c.to_london().expect("asleep under London");
    }),
    Tell(|c| {
        c.journey.story.legacy.as_mut().unwrap().first = true;
        relics(c);
        c.level_mut().opened.push(223);
        c.journey.story.society.gun = true;
        arm(c, Christof, Gun::Pistol, 14);
        wear(c, Christof, &[Ainkurn]);
        stock(c, Christof, Flask, 2);
    }),
    some(12),
    Tell(|c| {
        c.journey.story.society.basement = true;
        c.journey.story.society.members = true;
        c.journey.story.society.relics = true;
        arm(c, Christof, Gun::Shotgun, 12);
        wear(c, Christof, &[SoftVest, Ainkurn]);
        stock(c, Christof, Flask, 4);
    }),
    Go(76, 0),
    some(8),
    Go(77, 1),
    except(9, &[126]),
    Tell(|c| c.journey.story.society.father = true),
    beat(&[126]),
    // London. Pink at the club, Lily at the theatre.
    Go(78, 0),
    Tell(|c| c.journey.story.london.intro = true),
    Tell(|c| c.journey.story.london.mugger = true),
    Go(91, 0),
    Tell(|c| {
        c.recruit_pink();
        let l = &mut c.journey.story.london;
        l.modern = true;
        l.update = true;
        l.answer = true;
        wear(c, Pink, &[SoftVest]);
        arm(c, Pink, Gun::Shotgun, 12);
        stock(c, Christof, Flask, 6);
    }),
    Go(79, 0),
    Tell(|c| {
        let l = &mut c.journey.story.london;
        l.feeding = true;
        l.van = true;
        l.front = true;
    }),
    Go(84, 0),
    Study,
    Go(85, 0),
    Tell(|c| {
        c.journey.story.temple.proposition = true;
    }),
    Tell(|c| {
        c.journey.story.temple.meeting = Some(1);
        c.recruit_lily();
        let t = &mut c.journey.story.temple;
        t.switches.push((85, 19));
        t.passage = true;
        wear(c, Lily, &[Riding]);
        arm(c, Lily, Gun::Pistol, 30);
        stock(c, Lily, Flask, 6);
    }),
    Go(86, 0),
    some(22),
    // The Setites' rifles.
    Tell(|c| {
        c.journey.story.temple.senses = true;
        wear(c, Christof, &[Flak]);
    }),
    Go(87, 0),
    except(22, &[290, 365]),
    Tell(|c| {
        c.journey.story.temple.worship = true;
        c.journey.story.temple.warning = true;
        arm(c, Pink, Gun::Assault, 60);
        wear(c, Pink, &[Flak]);
    }),
    beat(&[290, 365]),
    Go(88, 0),
    some(16),
    Tell(|c| arm(c, Lily, Gun::Assault, 45)),
    Go(89, 0),
    except(5, &[176]),
    Tell(|c| c.journey.story.temple.met = true),
    beat(&[176]),
    Tell(|c| c.journey.story.temple.heart = true),
    Go(84, 0),
    Study,
    Tell(|c| {
        for who in members(c) {
            stock(c, who, Flask, 8);
        }
    }),
    Go(80, 0),
    some(4),
    Tell(|c| c.journey.story.heart.intro = true),
    Go(81, 0),
    some(1),
    Go(82, 0),
    some(9),
    Go(83, 0),
    Tell(|c| c.journey.story.heart.found = true),
    some(0),
    Go(85, 0),
    Tell(|c| c.journey.story.heart.guard = true),
    Go(89, 0),
    Tell(|c| c.journey.story.heart.barter = true),
    beat(&[161]),
    // Every recorded campaign drank from the heart.
    Tell(|c| {
        choose(&mut c.journey.story.heart, "fate", "Drained");
        let v = c.journey.vitae.as_mut().unwrap();
        v.generation -= 1;
        v.humanity = v.humanity.saturating_sub(3);
        c.journey.story.heart.pink = true;
    }),
    Go(79, 0),
    Tell(|c| c.journey.story.heart.free = true),
    Go(84, 0),
    Study,
    Go(92, 0),
    Tell(|c| c.journey.story.voyage.boarded = true),
    Tell(|c| c.journey.story.voyage.ambush = true),
    beat(&[40, 45]),
    Tell(|c| c.journey.story.voyage.debrief = true),
    Tell(|c| c.journey.story.voyage.identified = true),
    Tell(|c| {
        c.journey.story.voyage.dream = true;
        *c = std::mem::take(c).land().expect("ashore in New York");
    }),
    Tell(|c| c.journey.story.ny.george = true),
    Tell(|c| c.journey.story.ny.homeless = true),
    Tell(|c| c.journey.story.ny.ambush = true),
    beat(&[126, 130, 131]),
    // Samuel comes unarmed. Pink's shotgun is free.
    Tell(|c| {
        c.recruit_samuel();
        wear(c, Samuel, &[SoftVest]);
        arm(c, Samuel, Gun::Shotgun, 18);
        for who in members(c) {
            stock(c, who, Flask, 8);
        }
    }),
    Go(112, 0),
    Study,
    Tell(|c| c.journey.story.sewer.device = true),
    Go(99, 0),
    some(15),
    Tell(|c| {
        let s = &mut c.journey.story.sewer;
        s.entered = true;
        s.gate = 3;
        s.subway = true;
        wear(c, Lily, &[Flak]);
        wear(c, Samuel, &[Flak]);
    }),
    Go(100, 0),
    some(24),
    Tell(|c| {
        c.journey.story.sewer.mural = true;
        c.journey.story.sewer.rail = 7;
    }),
    Go(101, 0),
    except(29, &[298]),
    Tell(|c| {
        let s = &mut c.journey.story.sewer;
        s.shock = true;
        s.lake = true;
        s.far = true;
        wear(c, Christof, &[Carrier]);
    }),
    beat(&[298]),
    Go(102, 0),
    Tell(|c| c.journey.story.sewer.chamber = true),
    beat(&[50]),
    Tell(|c| c.journey.story.sewer.attached = true),
    Go(112, 0),
    Tell(|c| c.journey.story.sewer.codes = true),
    Study,
    Go(103, 0),
    some(15),
    Tell(|c| {
        c.journey.story.warehouse.entered = true;
        wear(c, Pink, &[Carrier]);
    }),
    Go(104, 0),
    some(28),
    Tell(|c| {
        c.journey.story.warehouse.smack = true;
        c.journey.story.warehouse.thorne = true;
    }),
    Go(105, 0),
    some(7),
    // Pink was the spy. Wilhem takes his place, his bag and his coat.
    Tell(|c| {
        c.journey.story.warehouse.answer = 1;
        *c = c.reunite().expect("Wilhem is back");
        c.journey.story.warehouse.gone = true;
        c.journey.story.warehouse.ledger = true;
    }),
    Go(112, 0),
    Tell(|c| {
        // His old halberd waits in the stash.
        c.stash[Halberd as usize] -= 1;
        let mut stored = std::mem::take(&mut c.stored);
        with(c, Wilhem, |c| {
            stored.transfer(&mut c.bag.pieces, Halberd, 1);
            c.bag.add(Halberd, 1);
        });
        c.stored = stored;
        wear(c, Wilhem, &[Halberd]);
    }),
    Study,
    Go(113, 0),
    Tell(|c| {
        let f = &mut c.journey.story.factory;
        f.fred = true;
        f.penthouse = true;
        f.palette = true;
    }),
    Go(114, 0),
    Tell(|c| c.journey.story.factory.met = true),
    beat(&[14, 15]),
    Tell(|c| {
        let f = &mut c.journey.story.factory;
        f.safe = true;
        f.easel = true;
        f.wondering = true;
        f.permit = true;
        f.inside = true;
    }),
    Go(112, 0),
    Study,
    Go(95, 0),
    some(9),
    Go(96, 0),
    some(3),
    Go(97, 0),
    some(9),
    Go(98, 0),
    Tell(|c| c.journey.story.factory.office = true),
    beat(&[106]),
    Tell(|c| {
        // The fall in the lift wakes a gift in Samuel.
        with(c, Samuel, |c| {
            let v = c.journey.vitae.as_mut().unwrap();
            v.celerity = v.celerity.max(1);
        });
        c.journey.story.factory.tossed = true;
    }),
    Tell(|c| c.journey.story.factory.answer = 1),
    Go(112, 0),
    Study,
    Tell(|c| {
        c.journey.story.cathedral.midnight = true;
        for who in members(c) {
            stock(c, who, Flask, 8);
        }
    }),
    Go(106, 0),
    except(7, &[116]),
    beat(&[116]),
    Go(107, 0),
    some(13),
    Tell(|c| c.journey.story.cathedral.libussa = true),
    Tell(|c| c.journey.story.cathedral.threshold = true),
    Tell(|c| c.journey.story.cathedral.duel = true),
    beat(&[96]),
    Tell(|c| {
        c.journey.story.cathedral.fell = true;
        go(c, Place(108), 0);
    }),
    some(3),
    Tell(|c| {
        let k = &mut c.journey.story.cathedral;
        k.wall = true;
        k.memories = 255;
        k.help = true;
        go(c, Place(106), 2);
    }),
    Tell(|c| c.journey.story.cathedral.zulo = true),
    beat(&[117]),
];

/// Pick the old pack up from the shelves, blade first.
fn relics(c: &mut Campaign) {
    for k in 0..512 {
        let Some((item, n)) = c.journey.story.recovered_item(k) else {
            continue;
        };
        c.bag.add(item, n);
        let old = c.journey.story.legacy.as_ref().unwrap();
        c.bag.pieces.copy_from(&old.pack.pieces, item, n);
        c.level_mut().opened.push(k);
    }
    let worn: Vec<Item> = [Amulet, Gloves, Ring]
        .into_iter()
        .filter(|&i| c.bag.count(i) > 0)
        .collect();
    wear(c, Christof, &worn);
}
