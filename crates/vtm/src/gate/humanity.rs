//! The Road of Humanity after Dark Ages: Vampire 20th Anniversary Edition,
//! pp. 112-115, 123 and 183-184. Only harm to innocent people weighs on it.
//! Whoever fights the party is never tested, not even after giving up.
//! Every deed is written down, so each change of the rating has a reason.
use super::{training::chapter, *};
use serde::{Deserialize, Serialize};

/// The place of Humanity among the lessons of the sheet. Real lessons end far
/// below, and its dots are kept here instead of in the study log.
pub(super) const HUMANITY: usize = 99;
/// More than one chronicle can hold. Only a broken save has more.
const KEPT: usize = 128;
const XP: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Cause {
    Companion,
    Anezka,
    Convent,
    Lily,
    Sisters,
    Allatius,
    Watch,
    Knight,
    Overfeeding,
    Heart,
    Reliquary,
    Luther,
    Lucretia,
    Protected,
    Learned,
}
/// What follows from a deed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Weight {
    /// A sin of this level on the Hierarchy of Humanity, from 1 to 10. The
    /// lower the level the worse. Conscience is rolled.
    Sin(u8),
    /// Diablerie costs its price without a roll, pp. 354-356.
    Certain(u8),
    /// A Moment of Truth, p. 115.
    Mercy,
    Raise,
}
impl Cause {
    pub fn weight(self) -> Weight {
        match self {
            // A planned violation.
            Self::Companion => Weight::Sin(3),
            // Taking a life in the heat of a fight that the party began.
            Self::Allatius | Self::Watch | Self::Knight => Weight::Sin(4),
            // Deliberately injuring a helpless vessel, without taking a life.
            Self::Overfeeding => Weight::Sin(5),
            // To leave or to threaten the helpless weighs like a theft.
            Self::Anezka | Self::Convent | Self::Lily | Self::Sisters => Weight::Sin(7),
            Self::Heart => Weight::Certain(3),
            Self::Reliquary | Self::Luther | Self::Lucretia | Self::Protected => Weight::Mercy,
            Self::Learned => Weight::Raise,
        }
    }
    /// The story asks once. A fight can kill more than one bystander.
    fn once(self) -> bool {
        !matches!(
            self,
            Self::Watch | Self::Knight | Self::Overfeeding | Self::Learned
        )
    }
    pub fn told(self) -> &'static str {
        match self {
            Self::Companion => "Offered a companion to Mercurio",
            Self::Anezka => "Left Anezka in danger",
            Self::Convent => "Let the convent wait",
            Self::Lily => "Turned a deaf ear to Lily",
            Self::Sisters => "Threatened the captive sisters",
            Self::Allatius => "Killed Father Allatius",
            Self::Watch => "Killed a man of the Vienna watch",
            Self::Knight => "Killed a Knight of St. John",
            Self::Overfeeding => "Drank too deeply and hurt an innocent in Prague",
            Self::Heart => "Drained Lucretia’s heart",
            Self::Reliquary => "Returned the reliquary",
            Self::Luther => "Spared Luther",
            Self::Lucretia => "Made peace with Lucretia",
            Self::Protected => "Took Lily in",
            Self::Learned => "Raised with experience",
        }
    }
}
/// People who only defend themselves. The original marks the same ones: a
/// Cainite who kills them loses Humanity there. Father Allatius is the priest
/// whose death it punishes with a script of its own.
pub(super) fn innocent(kind: Kind) -> Option<Cause> {
    match kind {
        Kind::Resident(Resident::Allatius) => Some(Cause::Allatius),
        Kind::Knight => Some(Cause::Knight),
        k if k.neutral() => Some(Cause::Watch),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Deed {
    pub who: Person,
    pub cause: Cause,
    /// The story it belongs to: the chapter, and the part of the last city.
    chapter: u8,
    #[serde(default, skip_serializing_if = "zero")]
    part: u8,
    /// What it did to the rating, and the rating afterwards.
    pub change: i8,
    pub to: u8,
    /// Too small a sin for this rating, so nothing was rolled.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    idle: bool,
    /// Experience paid for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paid: Option<u32>,
}
fn zero(n: &u8) -> bool {
    *n == 0
}
impl Deed {
    /// Mercy, or a grave sin that Conscience withstood, p. 115.
    fn moment(self) -> bool {
        match self.cause.weight() {
            Weight::Mercy => true,
            Weight::Sin(level) => level <= 3 && self.change == 0 && !self.idle,
            _ => false,
        }
    }
    fn fell(self) -> bool {
        self.change < 0 && self.to == 0
    }
    fn valid(self) -> bool {
        self.chapter < 6
            && self.part < 5
            && match self.cause.weight() {
                Weight::Raise => {
                    let from = self.to.wrapping_sub(1);
                    self.change == 1
                        && (1..10).contains(&from)
                        && [price(from, false), price(from, true)]
                            .map(Some)
                            .contains(&self.paid)
                }
                _ => {
                    (-3..=0).contains(&self.change)
                        && self.to.saturating_add_signed(-self.change) <= 10
                        && self.paid.is_none()
                }
            }
    }
    /// One line of the history.
    fn line(self) -> String {
        let told = self.cause.told();
        let to = self.to;
        match self.change {
            _ if self.idle => format!("{told}. Too small a sin to trouble Humanity {to}."),
            0 if self.cause.weight() == Weight::Mercy => format!("{told}. A Moment of Truth."),
            0 if self.moment() => format!("{told}. Humanity held at {to}, a Moment of Truth."),
            0 => format!("{told}. Humanity held at {to}."),
            n => format!("{told}. Humanity {} to {to}.", to.saturating_add_signed(-n)),
        }
    }
}

/// Everything that ever weighed on somebody's Humanity.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Road {
    deeds: Vec<Deed>,
    /// Not shown yet. Never saved: a loaded game has nothing new to tell.
    #[serde(skip)]
    news: Vec<Deed>,
}
/// What is still to be told makes no other chronicle.
impl PartialEq for Road {
    fn eq(&self, other: &Self) -> bool {
        self.deeds == other.deeds
    }
}
impl Road {
    pub fn is_empty(&self) -> bool {
        self.deeds.is_empty()
    }
    pub fn valid(&self) -> bool {
        self.deeds.len() <= KEPT
            && self.deeds.iter().all(|d| d.valid())
            && (self.raises()).all(|d| self.raises().filter(|e| d.same(e)).count() == 1)
    }
    fn raises(&self) -> impl Iterator<Item = &Deed> {
        self.deeds.iter().filter(|d| d.cause == Cause::Learned)
    }
    fn has(&self, cause: Cause) -> bool {
        self.deeds.iter().any(|d| d.cause == cause)
    }
    /// The experience this person spent on Humanity.
    pub fn paid(&self, who: Person) -> u32 {
        let own = self.raises().filter(|d| d.who == who);
        own.filter_map(|d| d.paid).sum()
    }
    /// Somebody just lost the last dot. The chronicle ends as soon as it can
    /// be shown, so nothing may save or reload it before.
    pub fn falling(&self) -> bool {
        self.news.iter().any(|d| d.fell())
    }
    /// A checkpoint has nothing to tell.
    pub fn hush(&mut self) {
        self.news.clear();
    }
    fn add(&mut self, deed: Deed) {
        // Paid dots account for experience, so they stay.
        if self.deeds.len() >= KEPT
            && let Some(old) = self.deeds.iter().position(|d| d.paid.is_none())
        {
            self.deeds.remove(old);
        }
        self.deeds.push(deed);
        self.news.push(deed);
    }
}
impl Deed {
    /// The same person in the same story.
    fn same(&self, other: &Deed) -> bool {
        (self.who, self.chapter, self.part) == (other.who, other.chapter, other.part)
    }
}

/// Bearing, pp. 113-114. It moves the difficulty of social rolls with mortals.
/// The Beast shows on those who have little left.
pub(super) fn bearing(humanity: u8) -> i8 {
    match humanity {
        10.. => -2,
        8..=9 => -1,
        4..=7 => 0,
        2..=3 => 1,
        _ => 2,
    }
}
/// A social difficulty against somebody, with the bearing of the speaker.
pub(super) fn facing(difficulty: u8, humanity: Option<u8>, mortal: bool) -> u8 {
    match humanity {
        Some(n) if mortal => difficulty.saturating_add_signed(bearing(n)).clamp(2, 10),
        _ => difficulty,
    }
}
/// Twice the rating, or half of that after a Moment of Truth, pp. 115 and 184.
fn price(from: u8, moment: bool) -> u32 {
    XP * u32::from(from) * if moment { 1 } else { 2 }
}

impl Campaign {
    pub(super) fn vitae_mut_of(&mut self, who: Person) -> Option<&mut vitae::Vitae> {
        if self.party.lead == who {
            return self.journey.vitae.as_mut();
        }
        let m = self.party.others.iter_mut().find(|m| m.person == who)?;
        m.vitality.as_mut()
    }
    pub(super) fn humanity_of(&self, who: Person) -> Option<u8> {
        let v = if self.party.lead == who {
            self.vitae()
        } else {
            let m = self.party.others.iter().find(|m| m.person == who)?;
            m.vitality
        };
        v.map(|v| v.humanity)
    }
    fn story_now(&self) -> (u8, u8) {
        let era = chapter(self.journey.room);
        (era as u8, self.story_part(era))
    }
    /// Writes a deed down and moves the rating with it.
    pub(super) fn mark(&mut self, who: Person, cause: Cause, change: i8) {
        self.write(who, cause, change, false, None);
    }
    fn write(&mut self, who: Person, cause: Cause, change: i8, idle: bool, paid: Option<u32>) {
        let (chapter, part) = self.story_now();
        let Some(v) = self.vitae_mut_of(who) else {
            return;
        };
        let was = v.humanity;
        v.humanity = was.saturating_add_signed(change).min(10);
        let deed = Deed {
            who,
            cause,
            chapter,
            part,
            change: v.humanity as i8 - was as i8,
            to: v.humanity,
            idle,
            paid,
        };
        self.road.add(deed);
    }
    /// The deed that lets the leader raise Humanity at half its price, until
    /// the story it happened in is over.
    pub(super) fn moment(&self) -> Option<&'static str> {
        let now = self.story_now();
        let mut own = self.road.deeds.iter().rev();
        own.find(|d| d.who == self.party.lead && (d.chapter, d.part) == now && d.moment())
            .map(|d| d.cause.told())
    }
    /// The rating of the leader, and what the next dot costs now.
    pub(super) fn road_price(&self) -> (u8, u32) {
        let from = self.vitae().map_or(0, |v| v.humanity);
        (from, price(from, self.moment().is_some()))
    }
    /// The leader gained a dot in this story, so the next one has to wait.
    fn raised_now(&self) -> bool {
        let (who, now) = (self.party.lead, self.story_now());
        (self.road.raises()).any(|d| d.who == who && (d.chapter, d.part) == now)
    }
    pub(super) fn road_open(&self) -> Result<(), &'static str> {
        let (from, price) = self.road_price();
        if self.vitae().is_none() {
            return Err("Requires the Embrace.");
        }
        if from == 0 {
            return Err("Lost to the Beast.");
        }
        if from >= 10 {
            return Err("Maximum rating.");
        }
        if self.raised_now() {
            return Err("Already raised this story.");
        }
        if self.available_xp() < price {
            return Err("Need more XP.");
        }
        Ok(())
    }
    pub(super) fn raise_road(&mut self) -> Result<(), &'static str> {
        self.road_open()?;
        let (_, price) = self.road_price();
        self.write(self.party.lead, Cause::Learned, 1, false, Some(price));
        Ok(())
    }
    /// The whole road of the leader, oldest first, each line with its chapter.
    /// Saves of earlier builds kept some outcomes only in their story flags.
    pub(super) fn road_history(&self) -> Vec<String> {
        let who = self.party.lead;
        let mut all = Vec::new();
        if who == Person::Christof {
            if let Some(oath) = self.journey.oath {
                all.push(if oath {
                    "Swore Anezka the oath. Began at Humanity 7.".to_owned()
                } else {
                    "Refused Anezka the oath. Began at Humanity 5.".to_owned()
                });
            }
            let s = &self.journey.story;
            let old = [
                (s.tunnels.mercy, Cause::Reliquary, 1, 1),
                (s.tower.met && !s.tower.bound, Cause::Luther, 1, 2),
                (
                    s.temple.lily && s.temple.meeting == Some(0),
                    Cause::Lily,
                    -1,
                    4,
                ),
                (
                    s.temple.lily && s.temple.meeting == Some(2),
                    Cause::Protected,
                    1,
                    4,
                ),
                (s.temple.peace, Cause::Lucretia, 1, 4),
                (s.heart.drained(), Cause::Heart, -3, 4),
                (s.factory.answer == 1, Cause::Sisters, -1, 5),
            ];
            for (done, cause, change, book) in old {
                if done && !self.road.has(cause) {
                    let sign = if change < 0 { '−' } else { '+' };
                    all.push(format!(
                        "{}: {}. Humanity {sign}{}.",
                        training::BOOKS[book],
                        cause.told(),
                        i32::abs(change)
                    ));
                }
            }
        }
        let own = self.road.deeds.iter().filter(|d| d.who == who);
        all.extend(own.map(|d| format!("{}: {}", training::BOOKS[d.chapter as usize], d.line())));
        all
    }
    /// What the rating means now, for the sheet and the journal.
    pub(super) fn road_words(&self) -> Vec<String> {
        let Some(v) = self.vitae() else {
            return Vec::new();
        };
        let mut all = vec![format!(
            "{} No Virtue rolls more dice than Humanity has dots.",
            match v.humanity {
                0 => "Lost to the Beast.",
                1 => "Barely more than the Beast.",
                2..=3 => "Cold and cruel.",
                4..=5 => "Hardened by the long nights.",
                6..=7 => "As good and as bad as most mortals.",
                8..=9 => "Gentler than most mortals.",
                _ => "A saint among the damned.",
            }
        )];
        match bearing(v.humanity) {
            0 => {}
            n @ ..0 => all.push(format!("Mortals trust them: social difficulty −{}.", -n)),
            n => all.push(format!("Mortals shudder: social difficulty +{n}.")),
        }
        if let Some(why) = self.moment()
            && !self.raised_now()
        {
            all.push(format!(
                "Moment of Truth: {why}. A dot costs half until this story ends."
            ));
        }
        all
    }
}

impl Gate {
    /// Whose Conscience a sin of this level puts to the test, with the dice
    /// and the difficulty. None when it is too small to trouble the rating.
    pub(super) fn conscience_test(&self, who: Person, sin: u8) -> Option<(usize, u8, u8)> {
        let i = self.member(who)?;
        let v = self.vitae_of(i)?;
        (v.humanity >= sin).then(|| {
            let dice = v.conscience.min(v.humanity);
            (i, dice, (6 + v.humanity - sin).min(10))
        })
    }
    fn member(&self, who: Person) -> Option<usize> {
        let party = &self.units[..self.team().min(self.units.len())];
        party.iter().position(|u| u.person == Some(who))
    }
    /// Weighs a deed: a roll for a sin, a Moment of Truth for mercy.
    pub(super) fn weigh(&mut self, who: Person, cause: Cause) {
        if cause.once() && self.campaign.road.has(cause) {
            return;
        }
        match cause.weight() {
            Weight::Sin(level) => match self.conscience_test(who, level) {
                Some((i, dice, difficulty)) => self.conscience(i, cause, dice, difficulty),
                None => self.campaign.write(who, cause, 0, true, None),
            },
            Weight::Certain(n) => self.campaign.mark(who, cause, -(n as i8)),
            Weight::Mercy => self.campaign.mark(who, cause, 0),
            Weight::Raise => {}
        }
    }
    fn conscience(&mut self, i: usize, cause: Cause, dice: u8, difficulty: u8) {
        let roll = vtm_game::rpg::dark_ages::Roll::action(
            dice,
            difficulty,
            false,
            false,
            self.campaign.exploding,
            &mut || self.die(),
        );
        let lost = roll.successes == 0;
        let dots = self.vitae_of(i).map_or(dice, |v| v.conscience);
        let mut source = format!("Conscience {dots}");
        if dots > dice {
            source += &format!(", {dice} dice by Humanity");
        }
        let effect = if lost {
            "Lost 1 Humanity."
        } else {
            "Humanity held."
        };
        self.record_test(i, "Conscience", &roll, difficulty, source, effect);
        self.trace(format!(
            "Conscience   {dice}d vs {difficulty}   {:?}   /   {}",
            roll.dice,
            if lost {
                "Humanity −1"
            } else {
                "Humanity held"
            }
        ));
        if let Some(who) = self.units[i].person {
            self.campaign.mark(who, cause, -i8::from(lost));
        }
    }
    /// A foe of the party has died. Only an innocent weighs on the road, and
    /// only on the road of the one who struck.
    pub(super) fn weigh_death(&mut self, i: usize) {
        let Some(cause) = innocent(self.units[i].kind) else {
            return;
        };
        // The original lays the death of the priest on Christof.
        let who = if cause == Cause::Allatius {
            Some(Person::Christof)
        } else {
            // On their own turn a member strikes. Otherwise it was a counter
            // or an old wound, and the dead remembers who dealt it.
            let turn = self.current();
            if turn < self.team() {
                self.units[turn].person
            } else {
                self.units[i].condition.grudge
            }
        };
        if let Some(who) = who {
            self.weigh(who, cause);
        }
    }
    /// Experience for Humanity needs time to think, but no haven.
    pub(super) fn can_reflect(&self, i: usize) -> bool {
        self.phase == Phase::Explore
            && !self.startup
            && !self.cinematic()
            && self.units.get(i).is_some_and(|u| u.alive() && !u.engaged)
            && self.action_free()
            && self.ready()
    }
    /// The member whose Beast has won.
    pub(super) fn beast(&self) -> Option<usize> {
        let fell = self.campaign.road.deeds.last().filter(|d| d.fell())?;
        self.member(fell.who)
            .filter(|&i| self.vitae_of(i).is_some_and(|v| v.humanity == 0))
    }
    /// The same, when this and no wound ended the chronicle.
    pub(super) fn lost_soul(&self) -> Option<usize> {
        let standing = self.units.iter().take(self.team()).all(Unit::alive);
        self.beast().filter(|_| standing)
    }
    /// Shows what the last deeds did as soon as nobody speaks. At Humanity 0
    /// the Beast takes over and the chronicle ends, p. 112.
    pub(super) fn tell_humanity(&mut self, h: &Handle) {
        if self.campaign.road.news.is_empty()
            || self.startup
            || self.cinematic()
            || self.reload.is_some()
            || self.exit
            || self.phase == Phase::Defeat
        {
            return;
        }
        for d in std::mem::take(&mut self.campaign.road.news) {
            use acoustics::Line;
            let name = d.who.name();
            let line = match d.change {
                _ if d.fell() => Some(Line::Damned),
                ..0 if d.to < 2 => Some(Line::Waning),
                ..0 => Some(Line::Shamed),
                0 => None,
                _ => Some(Line::Gained),
            };
            if let Some(i) = self.member(d.who)
                && let Some(line) = line
            {
                self.sound.voices.ask(&self.units[i], line);
            }
            let told = format!("{name}   /   {}", d.line());
            // The sheet that raised a dot has said so already.
            if d.cause == Cause::Learned {
                self.log(told);
            } else {
                self.message(told);
            }
            if d.fell() {
                self.message(format!("{name} is lost to the Beast."));
                self.stop(h);
                self.phase = Phase::Defeat;
                return;
            }
        }
    }
}

#[cfg(test)]
#[path = "humanity_tests.rs"]
mod tests;
