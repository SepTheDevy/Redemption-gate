//! Who starts the smaller talks of the original, when, and what they lead to: the smith,
//! Unorna and the innkeeper at their counters, Libussa in the streets, the archbishop on
//! the night of the raid, the rats of the mines and what the party says about itself.
use super::*;
use chronicle::Story;

/// Foes the original keeps out of sight until the company reaches their part of the level.
#[derive(Debug, PartialEq)]
pub(in crate::gate) struct Latecomer {
    /// The place, or 0 for the mines.
    place: u8,
    /// The floor of the mines, or 0 for a place.
    floor: u8,
    pub key: usize,
    /// The story mark that brings them out.
    mark: i32,
    /// They only step out when the scene that announces them is over.
    pub after: bool,
}

const fn latecomer(key: usize, mark: i32, after: bool) -> Latecomer {
    Latecomer {
        place: 0,
        floor: 1,
        key,
        mark,
        after,
    }
}

const fn resident(place: u8, key: usize, mark: i32) -> Latecomer {
    Latecomer {
        place,
        floor: 0,
        key,
        mark,
        after: false,
    }
}

/// The company has come close to the gargoyle that guards Erik.
pub(super) const GARGOYLE: i32 = 820;
/// The company has come close to Václav.
pub(super) const VACLAV: i32 = 720;

const LATECOMERS: [Latecomer; 5] = [
    latecomer(130, 512, false),
    latecomer(159, 512, false),
    latecomer(136, 511, true),
    resident(34, 34, GARGOYLE),
    resident(38, 211, VACLAV),
];

/// Marks of our own, far from the numbers the original uses.
const WOUNDS: i32 = 9001;
const PINK_FED: i32 = 9002;
const CLAWS: i32 = 9003;

impl Story {
    /// Experience for the talks the original rewards, in its own points.
    pub(in crate::gate) fn small_talk(&self) -> u32 {
        [
            (51, 25),
            (55, 50),
            (31, 100),
            (513, 50),
            (WOUNDS, 25),
            (CLAWS, 25),
        ]
        .iter()
        .filter(|(mark, _)| self.marks.contains(mark))
        .map(|(_, points)| points)
        .sum()
    }
}

impl Campaign {
    fn all_latecomers(&self) -> impl Iterator<Item = &'static Latecomer> {
        let floor = if self.city() { 0 } else { self.floor };
        let place = match self.journey.room {
            Place(n) => n,
            _ => 0,
        };
        LATECOMERS
            .iter()
            .filter(move |l| l.floor == floor && l.place == place)
    }

    /// Those whose scene has begun.
    pub(in crate::gate) fn latecomers(&self) -> impl Iterator<Item = &'static Latecomer> {
        self.all_latecomers().filter(|l| !self.unseen(l.key))
    }

    /// Whether a foe still waits for the scene that brings it out.
    pub(in crate::gate) fn unseen(&self, key: usize) -> bool {
        self.all_latecomers()
            .any(|l| l.key == key && !self.told(l.mark))
    }

    /// Whether nothing in the room may send this one about: the dead lie where they fell, and
    /// whoever waits for a scene waits in its place.
    pub(in crate::gate) fn rests(&self, key: usize) -> bool {
        self.level().defeated.contains(&key) || self.unseen(key)
    }

    /// How many foes of this place still wait for their scene.
    pub(in crate::gate) fn waiting(&self) -> usize {
        let down = &self.level().defeated;
        self.all_latecomers()
            .filter(|l| !self.told(l.mark) && !down.contains(&l.key))
            .count()
    }

    /// Whoever already stood there in an older save has come out.
    pub(in crate::gate) fn bring_out(&mut self, met: impl Fn(usize) -> bool) {
        let out: Vec<_> = self
            .all_latecomers()
            .filter(|l| met(l.key))
            .map(|l| l.mark)
            .collect();
        self.journey.story.marks.extend(out);
    }

    /// Whether something has happened that the original's scripts keep as a mark.
    pub(in crate::gate) fn told(&self, mark: i32) -> bool {
        let j = &self.journey;
        if let Some(known) = self.vienna_told(mark) {
            return known;
        }
        j.story.marks.contains(&mark)
            || match mark {
                19 => j.story.city.visited,
                20 => j.vitae.is_some(),
                51 => j.unorna,
                61 => j.inn,
                120 | 123 => j.smith,
                511 | 512 => LATECOMERS
                    .iter()
                    .any(|l| l.mark == mark && self.floors[0].defeated.contains(&l.key)),
                531 => self.returning(),
                GARGOYLE => j.story.floor(34).defeated.contains(&34),
                VACLAV => j.story.tunnels.met || j.story.floor(38).defeated.contains(&211),
                802 => j.story.chantry.tree & 2 != 0,
                803 => j.story.chantry.tree & 4 != 0,
                707 => j.story.north.shem != chronicle::Shem::Golem,
                _ => false,
            }
    }

    /// What is said at a counter before the wares come out.
    pub(in crate::gate) fn counter_talk(&self, v: Visit) -> Option<Cue> {
        match v {
            // Friedrich of Vienna keeps a smithy too. His only talk is asked for before this.
            Visit::Smith if self.journey.room == Place(56) => None,
            Visit::Smith if self.returning() => (!self.told(121)).then_some(Cue::SmithReturn),
            Visit::Smith if self.told(120) => None,
            Visit::Smith if self.told(51) => Some(Cue::SmithAfterUnorna),
            Visit::Smith => Some(Cue::Smith),
            Visit::Unorna if self.told(19) && !self.told(53) => Some(Cue::UnornaLetter),
            Visit::Unorna if self.told(20) && !self.told(56) => Some(Cue::UnornaReturn),
            Visit::Unorna if self.returning() && !self.told(20) => Some(if self.told(55) {
                Cue::UnornaMenu
            } else {
                Cue::UnornaAsk
            }),
            Visit::Unorna => (!self.told(51)).then_some(Cue::Shop),
            _ => None,
        }
    }

    /// The shield of the second mine has been picked up and nobody has spoken of it yet.
    fn shield_found(&self) -> bool {
        const SHIELD: usize = 190;
        let level = self.level();
        !self.city()
            && self.floor == 2
            && !self.told(513)
            && (level.opened.contains(&SHIELD) || level.taken.iter().any(|t| t.0 == SHIELD))
    }

    /// The innkeeper greets whoever comes back from the mines.
    pub(super) fn inn_waits(&self) -> bool {
        self.returning() && !self.told(60)
    }
}

impl Journey {
    /// Libussa wanders the old town by night. Half the time she is somewhere else.
    pub(in crate::gate) fn libussa(&self) -> Option<usize> {
        let key = match self.room {
            Place(12) if self.story.departure.ready => return None,
            Place(12) if self.story.city.delayed() => 106,
            Place(12) => 107,
            _ => return None,
        };
        let seen = self.entry as usize + self.story.marks.len() + self.story.floors.len();
        seen.is_multiple_of(2).then_some(key)
    }
}

impl Gate {
    /// Opens the talk at a counter, or the wares when there is nothing left to say.
    pub(in crate::gate) fn at_counter(&mut self, h: &Handle, v: Visit) {
        match self.campaign.counter_talk(v) {
            Some(cue) => self.start_talk(h, cue),
            None => self.story.shop = Some(v),
        }
    }

    /// What the smaller talks leave behind. True when it was one of them.
    pub(super) fn end_small_talk(&mut self, cue: Cue, result: i32) -> bool {
        let j = &mut self.campaign.journey;
        let marks = &mut j.story.marks;
        match cue {
            Cue::SmithAfterUnorna => {
                j.smith = true;
                self.story.shop = Some(Visit::Smith);
            }
            Cue::SmithReturn => {
                marks.insert(121);
                j.smith = true;
                self.story.shop = Some(Visit::Smith);
            }
            Cue::UnornaLetter => {
                marks.insert(53);
            }
            Cue::UnornaReturn => {
                marks.insert(56);
                self.story.shop = Some(Visit::Unorna);
            }
            Cue::UnornaAsk => {
                if marks.insert(55) {
                    self.log("Unorna spoke of the vampires   /   +5 XP".into());
                }
                self.story.queued = Some(Cue::UnornaMenu);
            }
            Cue::UnornaMenu if result == 1 => self.story.shop = Some(Visit::Unorna),
            Cue::UnornaMenu => self.story.queued = Some(Cue::UnornaMenu),
            Cue::BartenderReturn => {
                marks.insert(60);
                if !std::mem::replace(&mut j.inn, true) {
                    self.campaign.bag.add(Item::Major, 1);
                    self.message("The innkeeper gave you a greater elixir.");
                }
            }
            Cue::TooLateAgain => {
                marks.insert(708);
            }
            Cue::FirstWounds => {
                if marks.insert(WOUNDS) {
                    self.log("Wilhem spoke of wounds and blood   /   +2 XP".into());
                }
            }
            Cue::PinkFast => {
                marks.insert(PINK_FED);
            }
            Cue::GezaNight
            | Cue::RatAttack
            | Cue::Shield
            | Cue::Rant1
            | Cue::Rant2
            | Cue::Rant3
            | Cue::Rant4 => (),
            _ => return false,
        }
        true
    }

    /// Hides whoever and whatever the original only shows later.
    pub(super) fn settle_callers(&mut self, h: &Handle) {
        let c = &self.campaign;
        let here = c.journey.libussa();
        let hidden: Vec<usize> = match c.journey.room {
            Place(12) => [106, 107]
                .into_iter()
                .filter(|k| here != Some(*k))
                .collect(),
            Patrol => vec![109],
            Shop if !c.told(53) => vec![54],
            Place(16) if !c.told(53) => vec![55],
            _ => return,
        };
        h.run(|r, _| {
            for key in hidden {
                let known = r
                    .world
                    .things
                    .get(key)
                    .is_some_and(|t| matches!(t.tmpl.as_str(), "libussa" | "anezkaletter"));
                if known {
                    r.gone[key] = true;
                }
            }
        });
    }

    /// Libussa answers a passer-by with the next of her four riddles.
    pub(in crate::gate) fn meet_libussa(&mut self, h: &Handle, i: usize) {
        let id = self.sites[i].id;
        let known = self.story.originals.script_of("OLDT_Libussa");
        match known {
            Some(script) => {
                let args = [id, self.player_id(), 0];
                self.show_moment(h, script, ("clicked", "(III)V"), args);
            }
            None => self.story.queued = Some(Cue::Rant1),
        }
    }

    /// Wilhem explains what blood does to wounds when Christof first closes his own.
    pub(in crate::gate) fn wounds_closed(&mut self, who: usize) {
        let wilhem = self.units[..self.team()]
            .iter()
            .any(|u| u.person == Some(Person::Wilhem) && u.alive());
        if wilhem
            && self.units[who].person == Some(Person::Christof)
            && self.phase == Phase::Explore
            && !self.campaign.told(WOUNDS)
        {
            self.story.queued.get_or_insert(Cue::FirstWounds);
        }
    }

    /// Pink has something to say about the first blood that is drunk.
    pub(in crate::gate) fn pink_drank(&mut self, who: usize) {
        if self.units[who].person == Some(Person::Pink) && !self.campaign.told(PINK_FED) {
            self.story.pink_drank = true;
        }
    }

    /// Christof looks at his own hands when they first turn into claws.
    pub(in crate::gate) fn claws_drawn(&mut self, h: &Handle, who: usize) {
        let u = &self.units[who];
        if u.person == Some(Person::Christof) && self.campaign.journey.story.marks.insert(CLAWS) {
            let (id, line) = (u.id, "Christof_8_2_365");
            self.say_line(h, id, line);
            self.log("Christof grew claws for the first time   /   +2 XP".into());
        }
    }

    /// Starts the talks that waited for a quiet moment.
    pub(in crate::gate) fn small_moments(&mut self) {
        if self.phase != Phase::Explore || self.story.busy() || self.story.queued.is_some() {
            return;
        }
        if std::mem::take(&mut self.story.pink_drank) {
            self.story.queued = Some(Cue::PinkFast);
        } else if self.campaign.shield_found() {
            self.campaign.journey.story.marks.insert(513);
            self.log("You found the shield of a dead knight   /   +5 XP".into());
            self.story.queued = Some(Cue::Shield);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_foes_wait_for_their_scene() {
        let mut c = Campaign::default();
        assert!(c.unseen(130) && c.unseen(159) && c.unseen(136));
        assert!(!c.unseen(131));
        assert_eq!(c.waiting(), 3);
        c.journey.story.marks.insert(512);
        assert!(!c.unseen(130) && c.unseen(136));
        assert_eq!(c.waiting(), 1);
        assert_eq!(
            c.latecomers().map(|l| l.key).collect::<Vec<_>>(),
            [130, 159]
        );
        assert_eq!(c.waiting(), 1);
        c.floor = 2;
        assert!(!c.unseen(136));
        assert_eq!(c.latecomers().count(), 0);
        assert_eq!(c.waiting(), 0);
    }

    #[test]
    fn the_guards_of_the_story_wait_in_their_own_rooms() {
        let mut c = Campaign::default();
        c.journey.room = Place(34);
        assert!(c.unseen(34) && !c.unseen(211) && !c.unseen(130));
        assert_eq!(c.waiting(), 1);
        c.journey.story.marks.insert(GARGOYLE);
        assert!(!c.unseen(34));
        assert_eq!(c.waiting(), 0);
        c.journey.room = Place(38);
        assert!(c.unseen(211) && !c.unseen(34));
        c.bring_out(|key| key == 211);
        assert!(!c.unseen(211));
        c.journey.story.marks.clear();
        c.journey.story.tunnels.met = true;
        assert!(!c.unseen(211), "an older save has already spoken to him");
    }

    #[test]
    fn foes_met_before_stay_out() {
        let mut c = Campaign::default();
        c.bring_out(|key| key == 136);
        assert!(!c.unseen(136) && c.unseen(130));
        c.floors[0].defeated.push(159);
        assert!(!c.unseen(130) && !c.unseen(159));
    }

    #[test]
    fn the_dead_go_on_no_more_rounds() {
        let mut c = Campaign::default();
        c.journey.room = Place(106);
        assert!(!c.rests(107));
        c.level_mut().defeated.push(107);
        assert!(c.rests(107) && !c.rests(120), "only the slain lies still");
        // The same number is somebody else in the next room.
        c.journey.room = Place(107);
        assert!(!c.rests(107));
        // Nor does anybody walk about before the scene that brings him out.
        c.journey.room = Place(34);
        assert!(c.rests(34));
        c.journey.story.marks.insert(GARGOYLE);
        assert!(!c.rests(34));
    }

    #[test]
    fn every_counter_has_its_first_words() {
        let mut c = Campaign::default();
        assert_eq!(c.counter_talk(Visit::Smith), Some(Cue::Smith));
        assert_eq!(c.counter_talk(Visit::Unorna), Some(Cue::Shop));
        c.journey.unorna = true;
        assert_eq!(c.counter_talk(Visit::Smith), Some(Cue::SmithAfterUnorna));
        assert_eq!(c.counter_talk(Visit::Unorna), None);
        c.journey.smith = true;
        assert_eq!(c.counter_talk(Visit::Smith), None);
    }

    #[test]
    fn the_smith_of_vienna_does_not_speak_for_the_smith_of_prague() {
        let mut c = Campaign::default();
        c.journey.room = Place(56);
        assert_eq!(c.counter_talk(Visit::Smith), None);
    }
}
